package io.paperkite.nav

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class NavBackStateTest {

    @Test
    fun enableAndDisableTransitionsUpdateEffectiveState() {
        val state = NavBackState()
        assertFalse(state.desiredInterceptEnabled)
        assertFalse(state.isHandlingBack)
        assertFalse(state.effectiveCallbackEnabled)

        assertEquals(true, state.setInterceptEnabled(true))
        assertTrue(state.desiredInterceptEnabled)
        assertTrue(state.effectiveCallbackEnabled)

        assertEquals(false, state.setInterceptEnabled(false))
        assertFalse(state.desiredInterceptEnabled)
        assertFalse(state.effectiveCallbackEnabled)
    }

    @Test
    fun duplicateDispatchIsBlockedWhileInFlightAndRestoredOnFinish() {
        val state = NavBackState()
        state.setInterceptEnabled(true)

        assertTrue(state.tryBeginDispatch())
        assertTrue(state.isHandlingBack)
        assertFalse(state.effectiveCallbackEnabled)
        // Reentrant dispatch must be rejected
        assertFalse(state.tryBeginDispatch())

        // Intercept toggle during in-flight dispatch defers callback update
        assertNull(state.setInterceptEnabled(false))
        assertFalse(state.desiredInterceptEnabled)

        // Finishing dispatch returns latest desired state and allows next dispatch
        assertFalse(state.finishDispatch())
        assertFalse(state.isHandlingBack)
        assertEquals(true, state.setInterceptEnabled(true))
        assertTrue(state.tryBeginDispatch())
        assertTrue(state.finishDispatch())
        assertTrue(state.effectiveCallbackEnabled)
    }

    @Test
    fun resetClearsBothInterceptAndInFlightState() {
        val state = NavBackState()
        state.setInterceptEnabled(true)
        assertTrue(state.tryBeginDispatch())

        state.reset()
        assertFalse(state.desiredInterceptEnabled)
        assertFalse(state.isHandlingBack)
        assertFalse(state.effectiveCallbackEnabled)
        assertTrue(state.tryBeginDispatch())
    }
}
