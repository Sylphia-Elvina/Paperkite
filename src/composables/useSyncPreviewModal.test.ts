import { beforeEach, describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { useSyncPreviewModal } from "./useSyncPreviewModal";
import { useDialogStore } from "@/stores/dialog";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import type {
  PendingSyncItemDetail,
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

function makeItem(relPath: string, title: string): PendingSyncItemSummary {
  return {
    relPath,
    action: "modify",
    kind: "chapter",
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

function makeSummary(planId: string): PendingSyncSummary {
  return {
    planId,
    createdAt: "2026-12-28T00:00:00Z",
    remoteRev: 5,
    lightweightMode: false,
    degradedReason: null,
    totalRemoteBytes: 512,
    addCount: 0,
    modifyCount: 2,
    deleteCount: 0,
    mergeCount: 0,
    conflictCount: 0,
    localUploadCount: 0,
    localDeleteRemoteCount: 0,
    items: [
      makeItem("books/bk_1/chapters/ch_1.txt", "第一章"),
      makeItem("books/bk_1/chapters/ch_2.txt", "第二章"),
    ],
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
});
