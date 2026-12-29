import { onBeforeUnmount, ref, type Ref } from "vue";
import {
  computePointerDelta,
  createClickSuppressor,
  exceedsScrollThreshold,
  isPrimaryPointerEvent,
  type ClickSuppressMode,
} from "@/utils/pointerGesture";

export type PointerGesturePhase = "idle" | "tracking" | "dragging";

export interface PointerDragSession<TMeta = unknown> {
  phase: Exclude<PointerGesturePhase, "idle">;
  pointerId: number;
  pointerType: string;
  startX: number;
  startY: number;
  x: number;
  y: number;
  startScrollLeft: number;
  startScrollTop: number;
  fromHandle: boolean;
  active: boolean;
  meta: TMeta;
}

export interface BodyDraggingStyleOptions {
  userSelect?: string;
  cursor?: string;
}

export interface UsePointerDragStateMachineOptions<TMeta = unknown> {
  mouseMoveActivatePx?: number;
  handleMoveActivatePx?: number;
  touchCancelMovePx?: number;
  mouseLongPressMs?: number | null;
  touchLongPressMs?: number | null;
  scrollCancelPx?: number;
  enableEscapeCancel?: boolean;
  enableVibrate?: boolean;
  vibrateMs?: number;
  suppressClickMode?: ClickSuppressMode;
  suppressClickTimeoutMs?: number;
  scrollContainer?: () => HTMLElement | null;
  autoScrollEdgePx?: number;
  ignoreTargetSelector?: string;
  disableTouchBodyDrag?: () => boolean;
  isDisabled?: () => boolean;
  preventDefaultOnHandle?: boolean;
  activateImmediatelyOnHandle?: boolean;
  applyBodyDraggingStyle?: boolean | BodyDraggingStyleOptions;
  onActivate?: (session: PointerDragSession<TMeta>) => void;
  onMove?: (session: PointerDragSession<TMeta>, event: PointerEvent) => void;
  onEnd?: (
    session: PointerDragSession<TMeta>,
    info: { wasActive: boolean; cancelled: boolean },
  ) => void | Promise<void>;
  onTap?: (session: PointerDragSession<TMeta>, event: PointerEvent) => void;
  onCancel?: (session: PointerDragSession<TMeta> | null) => void;
}

export interface PointerDragStartOptions {
  fromHandle?: boolean;
}

/**
 * Shared pointer tracking & drag activation state machine (`idle -> tracking -> dragging`)
 * with strict `pointerId` filtering, scroll-conflict cancellation, optional long-press,
 * edge auto-scrolling, Escape cancellation, click suppression, and unmount cleanup.
 */
