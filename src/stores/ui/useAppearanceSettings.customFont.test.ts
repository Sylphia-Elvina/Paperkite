import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { nextTick } from "vue";
import { createPinia, setActivePinia } from "pinia";
import type { CustomFontInfo, PickCustomFontCandidateResult } from "@/types/models";

const mockApi = vi.hoisted(() => ({
  getCustomFontInfo: vi.fn<() => Promise<CustomFontInfo | null>>(),
  pickCustomFontCandidate: vi.fn<() => Promise<PickCustomFontCandidateResult>>(),
  readCustomFontBytes: vi.fn<(token?: string) => Promise<ArrayBuffer>>(),
  commitCustomFontImport: vi.fn<(token: string) => Promise<CustomFontInfo>>(),
  discardCustomFontImport: vi.fn<(token?: string) => Promise<void>>(),
  clearCustomFont: vi.fn<() => Promise<void>>(),
  writeClientLog: vi.fn().mockResolvedValue(undefined),
}));

const mockIsTauri = vi.hoisted(() => vi.fn(() => true));

vi.mock("@/api/tauri", () => ({
  api: mockApi,
  isTauriRuntime: mockIsTauri,
}));

import { CUSTOM_FONT_FAMILY_NAME, useAppearanceSettings } from "./useAppearanceSettings";

function createMemoryStorage(): Storage {
  const map = new Map<string, string>();
  return {
    get length() {
      return map.size;
    },
    clear() {
      map.clear();
    },
    getItem(key: string) {
      return map.has(key) ? map.get(key)! : null;
    },
    key(index: number) {
      return Array.from(map.keys())[index] ?? null;
    },
    removeItem(key: string) {
      map.delete(key);
    },
    setItem(key: string, value: string) {
      map.set(key, String(value));
    },
  };
}

class FakeFontFace {
  family: string;
  source: ArrayBuffer;
  static shouldFailLoad = false;
  static pendingLoadResolver: (() => void) | null = null;
  static deferNextLoad = false;

  constructor(family: string, source: ArrayBuffer) {
    this.family = family;
    this.source = source;
  }

  async load(): Promise<FakeFontFace> {
    if (FakeFontFace.deferNextLoad) {
      FakeFontFace.deferNextLoad = false;
      await new Promise<void>((resolve) => {
        FakeFontFace.pendingLoadResolver = resolve;
      });
    }
    if (FakeFontFace.shouldFailLoad) {
      throw new Error("invalid sfnt table");
    }
    return this;
  }
}

function createFakeDocument() {
  const props = new Map<string, string>();
  const fonts = new Set<FakeFontFace>();
  return {
    props,
    fonts,
    doc: {
      documentElement: {
        dataset: {} as Record<string, string>,
        style: {
          setProperty(name: string, val: string) {
            props.set(name, val);
          },
        },
      },
      fonts: {
        add(face: FakeFontFace) {
          fonts.add(face);
        },
        delete(face: FakeFontFace) {
          return fonts.delete(face);
        },
        forEach(cb: (face: FakeFontFace) => void) {
          for (const f of Array.from(fonts)) cb(f);
        },
      },
    },
  };
}

const SAMPLE_INFO: CustomFontInfo = {
  schemaVersion: 1,
  displayName: "TestSerif.ttf",
  fileName: "custom-font-01TEST00000000000000000000.ttf",
  format: "ttf",
  sizeBytes: 4096,
  updatedAt: "2026-12-29T08:00:00Z",
};

