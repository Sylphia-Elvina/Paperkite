package io.paperkite.transfer

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class TransferPathGuardTest {

    @get:Rule
    val tempFolder = TemporaryFolder()

    @Test
    fun sanitizeReplacesPathSeparatorsAndCollapsesTraversal() {
        val cleaned = TransferPathGuard.sanitizeSuggestedFilename("../dir\\..\\secret..txt")
        assertFalse(cleaned.contains('/'))
        assertFalse(cleaned.contains('\\'))
        assertFalse(cleaned.contains(".."))
        assertEquals("_dir___secret_txt", cleaned)
    }

    @Test
    fun sanitizeStripsControlCharsAndFallsBackWhenEmpty() {
        assertEquals(
            "report.txt",
            TransferPathGuard.sanitizeSuggestedFilename("\u0000re\nport\u007F.txt")
        )
        assertEquals(
            TransferPathGuard.DEFAULT_FILENAME,
            TransferPathGuard.sanitizeSuggestedFilename("   \u0000...  ")
        )
        assertEquals(
            TransferPathGuard.DEFAULT_FILENAME,
            TransferPathGuard.sanitizeSuggestedFilename("")
        )
    }

    @Test
    fun truncatePreservesExtensionWithinBudget() {
        val name = "a".repeat(200) + ".docx"
        val result = TransferPathGuard.sanitizeSuggestedFilename(name, maxChars = 64)
        assertEquals(64, result.length)
        assertTrue(result.endsWith(".docx"))
    }

    @Test
    fun truncateAvoidsSplittingUtf16SurrogatePair() {
        val emoji = "\uD83D\uDE00" // 2 UTF-16 code units
        val input = "a".repeat(11) + emoji + ".txt" // stem length 13, ext length 4, total 17
        val result = TransferPathGuard.truncateFilenamePreservingExtension(input, maxChars = 16)
        assertTrue(result.endsWith(".txt"))
        val stem = result.removeSuffix(".txt")
        assertEquals("a".repeat(11), stem)
        for (i in result.indices) {
            if (Character.isHighSurrogate(result[i])) {
                assertTrue(i + 1 < result.length && Character.isLowSurrogate(result[i + 1]))
            }
            if (Character.isLowSurrogate(result[i])) {
                assertTrue(i > 0 && Character.isHighSurrogate(result[i - 1]))
            }
        }

        assertEquals("", TransferPathGuard.truncateSafelyUtf16(emoji, 0))
        assertEquals("", TransferPathGuard.truncateSafelyUtf16(emoji, 1))
        assertEquals(emoji, TransferPathGuard.truncateSafelyUtf16(emoji, 2))
    }

    @Test
    fun truncateIgnoresOverlyLongExtension() {
        val name = "a".repeat(20) + "." + "x".repeat(20)
        val result = TransferPathGuard.truncateFilenamePreservingExtension(name, maxChars = 16)
        assertEquals(16, result.length)
        assertEquals("a".repeat(16), result)
    }

    @Test
    fun sanitizeTrimsTrailingDotAfterTruncation() {
        assertEquals("a", TransferPathGuard.sanitizeSuggestedFilename("a.b", maxChars = 2))
        assertEquals(
            "aaaa",
            TransferPathGuard.sanitizeSuggestedFilename("aaaa." + "x".repeat(20), maxChars = 5)
        )
        assertEquals(
            "x",
            TransferPathGuard.sanitizeSuggestedFilename(".x".repeat(10), maxChars = 1)
        )
        assertEquals(
            TransferPathGuard.DEFAULT_FILENAME,
            TransferPathGuard.sanitizeSuggestedFilename("\uD83D\uDE00.txt", maxChars = 1)
        )
    }

    @Test
    fun resolveCanonicalStagingFileAcceptsOnlyDirectReadableFileInsideStaging() {
        val staging = tempFolder.newFolder("exports-staging")
        val insideFile = File(staging, "sample.txt").apply { writeText("ok") }
        val outsideFile = tempFolder.newFile("outside.txt").apply { writeText("nope") }
        val nestedDir = File(staging, "nested").apply { mkdirs() }
        val nestedFile = File(nestedDir, "nested.txt").apply { writeText("nope") }

        val resolved = TransferPathGuard.resolveCanonicalStagingFile(insideFile.path, listOf(staging))
        assertNotNull(resolved)
        assertEquals(insideFile.canonicalFile, resolved)

        val traversalPath = File(staging, "../outside.txt").path
        assertNull(TransferPathGuard.resolveCanonicalStagingFile(traversalPath, listOf(staging)))
        assertNull(TransferPathGuard.resolveCanonicalStagingFile(outsideFile.path, listOf(staging)))
        assertNull(TransferPathGuard.resolveCanonicalStagingFile(nestedFile.path, listOf(staging)))
        assertNull(TransferPathGuard.resolveCanonicalStagingFile(staging.path, listOf(staging)))
        assertNull(TransferPathGuard.resolveCanonicalStagingFile(File(staging, "missing.txt").path, listOf(staging)))
        assertNull(TransferPathGuard.resolveCanonicalStagingFile(insideFile.path + "\u0000", listOf(staging)))
    }

    @Test
    fun resolveCanonicalStagingDirMatchesOnlyAllowedDirectories() {
        val staging = tempFolder.newFolder("exports-staging")
        val other = tempFolder.newFolder("other")
        val traversalToStaging = File(other, "../exports-staging").path

        assertEquals(
            staging.canonicalFile,
            TransferPathGuard.resolveCanonicalStagingDir(traversalToStaging, listOf(staging))
        )
        assertNull(TransferPathGuard.resolveCanonicalStagingDir(other.path, listOf(staging)))
        assertNull(TransferPathGuard.resolveCanonicalStagingDir(File(staging, "sub").path, listOf(staging)))
        assertNull(TransferPathGuard.resolveCanonicalStagingDir(staging.path, emptyList()))
    }
}
