package io.paperkite.nav

import android.app.Activity
import android.view.WindowManager
import android.webkit.WebView
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Plugin

@TauriPlugin
class PaperkiteAndroidNavPlugin(private val activity: Activity) : Plugin(activity) {
    private var backCallback: OnBackPressedCallback? = null

    override fun load(webView: WebView) {
        super.load(webView)
        val componentActivity = activity as? ComponentActivity ?: return
        componentActivity.runOnUiThread {
            @Suppress("DEPRECATION")
            componentActivity.window.setSoftInputMode(
                WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE
            )
            backCallback?.remove()
            val callback = object : OnBackPressedCallback(true) {
                override fun handleOnBackPressed() {
                    webView.evaluateJavascript(
                        "(function(){try{return !!(window.__paperkiteHandleBack && window.__paperkiteHandleBack());}catch(e){return false;}})()"
                    ) { result ->
                        if (result != "true") {
                            isEnabled = false
                            componentActivity.onBackPressedDispatcher.onBackPressed()
                            isEnabled = true
                        }
                    }
                }
            }
            backCallback = callback
            componentActivity.onBackPressedDispatcher.addCallback(componentActivity, callback)
        }
    }
}
