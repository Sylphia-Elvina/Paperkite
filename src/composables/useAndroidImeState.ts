import { onBeforeUnmount, onMounted, readonly, ref, type DeepReadonly, type Ref } from "vue";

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
