package io.paperkite.transfer

import android.app.Activity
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

@InvokeArg
class SaveFileFromPathArgs {
    var sourcePath: String = ""
    var suggestedFilename: String = ""
    var mimeType: String = "application/octet-stream"
}

@TauriPlugin
class PaperkiteAndroidTransferPlugin(private val activity: Activity) : Plugin(activity) {

    companion object {
        private const val DEFAULT_MIME_TYPE = "application/octet-stream"
        private const val DEFAULT_FILENAME = "export.bin"
        private const val STAGING_DIR_NAME = "exports-staging"
        private const val MAX_FILENAME_LENGTH = 128
    }

    private val pendingLock = Any()
    private var pendingSourcePath: String? = null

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
            synchronized(pendingLock) {
                if (pendingSourcePath == absoluteSourcePath) {
                    pendingSourcePath = null
                }
            }
            invoke.reject("无法打开系统保存面板: ${err.message ?: err.javaClass.simpleName}")
        }
    }

    @ActivityCallback
    fun onSaveDocumentResult(invoke: Invoke, result: ActivityResult) {
        val sourcePath = synchronized(pendingLock) {
            val current = pendingSourcePath
            pendingSourcePath = null
            current
        }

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

        val sourceFile = resolveAllowedStagingFile(sourcePath)
            ?: run {
                deletePartialDocumentQuietly(targetUri)
                invoke.reject("导出源文件不在受控暂存目录内或不可读")
                return
            }

        try {
            val outputStream = activity.contentResolver.openOutputStream(targetUri, "wt")
                ?: run {
                    deletePartialDocumentQuietly(targetUri)
                    invoke.reject("无法打开目标文件写入流")
                    return
                }

            FileInputStream(sourceFile).use { input ->
                outputStream.use { output ->
                    input.copyTo(output)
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
