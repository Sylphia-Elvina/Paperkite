import { computed, ref } from "vue";

export const SHEET_MIN_HEIGHT_VH = 34;
export const SHEET_MAX_HEIGHT_VH = 80;
export const SHEET_CLOSE_OVERSHOOT_PX = 64;
export const SHEET_FLING_VELOCITY_PX_MS = 0.65;
export const SHEET_FLING_TOTAL_DY_PX = 90;
export const SHEET_FLING_FAST_VELOCITY_PX_MS = 1.05;
export const SHEET_FLING_MAX_IDLE_MS = 90;
export const SHEET_DRAG_THRESHOLD_PX = 5;
export const SHEET_MIN_VIEWPORT_PX = 320;

export function clampSheetHeightVh(
  vh: number,
  minVh = SHEET_MIN_HEIGHT_VH,
  maxVh = SHEET_MAX_HEIGHT_VH,
): number {
  return Math.max(minVh, Math.min(maxVh, vh));
}

export interface SheetDismissCheckParams {
  dismissOffsetY: number;
  totalDy: number;
  velocityY: number;
  closeOvershootPx?: number;
  flingVelocityPxMs?: number;
  flingTotalDyPx?: number;
  flingFastVelocityPxMs?: number;
}

/**
 * Determines whether a completed drag gesture should dismiss the bottom sheet.
 */
export function shouldDismissSheet(params: SheetDismissCheckParams): boolean {
  const closeOvershootPx = params.closeOvershootPx ?? SHEET_CLOSE_OVERSHOOT_PX;
  const flingVelocityPxMs = params.flingVelocityPxMs ?? SHEET_FLING_VELOCITY_PX_MS;
  const flingTotalDyPx = params.flingTotalDyPx ?? SHEET_FLING_TOTAL_DY_PX;
  const flingFastVelocityPxMs = params.flingFastVelocityPxMs ?? SHEET_FLING_FAST_VELOCITY_PX_MS;

  return (
    params.dismissOffsetY >= closeOvershootPx ||
    (params.dismissOffsetY > 12 && params.velocityY >= flingVelocityPxMs) ||
    (params.totalDy > flingTotalDyPx && params.velocityY >= flingFastVelocityPxMs)
  );
}

export interface UseSheetDragGestureOptions {
  initialHeightVh: number;
  minHeightVh?: number;
  maxHeightVh?: number;
  closeOvershootPx?: number;
  flingVelocityPxMs?: number;
  onHeightCommit?: (heightVh: number) => void;
  onClose: () => void;
  getViewportHeight?: () => number;
  now?: () => number;
}

/**
 * Manages the resizable bottom sheet height (34vh–80vh) and drag-below-minimum
 * or fast-fling dismiss gesture state machine.
 */
