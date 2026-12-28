package io.paperkite.nav

internal class NavBackState {
    var desiredInterceptEnabled: Boolean = false
        private set

    var isHandlingBack: Boolean = false
        private set

    val effectiveCallbackEnabled: Boolean
        get() = !isHandlingBack && desiredInterceptEnabled

    /**
     * Updates the desired intercept state.
     * Returns the new callback enabled value to apply immediately, or null if an
     * in-flight back dispatch currently owns callback state.
     */
    fun setInterceptEnabled(enabled: Boolean): Boolean? {
        desiredInterceptEnabled = enabled
        return if (isHandlingBack) null else enabled
    }

    /**
     * Marks the start of a back dispatch if one is not already in flight.
     * Returns false when reentrant/duplicate dispatches must be suppressed.
     */
    fun tryBeginDispatch(): Boolean {
        if (isHandlingBack) {
            return false
        }
        isHandlingBack = true
        return true
    }

    /**
     * Marks completion of the in-flight back dispatch and returns the desired
     * intercept state to restore on the callback.
     */
    fun finishDispatch(): Boolean {
        isHandlingBack = false
        return desiredInterceptEnabled
    }

    fun reset() {
        desiredInterceptEnabled = false
        isHandlingBack = false
    }
}
