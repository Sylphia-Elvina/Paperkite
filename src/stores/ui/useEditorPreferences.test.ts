import { beforeEach, describe, expect, it } from "vitest";
import {
  DEFAULT_QUICK_TOOL_ORDER,
  useEditorPreferences,
} from "@/stores/ui/useEditorPreferences";

function installMockLocalStorage(initial: Record<string, string> = {}) {
  const map = new Map<string, string>(Object.entries(initial));
  Object.defineProperty(globalThis, "localStorage", {
    configurable: true,
    value: {
      getItem: (key: string) => map.get(key) ?? null,
      setItem: (key: string, value: string) => {
        map.set(key, String(value));
      },
      removeItem: (key: string) => {
        map.delete(key);
      },
      clear: () => {
        map.clear();
      },
    },
  });
}

describe("useEditorPreferences quick tools legacy compatibility", () => {
  beforeEach(() => {
    installMockLocalStorage();
  });

  it("silently strips legacy removed 'trash' and unknown tool IDs from persisted localStorage", () => {
    installMockLocalStorage({
      "paperkite.ui.quickToolsOrder": JSON.stringify([
        "trash",
        "theme",
        "unknown-tool",
        "copy",
        "theme",
      ]),
      "paperkite.ui.quickToolsHidden": JSON.stringify(["trash", "pure", "ghost"]),
    });

    const prefs = useEditorPreferences();

    expect(prefs.quickToolOrder.value).not.toContain("trash");
    expect(prefs.quickToolOrder.value).not.toContain("unknown-tool");
    expect(prefs.quickToolOrder.value[0]).toBe("theme");
    expect(prefs.quickToolOrder.value[1]).toBe("copy");
    expect(new Set(prefs.quickToolOrder.value)).toEqual(new Set(DEFAULT_QUICK_TOOL_ORDER));
    expect(prefs.quickToolOrder.value).toHaveLength(DEFAULT_QUICK_TOOL_ORDER.length);

    expect(prefs.hiddenQuickTools.value).toEqual(["pure"]);
  });

  it("falls back safely on empty array, all-invalid IDs, non-array JSON, and malformed JSON", () => {
    // 1. Empty arrays
    installMockLocalStorage({
      "paperkite.ui.quickToolsOrder": JSON.stringify([]),
      "paperkite.ui.quickToolsHidden": JSON.stringify([]),
    });
    const emptyPrefs = useEditorPreferences();
    expect(emptyPrefs.quickToolOrder.value).toEqual([...DEFAULT_QUICK_TOOL_ORDER]);
    expect(emptyPrefs.hiddenQuickTools.value).toEqual([]);

    // 2. All-invalid IDs
    installMockLocalStorage({
      "paperkite.ui.quickToolsOrder": JSON.stringify(["trash", "unknown-1", "unknown-2"]),
      "paperkite.ui.quickToolsHidden": JSON.stringify(["trash", "ghost"]),
    });
    const invalidPrefs = useEditorPreferences();
    expect(invalidPrefs.quickToolOrder.value).toEqual([...DEFAULT_QUICK_TOOL_ORDER]);
    expect(invalidPrefs.hiddenQuickTools.value).toEqual([]);

    // 3. Non-array JSON values
    for (const raw of ["{}", "null", "123", '"theme"']) {
      installMockLocalStorage({
        "paperkite.ui.quickToolsOrder": raw,
        "paperkite.ui.quickToolsHidden": raw,
      });
      const nonArrayPrefs = useEditorPreferences();
      expect(nonArrayPrefs.quickToolOrder.value).toEqual([...DEFAULT_QUICK_TOOL_ORDER]);
      expect(nonArrayPrefs.hiddenQuickTools.value).toEqual([]);
    }

    // 4. Malformed JSON
    installMockLocalStorage({
      "paperkite.ui.quickToolsOrder": "{bad-json",
      "paperkite.ui.quickToolsHidden": "[not-closed",
    });
    const brokenPrefs = useEditorPreferences();
    expect(brokenPrefs.quickToolOrder.value).toEqual([...DEFAULT_QUICK_TOOL_ORDER]);
    expect(brokenPrefs.hiddenQuickTools.value).toEqual([]);
  });
});
