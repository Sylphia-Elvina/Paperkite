package io.paperkite.keystore

import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

internal class CorruptedCiphertextException(message: String, cause: Throwable? = null) :
    IllegalStateException(message, cause)

internal data class DecryptedEnvelope(
    val plainText: String,
    val needsMigrationToV2: Boolean,
)

internal object KeystoreCryptoEnvelope {
    const val V2_PREFIX = "v2:"
    const val TRANSFORMATION = "AES/GCM/NoPadding"
    const val GCM_TAG_BITS = 128
    const val GCM_IV_BYTES = 12
    const val GCM_TAG_BYTES = GCM_TAG_BITS / 8

    fun accountStorageKey(account: String): String {
        val digest = MessageDigest.getInstance("SHA-256")
            .digest(account.trim().toByteArray(StandardCharsets.UTF_8))
        return "acct_" + digest.joinToString("") { "%02x".format(it) }
    }

    fun buildAad(accountKey: String): ByteArray =
        "paperkite-keystore:v2:$accountKey".toByteArray(StandardCharsets.UTF_8)

    fun encryptV2(
        plainText: String,
        accountKey: String,
        secretKey: SecretKey,
        base64Encode: (ByteArray) -> String,
        cipherFactory: () -> Cipher = { Cipher.getInstance(TRANSFORMATION) },
    ): String {
        val cipher = cipherFactory()
        cipher.init(Cipher.ENCRYPT_MODE, secretKey)
        val iv = cipher.iv
        if (iv == null || iv.size != GCM_IV_BYTES) {
            throw IllegalStateException("Unexpected keystore GCM IV length: ${iv?.size ?: -1}")
        }
        cipher.updateAAD(buildAad(accountKey))
        val encrypted = cipher.doFinal(plainText.toByteArray(StandardCharsets.UTF_8))
        val combined = ByteArray(1 + iv.size + encrypted.size)
        combined[0] = iv.size.toByte()
        System.arraycopy(iv, 0, combined, 1, iv.size)
        System.arraycopy(encrypted, 0, combined, 1 + iv.size, encrypted.size)
        return V2_PREFIX + base64Encode(combined)
    }

    fun decrypt(
        encoded: String,
        accountKey: String,
        secretKey: SecretKey,
        base64Decode: (String) -> ByteArray,
        cipherFactory: () -> Cipher = { Cipher.getInstance(TRANSFORMATION) },
    ): DecryptedEnvelope {
        val isV2 = encoded.startsWith(V2_PREFIX)
        val payload = if (isV2) encoded.removePrefix(V2_PREFIX) else encoded
        val combined = try {
            base64Decode(payload)
        } catch (err: IllegalArgumentException) {
            throw CorruptedCiphertextException("Invalid Base64 keystore payload", err)
        }
        if (combined.size < 1 + GCM_IV_BYTES + GCM_TAG_BYTES) {
            throw CorruptedCiphertextException("Corrupted keystore ciphertext payload")
        }
        val ivLen = combined[0].toInt() and 0xFF
        if (ivLen != GCM_IV_BYTES) {
            throw CorruptedCiphertextException("Invalid keystore IV length: $ivLen")
        }
        val iv = combined.copyOfRange(1, 1 + ivLen)
        val cipherBytes = combined.copyOfRange(1 + ivLen, combined.size)
        if (cipherBytes.size < GCM_TAG_BYTES) {
            throw CorruptedCiphertextException("Truncated keystore GCM tag")
        }

        val cipher = cipherFactory()
        cipher.init(Cipher.DECRYPT_MODE, secretKey, GCMParameterSpec(GCM_TAG_BITS, iv))
        if (isV2) {
            cipher.updateAAD(buildAad(accountKey))
        }
        val plainBytes = cipher.doFinal(cipherBytes)
        return DecryptedEnvelope(
            plainText = String(plainBytes, StandardCharsets.UTF_8),
            needsMigrationToV2 = !isV2,
        )
    }
}
