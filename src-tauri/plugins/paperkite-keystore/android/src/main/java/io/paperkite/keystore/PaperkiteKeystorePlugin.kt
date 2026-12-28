package io.paperkite.keystore

import android.app.Activity
import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyPermanentlyInvalidatedException
import android.security.keystore.KeyProperties
import android.util.Base64
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONException
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.nio.charset.StandardCharsets
import java.security.KeyStore
import javax.crypto.AEADBadTagException
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

@InvokeArg
class SetPasswordArgs {
    var account: String = ""
    var password: String = ""
}

@InvokeArg
class AccountArgs {
    var account: String = ""
}

@TauriPlugin
class PaperkiteKeystorePlugin(private val activity: Activity) : Plugin(activity) {

    private val vaultLock = Any()

    companion object {
        private const val KEYSTORE_PROVIDER = "AndroidKeyStore"
        private const val KEY_ALIAS = "io.paperkite.webdav.master_key"
        private const val LEGACY_PREFS_NAME = "io.paperkite.keystore.vault"
        private const val VAULT_FILE_NAME = "paperkite_keystore_vault.json"
    }

    private fun legacyPrefs() =
        activity.applicationContext.getSharedPreferences(LEGACY_PREFS_NAME, Context.MODE_PRIVATE)

    // Store encrypted credentials in Android's noBackupFilesDir so cloud/ADB backups
    // never copy device-bound keystore ciphertexts without modifying host AndroidManifest.xml.
    private fun vaultFile(): File =
        File(activity.applicationContext.noBackupFilesDir, VAULT_FILE_NAME)

    private fun backupCorruptedVault(file: File): String? {
        val backupName = "$VAULT_FILE_NAME.corrupt.${System.currentTimeMillis()}.bak"
        val backup = File(file.parentFile, backupName)
        if (file.renameTo(backup)) {
            return backup.name
        }
        val copied = runCatching {
            file.copyTo(backup, overwrite = true)
            true
        }.getOrDefault(false)
        if (!copied) {
            return null
        }
        if (file.delete()) {
            return backup.name
        }
        backup.delete()
        return null
    }

    private fun readVaultLocked(): JSONObject {
        val file = vaultFile()
        if (!file.exists()) return JSONObject()
        val raw = file.readText(StandardCharsets.UTF_8)
        return try {
            JSONObject(raw)
        } catch (err: JSONException) {
            val backupName = backupCorruptedVault(file)
            val detail = if (backupName != null) {
                "凭证库文件已损坏（已备份至 $backupName），请重新保存 WebDAV 密码"
            } else {
                "凭证库文件已损坏且备份失败，已保留原文件未覆写，请检查存储空间后重试"
            }
            throw IllegalStateException(detail, err)
        }
    }

    private fun writeVaultLocked(vault: JSONObject) {
        val target = vaultFile()
        target.parentFile?.mkdirs()
        val tmp = File(target.parentFile, "$VAULT_FILE_NAME.tmp")
        val bytes = vault.toString().toByteArray(StandardCharsets.UTF_8)
        try {
            FileOutputStream(tmp).use { fos ->
                fos.write(bytes)
                fos.flush()
                fos.fd.sync()
            }
            if (!tmp.renameTo(target)) {
                throw IOException("无法原子替换凭证库文件")
            }
        } catch (err: Exception) {
            tmp.delete()
            throw err
        }
    }

    private fun accountStorageKey(account: String): String =
        KeystoreCryptoEnvelope.accountStorageKey(account)

