package io.paperkite.keystore

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import java.nio.charset.StandardCharsets
import java.security.SecureRandom
import java.util.Base64
import javax.crypto.AEADBadTagException
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

class KeystoreCryptoEnvelopeTest {

    private fun generateTestKey(): SecretKey {
        val generator = KeyGenerator.getInstance("AES")
        generator.init(256, SecureRandom())
        return generator.generateKey()
    }

    private fun encodeB64(bytes: ByteArray): String = Base64.getEncoder().encodeToString(bytes)
    private fun decodeB64(raw: String): ByteArray = Base64.getDecoder().decode(raw)

    private fun encryptLegacyV1(plainText: String, key: SecretKey): String {
        val iv = ByteArray(KeystoreCryptoEnvelope.GCM_IV_BYTES)
        SecureRandom().nextBytes(iv)
        val cipher = Cipher.getInstance(KeystoreCryptoEnvelope.TRANSFORMATION)
        cipher.init(Cipher.ENCRYPT_MODE, key, GCMParameterSpec(KeystoreCryptoEnvelope.GCM_TAG_BITS, iv))
        val encrypted = cipher.doFinal(plainText.toByteArray(StandardCharsets.UTF_8))
        val combined = ByteArray(1 + iv.size + encrypted.size)
        combined[0] = iv.size.toByte()
        System.arraycopy(iv, 0, combined, 1, iv.size)
        System.arraycopy(encrypted, 0, combined, 1 + iv.size, encrypted.size)
        return encodeB64(combined)
    }

    @Test
    fun encryptAndDecryptV2RoundTrip() {
        val key = generateTestKey()
        val accountKey = KeystoreCryptoEnvelope.accountStorageKey("writer@https://dav.example.com")
        val cipherText = KeystoreCryptoEnvelope.encryptV2("s3cr3t-pass!", accountKey, key, ::encodeB64)

        assertTrue(cipherText.startsWith(KeystoreCryptoEnvelope.V2_PREFIX))
        val decrypted = KeystoreCryptoEnvelope.decrypt(cipherText, accountKey, key, ::decodeB64)
        assertEquals("s3cr3t-pass!", decrypted.plainText)
        assertFalse(decrypted.needsMigrationToV2)
    }

    @Test
    fun v2RejectsCrossAccountAadSubstitution() {
        val key = generateTestKey()
        val accountA = KeystoreCryptoEnvelope.accountStorageKey("alice@https://dav.example.com")
        val accountB = KeystoreCryptoEnvelope.accountStorageKey("bob@https://dav.example.com")
        val cipherText = KeystoreCryptoEnvelope.encryptV2("alice-password", accountA, key, ::encodeB64)

        try {
            KeystoreCryptoEnvelope.decrypt(cipherText, accountB, key, ::decodeB64)
            fail("Expected AEADBadTagException when decrypting with mismatched account AAD")
        } catch (_: AEADBadTagException) {
            // Expected
        }
    }

    @Test
    fun legacyV1DecryptsAndSignalsMigrationToV2() {
        val key = generateTestKey()
        val accountKey = KeystoreCryptoEnvelope.accountStorageKey("legacy@https://dav.example.com")
        val legacyCipher = encryptLegacyV1("old-webdav-secret", key)

        assertFalse(legacyCipher.startsWith(KeystoreCryptoEnvelope.V2_PREFIX))
        val decrypted = KeystoreCryptoEnvelope.decrypt(legacyCipher, accountKey, key, ::decodeB64)
        assertEquals("old-webdav-secret", decrypted.plainText)
        assertTrue(decrypted.needsMigrationToV2)

        val migrated = KeystoreCryptoEnvelope.encryptV2(decrypted.plainText, accountKey, key, ::encodeB64)
        val reDecrypted = KeystoreCryptoEnvelope.decrypt(migrated, accountKey, key, ::decodeB64)
        assertEquals("old-webdav-secret", reDecrypted.plainText)
        assertFalse(reDecrypted.needsMigrationToV2)
    }

    @Test
    fun rejectsNonTwelveByteIvAndTruncatedPayload() {
        val key = generateTestKey()
        val accountKey = KeystoreCryptoEnvelope.accountStorageKey("writer@https://dav.example.com")

        // Wrong IV length byte (8 instead of 12)
        val badIv = ByteArray(1 + 12 + 16)
        badIv[0] = 8
        try {
            KeystoreCryptoEnvelope.decrypt("v2:" + encodeB64(badIv), accountKey, key, ::decodeB64)
            fail("Expected CorruptedCiphertextException for ivLen != 12")
        } catch (_: CorruptedCiphertextException) {
            // Expected
        }

        // Truncated tag (< 16 bytes)
        val truncated = ByteArray(1 + 12 + 10)
        truncated[0] = 12
        try {
            KeystoreCryptoEnvelope.decrypt("v2:" + encodeB64(truncated), accountKey, key, ::decodeB64)
            fail("Expected CorruptedCiphertextException for truncated GCM tag")
        } catch (_: CorruptedCiphertextException) {
            // Expected
        }

        // Invalid Base64
        try {
            KeystoreCryptoEnvelope.decrypt("v2:%%%not-base64%%%", accountKey, key, ::decodeB64)
            fail("Expected CorruptedCiphertextException for invalid Base64")
        } catch (_: CorruptedCiphertextException) {
            // Expected
        }
    }

    @Test
    fun accountStorageKeyNormalizesTrimmedInput() {
        val k1 = KeystoreCryptoEnvelope.accountStorageKey("  user@example.com  ")
        val k2 = KeystoreCryptoEnvelope.accountStorageKey("user@example.com")
        assertEquals(k1, k2)
        assertTrue(k1.startsWith("acct_"))
        assertEquals(5 + 64, k1.length)
    }
}
