package io.paperkite.ime

import android.app.Activity
import android.graphics.Color
import android.graphics.drawable.ColorDrawable
import android.os.Build
import android.view.View
import android.view.WindowManager
import android.webkit.JavascriptInterface
import android.webkit.WebView
import androidx.core.graphics.Insets
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Plugin

@TauriPlugin
class PaperkiteAndroidImePlugin(private val activity: Activity) : Plugin(activity) {
    private var lastDispatchedImeOpen: Boolean? = null
    private var lastAppliedSurfaceColor: Int? = null

    private inner class SurfaceBridge(private val webView: WebView) {
        @JavascriptInterface
        fun setTheme(theme: String?) {
            val color = resolveThemeColor(theme)
            activity.runOnUiThread {
                applySurfaceColor(webView, color)
            }
        }
    }

    override fun load(webView: WebView) {
        super.load(webView)
        activity.runOnUiThread {
            lastDispatchedImeOpen = null
            lastAppliedSurfaceColor = null
            webView.addJavascriptInterface(SurfaceBridge(webView), "__paperkiteAndroidSurface")
            webView.post { syncSurfaceColorFromDom(webView) }

            @Suppress("DEPRECATION")
            activity.window.setSoftInputMode(
                WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE
            )

            // Android 7-10 (API 24-29) relies on legacy SOFT_INPUT_ADJUST_RESIZE directly.
            if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
                return@runOnUiThread
            }

            // Android 11+ (API 30-36, including Android 15/16 enforced edge-to-edge):
            // Drive the WebView host container padding directly from WindowInsetsCompat.Type.ime()
            // and consume the IME inset before forwarding so Chromium WebView never double-offsets.
            WindowCompat.setDecorFitsSystemWindows(activity.window, false)
            val contentView = activity.findViewById<View>(android.R.id.content) ?: return@runOnUiThread

            ViewCompat.setOnApplyWindowInsetsListener(contentView) { view, windowInsets ->
                val imeBottom = windowInsets.getInsets(WindowInsetsCompat.Type.ime()).bottom
                val imeOpen = imeBottom > 0

                if (view.paddingBottom != imeBottom) {
                    view.setPadding(
                        view.paddingLeft,
                        view.paddingTop,
                        view.paddingRight,
                        imeBottom
                    )
                }

                dispatchImeState(webView, imeOpen)

                if (!imeOpen) {
                    return@setOnApplyWindowInsetsListener windowInsets
                }

                val sysBars = windowInsets.getInsets(WindowInsetsCompat.Type.systemBars())
                val navBars = windowInsets.getInsets(WindowInsetsCompat.Type.navigationBars())
                val tappable = windowInsets.getInsets(WindowInsetsCompat.Type.tappableElement())
                val mandatoryGestures = windowInsets.getInsets(
                    WindowInsetsCompat.Type.mandatorySystemGestures()
                )
                val sysGestures = windowInsets.getInsets(WindowInsetsCompat.Type.systemGestures())

                WindowInsetsCompat.Builder(windowInsets)
                    .setInsets(WindowInsetsCompat.Type.ime(), Insets.NONE)
                    .setInsets(
                        WindowInsetsCompat.Type.systemBars(),
                        Insets.of(sysBars.left, sysBars.top, sysBars.right, 0)
                    )
                    .setInsets(
                        WindowInsetsCompat.Type.navigationBars(),
                        Insets.of(navBars.left, navBars.top, navBars.right, 0)
                    )
                    .setInsets(
                        WindowInsetsCompat.Type.tappableElement(),
                        Insets.of(tappable.left, tappable.top, tappable.right, 0)
                    )
                    .setInsets(
                        WindowInsetsCompat.Type.mandatorySystemGestures(),
                        Insets.of(
                            mandatoryGestures.left,
                            mandatoryGestures.top,
                            mandatoryGestures.right,
                            0
                        )
                    )
                    .setInsets(
                        WindowInsetsCompat.Type.systemGestures(),
                        Insets.of(sysGestures.left, sysGestures.top, sysGestures.right, 0)
                    )
                    .build()
            }

            ViewCompat.requestApplyInsets(contentView)
        }
    }

    private fun dispatchImeState(webView: WebView, imeOpen: Boolean) {
        if (lastDispatchedImeOpen == imeOpen) {
            return
        }
        lastDispatchedImeOpen = imeOpen
        syncSurfaceColorFromDom(webView)
        val flag = if (imeOpen) "true" else "false"
        val attr = if (imeOpen) "1" else "0"
        webView.evaluateJavascript(
            "(function(){try{document.documentElement.dataset.paperkiteImeOpen='$attr';if(typeof window.__paperkiteSetImeOpen==='function'){window.__paperkiteSetImeOpen($flag);}}catch(e){}})();",
            null
        )
    }

    private fun resolveThemeColor(theme: String?): Int {
        return when (theme?.trim()?.trim('"')) {
            "dark" -> 0xFF18191B.toInt()
            "paper" -> 0xFFFBF6EC.toInt()
            else -> Color.WHITE
        }
    }

    private fun applySurfaceColor(webView: WebView, color: Int) {
        if (lastAppliedSurfaceColor == color) {
            return
        }
        lastAppliedSurfaceColor = color
        activity.window.setBackgroundDrawable(ColorDrawable(color))
        activity.findViewById<View>(android.R.id.content)?.setBackgroundColor(color)
        webView.setBackgroundColor(color)
    }

    private fun syncSurfaceColorFromDom(webView: WebView) {
        webView.evaluateJavascript(
            "(function(){try{return document.documentElement.dataset.theme||'light';}catch(e){return 'light';}})();"
        ) { raw ->
            val color = resolveThemeColor(raw)
            applySurfaceColor(webView, color)
        }
    }
}
