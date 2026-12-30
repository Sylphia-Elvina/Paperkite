import { computed, ref } from "vue";
import { describe, expect, it, vi } from "vitest";
import {
  outlineScopeKeyToSnapshotTargetId,
  outlineScopeToKey,
  outlineScopeToSnapshotTargetId,
  useWorkspaceTabs,
} from "./useWorkspaceTabs";
import type { BookMeta, EntityCard, NoteItem } from "@/types/models";

function makeBook(): BookMeta {
  return {
    schemaVersion: 1,
    id: "bk_1",
    title: "测试作品",
    author: "",
    summary: "",
    status: "ongoing",
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
    volumes: [],
    bookOutlines: [
      { id: "bo_1", title: "作品总纲", order: 0, updatedAt: "2026-12-20T00:00:00Z" },
    ],
    entityTagOrder: [],
    noteTagOrder: [],
    chapters: [
      {
        id: "ch_1",
        volumeId: null,
        title: "第一章",
        order: 0,
        format: "plain",
        wordCount: 100,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
      {
        id: "ch_2",
        volumeId: null,
        title: "第二章",
        order: 1,
        format: "plain",
        wordCount: 200,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
    ],
    extensions: {},
  };
}

describe("useWorkspaceTabs", () => {
  it("maps outline scopes to stable unique keys", () => {
    expect(outlineScopeToKey({ book: { outlineId: "bo_1" } })).toBe("book:bo_1");
    expect(outlineScopeToKey({ volume: { volumeId: "v1" } })).toBe("vol:v1");
    expect(outlineScopeToKey({ chapter: { chapterId: "c1" } })).toBe("chap:c1");
  });

  it("maps outline scopes and keys to backend underscore snapshot target IDs", () => {
    expect(outlineScopeToSnapshotTargetId({ book: { outlineId: "bo_1" } })).toBe("book_bo_1");
    expect(outlineScopeToSnapshotTargetId({ volume: { volumeId: "vol_01" } })).toBe("vol_vol_01");
    expect(outlineScopeToSnapshotTargetId({ chapter: { chapterId: "ch_01" } })).toBe("chap_ch_01");
    expect(outlineScopeKeyToSnapshotTargetId("book:bo_1")).toBe("book_bo_1");
    expect(outlineScopeKeyToSnapshotTargetId("vol:vol_01")).toBe("vol_vol_01");
    expect(outlineScopeKeyToSnapshotTargetId("chap:ch_01")).toBe("chap_ch_01");
    expect(outlineScopeKeyToSnapshotTargetId("vol_vol_01")).toBe("vol_vol_01");
  });

  it("opens, replaces, updates, prunes, and closes tabs cleanly", async () => {
    const book = makeBook();
    const currentBook = ref<BookMeta | null>(book);
    const entities = ref<EntityCard[]>([
      {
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
      },
    ]);
    const entityById = computed(() => new Map(entities.value.map((e) => [e.id, e])));
    const bookNotes = ref<NoteItem[]>([]);
    const flushAndNotifyLeaveIfDirty = vi.fn(async () => true);
    const selectChapter = vi.fn(async () => {});
    const clearActiveChapterState = vi.fn();

    const tabs = useWorkspaceTabs({
      currentBook,
      entityById,
      bookNotes,
      flushAndNotifyLeaveIfDirty,
      selectChapter,
      clearActiveChapterState,
    });

    await tabs.openChapterTab("ch_1");
    await tabs.openEntityTab("new");
    const newEntityInstanceKey = tabs.currentBookTabs.value[1].instanceKey;
    expect(tabs.currentBookTabs.value.map((t) => t.key)).toEqual(["chapter:ch_1", "entity:new"]);
    expect(tabs.activeTabKey.value).toBe("entity:new");

    tabs.replaceTabKey("entity:new", {
      key: "entity:ent_1",
      kind: "entity",
      id: "ent_1",
      title: "角色甲",
    });
    expect(tabs.activeTabKey.value).toBe("entity:ent_1");
    expect(tabs.currentBookTabs.value[1].instanceKey).toBe(newEntityInstanceKey);

    tabs.updateTabTitle("chapter:ch_1", "第一章 改");
    expect(tabs.currentBookTabs.value[0].title).toBe("第一章 改");

    await tabs.closeTab("entity:ent_1");
    expect(tabs.activeTabKey.value).toBe("chapter:ch_1");
    expect(selectChapter).toHaveBeenCalledWith("ch_1");

    await tabs.closeTab("chapter:ch_1");
    expect(tabs.activeTabKey.value).toBeNull();
    expect(clearActiveChapterState).toHaveBeenCalledTimes(1);

    // Pruning drops deleted chapters and leaves activeTabKey null when empty
    await tabs.openChapterTab("ch_2");
    const prunedBook: BookMeta = { ...book, chapters: [book.chapters[0]] };
    await tabs.restoreBookTabs(prunedBook, entities.value, bookNotes.value);
    expect(tabs.currentBookTabs.value).toEqual([]);
    expect(tabs.activeTabKey.value).toBeNull();

    // closeOtherTabs & closeAllTabs
    await tabs.openChapterTab("ch_1");
    await tabs.openChapterTab("ch_2");
    await tabs.openEntityTab("ent_1");
    await tabs.closeOtherTabs("chapter:ch_2");
    expect(tabs.currentBookTabs.value.map((t) => t.key)).toEqual(["chapter:ch_2"]);
    expect(tabs.activeTabKey.value).toBe("chapter:ch_2");

    await tabs.closeAllTabs();
    expect(tabs.currentBookTabs.value).toEqual([]);
    expect(tabs.activeTabKey.value).toBeNull();
  });

  it("keeps openTabs and activeTabKey intact when switching or closing fails during selectChapter", async () => {
    const book = makeBook();
    const currentBook = ref<BookMeta | null>(book);
    const entityById = computed(() => new Map<string, EntityCard>());
    const bookNotes = ref<NoteItem[]>([]);
    const flushAndNotifyLeaveIfDirty = vi.fn(async () => true);
    let failChapterId: string | null = null;
    const selectChapter = vi.fn(async (id: string) => {
      if (id === failChapterId) {
        throw new Error("chapter file missing");
      }
    });
    const clearActiveChapterState = vi.fn();

    const tabs = useWorkspaceTabs({
      currentBook,
      entityById,
      bookNotes,
      flushAndNotifyLeaveIfDirty,
      selectChapter,
      clearActiveChapterState,
    });

    await tabs.openChapterTab("ch_1");
    await tabs.openChapterTab("ch_2");
    expect(tabs.activeTabKey.value).toBe("chapter:ch_2");

    // Closing ch_2 when falling back to ch_1 fails must NOT remove ch_2 or leave a dangling active key.
    failChapterId = "ch_1";
    await expect(tabs.closeTab("chapter:ch_2")).rejects.toThrow("chapter file missing");
    expect(tabs.currentBookTabs.value.map((t) => t.key)).toEqual(["chapter:ch_1", "chapter:ch_2"]);
    expect(tabs.activeTabKey.value).toBe("chapter:ch_2");

    // closeOtherTabs keeping ch_1 when selectChapter fails must also preserve tabs cleanly.
    await expect(tabs.closeOtherTabs("chapter:ch_1")).rejects.toThrow("chapter file missing");
    expect(tabs.currentBookTabs.value.map((t) => t.key)).toEqual(["chapter:ch_1", "chapter:ch_2"]);
    expect(tabs.activeTabKey.value).toBe("chapter:ch_2");
  });

  it("guards against slow chapter read hijacking a newer tab and avoids re-reading active chapter", async () => {
    const book = makeBook();
    const currentBook = ref<BookMeta | null>(book);
    const currentChapterId = ref<string | null>(null);
    const entities = ref<EntityCard[]>([]);
    const entityById = computed(() => new Map(entities.value.map((e) => [e.id, e])));
    const bookNotes = ref<NoteItem[]>([
      {
        schemaVersion: 1,
        id: "nt_1",
        scope: "book",
        bookId: "bk_1",
        title: "笔记甲",
        tags: [],
        content: "",
        createdAt: "2026-12-20T00:00:00Z",
        updatedAt: "2026-12-20T00:00:00Z",
        extensions: {},
      },
    ]);
    let resolveSlowChapter!: () => void;
    const selectChapter = vi.fn(async (id: string) => {
      if (id === "ch_1") {
        await new Promise<void>((res) => {
          resolveSlowChapter = res;
        });
      }
      currentChapterId.value = id;
    });

    const tabs = useWorkspaceTabs({
      currentBook,
      currentChapterId,
      entityById,
      bookNotes,
      flushAndNotifyLeaveIfDirty: vi.fn(async () => true),
      selectChapter,
      clearActiveChapterState: vi.fn(),
    });

    const slowOpen = tabs.openChapterTab("ch_1");
    await Promise.resolve();
    await tabs.openNoteTab("nt_1");
    expect(tabs.activeTabKey.value).toBe("note:nt_1");

    resolveSlowChapter();
    await slowOpen;
    // Slow chapter load must NOT hijack the newly opened note tab.
    expect(tabs.activeTabKey.value).toBe("note:nt_1");

    // Clicking an already-active chapter must NOT re-trigger selectChapter.
    selectChapter.mockClear();
    await tabs.openChapterTab("ch_2");
    expect(selectChapter).toHaveBeenCalledTimes(1);
    await tabs.openChapterTab("ch_2");
    expect(selectChapter).toHaveBeenCalledTimes(1);
  });

  it("recomputes latest tab list after await in closeTab so newly opened tabs are not lost", async () => {
    const book = makeBook();
    const currentBook = ref<BookMeta | null>(book);
    const currentChapterId = ref<string | null>("ch_1");
    let resolveFlush!: (ok: boolean) => void;
    let trapNextFlush = false;
    const flushAndNotifyLeaveIfDirty = vi.fn(async () => {
      if (trapNextFlush) {
        trapNextFlush = false;
        return await new Promise<boolean>((res) => {
          resolveFlush = res;
        });
      }
      return true;
    });

    const tabs = useWorkspaceTabs({
      currentBook,
      currentChapterId,
      entityById: computed(() => new Map()),
      bookNotes: ref([]),
      flushAndNotifyLeaveIfDirty,
      selectChapter: vi.fn(async (id: string) => {
        currentChapterId.value = id;
      }),
      clearActiveChapterState: vi.fn(),
    });

    await tabs.openChapterTab("ch_1");
    trapNextFlush = true;
    const closePromise = tabs.closeTab("chapter:ch_1");
    await Promise.resolve();

    // Another tab is opened while closeTab is waiting on flush -> closeTab seq becomes stale and exits safely.
    await tabs.openEntityTab("new");
    resolveFlush(true);
    await closePromise;
    expect(tabs.currentBookTabs.value.map((t) => t.key)).toEqual(["chapter:ch_1", "entity:new"]);
    expect(tabs.activeTabKey.value).toBe("entity:new");
  });

  it("clears active chapter state BEFORE selecting the next tab when closeTab uses skipFlush", async () => {
    const book = makeBook();
    const currentBook = ref<BookMeta | null>(book);
    const currentChapterId = ref<string | null>(null);
    const order: string[] = [];

    const tabs = useWorkspaceTabs({
      currentBook,
      currentChapterId,
      entityById: computed(() => new Map()),
      bookNotes: ref([]),
      flushAndNotifyLeaveIfDirty: vi.fn(async () => true),
      selectChapter: vi.fn(async (id: string) => {
        order.push(`select:${id}:prev=${currentChapterId.value}`);
        currentChapterId.value = id;
      }),
      clearActiveChapterState: vi.fn(() => {
        order.push(`clear:${currentChapterId.value}`);
        currentChapterId.value = null;
      }),
    });

    await tabs.openChapterTab("ch_1");
    await tabs.openChapterTab("ch_2");
    order.length = 0;

    await tabs.closeTab("chapter:ch_2", { skipFlush: true });
    expect(order).toEqual(["clear:ch_2", "select:ch_1:prev=null"]);
    expect(tabs.activeTabKey.value).toBe("chapter:ch_1");
  });

  it("reconcileBookTabsAfterSync prunes deleted tabs across kinds, syncs live titles, and switches active tab without flushing", async () => {
    const book: BookMeta = {
      ...makeBook(),
      volumes: [{ id: "vol_1", title: "第一卷", order: 0, collapsed: false }],
      bookOutlines: [
        { id: "bo_1", title: "作品总纲", order: 0, updatedAt: "2026-12-20T00:00:00Z" },
        { id: "bo_2", title: "支线总纲", order: 1, updatedAt: "2026-12-20T00:00:00Z" },
      ],
    };
    const entities: EntityCard[] = [
      {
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
      },
      {
        schemaVersion: 1,
        id: "ent_2",
        icon: "user",
        name: "角色乙",
        aliases: [],
        highlightEnabled: true,
        colorToken: "character",
        summaryFields: [],
        detailMarkdown: "",
        tags: [],
        createdAt: "2026-12-20T00:00:00Z",
        updatedAt: "2026-12-20T00:00:00Z",
        extensions: {},
      },
    ];
    const notes: NoteItem[] = [
      {
        schemaVersion: 1,
        id: "nt_1",
        scope: "book",
        bookId: "bk_1",
        title: "笔记甲",
        tags: [],
        content: "",
        createdAt: "2026-12-20T00:00:00Z",
        updatedAt: "2026-12-20T00:00:00Z",
        extensions: {},
      },
      {
        schemaVersion: 1,
        id: "nt_2",
        scope: "book",
        bookId: "bk_1",
        title: "笔记乙",
        tags: [],
        content: "",
        createdAt: "2026-12-20T00:00:00Z",
        updatedAt: "2026-12-20T00:00:00Z",
        extensions: {},
      },
    ];

    const currentBook = ref<BookMeta | null>(book);
    const currentChapterId = ref<string | null>(null);
    const entityList = ref<EntityCard[]>(entities);
    const entityById = computed(() => new Map(entityList.value.map((e) => [e.id, e])));
    const bookNotes = ref<NoteItem[]>(notes);
    const flushAndNotifyLeaveIfDirty = vi.fn(async () => true);
    const selectChapter = vi.fn(async (id: string) => {
      currentChapterId.value = id;
    });
    const clearActiveChapterState = vi.fn(() => {
      currentChapterId.value = null;
    });

    const tabs = useWorkspaceTabs({
      currentBook,
      currentChapterId,
      entityById,
      bookNotes,
      flushAndNotifyLeaveIfDirty,
      selectChapter,
      clearActiveChapterState,
    });

    await tabs.openChapterTab("ch_1");
    await tabs.openChapterTab("ch_2");
    await tabs.openEntityTab("ent_1");
    await tabs.openEntityTab("ent_2");
    await tabs.openNoteTab("nt_1");
    await tabs.openNoteTab("nt_2");
    await tabs.openOutlineTab({ book: { outlineId: "bo_1" } }, "总纲 · 作品总纲");
    await tabs.openOutlineTab({ book: { outlineId: "bo_2" } }, "总纲 · 支线总纲");
    await tabs.openOutlineTab({ volume: { volumeId: "vol_1" } }, "卷纲 · 第一卷");
    await tabs.openOutlineTab({ chapter: { chapterId: "ch_1" } }, "章纲 · 第一章");
    // Activate ch_2 (which will be deleted by remote sync)
    await tabs.activateTab("chapter:ch_2");
    flushAndNotifyLeaveIfDirty.mockClear();
    selectChapter.mockClear();

    // Sync result removes ch_2, ent_2, nt_2, bo_2 and renames all surviving items
    const syncedBook: BookMeta = {
      ...book,
      volumes: [{ id: "vol_1", title: "第一卷 新", order: 0, collapsed: false }],
      bookOutlines: [
        { id: "bo_1", title: "作品总纲 新", order: 0, updatedAt: "2026-12-21T00:00:00Z" },
      ],
      chapters: [
        { ...book.chapters[0], title: "第一章 新" },
      ],
    };
    const syncedEntities: EntityCard[] = [{ ...entities[0], name: "角色甲 新" }];
    const syncedNotes: NoteItem[] = [{ ...notes[0], title: "笔记甲 新" }];

    const res = await tabs.reconcileBookTabsAfterSync(syncedBook, syncedEntities, syncedNotes);
    expect(res).toEqual({ closedActiveTab: true, closedCount: 4 });
    expect(flushAndNotifyLeaveIfDirty).not.toHaveBeenCalled();

    expect(tabs.currentBookTabs.value.map((t) => [t.key, t.title])).toEqual([
      ["chapter:ch_1", "第一章 新"],
      ["entity:ent_1", "角色甲 新"],
      ["note:nt_1", "笔记甲 新"],
      ["outline:book:bo_1", "总纲 · 作品总纲 新"],
      ["outline:vol:vol_1", "卷纲 · 第一卷 新"],
      ["outline:chap:ch_1", "章纲 · 第一章 新"],
    ]);
    // Falls back to first surviving tab and selects chapter ch_1
    expect(tabs.activeTabKey.value).toBe("chapter:ch_1");
    expect(selectChapter).toHaveBeenCalledWith("ch_1");

    // When all remaining tabs are deleted remotely, clears active state & sets activeTabKey to null
    clearActiveChapterState.mockClear();
    const emptyBook: BookMeta = {
      ...syncedBook,
      volumes: [],
      bookOutlines: [],
      chapters: [],
    };
    const resEmpty = await tabs.reconcileBookTabsAfterSync(emptyBook, [], []);
    expect(resEmpty).toEqual({ closedActiveTab: true, closedCount: 6 });
    expect(flushAndNotifyLeaveIfDirty).not.toHaveBeenCalled();
    expect(tabs.currentBookTabs.value).toEqual([]);
    expect(tabs.activeTabKey.value).toBeNull();
    expect(clearActiveChapterState).toHaveBeenCalledTimes(1);
  });

  it("reconcileBookTabsAfterSync respects allowSelectChapter=false, guards concurrent activateTab seq, and falls back empty note title", async () => {
    const book = makeBook();
    const currentBook = ref<BookMeta | null>(book);
    const currentChapterId = ref<string | null>("ch_2");
    let trapSelect = false;
    let resolveSelect!: () => void;
    const selectChapter = vi.fn(async (id: string) => {
      if (trapSelect) {
        trapSelect = false;
        await new Promise<void>((res) => {
          resolveSelect = () => {
            currentChapterId.value = id;
            res();
          };
        });
        return;
      }
      currentChapterId.value = id;
    });
    const clearActiveChapterState = vi.fn();
    const notes: NoteItem[] = [
      {
        schemaVersion: 1,
        id: "nt_1",
        scope: "book",
        bookId: "bk_1",
        title: "原笔记标题",
        tags: [],
        content: "",
        createdAt: "2026-12-20T00:00:00Z",
        updatedAt: "2026-12-20T00:00:00Z",
        extensions: {},
      },
    ];
    const tabs = useWorkspaceTabs({
      currentBook,
      currentChapterId,
      entityById: computed(() => new Map()),
      bookNotes: ref(notes),
      flushAndNotifyLeaveIfDirty: vi.fn(async () => true),
      selectChapter,
      clearActiveChapterState,
    });

    await tabs.openChapterTab("ch_1");
    await tabs.openChapterTab("ch_2");
    await tabs.openNoteTab("nt_1");
    await tabs.activateTab("chapter:ch_2");
    selectChapter.mockClear();

    // 1) allowSelectChapter=false (mobile viewport) prunes deleted tab & syncs empty note fallback without calling selectChapter
    const syncedBookNoCh2: BookMeta = { ...book, chapters: [book.chapters[0]] };
    const unnamedNotes: NoteItem[] = [{ ...notes[0], title: "" }];
    const mobileRes = await tabs.reconcileBookTabsAfterSync(syncedBookNoCh2, [], unnamedNotes, {
      allowSelectChapter: false,
    });
    expect(mobileRes).toEqual({ closedActiveTab: true, closedCount: 1 });
    expect(selectChapter).not.toHaveBeenCalled();
    expect(tabs.currentBookTabs.value.find((t) => t.key === "note:nt_1")?.title).toBe("无标题笔记");

    // 2) Concurrent activateTab during reconcile selectChapter invalidates stale seq
    await tabs.openChapterTab("ch_1");
    await tabs.openChapterTab("ch_2");
    await tabs.activateTab("chapter:ch_2");
    selectChapter.mockClear();
    currentChapterId.value = "ch_2";
    trapSelect = true;

    const reconcilePromise = tabs.reconcileBookTabsAfterSync(syncedBookNoCh2, [], unnamedNotes);
    await Promise.resolve();
    await tabs.activateTab("note:nt_1");
    resolveSelect();
    await reconcilePromise;
    expect(tabs.activeTabKey.value).toBe("note:nt_1");
  });
});
