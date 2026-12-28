import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useBatchFormatting } from "./useBatchFormatting";
import { useDialogStore } from "@/stores/dialog";
import { useWorkspaceStore } from "@/stores/workspace";
import type { BookMeta, NoteItem } from "@/types/models";

const apiMocks = vi.hoisted(() => ({
  readChapter: vi.fn(),
  saveChapter: vi.fn(),
  createSystemSnapshot: vi.fn(),
  getBookTree: vi.fn(),
  getWorkspace: vi.fn(),
  listNotes: vi.fn(),
  saveNote: vi.fn(),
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
    bookOutlines: [],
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
  });

  afterEach(() => {
    useWorkspaceStore().stopActivityTimer();
    Object.defineProperty(globalThis, "window", {
      value: originalWindow,
      configurable: true,
      writable: true,
    });
  });

  it("skips overwriting active chapter if chapterEditVersion advances during snapshot", async () => {
    const ws = useWorkspaceStore();
    const book = makeBook();
    ws.currentBook = book;
    ws.currentChapterId = "ch_1";
    ws.chapterContent = "  旧段落一\n  旧段落二";
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);

    apiMocks.readChapter.mockResolvedValue({
      bookId: "bk_1",
      chapterId: "ch_1",
      content: "  旧段落一\n  旧段落二",
    });
    apiMocks.createSystemSnapshot.mockImplementation(async () => {
      // Simulate user editing while snapshot IPC is in flight, even if saveState returns to saved.
      ws.updateChapterDraft("用户刚输入的新正文");
      ws.applyRestoredChapterContent("用户刚输入的新正文");
    });

    const { formatBookChapters } = useBatchFormatting();
    await formatBookChapters();

    expect(apiMocks.saveChapter).not.toHaveBeenCalled();
    expect(ws.chapterContent).toBe("用户刚输入的新正文");
  });

  it("skips formatting an open dirty note in formatBookNotes", async () => {
    const ws = useWorkspaceStore();
    ws.currentBook = makeBook();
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
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);
    apiMocks.listNotes.mockResolvedValue([note]);

    let noteDirty = false;
    ws.registerPendingSaveFlusher(() => Promise.resolve(true), {
      getDocKey: () => "note:nt_1",
      isDirty: () => noteDirty,
    });
    apiMocks.createSystemSnapshot.mockImplementation(async () => {
      noteDirty = true;
    });

    const { formatBookNotes } = useBatchFormatting();
    await formatBookNotes();

    expect(apiMocks.saveNote).not.toHaveBeenCalled();
  });
});
