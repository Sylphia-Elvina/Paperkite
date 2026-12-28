import { afterEach, describe, expect, it, vi } from "vitest";
import {
  computePointerDelta,
  createClickSuppressor,
  exceedsScrollThreshold,
  isPrimaryPointerEvent,
} from "./pointerGesture";

describe("isPrimaryPointerEvent", () => {
  it("allows non-mouse pointers regardless of button", () => {
    expect(isPrimaryPointerEvent({ pointerType: "touch", button: 0 })).toBe(true);
    expect(isPrimaryPointerEvent({ pointerType: "touch", button: 2 })).toBe(true);
    expect(isPrimaryPointerEvent({ pointerType: "pen", button: -1 })).toBe(true);
    expect(isPrimaryPointerEvent({})).toBe(true);
  });

  it("allows only primary button (or undefined) for mouse pointers", () => {
    expect(isPrimaryPointerEvent({ pointerType: "mouse", button: 0 })).toBe(true);
    expect(isPrimaryPointerEvent({ pointerType: "mouse" })).toBe(true);
    expect(isPrimaryPointerEvent({ pointerType: "mouse", button: 1 })).toBe(false);
    expect(isPrimaryPointerEvent({ pointerType: "mouse", button: 2 })).toBe(false);
  });

  it("rejects non-primary pointers across all pointer types", () => {
    expect(isPrimaryPointerEvent({ pointerType: "touch", isPrimary: false })).toBe(false);
    expect(isPrimaryPointerEvent({ pointerType: "pen", isPrimary: false })).toBe(false);
    expect(isPrimaryPointerEvent({ pointerType: "mouse", button: 0, isPrimary: false })).toBe(false);
    expect(isPrimaryPointerEvent({ pointerType: "touch", isPrimary: true })).toBe(true);
  });
});

describe("computePointerDelta", () => {
  it("computes signed dx/dy and Euclidean distance", () => {
    expect(computePointerDelta(10, 20, 13, 24)).toEqual({
      dx: 3,
      dy: 4,
      distance: 5,
    });
    expect(computePointerDelta(5, 5, 2, 1)).toEqual({
      dx: -3,
      dy: -4,
      distance: 5,
    });
  });
});

describe("exceedsScrollThreshold", () => {
  it("returns true when horizontal or vertical delta reaches threshold", () => {
    expect(exceedsScrollThreshold(0, 0, 7, 7, 8)).toBe(false);
    expect(exceedsScrollThreshold(0, 0, 8, 0, 8)).toBe(true);
    expect(exceedsScrollThreshold(10, 20, 10, 12, 8)).toBe(true);
    expect(exceedsScrollThreshold(10, 20, 2, 20, 8)).toBe(true);
  });
});

describe("createClickSuppressor", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("does nothing in none mode", () => {
    const suppressor = createClickSuppressor("none", 50);
    suppressor.suppress();
    expect(suppressor.shouldSuppress()).toBe(false);
    expect(suppressor.consume()).toBe(false);
    suppressor.reset();
    expect(suppressor.shouldSuppress()).toBe(false);
  });

  it("stays suppressed in flag mode until consume or reset", () => {
    vi.useFakeTimers();
    const suppressor = createClickSuppressor("flag");
    expect(suppressor.shouldSuppress()).toBe(false);

    suppressor.suppress();
    vi.advanceTimersByTime(1000);
    expect(suppressor.shouldSuppress()).toBe(true);
    expect(suppressor.consume()).toBe(true);
    expect(suppressor.shouldSuppress()).toBe(false);
    expect(suppressor.consume()).toBe(false);

    suppressor.suppress();
    suppressor.reset();
    expect(suppressor.shouldSuppress()).toBe(false);
  });

  it("auto-clears after timeoutMs in timeout mode and refreshes on suppress", () => {
    vi.useFakeTimers();
    const suppressor = createClickSuppressor("timeout", 50);

    suppressor.suppress();
    expect(suppressor.shouldSuppress()).toBe(true);
    vi.advanceTimersByTime(49);
    expect(suppressor.shouldSuppress()).toBe(true);

    // Refresh timer before expiry
    suppressor.suppress();
    vi.advanceTimersByTime(30);
    expect(suppressor.shouldSuppress()).toBe(true);
    vi.advanceTimersByTime(20);
    expect(suppressor.shouldSuppress()).toBe(false);

    // Consume cancels pending timeout cleanly
    suppressor.suppress();
    expect(suppressor.consume()).toBe(true);
    expect(suppressor.shouldSuppress()).toBe(false);
  });

  it("defaults timeout mode suppression window to 180ms", () => {
    vi.useFakeTimers();
    const suppressor = createClickSuppressor("timeout");

    suppressor.suppress();
    vi.advanceTimersByTime(179);
    expect(suppressor.shouldSuppress()).toBe(true);
    vi.advanceTimersByTime(1);
    expect(suppressor.shouldSuppress()).toBe(false);
  });
});
