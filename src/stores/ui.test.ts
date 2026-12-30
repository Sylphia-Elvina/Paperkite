import { createPinia, setActivePinia } from "pinia";
import { nextTick } from "vue";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import {
  calcPrivacyFadeMix,
  DEFAULT_PRIVACY_SETTINGS,
  migrateLegacyPrivacyFade,
  useUiStore,
} from "./ui";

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
    ui.privacy.focusFadeIntensity = 20;
    ui.privacy.dimFadeIntensity = 100;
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
      focusFadeIntensity: 20,
      dimFadeIntensity: 100,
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
    ui.privacy.focusFadeIntensity = 42;
    ui.privacy.dimFadeIntensity = 95;
    ui.privacy.focusScope = "paragraph";

    ui.resetPrivacySettings();
    expect(ui.privacy).toEqual({
      ...DEFAULT_PRIVACY_SETTINGS,
      enabled: true,
    });
  });

  it("maps focus/dim fade intensities on the same 0..100 scale and migrates legacy fadeIntensity", async () => {
    expect(calcPrivacyFadeMix(0)).toBe(100);
    expect(calcPrivacyFadeMix(100)).toBe(1);
    expect(calcPrivacyFadeMix(50)).toBe(50.5);

    const migrated = migrateLegacyPrivacyFade(75);
    expect(migrated.focusFadeIntensity).toBeGreaterThan(0);
    expect(migrated.dimFadeIntensity).toBeGreaterThan(migrated.focusFadeIntensity);

    storage.setItem(
      "paperkite.ui.privacyMode",
      JSON.stringify({
        enabled: true,
        fadeEnabled: true,
        fadeIntensity: 75,
        blurEnabled: false,
        blurIntensity: 55,
        focusScope: "visual-line",
      }),
    );
    setActivePinia(createPinia());
    const ui = useUiStore();
    expect(ui.privacy.focusFadeIntensity).toBe(migrated.focusFadeIntensity);
    expect(ui.privacy.dimFadeIntensity).toBe(migrated.dimFadeIntensity);

    ui.privacy.focusFadeIntensity = 0;
    ui.privacy.dimFadeIntensity = 100;
    await nextTick();
    expect(fakeDom.cssVars.get("--privacy-focus-mix")).toBe("100%");
    expect(fakeDom.cssVars.get("--privacy-dim-mix")).toBe("1%");
  });

  it("supports pushing and popping mobile book workspace pages in stack order", () => {
    const ui = useUiStore();
    ui.enterMobileBookHub();
    expect(ui.mobileBookPage).toBe("hub");

    ui.openMobileChapterPage(null, "ch_1");
    expect(ui.mobileBookPage).toBe("chapter");
    expect(ui.mobileBookPageStack).toHaveLength(1);

    ui.pushMobilePage({
      page: "detail",
      detail: { kind: "note", id: "note_1" },
    });
    expect(ui.mobileBookPage).toBe("detail");
    expect(ui.mobileBookDetail).toEqual({ kind: "note", id: "note_1" });
    expect(ui.mobileBookPageStack).toHaveLength(2);

    ui.pushMobilePage({ page: "chapter", chapterId: "ch_2" });
    expect(ui.mobileBookPage).toBe("chapter");
    expect(ui.mobileBookPageStack).toHaveLength(3);

    const prev1 = ui.popMobilePage();
    expect(prev1).toEqual({ page: "detail", detail: { kind: "note", id: "note_1" } });
    expect(ui.mobileBookPage).toBe("detail");

    const prev2 = ui.popMobilePage();
    expect(prev2).toEqual({ page: "chapter", chapterId: "ch_1" });
    expect(ui.mobileBookPage).toBe("chapter");

    const prev3 = ui.popMobilePage();
    expect(prev3).toBeNull();
    expect(ui.mobileBookPage).toBe("hub");
  });

  it("syncs privacy CSS variables to documentElement and appends privacy to legacy tool order", async () => {
    storage.setItem(
      "paperkite.ui.quickToolsOrder",
      JSON.stringify(["copy", "transfer", "pure", "plot"]),
    );
    storage.setItem("paperkite.ui.quickToolsHidden", JSON.stringify(["transfer", "plot"]));
    setActivePinia(createPinia());

    const ui = useUiStore();
    expect(ui.quickToolOrder).toContain("privacy");
    expect(ui.quickToolOrder).not.toContain("transfer");
    expect(ui.hiddenQuickTools).not.toContain("transfer");
    expect(ui.hiddenQuickTools).toContain("plot");

    ui.setPrivacyBlurEnabled(true);
    ui.privacy.blurIntensity = 50;
    await nextTick();

    expect(fakeDom.cssVars.get("--privacy-dim-color")).toContain("color-mix");
    expect(fakeDom.cssVars.get("--privacy-dim-blur")).not.toBe("0px");
  });

  it("handles mobile page stack push/replace/pop, dedup, and overlay mutual exclusion", () => {
    const ui = useUiStore();
    ui.enterMobileBookHub();
    expect(ui.surface).toBe("book");
    expect(ui.mobileBookPage).toBe("hub");

    // Overlays are mutually exclusive
    ui.openMobileLeftDrawer("entities");
    expect(ui.mobileLeftDrawerOpen).toBe(true);
    expect(ui.bookLeftTool).toBe("entities");
    expect(ui.mobileBottomSheetOpen).toBe(false);

    ui.openMobileBottomSheet("appearance");
    expect(ui.mobileBottomSheetOpen).toBe(true);
    expect(ui.bookRightTab).toBe("appearance");
    expect(ui.mobileLeftDrawerOpen).toBe(false);
    expect(ui.mobileEntityPreview).toBeNull();

    ui.openMobileEntityPreview({ entityId: "ent_1", term: "角色甲" });
    expect(ui.mobileEntityPreview).toEqual({ entityId: "ent_1", term: "角色甲" });
    expect(ui.mobileBottomSheetOpen).toBe(false);
    expect(ui.mobileLeftDrawerOpen).toBe(false);

    // Push clears active overlays and deduplicates identical top detail frame
    ui.pushMobilePage({
      page: "detail",
      detail: { kind: "entity", id: "ent_1" },
    });
    expect(ui.mobileEntityPreview).toBeNull();
    expect(ui.mobileBookPageStack).toHaveLength(1);

    ui.pushMobilePage({
      page: "detail",
      detail: { kind: "entity", id: "ent_1" },
    });
    expect(ui.mobileBookPageStack).toHaveLength(1);

    // Replace top frame updates current detail in place
    ui.replaceTopMobilePage({
      page: "detail",
      detail: { kind: "note", id: "note_9" },
    });
    expect(ui.mobileBookPageStack).toHaveLength(1);
    expect(ui.mobileBookDetail).toEqual({ kind: "note", id: "note_9" });

    // Appearances detail pushes instead of resetting stack
    ui.openMobileDetailPage(
      { kind: "entity-appearances", id: "ent_1", name: "角色甲" },
    );
    expect(ui.mobileBookPageStack).toHaveLength(2);

    const back = ui.popMobilePage();
    expect(back).toEqual({ page: "detail", detail: { kind: "note", id: "note_9" } });
    expect(ui.mobileBookPageStack).toHaveLength(1);

    ui.leaveMobileBookToLobby();
    expect(ui.surface).toBe("lobby");
    expect(ui.mobileBookPageStack).toHaveLength(0);
    expect(ui.mobileBookPage).toBe("hub");
  });

  it("isolates per-book sidebar view states across books", () => {
    const ui = useUiStore();
    ui.setOutlineGroup("bk_1", "volume");
    ui.toggleOutlineVolumeCollapse("bk_1", "vol_1");
    ui.setEntityTagGroup("bk_1", "标签一");
    ui.setEntityFilterText("bk_1", "角色甲");
    ui.setNoteTagGroup("bk_1", "标签二");
    ui.setNoteFilterText("bk_1", "笔记甲");

    const state1 = ui.getBookSidebarState("bk_1");
    const state2 = ui.getBookSidebarState("bk_2");

    expect(state1).toEqual({
      outlineGroup: "volume",
      outlineCollapsedVolumeIds: ["vol_1"],
      entityTagGroup: "标签一",
      entityFilterText: "角色甲",
      noteTagGroup: "标签二",
      noteFilterText: "笔记甲",
    });
    expect(state2).toEqual({
      outlineGroup: "book",
      outlineCollapsedVolumeIds: [],
      entityTagGroup: "__all__",
      entityFilterText: "",
      noteTagGroup: "__all__",
      noteFilterText: "",
    });
    expect(ui.isOutlineVolumeCollapsed("bk_1", "vol_1")).toBe(true);
    expect(ui.isOutlineVolumeCollapsed("bk_2", "vol_1")).toBe(false);
    expect(ui.isOutlineVolumeCollapsed(null, "vol_1")).toBe(false);

    ui.expandOutlineVolume("bk_1", "vol_1");
    expect(ui.isOutlineVolumeCollapsed("bk_1", "vol_1")).toBe(false);
  });

  it("defaults chapter, outline, and note formatting to indent-on + single blank line and persists per-doc overrides", async () => {
    const ui = useUiStore();
    expect(ui.typography.docFormatting).toEqual({
      chapter: { firstLineIndent: true, paragraphBlankLine: "single" },
      outline: { firstLineIndent: true, paragraphBlankLine: "single" },
      note: { firstLineIndent: true, paragraphBlankLine: "single" },
    });

    ui.updateDocFormatRule("outline", { firstLineIndent: false, paragraphBlankLine: "multiple" });
    ui.updateDocFormatRule("note", { paragraphBlankLine: "none" });
    await nextTick();

    setActivePinia(createPinia());
    const reloaded = useUiStore();
    expect(reloaded.typography.docFormatting).toEqual({
      chapter: { firstLineIndent: true, paragraphBlankLine: "single" },
      outline: { firstLineIndent: false, paragraphBlankLine: "multiple" },
      note: { firstLineIndent: true, paragraphBlankLine: "none" },
    });
  });

  it("migrates legacy v2 boolean typography settings into chapter docFormatting", () => {
    storage.setItem(
      "paperkite.ui.typography",
      JSON.stringify({
        fontPreset: "kai",
        fontSize: 18,
        lineHeight: 1.85,
        paragraphSpacing: 0.3,
        maxWidth: 800,
        firstLineIndent: false,
        paragraphBlankLine: false,
      }),
    );
    storage.setItem("paperkite.ui.typographyVersion", "2");

    setActivePinia(createPinia());
    const ui = useUiStore();
    expect(ui.typography.fontPreset).toBe("kai");
    expect(ui.typography.fontSize).toBe(18);
    expect(ui.typography.docFormatting).toEqual({
      chapter: { firstLineIndent: false, paragraphBlankLine: "none" },
      outline: { firstLineIndent: true, paragraphBlankLine: "single" },
      note: { firstLineIndent: true, paragraphBlankLine: "single" },
    });
    expect(storage.getItem("paperkite.ui.typographyVersion")).toBe("3");
  });

  it("closeMobileLeftDrawer keeps mobileLeftDetail memory while main page navigation clears it", () => {
    const ui = useUiStore();
    ui.enterMobileBookHub();

    ui.openMobileLeftDetail({ kind: "note", id: "nt_1" });
    expect(ui.mobileLeftDrawerOpen).toBe(true);
    expect(ui.mobileLeftDetail).toEqual({ kind: "note", id: "nt_1" });

    // Closing drawer keeps mobileLeftDetail remembered
    ui.closeMobileLeftDrawer();
    expect(ui.mobileLeftDrawerOpen).toBe(false);
    expect(ui.mobileLeftDetail).toEqual({ kind: "note", id: "nt_1" });

    // Switching main edit page clears mobileLeftDetail
    ui.openMobileChapterPage(null, "ch_1");
    expect(ui.mobileLeftDetail).toBeNull();

    ui.openMobileLeftDetail({ kind: "entity", id: "ent_1" });
    expect(ui.mobileLeftDetail).toEqual({ kind: "entity", id: "ent_1" });
    ui.openMobileDetailPage({ kind: "note", id: "nt_2" });
    expect(ui.mobileLeftDetail).toBeNull();

    ui.openMobileLeftDetail({ kind: "chapter", chapterId: "ch_2" });
    expect(ui.mobileLeftDetail).toEqual({ kind: "chapter", chapterId: "ch_2" });
    ui.backToMobileBookHub();
    expect(ui.mobileLeftDetail).toBeNull();
  });

  it("reconcileMobilePagesAfterSync handles deleted top page vs deleted lower stack frame & drawer detail", () => {
    const baseBook = {
      schemaVersion: 1,
      id: "bk_1",
      title: "测试作品",
      author: "",
      summary: "",
      status: "ongoing" as const,
      createdAt: "2026-12-20T00:00:00Z",
      updatedAt: "2026-12-20T00:00:00Z",
      volumes: [],
      bookOutlines: [],
      entityTagOrder: [],
      noteTagOrder: [],
      chapters: [
        {
          id: "ch_1",
          volumeId: null,
          title: "第一章",
          order: 0,
          format: "plain" as const,
          wordCount: 100,
          updatedAt: "2026-12-20T00:00:00Z",
          hasConflict: false,
        },
        {
          id: "ch_2",
          volumeId: null,
          title: "第二章",
          order: 1,
          format: "plain" as const,
          wordCount: 120,
          updatedAt: "2026-12-20T00:00:00Z",
          hasConflict: false,
        },
      ],
      extensions: {},
    };
    const ent1 = {
      schemaVersion: 1,
      id: "ent_1",
      icon: "user",
      name: "角色甲",
      aliases: [],
      highlightEnabled: true,
      colorToken: "character",
      summaryFields: [],
      detailMarkdown: "",
      tags: [],
      createdAt: "2026-12-20T00:00:00Z",
      updatedAt: "2026-12-20T00:00:00Z",
      extensions: {},
    };
    const note1 = {
      schemaVersion: 1,
      id: "nt_1",
      scope: "book" as const,
      bookId: "bk_1",
      title: "笔记甲",
      tags: [],
      content: "",
      createdAt: "2026-12-20T00:00:00Z",
      updatedAt: "2026-12-20T00:00:00Z",
      extensions: {},
    };

    const ui = useUiStore();
    ui.enterMobileBookHub();

    // Case 1: top page survives, lower frame and drawer detail are deleted
    ui.openMobileChapterPage(null, "ch_1");
    ui.pushMobilePage({ page: "detail", detail: { kind: "entity", id: "ent_1" } });
    ui.pushMobilePage({ page: "chapter", chapterId: "ch_2" });
    ui.openMobileLeftDetail({ kind: "note", id: "nt_1" });

    const res1 = ui.reconcileMobilePagesAfterSync(
      { ...baseBook, chapters: [baseBook.chapters[1]] },
      [ent1],
      [],
    );
    expect(res1).toEqual({ clearedTop: false, clearedDrawerDetail: true });
    expect(ui.mobileLeftDetail).toBeNull();
    expect(ui.mobileBookPage).toBe("chapter");
    expect(ui.mobileBookPageStack).toEqual([
      { page: "detail", detail: { kind: "entity", id: "ent_1" } },
      { page: "chapter", chapterId: "ch_2" },
    ]);

    // Case 2: top page itself is deleted -> clears entire stack back to hub
    const res2 = ui.reconcileMobilePagesAfterSync(
      { ...baseBook, chapters: [] },
      [ent1],
      [note1],
    );
    expect(res2).toEqual({ clearedTop: true, clearedDrawerDetail: false });
    expect(ui.mobileBookPage).toBe("hub");
    expect(ui.mobileBookPageStack).toEqual([]);

    // Case 3: clears deleted mobileEntityPreview, refreshes entity-appearances/outline titles,
    // and verifies two-step backFromMobileLeftDetail (appearances -> entity -> null)
    ui.openMobileChapterPage(null, "ch_1");
    ui.openMobileEntityPreview({ entityId: "ent_1", term: "角色甲" });
    ui.openMobileLeftDetail({ kind: "entity-appearances", id: "ent_1", name: "角色甲" });
    const res3 = ui.reconcileMobilePagesAfterSync(
      { ...baseBook, chapters: [{ ...baseBook.chapters[0], title: "第一章 新标题" }] },
      [{ ...ent1, name: "角色甲 新名" }],
      [note1],
    );
    expect(res3).toEqual({ clearedTop: false, clearedDrawerDetail: false });
    expect(ui.mobileLeftDetail).toEqual({
      kind: "entity-appearances",
      id: "ent_1",
      name: "角色甲 新名",
    });

    ui.backFromMobileLeftDetail();
    expect(ui.mobileLeftDetail).toEqual({ kind: "entity", id: "ent_1" });
    ui.backFromMobileLeftDetail();
    expect(ui.mobileLeftDetail).toBeNull();

    // Deleted entity preview is cleared by reconcile
    ui.openMobileEntityPreview({ entityId: "ent_1", term: "角色甲" });
    ui.reconcileMobilePagesAfterSync(baseBook, [], [note1]);
    expect(ui.mobileEntityPreview).toBeNull();
  });
});
