import { describe, expect, it, vi } from "vitest";
import { FLING_MAX_IDLE_MS, useDrawerSwipeGesture } from "@/composables/useDrawerSwipeGesture";

describe("useDrawerSwipeGesture", () => {
  it("dismisses left drawer on sufficient horizontal swipe and ignores vertical scroll", () => {
    let time = 0;
    const onClose = vi.fn();
    const swipe = useDrawerSwipeGesture({
      direction: "left",
      dismissDistancePx: 54,
      axisRatio: 1.5,
      now: () => time,
      onClose,
    });

    // Predominantly vertical movement cancels tracking without closing
    swipe.onPointerStart(200, 100);
    time = 40;
    swipe.onPointerMove(194, 140);
    expect(swipe.isDragging.value).toBe(false);
    swipe.onPointerEnd();
    expect(onClose).not.toHaveBeenCalled();

    // Horizontal swipe past 54px threshold dismisses
    swipe.onPointerStart(200, 100);
    time = 100;
    swipe.onPointerMove(120, 105);
    expect(swipe.isDragging.value).toBe(true);
    expect(swipe.dragOffset.value).toBe(80);
    expect(swipe.panelStyle.value).toEqual({ transform: "translate3d(-80px, 0, 0)" });
    swipe.onPointerEnd();
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(swipe.isDragging.value).toBe(false);
    // Dismiss preserves dragOffset so leave transition glides out instead of snapping to 0.
    expect(swipe.dragOffset.value).toBe(80);
    swipe.reset();
    expect(swipe.dragOffset.value).toBe(0);
    expect(swipe.panelStyle.value).toBeUndefined();
  });

  it("dismisses preview sheet on downward pull or fast downward fling", () => {
    let time = 0;
    const onClose = vi.fn();
    const swipe = useDrawerSwipeGesture({
      direction: "down",
      dismissDistancePx: 64,
      flingVelocityPxMs: 0.55,
      flingMinDistancePx: 20,
      now: () => time,
      onClose,
    });

    // Short slow pull snaps back without closing
    swipe.onPointerStart(100, 200);
    time = 200;
    swipe.onPointerMove(102, 235);
    expect(swipe.panelStyle.value).toEqual({ transform: "translate3d(0, 35px, 0)" });
    swipe.onPointerEnd();
    expect(onClose).not.toHaveBeenCalled();
    expect(swipe.dragOffset.value).toBe(0);

    // Fast fling over 25px in 20ms (1.25 px/ms) dismisses
    swipe.onPointerStart(100, 200);
    time = 220;
    swipe.onPointerMove(100, 230);
    swipe.onPointerEnd();
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("resets offset cleanly without dismissing on touchcancel or multi-touch interruption", () => {
    let time = 0;
    const onClose = vi.fn();
    const swipe = useDrawerSwipeGesture({
      direction: "down",
      dismissDistancePx: 64,
      now: () => time,
      onClose,
    });

    swipe.onPointerStart(100, 200);
    time = 50;
    swipe.onPointerMove(100, 310);
    expect(swipe.isDragging.value).toBe(true);
    expect(swipe.dragOffset.value).toBe(110);

    // System interruption triggers touchcancel mid-drag
    swipe.onTouchCancel();
    expect(swipe.isDragging.value).toBe(false);
    expect(swipe.dragOffset.value).toBe(0);
    expect(swipe.panelStyle.value).toBeUndefined();
    expect(onClose).not.toHaveBeenCalled();

    // Subsequent touchEnd after cancel is a no-op
    swipe.onPointerEnd();
    expect(onClose).not.toHaveBeenCalled();

    // Multi-touch move also cancels cleanly
    swipe.onPointerStart(100, 200);
    time = 100;
    swipe.onPointerMove(100, 290);
    swipe.onTouchMove({ touches: [{ clientX: 100, clientY: 290 }, { clientX: 150, clientY: 290 }] } as unknown as TouchEvent);
    expect(swipe.isDragging.value).toBe(false);
    expect(swipe.dragOffset.value).toBe(0);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("ignores stale fling velocity when pointer pauses longer than FLING_MAX_IDLE_MS before release", () => {
    let time = 0;
    const onClose = vi.fn();
    const swipe = useDrawerSwipeGesture({
      direction: "left",
      dismissDistancePx: 64,
      flingVelocityPxMs: 0.55,
      flingMinDistancePx: 20,
      now: () => time,
      onClose,
    });

    // Fast swipe (30px in 20ms => 1.5 px/ms), then hold still past idle window before releasing
    swipe.onPointerStart(200, 100);
    time = 20;
    swipe.onPointerMove(170, 100);
    time = 20 + FLING_MAX_IDLE_MS + 10;
    swipe.onPointerEnd();
    expect(onClose).not.toHaveBeenCalled();
    expect(swipe.dragOffset.value).toBe(0);

    // Distance past dismissDistancePx still closes even after holding still
    swipe.onPointerStart(200, 100);
    time = 200;
    swipe.onPointerMove(120, 100);
    time = 200 + FLING_MAX_IDLE_MS + 50;
    swipe.onPointerEnd();
    expect(onClose).toHaveBeenCalledTimes(1);
    expect(swipe.dragOffset.value).toBe(80);
  });

  it("respects shouldIgnoreStart and calls preventDefault when dragging a cancelable touch event", () => {
    let time = 0;
    let ignore = true;
    const onClose = vi.fn();
    const swipe = useDrawerSwipeGesture({
      direction: "left",
      dismissDistancePx: 40,
      shouldIgnoreStart: () => ignore,
      now: () => time,
      onClose,
    });

    const preventDefaultIgnored = vi.fn();
    swipe.onTouchStart({ touches: [{ clientX: 200, clientY: 100 }] } as unknown as TouchEvent);
    time = 30;
    swipe.onTouchMove({
      touches: [{ clientX: 100, clientY: 100 }],
      cancelable: true,
      preventDefault: preventDefaultIgnored,
    } as unknown as TouchEvent);
    swipe.onTouchEnd();
    expect(swipe.isDragging.value).toBe(false);
    expect(swipe.dragOffset.value).toBe(0);
    expect(preventDefaultIgnored).not.toHaveBeenCalled();
    expect(onClose).not.toHaveBeenCalled();

    ignore = false;
    const preventDefaultBeforeDrag = vi.fn();
    const preventDefaultDragging = vi.fn();
    swipe.onTouchStart({ touches: [{ clientX: 200, clientY: 100 }] } as unknown as TouchEvent);
    time = 50;
    swipe.onTouchMove({
      touches: [{ clientX: 197, clientY: 100 }],
      cancelable: true,
      preventDefault: preventDefaultBeforeDrag,
    } as unknown as TouchEvent);
    expect(preventDefaultBeforeDrag).not.toHaveBeenCalled();

    time = 80;
    swipe.onTouchMove({
      touches: [{ clientX: 140, clientY: 100 }],
      cancelable: true,
      preventDefault: preventDefaultDragging,
    } as unknown as TouchEvent);
    expect(swipe.isDragging.value).toBe(true);
    expect(preventDefaultDragging).toHaveBeenCalledTimes(1);
    swipe.onTouchEnd();
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
