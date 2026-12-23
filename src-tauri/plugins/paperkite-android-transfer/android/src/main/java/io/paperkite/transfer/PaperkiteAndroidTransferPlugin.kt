package io.paperkite.transfer

import android.app.Activity
import android.content.Intent
import android.net.Uri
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

        val sourceFile = File(sourcePath)
        if (!sourceFile.exists() || !sourceFile.isFile || !sourceFile.canRead()) {
            invoke.reject("导出源文件不存在或不可读: $sourcePath")
            return
        }

        val resolvedMime = args.mimeType.trim().ifEmpty { DEFAULT_MIME_TYPE }
        val resolvedFilename = args.suggestedFilename.trim().ifEmpty {
            sourceFile.name.ifEmpty { DEFAULT_FILENAME }
        }

        val absoluteSourcePath = sourceFile.absolutePath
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
            invoke.reject("未找到待导出的源文件路径")
            return
        }

        val sourceFile = File(sourcePath)
        if (!sourceFile.exists() || !sourceFile.isFile || !sourceFile.canRead()) {
            invoke.reject("导出源文件不存在或不可读: $sourcePath")
            return
        }

        try {
            val outputStream = activity.contentResolver.openOutputStream(targetUri, "wt")
                ?: run {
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
            invoke.reject("写入导出文件失败: ${err.message ?: err.javaClass.simpleName}")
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
