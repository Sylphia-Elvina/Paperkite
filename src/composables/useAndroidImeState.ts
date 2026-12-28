import { onBeforeUnmount, onMounted, readonly, ref, watch, type DeepReadonly, type Ref } from "vue";

export const IME_INSET_THRESHOLD_PX = 60;

export interface VisualViewportMetrics {
  height: number;
  offsetTop: number;
}

export interface ComputeKeyboardOffsetInput {
  nativeImeOpen: boolean;
  innerHeight: number;
  visualViewport: VisualViewportMetrics | null | undefined;
}

interface PaperkiteImeBridgeWindow {
  __paperkiteSetImeOpen?: (open: boolean) => void;
}

interface PaperkiteImeDatasetDoc {
  documentElement?: {
    dataset?: {
      paperkiteImeOpen?: string;
      paperkiteImeVisible?: string;
    };
  };
}

/**
 * Computes fallback CSS bottom offset when the platform does not shrink the WebView natively.
 * Returns 0 whenever Android's native WindowInsets IME bridge is already shrinking the host view,
 * guaranteeing zero double-offset above the keyboard.
 */
export function computeKeyboardOffsetPx(input: ComputeKeyboardOffsetInput): number {
  if (input.nativeImeOpen || !input.visualViewport) {
    return 0;
  }
  const inset = Math.max(
    0,
    Math.round(input.innerHeight - input.visualViewport.height - input.visualViewport.offsetTop),
  );
  return inset > IME_INSET_THRESHOLD_PX ? inset : 0;
}

export function readNativeImeOpenFromDocument(doc: PaperkiteImeDatasetDoc | undefined): boolean {
  return doc?.documentElement?.dataset?.paperkiteImeOpen === "1";
}

const nativeImeOpen = ref(false);
let bridgeSubscribers = 0;

export function attachAndroidImeBridge(
  win: PaperkiteImeBridgeWindow | undefined,
  doc: PaperkiteImeDatasetDoc | undefined,
): () => void {
  bridgeSubscribers += 1;
  nativeImeOpen.value = readNativeImeOpenFromDocument(doc);
  if (win && !win.__paperkiteSetImeOpen) {
    win.__paperkiteSetImeOpen = (open: boolean) => {
      nativeImeOpen.value = Boolean(open);
    };
  }

  let detached = false;
  return () => {
    if (detached) return;
    detached = true;
    bridgeSubscribers = Math.max(0, bridgeSubscribers - 1);
    if (bridgeSubscribers === 0 && win) {
      delete win.__paperkiteSetImeOpen;
    }
  };
}

/**
 * Bridges Android native WindowInsetsCompat.Type.ime() visibility (`window.__paperkiteSetImeOpen`
 * + `document.documentElement.dataset.paperkiteImeOpen`) into reactive Vue state.
 * Reference-counted so overlapping page transitions never drop each other's bridge handler.
 */
export function useAndroidImeState(): DeepReadonly<Ref<boolean>> {
  let detach: (() => void) | null = null;

  onMounted(() => {
    const win = typeof window !== "undefined" ? (window as unknown as PaperkiteImeBridgeWindow) : undefined;
    const doc = typeof document !== "undefined" ? (document as unknown as PaperkiteImeDatasetDoc) : undefined;
    detach = attachAndroidImeBridge(win, doc);
  });

  onBeforeUnmount(() => {
    detach?.();
    detach = null;
  });

  return readonly(nativeImeOpen);
}

export function isEditableElement(el: Element | null): boolean {
  if (!el) return false;
  const tag = el.tagName;
  if (tag === "INPUT" || tag === "TEXTAREA") return true;
  const htmlEl = el as HTMLElement & { editContext?: unknown };
  return htmlEl.isContentEditable === true || Boolean(htmlEl.editContext);
}

/**
 * Mounts once at the app root to keep `html[data-paperkite-ime-visible]` synced
 * across both Android 11+ native WindowInsets bridge (`paperkiteImeOpen`) and
 * fallback viewport-resize platforms (Android 7–10 ADJUST_RESIZE / mobile webviews).
 *
 * Importantly, this never mutates `data-paperkite-ime-open`, which remains reserved
 * strictly for the native WindowInsets plugin so `computeKeyboardOffsetPx` stays exact.
 */
export function useGlobalImeDomSync() {
  const nativeOpen = useAndroidImeState();
  let baselineHeight = 0;
  let lastViewportWidth = 0;

  function syncDomFlag() {
    if (typeof window === "undefined" || typeof document === "undefined") return;
    const currentWidth = window.visualViewport?.width ?? window.innerWidth;
    const currentHeight = window.visualViewport?.height ?? window.innerHeight;
    if (lastViewportWidth === 0) {
      lastViewportWidth = currentWidth;
    } else if (Math.abs(currentWidth - lastViewportWidth) > 40) {
      baselineHeight = currentHeight;
      lastViewportWidth = currentWidth;
    }

    const isMobile = window.innerWidth < 768;
    if (!isMobile) {
      baselineHeight = Math.max(baselineHeight, currentHeight);
      document.documentElement.dataset.paperkiteImeVisible = "0";
      return;
    }

    if (!isEditableElement(document.activeElement) && !nativeOpen.value) {
      baselineHeight = Math.max(baselineHeight, currentHeight);
    } else if (baselineHeight === 0) {
      baselineHeight = currentHeight;
    }

    const viewportInset = Math.max(0, baselineHeight - currentHeight);
    const fallbackOpen = isEditableElement(document.activeElement) && viewportInset > 120;
    const visible = nativeOpen.value || fallbackOpen;
    document.documentElement.dataset.paperkiteImeVisible = visible ? "1" : "0";
  }

  watch(nativeOpen, () => {
    syncDomFlag();
  });

  onMounted(() => {
    if (typeof window === "undefined") return;
    lastViewportWidth = window.visualViewport?.width ?? window.innerWidth;
    baselineHeight = window.visualViewport?.height ?? window.innerHeight;
    syncDomFlag();
    window.addEventListener("resize", syncDomFlag);
    window.visualViewport?.addEventListener("resize", syncDomFlag);
    document.addEventListener("focusin", syncDomFlag);
    document.addEventListener("focusout", syncDomFlag);
  });

  onBeforeUnmount(() => {
    if (typeof window === "undefined") return;
    window.removeEventListener("resize", syncDomFlag);
    window.visualViewport?.removeEventListener("resize", syncDomFlag);
    document.removeEventListener("focusin", syncDomFlag);
    document.removeEventListener("focusout", syncDomFlag);
  });
}
