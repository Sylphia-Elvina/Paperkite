package io.paperkite.nav

import android.app.Activity
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.activity.ComponentActivity
import androidx.activity.OnBackPressedCallback
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Plugin

@TauriPlugin
class PaperkiteAndroidNavPlugin(private val activity: Activity) : Plugin(activity) {
    private var backCallback: OnBackPressedCallback? = null
    private var desiredInterceptEnabled: Boolean = false
    private var handlingBack: Boolean = false

    private inner class NavBridge(private val componentActivity: ComponentActivity) {
        @JavascriptInterface
        fun setBackInterceptEnabled(enabled: Boolean) {
            componentActivity.runOnUiThread {
                if (componentActivity.isFinishing || componentActivity.isDestroyed) {
                    return@runOnUiThread
                }
                desiredInterceptEnabled = enabled
                if (!handlingBack) {
                    backCallback?.isEnabled = enabled
                }
            }
        }
    }

    override fun load(webView: WebView) {
        super.load(webView)
        val componentActivity = activity as? ComponentActivity ?: return
        componentActivity.runOnUiThread {
            if (componentActivity.isFinishing || componentActivity.isDestroyed) {
                return@runOnUiThread
            }
            backCallback?.remove()
            desiredInterceptEnabled = false
            handlingBack = false
            webView.addJavascriptInterface(NavBridge(componentActivity), "__paperkiteAndroidNav")
            val callback = object : OnBackPressedCallback(false) {
                override fun handleOnBackPressed() {
                    if (componentActivity.isFinishing || componentActivity.isDestroyed) {
                        return
                    }
                    if (handlingBack) {
                        return
                    }
                    handlingBack = true
                    webView.evaluateJavascript(
                        "(function(){try{return !!(window.__paperkiteHandleBack && window.__paperkiteHandleBack());}catch(e){return false;}})()"
                    ) { result ->
                        handlingBack = false
                        if (componentActivity.isFinishing || componentActivity.isDestroyed) {
                            return@evaluateJavascript
                        }
                        if (result != "true") {
                            isEnabled = false
                            componentActivity.onBackPressedDispatcher.onBackPressed()
                            if (!componentActivity.isFinishing && !componentActivity.isDestroyed) {
                                isEnabled = desiredInterceptEnabled
                            }
                        } else {
                            isEnabled = desiredInterceptEnabled
                        }
                    }
                }
            }
            backCallback = callback
            componentActivity.onBackPressedDispatcher.addCallback(componentActivity, callback)

            webView.post {
                if (componentActivity.isFinishing || componentActivity.isDestroyed) {
                    return@post
                }
                webView.evaluateJavascript(
                    "(function(){try{return typeof window.__paperkiteHasActiveBackLayer==='function'?!!window.__paperkiteHasActiveBackLayer():null;}catch(e){return null;}})()"
                ) { result ->
                    if (componentActivity.isFinishing || componentActivity.isDestroyed) {
                        return@evaluateJavascript
                    }
                    when (result) {
                        "true" -> {
                            desiredInterceptEnabled = true
                            if (!handlingBack) {
                                backCallback?.isEnabled = true
                            }
                        }
                        "false" -> {
                            desiredInterceptEnabled = false
                            if (!handlingBack) {
                                backCallback?.isEnabled = false
                            }
                        }
                    }
                }
            }
        }
    }
}
