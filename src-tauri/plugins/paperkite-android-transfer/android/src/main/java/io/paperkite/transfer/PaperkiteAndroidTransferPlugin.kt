package io.paperkite.transfer

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import androidx.activity.result.ActivityResult
import app.tauri.annotation.ActivityCallback
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.io.FileInputStream
import java.io.FileOutputStream
import java.util.UUID
import java.util.concurrent.Executors

@InvokeArg
class SaveFileFromPathArgs {
    var sourcePath: String = ""
    var suggestedFilename: String = ""
    var mimeType: String = "application/octet-stream"
}

@InvokeArg
class PickImportFileToStagingArgs {
    var stagingDir: String = ""
    var mimeTypes: Array<String>? = null
    var maxBytes: Long = 180L * 1024L * 1024L
}

@TauriPlugin
class PaperkiteAndroidTransferPlugin(private val activity: Activity) : Plugin(activity) {

    companion object {
        private const val DEFAULT_MIME_TYPE = "application/octet-stream"
        private const val DEFAULT_FILENAME = "export.bin"
        private const val STAGING_DIR_NAME = "exports-staging"
        private const val MAX_FILENAME_LENGTH = 128
        private const val COPY_BUFFER_SIZE = 64 * 1024
        private const val DEFAULT_MAX_IMPORT_BYTES = 180L * 1024L * 1024L
        private const val MAX_IMPORT_BYTES_HARD_CAP = 180L * 1024L * 1024L
        private const val PREFS_NAME = "paperkite_transfer_pending"
        private const val KEY_PENDING_EXPORT_SOURCE_PATH = "pending_export_source_path"
        private const val KEY_PENDING_IMPORT_STAGING_DIR = "pending_import_staging_dir"
        private const val KEY_PENDING_IMPORT_MAX_BYTES = "pending_import_max_bytes"
    }

    private data class PendingImportMeta(
        val stagingDir: String,
        val maxBytes: Long
    )

    private class ImportSizeLimitExceededException : Exception()

    private val pendingLock = Any()
    private var pendingSourcePath: String? = null

    private val pendingImportLock = Any()
    private var pendingImport: PendingImportMeta? = null

