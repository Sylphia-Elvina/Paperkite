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
    private val navState = NavBackState()

    private inner class NavBridge(private val componentActivity: ComponentActivity) {
        @JavascriptInterface
        fun setBackInterceptEnabled(enabled: Boolean) {
            componentActivity.runOnUiThread {
                if (componentActivity.isFinishing || componentActivity.isDestroyed) {
                    return@runOnUiThread
                }
                navState.setInterceptEnabled(enabled)?.let { effective ->
                    backCallback?.isEnabled = effective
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
            navState.reset()
            webView.addJavascriptInterface(NavBridge(componentActivity), "__paperkiteAndroidNav")
            val callback = object : OnBackPressedCallback(false) {
                override fun handleOnBackPressed() {
                    if (componentActivity.isFinishing || componentActivity.isDestroyed) {
                        return
                    }
                    if (!navState.tryBeginDispatch()) {
                        return
                    }
                    webView.evaluateJavascript(
                        "(function(){try{return !!(window.__paperkiteHandleBack && window.__paperkiteHandleBack());}catch(e){return false;}})()"
                    ) { result ->
                        val restoreEnabled = navState.finishDispatch()
                        if (componentActivity.isFinishing || componentActivity.isDestroyed) {
                            return@evaluateJavascript
                        }
                        if (result != "true") {
                            isEnabled = false
                            componentActivity.onBackPressedDispatcher.onBackPressed()
                            if (!componentActivity.isFinishing && !componentActivity.isDestroyed) {
                                isEnabled = restoreEnabled
                            }
                        } else {
                            isEnabled = restoreEnabled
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
                            navState.setInterceptEnabled(true)?.let { effective ->
                                backCallback?.isEnabled = effective
                            }
                        }
                        "false" -> {
                            navState.setInterceptEnabled(false)?.let { effective ->
                                backCallback?.isEnabled = effective
                            }
                        }
                    }
                }
            }
        }
    }
}
