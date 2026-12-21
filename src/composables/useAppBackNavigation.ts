import { onBeforeUnmount, onMounted, watch, type ComputedRef } from "vue";

export interface UseAppBackNavigationOptions {
  isMobileViewport: ComputedRef<boolean>;
  hasActiveBackLayer: ComputedRef<boolean>;
  handleBackNavigation: () => boolean;
}

/**
 * Bridges Android native OnBackPressedDispatcher (`window.__paperkiteHandleBack`)
 * and browser `popstate` history sentinel fallback for multi-layer mobile back navigation.
 */
export function useAppBackNavigation(options: UseAppBackNavigationOptions) {
  let backSentinelPushed = false;

  function ensureBackSentinel() {
    if (!options.isMobileViewport.value || backSentinelPushed) return;
    try {
      window.history.pushState({ paperkiteBackGuard: true }, "");
      backSentinelPushed = true;
    } catch {
      // Ignore history API failures
    }
  }

  watch(options.hasActiveBackLayer, (active) => {
    if (active) {
      ensureBackSentinel();
    }
  });

  function handleMobileBackPopState() {
    backSentinelPushed = false;
    if (!options.isMobileViewport.value) return;

    options.handleBackNavigation();

    if (options.hasActiveBackLayer.value) {
      ensureBackSentinel();
    }
  }

  onMounted(() => {
    (window as unknown as { __paperkiteHandleBack?: () => boolean }).__paperkiteHandleBack =
      options.handleBackNavigation;
    window.addEventListener("popstate", handleMobileBackPopState);
  });

  onBeforeUnmount(() => {
    delete (window as unknown as { __paperkiteHandleBack?: () => boolean }).__paperkiteHandleBack;
    window.removeEventListener("popstate", handleMobileBackPopState);
  });
}
