import { computed, ref } from "vue";

export type DrawerSwipeDirection = "left" | "down";

export const FLING_MAX_IDLE_MS = 90;

export interface UseDrawerSwipeGestureOptions {
  direction: DrawerSwipeDirection;
  dismissDistancePx?: number;
  flingVelocityPxMs?: number;
  flingMinDistancePx?: number;
  activationThresholdPx?: number;
  axisRatio?: number;
  shouldIgnoreStart?: (event: TouchEvent) => boolean;
  onClose: () => void;
  now?: () => number;
}

/**
 * Unified single-axis follow-through dismiss gesture for mobile drawers (swipe left)
 * and preview sheets (pull down), with fling velocity and touchcancel reset protection.
 */
export function useDrawerSwipeGesture(options: UseDrawerSwipeGestureOptions) {
  const dismissDistancePx = options.dismissDistancePx ?? 64;
  const flingVelocityPxMs = options.flingVelocityPxMs ?? 0.55;
  const flingMinDistancePx = options.flingMinDistancePx ?? 20;
  const activationThresholdPx = options.activationThresholdPx ?? 8;
  const axisRatio = options.axisRatio ?? 1.25;
  const now =
    options.now ?? (() => (typeof performance !== "undefined" ? performance.now() : Date.now()));

  const dragOffset = ref(0);
  const isDragging = ref(false);

  let tracking = false;
  let startX = 0;
  let startY = 0;
  let lastPrimary = 0;
  let lastTime = 0;
  let lastVelocity = 0;

  const panelStyle = computed<Record<string, string> | undefined>(() => {
    if (dragOffset.value <= 0) return undefined;
    if (options.direction === "left") {
      return { transform: `translate3d(${-dragOffset.value}px, 0, 0)` };
    }
    return { transform: `translate3d(0, ${dragOffset.value}px, 0)` };
  });

  function reset() {
    tracking = false;
    isDragging.value = false;
    dragOffset.value = 0;
    lastVelocity = 0;
  }

  function onPointerStart(clientX: number, clientY: number) {
    tracking = true;
    isDragging.value = false;
    dragOffset.value = 0;
    startX = clientX;
    startY = clientY;
    lastPrimary = options.direction === "left" ? clientX : clientY;
    lastTime = now();
    lastVelocity = 0;
  }

  function onPointerMove(clientX: number, clientY: number) {
    if (!tracking) return;
    const dx = clientX - startX;
    const dy = clientY - startY;
    const primaryDelta = options.direction === "left" ? -dx : dy;
    const crossDelta = Math.abs(options.direction === "left" ? dy : dx);

    if (!isDragging.value) {
      if (crossDelta > 16 && crossDelta >= Math.abs(primaryDelta)) {
        reset();
        return;
      }
      if (primaryDelta < activationThresholdPx) return;
      if (crossDelta > 0 && primaryDelta < crossDelta * axisRatio) {
        return;
      }
      isDragging.value = true;
    }

    const currentPrimary = options.direction === "left" ? clientX : clientY;
    const currentTime = now();
    const dt = Math.max(1, currentTime - lastTime);
    const step =
      options.direction === "left"
        ? lastPrimary - currentPrimary
        : currentPrimary - lastPrimary;
    lastVelocity = step / dt;
    lastPrimary = currentPrimary;
    lastTime = currentTime;

    dragOffset.value = Math.max(0, primaryDelta);
  }

  function onPointerEnd() {
    if (!tracking) return;
    const offset = dragOffset.value;
    const idleMs = Math.max(0, now() - lastTime);
    const velocity = idleMs > FLING_MAX_IDLE_MS ? 0 : lastVelocity;
    const wasDragging = isDragging.value;

    if (!wasDragging) {
      reset();
      return;
    }

    const shouldDismiss =
      offset >= dismissDistancePx ||
      (offset >= flingMinDistancePx && velocity >= flingVelocityPxMs);
    if (shouldDismiss) {
      // Keep dragOffset so leave transitions glide out from the current position
      // instead of snapping back to 0 before closing; callers invoke reset() after leave.
      tracking = false;
      isDragging.value = false;
      lastVelocity = 0;
      options.onClose();
      return;
    }

    reset();
  }

  function onPointerCancel() {
    reset();
  }

  function onTouchStart(e: TouchEvent) {
    if (e.touches.length !== 1) {
      reset();
      return;
    }
    if (options.shouldIgnoreStart?.(e)) {
      reset();
      return;
    }
    const t = e.touches[0];
    onPointerStart(t.clientX, t.clientY);
  }

  function onTouchMove(e: TouchEvent) {
    if (!tracking) return;
    if (e.touches.length !== 1) {
      reset();
      return;
    }
    const t = e.touches[0];
    onPointerMove(t.clientX, t.clientY);
    if (isDragging.value && e.cancelable) {
      e.preventDefault();
    }
  }

  function onTouchEnd() {
    onPointerEnd();
  }

  function onTouchCancel() {
    onPointerCancel();
  }

  return {
    dragOffset,
    isDragging,
    panelStyle,
    reset,
    onPointerStart,
    onPointerMove,
    onPointerEnd,
    onPointerCancel,
    onTouchStart,
    onTouchMove,
    onTouchEnd,
    onTouchCancel,
  };
}
