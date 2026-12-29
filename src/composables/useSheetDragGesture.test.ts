import { describe, expect, it, vi } from "vitest";
import {
  clampSheetHeightVh,
  SHEET_FLING_MAX_IDLE_MS,
  SHEET_MAX_HEIGHT_VH,
  SHEET_MIN_HEIGHT_VH,
  shouldDismissSheet,
  useSheetDragGesture,
} from "./useSheetDragGesture";

describe("useSheetDragGesture helpers", () => {
  it("clamps sheet height to [34vh, 80vh]", () => {
    expect(clampSheetHeightVh(12)).toBe(SHEET_MIN_HEIGHT_VH);
    expect(clampSheetHeightVh(52.5)).toBe(52.5);
    expect(clampSheetHeightVh(96)).toBe(SHEET_MAX_HEIGHT_VH);
  });

  it("evaluates overshoot and fling dismiss conditions", () => {
    expect(shouldDismissSheet({ dismissOffsetY: 64, totalDy: 64, velocityY: 0 })).toBe(true);
    expect(shouldDismissSheet({ dismissOffsetY: 20, totalDy: 20, velocityY: 0.7 })).toBe(true);
    expect(shouldDismissSheet({ dismissOffsetY: 0, totalDy: 100, velocityY: 1.1 })).toBe(true);
    expect(shouldDismissSheet({ dismissOffsetY: 40, totalDy: 40, velocityY: 0.3 })).toBe(false);
    expect(shouldDismissSheet({ dismissOffsetY: 0, totalDy: 80, velocityY: 1.2 })).toBe(false);
  });
});

