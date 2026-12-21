import { describe, expect, it, vi } from "vitest";
import { createBackdropCloseController } from "./backdropClose";

describe("createBackdropCloseController", () => {
  it("closes when primary pointer presses and releases directly on the backdrop", () => {
    const backdrop = { id: "mask" };
    const onClose = vi.fn();
    const ctrl = createBackdropCloseController(backdrop, onClose);

    ctrl.onPointerDown({ target: backdrop, pointerType: "mouse", button: 0 });
    ctrl.onPointerUp({ target: backdrop, pointerType: "mouse", button: 0 });
    expect(ctrl.onClick({ target: backdrop })).toBe(true);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("does NOT close when pressing inside modal content and releasing on the backdrop", () => {
    const backdrop = { id: "mask" };
    const modalContent = { id: "card" };
    const onClose = vi.fn();
    const ctrl = createBackdropCloseController(backdrop, onClose);

    ctrl.onPointerDown({ target: modalContent, pointerType: "mouse", button: 0 });
    ctrl.onPointerUp({ target: backdrop, pointerType: "mouse", button: 0 });
    expect(ctrl.onClick({ target: backdrop })).toBe(false);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("does NOT close when pressing on the backdrop and releasing inside modal content", () => {
    const backdrop = { id: "mask" };
    const modalContent = { id: "card" };
    const onClose = vi.fn();
    const ctrl = createBackdropCloseController(backdrop, onClose);

    ctrl.onPointerDown({ target: backdrop, pointerType: "mouse", button: 0 });
    ctrl.onPointerUp({ target: modalContent, pointerType: "mouse", button: 0 });
    expect(ctrl.onClick({ target: backdrop })).toBe(false);
    expect(onClose).not.toHaveBeenCalled();
  });

  it("ignores secondary mouse buttons and supports touch taps", () => {
    const backdrop = { id: "mask" };
    const onClose = vi.fn();
    const ctrl = createBackdropCloseController(backdrop, onClose);

    ctrl.onPointerDown({ target: backdrop, pointerType: "mouse", button: 2 });
    ctrl.onPointerUp({ target: backdrop, pointerType: "mouse", button: 2 });
    expect(ctrl.onClick({ target: backdrop })).toBe(false);

    ctrl.onPointerDown({ target: backdrop, pointerType: "touch", button: 0 });
    ctrl.onPointerUp({ target: backdrop, pointerType: "touch", button: 0 });
    expect(ctrl.onClick({ target: backdrop })).toBe(true);
    expect(onClose).toHaveBeenCalledTimes(1);
  });

  it("resets state on pointercancel and respects updated handler", () => {
    const backdrop = { id: "mask" };
    const first = vi.fn();
    const second = vi.fn();
    const ctrl = createBackdropCloseController(backdrop, first);

    ctrl.onPointerDown({ target: backdrop, pointerType: "mouse", button: 0 });
    ctrl.onPointerCancel();
    expect(ctrl.onClick({ target: backdrop })).toBe(false);
    expect(first).not.toHaveBeenCalled();

    ctrl.setHandler(second);
    ctrl.onPointerDown({ target: backdrop, pointerType: "mouse", button: 0 });
    ctrl.onPointerUp({ target: backdrop, pointerType: "mouse", button: 0 });
    expect(ctrl.onClick({ target: backdrop })).toBe(true);
    expect(second).toHaveBeenCalledTimes(1);
  });
});
