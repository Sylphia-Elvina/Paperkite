import { createRenderer, defineComponent, h } from "vue";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  attachAndroidImeBridge,
  computeKeyboardOffsetPx,
  isEditableElement,
  readNativeImeOpenFromDocument,
  useGlobalImeDomSync,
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

describe("useGlobalImeDomSync viewport orientation reset", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("resets baselineHeight when viewport width shifts > 40px so rotation/split-screen is not misread as IME open", async () => {
    const winListeners = new Map<string, Set<() => void>>();
    const docListeners = new Map<string, Set<() => void>>();
    const vvListeners = new Map<string, Set<() => void>>();

    const add = (map: Map<string, Set<() => void>>, type: string, cb: () => void) => {
      let set = map.get(type);
      if (!set) {
        set = new Set();
        map.set(type, set);
      }
      set.add(cb);
    };
    const remove = (map: Map<string, Set<() => void>>, type: string, cb: () => void) => {
      map.get(type)?.delete(cb);
    };
    const emit = (map: Map<string, Set<() => void>>, type: string) => {
      for (const cb of map.get(type) ?? []) cb();
    };

    const fakeVisualViewport = {
      width: 390,
      height: 844,
      offsetTop: 0,
      addEventListener: (t: string, cb: () => void) => add(vvListeners, t, cb),
      removeEventListener: (t: string, cb: () => void) => remove(vvListeners, t, cb),
    };
    const fakeWindow = {
      innerWidth: 390,
      innerHeight: 844,
      visualViewport: fakeVisualViewport,
      addEventListener: (t: string, cb: () => void) => add(winListeners, t, cb),
      removeEventListener: (t: string, cb: () => void) => remove(winListeners, t, cb),
    };
    const dataset: Record<string, string | undefined> = {};
    const fakeDocument = {
      documentElement: { dataset },
      activeElement: { tagName: "TEXTAREA" } as Element,
      addEventListener: (t: string, cb: () => void) => add(docListeners, t, cb),
      removeEventListener: (t: string, cb: () => void) => remove(docListeners, t, cb),
    };

    vi.stubGlobal("window", fakeWindow);
    vi.stubGlobal("document", fakeDocument);

    const renderer = createRenderer<Record<string, unknown>, Record<string, unknown>>({
      createElement: () => ({}),
      createText: () => ({}),
      createComment: () => ({}),
      setText: () => {},
      setElementText: () => {},
      insert: () => {},
      remove: () => {},
      parentNode: () => null,
      nextSibling: () => null,
      patchProp: () => {},
    });

    const Comp = defineComponent({
      setup() {
        useGlobalImeDomSync();
        return () => h("div");
      },
    });

    const app = renderer.createApp(Comp);
    app.mount({});
    try {
      expect(dataset.paperkiteImeVisible).toBe("0");

      // Split-screen / orientation change: width shifts > 40px while height drops > 120px.
      fakeWindow.innerWidth = 520;
      fakeWindow.innerHeight = 420;
      fakeVisualViewport.width = 520;
      fakeVisualViewport.height = 420;
      emit(vvListeners, "resize");
      expect(dataset.paperkiteImeVisible).toBe("0");

      // Subsequent real keyboard shrink at the same width MUST still detect IME visible.
      fakeVisualViewport.height = 240;
      emit(vvListeners, "resize");
      expect(dataset.paperkiteImeVisible).toBe("1");

      // Rotating to landscape (>= 768px) resets baseline and clears IME visible flag.
      fakeWindow.innerWidth = 844;
      fakeWindow.innerHeight = 390;
      fakeVisualViewport.width = 844;
      fakeVisualViewport.height = 390;
      emit(winListeners, "resize");
      expect(dataset.paperkiteImeVisible).toBe("0");
    } finally {
      app.unmount();
    }
  });
});
