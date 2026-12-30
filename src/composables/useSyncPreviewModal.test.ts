import { nextTick } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import {
  actionLabel,
  displayActionKind,
  itemCategory,
  useSyncPreviewModal,
} from "./useSyncPreviewModal";
import { useDialogStore } from "@/stores/dialog";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import type {
  PendingSyncAction,
  PendingSyncItemDetail,
  PendingSyncItemKind,
  PendingSyncItemSummary,
  PendingSyncSummary,
  SyncConfigView,
} from "@/types/models";

const apiMocks = vi.hoisted(() => ({
  getSyncConfig: vi.fn(),
  saveSyncConfig: vi.fn(),
  testSyncConnection: vi.fn(),
  triggerSync: vi.fn(),
  prepareSyncPlan: vi.fn(),
  getPendingSyncItemDetail: vi.fn(),
  commitSyncPlan: vi.fn(),
  exportPendingSyncZip: vi.fn(),
  cancelSyncPlan: vi.fn(),
  getSyncStatus: vi.fn(),
  listConflicts: vi.fn(),
  resolveConflict: vi.fn(),
  resetSyncState: vi.fn(),
  clearRemoteSyncData: vi.fn(),
}));

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => true,
  api: apiMocks,
}));

function makeConfig(): SyncConfigView {
  return {
    enabled: true,
    provider: "webdav",
    endpoint: "https://dav.example.com/dav",
    username: "tester",
    remoteBasePath: "Paperkite",
    autoSync: true,
    syncOnTyping: true,
    confirmBeforePull: true,
    debounceSecs: 15,
    minIntervalSecs: 60,
    hasPassword: true,
    device: {
      schemaVersion: 1,
      deviceId: "dev_1",
      deviceName: "TestHost",
      platform: "windows",
    },
    lastSyncedAt: null,
    lastRev: 1,
  };
}

function makeItem(
  relPath: string,
  title: string,
  overrides: {
    action?: PendingSyncAction;
    kind?: PendingSyncItemKind;
  } = {},
): PendingSyncItemSummary {
  return {
    relPath,
    action: overrides.action ?? "modify",
    kind: overrides.kind ?? "chapter",
    bookId: "bk_1",
    bookTitle: "测试作品",
    title,
    subtitle: "正文",
    addedLines: 3,
    deletedLines: 1,
    summaryText: null,
    remoteSizeBytes: 256,
    localSizeBytes: 200,
    contentCached: true,
    isBinary: false,
  };
}

function makeSummary(planId: string, items?: PendingSyncItemSummary[]): PendingSyncSummary {
  const list = items ?? [
    makeItem("books/bk_1/chapters/ch_1.txt", "第一章"),
    makeItem("books/bk_1/chapters/ch_2.txt", "第二章"),
  ];
  return {
    planId,
    createdAt: "2026-12-28T00:00:00Z",
    remoteRev: 5,
    lightweightMode: false,
    degradedReason: null,
    totalRemoteBytes: 512,
    addCount: list.filter((i) => i.action === "add").length,
    modifyCount: list.filter((i) => i.action === "modify").length,
    deleteCount: list.filter((i) => i.action === "delete").length,
    mergeCount: list.filter((i) => i.action === "merge").length,
    conflictCount: list.filter((i) => i.action === "conflict").length,
    localUploadCount: 0,
    localDeleteRemoteCount: 0,
    items: list,
  };
}

function createDeferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

