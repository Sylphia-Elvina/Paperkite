package io.paperkite.keystore

import android.app.Activity
import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import org.json.JSONObject
import java.io.File
import java.nio.charset.StandardCharsets
import java.security.KeyStore
import java.security.MessageDigest
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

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

    companion object {
        private const val KEYSTORE_PROVIDER = "AndroidKeyStore"
        private const val KEY_ALIAS = "io.paperkite.webdav.master_key"
        private const val LEGACY_PREFS_NAME = "io.paperkite.keystore.vault"
        private const val VAULT_FILE_NAME = "paperkite_keystore_vault.json"
        private const val TRANSFORMATION = "AES/GCM/NoPadding"
        private const val GCM_TAG_BITS = 128
    }

    private fun legacyPrefs() =
        activity.applicationContext.getSharedPreferences(LEGACY_PREFS_NAME, Context.MODE_PRIVATE)

    // Store encrypted credentials in Android's noBackupFilesDir so cloud/ADB backups
    // never copy device-bound keystore ciphertexts without modifying host AndroidManifest.xml.
    private fun vaultFile(): File =
        File(activity.applicationContext.noBackupFilesDir, VAULT_FILE_NAME)

    @Synchronized
    private fun readVault(): JSONObject {
        val file = vaultFile()
        if (!file.exists()) return JSONObject()
        return try {
            JSONObject(file.readText(StandardCharsets.UTF_8))
        } catch (_: Exception) {
            JSONObject()
        }
    }

    @Synchronized
    private fun writeVault(vault: JSONObject) {
        val target = vaultFile()
        target.parentFile?.mkdirs()
        val tmp = File(target.parentFile, "$VAULT_FILE_NAME.tmp")
        tmp.writeText(vault.toString(), StandardCharsets.UTF_8)
        if (!tmp.renameTo(target)) {
            target.writeText(vault.toString(), StandardCharsets.UTF_8)
            tmp.delete()
        }
    }

    private fun accountStorageKey(account: String): String {
        val digest = MessageDigest.getInstance("SHA-256")
            .digest(account.trim().toByteArray(StandardCharsets.UTF_8))
        return "acct_" + digest.joinToString("") { "%02x".format(it) }
    }

    private fun getOrCreateSecretKey(): SecretKey {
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

    private fun encrypt(plainText: String): String {
        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, getOrCreateSecretKey())
        val iv = cipher.iv
        val encrypted = cipher.doFinal(plainText.toByteArray(StandardCharsets.UTF_8))
        val combined = ByteArray(1 + iv.size + encrypted.size)
        combined[0] = iv.size.toByte()
        System.arraycopy(iv, 0, combined, 1, iv.size)
        System.arraycopy(encrypted, 0, combined, 1 + iv.size, encrypted.size)
        return Base64.encodeToString(combined, Base64.NO_WRAP)
    }

    private fun decrypt(encoded: String): String {
        val combined = Base64.decode(encoded, Base64.NO_WRAP)
        if (combined.size < 2) {
            throw IllegalStateException("Corrupted keystore ciphertext payload")
        }
        val ivLen = combined[0].toInt() and 0xFF
        if (combined.size <= 1 + ivLen) {
            throw IllegalStateException("Invalid keystore IV length")
        }
        val iv = combined.copyOfRange(1, 1 + ivLen)
        val cipherBytes = combined.copyOfRange(1 + ivLen, combined.size)

        val cipher = Cipher.getInstance(TRANSFORMATION)
        cipher.init(Cipher.DECRYPT_MODE, getOrCreateSecretKey(), GCMParameterSpec(GCM_TAG_BITS, iv))
        val plainBytes = cipher.doFinal(cipherBytes)
        return String(plainBytes, StandardCharsets.UTF_8)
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
            val cipherText = encrypt(args.password)
            val vault = readVault()
            vault.put(key, cipherText)
            writeVault(vault)
            legacyPrefs().edit().remove(key).apply()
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
            val vault = readVault()
            var encoded = vault.optString(key, "").takeIf { it.isNotEmpty() }
            var fromLegacy = false
            if (encoded == null) {
                encoded = legacyPrefs().getString(key, null)
                fromLegacy = encoded != null
            }
            if (encoded != null) {
                try {
                    val plain = decrypt(encoded)
                    ret.put("password", plain)
                    if (fromLegacy) {
                        vault.put(key, encoded)
                        writeVault(vault)
                        legacyPrefs().edit().remove(key).apply()
                    }
                } catch (_: Exception) {
                    // Clean up undecryptable ciphertext (e.g. after device/keystore reset)
                    vault.remove(key)
                    writeVault(vault)
                    legacyPrefs().edit().remove(key).apply()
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
                val vault = readVault()
                vault.remove(key)
                writeVault(vault)
                legacyPrefs().edit().remove(key).apply()
            }
            val ret = JSObject()
            ret.put("ok", true)
            invoke.resolve(ret)
        } catch (err: Exception) {
            invoke.reject("Android Keystore 删除凭证失败: ${err.message ?: err.javaClass.simpleName}")
        }
    }
}
