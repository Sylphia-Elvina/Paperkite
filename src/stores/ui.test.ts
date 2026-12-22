import { createPinia, setActivePinia } from "pinia";
import { nextTick } from "vue";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import { DEFAULT_PRIVACY_SETTINGS, useUiStore } from "./ui";

function createMemoryStorage(): Storage {
  const store = new Map<string, string>();
  return {
    get length() {
      return store.size;
    },
    clear() {
      store.clear();
    },
    getItem(key: string) {
      return store.has(key) ? store.get(key)! : null;
    },
    key(index: number) {
      return Array.from(store.keys())[index] ?? null;
    },
    removeItem(key: string) {
      store.delete(key);
    },
    setItem(key: string, value: string) {
      store.set(key, String(value));
    },
  };
}

function createFakeDocument() {
  const cssVars = new Map<string, string>();
  const dataset: Record<string, string> = {};
  return {
    cssVars,
    dataset,
    doc: {
      documentElement: {
        dataset,
        style: {
          setProperty(name: string, value: string) {
            cssVars.set(name, value);
          },
        },
      },
    },
  };
}

describe("ui store privacy & persistence", () => {
  const originalLocalStorage = globalThis.localStorage;
  const originalDocument = globalThis.document;
  let storage: Storage;
  let fakeDom: ReturnType<typeof createFakeDocument>;

  beforeEach(() => {
    storage = createMemoryStorage();
    fakeDom = createFakeDocument();
    Object.defineProperty(globalThis, "localStorage", {
      value: storage,
      configurable: true,
      writable: true,
    });
    Object.defineProperty(globalThis, "document", {
      value: fakeDom.doc,
      configurable: true,
      writable: true,
    });
    setActivePinia(createPinia());
  });

  afterEach(() => {
    Object.defineProperty(globalThis, "localStorage", {
      value: originalLocalStorage,
      configurable: true,
      writable: true,
    });
    Object.defineProperty(globalThis, "document", {
      value: originalDocument,
      configurable: true,
      writable: true,
    });
  });

  it("persists pureMode and privacy settings while keeping focusMode session-only", async () => {
    const ui = useUiStore();
    expect(ui.pureMode).toBe(false);
    expect(ui.focusMode).toBe(false);
    expect(ui.isPrivacyActive).toBe(false);

    ui.pureMode = true;
    ui.focusMode = true;
    ui.setPrivacyEnabled(true);
    ui.setPrivacyBlurEnabled(true);
    ui.privacy.fadeIntensity = 88;
    ui.privacy.blurIntensity = 70;
    ui.privacy.focusScope = "sentence";
    await nextTick();

    // Simulate application restart with a fresh Pinia instance
    setActivePinia(createPinia());
    const reloaded = useUiStore();
    expect(reloaded.pureMode).toBe(true);
    expect(reloaded.focusMode).toBe(false);
    expect(reloaded.isPrivacyActive).toBe(true);
    expect(reloaded.privacy).toEqual({
      enabled: true,
      fadeEnabled: true,
      fadeIntensity: 88,
      blurEnabled: true,
      blurIntensity: 70,
      focusScope: "sentence",
    });
  });

  it("guards against leaving privacy master switch enabled with both modes turned off", () => {
    const ui = useUiStore();
    ui.setPrivacyEnabled(true);
    expect(ui.isPrivacyActive).toBe(true);

    // Turning off the only active sub-mode disables the master switch
    ui.setPrivacyFadeEnabled(false);
    expect(ui.privacy.fadeEnabled).toBe(false);
    expect(ui.privacy.blurEnabled).toBe(false);
    expect(ui.privacy.enabled).toBe(false);
    expect(ui.isPrivacyActive).toBe(false);

    // Re-enabling master switch when both sub-modes are off restores fadeEnabled
    ui.setPrivacyEnabled(true);
    expect(ui.privacy.enabled).toBe(true);
    expect(ui.privacy.fadeEnabled).toBe(true);
    expect(ui.isPrivacyActive).toBe(true);
  });

  it("resets privacy parameters without turning off an active privacy session", () => {
    const ui = useUiStore();
    ui.setPrivacyEnabled(true);
    ui.setPrivacyBlurEnabled(true);
    ui.privacy.fadeIntensity = 42;
    ui.privacy.focusScope = "paragraph";

    ui.resetPrivacySettings();
    expect(ui.privacy).toEqual({
      ...DEFAULT_PRIVACY_SETTINGS,
      enabled: true,
    });
  });

  it("syncs privacy CSS variables to documentElement and appends privacy to legacy tool order", async () => {
    storage.setItem("paperkite.ui.quickToolsOrder", JSON.stringify(["copy", "pure", "plot"]));
    setActivePinia(createPinia());

    const ui = useUiStore();
    expect(ui.quickToolOrder).toContain("privacy");

    ui.setPrivacyBlurEnabled(true);
    ui.privacy.blurIntensity = 50;
    await nextTick();

    expect(fakeDom.cssVars.get("--privacy-dim-color")).toContain("color-mix");
    expect(fakeDom.cssVars.get("--privacy-dim-blur")).not.toBe("0px");
  });
});
