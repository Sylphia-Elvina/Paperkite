import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import {
  TYPOGRAPHY_BOUNDS,
  clampTypographyNumber,
  useAppearanceSettings,
} from "./useAppearanceSettings";
import { useEditorPreferences } from "./useEditorPreferences";
import { useSidebarViewState } from "./useSidebarViewState";
import { DEFAULT_NUMBERING_CONFIG, sanitizeNumberingConfig } from "@/utils/numbering";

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

describe("UI config boundary validation & sidebar cleanup", () => {
  beforeEach(() => {
    setActivePinia(createPinia());
    vi.stubGlobal("localStorage", createMemoryStorage());
  });

  afterEach(() => {
    vi.unstubAllGlobals();
  });

  it("clamps NaN, Infinity, and out-of-range typography numbers safely", () => {
    expect(clampTypographyNumber(Number.NaN, 13, 24, 16)).toBe(16);
    expect(clampTypographyNumber(Number.POSITIVE_INFINITY, 13, 24, 16)).toBe(16);
    expect(clampTypographyNumber(-99, 13, 24, 16)).toBe(13);
    expect(clampTypographyNumber(999, 13, 24, 16)).toBe(24);
    expect(clampTypographyNumber("20", 13, 24, 16)).toBe(16);

    localStorage.setItem(
      "paperkite.ui.typography",
      JSON.stringify({
        fontPreset: "unknown-font",
        fontSize: 999,
        lineHeight: 0.2,
        paragraphSpacing: -5,
        maxWidth: 99999,
      }),
    );
    localStorage.setItem("paperkite.ui.typographyVersion", "3");

    const appearance = useAppearanceSettings();
    expect(appearance.typography.value.fontPreset).toBe("sans");
    expect(appearance.typography.value.fontSize).toBe(TYPOGRAPHY_BOUNDS.fontSize.max);
    expect(appearance.typography.value.lineHeight).toBe(TYPOGRAPHY_BOUNDS.lineHeight.min);
    expect(appearance.typography.value.paragraphSpacing).toBe(
      TYPOGRAPHY_BOUNDS.paragraphSpacing.min,
    );
    expect(appearance.typography.value.maxWidth).toBe(TYPOGRAPHY_BOUNDS.maxWidth.max);
  });

  it("sanitizes malformed numbering config payloads (arrays, primitives, unknown enums)", () => {
    expect(sanitizeNumberingConfig(null)).toEqual(DEFAULT_NUMBERING_CONFIG);
    expect(sanitizeNumberingConfig(["cn", "num"])).toEqual(DEFAULT_NUMBERING_CONFIG);
    expect(
      sanitizeNumberingConfig({
        volumeStyle: "invalid",
        chapterStyle: "en",
        chapterCountMode: "bogus",
      }),
    ).toEqual({
      volumeStyle: "cn",
      chapterStyle: "en",
      chapterCountMode: "book",
    });

    localStorage.setItem(
      "paperkite.ui.numbering",
      JSON.stringify({
        volumeStyle: "bad-value",
        chapterStyle: "num",
        chapterCountMode: "volume",
      }),
    );
    const prefs = useEditorPreferences();
    expect(prefs.numbering.value).toEqual({
      volumeStyle: "cn",
      chapterStyle: "num",
      chapterCountMode: "volume",
    });
  });

  it("removes per-book sidebar state when a book is deleted", () => {
    const sidebar = useSidebarViewState();
    sidebar.setEntityFilterText("book-1", "角色甲");
    sidebar.setNoteTagGroup("book-2", "设定");
    expect("book-1" in sidebar.bookSidebarStates.value).toBe(true);
    expect("book-2" in sidebar.bookSidebarStates.value).toBe(true);

    sidebar.removeBookSidebarState("book-1");
    expect("book-1" in sidebar.bookSidebarStates.value).toBe(false);
    expect("book-2" in sidebar.bookSidebarStates.value).toBe(true);

    // Removing unknown or empty IDs is a safe no-op
    sidebar.removeBookSidebarState("non-existent");
    sidebar.removeBookSidebarState("");
    expect("book-2" in sidebar.bookSidebarStates.value).toBe(true);
  });
});
