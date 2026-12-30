import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { BookMeta, WorkspaceIndex } from "@/types/models";

const apiMocks = vi.hoisted(() => ({
  getWorkspace: vi.fn(),
  getAuthorProfile: vi.fn(),
  listTrash: vi.fn(),
  getTrashConfig: vi.fn(),
  getWorkspaceStats: vi.fn(),
  readAssetDataUrl: vi.fn(),
  getBookTree: vi.fn(),
  listEntities: vi.fn(),
  listNotes: vi.fn(),
  getDailyStats: vi.fn(),
  readChapter: vi.fn(),
  readOutline: vi.fn(),
  listSnapshots: vi.fn(),
  saveChapter: vi.fn(),
  saveOutline: vi.fn(),
  deleteBook: vi.fn(),
  writeClientLog: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@/api/tauri", () => ({
  api: apiMocks,
  isTauriRuntime: () => true,
}));

function makeBook(id: string, chapterId: string): BookMeta {
  return {
    schemaVersion: 1,
    id,
    title: `测试作品 ${id}`,
    author: "",
    summary: "",
    status: "ongoing",
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
    volumes: [],
    chapters: [
      {
        id: chapterId,
        volumeId: null,
        title: "第一章",
        order: 0,
        format: "plain",
        wordCount: 10,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
    ],
    bookOutlines: [],
    entityTagOrder: [],
    noteTagOrder: [],
    extensions: {},
  };
}

function makeWorkspace(books: BookMeta[]): WorkspaceIndex {
  return {
    schemaVersion: 1,
    books: books.map((b, idx) => ({
      id: b.id,
      title: b.title,
      author: "",
      status: "ongoing",
      coverPath: null,
      order: idx,
      totalWords: 10,
      chapterCount: b.chapters.length,
      updatedAt: b.updatedAt,
    })),
    extensions: {},
  };
}

describe("useWorkspaceStore race & state invariants", () => {
  const originalWindow = globalThis.window;

  beforeEach(() => {
    setActivePinia(createPinia());
    vi.clearAllMocks();
    Object.defineProperty(globalThis, "window", {
      value: {
        setTimeout: globalThis.setTimeout.bind(globalThis),
        clearTimeout: globalThis.clearTimeout.bind(globalThis),
        setInterval: globalThis.setInterval.bind(globalThis),
        clearInterval: globalThis.clearInterval.bind(globalThis),
        innerWidth: 1280,
      },
      configurable: true,
      writable: true,
    });

    apiMocks.getAuthorProfile.mockResolvedValue({
      schemaVersion: 1,
      nickname: "作者甲",
      bio: "",
      avatarPath: null,
      avatarDataUrl: null,
      extensions: {},
    });
    apiMocks.listTrash.mockResolvedValue([]);
    apiMocks.getTrashConfig.mockResolvedValue({ schemaVersion: 1, autoPurgeDays: 30 });
    apiMocks.getWorkspaceStats.mockResolvedValue({
      totalWords: 10,
      totalBooks: 1,
      totalChapters: 1,
      todayWords: 0,
      todayActiveSeconds: 0,
      daily: [],
    });
    apiMocks.listEntities.mockResolvedValue([]);
    apiMocks.listNotes.mockResolvedValue([]);
    apiMocks.getDailyStats.mockResolvedValue({ schemaVersion: 1, entries: [], extensions: {} });
    apiMocks.listSnapshots.mockResolvedValue([]);
    apiMocks.readOutline.mockResolvedValue({ bookId: "bk_1", content: "旧章纲" });
  });

  afterEach(() => {
    useWorkspaceStore().stopActivityTimer();
    Object.defineProperty(globalThis, "window", {
      value: originalWindow,
      configurable: true,
      writable: true,
    });
  });

  it("reloadAfterSync does not overwrite in-memory draft if save finishes while readChapter is in-flight", async () => {
    const ws = useWorkspaceStore();
    const book = makeBook("bk_1", "ch_1");
    ws.currentBook = book;
    ws.currentChapterId = "ch_1";
    ws.chapterContent = "旧内容";
    ws.updateChapterDraft("最新未落盘正文");
    expect(ws.saveState).toBe("dirty");

    apiMocks.getWorkspace.mockResolvedValue(makeWorkspace([book]));
    apiMocks.getBookTree.mockResolvedValue(book);
    apiMocks.saveChapter.mockResolvedValue({
      chapter: {
        ...book.chapters[0],
        wordCount: 7,
        updatedAt: "2026-12-20T00:01:00Z",
      },
      totalBookWords: 7,
      todayNetWords: 7,
      snapshotCreated: false,
    });

    let resolveRead!: (doc: { bookId: string; chapterId: string; content: string }) => void;
    apiMocks.readChapter.mockImplementation(
      () =>
        new Promise((res) => {
          resolveRead = res;
        }),
    );

    const reloadPromise = ws.reloadAfterSync();
    await new Promise((r) => setTimeout(r, 10));

    // Auto-save completes while readChapter is still returning stale pre-save disk content.
    await ws.saveCurrentChapterNow();
    expect(ws.saveState).toBe("saved");

    resolveRead({ bookId: "bk_1", chapterId: "ch_1", content: "磁盘旧快照" });
    await reloadPromise;

    expect(ws.chapterContent).toBe("最新未落盘正文");
  });

  it("selectBook clears previous book currentChapterId when target book restores a non-chapter tab", async () => {
    const ws = useWorkspaceStore();
    const bookA = makeBook("bk_a", "ch_a1");
    const bookB = makeBook("bk_b", "ch_b1");
    ws.currentBook = bookA;
    ws.currentChapterId = "ch_a1";
    ws.chapterContent = "书A章节内容";

    // Pre-open a non-chapter tab for book B.
    apiMocks.getBookTree.mockResolvedValue(bookB);
    await ws.selectBook("bk_b", true);
    await ws.openEntityTab("new");
    expect(ws.currentChapterId).toBeNull();

    // Switch back to A with an active chapter, then switch to B (which restores entity:new).
    apiMocks.getBookTree.mockResolvedValue(bookA);
    apiMocks.readChapter.mockResolvedValue({ bookId: "bk_a", chapterId: "ch_a1", content: "书A正文" });
    await ws.selectBook("bk_a", true);
    await ws.openChapterTab("ch_a1");
    expect(ws.currentChapterId).toBe("ch_a1");

    apiMocks.getBookTree.mockResolvedValue(bookB);
    await ws.selectBook("bk_b", true);
    expect(ws.currentBook?.id).toBe("bk_b");
    expect(ws.activeTabKey).toBe("entity:new");
    expect(ws.currentChapterId).toBeNull();
  });

  it("openBookInTab does not mutate openBookIds or ui.surface when selectBook fails", async () => {
    const ws = useWorkspaceStore();
    const ui = useUiStore();
    ui.surface = "lobby";
    ws.openBookIds = [];
    apiMocks.getBookTree.mockRejectedValue(new Error("书籍元数据损坏"));

    await expect(ws.openBookInTab("bk_bad")).rejects.toThrow("书籍元数据损坏");
    expect(ws.openBookIds).toEqual([]);
    expect(ui.surface).toBe("lobby");
  });

  it("registerAutoSaveController wires lifecycle hooks, abandonment order, canResume guard, and unregister", async () => {
    const ws = useWorkspaceStore();
    const events: string[] = [];
    let deleted = false;
    let dirty = true;

    const controller = {
      flush: vi.fn(async () => {
        events.push("controller.flush");
        return true;
      }),
      hasPending: vi.fn(() => dirty),
      suspend: vi.fn(() => {
        events.push("suspend");
      }),
      reset: vi.fn((state?: "saved" | "dirty" | "saving") => {
        events.push(`reset:${state}:deleted=${deleted}`);
        dirty = false;
      }),
      waitForInFlight: vi.fn(async () => {
        events.push("waitForInFlight");
      }),
      resume: vi.fn(() => {
        events.push("resume");
      }),
    };

    const customFlush = vi.fn(async () => {
      events.push("custom.flush");
      return true;
    });

    const unregister = ws.registerAutoSaveController(controller, {
      getDocKey: () => "entity:en_1",
      flush: customFlush,
      onAbandon: () => {
        deleted = true;
        events.push("onAbandon");
      },
      canResume: () => !deleted,
    });

    expect(ws.isDocPendingSave("entity:en_1")).toBe(true);

    const flushed = await ws.flushPendingSaves();
    expect(flushed).toBe(true);
    expect(customFlush).toHaveBeenCalledTimes(1);
    expect(controller.flush).not.toHaveBeenCalled();

    ws.suspendPendingSaves(["entity:en_1"]);
    await ws.awaitInFlightPendingSaves(["entity:en_1"]);
    ws.resumePendingSaves(["entity:en_1"]);
    expect(controller.resume).toHaveBeenCalledTimes(1);

    // Abandon must run onAbandon BEFORE controller.reset("saved") and block subsequent resume.
    ws.abandonPendingSaves(["entity:en_1"]);
    ws.resumePendingSaves(["entity:en_1"]);
    expect(controller.resume).toHaveBeenCalledTimes(1);
    expect(ws.isDocPendingSave("entity:en_1")).toBe(false);
    expect(events).toEqual([
      "custom.flush",
      "suspend",
      "waitForInFlight",
      "resume",
      "onAbandon",
      "reset:saved:deleted=true",
    ]);

    // Unregister cleanly removes controller from registry.
    dirty = true;
    unregister();
    expect(ws.isDocPendingSave("entity:en_1")).toBe(false);
  });

  it("registerAutoSaveController defaults flush to controller.flush and resumes unconditionally when canResume is omitted", async () => {
    const ws = useWorkspaceStore();
    const controller = {
      flush: vi.fn(async () => true),
      hasPending: vi.fn(() => false),
      suspend: vi.fn(),
      reset: vi.fn(),
      waitForInFlight: vi.fn(async () => {}),
      resume: vi.fn(),
    };

    const unregister = ws.registerAutoSaveController(controller, {
      getDocKey: () => "outline:chap:ch_1",
    });

    await ws.flushPendingSaves();
    expect(controller.flush).toHaveBeenCalledTimes(1);

    ws.resumePendingSaves(["outline:chap:ch_1"]);
    expect(controller.resume).toHaveBeenCalledTimes(1);
    unregister();
  });

  it("drains registered editor input buffers synchronously before running pending save flushers", async () => {
    const ws = useWorkspaceStore();
    const order: string[] = [];

    const unregisterInput1 = ws.registerEditorInputFlusher(
      () => {
        order.push("editor:ch_1");
      },
      { getDocKey: () => "chapter:ch_1" },
    );
    const unregisterInput2 = ws.registerEditorInputFlusher(
      () => {
        order.push("editor:ch_2");
      },
      { getDocKey: () => "chapter:ch_2" },
    );
    const unregisterSave = ws.registerPendingSaveFlusher(
      async () => {
        order.push("save:flush");
        return true;
      },
      { getDocKey: () => "chapter:ch_1" },
    );

    // Excluded docKey skips both editor input buffer and save flusher for that doc
    await ws.flushPendingSaves({ excludeDocKeys: ["chapter:ch_2"] });
    expect(order).toEqual(["editor:ch_1", "save:flush"]);

    order.length = 0;
    await ws.flushAllAndNotifyLeaveIfDirty();
    expect(order).toEqual(["editor:ch_1", "editor:ch_2", "save:flush"]);

    unregisterInput1();
    unregisterInput2();
    unregisterSave();
  });

  it("refreshBookCovers ignores late stale responses from concurrent refreshes", async () => {
    const ws = useWorkspaceStore();
    const book = makeBook("bk_1", "ch_1");
    ws.workspace = {
      ...makeWorkspace([book]),
      books: [
        {
          ...makeWorkspace([book]).books[0],
          coverPath: "covers/old.png",
        },
      ],
    };

    let resolveOld!: (url: string) => void;
    let resolveNew!: (url: string) => void;
    apiMocks.readAssetDataUrl.mockImplementation((path: string) => {
      if (path === "covers/old.png") {
        return new Promise<string>((res) => {
          resolveOld = res;
        });
      }
      return new Promise<string>((res) => {
        resolveNew = res;
      });
    });

    const firstRefresh = ws.refreshBookCovers();

    ws.workspace = {
      ...ws.workspace,
      books: [{ ...ws.workspace.books[0], coverPath: "covers/new.png" }],
    };
    const secondRefresh = ws.refreshBookCovers();

    resolveNew("data:image/png;base64,NEW_COVER");
    await secondRefresh;
    expect(ws.bookCoverUrls).toEqual({ bk_1: "data:image/png;base64,NEW_COVER" });

    resolveOld("data:image/png;base64,OLD_COVER");
    await firstRefresh;
    expect(ws.bookCoverUrls).toEqual({ bk_1: "data:image/png;base64,NEW_COVER" });
  });

  it("deleteBook removes only the deleted book cover cache and preserves it when deletion fails", async () => {
    const ws = useWorkspaceStore();
    const bookA = makeBook("bk_a", "ch_a1");
    const bookB = makeBook("bk_b", "ch_b1");
    ws.workspace = makeWorkspace([bookA, bookB]);
    ws.bookCoverUrls = {
      bk_a: "data:image/png;base64,COVER_A",
      bk_b: "data:image/png;base64,COVER_B",
    };

    apiMocks.deleteBook.mockRejectedValueOnce(new Error("删除失败"));
    await expect(ws.deleteBook("bk_a")).rejects.toThrow("删除失败");
    expect(ws.bookCoverUrls).toEqual({
      bk_a: "data:image/png;base64,COVER_A",
      bk_b: "data:image/png;base64,COVER_B",
    });

    apiMocks.deleteBook.mockResolvedValueOnce(undefined);
    apiMocks.getWorkspace.mockResolvedValueOnce(makeWorkspace([bookB]));
    apiMocks.listTrash.mockResolvedValueOnce([]);

    await ws.deleteBook("bk_a");
    expect("bk_a" in ws.bookCoverUrls).toBe(false);
    expect(ws.bookCoverUrls).toEqual({
      bk_b: "data:image/png;base64,COVER_B",
    });
  });

  it("deleteBook invalidates in-flight refreshBookCovers so deleted cover is not restored", async () => {
    const ws = useWorkspaceStore();
    const bookA = makeBook("bk_a", "ch_a1");
    const bookB = makeBook("bk_b", "ch_b1");
    ws.workspace = {
      ...makeWorkspace([bookA, bookB]),
      books: [
        { ...makeWorkspace([bookA, bookB]).books[0], coverPath: "covers/a.png" },
        { ...makeWorkspace([bookA, bookB]).books[1], coverPath: "covers/b.png" },
      ],
    };
    ws.bookCoverUrls = {
      bk_a: "data:image/png;base64,COVER_A",
      bk_b: "data:image/png;base64,COVER_B",
    };

    let resolveCoverA!: (url: string) => void;
    apiMocks.readAssetDataUrl.mockImplementation((path: string) => {
      if (path === "covers/a.png") {
        return new Promise<string>((res) => {
          resolveCoverA = res;
        });
      }
      return Promise.resolve("data:image/png;base64,COVER_B");
    });

    const pendingRefresh = ws.refreshBookCovers();

    apiMocks.deleteBook.mockResolvedValueOnce(undefined);
    apiMocks.getWorkspace.mockResolvedValueOnce(makeWorkspace([bookB]));
    apiMocks.listTrash.mockResolvedValueOnce([]);
    await ws.deleteBook("bk_a");
    expect("bk_a" in ws.bookCoverUrls).toBe(false);

    resolveCoverA("data:image/png;base64,STALE_COVER_A");
    await pendingRefresh;
    expect("bk_a" in ws.bookCoverUrls).toBe(false);
    expect(ws.bookCoverUrls).toEqual({
      bk_b: "data:image/png;base64,COVER_B",
    });
  });

  it("openMobileDetail flushes saves, clears currentChapterId, pushes detail page, and blocks navigation on flush failure", async () => {
    const ws = useWorkspaceStore();
    const ui = useUiStore();
    ws.currentBook = makeBook("bk_m", "ch_m1");
    ws.currentChapterId = "ch_m1";
    ui.openMobileChapterPage(null, "ch_m1");

    const calls: string[] = [];
    const detail = { kind: "note" as const, id: "nt_1" };

    // 1. Flush fails -> blocks navigation and preserves currentChapterId
    const unregisterFail = ws.registerAutoSaveController(
      {
        hasPending: () => true,
        flush: async () => {
          calls.push("flush-fail");
          return false;
        },
        suspend: () => {},
        reset: () => {},
        waitForInFlight: async () => {},
        resume: () => {},
      },
      { getDocKey: () => "chapter:ch_m1" },
    );

    const blocked = await ws.openMobileDetail(detail, true);
    unregisterFail();
    expect(blocked).toBe(false);
    expect(calls).toEqual(["flush-fail"]);
    expect(ws.currentChapterId).toBe("ch_m1");
    expect(ui.mobileBookPage).toBe("chapter");

    // 2. Flush succeeds -> clears currentChapterId and pushes mobile detail page
    const unregisterOk = ws.registerAutoSaveController(
      {
        hasPending: () => true,
        flush: async () => {
          calls.push("flush-ok");
          return true;
        },
        suspend: () => {},
        reset: () => {},
        waitForInFlight: async () => {},
        resume: () => {},
      },
      { getDocKey: () => "chapter:ch_m1" },
    );

    const navigated = await ws.openMobileDetail(detail, true);
    unregisterOk();
    expect(navigated).toBe(true);
    expect(calls).toEqual(["flush-fail", "flush-ok"]);
    expect(ws.currentChapterId).toBeNull();
    expect(ui.mobileBookPage).toBe("detail");
    expect(ui.mobileBookDetail).toEqual(detail);
    expect(ui.popMobilePage()).toEqual({ page: "chapter", chapterId: "ch_m1" });
  });
});
