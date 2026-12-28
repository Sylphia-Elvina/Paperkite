import { ref } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { useCatalogActions } from "./useCatalogActions";
import type { BookMeta, TrashItem, WorkspaceIndex } from "@/types/models";
import { DEFAULT_NUMBERING_CONFIG } from "@/utils/numbering";

const {
  reorderCatalogMock,
  deleteVolumeMock,
  deleteChapterMock,
  getWorkspaceMock,
  listTrashMock,
} = vi.hoisted(() => ({
  reorderCatalogMock: vi.fn(),
  deleteVolumeMock: vi.fn(),
  deleteChapterMock: vi.fn(),
  getWorkspaceMock: vi.fn(),
  listTrashMock: vi.fn(),
}));

vi.mock("@/api/tauri", () => ({
  api: {
    reorderCatalog: reorderCatalogMock,
    deleteVolume: deleteVolumeMock,
    deleteChapter: deleteChapterMock,
    getWorkspace: getWorkspaceMock,
    listTrash: listTrashMock,
  },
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
    volumes: [
      { id: "vol_1", title: "第一卷", order: 0, collapsed: false },
      { id: "vol_2", title: "第二卷", order: 1, collapsed: false },
    ],
    bookOutlines: [],
    entityTagOrder: [],
    noteTagOrder: [],
    chapters: [
      {
        id: "ch_r1",
        volumeId: null,
        title: "序章甲",
        order: 0,
        format: "plain",
        wordCount: 100,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
      {
        id: "ch_r2",
        volumeId: null,
        title: "序章乙",
        order: 1,
        format: "plain",
        wordCount: 120,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
      {
        id: "ch_1",
        volumeId: "vol_1",
        title: "第一章",
        order: 0,
        format: "plain",
        wordCount: 200,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
      {
        id: "ch_2",
        volumeId: "vol_1",
        title: "第二章",
        order: 1,
        format: "plain",
        wordCount: 220,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
      {
        id: "ch_3",
        volumeId: "vol_1",
        title: "第三章",
        order: 2,
        format: "plain",
        wordCount: 240,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
      {
        id: "ch_4",
        volumeId: "vol_2",
        title: "第四章",
        order: 0,
        format: "plain",
        wordCount: 260,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
    ],
    extensions: {},
  };
}

function createHarness(initialBook: BookMeta = makeBook()) {
  const workspace = ref<WorkspaceIndex | null>(null);
  const currentBook = ref<BookMeta | null>(initialBook);
  const trashItems = ref<TrashItem[]>([]);
  const showToast = vi.fn();
  const notifyMutation = vi.fn();

  reorderCatalogMock.mockImplementation(
    async (payload: {
      bookId: string;
      volumes: Array<{ id: string; order: number }>;
      chapters: Array<{ id: string; volumeId: string | null; order: number }>;
    }) => {
      const book = currentBook.value!;
      const volOrder = new Map(payload.volumes.map((v) => [v.id, v.order]));
      const chUpdate = new Map(payload.chapters.map((c) => [c.id, c]));
      return {
        ...book,
        volumes: book.volumes.map((v) => ({
          ...v,
          order: volOrder.get(v.id) ?? v.order,
        })),
        chapters: book.chapters.map((c) => {
          const next = chUpdate.get(c.id);
          return next ? { ...c, volumeId: next.volumeId, order: next.order } : c;
        }),
      };
    },
  );

  const flushPendingSaves = vi.fn(async () => true);
  const suspendPendingSaves = vi.fn();
  const abandonPendingSaves = vi.fn();
  const awaitInFlightPendingSaves = vi.fn(async () => {});
  const resumePendingSaves = vi.fn();
  const refreshCurrentBookTree = vi.fn(async () => {});
  const closeTab = vi.fn(async (_tabKey: string, _options?: { skipFlush?: boolean }) => {});

  const actions = useCatalogActions({
    workspace,
    currentBook,
    trashItems,
    getGlobalNumbering: () => DEFAULT_NUMBERING_CONFIG,
    flushPendingSaves,
    suspendPendingSaves,
    abandonPendingSaves,
    awaitInFlightPendingSaves,
    resumePendingSaves,
    refreshCurrentBookTree,
    openChapterTab: vi.fn(async () => {}),
    closeTab,
    updateTabTitle: vi.fn(),
    showToast,
    notifyMutation,
  });

  return {
    currentBook,
    showToast,
    notifyMutation,
    flushPendingSaves,
    suspendPendingSaves,
    abandonPendingSaves,
    awaitInFlightPendingSaves,
    resumePendingSaves,
    refreshCurrentBookTree,
    closeTab,
    actions,
  };
}

describe("useCatalogActions reorder helpers", () => {
  beforeEach(() => {
    reorderCatalogMock.mockReset();
  });

  it("moveVolumeOrder swaps adjacent volumes and passes all chapters to reorderCatalog", async () => {
    const { actions, currentBook, showToast, notifyMutation } = createHarness();

    // 边界无操作
    await actions.moveVolumeOrder("vol_1", -1);
    await actions.moveVolumeOrder("vol_2", 1);
    expect(reorderCatalogMock).not.toHaveBeenCalled();

    await actions.moveVolumeOrder("vol_1", 1);
    expect(reorderCatalogMock).toHaveBeenCalledTimes(1);
    expect(reorderCatalogMock).toHaveBeenCalledWith({
      bookId: "bk_1",
      volumes: [
        { id: "vol_2", order: 0 },
        { id: "vol_1", order: 1 },
      ],
      chapters: currentBook.value!.chapters.map((c) => ({
        id: c.id,
        volumeId: c.volumeId,
        order: c.order,
      })),
    });
    expect(actions.orderedVolumes.value.map((v) => v.id)).toEqual(["vol_2", "vol_1"]);
    expect(notifyMutation).toHaveBeenCalledTimes(1);
    expect(showToast).toHaveBeenCalledTimes(1);
    expect(showToast.mock.calls[0][1]?.label).toBe("撤销");

    // 撤销恢复
    await showToast.mock.calls[0][1].onClick();
    expect(actions.orderedVolumes.value.map((v) => v.id)).toEqual(["vol_1", "vol_2"]);
  });

  it("moveChapterOrder reorders sibling chapters in volumes and at root", async () => {
    const { actions, showToast, notifyMutation } = createHarness();

    // 边界无操作
    await actions.moveChapterOrder("ch_1", -1);
    await actions.moveChapterOrder("ch_3", 1);
    await actions.moveChapterOrder("ch_r1", -1);
    await actions.moveChapterOrder("ch_r2", 1);
    expect(reorderCatalogMock).not.toHaveBeenCalled();

    // 卷内移动
    await actions.moveChapterOrder("ch_2", -1);
    expect(reorderCatalogMock).toHaveBeenCalledTimes(1);
    expect(reorderCatalogMock).toHaveBeenLastCalledWith({
      bookId: "bk_1",
      volumes: [
        { id: "vol_1", order: 0 },
        { id: "vol_2", order: 1 },
      ],
      chapters: [
        { id: "ch_2", volumeId: "vol_1", order: 0 },
        { id: "ch_1", volumeId: "vol_1", order: 1 },
        { id: "ch_3", volumeId: "vol_1", order: 2 },
      ],
    });
    expect(actions.chaptersInVolume("vol_1").map((c) => c.id)).toEqual(["ch_2", "ch_1", "ch_3"]);

    // 根目录移动
    await actions.moveChapterOrder("ch_r1", 1);
    expect(reorderCatalogMock).toHaveBeenCalledTimes(2);
    expect(reorderCatalogMock).toHaveBeenLastCalledWith({
      bookId: "bk_1",
      volumes: [
        { id: "vol_1", order: 0 },
        { id: "vol_2", order: 1 },
      ],
      chapters: [
        { id: "ch_r2", volumeId: null, order: 0 },
        { id: "ch_r1", volumeId: null, order: 1 },
      ],
    });
    expect(actions.rootChapters.value.map((c) => c.id)).toEqual(["ch_r2", "ch_r1"]);
    expect(notifyMutation).toHaveBeenCalledTimes(2);
    expect(showToast).toHaveBeenCalledTimes(2);
    expect(showToast.mock.calls[0][1]?.label).toBe("撤销");
  });

  it("moveChapterToVolume is a no-op when target volume matches current volume", async () => {
    const { actions, showToast, notifyMutation } = createHarness();

    await actions.moveChapterToVolume("ch_1", "vol_1");
    await actions.moveChapterToVolume("ch_r1", null);
    expect(reorderCatalogMock).not.toHaveBeenCalled();
    expect(showToast).not.toHaveBeenCalled();
    expect(notifyMutation).not.toHaveBeenCalled();
  });

  it("moveChapterToVolume appends to target volume and reindexes source volume via applyCatalogReorder", async () => {
    const { actions, showToast, notifyMutation } = createHarness();

    await actions.moveChapterToVolume("ch_2", "vol_2");
    expect(reorderCatalogMock).toHaveBeenCalledTimes(1);
    expect(reorderCatalogMock).toHaveBeenCalledWith({
      bookId: "bk_1",
      volumes: [
        { id: "vol_1", order: 0 },
        { id: "vol_2", order: 1 },
      ],
      chapters: [
        { id: "ch_4", volumeId: "vol_2", order: 0 },
        { id: "ch_2", volumeId: "vol_2", order: 1 },
        { id: "ch_1", volumeId: "vol_1", order: 0 },
        { id: "ch_3", volumeId: "vol_1", order: 1 },
      ],
    });
    expect(actions.chaptersInVolume("vol_2").map((c) => [c.id, c.order])).toEqual([
      ["ch_4", 0],
      ["ch_2", 1],
    ]);
    expect(actions.chaptersInVolume("vol_1").map((c) => [c.id, c.order])).toEqual([
      ["ch_1", 0],
      ["ch_3", 1],
    ]);
    expect(notifyMutation).toHaveBeenCalledTimes(1);
    expect(showToast).toHaveBeenCalledTimes(1);
    expect(showToast.mock.calls[0][0]).toBe("已调整目录顺序");
    expect(showToast.mock.calls[0][1]?.label).toBe("撤销");

    // 撤销恢复到来源与目标卷原顺序
    await showToast.mock.calls[0][1].onClick();
    expect(actions.chaptersInVolume("vol_1").map((c) => [c.id, c.order])).toEqual([
      ["ch_1", 0],
      ["ch_2", 1],
      ["ch_3", 2],
    ]);
    expect(actions.chaptersInVolume("vol_2").map((c) => [c.id, c.order])).toEqual([["ch_4", 0]]);
  });

  it("moveChapterToVolume supports moving a chapter to root (null)", async () => {
    const { actions, showToast, notifyMutation } = createHarness();

    await actions.moveChapterToVolume("ch_1", null);
    expect(reorderCatalogMock).toHaveBeenCalledTimes(1);
    expect(reorderCatalogMock).toHaveBeenCalledWith({
      bookId: "bk_1",
      volumes: [
        { id: "vol_1", order: 0 },
        { id: "vol_2", order: 1 },
      ],
      chapters: [
        { id: "ch_r1", volumeId: null, order: 0 },
        { id: "ch_r2", volumeId: null, order: 1 },
        { id: "ch_1", volumeId: null, order: 2 },
        { id: "ch_2", volumeId: "vol_1", order: 0 },
        { id: "ch_3", volumeId: "vol_1", order: 1 },
      ],
    });
    expect(actions.rootChapters.value.map((c) => [c.id, c.order])).toEqual([
      ["ch_r1", 0],
      ["ch_r2", 1],
      ["ch_1", 2],
    ]);
    expect(actions.chaptersInVolume("vol_1").map((c) => [c.id, c.order])).toEqual([
      ["ch_2", 0],
      ["ch_3", 1],
    ]);
    expect(notifyMutation).toHaveBeenCalledTimes(1);
    expect(showToast).toHaveBeenCalledTimes(1);
    expect(showToast.mock.calls[0][1]?.label).toBe("撤销");
  });
});

describe("useCatalogActions delete guards & tab cleanup", () => {
  beforeEach(() => {
    deleteVolumeMock.mockReset();
    deleteChapterMock.mockReset();
    getWorkspaceMock.mockReset();
    listTrashMock.mockReset();
    getWorkspaceMock.mockResolvedValue({ schemaVersion: 1, books: [], extensions: {} });
    listTrashMock.mockResolvedValue([]);
  });

  it("deleteVolume closes volume outline and all removed chapter/outline tabs", async () => {
    const { actions, currentBook, closeTab } = createHarness();
    deleteVolumeMock.mockResolvedValue({
      ...currentBook.value!,
      volumes: currentBook.value!.volumes.filter((v) => v.id !== "vol_1"),
      chapters: currentBook.value!.chapters.filter((c) => c.volumeId !== "vol_1"),
    });

    await actions.deleteVolume("vol_1", true);

    expect(deleteVolumeMock).toHaveBeenCalledWith("bk_1", "vol_1", true);
    expect(closeTab).toHaveBeenCalledWith("outline:vol:vol_1", { skipFlush: true });
    expect(closeTab).toHaveBeenCalledWith("chapter:ch_1", { skipFlush: true });
    expect(closeTab).toHaveBeenCalledWith("outline:chap:ch_1", { skipFlush: true });
    expect(closeTab).toHaveBeenCalledWith("chapter:ch_2", { skipFlush: true });
    expect(closeTab).toHaveBeenCalledWith("outline:chap:ch_2", { skipFlush: true });
    expect(closeTab).toHaveBeenCalledWith("chapter:ch_3", { skipFlush: true });
    expect(closeTab).toHaveBeenCalledWith("outline:chap:ch_3", { skipFlush: true });
  });

  it("deleteChapter closes chapter and chapter outline tabs", async () => {
    const { actions, closeTab } = createHarness();
    deleteChapterMock.mockResolvedValue(undefined);

    await actions.deleteChapter("ch_1");

    expect(deleteChapterMock).toHaveBeenCalledWith("bk_1", "ch_1");
    expect(closeTab).toHaveBeenCalledWith("chapter:ch_1", { skipFlush: true });
    expect(closeTab).toHaveBeenCalledWith("outline:chap:ch_1", { skipFlush: true });
  });

  it("batchDeleteChapters closes tabs after all deletions finish and resumes failed items", async () => {
    const {
      actions,
      closeTab,
      flushPendingSaves,
      suspendPendingSaves,
      awaitInFlightPendingSaves,
      abandonPendingSaves,
      resumePendingSaves,
      refreshCurrentBookTree,
      notifyMutation,
    } = createHarness();
    const callOrder: string[] = [];
    deleteChapterMock.mockImplementation(async (_bookId: string, cid: string) => {
      callOrder.push(`delete:${cid}`);
      if (cid === "ch_2") {
        throw new Error("磁盘写入失败");
      }
    });
    closeTab.mockImplementation(async (key: string) => {
      callOrder.push(`close:${key}`);
    });

    await expect(actions.batchDeleteChapters(["ch_1", "ch_2"])).rejects.toThrow("磁盘写入失败");

    expect(flushPendingSaves).toHaveBeenCalledWith({
      excludeDocKeys: ["chapter:ch_1", "outline:chap:ch_1", "chapter:ch_2", "outline:chap:ch_2"],
    });
    expect(suspendPendingSaves).toHaveBeenCalledWith([
      "chapter:ch_1",
      "outline:chap:ch_1",
      "chapter:ch_2",
      "outline:chap:ch_2",
    ]);
    expect(awaitInFlightPendingSaves).toHaveBeenCalledTimes(1);
    expect(abandonPendingSaves).toHaveBeenCalledWith(["chapter:ch_1", "outline:chap:ch_1"]);
    expect(resumePendingSaves).toHaveBeenCalledWith(["chapter:ch_2", "outline:chap:ch_2"]);
    expect(callOrder).toEqual([
      "delete:ch_1",
      "delete:ch_2",
      "close:chapter:ch_1",
      "close:outline:chap:ch_1",
    ]);
    expect(closeTab).not.toHaveBeenCalledWith("chapter:ch_2", { skipFlush: true });
    expect(refreshCurrentBookTree).toHaveBeenCalledTimes(1);
    expect(listTrashMock).toHaveBeenCalledTimes(1);
    expect(notifyMutation).toHaveBeenCalledTimes(1);
  });

  it("aborts deletions without calling delete APIs when flushPendingSaves returns false", async () => {
    const { actions, flushPendingSaves } = createHarness();
    flushPendingSaves.mockResolvedValue(false);

    await expect(actions.deleteVolume("vol_1", true)).rejects.toThrow("未保存成功");
    await expect(actions.deleteChapter("ch_1")).rejects.toThrow("未保存成功");
    await expect(actions.batchDeleteChapters(["ch_1", "ch_2"])).rejects.toThrow("未保存成功");

    expect(deleteVolumeMock).not.toHaveBeenCalled();
    expect(deleteChapterMock).not.toHaveBeenCalled();
  });

  it("caches chaptersInVolume per volumeId and returns empty array for unknown volumes", () => {
    const { actions, currentBook } = createHarness();

    const firstVol1 = actions.chaptersInVolume("vol_1");
    const secondVol1 = actions.chaptersInVolume("vol_1");
    expect(firstVol1).toBe(secondVol1);
    expect(firstVol1.map((c) => c.id)).toEqual(["ch_1", "ch_2", "ch_3"]);

    const missing = actions.chaptersInVolume("vol_unknown");
    expect(missing).toEqual([]);

    // Updating currentBook invalidates the computed map cleanly.
    currentBook.value = {
      ...currentBook.value!,
      chapters: currentBook.value!.chapters.map((c) =>
        c.id === "ch_1" ? { ...c, order: 99 } : c,
      ),
    };
    const updatedVol1 = actions.chaptersInVolume("vol_1");
    expect(updatedVol1).not.toBe(firstVol1);
    expect(updatedVol1.map((c) => c.id)).toEqual(["ch_2", "ch_3", "ch_1"]);
  });
});
