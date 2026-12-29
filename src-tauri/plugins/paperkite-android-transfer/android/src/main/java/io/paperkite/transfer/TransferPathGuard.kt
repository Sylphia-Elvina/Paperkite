package io.paperkite.transfer

import java.io.File

internal object TransferPathGuard {
    const val DEFAULT_FILENAME = "export.bin"
    const val MAX_FILENAME_LENGTH = 128
    private const val MAX_EXTENSION_LENGTH = 16

    fun sanitizeSuggestedFilename(
        raw: String,
        maxChars: Int = MAX_FILENAME_LENGTH,
        defaultFilename: String = DEFAULT_FILENAME
    ): String {
        val stripped = buildString(raw.length) {
            for (ch in raw) {
                if (ch.code < 0x20 || ch.code == 0x7F) continue
                if (ch == '/' || ch == '\\') {
                    append('_')
                } else {
                    append(ch)
                }
            }
        }
        var cleaned = stripped.trim { it.isWhitespace() || it == '.' }
        while (cleaned.contains("..")) {
            cleaned = cleaned.replace("..", "_")
        }
        cleaned = cleaned.trim { it.isWhitespace() || it == '.' }
        cleaned = truncateFilenamePreservingExtension(cleaned, maxChars)
            .trim { it.isWhitespace() || it == '.' }
        return cleaned.ifEmpty { defaultFilename }
    }

    fun truncateFilenamePreservingExtension(name: String, maxChars: Int): String {
        if (name.length <= maxChars) return name
        val dotIdx = name.lastIndexOf('.')
        val ext = if (dotIdx > 0 && dotIdx < name.length - 1) name.substring(dotIdx) else ""
        return if (ext.isNotEmpty() && ext.length <= MAX_EXTENSION_LENGTH && ext.length < maxChars - 1) {
            val stemBudget = maxChars - ext.length
            val stem = truncateSafelyUtf16(name.substring(0, dotIdx), stemBudget).trimEnd('.', ' ')
            if (stem.isEmpty()) truncateSafelyUtf16(name, maxChars) else stem + ext
        } else {
            truncateSafelyUtf16(name, maxChars)
        }
    }

    fun truncateSafelyUtf16(text: String, maxChars: Int): String {
        if (text.length <= maxChars) return text
        if (maxChars <= 0) return ""
        var end = maxChars
        if (end > 0 && Character.isHighSurrogate(text[end - 1])) {
            end -= 1
        }
        return text.substring(0, end)
    }

    fun resolveCanonicalStagingDir(rawDir: String, allowedDirs: List<File>): File? {
        val canonicalAllowed = canonicalizeDirs(allowedDirs)
        if (canonicalAllowed.isEmpty()) return null
        val canonicalTarget = try {
            File(rawDir).canonicalFile
        } catch (_: Exception) {
            return null
        }
        return canonicalTarget.takeIf { candidate -> canonicalAllowed.any { it == candidate } }
    }

    fun resolveCanonicalStagingFile(rawPath: String, allowedDirs: List<File>): File? {
        val canonicalAllowed = canonicalizeDirs(allowedDirs)
        if (canonicalAllowed.isEmpty()) return null
        val canonicalSource = try {
            File(rawPath).canonicalFile
        } catch (_: Exception) {
            return null
        }
        val parent = canonicalSource.parentFile ?: return null
        if (canonicalAllowed.none { it == parent }) {
            return null
        }
        if (!canonicalSource.exists() || !canonicalSource.isFile || !canonicalSource.canRead()) {
            return null
        }
        return canonicalSource
    }

    private fun canonicalizeDirs(dirs: List<File>): List<File> {
        return dirs.mapNotNull { dir ->
            try {
                dir.canonicalFile
            } catch (_: Exception) {
                null
            }
        }.distinct()
    }
}
