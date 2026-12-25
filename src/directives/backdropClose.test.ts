import { afterEach, describe, expect, it, vi } from "vitest";
import { createBackdropCloseController } from "./backdropClose";

describe("createBackdropCloseController", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("closes on mouse click when primary pointer presses and releases directly on the backdrop", () => {
    const backdrop = { id: "mask" };
    const onClose = vi.fn();
    const ctrl = createBackdropCloseController(backdrop, onClose);

    ctrl.onPointerDown({ target: backdrop, pointerType: "mouse", button: 0, pointerId: 1 });
    ctrl.onPointerUp({ target: backdrop, pointerType: "mouse", button: 0, pointerId: 1 });
    expect(onClose).not.toHaveBeenCalled();
    expect(ctrl.onClick({ target: backdrop })).toBe(true);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("does NOT close when pressing inside modal content and releasing on the backdrop", () => {
    const backdrop = { id: "mask" };
    const modalContent = { id: "card" };
    const onClose = vi.fn();
    const ctrl = createBackdropCloseController(backdrop, onClose);

    ctrl.onPointerDown({ target: modalContent, pointerType: "mouse", button: 0, pointerId: 1 });
    ctrl.onPointerUp({ target: backdrop, pointerType: "mouse", button: 0, pointerId: 1 });
    expect(ctrl.onClick({ target: backdrop })).toBe(false);

    ctrl.onPointerDown({ target: modalContent, pointerType: "touch", button: 0, pointerId: 2 });
    ctrl.onPointerUp({ target: backdrop, pointerType: "touch", button: 0, pointerId: 2 });
    expect(ctrl.onClick({ target: backdrop })).toBe(false);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("does NOT close when pressing on the backdrop and releasing inside modal content", () => {
    const backdrop = { id: "mask" };
    const modalContent = { id: "card" };
    const onClose = vi.fn();
    const ctrl = createBackdropCloseController(backdrop, onClose);

    ctrl.onPointerDown({ target: backdrop, pointerType: "mouse", button: 0, pointerId: 1 });
    ctrl.onPointerUp({ target: modalContent, pointerType: "mouse", button: 0, pointerId: 1 });
    expect(ctrl.onClick({ target: backdrop })).toBe(false);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("ignores secondary mouse buttons", () => {
    const backdrop = { id: "mask" };
    const onClose = vi.fn();
    const ctrl = createBackdropCloseController(backdrop, onClose);

    ctrl.onPointerDown({ target: backdrop, pointerType: "mouse", button: 2, pointerId: 1 });
    ctrl.onPointerUp({ target: backdrop, pointerType: "mouse", button: 2, pointerId: 1 });
    expect(ctrl.onClick({ target: backdrop })).toBe(false);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("closes immediately on touch pointerup within 14px and suppresses synthetic click for 350ms", () => {
    vi.useFakeTimers();
    const backdrop = { id: "mask" };
    const onClose = vi.fn();
    const ctrl = createBackdropCloseController(backdrop, onClose);

    ctrl.onPointerDown({
      target: backdrop,
      pointerType: "touch",
      button: 0,
      pointerId: 10,
      clientX: 100,
      clientY: 100,
    });
    ctrl.onPointerUp({
      target: backdrop,
      pointerType: "touch",
      button: 0,
      pointerId: 10,
      clientX: 110,
      clientY: 109,
    });
    // sqrt(10^2 + 9^2) = 13.45 <= 14
    expect(onClose).toHaveBeenCalledTimes(1);

    // Trailing synthetic click within 350ms is suppressed
    vi.advanceTimersByTime(100);
    expect(ctrl.onClick({ target: backdrop })).toBe(false);
    expect(onClose).toHaveBeenCalledTimes(1);

    // After 350ms window, subsequent valid mouse clicks work again
    vi.advanceTimersByTime(260);
    ctrl.onPointerDown({ target: backdrop, pointerType: "mouse", button: 0, pointerId: 11 });
    ctrl.onPointerUp({ target: backdrop, pointerType: "mouse", button: 0, pointerId: 11 });
    expect(ctrl.onClick({ target: backdrop })).toBe(true);
    expect(onClose).toHaveBeenCalledTimes(2);
  });

  it("does NOT close on touch pointerup when pointer moved more than 14px", () => {
    const backdrop = { id: "mask" };
    const onClose = vi.fn();
    const ctrl = createBackdropCloseController(backdrop, onClose);

    ctrl.onPointerDown({
      target: backdrop,
      pointerType: "touch",
      pointerId: 20,
      clientX: 100,
      clientY: 100,
    });
    ctrl.onPointerUp({
      target: backdrop,
      pointerType: "touch",
      pointerId: 20,
      clientX: 115,
      clientY: 100,
    });
    expect(onClose).not.toHaveBeenCalled();
    expect(ctrl.onClick({ target: backdrop })).toBe(false);
  });

  it("ignores pointerup and pointercancel from mismatched pointerId", () => {
    const backdrop = { id: "mask" };
    const onClose = vi.fn();
    const ctrl = createBackdropCloseController(backdrop, onClose);

    ctrl.onPointerDown({
      target: backdrop,
      pointerType: "touch",
      pointerId: 1,
      clientX: 50,
      clientY: 50,
    });
    ctrl.onPointerUp({
      target: backdrop,
      pointerType: "touch",
      pointerId: 2,
      clientX: 50,
      clientY: 50,
    });
    ctrl.onPointerCancel({ pointerId: 2 });
    expect(onClose).not.toHaveBeenCalled();

    ctrl.onPointerUp({
      target: backdrop,
      pointerType: "touch",
      pointerId: 1,
      clientX: 52,
      clientY: 52,
    });
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("resets state on pointercancel and respects updated handler", () => {
    const backdrop = { id: "mask" };
    const first = vi.fn();
    const second = vi.fn();
    const ctrl = createBackdropCloseController(backdrop, first);

    ctrl.onPointerDown({ target: backdrop, pointerType: "mouse", button: 0, pointerId: 1 });
    ctrl.onPointerCancel();
    expect(ctrl.onClick({ target: backdrop })).toBe(false);
    expect(first).not.toHaveBeenCalled();

    ctrl.setHandler(second);
    ctrl.onPointerDown({ target: backdrop, pointerType: "mouse", button: 0, pointerId: 2 });
    ctrl.onPointerUp({ target: backdrop, pointerType: "mouse", button: 0, pointerId: 2 });
    expect(ctrl.onClick({ target: backdrop })).toBe(true);
    expect(second).toHaveBeenCalledTimes(1);
  });
});