export function usePointerDragStateMachine<TMeta = unknown>(
  options: UsePointerDragStateMachineOptions<TMeta>,
) {
  const session = ref<PointerDragSession<TMeta> | null>(null) as Ref<PointerDragSession<TMeta> | null>;
  const phase = ref<PointerGesturePhase>("idle");

  const mouseMoveActivatePx = options.mouseMoveActivatePx ?? 5;
  const handleMoveActivatePx = options.handleMoveActivatePx ?? 3;
  const touchCancelMovePx = options.touchCancelMovePx ?? 8;
  const mouseLongPressMs = options.mouseLongPressMs ?? 180;
  const touchLongPressMs = options.touchLongPressMs ?? 380;
  const scrollCancelPx = options.scrollCancelPx ?? 0;
  const enableEscapeCancel = options.enableEscapeCancel ?? true;
  const enableVibrate = options.enableVibrate ?? true;
  const vibrateMs = options.vibrateMs ?? 12;
  const autoScrollEdgePx = options.autoScrollEdgePx ?? 0;
  const preventDefaultOnHandle = options.preventDefaultOnHandle ?? true;
  const activateImmediatelyOnHandle = options.activateImmediatelyOnHandle ?? true;

  const clickSuppressor = createClickSuppressor(
    options.suppressClickMode ?? "timeout",
    options.suppressClickTimeoutMs ?? 180,
  );

  let longPressTimer: number | null = null;
  let autoScrollRaf: number | null = null;
  let appliedUserSelect = false;
  let appliedCursor = false;
  let sessionSeq = 0;

  function resolveBodyStyleOptions(): BodyDraggingStyleOptions | null {
    const raw = options.applyBodyDraggingStyle ?? true;
    if (!raw) return null;
    if (raw === true) {
      return { userSelect: "none", cursor: "grabbing" };
    }
    return raw;
  }

  function applyBodyStyles() {
    const styles = resolveBodyStyleOptions();
    if (!styles || typeof document === "undefined") return;
    if (styles.userSelect !== undefined) {
      document.body.style.userSelect = styles.userSelect;
      appliedUserSelect = true;
    }
    if (styles.cursor !== undefined) {
      document.body.style.cursor = styles.cursor;
      appliedCursor = true;
    }
  }

  function restoreBodyStyles() {
    if (typeof document === "undefined") return;
    if (appliedUserSelect) {
      document.body.style.userSelect = "";
      appliedUserSelect = false;
    }
    if (appliedCursor) {
      document.body.style.cursor = "";
      appliedCursor = false;
    }
  }

  function clearTimers() {
    if (longPressTimer !== null) {
      window.clearTimeout(longPressTimer);
      longPressTimer = null;
    }
    if (autoScrollRaf !== null) {
      window.cancelAnimationFrame(autoScrollRaf);
      autoScrollRaf = null;
    }
  }

  function detachListeners() {
    window.removeEventListener("pointermove", onWindowPointerMove);
    window.removeEventListener("pointerup", onWindowPointerUp);
    window.removeEventListener("pointercancel", onWindowPointerCancel);
    window.removeEventListener("touchmove", onWindowTouchMove);
    window.removeEventListener("blur", onWindowBlur);
    if (typeof document !== "undefined") {
      document.removeEventListener("visibilitychange", onDocumentVisibilityChange);
    }
    if (enableEscapeCancel) {
      window.removeEventListener("keydown", onWindowKeydown, true);
    }
  }

  function attachListeners() {
    window.addEventListener("pointermove", onWindowPointerMove);
    window.addEventListener("pointerup", onWindowPointerUp);
    window.addEventListener("pointercancel", onWindowPointerCancel);
    window.addEventListener("touchmove", onWindowTouchMove, { passive: false });
    window.addEventListener("blur", onWindowBlur);
    if (typeof document !== "undefined") {
      document.addEventListener("visibilitychange", onDocumentVisibilityChange);
    }
    if (enableEscapeCancel) {
      window.addEventListener("keydown", onWindowKeydown, true);
    }
  }

  function cleanupCore() {
    clearTimers();
    session.value = null;
    phase.value = "idle";
    restoreBodyStyles();
    detachListeners();
  }

  function hasExceededScroll(current: PointerDragSession<TMeta>): boolean {
    if (scrollCancelPx <= 0) return false;
    const scroller = options.scrollContainer?.();
    if (!scroller) return false;
    return exceedsScrollThreshold(
      current.startScrollLeft,
      current.startScrollTop,
      scroller.scrollLeft,
      scroller.scrollTop,
      scrollCancelPx,
    );
  }

  function startAutoScrollLoop() {
    if (autoScrollEdgePx <= 0 || autoScrollRaf !== null) return;
    const step = () => {
      const current = session.value;
      const scroller = options.scrollContainer?.();
      if (!current || !current.active || !scroller) {
        autoScrollRaf = null;
        return;
      }
      const rect = scroller.getBoundingClientRect();
      const edge = autoScrollEdgePx;
      if (current.y < rect.top + edge) {
        scroller.scrollTop -= Math.max(3, Math.round(((rect.top + edge - current.y) / edge) * 10));
      } else if (current.y > rect.bottom - edge) {
        scroller.scrollTop += Math.max(
          3,
          Math.round(((current.y - (rect.bottom - edge)) / edge) * 10),
        );
      }
      autoScrollRaf = window.requestAnimationFrame(step);
    };
    autoScrollRaf = window.requestAnimationFrame(step);
  }

  function activate() {
    const current = session.value;
    if (!current || current.active) return;
    current.active = true;
    current.phase = "dragging";
    phase.value = "dragging";
    clickSuppressor.suppress();
    applyBodyStyles();
    if (enableVibrate) {
      try {
        navigator.vibrate?.(vibrateMs);
      } catch {
        // Ignore if vibration API is unavailable
      }
    }
    options.onActivate?.(current);
    startAutoScrollLoop();
  }

  function cancel() {
    const current = session.value;
    cleanupCore();
    clickSuppressor.reset();
    try {
      options.onCancel?.(current);
    } finally {
      cleanupCore();
    }
  }

  function onWindowBlur() {
    if (session.value) {
      cancel();
    }
  }

  function onDocumentVisibilityChange() {
    if (typeof document !== "undefined" && document.hidden && session.value) {
      cancel();
    }
  }

  function onWindowTouchMove(event: TouchEvent) {
    if (session.value?.active) {
      event.preventDefault();
    }
  }

  function onWindowKeydown(event: KeyboardEvent) {
    if (event.key === "Escape" && session.value) {
      event.preventDefault();
      event.stopPropagation();
      event.stopImmediatePropagation();
      cancel();
    }
  }

  function onWindowPointerCancel(event: PointerEvent) {
    const current = session.value;
    if (!current || event.pointerId !== current.pointerId) return;
    cancel();
  }

  function onWindowPointerMove(event: PointerEvent) {
    const current = session.value;
    if (!current || event.pointerId !== current.pointerId) return;
    current.x = event.clientX;
    current.y = event.clientY;

    if (!current.active) {
      if (hasExceededScroll(current)) {
        cancel();
        return;
      }

      const { distance } = computePointerDelta(
        current.startX,
        current.startY,
        event.clientX,
        event.clientY,
      );

      if (event.pointerType === "touch" && !current.fromHandle) {
        if (touchCancelMovePx > 0 && distance >= touchCancelMovePx) {
          cancel();
        }
        return;
      }

      const threshold = current.fromHandle ? handleMoveActivatePx : mouseMoveActivatePx;
      if (threshold > 0 && Number.isFinite(threshold) && distance >= threshold) {
        if (longPressTimer !== null) {
          window.clearTimeout(longPressTimer);
          longPressTimer = null;
        }
        activate();
      }
      return;
    }

    options.onMove?.(current, event);
  }

  async function onWindowPointerUp(event: PointerEvent) {
    const current = session.value;
    if (!current || event.pointerId !== current.pointerId) return;
    const wasActive = current.active;

    if (!wasActive) {
      if (hasExceededScroll(current)) {
        cancel();
        return;
      }
      if (event.pointerType === "touch" && !current.fromHandle && touchCancelMovePx > 0) {
        const { distance } = computePointerDelta(
          current.startX,
          current.startY,
          event.clientX,
          event.clientY,
        );
        if (distance >= touchCancelMovePx) {
          cancel();
          return;
        }
      }
    }

    const activeSeq = sessionSeq;
    cleanupCore();

    try {
      if (wasActive) {
        clickSuppressor.suppress();
      } else {
        options.onTap?.(current, event);
      }

      await options.onEnd?.(current, { wasActive, cancelled: false });
    } finally {
      if (activeSeq === sessionSeq) {
        cleanupCore();
      }
    }
  }

  function start(event: PointerEvent, meta: TMeta, trackOptions?: PointerDragStartOptions): boolean {
    if (!isPrimaryPointerEvent(event)) return false;
    if (options.isDisabled?.()) return false;

    const fromHandle = Boolean(trackOptions?.fromHandle);
    const isTouch = event.pointerType === "touch";

    if (!fromHandle) {
      if (isTouch && options.disableTouchBodyDrag?.()) return false;
      if (options.ignoreTargetSelector) {
        const target = event.target as HTMLElement | null;
        if (target?.closest(options.ignoreTargetSelector)) return false;
      }
    } else if (preventDefaultOnHandle) {
      event.preventDefault();
    }

    sessionSeq += 1;
    cleanupCore();
    const scroller = options.scrollContainer?.();

    session.value = {
      phase: "tracking",
      pointerId: event.pointerId,
      pointerType: event.pointerType,
      startX: event.clientX,
      startY: event.clientY,
      x: event.clientX,
      y: event.clientY,
      startScrollLeft: scroller?.scrollLeft ?? 0,
      startScrollTop: scroller?.scrollTop ?? 0,
      fromHandle,
      active: false,
      meta,
    };
    phase.value = "tracking";

    if (fromHandle && activateImmediatelyOnHandle) {
      activate();
    } else {
      const delay = isTouch ? touchLongPressMs : mouseLongPressMs;
      if (delay !== null && delay > 0) {
        longPressTimer = window.setTimeout(() => {
          if (session.value && !session.value.active) {
            activate();
          }
        }, delay);
      }
    }

    attachListeners();
    return true;
  }

  function consumeSuppressedClick(): boolean {
    return clickSuppressor.consume();
  }

  function shouldSuppressClick(): boolean {
    return clickSuppressor.shouldSuppress();
  }

  onBeforeUnmount(() => {
    cancel();
  });

  return {
    session,
    phase,
    start,
    cancel,
    consumeSuppressedClick,
    shouldSuppressClick,
  };
}
