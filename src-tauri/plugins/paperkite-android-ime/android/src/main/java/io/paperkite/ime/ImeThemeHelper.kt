package io.paperkite.ime

import kotlin.math.roundToInt

internal object ImeThemeHelper {
    const val LIGHT_SURFACE_COLOR: Int = 0xFFFFFFFF.toInt()
    const val PAPER_SURFACE_COLOR: Int = 0xFFFBF6EC.toInt()
    const val DARK_SURFACE_COLOR: Int = 0xFF18191B.toInt()

    data class ThemeAppearance(
        val color: Int,
        val isDark: Boolean,
        val lightStatusBars: Boolean,
        val lightNavigationBars: Boolean
    )

    fun resolveTheme(theme: String?): ThemeAppearance {
        return when (theme?.trim()?.trim('"')) {
            "dark" -> ThemeAppearance(
                color = DARK_SURFACE_COLOR,
                isDark = true,
                lightStatusBars = false,
                lightNavigationBars = false
            )
            "paper" -> ThemeAppearance(
                color = PAPER_SURFACE_COLOR,
                isDark = false,
                lightStatusBars = true,
                lightNavigationBars = true
            )
            else -> ThemeAppearance(
                color = LIGHT_SURFACE_COLOR,
                isDark = false,
                lightStatusBars = true,
                lightNavigationBars = true
            )
        }
    }

    fun pxToDpNonNegative(px: Int, density: Float): Int {
        if (px <= 0) return 0
        val safeDensity = if (density.isFinite() && density > 0f) density else 1f
        return (px / safeDensity).roundToInt().coerceAtLeast(0)
    }
}
