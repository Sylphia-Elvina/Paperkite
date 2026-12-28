import { onBeforeUnmount, onMounted, watch, type ComputedRef } from "vue";

export interface UseAppBackNavigationOptions {
  isMobileViewport: ComputedRef<boolean>;
  hasActiveBackLayer: ComputedRef<boolean>;
  handleBackNavigation: () => boolean;
}

interface PaperkiteBackNavWindow {
  __paperkiteHandleBack?: () => boolean;
  __paperkiteHasActiveBackLayer?: () => boolean;
  __paperkiteAndroidNav?: {
    setBackInterceptEnabled?: (enabled: boolean) => void;
  };
}

function getBackNavWindow(): PaperkiteBackNavWindow | null {
  return typeof window !== "undefined" ? (window as unknown as PaperkiteBackNavWindow) : null;
}

/**
 * Bridges Android native OnBackPressedDispatcher (`window.__paperkiteHandleBack`,
 * `window.__paperkiteHasActiveBackLayer`, and `window.__paperkiteAndroidNav`)
 * and browser `popstate` history sentinel fallback for multi-layer mobile back navigation.
 */
export function useAppBackNavigation(options: UseAppBackNavigationOptions) {
  let backSentinelPushed = false;
  let ignoringNextPopState = false;

  function hasNativeNavBridge(): boolean {
    return Boolean(getBackNavWindow()?.__paperkiteAndroidNav);
  }

  function syncNativeIntercept(active: boolean) {
    getBackNavWindow()?.__paperkiteAndroidNav?.setBackInterceptEnabled?.(active);
  }

  function ensureBackSentinel() {
    if (hasNativeNavBridge() || !options.isMobileViewport.value || backSentinelPushed) return;
    try {
      window.history.pushState({ paperkiteBackGuard: true }, "");
      backSentinelPushed = true;
    } catch {
      // Ignore history API failures
    }
  }

  function reclaimBackSentinel() {
    if (hasNativeNavBridge() || !backSentinelPushed) return;
    backSentinelPushed = false;
    try {
      if (window.history.state?.paperkiteBackGuard) {
        ignoringNextPopState = true;
        window.history.back();
      }
    } catch {
      ignoringNextPopState = false;
    }
  }

  watch(
    options.hasActiveBackLayer,
    (active, prev) => {
      const enabled = Boolean(active);
      syncNativeIntercept(enabled);
      if (hasNativeNavBridge()) return;
      if (enabled) {
        ensureBackSentinel();
      } else if (prev) {
        reclaimBackSentinel();
      }
    },
    { immediate: true },
  );

  function handleMobileBackPopState() {
    if (ignoringNextPopState) {
      ignoringNextPopState = false;
      return;
    }
    backSentinelPushed = false;
    if (hasNativeNavBridge() || !options.isMobileViewport.value) return;

    options.handleBackNavigation();

    if (options.hasActiveBackLayer.value) {
      ensureBackSentinel();
    }
  }

  onMounted(() => {
    const win = getBackNavWindow();
    if (!win) return;
    win.__paperkiteHandleBack = options.handleBackNavigation;
    win.__paperkiteHasActiveBackLayer = () => Boolean(options.hasActiveBackLayer.value);
    syncNativeIntercept(Boolean(options.hasActiveBackLayer.value));
    window.addEventListener("popstate", handleMobileBackPopState);
  });

  onBeforeUnmount(() => {
    const win = getBackNavWindow();
    if (!win) return;
    delete win.__paperkiteHandleBack;
    delete win.__paperkiteHasActiveBackLayer;
    syncNativeIntercept(false);
    window.removeEventListener("popstate", handleMobileBackPopState);
  });
}