export function useSheetDragGesture(options: UseSheetDragGestureOptions) {
  const minHeightVh = options.minHeightVh ?? SHEET_MIN_HEIGHT_VH;
  const maxHeightVh = options.maxHeightVh ?? SHEET_MAX_HEIGHT_VH;
  const closeOvershootPx = options.closeOvershootPx ?? SHEET_CLOSE_OVERSHOOT_PX;
  const flingVelocityPxMs = options.flingVelocityPxMs ?? SHEET_FLING_VELOCITY_PX_MS;

  const getViewportHeight =
    options.getViewportHeight ??
    (() => Math.max(typeof window !== "undefined" ? window.innerHeight || 0 : 0, SHEET_MIN_VIEWPORT_PX));
  const now =
    options.now ?? (() => (typeof performance !== "undefined" ? performance.now() : Date.now()));

  const panelHeightVh = ref(clampSheetHeightVh(options.initialHeightVh, minHeightVh, maxHeightVh));
  const dragDismissOffsetY = ref(0);
  const isDragging = ref(false);

  let touchTracking = false;
  let dragStartY = 0;
  let dragStartHeightVh = panelHeightVh.value;
  let dragStartHeightPx = 0;
  let lastTouchY = 0;
  let lastTouchTime = 0;
  let lastVelocityY = 0;

  const panelStyle = computed<Record<string, string>>(() => {
    const style: Record<string, string> = {
      height: `${panelHeightVh.value}vh`,
    };
    if (dragDismissOffsetY.value > 0) {
      style.transform = `translate3d(0, ${dragDismissOffsetY.value}px, 0)`;
    }
    return style;
  });

  function onPointerStart(clientY: number) {
    const viewportH = Math.max(getViewportHeight(), SHEET_MIN_VIEWPORT_PX);
    touchTracking = true;
    isDragging.value = false;
    dragStartY = clientY;
    dragStartHeightVh = panelHeightVh.value;
    dragStartHeightPx = (panelHeightVh.value / 100) * viewportH;
    lastTouchY = clientY;
    lastTouchTime = now();
    lastVelocityY = 0;
    dragDismissOffsetY.value = 0;
  }

  function onPointerMove(clientY: number) {
    if (!touchTracking) return;
    const currentTime = now();
    const dy = clientY - dragStartY;

    if (!isDragging.value) {
      if (Math.abs(dy) < SHEET_DRAG_THRESHOLD_PX) return;
      isDragging.value = true;
    }

    const dt = Math.max(1, currentTime - lastTouchTime);
    lastVelocityY = (clientY - lastTouchY) / dt;
    lastTouchY = clientY;
    lastTouchTime = currentTime;

    const viewportH = Math.max(getViewportHeight(), SHEET_MIN_VIEWPORT_PX);
    const minPx = (viewportH * minHeightVh) / 100;
    const maxPx = (viewportH * maxHeightVh) / 100;
    const targetPx = dragStartHeightPx - dy;

    if (targetPx >= minPx) {
      const clampedPx = Math.min(maxPx, targetPx);
      panelHeightVh.value = (clampedPx / viewportH) * 100;
      dragDismissOffsetY.value = 0;
    } else {
      panelHeightVh.value = minHeightVh;
      dragDismissOffsetY.value = minPx - targetPx;
    }
  }

  function onPointerEnd() {
    if (!touchTracking) return;
    touchTracking = false;

    if (!isDragging.value) {
      dragDismissOffsetY.value = 0;
      return;
    }

    const totalDy = lastTouchY - dragStartY;
    const idleMs = Math.max(0, now() - lastTouchTime);
    const effectiveVelocityY = idleMs > SHEET_FLING_MAX_IDLE_MS ? 0 : lastVelocityY;
    const shouldClose = shouldDismissSheet({
      dismissOffsetY: dragDismissOffsetY.value,
      totalDy,
      velocityY: effectiveVelocityY,
      closeOvershootPx,
      flingVelocityPxMs,
    });

    isDragging.value = false;

    if (shouldClose) {
      // Keep current dismiss offset so the leaving transition slides smoothly from release point.
      options.onClose();
      return;
    }

    dragDismissOffsetY.value = 0;

    const snappedVh = Math.round(clampSheetHeightVh(panelHeightVh.value, minHeightVh, maxHeightVh) * 10) / 10;
    panelHeightVh.value = snappedVh;
    options.onHeightCommit?.(snappedVh);
  }

  function reset() {
    touchTracking = false;
    isDragging.value = false;
    dragDismissOffsetY.value = 0;
    lastVelocityY = 0;
  }

  function onPointerCancel() {
    if (!touchTracking && !isDragging.value && dragDismissOffsetY.value === 0) return;
    touchTracking = false;
    isDragging.value = false;
    dragDismissOffsetY.value = 0;
    lastVelocityY = 0;
    panelHeightVh.value = clampSheetHeightVh(dragStartHeightVh, minHeightVh, maxHeightVh);
  }

  function onTouchStart(e: TouchEvent) {
    if (e.touches.length !== 1) {
      onPointerCancel();
      return;
    }
    onPointerStart(e.touches[0].clientY);
  }

  function onTouchMove(e: TouchEvent) {
    if (!touchTracking) return;
    if (e.touches.length !== 1) {
      onPointerCancel();
      return;
    }
    onPointerMove(e.touches[0].clientY);
  }

  function onTouchEnd() {
    onPointerEnd();
  }

  function onTouchCancel() {
    onPointerCancel();
  }

  return {
    panelHeightVh,
    dragDismissOffsetY,
    isDragging,
    panelStyle,
    onPointerStart,
    onPointerMove,
    onPointerEnd,
    onPointerCancel,
    onTouchStart,
    onTouchMove,
    onTouchEnd,
    onTouchCancel,
    reset,
  };
}