    private fun getOrCreateSecretKeyLocked(): SecretKey {
        val keyStore = KeyStore.getInstance(KEYSTORE_PROVIDER).apply { load(null) }
        val existing = keyStore.getKey(KEY_ALIAS, null)
        if (existing is SecretKey) {
            return existing
        }

        val keyGenerator = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE_PROVIDER)
        val spec = KeyGenParameterSpec.Builder(
            KEY_ALIAS,
            KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT
        )
            .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
            .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
            .setKeySize(256)
            .build()
        keyGenerator.init(spec)
        return keyGenerator.generateKey()
    }

    private fun encryptLocked(plainText: String, accountKey: String): String =
        KeystoreCryptoEnvelope.encryptV2(
            plainText = plainText,
            accountKey = accountKey,
            secretKey = getOrCreateSecretKeyLocked(),
            base64Encode = { bytes -> Base64.encodeToString(bytes, Base64.NO_WRAP) },
        )

    private fun decryptLocked(encoded: String, accountKey: String): DecryptedEnvelope =
        KeystoreCryptoEnvelope.decrypt(
            encoded = encoded,
            accountKey = accountKey,
            secretKey = getOrCreateSecretKeyLocked(),
            base64Decode = { raw -> Base64.decode(raw, Base64.NO_WRAP) },
        )

    private fun removeLegacyKeyLocked(key: String) {
        val prefs = legacyPrefs()
        if (!prefs.contains(key)) {
            return
        }
        if (!prefs.edit().remove(key).commit()) {
            throw IOException("无法清理旧版凭证存储项")
        }
    }

    private fun purgeInvalidatedEntryLocked(vault: JSONObject, key: String) {
        if (vault.has(key)) {
            vault.remove(key)
            writeVaultLocked(vault)
        }
        removeLegacyKeyLocked(key)
    }

    @Command
    fun setPassword(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(SetPasswordArgs::class.java)
            if (args.account.isBlank()) {
                invoke.reject("Account identifier cannot be empty")
                return
            }
            val key = accountStorageKey(args.account)
            synchronized(vaultLock) {
                val cipherText = encryptLocked(args.password, key)
                val vault = readVaultLocked()
                vault.put(key, cipherText)
                writeVaultLocked(vault)
                removeLegacyKeyLocked(key)
            }
            val ret = JSObject()
            ret.put("ok", true)
            invoke.resolve(ret)
        } catch (err: Exception) {
            invoke.reject("Android Keystore 写入凭证失败: ${err.message ?: err.javaClass.simpleName}")
        }
    }

    @Command
    fun getPassword(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(AccountArgs::class.java)
            val ret = JSObject()
            if (args.account.isBlank()) {
                invoke.resolve(ret)
                return
            }
            val key = accountStorageKey(args.account)
            synchronized(vaultLock) {
                val vault = readVaultLocked()
                var encoded = vault.optString(key, "").takeIf { it.isNotEmpty() }
                var fromLegacy = false
                if (encoded == null) {
                    encoded = legacyPrefs().getString(key, null)
                    fromLegacy = encoded != null
                }
                if (encoded != null) {
                    try {
                        val decrypted = decryptLocked(encoded, key)
                        ret.put("password", decrypted.plainText)
                        if (fromLegacy || decrypted.needsMigrationToV2) {
                            val upgraded = if (decrypted.needsMigrationToV2) {
                                encryptLocked(decrypted.plainText, key)
                            } else {
                                encoded
                            }
                            vault.put(key, upgraded)
                            writeVaultLocked(vault)
                        }
                        if (legacyPrefs().contains(key)) {
                            removeLegacyKeyLocked(key)
                        }
                    } catch (_: KeyPermanentlyInvalidatedException) {
                        purgeInvalidatedEntryLocked(vault, key)
                    } catch (_: AEADBadTagException) {
                        purgeInvalidatedEntryLocked(vault, key)
                    } catch (_: CorruptedCiphertextException) {
                        purgeInvalidatedEntryLocked(vault, key)
                    }
                }
            }
            invoke.resolve(ret)
        } catch (err: Exception) {
            invoke.reject("Android Keystore 读取凭证失败: ${err.message ?: err.javaClass.simpleName}")
        }
    }

    @Command
    fun deletePassword(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(AccountArgs::class.java)
            if (args.account.isNotBlank()) {
                val key = accountStorageKey(args.account)
                synchronized(vaultLock) {
                    val vault = readVaultLocked()
                    if (vault.has(key)) {
                        vault.remove(key)
                        writeVaultLocked(vault)
                    }
                    removeLegacyKeyLocked(key)
                }
            }
            val ret = JSObject()
            ret.put("ok", true)
            invoke.resolve(ret)
        } catch (err: Exception) {
            invoke.reject("Android Keystore 删除凭证失败: ${err.message ?: err.javaClass.simpleName}")
        }
    }
}