    private val ioExecutor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "paperkite-transfer-io").apply { isDaemon = true }
    }

    private fun pendingPrefs() = activity.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    @Command
    fun saveFileFromPath(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(SaveFileFromPathArgs::class.java)
        } catch (err: Exception) {
            invoke.reject("解析导出参数失败: ${err.message ?: err.javaClass.simpleName}")
            return
        }

        val sourcePath = args.sourcePath.trim()
        if (sourcePath.isEmpty()) {
            invoke.reject("导出源文件路径不能为空")
            return
        }

        val sourceFile = resolveAllowedStagingFile(sourcePath)
            ?: run {
                invoke.reject("导出源文件不在受控暂存目录内或不可读")
                return
            }

        val resolvedMime = args.mimeType.trim().ifEmpty { DEFAULT_MIME_TYPE }
        val resolvedFilename = sanitizeSuggestedFilename(
            args.suggestedFilename.trim().ifEmpty { sourceFile.name }
        )

        val absoluteSourcePath = sourceFile.path
        val reserved = synchronized(pendingLock) {
            if (pendingSourcePath != null) {
                false
            } else {
                pendingSourcePath = absoluteSourcePath
                pendingPrefs()
                    .edit()
                    .putString(KEY_PENDING_EXPORT_SOURCE_PATH, absoluteSourcePath)
                    .commit()
                true
            }
        }
        if (!reserved) {
            invoke.reject("已有正在进行的导出保存请求，请先完成或取消当前操作")
            return
        }

        val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = resolvedMime
            putExtra(Intent.EXTRA_TITLE, resolvedFilename)
        }

        try {
            startActivityForResult(invoke, intent, "onSaveDocumentResult")
        } catch (err: Exception) {
            clearPendingExportIfMatches(absoluteSourcePath)
            invoke.reject("无法打开系统保存面板: ${err.message ?: err.javaClass.simpleName}")
        }
    }

    @ActivityCallback
    fun onSaveDocumentResult(invoke: Invoke, result: ActivityResult) {
        val sourcePath = takePendingExportSourcePath()

        val targetUri = result.data?.data
        if (result.resultCode != Activity.RESULT_OK || targetUri == null) {
            val ret = JSObject()
            ret.put("saved", false)
            ret.put("cancelled", true)
            invoke.resolve(ret)
            return
        }

        if (sourcePath.isNullOrBlank()) {
            deletePartialDocumentQuietly(targetUri)
            invoke.reject("未找到待导出的源文件路径")
            return
        }

        try {
            ioExecutor.execute {
                val sourceFile = resolveAllowedStagingFile(sourcePath)
                    ?: run {
                        deletePartialDocumentQuietly(targetUri)
                        invoke.reject("导出源文件不在受控暂存目录内或不可读")
                        return@execute
                    }

                try {
                    val outputStream = activity.contentResolver.openOutputStream(targetUri, "wt")
                        ?: run {
                            deletePartialDocumentQuietly(targetUri)
                            invoke.reject("无法打开目标文件写入流")
                            return@execute
                        }

                    val buffer = ByteArray(COPY_BUFFER_SIZE)
                    FileInputStream(sourceFile).use { input ->
                        outputStream.use { output ->
                            while (true) {
                                val read = input.read(buffer)
                                if (read < 0) break
                                if (read > 0) {
                                    output.write(buffer, 0, read)
                                }
                            }
                            output.flush()
                        }
                    }

                    val displayName = queryDisplayName(targetUri)
                    val ret = JSObject()
                    ret.put("saved", true)
                    ret.put("cancelled", false)
                    if (displayName != null) {
                        ret.put("displayName", displayName)
                    }
                    ret.put("uri", targetUri.toString())
                    invoke.resolve(ret)
                } catch (err: Exception) {
                    deletePartialDocumentQuietly(targetUri)
                    invoke.reject("写入导出文件失败: ${err.message ?: err.javaClass.simpleName}")
                }
            }
        } catch (err: Exception) {
            deletePartialDocumentQuietly(targetUri)
            invoke.reject("调度导出写入任务失败: ${err.message ?: err.javaClass.simpleName}")
        }
    }

    @Command
    fun pickImportFileToStaging(invoke: Invoke) {
        val args = try {
            invoke.parseArgs(PickImportFileToStagingArgs::class.java)
        } catch (err: Exception) {
            invoke.reject("解析导入参数失败: ${err.message ?: err.javaClass.simpleName}")
            return
        }

        val rawStagingDir = args.stagingDir.trim()
        if (rawStagingDir.isEmpty()) {
            invoke.reject("导入暂存目录不能为空")
            return
        }

        val canonicalStagingDir = resolveAndEnsureAllowedStagingDir(rawStagingDir)
            ?: run {
                invoke.reject("导入暂存目录不在受控范围内或不可写")
                return
            }

        if (args.maxBytes <= 0L) {
            invoke.reject("导入文件体积上限必须大于 0")
            return
        }
        val effectiveMaxBytes = minOf(args.maxBytes, MAX_IMPORT_BYTES_HARD_CAP)
        val meta = PendingImportMeta(
            stagingDir = canonicalStagingDir.path,
            maxBytes = effectiveMaxBytes
        )

        val reserved = synchronized(pendingImportLock) {
            if (pendingImport != null) {
                false
            } else {
                pendingImport = meta
                pendingPrefs()
                    .edit()
                    .putString(KEY_PENDING_IMPORT_STAGING_DIR, meta.stagingDir)
                    .putLong(KEY_PENDING_IMPORT_MAX_BYTES, meta.maxBytes)
                    .commit()
                true
            }
        }
        if (!reserved) {
            invoke.reject("已有正在进行的导入选文件请求，请先完成或取消当前操作")
            return
        }

        val cleanedMimes = args.mimeTypes
            ?.map { it.trim() }
            ?.filter { it.isNotEmpty() }
            ?.distinct()
            .orEmpty()

        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            when {
                cleanedMimes.size == 1 -> {
                    type = cleanedMimes[0]
                }
                cleanedMimes.size > 1 -> {
                    type = "*/*"
                    putExtra(Intent.EXTRA_MIME_TYPES, cleanedMimes.toTypedArray())
                }
                else -> {
                    type = "*/*"
                }
            }
        }

        try {
            startActivityForResult(invoke, intent, "onPickImportDocumentResult")
        } catch (err: Exception) {
            clearPendingImportIfMatches(meta.stagingDir)
            invoke.reject("无法打开系统文件选择面板: ${err.message ?: err.javaClass.simpleName}")
        }
    }

    @ActivityCallback
    fun onPickImportDocumentResult(invoke: Invoke, result: ActivityResult) {
        val meta = takePendingImportMeta()

        val sourceUri = result.data?.data
        if (result.resultCode != Activity.RESULT_OK || sourceUri == null) {
            val ret = JSObject()
            ret.put("picked", false)
            ret.put("cancelled", true)
            invoke.resolve(ret)
            return
        }

        if (meta == null || meta.stagingDir.isBlank()) {
            invoke.reject("未找到待导入的目标暂存目录")
            return
        }

        val effectiveMaxBytes = if (meta.maxBytes <= 0L) {
            DEFAULT_MAX_IMPORT_BYTES
        } else {
            minOf(meta.maxBytes, MAX_IMPORT_BYTES_HARD_CAP)
        }

        try {
            ioExecutor.execute {
                val canonicalStagingDir = resolveAndEnsureAllowedStagingDir(meta.stagingDir)
                    ?: run {
                        invoke.reject("导入暂存目录不在受控范围内或不可写")
                        return@execute
                    }

                val outFile = File(canonicalStagingDir, "import_${UUID.randomUUID()}.tmp")
                try {
                    val inputStream = activity.contentResolver.openInputStream(sourceUri)
                        ?: run {
                            invoke.reject("无法打开所选文件读取流")
                            return@execute
                        }

                    var totalBytes = 0L
                    val buffer = ByteArray(COPY_BUFFER_SIZE)
                    inputStream.use { input ->
                        FileOutputStream(outFile).use { output ->
                            while (true) {
                                val read = input.read(buffer)
                                if (read < 0) break
                                if (read > 0) {
                                    totalBytes += read.toLong()
                                    if (totalBytes > effectiveMaxBytes) {
                                        throw ImportSizeLimitExceededException()
                                    }
                                    output.write(buffer, 0, read)
                                }
                            }
                            output.flush()
                            output.fd.sync()
                        }
                    }

                    val displayName = queryDisplayName(sourceUri)
                    val ret = JSObject()
                    ret.put("picked", true)
                    ret.put("cancelled", false)
                    ret.put("stagingPath", outFile.path)
                    if (displayName != null) {
                        ret.put("displayName", displayName)
                    }
                    ret.put("sizeBytes", totalBytes)
                    invoke.resolve(ret)
                } catch (_: ImportSizeLimitExceededException) {
                    deleteFileQuietly(outFile)
                    invoke.reject("所选文件体积超出安全上限，无法导入")
                } catch (err: Exception) {
                    deleteFileQuietly(outFile)
                    invoke.reject("读取所选导入文件失败: ${err.message ?: err.javaClass.simpleName}")
                }
            }
        } catch (err: Exception) {
            invoke.reject("调度导入读取任务失败: ${err.message ?: err.javaClass.simpleName}")
        }
    }

    private fun takePendingExportSourcePath(): String? {
        return synchronized(pendingLock) {
            val fromMemory = pendingSourcePath
            pendingSourcePath = null
            val prefs = pendingPrefs()
            val fromPrefs = prefs.getString(KEY_PENDING_EXPORT_SOURCE_PATH, null)
            prefs.edit().remove(KEY_PENDING_EXPORT_SOURCE_PATH).commit()
            fromMemory ?: fromPrefs
        }
    }

    private fun clearPendingExportIfMatches(expectedPath: String) {
        synchronized(pendingLock) {
            if (pendingSourcePath == expectedPath) {
                pendingSourcePath = null
                pendingPrefs().edit().remove(KEY_PENDING_EXPORT_SOURCE_PATH).commit()
            }
        }
    }

    private fun takePendingImportMeta(): PendingImportMeta? {
        return synchronized(pendingImportLock) {
            val fromMemory = pendingImport
            pendingImport = null
            val prefs = pendingPrefs()
            val prefDir = prefs.getString(KEY_PENDING_IMPORT_STAGING_DIR, null)
            val prefMaxBytes = prefs.getLong(KEY_PENDING_IMPORT_MAX_BYTES, DEFAULT_MAX_IMPORT_BYTES)
            prefs.edit()
                .remove(KEY_PENDING_IMPORT_STAGING_DIR)
                .remove(KEY_PENDING_IMPORT_MAX_BYTES)
                .commit()
            fromMemory ?: prefDir?.takeIf { it.isNotBlank() }?.let {
                PendingImportMeta(stagingDir = it, maxBytes = prefMaxBytes)
            }
        }
    }

    private fun clearPendingImportIfMatches(expectedStagingDir: String) {
        synchronized(pendingImportLock) {
            if (pendingImport?.stagingDir == expectedStagingDir) {
                pendingImport = null
                pendingPrefs().edit()
                    .remove(KEY_PENDING_IMPORT_STAGING_DIR)
                    .remove(KEY_PENDING_IMPORT_MAX_BYTES)
                    .commit()
            }
        }
    }

    private fun resolveAndEnsureAllowedStagingDir(rawDir: String): File? {
        val canonicalTarget = try {
            File(rawDir).canonicalFile
        } catch (_: Exception) {
            return null
        }
        val allowed = allowedStagingDirs().any { it == canonicalTarget }
        if (!allowed) {
            return null
        }
        if (!canonicalTarget.exists()) {
            if (!canonicalTarget.mkdirs() && !canonicalTarget.exists()) {
                return null
            }
        }
        if (!canonicalTarget.isDirectory || !canonicalTarget.canWrite()) {
            return null
        }
        return canonicalTarget
    }

    private fun deleteFileQuietly(file: File) {
        try {
            if (file.exists()) {
                file.delete()
            }
        } catch (_: Exception) {
            // Best-effort cleanup so original import failure is preserved
        }
    }

    private fun allowedStagingDirs(): List<File> {
        val candidates = mutableListOf<File>()
        candidates.add(File(activity.filesDir, STAGING_DIR_NAME))
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.N) {
            candidates.add(File(activity.dataDir, STAGING_DIR_NAME))
        }
        activity.applicationInfo?.dataDir?.takeIf { it.isNotBlank() }?.let { dataDir ->
            candidates.add(File(File(dataDir), STAGING_DIR_NAME))
        }
        candidates.add(File(activity.cacheDir, STAGING_DIR_NAME))
        return candidates.mapNotNull { dir ->
            try {
                dir.canonicalFile
            } catch (_: Exception) {
                null
            }
        }.distinct()
    }

    private fun resolveAllowedStagingFile(rawPath: String): File? {
        val canonicalSource = try {
            File(rawPath).canonicalFile
        } catch (_: Exception) {
            return null
        }
        val parent = canonicalSource.parentFile ?: return null
        val allowed = allowedStagingDirs().any { it == parent }
        if (!allowed) {
            return null
        }
        if (!canonicalSource.exists() || !canonicalSource.isFile || !canonicalSource.canRead()) {
            return null
        }
        return canonicalSource
    }

    private fun sanitizeSuggestedFilename(raw: String): String {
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
        var cleaned = stripped
        while (cleaned.contains("..")) {
            cleaned = cleaned.replace("..", "_")
        }
        cleaned = cleaned.trim().trim('.')
        cleaned = truncateFilenamePreservingExtension(cleaned, MAX_FILENAME_LENGTH).trim()
        return cleaned.ifEmpty { DEFAULT_FILENAME }
    }

    private fun truncateFilenamePreservingExtension(name: String, maxChars: Int): String {
        if (name.length <= maxChars) return name
        val dotIdx = name.lastIndexOf('.')
        val ext = if (dotIdx > 0 && dotIdx < name.length - 1) name.substring(dotIdx) else ""
        return if (ext.isNotEmpty() && ext.length <= 16 && ext.length < maxChars - 1) {
            val stemBudget = maxChars - ext.length
            val stem = truncateSafelyUtf16(name.substring(0, dotIdx), stemBudget).trimEnd('.', ' ')
            if (stem.isEmpty()) truncateSafelyUtf16(name, maxChars) else stem + ext
        } else {
            truncateSafelyUtf16(name, maxChars)
        }
    }

    private fun truncateSafelyUtf16(text: String, maxChars: Int): String {
        if (text.length <= maxChars) return text
        if (maxChars <= 0) return ""
        var end = maxChars
        if (end > 0 && Character.isHighSurrogate(text[end - 1])) {
            end -= 1
        }
        return text.substring(0, end)
    }

    private fun deletePartialDocumentQuietly(uri: Uri) {
        try {
            DocumentsContract.deleteDocument(activity.contentResolver, uri)
        } catch (_: Exception) {
            // Best-effort cleanup so original export failure is preserved
        }
    }

    private fun queryDisplayName(uri: Uri): String? {
        return try {
            activity.contentResolver.query(
                uri,
                arrayOf(OpenableColumns.DISPLAY_NAME),
                null,
                null,
                null
            )?.use { cursor ->
                val index = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (index >= 0 && cursor.moveToFirst() && !cursor.isNull(index)) {
                    cursor.getString(index)?.takeIf { it.isNotBlank() }
                } else {
                    null
                }
            }
        } catch (_: Exception) {
            null
        }
    }
}