describe("useSheetDragGesture state machine", () => {
  it("clamps initial and dragged height within [34vh, 80vh] and commits snapped height", () => {
    let time = 0;
    const onClose = vi.fn();
    const onHeightCommit = vi.fn();
    const gesture = useSheetDragGesture({
      initialHeightVh: 120,
      getViewportHeight: () => 1000,
      now: () => time,
      onClose,
      onHeightCommit,
    });

    expect(gesture.panelHeightVh.value).toBe(SHEET_MAX_HEIGHT_VH);

    // Drag up past maximum -> stays clamped at 80vh.
    gesture.onPointerStart(300);
    time = 100;
    gesture.onPointerMove(100);
    expect(gesture.isDragging.value).toBe(true);
    expect(gesture.panelHeightVh.value).toBe(SHEET_MAX_HEIGHT_VH);
    expect(gesture.dragDismissOffsetY.value).toBe(0);
    gesture.onPointerEnd();
    expect(onClose).not.toHaveBeenCalled();
    expect(onHeightCommit).toHaveBeenLastCalledWith(80);

    // Drag down slowly to 55.34vh -> commits rounded 55.3vh.
    gesture.onPointerStart(200);
    time = 1000;
    gesture.onPointerMove(446.6);
    gesture.onPointerEnd();
    expect(onClose).not.toHaveBeenCalled();
    expect(gesture.panelHeightVh.value).toBe(55.3);
    expect(onHeightCommit).toHaveBeenLastCalledWith(55.3);
  });

  it("ignores jitter below the drag threshold without committing or closing", () => {
    const onClose = vi.fn();
    const onHeightCommit = vi.fn();
    const gesture = useSheetDragGesture({
      initialHeightVh: 50,
      getViewportHeight: () => 1000,
      onClose,
      onHeightCommit,
    });

    gesture.onPointerStart(500);
    gesture.onPointerMove(503);
    expect(gesture.isDragging.value).toBe(false);
    gesture.onPointerEnd();

    expect(onClose).not.toHaveBeenCalled();
    expect(onHeightCommit).not.toHaveBeenCalled();
    expect(gesture.panelHeightVh.value).toBe(50);
  });

  it("closes when dragged below minimum by >= 64px overshoot", () => {
    let time = 0;
    const onClose = vi.fn();
    const onHeightCommit = vi.fn();
    const gesture = useSheetDragGesture({
      initialHeightVh: 36,
      getViewportHeight: () => 1000,
      now: () => time,
      onClose,
      onHeightCommit,
    });

    // At 36vh (360px), dragging down 90px yields target 270px (70px below 340px min).
    gesture.onPointerStart(640);
    time = 500;
    gesture.onPointerMove(730);
    expect(gesture.panelHeightVh.value).toBe(SHEET_MIN_HEIGHT_VH);
    expect(gesture.dragDismissOffsetY.value).toBe(70);
    expect(gesture.panelStyle.value.transform).toBe("translate3d(0, 70px, 0)");

    gesture.onPointerEnd();
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(onHeightCommit).not.toHaveBeenCalled();
    expect(gesture.dragDismissOffsetY.value).toBe(70);
    expect(gesture.isDragging.value).toBe(false);
    gesture.reset();
    expect(gesture.dragDismissOffsetY.value).toBe(0);
  });

  it("snaps back to 34vh when overshoot is below threshold and velocity is low", () => {
    let time = 0;
    const onClose = vi.fn();
    const onHeightCommit = vi.fn();
    const gesture = useSheetDragGesture({
      initialHeightVh: 35,
      getViewportHeight: () => 1000,
      now: () => time,
      onClose,
      onHeightCommit,
    });

    // 40px overshoot at slow velocity (40/200 = 0.2 px/ms).
    gesture.onPointerStart(650);
    time = 200;
    gesture.onPointerMove(690);
    expect(gesture.dragDismissOffsetY.value).toBe(30);
    gesture.onPointerEnd();

    expect(onClose).not.toHaveBeenCalled();
    expect(gesture.panelHeightVh.value).toBe(SHEET_MIN_HEIGHT_VH);
    expect(onHeightCommit).toHaveBeenCalledWith(SHEET_MIN_HEIGHT_VH);
  });

  it("closes on fast downward fling even with small overshoot", () => {
    let time = 0;
    const onClose = vi.fn();
    const gesture = useSheetDragGesture({
      initialHeightVh: 35,
      getViewportHeight: () => 1000,
      now: () => time,
      onClose,
    });

    // Move 30px in 20ms -> velocity 1.5 px/ms, overshoot 20px (> 12px).
    gesture.onPointerStart(650);
    time = 20;
    gesture.onPointerMove(680);
    expect(gesture.dragDismissOffsetY.value).toBe(20);
    gesture.onPointerEnd();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("closes on fast long downward fling even before reaching minimum height", () => {
    let time = 0;
    const onClose = vi.fn();
    const gesture = useSheetDragGesture({
      initialHeightVh: 70,
      getViewportHeight: () => 1000,
      now: () => time,
      onClose,
    });

    // Move 120px in 80ms -> velocity 1.5 px/ms, totalDy 120 (> 90).
    gesture.onPointerStart(300);
    time = 80;
    gesture.onPointerMove(420);
    expect(gesture.dragDismissOffsetY.value).toBe(0);
    gesture.onPointerEnd();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("restores pre-drag height and clears dismiss offset on touchcancel without closing", () => {
    let time = 0;
    const onClose = vi.fn();
    const onHeightCommit = vi.fn();
    const gesture = useSheetDragGesture({
      initialHeightVh: 50,
      getViewportHeight: () => 1000,
      now: () => time,
      onClose,
      onHeightCommit,
    });

    gesture.onPointerStart(500);
    time = 50;
    gesture.onPointerMove(760);
    expect(gesture.isDragging.value).toBe(true);
    expect(gesture.dragDismissOffsetY.value).toBeGreaterThan(64);

    gesture.onTouchCancel();
    expect(gesture.isDragging.value).toBe(false);
    expect(gesture.dragDismissOffsetY.value).toBe(0);
    expect(gesture.panelHeightVh.value).toBe(50);
    expect(onClose).not.toHaveBeenCalled();
    expect(onHeightCommit).not.toHaveBeenCalled();
  });

  it("ignores stale fling velocity when pointer pauses longer than SHEET_FLING_MAX_IDLE_MS", () => {
    let time = 0;
    const onClose = vi.fn();
    const onHeightCommit = vi.fn();
    const gesture = useSheetDragGesture({
      initialHeightVh: 35,
      getViewportHeight: () => 1000,
      now: () => time,
      onClose,
      onHeightCommit,
    });

    // Fast fling (30px in 20ms => 1.5 px/ms, overshoot 20px), then pause > 90ms
    gesture.onPointerStart(650);
    time = 20;
    gesture.onPointerMove(680);
    expect(gesture.dragDismissOffsetY.value).toBe(20);
    time = 20 + SHEET_FLING_MAX_IDLE_MS + 20;
    gesture.onPointerEnd();
    expect(onClose).not.toHaveBeenCalled();
    expect(onHeightCommit).toHaveBeenCalledWith(SHEET_MIN_HEIGHT_VH);

    // Dragging past full overshoot threshold still dismisses even after pause
    gesture.onPointerStart(660);
    time = 300;
    gesture.onPointerMove(740);
    time = 300 + SHEET_FLING_MAX_IDLE_MS + 40;
    gesture.onPointerEnd();
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