describe("useSyncPreviewModal", () => {
  beforeEach(() => {
    vi.stubGlobal("window", globalThis);
    setActivePinia(createPinia());
    vi.clearAllMocks();
    apiMocks.getSyncStatus.mockResolvedValue({
      enabled: true,
      syncing: false,
      state: "idle",
      lastSyncedAt: null,
      lastRev: 1,
      conflictCount: 0,
      hasPendingPull: true,
      pendingPullCount: 2,
      nextRetryAfter: null,
    });
    apiMocks.listConflicts.mockResolvedValue([]);
  });

  it("supports nested back stack: detail view returns to list, list view triggers cancel confirmation", async () => {
    const sync = useSyncStore();
    const dialog = useDialogStore();
    sync.config = makeConfig();
    sync.pendingPlan = makeSummary("sp_1");
    sync.showPreviewModal = true;

    const modal = useSyncPreviewModal();

    // Open item detail
    apiMocks.getPendingSyncItemDetail.mockResolvedValueOnce({
      relPath: "books/bk_1/chapters/ch_1.txt",
      action: "modify",
      kind: "chapter",
      bookTitle: "测试作品",
      title: "第一章",
      isBinary: false,
      localContent: "旧正文",
      remoteContent: "新正文",
      note: null,
    } satisfies PendingSyncItemDetail);

    await modal.openItemDetail(sync.pendingPlan.items[0]);
    expect(modal.isDetailView.value).toBe(true);
    expect(modal.detail.value?.title).toBe("第一章");

    // First back press from detail view -> returns to list without cancelling modal
    const confirmSpy = vi.spyOn(dialog, "confirm").mockResolvedValue(true);
    expect(modal.handleBackPress()).toBe(true);
    expect(modal.isDetailView.value).toBe(false);
    expect(confirmSpy).not.toHaveBeenCalled();
    expect(sync.showPreviewModal).toBe(true);

    // Second back press from list view -> opens cancel confirmation and downgrades to manual-only
    apiMocks.cancelSyncPlan.mockResolvedValueOnce({ ...makeConfig(), autoSync: false });
    expect(modal.handleBackPress()).toBe(true);
    await vi.waitFor(() => {
      expect(confirmSpy).toHaveBeenCalledTimes(1);
      expect(apiMocks.cancelSyncPlan).toHaveBeenCalledWith("sp_1", true);
    });
    expect(sync.pendingPlan).toBeNull();
    expect(sync.showPreviewModal).toBe(false);
    expect(sync.config?.autoSync).toBe(false);
  });

  it("guards out-of-order detail responses with detailSeq", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    sync.pendingPlan = makeSummary("sp_seq");
    const modal = useSyncPreviewModal();

    const first = createDeferred<PendingSyncItemDetail>();
    const second = createDeferred<PendingSyncItemDetail>();
    apiMocks.getPendingSyncItemDetail
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise);

    const p1 = modal.openItemDetail(sync.pendingPlan.items[0]);
    const p2 = modal.openItemDetail(sync.pendingPlan.items[1]);

    second.resolve({
      relPath: "books/bk_1/chapters/ch_2.txt",
      action: "modify",
      kind: "chapter",
      bookTitle: "测试作品",
      title: "第二章",
      isBinary: false,
      localContent: "二旧",
      remoteContent: "二新",
      note: null,
    });
    await p2;

    // Late response for first item must not overwrite second item
    first.resolve({
      relPath: "books/bk_1/chapters/ch_1.txt",
      action: "modify",
      kind: "chapter",
      bookTitle: "测试作品",
      title: "第一章",
      isBinary: false,
      localContent: "一旧",
      remoteContent: "一新",
      note: null,
    });
    await p1;

    expect(modal.selectedRelPath.value).toBe("books/bk_1/chapters/ch_2.txt");
    expect(modal.detail.value?.title).toBe("第二章");
  });

  it("blocks back press while applying, refreshes smoothly on SYNC_PLAN_STALE, and keeps modal error visible if refresh fails", async () => {
    const sync = useSyncStore();
    const ws = useWorkspaceStore();
    const dialog = useDialogStore();
    sync.config = makeConfig();
    sync.pendingPlan = makeSummary("sp_old");
    sync.showPreviewModal = true;
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);
    const confirmSpy = vi.spyOn(dialog, "confirm");

    const modal = useSyncPreviewModal();

    // 1. Stale plan -> keeps modal mounted while refreshing; blocks back press during busy window
    const commitDef = createDeferred<never>();
    const refreshDef = createDeferred<{ outcome: "pending"; summary: PendingSyncSummary }>();
    apiMocks.commitSyncPlan.mockReturnValueOnce(commitDef.promise);
    apiMocks.prepareSyncPlan.mockReturnValueOnce(refreshDef.promise);

    const applyPromise = modal.handleApply();
    await vi.waitFor(() => {
      expect(apiMocks.commitSyncPlan).toHaveBeenCalledWith("sp_old");
    });
    expect(modal.isBusy()).toBe(true);
    expect(modal.handleBackPress()).toBe(true);
    expect(confirmSpy).not.toHaveBeenCalled();

    commitDef.reject({ code: "SYNC_PLAN_STALE", message: "云端内容已更新" });
    await vi.waitFor(() => {
      expect(apiMocks.prepareSyncPlan).toHaveBeenCalledWith(true, false);
    });
    // Modal stays mounted with old plan until refreshed plan arrives
    expect(sync.pendingPlan?.planId).toBe("sp_old");
    expect(sync.showPreviewModal).toBe(true);

    refreshDef.resolve({ outcome: "pending", summary: makeSummary("sp_new") });
    await applyPromise;
    expect(modal.isBusy()).toBe(false);
    expect(sync.pendingPlan?.planId).toBe("sp_new");
    expect(modal.actionError.value).toBeNull();

    // 2. Stale plan + refresh network failure -> modal remains open and displays actionError
    apiMocks.commitSyncPlan.mockRejectedValueOnce({
      code: "SYNC_PLAN_STALE",
      message: "云端内容已更新",
    });
    apiMocks.prepareSyncPlan.mockRejectedValueOnce(new Error("WebDAV 429 限流"));

    await modal.handleApply();
    expect(sync.pendingPlan?.planId).toBe("sp_new");
    expect(sync.showPreviewModal).toBe(true);
    expect(modal.actionError.value).toContain("429");
  });

  it("maps merge action visually to modify and uses unified manual sync wording", async () => {
    expect(displayActionKind("add")).toBe("add");
    expect(displayActionKind("modify")).toBe("modify");
    expect(displayActionKind("merge")).toBe("modify");
    expect(displayActionKind("delete")).toBe("delete");
    expect(displayActionKind("conflict")).toBe("conflict");

    expect(actionLabel("add")).toBe("新增");
    expect(actionLabel("modify")).toBe("修改");
    expect(actionLabel("merge")).toBe("修改");
    expect(actionLabel("delete")).toBe("删除");
    expect(actionLabel("conflict")).toBe("冲突");

    const sync = useSyncStore();
    const ws = useWorkspaceStore();
    const dialog = useDialogStore();
    sync.config = makeConfig();
    sync.pendingPlan = makeSummary("sp_wording");
    sync.showPreviewModal = true;
    const confirmSpy = vi.spyOn(dialog, "confirm").mockResolvedValue(true);
    const toastSpy = vi.spyOn(ws, "showToast");

    const modal = useSyncPreviewModal();

    apiMocks.exportPendingSyncZip.mockResolvedValueOnce({
      saved: true,
      cancelled: false,
      savedPath: "C:/tmp/out.zip",
      suggestedFilename: "out.zip",
      itemCount: 2,
      config: { ...makeConfig(), autoSync: false },
    });
    await modal.handleExportZip();
    expect(confirmSpy.mock.calls[0]?.[0].title).toContain("手动同步");
    expect(confirmSpy.mock.calls[0]?.[0].title).not.toContain("仅手动同步");
    expect(confirmSpy.mock.calls[0]?.[0].message).not.toContain("仅手动同步");
    expect(toastSpy).toHaveBeenCalledWith(expect.stringContaining("手动同步"));
    expect(toastSpy.mock.calls[0]?.[0]).not.toContain("仅手动同步");

    apiMocks.cancelSyncPlan.mockResolvedValueOnce({ ...makeConfig(), autoSync: false });
    await modal.handleCancel();
    expect(confirmSpy.mock.calls[1]?.[0].title).toContain("手动同步");
    expect(confirmSpy.mock.calls[1]?.[0].title).not.toContain("仅手动同步");
    expect(confirmSpy.mock.calls[1]?.[0].message).not.toContain("仅手动同步");
    expect(toastSpy.mock.calls[1]?.[0]).not.toContain("仅手动同步");
  });

  it("filters category tabs in fixed order, hides empty tabs, merges merge into modify stats, and falls back to all", async () => {
    expect(itemCategory("chapter")).toBe("chapter");
    expect(itemCategory("entity")).toBe("entity");
    expect(itemCategory("outline")).toBe("outline");
    expect(itemCategory("note")).toBe("note");
    expect(itemCategory("cover")).toBe("other");
    expect(itemCategory("avatar")).toBe("other");
    expect(itemCategory("index")).toBe("other");
    expect(itemCategory("profile")).toBe("other");
    expect(itemCategory("stats")).toBe("other");

    const sync = useSyncStore();
    sync.config = makeConfig();
    sync.pendingPlan = makeSummary("sp_cat_1", [
      makeItem("books/bk_1/chapters/ch_1.txt", "第一章", { kind: "chapter", action: "modify" }),
      makeItem("books/bk_1/chapters/ch_2.txt", "第二章", { kind: "chapter", action: "merge" }),
      makeItem("books/bk_1/entities/en_1.json", "角色甲", { kind: "entity", action: "add" }),
      makeItem("books/bk_1/notes/n_1.md", "笔记一", { kind: "note", action: "delete" }),
      makeItem("books/bk_1/cover.png", "封面", { kind: "cover", action: "modify" }),
      makeItem("books/bk_1/stats.json", "统计", { kind: "stats", action: "conflict" }),
    ]);

    const modal = useSyncPreviewModal();

    // outline has 0 items -> hidden; order preserved
    expect(modal.categoryTabs.value).toEqual([
      { key: "all", label: "全部", count: 6 },
      { key: "chapter", label: "章节", count: 2 },
      { key: "entity", label: "设定", count: 1 },
      { key: "note", label: "笔记", count: 1 },
      { key: "other", label: "其他", count: 2 },
    ]);

    // all stats combine modify + merge
    expect(modal.activeCategoryStats.value).toEqual({
      addCount: 1,
      modifyCount: 3,
      deleteCount: 1,
      conflictCount: 1,
    });

    // Switch to chapter tab
    modal.activeCategory.value = "chapter";
    expect(modal.filteredItems.value.map((i) => i.title)).toEqual(["第一章", "第二章"]);
    expect(modal.activeCategoryStats.value).toEqual({
      addCount: 0,
      modifyCount: 2,
      deleteCount: 0,
      conflictCount: 0,
    });

    // Switch to other tab
    modal.activeCategory.value = "other";
    expect(modal.filteredItems.value.map((i) => i.title)).toEqual(["封面", "统计"]);

    // If current category disappears in updated items (same planId), fall back to "all"
    sync.pendingPlan = makeSummary("sp_cat_1", [
      makeItem("books/bk_1/chapters/ch_1.txt", "第一章", { kind: "chapter", action: "add" }),
    ]);
    await nextTick();
    expect(modal.activeCategory.value).toBe("all");
    expect(modal.filteredItems.value).toHaveLength(1);

    // Switching planId also resets activeCategory, actionError, and onlyChangedLines
    sync.pendingPlan = makeSummary("sp_cat_2", [
      makeItem("books/bk_1/chapters/ch_1.txt", "第一章", { kind: "chapter", action: "add" }),
      makeItem("books/bk_1/outline/o_1.md", "大纲一", { kind: "outline", action: "modify" }),
    ]);
    await nextTick();
    modal.activeCategory.value = "outline";
    modal.actionError.value = "上次应用失败";
    modal.onlyChangedLines.value = false;
    sync.pendingPlan = makeSummary("sp_cat_3", [
      makeItem("books/bk_1/chapters/ch_1.txt", "第一章", { kind: "chapter", action: "add" }),
      makeItem("books/bk_1/outline/o_2.md", "大纲二", { kind: "outline", action: "modify" }),
    ]);
    await nextTick();
    expect(modal.activeCategory.value).toBe("all");
    expect(modal.actionError.value).toBeNull();
    expect(modal.onlyChangedLines.value).toBe(true);
  });

  it("computes line diffResult for opened detail and resets onlyChangedLines when switching items", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    sync.pendingPlan = makeSummary("sp_diff_mode");
    const modal = useSyncPreviewModal();

    const localLines = Array.from({ length: 12 }, (_, i) => `第${i + 1}行`);
    const remoteLines = [...localLines];
    remoteLines[5] = "第6行已修改";

    apiMocks.getPendingSyncItemDetail.mockResolvedValueOnce({
      relPath: "books/bk_1/chapters/ch_1.txt",
      action: "modify",
      kind: "chapter",
      bookTitle: "测试作品",
      title: "第一章",
      isBinary: false,
      localContent: localLines.join("\n"),
      remoteContent: remoteLines.join("\n"),
      note: null,
    });

    await modal.openItemDetail(sync.pendingPlan.items[0]);
    expect(modal.diffResult.value.lines.some((l) => l.type === "del" && l.text === "第6行")).toBe(true);
    expect(modal.diffResult.value.lines.some((l) => l.type === "add" && l.text === "第6行已修改")).toBe(true);

    // Toggle full text mode, then switch detail item -> resets to diff mode
    modal.onlyChangedLines.value = false;
    await nextTick();
    apiMocks.getPendingSyncItemDetail.mockResolvedValueOnce({
      relPath: "books/bk_1/chapters/ch_2.txt",
      action: "modify",
      kind: "chapter",
      bookTitle: "测试作品",
      title: "第二章",
      isBinary: false,
      localContent: "旧",
      remoteContent: "新",
      note: null,
    });
    await modal.openItemDetail(sync.pendingPlan.items[1]);
    expect(modal.onlyChangedLines.value).toBe(true);
  });

  it("renders pure fullTextLines from remoteContent for non-delete items and localContent for delete items", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    sync.pendingPlan = makeSummary("sp_fulltext", [
      makeItem("books/bk_1/chapters/ch_1.txt", "修改章", { action: "modify" }),
      makeItem("books/bk_1/chapters/ch_2.txt", "删除章", { action: "delete" }),
    ]);
    const modal = useSyncPreviewModal();

    // Non-delete item uses remoteContent
    apiMocks.getPendingSyncItemDetail.mockResolvedValueOnce({
      relPath: "books/bk_1/chapters/ch_1.txt",
      action: "modify",
      kind: "chapter",
      bookTitle: "测试作品",
      title: "修改章",
      isBinary: false,
      localContent: "本地旧内容",
      remoteContent: "云端第一段\r\n云端第二段",
      note: null,
    });
    await modal.openItemDetail(sync.pendingPlan.items[0]);
    expect(modal.isFullTextDeletedPreview.value).toBe(false);
    expect(modal.fullTextContent.value).toBe("云端第一段\r\n云端第二段");
    expect(modal.fullTextLines.value).toEqual(["云端第一段", "云端第二段"]);

    // Delete item uses localContent and flags deleted preview
    apiMocks.getPendingSyncItemDetail.mockResolvedValueOnce({
      relPath: "books/bk_1/chapters/ch_2.txt",
      action: "delete",
      kind: "chapter",
      bookTitle: "测试作品",
      title: "删除章",
      isBinary: false,
      localContent: "即将移除的第一段\n即将移除的第二段",
      remoteContent: "",
      note: null,
    });
    await modal.openItemDetail(sync.pendingPlan.items[1]);
    expect(modal.isFullTextDeletedPreview.value).toBe(true);
    expect(modal.fullTextContent.value).toBe("即将移除的第一段\n即将移除的第二段");
    expect(modal.fullTextLines.value).toEqual(["即将移除的第一段", "即将移除的第二段"]);
  });

  it("keeps operationLock held continuously across commitPendingPlan stale and refreshPendingPlanAfterStale", async () => {
    const sync = useSyncStore();
    const ws = useWorkspaceStore();
    const operationLock = useOperationLockStore();
    sync.config = makeConfig();
    sync.pendingPlan = makeSummary("sp_lock_old");
    sync.showPreviewModal = true;
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);

    let lockedDuringRefresh: boolean | null = null;
    vi.spyOn(sync, "commitPendingPlan").mockResolvedValueOnce({
      status: "stale",
      message: "云端内容已更新",
    });
    vi.spyOn(sync, "refreshPendingPlanAfterStale").mockImplementationOnce(async () => {
      lockedDuringRefresh = operationLock.isLocked;
      return {
        status: "refreshed",
        summary: makeSummary("sp_lock_new"),
      };
    });

    const modal = useSyncPreviewModal();
    await modal.handleApply();

    expect(lockedDuringRefresh).toBe(true);
    expect(operationLock.isLocked).toBe(false);
    expect(modal.actionBusy.value).toBe(false);
  });

  it("releases operationLock before invoking onOpenConflicts on committed and stale-completed conflict paths", async () => {
    const sync = useSyncStore();
    const ws = useWorkspaceStore();
    const operationLock = useOperationLockStore();
    sync.config = makeConfig();
    sync.showPreviewModal = true;
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);

    const conflictReport = {
      status: "conflict",
      downloaded: 1,
      uploaded: 0,
      deletedLocal: 0,
      deletedRemote: 0,
      merged: 0,
      conflictsCreated: 1,
      rev: 8,
      syncedAt: "2026-12-28T00:05:00Z",
      message: "发现 1 处冲突",
    };

    const lockStates: boolean[] = [];
    const onOpenConflicts = vi.fn(() => {
      lockStates.push(operationLock.isLocked);
    });
    const modal = useSyncPreviewModal({ onOpenConflicts });

    // 1. Direct committed path with conflictsCreated > 0
    sync.pendingPlan = makeSummary("sp_commit_conflict");
    vi.spyOn(sync, "commitPendingPlan").mockResolvedValueOnce({
      status: "committed",
      report: conflictReport,
    });
    await modal.handleApply();
    expect(onOpenConflicts).toHaveBeenCalledTimes(1);
    expect(lockStates[0]).toBe(false);
    expect(operationLock.isLocked).toBe(false);

    // 2. Stale -> refresh completed path with conflictsCreated > 0
    sync.pendingPlan = makeSummary("sp_stale_conflict");
    vi.spyOn(sync, "commitPendingPlan").mockResolvedValueOnce({
      status: "stale",
      message: "云端内容已更新",
    });
    vi.spyOn(sync, "refreshPendingPlanAfterStale").mockResolvedValueOnce({
      status: "completed",
      report: conflictReport,
    });
    await modal.handleApply();
    expect(onOpenConflicts).toHaveBeenCalledTimes(2);
    expect(lockStates[1]).toBe(false);
    expect(operationLock.isLocked).toBe(false);
  });
});
