export interface PrimaryPointerEventLike {
  isPrimary?: boolean;
  pointerType?: string;
  button?: number;
}

export interface PointerDelta {
  dx: number;
  dy: number;
  distance: number;
}

export type ClickSuppressMode = "flag" | "timeout" | "none";

export interface ClickSuppressor {
  suppress(): void;
  shouldSuppress(): boolean;
  consume(): boolean;
  reset(): void;
}

/**
 * Allows non-mouse pointers (touch/pen) and primary mouse button (button === 0 or omitted).
 */
export function isPrimaryPointerEvent(event: PrimaryPointerEventLike): boolean {
  if (event.isPrimary === false) return false;
  if (event.pointerType !== "mouse") return true;
  return (event.button ?? 0) === 0;
}

/**
 * Computes pointer displacement vector and Euclidean distance from start coordinates.
 */
export function computePointerDelta(
  startX: number,
  startY: number,
  x: number,
  y: number,
): PointerDelta {
  const dx = x - startX;
  const dy = y - startY;
  return {
    dx,
    dy,
    distance: Math.hypot(dx, dy),
  };
}

/**
 * Checks whether a scroll container moved beyond the given threshold on either axis.
 */
export function exceedsScrollThreshold(
  startLeft: number,
  startTop: number,
  curLeft: number,
  curTop: number,
  thresholdPx: number,
): boolean {
  return (
    Math.abs(curLeft - startLeft) >= thresholdPx ||
    Math.abs(curTop - startTop) >= thresholdPx
  );
}

/**
 * Creates a click suppressor for preventing trailing synthetic clicks after drag interactions.
 * - `"flag"`: stays suppressed until `consume()` or `reset()` is called.
 * - `"timeout"`: automatically clears after `timeoutMs` (or immediately on `consume()` / `reset()`).
 * - `"none"`: never suppresses clicks.
 */
export function createClickSuppressor(
  mode: ClickSuppressMode,
  timeoutMs = 180,
): ClickSuppressor {
  let suppressed = false;
  let clearTimer: ReturnType<typeof setTimeout> | null = null;

  function clearPendingTimer() {
    if (clearTimer !== null) {
      globalThis.clearTimeout(clearTimer);
      clearTimer = null;
    }
  }

  function reset() {
    clearPendingTimer();
    suppressed = false;
  }

  function suppress() {
    if (mode === "none") return;
    clearPendingTimer();
    suppressed = true;
    if (mode === "timeout" && timeoutMs > 0) {
      clearTimer = globalThis.setTimeout(() => {
        suppressed = false;
        clearTimer = null;
      }, timeoutMs);
    }
  }

  function shouldSuppress(): boolean {
    if (mode === "none") return false;
    return suppressed;
  }

  function consume(): boolean {
    if (mode === "none" || !suppressed) return false;
    reset();
    return true;
  }

  return {
    suppress,
    shouldSuppress,
    consume,
    reset,
  };
}
