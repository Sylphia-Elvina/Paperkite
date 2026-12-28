package io.paperkite.ime

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ImeThemeHelperTest {

    @Test
    fun resolveThemeHandlesAllSupportedThemesAndQuotes() {
        val light = ImeThemeHelper.resolveTheme("light")
        assertEquals(ImeThemeHelper.LIGHT_SURFACE_COLOR, light.color)
        assertFalse(light.isDark)
        assertTrue(light.lightStatusBars)
        assertTrue(light.lightNavigationBars)

        val paper = ImeThemeHelper.resolveTheme(" \"paper\" ")
        assertEquals(ImeThemeHelper.PAPER_SURFACE_COLOR, paper.color)
        assertFalse(paper.isDark)
        assertTrue(paper.lightStatusBars)
        assertTrue(paper.lightNavigationBars)

        val dark = ImeThemeHelper.resolveTheme("\"dark\"")
        assertEquals(ImeThemeHelper.DARK_SURFACE_COLOR, dark.color)
        assertTrue(dark.isDark)
        assertFalse(dark.lightStatusBars)
        assertFalse(dark.lightNavigationBars)
    }

    @Test
    fun resolveThemeFallsBackToLightForNullOrUnknownValues() {
        for (input in listOf(null, "", "   ", "unknown", "DARK")) {
            val resolved = ImeThemeHelper.resolveTheme(input)
            assertEquals(ImeThemeHelper.LIGHT_SURFACE_COLOR, resolved.color)
            assertFalse(resolved.isDark)
            assertTrue(resolved.lightStatusBars)
            assertTrue(resolved.lightNavigationBars)
        }
    }

    @Test
    fun pxToDpNonNegativeHandlesEdgeCases() {
        assertEquals(0, ImeThemeHelper.pxToDpNonNegative(0, 2.5f))
        assertEquals(0, ImeThemeHelper.pxToDpNonNegative(-12, 2.0f))
        assertEquals(24, ImeThemeHelper.pxToDpNonNegative(60, 2.5f))
        assertEquals(20, ImeThemeHelper.pxToDpNonNegative(55, 2.75f))
        assertEquals(17, ImeThemeHelper.pxToDpNonNegative(50, 3.0f))
        // Non-positive or non-finite density falls back to 1f
        assertEquals(16, ImeThemeHelper.pxToDpNonNegative(16, 0f))
        assertEquals(16, ImeThemeHelper.pxToDpNonNegative(16, -2f))
        assertEquals(16, ImeThemeHelper.pxToDpNonNegative(16, Float.NaN))
        assertEquals(16, ImeThemeHelper.pxToDpNonNegative(16, Float.POSITIVE_INFINITY))
    }
}