describe("useAppearanceSettings custom font lifecycle", () => {
  let fakeEnv: ReturnType<typeof createFakeDocument>;

  beforeEach(() => {
    setActivePinia(createPinia());
    vi.stubGlobal("localStorage", createMemoryStorage());
    fakeEnv = createFakeDocument();
    FakeFontFace.shouldFailLoad = false;
    FakeFontFace.deferNextLoad = false;
    FakeFontFace.pendingLoadResolver = null;
    vi.stubGlobal("document", fakeEnv.doc);
    vi.stubGlobal("FontFace", FakeFontFace);
    mockIsTauri.mockReturnValue(true);
    mockApi.getCustomFontInfo.mockReset();
    mockApi.pickCustomFontCandidate.mockReset();
    mockApi.readCustomFontBytes.mockReset();
    mockApi.commitCustomFontImport.mockReset();
    mockApi.discardCustomFontImport.mockReset().mockResolvedValue(undefined);
    mockApi.clearCustomFont.mockReset().mockResolvedValue(undefined);
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("loads and registers PaperkiteCustomFont on startup when custom preset is active", async () => {
    localStorage.setItem(
      "paperkite.ui.typography",
      JSON.stringify({ fontPreset: "custom" }),
    );
    localStorage.setItem("paperkite.ui.typographyVersion", "3");

    const bytes = new Uint8Array([0x00, 0x01, 0x00, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]).buffer;
    mockApi.getCustomFontInfo.mockResolvedValue(SAMPLE_INFO);
    mockApi.readCustomFontBytes.mockResolvedValue(bytes);

    const appearance = useAppearanceSettings();
    expect(appearance.typography.value.fontPreset).toBe("custom");
    expect(fakeEnv.props.get("--editor-font-family")).toBe("var(--font-custom)");

    const onFallback = vi.fn();
    await appearance.initCustomFont({ onFallback });

    expect(onFallback).not.toHaveBeenCalled();
    expect(appearance.customFontInfo.value).toEqual(SAMPLE_INFO);
    expect(appearance.customFontLoaded.value).toBe(true);
    expect(appearance.customFontInitialized.value).toBe(true);
    expect(fakeEnv.fonts.size).toBe(1);
    expect(Array.from(fakeEnv.fonts)[0].family).toBe(CUSTOM_FONT_FAMILY_NAME);
  });

  it("verifies candidate with FontFace.load BEFORE committing and cleans up on replace/clear", async () => {
    const bytes1 = new Uint8Array([0x00, 0x01, 0x00, 0x00, 0, 1, 1, 1, 1, 1, 1, 1]).buffer;
    const bytes2 = new Uint8Array([0x4f, 0x54, 0x54, 0x4f, 0, 1, 2, 2, 2, 2, 2, 2]).buffer;
    const secondInfo: CustomFontInfo = {
      ...SAMPLE_INFO,
      displayName: "Second.otf",
      fileName: "custom-font-01TEST00000000000000000001.otf",
      format: "otf",
    };

    mockApi.pickCustomFontCandidate
      .mockResolvedValueOnce({
        picked: true,
        cancelled: false,
        token: "tok-1",
        displayName: SAMPLE_INFO.displayName,
        format: "ttf",
        sizeBytes: bytes1.byteLength,
      })
      .mockResolvedValueOnce({
        picked: true,
        cancelled: false,
        token: "tok-2",
        displayName: secondInfo.displayName,
        format: "otf",
        sizeBytes: bytes2.byteLength,
      });
    mockApi.readCustomFontBytes
      .mockResolvedValueOnce(bytes1)
      .mockResolvedValueOnce(bytes2);
    mockApi.commitCustomFontImport
      .mockResolvedValueOnce(SAMPLE_INFO)
      .mockResolvedValueOnce(secondInfo);

    const appearance = useAppearanceSettings();
    await appearance.importCustomFont();
    expect(mockApi.readCustomFontBytes).toHaveBeenNthCalledWith(1, "tok-1");
    expect(mockApi.commitCustomFontImport).toHaveBeenNthCalledWith(1, "tok-1");
    expect(appearance.typography.value.fontPreset).toBe("custom");
    expect(fakeEnv.fonts.size).toBe(1);

    await appearance.importCustomFont();
    expect(mockApi.commitCustomFontImport).toHaveBeenNthCalledWith(2, "tok-2");
    expect(appearance.customFontInfo.value?.displayName).toBe("Second.otf");
    expect(fakeEnv.fonts.size).toBe(1);

    await appearance.clearCustomFont();
    expect(appearance.customFontInfo.value).toBeNull();
    expect(appearance.customFontLoaded.value).toBe(false);
    expect(appearance.typography.value.fontPreset).toBe("sans");
    expect(fakeEnv.fonts.size).toBe(0);
  });

  it("keeps existing active font intact when replacing with a font rejected by FontFace.load()", async () => {
    const validBytes = new Uint8Array([0x00, 0x01, 0x00, 0x00, 0, 1, 1, 1, 1, 1, 1, 1]).buffer;
    const brokenBytes = new Uint8Array([0x00, 0x01, 0x00, 0x00, 0, 1, 9, 9, 9, 9, 9, 9]).buffer;

    mockApi.pickCustomFontCandidate
      .mockResolvedValueOnce({
        picked: true,
        cancelled: false,
        token: "tok-ok",
        displayName: SAMPLE_INFO.displayName,
        format: "ttf",
        sizeBytes: validBytes.byteLength,
      })
      .mockResolvedValueOnce({
        picked: true,
        cancelled: false,
        token: "tok-broken",
        displayName: "Broken.ttf",
        format: "ttf",
        sizeBytes: brokenBytes.byteLength,
      });
    mockApi.readCustomFontBytes
      .mockResolvedValueOnce(validBytes)
      .mockResolvedValueOnce(brokenBytes);
    mockApi.commitCustomFontImport.mockResolvedValueOnce(SAMPLE_INFO);

    const appearance = useAppearanceSettings();
    await appearance.importCustomFont();
    expect(appearance.customFontInfo.value?.displayName).toBe("TestSerif.ttf");
    expect(fakeEnv.fonts.size).toBe(1);

    // Replacement fails rendering verification -> must discard candidate and NOT touch existing font
    FakeFontFace.shouldFailLoad = true;
    await expect(appearance.importCustomFont()).rejects.toThrow("无法被渲染引擎解析");

    expect(mockApi.discardCustomFontImport).toHaveBeenCalledWith("tok-broken");
    expect(mockApi.commitCustomFontImport).toHaveBeenCalledTimes(1);
    expect(mockApi.clearCustomFont).not.toHaveBeenCalled();
    expect(appearance.customFontInfo.value?.displayName).toBe("TestSerif.ttf");
    expect(appearance.customFontLoaded.value).toBe(true);
    expect(appearance.typography.value.fontPreset).toBe("custom");
    expect(fakeEnv.fonts.size).toBe(1);
  });

  it("leaves state untouched when file picker is cancelled", async () => {
    mockApi.pickCustomFontCandidate.mockResolvedValueOnce({
      picked: false,
      cancelled: true,
      token: null,
      displayName: null,
      format: null,
      sizeBytes: null,
    });

    const appearance = useAppearanceSettings();
    const res = await appearance.importCustomFont();
    expect(res.cancelled).toBe(true);
    expect(res.imported).toBe(false);
    expect(appearance.typography.value.fontPreset).toBe("sans");
    expect(mockApi.commitCustomFontImport).not.toHaveBeenCalled();
  });

  it("drops stale FontFace registration if clearCustomFont runs during slow face.load()", async () => {
    const slowBytes = new Uint8Array([0x00, 0x01, 0x00, 0x00, 0, 1, 3, 3, 3, 3, 3, 3]).buffer;
    mockApi.pickCustomFontCandidate.mockResolvedValueOnce({
      picked: true,
      cancelled: false,
      token: "tok-slow",
      displayName: "SlowCJK.ttf",
      format: "ttf",
      sizeBytes: slowBytes.byteLength,
    });
    mockApi.readCustomFontBytes.mockResolvedValueOnce(slowBytes);
    FakeFontFace.deferNextLoad = true;

    const appearance = useAppearanceSettings();
    const importPromise = appearance.importCustomFont();
    // Wait until face.load() is suspended
    await vi.waitFor(() => {
      expect(FakeFontFace.pendingLoadResolver).not.toBeNull();
    });

    // Concurrently clear custom font while face.load() is still in flight
    await appearance.clearCustomFont();
    FakeFontFace.pendingLoadResolver?.();

    const importRes = await importPromise;
    expect(importRes.cancelled).toBe(true);
    expect(mockApi.discardCustomFontImport).toHaveBeenCalledWith("tok-slow");
    expect(mockApi.commitCustomFontImport).not.toHaveBeenCalled();
    expect(appearance.customFontInfo.value).toBeNull();
    expect(appearance.customFontLoaded.value).toBe(false);
    expect(appearance.typography.value.fontPreset).toBe("sans");
    expect(fakeEnv.fonts.size).toBe(0);
  });

  it("clears stale customFontInfo and notifies fallback when file disappears at runtime", async () => {
    mockApi.getCustomFontInfo.mockResolvedValue(SAMPLE_INFO);
    mockApi.readCustomFontBytes.mockRejectedValue({
      code: "NOT_FOUND",
      message: "自定义字体文件不存在或已被移除",
    });

    const appearance = useAppearanceSettings();
    const onFallback = vi.fn();
    await appearance.initCustomFont({ onFallback });
    expect(appearance.customFontInfo.value).toEqual(SAMPLE_INFO);

    // User switches from sans to custom after file was deleted externally
    appearance.typography.value.fontPreset = "custom";
    await nextTick();
    await vi.waitFor(() => {
      expect(appearance.typography.value.fontPreset).toBe("sans");
    });

    expect(appearance.customFontInfo.value).toBeNull();
    expect(appearance.customFontLoaded.value).toBe(false);
    expect(onFallback).toHaveBeenCalledTimes(1);
  });

  it("falls back smoothly to sans when local custom font file is missing on startup", async () => {
    localStorage.setItem(
      "paperkite.ui.typography",
      JSON.stringify({ fontPreset: "custom" }),
    );
    localStorage.setItem("paperkite.ui.typographyVersion", "3");
    mockApi.getCustomFontInfo.mockResolvedValue(null);

    const appearance = useAppearanceSettings();
    const onFallback = vi.fn();
    await appearance.initCustomFont({ onFallback });

    expect(appearance.typography.value.fontPreset).toBe("sans");
    expect(appearance.customFontLoaded.value).toBe(false);
    expect(onFallback).toHaveBeenCalledTimes(1);
  });

  it("falls back to sans and reports error when FontFace.load() throws on corrupt binary on startup", async () => {
    localStorage.setItem(
      "paperkite.ui.typography",
      JSON.stringify({ fontPreset: "custom" }),
    );
    localStorage.setItem("paperkite.ui.typographyVersion", "3");

    const corruptBytes = new Uint8Array([0x00, 0x01, 0x00, 0x00, 0, 1, 9, 9, 9, 9, 9, 9]).buffer;
    mockApi.getCustomFontInfo.mockResolvedValue(SAMPLE_INFO);
    mockApi.readCustomFontBytes.mockResolvedValue(corruptBytes);
    FakeFontFace.shouldFailLoad = true;

    const appearance = useAppearanceSettings();
    const onFallback = vi.fn();
    await appearance.initCustomFont({ onFallback });

    expect(appearance.typography.value.fontPreset).toBe("sans");
    expect(appearance.customFontLoaded.value).toBe(false);
    expect(appearance.customFontError.value).toContain("回退为系统黑体");
    expect(onFallback).toHaveBeenCalledTimes(1);
    expect(fakeEnv.fonts.size).toBe(0);
  });
});
