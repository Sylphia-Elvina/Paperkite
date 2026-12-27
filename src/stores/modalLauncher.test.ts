import { createPinia, setActivePinia } from "pinia";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { BookMeta, WorkspaceIndex } from "@/types/models";

const apiMocks = vi.hoisted(() => ({
  readChapter: vi.fn(),
  readOutline: vi.fn(),
  getBookTree: vi.fn(),
  getWorkspace: vi.fn(),
  listNotes: vi.fn(),
}));

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => false,
  api: apiMocks,
}));

import { useModalLauncherStore } from "./modalLauncher";
import { useWorkspaceStore } from "./workspace";

function makeBook(): BookMeta {
  return {
    schemaVersion: 1,
    id: "bk_1",
    title: "测试作品",
    author: "",
    summary: "",
    status: "ongoing",
    createdAt: "2026-12-28T00:00:00Z",
    updatedAt: "2026-12-28T00:00:00Z",
    volumes: [],
    bookOutlines: [{ id: "bo_1", title: "总纲一", order: 0, updatedAt: "2026-12-28T00:00:00Z" }],
    entityTagOrder: [],
    noteTagOrder: [],
    chapters: [
      {
        id: "ch_1",
        volumeId: null,
        title: "第一章",
        order: 0,
        format: "plain",
        wordCount: 5,
        updatedAt: "2026-12-28T00:00:00Z",
        hasConflict: false,
      },
    ],
    extensions: {},
  };
}

function makeWorkspace(): WorkspaceIndex {
  return {
    schemaVersion: 1,
    books: [
      {
        id: "bk_1",
        title: "测试作品",
        status: "ongoing",
        updatedAt: "2026-12-28T00:00:00Z",
        order: 0,
        totalWords: 5,
        coverPath: null,
      },
    ],
    extensions: {},
  };
}

describe("useModalLauncherStore snapshot restoration hooks", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    setActivePinia(createPinia());
    apiMocks.getBookTree.mockResolvedValue(makeBook());
    apiMocks.getWorkspace.mockResolvedValue(makeWorkspace());
    apiMocks.readOutline.mockResolvedValue({
      bookId: "bk_1",
      scope: { book: { outlineId: "bo_1" } },
      content: "总纲内容",
    });
    apiMocks.listNotes.mockResolvedValue([]);
  });

  it("openChapterSnapshots attaches onRestored that updates active chapter, refreshes book tree, and notifies mutation", async () => {
    const ws = useWorkspaceStore();
    const launcher = useModalLauncherStore();

    ws.currentBook = makeBook();
    ws.currentChapterId = "ch_1";
    ws.chapterContent = "当前未恢复内容";
    const mutationSpy = vi.fn();
    ws.registerMutationListener(mutationSpy);

    await launcher.openChapterSnapshots("bk_1", "ch_1", "第一章");
    expect(launcher.snapshotRequest).not.toBeNull();
    expect(launcher.snapshotRequest?.onRestored).toBeTypeOf("function");

    await launcher.snapshotRequest?.onRestored?.("恢复后的历史正文");
    expect(ws.chapterContent).toBe("恢复后的历史正文");
    expect(apiMocks.getBookTree).toHaveBeenCalledWith("bk_1");
    expect(apiMocks.getWorkspace).toHaveBeenCalled();
    expect(mutationSpy).toHaveBeenCalledTimes(1);
  });

  it("no-arg openSnapshotModal attaches onRestored for the active chapter", async () => {
    const ws = useWorkspaceStore();
    const launcher = useModalLauncherStore();

    ws.currentBook = makeBook();
    ws.currentChapterId = "ch_1";
    ws.chapterContent = "旧草稿";
    const mutationSpy = vi.fn();
    ws.registerMutationListener(mutationSpy);

    await launcher.openSnapshotModal();
    expect(launcher.snapshotRequest?.targetKind).toBe("chapter");
    expect(launcher.snapshotRequest?.onRestored).toBeTypeOf("function");

    await launcher.snapshotRequest?.onRestored?.("无参弹窗恢复的正文");
    expect(ws.chapterContent).toBe("无参弹窗恢复的正文");
    expect(mutationSpy).toHaveBeenCalledTimes(1);
  });

  it("openOutlineSnapshots and openNoteSnapshots flush pending saves before opening and notify mutation on restore", async () => {
    const ws = useWorkspaceStore();
    const launcher = useModalLauncherStore();

    ws.currentBook = makeBook();
    ws.bookNotes = [
      {
        schemaVersion: 1,
        id: "nt_1",
        scope: "book",
        bookId: "bk_1",
        title: "笔记甲",
        tags: [],
        content: "旧笔记",
        createdAt: "2026-12-28T00:00:00Z",
        updatedAt: "2026-12-28T00:00:00Z",
        extensions: {},
      },
    ];
    const flusherSpy = vi.fn(async () => true);
    ws.registerPendingSaveFlusher(flusherSpy);
    const mutationSpy = vi.fn();
    ws.registerMutationListener(mutationSpy);

    await launcher.openOutlineSnapshots("bk_1", { book: { outlineId: "bo_1" } }, "总纲一");
    expect(flusherSpy).toHaveBeenCalledTimes(1);
    await launcher.snapshotRequest?.onRestored?.("恢复后的总纲");
    expect(mutationSpy).toHaveBeenCalledTimes(1);

    await launcher.openNoteSnapshots("bk_1", "nt_1");
    expect(flusherSpy).toHaveBeenCalledTimes(2);
    await launcher.snapshotRequest?.onRestored?.("恢复后的笔记");
    expect(apiMocks.listNotes).toHaveBeenCalledWith("book", "bk_1");
    expect(mutationSpy).toHaveBeenCalledTimes(2);
  });

  it("blocks opening snapshot modals when flushPendingSaves fails", async () => {
    const ws = useWorkspaceStore();
    const launcher = useModalLauncherStore();

    ws.currentBook = makeBook();
    ws.currentChapterId = "ch_1";
    ws.registerPendingSaveFlusher(async () => false);

    await launcher.openSnapshotModal();
    expect(launcher.snapshotRequest).toBeNull();
    expect(ws.errorMessage).toContain("未保存成功");

    ws.clearError();
    await launcher.openChapterSnapshots("bk_1", "ch_1");
    expect(launcher.snapshotRequest).toBeNull();
    expect(ws.errorMessage).toContain("未保存成功");
  });
});
