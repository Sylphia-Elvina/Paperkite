import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useBatchFormatting } from "./useBatchFormatting";
import { useDialogStore } from "@/stores/dialog";
import { useOperationLockStore } from "@/stores/operationLock";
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
    ws.currentBook = makeBook();
    ws.currentChapterId = "ch_1";
    ws.chapterContent = "  旧段落一\n  旧段落二";
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);

    let lockedDuringSave = false;
    apiMocks.readChapter.mockResolvedValue({
      bookId: "bk_1",
      chapterId: "ch_1",
      content: "  旧段落一\n  旧段落二",
    });
    apiMocks.createSystemSnapshot.mockResolvedValue(undefined);
    apiMocks.saveChapter.mockImplementation(async () => {
      lockedDuringSave = lock.isLocked;
    });

    const { formatBookChapters } = useBatchFormatting();
    await formatBookChapters();

    expect(lockedDuringSave).toBe(true);
    expect(lock.isLocked).toBe(false);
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
    ws.currentBook = makeBook();
    ws.currentChapterId = "ch_1";
    ws.chapterOutline = "  旧章纲";
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);

    apiMocks.readOutline.mockResolvedValue({ bookId: "bk_1", content: "  旧大纲" });
    apiMocks.createSystemSnapshot.mockResolvedValue(undefined);
    apiMocks.saveOutline.mockResolvedValue(undefined);

    const { formatBookOutlines, formatBookNotes } = useBatchFormatting();
    await formatBookOutlines();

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
    apiMocks.saveNote.mockResolvedValue(note);

    await formatBookNotes();
    expect(lock.isLocked).toBe(false);
    expect(apiMocks.saveNote).toHaveBeenCalledWith(
      expect.objectContaining({ id: "nt_1", content: "需要排版的内容" }),
    );
  });
});
