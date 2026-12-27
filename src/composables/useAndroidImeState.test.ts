import { describe, expect, it } from "vitest";
import {
  attachAndroidImeBridge,
  computeKeyboardOffsetPx,
  isEditableElement,
  readNativeImeOpenFromDocument,
} from "./useAndroidImeState";

describe("computeKeyboardOffsetPx", () => {
  it("returns 0 when Android native IME resize is active (prevents double-offset)", () => {
    expect(
      computeKeyboardOffsetPx({
        nativeImeOpen: true,
        innerHeight: 840,
        visualViewport: { height: 500, offsetTop: 0 },
      }),
    ).toBe(0);
  });

  it("returns 0 when visualViewport is unavailable", () => {
    expect(
      computeKeyboardOffsetPx({
        nativeImeOpen: false,
        innerHeight: 840,
        visualViewport: null,
      }),
    ).toBe(0);
  });

  it("returns rounded keyboard height above the 60px threshold when using visualViewport fallback", () => {
    expect(
      computeKeyboardOffsetPx({
        nativeImeOpen: false,
        innerHeight: 840,
        visualViewport: { height: 512.4, offsetTop: 0 },
      }),
    ).toBe(328);
  });

  it("ignores small viewport deltas at or below 60px", () => {
    expect(
      computeKeyboardOffsetPx({
        nativeImeOpen: false,
        innerHeight: 840,
        visualViewport: { height: 780, offsetTop: 0 },
      }),
    ).toBe(0);
  });

  it("subtracts visualViewport.offsetTop and clamps negative values to 0", () => {
    expect(
      computeKeyboardOffsetPx({
        nativeImeOpen: false,
        innerHeight: 840,
        visualViewport: { height: 600, offsetTop: 100 },
      }),
    ).toBe(140);

    expect(
      computeKeyboardOffsetPx({
        nativeImeOpen: false,
        innerHeight: 840,
        visualViewport: { height: 840, offsetTop: 20 },
      }),
    ).toBe(0);
  });
});

describe("attachAndroidImeBridge", () => {
  it("reads initial dataset flag and keeps bridge alive across overlapping subscribers", () => {
    const fakeWin: { __paperkiteSetImeOpen?: (open: boolean) => void } = {};
    const fakeDoc = { documentElement: { dataset: { paperkiteImeOpen: "1" } } };

    expect(readNativeImeOpenFromDocument(fakeDoc)).toBe(true);

    const detachA = attachAndroidImeBridge(fakeWin, fakeDoc);
    const detachB = attachAndroidImeBridge(fakeWin, fakeDoc);
    expect(typeof fakeWin.__paperkiteSetImeOpen).toBe("function");

    // First unmount (e.g. leaving page during transition) must NOT remove the global bridge.
    detachA();
    expect(typeof fakeWin.__paperkiteSetImeOpen).toBe("function");

    fakeWin.__paperkiteSetImeOpen?.(false);

    // Detaching same subscriber twice is idempotent; bridge stays until final subscriber detaches.
    detachA();
    expect(typeof fakeWin.__paperkiteSetImeOpen).toBe("function");

    detachB();
    expect(fakeWin.__paperkiteSetImeOpen).toBeUndefined();
  });
});

describe("isEditableElement", () => {
  it("recognizes input, textarea, contenteditable, and EditContext-backed elements", () => {
    expect(isEditableElement(null)).toBe(false);
    expect(isEditableElement({ tagName: "DIV" } as unknown as Element)).toBe(false);
    expect(isEditableElement({ tagName: "INPUT" } as unknown as Element)).toBe(true);
    expect(isEditableElement({ tagName: "TEXTAREA" } as unknown as Element)).toBe(true);
    expect(
      isEditableElement({ tagName: "DIV", isContentEditable: true } as unknown as Element),
    ).toBe(true);
    expect(
      isEditableElement({
        tagName: "DIV",
        isContentEditable: false,
        editContext: {},
      } as unknown as Element),
    ).toBe(true);
  });
});
