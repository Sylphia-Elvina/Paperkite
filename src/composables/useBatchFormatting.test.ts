import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useBatchFormatting } from "./useBatchFormatting";
import { useDialogStore } from "@/stores/dialog";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import type { BookMeta, NoteItem } from "@/types/models";

const apiMocks = vi.hoisted(() => ({
  readChapter: vi.fn(),
  saveChapter: vi.fn(),
  readOutline: vi.fn(),
  saveOutline: vi.fn(),
  createSystemSnapshot: vi.fn(),
  getBookTree: vi.fn(),
  getWorkspace: vi.fn(),
  listNotes: vi.fn(),
  saveNote: vi.fn(),
  writeClientLog: vi.fn(async () => {}),
}));

vi.mock("@/api/tauri", () => ({
  api: apiMocks,
  isTauriRuntime: () => true,
}));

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
    chapters: [
      {
        id: "ch_1",
        volumeId: null,
        title: "第一章",
        order: 0,
        format: "plain",
        wordCount: 10,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
    ],
    bookOutlines: [
      { id: "bo_1", title: "总纲一", order: 0, updatedAt: "2026-12-20T00:00:00Z" },
    ],
    entityTagOrder: [],
    noteTagOrder: [],
    extensions: {},
  };
}

describe("useBatchFormatting", () => {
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
      },
      configurable: true,
      writable: true,
    });
    const dialog = useDialogStore();
    vi.spyOn(dialog, "confirm").mockResolvedValue(true);
    apiMocks.getBookTree.mockResolvedValue(makeBook());
    apiMocks.getWorkspace.mockResolvedValue({ schemaVersion: 1, books: [], extensions: {} });
  });

  afterEach(() => {
    useWorkspaceStore().stopActivityTimer();
    Object.defineProperty(globalThis, "window", {
      value: originalWindow,
      configurable: true,
      writable: true,
    });
  });

  it("locks the UI during chapter batch formatting, snapshots changed chapters, and updates active content", async () => {
    const ws = useWorkspaceStore();
    const lock = useOperationLockStore();
    const sync = useSyncStore();
    ws.currentBook = makeBook();
    ws.currentChapterId = "ch_1";
    ws.chapterContent = "  旧段落一\n  旧段落二";
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);

    let lockedDuringSave = false;
    let pausedDuringSave = false;
    apiMocks.readChapter.mockResolvedValue({
      bookId: "bk_1",
      chapterId: "ch_1",
      content: "  旧段落一\n  旧段落二",
    });
    apiMocks.createSystemSnapshot.mockResolvedValue(undefined);
    apiMocks.saveChapter.mockImplementation(async () => {
      lockedDuringSave = lock.isLocked;
      pausedDuringSave = sync.autoSyncPaused;
    });

    const { formatBookChapters } = useBatchFormatting();
    await formatBookChapters();

    expect(lockedDuringSave).toBe(true);
    expect(pausedDuringSave).toBe(true);
    expect(lock.isLocked).toBe(false);
    expect(sync.autoSyncPaused).toBe(false);
    expect(apiMocks.createSystemSnapshot).toHaveBeenCalledWith(
      "bk_1",
      "ch_1",
      "pre-batch-format",
      "chapter",
    );
    expect(apiMocks.saveChapter).toHaveBeenCalledTimes(1);
    expect(ws.chapterContent).toBe("旧段落一\n\n旧段落二");
  });

  it("aborts and releases the operation lock when flushPendingSaves fails", async () => {
    const ws = useWorkspaceStore();
    const lock = useOperationLockStore();
    ws.currentBook = makeBook();
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(false);

    const { formatBookChapters } = useBatchFormatting();
    await formatBookChapters();

    expect(lock.isLocked).toBe(false);
    expect(apiMocks.readChapter).not.toHaveBeenCalled();
    expect(ws.errorMessage).toContain("保存失败");
  });

  it("formats outlines and notes under operation lock and syncs updated state", async () => {
    const ws = useWorkspaceStore();
    const lock = useOperationLockStore();
    const sync = useSyncStore();
    ws.currentBook = makeBook();
    ws.currentChapterId = "ch_1";
    ws.chapterOutline = "  旧章纲";
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);

    let pausedDuringOutlineSave = false;
    let pausedDuringNoteSave = false;
    apiMocks.readOutline.mockResolvedValue({ bookId: "bk_1", content: "  旧大纲" });
    apiMocks.createSystemSnapshot.mockResolvedValue(undefined);
    apiMocks.saveOutline.mockImplementation(async () => {
      pausedDuringOutlineSave = sync.autoSyncPaused;
    });

    const { formatBookOutlines, formatBookNotes } = useBatchFormatting();
    await formatBookOutlines();

    expect(pausedDuringOutlineSave).toBe(true);
    expect(sync.autoSyncPaused).toBe(false);
    expect(lock.isLocked).toBe(false);
    expect(apiMocks.saveOutline).toHaveBeenCalledTimes(2);
    expect(ws.chapterOutline).toBe("旧大纲");

    const note: NoteItem = {
      schemaVersion: 1,
      id: "nt_1",
      scope: "book",
      bookId: "bk_1",
      title: "笔记甲",
      tags: [],
      content: "  需要排版的内容",
      createdAt: "2026-12-20T00:00:00Z",
      updatedAt: "2026-12-20T00:00:00Z",
      extensions: {},
    };
    ws.bookNotes = [note];
    apiMocks.listNotes.mockResolvedValue([note]);
    apiMocks.saveNote.mockImplementation(async () => {
      pausedDuringNoteSave = sync.autoSyncPaused;
      return note;
    });

    await formatBookNotes();
    expect(pausedDuringNoteSave).toBe(true);
    expect(sync.autoSyncPaused).toBe(false);
    expect(lock.isLocked).toBe(false);
    expect(apiMocks.saveNote).toHaveBeenCalledWith(
      expect.objectContaining({ id: "nt_1", content: "需要排版的内容" }),
    );
  });

  it("syncs already-written chapter content and book tree in finally when a later chapter fails midway", async () => {
    const ws = useWorkspaceStore();
    const lock = useOperationLockStore();
    const book = makeBook();
    book.chapters.push({
      id: "ch_2",
      volumeId: null,
      title: "第二章",
      order: 1,
      format: "plain",
      wordCount: 10,
      updatedAt: "2026-12-20T00:00:00Z",
      hasConflict: false,
    });
    ws.currentBook = book;
    ws.currentChapterId = "ch_1";
    ws.chapterContent = "  第一章旧段一\n  第一章旧段二";
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);
    const refreshTreeSpy = vi.spyOn(ws, "refreshCurrentBookTree").mockResolvedValue(undefined);
    const mutationSpy = vi.spyOn(ws, "notifyMutation");

    apiMocks.readChapter
      .mockResolvedValueOnce({
        bookId: "bk_1",
        chapterId: "ch_1",
        content: "  第一章旧段一\n  第一章旧段二",
      })
      .mockResolvedValueOnce({
        bookId: "bk_1",
        chapterId: "ch_2",
        content: "  第二章旧段一\n  第二章旧段二",
      });
    apiMocks.createSystemSnapshot.mockResolvedValue(true);
    apiMocks.saveChapter
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error("第二章磁盘写盘失败"));

    const { formatBookChapters } = useBatchFormatting();
    await formatBookChapters();

    expect(lock.isLocked).toBe(false);
    expect(ws.chapterContent).toBe("第一章旧段一\n\n第一章旧段二");
    expect(refreshTreeSpy).toHaveBeenCalledTimes(1);
    expect(mutationSpy).toHaveBeenCalledTimes(1);
    expect(ws.errorMessage).toContain("第二章磁盘写盘失败");
  });

  it("syncs partial outline/note updates on midway failure and skips refresh when zero documents change", async () => {
    const ws = useWorkspaceStore();
    const book = makeBook();
    ws.currentBook = book;
    ws.currentChapterId = "ch_1";
    ws.chapterOutline = "  旧章纲";
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);
    const refreshNotesSpy = vi.spyOn(ws, "refreshBookNotes").mockResolvedValue(undefined);
    const refreshTreeSpy = vi.spyOn(ws, "refreshCurrentBookTree").mockResolvedValue(undefined);
    const mutationSpy = vi.spyOn(ws, "notifyMutation");

    // 1. Outlines midway failure: first outline saved, second fails -> still notifies & mutates
    apiMocks.readOutline
      .mockResolvedValueOnce({ bookId: "bk_1", content: "  总纲旧内容" })
      .mockResolvedValueOnce({ bookId: "bk_1", content: "  章纲旧内容" });
    apiMocks.createSystemSnapshot.mockResolvedValue(true);
    apiMocks.saveOutline
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error("章纲写盘失败"));

    const { formatBookOutlines, formatBookNotes, formatBookChapters } = useBatchFormatting();
    await formatBookOutlines();
    expect(mutationSpy).toHaveBeenCalledTimes(1);
    expect(ws.errorMessage).toContain("章纲写盘失败");

    // 2. Notes midway failure: first note saved, second fails -> refreshes notes & notifies
    mutationSpy.mockClear();
    const note1: NoteItem = {
      schemaVersion: 1,
      id: "nt_1",
      scope: "book",
      bookId: "bk_1",
      title: "笔记一",
      tags: [],
      content: "  笔记一旧内容",
      createdAt: "2026-12-20T00:00:00Z",
      updatedAt: "2026-12-20T00:00:00Z",
      extensions: {},
    };
    const note2: NoteItem = { ...note1, id: "nt_2", title: "笔记二", content: "  笔记二旧内容" };
    ws.bookNotes = [note1, note2];
    apiMocks.listNotes.mockResolvedValueOnce([note1, note2]);
    apiMocks.saveNote
      .mockResolvedValueOnce(note1)
      .mockRejectedValueOnce(new Error("笔记二写盘失败"));

    await formatBookNotes();
    expect(refreshNotesSpy).toHaveBeenCalledTimes(1);
    expect(mutationSpy).toHaveBeenCalledTimes(1);
    expect(ws.errorMessage).toContain("笔记二写盘失败");

    // 3. Zero-change chapter run must not trigger refreshCurrentBookTree or notifyMutation
    mutationSpy.mockClear();
    refreshTreeSpy.mockClear();
    apiMocks.readChapter.mockResolvedValueOnce({
      bookId: "bk_1",
      chapterId: "ch_1",
      content: "已规范段落一\n\n已规范段落二",
    });
    await formatBookChapters();
    expect(refreshTreeSpy).not.toHaveBeenCalled();
    expect(mutationSpy).not.toHaveBeenCalled();
  });
});
