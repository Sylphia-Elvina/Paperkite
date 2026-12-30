import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type {
  PendingSyncSummary,
  SyncConfigView,
  SyncPrepareOutcome,
  SyncReport,
  SyncStatusSnapshot,
} from "@/types/models";

const apiMocks = vi.hoisted(() => ({
  getSyncConfig: vi.fn(),
  getSyncStatus: vi.fn(),
  listConflicts: vi.fn(),
  triggerSync: vi.fn(),
  prepareSyncPlan: vi.fn(),
  getPendingSyncItemDetail: vi.fn(),
  commitSyncPlan: vi.fn(),
  exportPendingSyncZip: vi.fn(),
  cancelSyncPlan: vi.fn(),
  resolveConflict: vi.fn(),
  resetSyncBaseline: vi.fn(),
  saveSyncConfig: vi.fn(),
  testSyncConnection: vi.fn(),
  clearRemoteSyncData: vi.fn(),
}));

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => true,
  api: apiMocks,
}));

import { useSyncStore } from "./sync";

function createDeferred<T>() {
  let resolve!: (val: T) => void;
  let reject!: (reason?: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function makeConfig(): SyncConfigView {
  return {
    enabled: true,
    provider: "webdav",
    endpoint: "https://dav.example.com/dav",
    remoteBasePath: "Paperkite",
    username: "writer@example.com",
    hasPassword: true,
    autoSync: true,
    syncOnTyping: true,
    confirmBeforePull: true,
    debounceSecs: 15,
    minIntervalSecs: 60,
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

function makeStatus(): SyncStatusSnapshot {
  return {
    enabled: true,
    configured: true,
    state: "synced",
    lastSyncedAt: "2026-12-28T00:00:00Z",
    lastRev: 1,
    conflictCount: 0,
    consecutiveFailures: 0,
    nextRetryAfter: null,
    hasPendingPull: false,
    pendingPullCount: 0,
  };
}

function makeReport(rev: number): SyncReport {
  return {
    status: "synced",
    downloaded: 0,
    uploaded: 1,
    deletedLocal: 0,
    deletedRemote: 0,
    merged: 0,
    conflictsCreated: 0,
    rev,
    syncedAt: "2026-12-28T00:01:00Z",
    message: "同步完成",
  };
}

function makeCompletedOutcome(rev: number): SyncPrepareOutcome {
  return {
    outcome: "completed",
    report: makeReport(rev),
  };
}

function makePendingSummary(planId = "sp_01"): PendingSyncSummary {
  return {
    planId,
    createdAt: "2026-12-28T00:02:00Z",
    remoteRev: 5,
    lightweightMode: false,
    degradedReason: null,
    totalRemoteBytes: 1200,
    addCount: 1,
    modifyCount: 1,
    deleteCount: 0,
    mergeCount: 0,
    conflictCount: 0,
    localUploadCount: 0,
    localDeleteRemoteCount: 0,
    items: [
      {
        relPath: "books/bk_1/chapters/ch_1.txt",
        action: "modify",
        kind: "chapter",
        bookId: "bk_1",
        bookTitle: "测试作品",
        title: "第一章",
        subtitle: "正文",
        addedLines: 4,
        deletedLines: 1,
        summaryText: null,
        localSizeBytes: 500,
        remoteSizeBytes: 620,
        contentCached: true,
        isBinary: false,
      },
      {
        relPath: "books/bk_1/chapters/ch_2.txt",
        action: "add",
        kind: "chapter",
        bookId: "bk_1",
        bookTitle: "测试作品",
        title: "第二章",
        subtitle: "正文",
        addedLines: 12,
        deletedLines: 0,
        summaryText: null,
        localSizeBytes: 0,
        remoteSizeBytes: 580,
        contentCached: true,
        isBinary: false,
      },
    ],
  };
}

describe("useSyncStore version tracking, preview confirmation & syncBeforeLeave", () => {
  const originalWindow = globalThis.window;

  beforeEach(() => {
    vi.clearAllMocks();
    vi.useFakeTimers();
    Object.defineProperty(globalThis, "window", {
      value: {
        setTimeout: globalThis.setTimeout.bind(globalThis),
        clearTimeout: globalThis.clearTimeout.bind(globalThis),
      },
      configurable: true,
      writable: true,
    });
    apiMocks.getSyncStatus.mockResolvedValue(makeStatus());
    apiMocks.listConflicts.mockResolvedValue([]);
    setActivePinia(createPinia());
  });

  afterEach(() => {
    vi.useRealTimers();
    Object.defineProperty(globalThis, "window", {
      value: originalWindow,
      configurable: true,
      writable: true,
    });
  });

  it("keeps dirtySinceLastSync true when new edits arrive during an in-flight sync", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();

    const firstSync = createDeferred<SyncPrepareOutcome>();
    apiMocks.prepareSyncPlan.mockReturnValueOnce(firstSync.promise);

    sync.notifyLocalChange("other");
    expect(sync.dirtySinceLastSync).toBe(true);

    const runPromise = sync.triggerSync(false);
    expect(sync.syncing).toBe(true);

    // User saves a new edit while sync #1 is still running.
    sync.notifyLocalChange("typing");

    firstSync.resolve(makeCompletedOutcome(2));
    await runPromise;

    // Because localChangeVersion incremented during sync #1, dirtySinceLastSync MUST stay true!
    expect(sync.dirtySinceLastSync).toBe(true);
    sync.clearScheduledSync();
  });

  it("syncBeforeLeave waits for in-flight sync, pushes remaining edits with skipPullIfPending, and cleans up timers", async () => {
    const clearSpy = vi.spyOn(globalThis.window, "clearTimeout");
    const sync = useSyncStore();
    sync.config = makeConfig();

    const firstSync = createDeferred<SyncPrepareOutcome>();
    const secondSync = createDeferred<SyncPrepareOutcome>();
    apiMocks.prepareSyncPlan
      .mockReturnValueOnce(firstSync.promise)
      .mockReturnValueOnce(secondSync.promise);

    sync.notifyLocalChange("other");
    const inFlight = sync.triggerSync(false);

    // Edit happens during first sync, then user leaves app.
    sync.notifyLocalChange("leave");
    const leavePromise = sync.syncBeforeLeave(5000);

    // First sync completes -> syncBeforeLeave should immediately trigger second sync with skipPullIfPending=true.
    firstSync.resolve(makeCompletedOutcome(2));
    await inFlight;
    await vi.waitFor(() => {
      expect(apiMocks.prepareSyncPlan).toHaveBeenCalledTimes(2);
    });
    expect(apiMocks.prepareSyncPlan).toHaveBeenLastCalledWith(false, true);

    secondSync.resolve(makeCompletedOutcome(3));
    await leavePromise;

    expect(sync.dirtySinceLastSync).toBe(false);
    expect(clearSpy).toHaveBeenCalled();
    sync.clearScheduledSync();
  });

  it("does not advance syncedVersion when sync fails", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    apiMocks.prepareSyncPlan.mockRejectedValueOnce(new Error("网络异常"));

    sync.notifyLocalChange("other");
    expect(sync.dirtySinceLastSync).toBe(true);

    const report = await sync.triggerSync(false);
    expect(report).toBeNull();
    expect(sync.dirtySinceLastSync).toBe(true);
    expect(sync.lastError).toContain("网络异常");
    sync.clearScheduledSync();
  });

  it("syncBeforeLeave does not immediately retry when awaited in-flight sync fails", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();

    const firstSync = createDeferred<SyncPrepareOutcome>();
    apiMocks.prepareSyncPlan.mockReturnValueOnce(firstSync.promise);

    sync.notifyLocalChange("other");
    const inFlight = sync.triggerSync(false);
    const leavePromise = sync.syncBeforeLeave(5000);

    firstSync.reject(new Error("云端限流 429"));
    await inFlight;
    await leavePromise;

    expect(apiMocks.prepareSyncPlan).toHaveBeenCalledTimes(1);
    expect(sync.dirtySinceLastSync).toBe(true);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("syncBeforeLeave times out cleanly and clears scheduled timers when in-flight sync hangs", async () => {
    const clearSpy = vi.spyOn(globalThis.window, "clearTimeout");
    const sync = useSyncStore();
    sync.config = makeConfig();

    const hangingSync = createDeferred<SyncPrepareOutcome>();
    apiMocks.prepareSyncPlan.mockReturnValueOnce(hangingSync.promise);

    sync.notifyLocalChange("other");
    void sync.triggerSync(false);

    const leavePromise = sync.syncBeforeLeave(500);
    await vi.advanceTimersByTimeAsync(500);
    await leavePromise;

    expect(apiMocks.prepareSyncPlan).toHaveBeenCalledTimes(1);
    expect(clearSpy).toHaveBeenCalled();
    expect(vi.getTimerCount()).toBe(0);

    hangingSync.resolve(makeCompletedOutcome(2));
    await Promise.resolve();
  });

  it("pauses background auto-sync scheduling while paused and resumes when still dirty", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    apiMocks.prepareSyncPlan.mockResolvedValue(makeCompletedOutcome(2));

    sync.pauseAutoSync();
    expect(sync.autoSyncPaused).toBe(true);

    sync.notifyLocalChange("other");
    sync.scheduleAutoSync(true);
    expect(vi.getTimerCount()).toBe(0);

    await vi.advanceTimersByTimeAsync(120_000);
    expect(apiMocks.prepareSyncPlan).not.toHaveBeenCalled();

    sync.resumeAutoSync();
    expect(sync.autoSyncPaused).toBe(false);
    expect(vi.getTimerCount()).toBe(1);

    await vi.advanceTimersByTimeAsync(60_000);
    expect(apiMocks.prepareSyncPlan).toHaveBeenCalledTimes(1);
    sync.clearScheduledSync();
  });

  it("routes pending remote pull by trigger origin: manual/startup open modal, auto holds badge without interrupting", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    const summary = makePendingSummary("sp_auto");

    // 1. Background auto-sync while writing -> holds pendingPlan & pending_pull badge, does NOT open modal
    apiMocks.prepareSyncPlan.mockResolvedValueOnce({
      outcome: "pending",
      summary,
    });
    const autoRes = await sync.triggerSync(false, "auto");
    expect(autoRes).toBeNull();
    expect(sync.hasPendingPull).toBe(true);
    expect(sync.pendingPullCount).toBe(2);
    expect(sync.uiState).toBe("pending_pull");
    expect(sync.showPreviewModal).toBe(false);

    // Further edits while pending_pull is held do not schedule looping background syncs
    sync.notifyLocalChange("typing");
    expect(vi.getTimerCount()).toBe(0);

    // Clicking the status badge opens the modal
    sync.openPendingPreview();
    expect(sync.showPreviewModal).toBe(true);

    // 2. Manual sync opens modal automatically
    sync.showPreviewModal = false;
    sync.pendingPlan = null;
    apiMocks.prepareSyncPlan.mockResolvedValueOnce({
      outcome: "pending",
      summary: makePendingSummary("sp_manual"),
    });
    await sync.triggerSync(true, "manual");
    expect(sync.showPreviewModal).toBe(true);
    const updatedPlan = sync.pendingPlan as PendingSyncSummary | null;
    expect(updatedPlan?.planId).toBe("sp_manual");
    sync.clearScheduledSync();
  });

  it("handles commitPendingPlan success and SYNC_PLAN_STALE error cleanly", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    const reloadSpy = vi.fn().mockResolvedValue(undefined);
    sync.setAfterRemoteChangeCallback(reloadSpy);

    // 1. Stale remote manifest -> preserves current plan until refreshed so modal does not unmount
    sync.pendingPlan = makePendingSummary("sp_stale");
    sync.showPreviewModal = true;
    apiMocks.commitSyncPlan.mockRejectedValueOnce({
      code: "SYNC_PLAN_STALE",
      message: "Sync plan stale: 云端内容已更新",
    });

    const staleRes = await sync.commitPendingPlan();
    expect(staleRes.status).toBe("stale");
    expect(sync.pendingPlan?.planId).toBe("sp_stale");
    expect(sync.showPreviewModal).toBe(true);
    expect(reloadSpy).not.toHaveBeenCalled();

    // Refresh after stale -> seamlessly swaps in new plan without closing modal
    apiMocks.prepareSyncPlan.mockResolvedValueOnce({
      outcome: "pending",
      summary: makePendingSummary("sp_refreshed"),
    });
    const refreshedRes = await sync.refreshPendingPlanAfterStale();
    expect(refreshedRes.status).toBe("refreshed");
    expect(sync.pendingPlan?.planId).toBe("sp_refreshed");
    expect(sync.showPreviewModal).toBe(true);

    // Refresh failure -> propagates error while preserving modal & plan for user retry
    apiMocks.prepareSyncPlan.mockRejectedValueOnce(new Error("刷新网络失败"));
    await expect(sync.refreshPendingPlanAfterStale()).rejects.toThrow("刷新网络失败");
    expect(sync.pendingPlan?.planId).toBe("sp_refreshed");
    expect(sync.showPreviewModal).toBe(true);

    // 2. Successful commit -> clears plan, closes modal, triggers workspace reload
    sync.pendingPlan = makePendingSummary("sp_ok");
    sync.showPreviewModal = true;
    apiMocks.commitSyncPlan.mockResolvedValueOnce({
      ...makeReport(6),
      downloaded: 2,
    });

    const okRes = await sync.commitPendingPlan();
    expect(okRes.status).toBe("committed");
    expect(sync.pendingPlan).toBeNull();
    expect(sync.showPreviewModal).toBe(false);
    expect(reloadSpy).toHaveBeenCalledTimes(1);
    sync.clearScheduledSync();
  });

  it("handles exportPendingPlanZip cancel vs saved and cancelPendingPlan manual-mode downgrade", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    sync.pendingPlan = makePendingSummary("sp_zip");
    sync.showPreviewModal = true;

    // Cancelled save dialog -> keeps modal open, plan intact, autoSync unchanged
    apiMocks.exportPendingSyncZip.mockResolvedValueOnce({
      saved: false,
      cancelled: true,
      savedPath: null,
      suggestedFilename: "Paperkite云端变更.zip",
      itemCount: 2,
      config: makeConfig(),
    });
    const cancelledRes = await sync.exportPendingPlanZip();
    expect(cancelledRes.cancelled).toBe(true);
    expect(sync.pendingPlan?.planId).toBe("sp_zip");
    expect(sync.showPreviewModal).toBe(true);
    expect(sync.config?.autoSync).toBe(true);

    // Saved ZIP -> clears plan, closes modal, switches to manual-only mode
    apiMocks.exportPendingSyncZip.mockResolvedValueOnce({
      saved: true,
      cancelled: false,
      savedPath: "D:/Exports/Paperkite云端变更.zip",
      suggestedFilename: "Paperkite云端变更.zip",
      itemCount: 2,
      config: { ...makeConfig(), autoSync: false },
    });
    const savedRes = await sync.exportPendingPlanZip();
    expect(savedRes.saved).toBe(true);
    expect(sync.pendingPlan).toBeNull();
    expect(sync.showPreviewModal).toBe(false);
    expect(sync.config?.enabled).toBe(true);
    expect(sync.config?.autoSync).toBe(false);

    // Cancel plan -> clears plan and switches to manual-only mode
    sync.config = makeConfig();
    sync.pendingPlan = makePendingSummary("sp_cancel");
    sync.showPreviewModal = true;
    apiMocks.cancelSyncPlan.mockResolvedValueOnce({ ...makeConfig(), autoSync: false });

    await sync.cancelPendingPlan(true);
    expect(apiMocks.cancelSyncPlan).toHaveBeenCalledWith("sp_cancel", true);
    expect(sync.pendingPlan).toBeNull();
    expect(sync.showPreviewModal).toBe(false);
    expect(sync.config?.autoSync).toBe(false);
    expect(sync.config?.enabled).toBe(true);
    sync.clearScheduledSync();
  });

  it("treats empty remoteBasePath as unconfigured and ineligible for remote clear", () => {
    const sync = useSyncStore();
    sync.config = { ...makeConfig(), remoteBasePath: "   " };
    expect(sync.isConfigured).toBe(false);
    expect(sync.hasSavedTarget).toBe(false);
    expect(sync.uiState).toBe("unconfigured");

    sync.config = { ...makeConfig(), enabled: false, remoteBasePath: "Paperkite" };
    expect(sync.isConfigured).toBe(false);
    expect(sync.hasSavedTarget).toBe(true);
  });

  it("clearRemoteSyncData clears timers, resets state, and reloads disabled config", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    sync.lastSyncedAt = "2026-12-28T00:00:00Z";
    sync.lastError = "上次同步异常";
    sync.notifyLocalChange("other");
    expect(vi.getTimerCount()).toBe(1);

    // Enter manual cooldown to confirm clearRemoteSyncData resets cooldown state as well
    apiMocks.prepareSyncPlan.mockResolvedValueOnce(makeCompletedOutcome(1));
    apiMocks.getSyncStatus.mockResolvedValueOnce(makeStatus());
    apiMocks.listConflicts.mockResolvedValueOnce([]);
    await sync.triggerSync(true);
    expect(sync.manualCooldownActive).toBe(true);

    const disabledCfg = { ...makeConfig(), enabled: false, lastSyncedAt: null, lastRev: 0 };
    const disabledStatus: SyncStatusSnapshot = {
      ...makeStatus(),
      enabled: false,
      state: "unconfigured",
      lastSyncedAt: null,
      lastRev: 0,
    };
    apiMocks.clearRemoteSyncData.mockResolvedValueOnce({
      remotePath: "Paperkite",
      baselineReset: true,
      syncDisabled: true,
    });
    apiMocks.getSyncConfig.mockResolvedValueOnce(disabledCfg);
    apiMocks.getSyncStatus.mockResolvedValueOnce(disabledStatus);
    apiMocks.listConflicts.mockResolvedValueOnce([]);

    const res = await sync.clearRemoteSyncData();
    expect(res.remotePath).toBe("Paperkite");
    expect(res.baselineReset).toBe(true);
    expect(res.syncDisabled).toBe(true);
    expect(vi.getTimerCount()).toBe(0);
    expect(sync.manualCooldownActive).toBe(false);
    expect(sync.lastSyncedAt).toBeNull();
    expect(sync.lastError).toBeNull();
    expect(sync.config?.enabled).toBe(false);
    expect(sync.isConfigured).toBe(false);
    expect(sync.hasSavedTarget).toBe(true);
  });

  it("clearRemoteSyncData propagates errors without wiping local sync state", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    sync.lastSyncedAt = "2026-12-28T00:00:00Z";
    apiMocks.clearRemoteSyncData.mockRejectedValueOnce(new Error("WebDAV 403"));

    await expect(sync.clearRemoteSyncData()).rejects.toThrow("WebDAV 403");
    expect(sync.config?.enabled).toBe(true);
    expect(sync.lastSyncedAt).toBe("2026-12-28T00:00:00Z");
  });

  it("saveConfig switching to manual sync cancels pending debounce timer and blocks auto sync", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();

    // Schedule an auto-sync debounce timer
    sync.notifyLocalChange("typing");
    expect(vi.getTimerCount()).toBe(1);

    // Switch to manual sync and save
    const manualCfg = { ...makeConfig(), autoSync: false };
    apiMocks.saveSyncConfig.mockResolvedValueOnce(manualCfg);
    apiMocks.getSyncStatus.mockResolvedValueOnce(makeStatus());
    apiMocks.listConflicts.mockResolvedValueOnce([]);

    await sync.saveConfig({
      enabled: true,
      endpoint: manualCfg.endpoint,
      remoteBasePath: manualCfg.remoteBasePath,
      username: manualCfg.username,
      autoSync: false,
      syncOnTyping: true,
      confirmBeforePull: true,
      debounceSecs: 15,
      minIntervalSecs: 60,
    });

    expect(vi.getTimerCount()).toBe(0);
    await vi.advanceTimersByTimeAsync(120_000);
    expect(apiMocks.prepareSyncPlan).not.toHaveBeenCalled();

    // Even direct non-forced auto trigger is blocked when autoSync is false
    const autoRes = await sync.triggerSync(false, "auto");
    expect(autoRes).toBeNull();
    expect(apiMocks.prepareSyncPlan).not.toHaveBeenCalled();
  });

  it("aborts auto triggerSync when beforeSyncFlushCallback returns false and proceeds when it returns true", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    const beforeFlush = vi.fn<() => Promise<boolean>>();
    sync.setBeforeSyncFlushCallback(beforeFlush);

    sync.notifyLocalChange("typing");
    expect(sync.dirtySinceLastSync).toBe(true);

    // Flush failure -> must NOT call prepareSyncPlan or advance syncedVersion
    beforeFlush.mockResolvedValueOnce(false);
    const blockedRes = await sync.triggerSync(false, "auto");
    expect(blockedRes).toBeNull();
    expect(beforeFlush).toHaveBeenCalledTimes(1);
    expect(apiMocks.prepareSyncPlan).not.toHaveBeenCalled();
    expect(sync.dirtySinceLastSync).toBe(true);

    // Flush success -> proceeds and marks syncedVersion caught up
    beforeFlush.mockResolvedValueOnce(true);
    apiMocks.prepareSyncPlan.mockResolvedValueOnce(makeCompletedOutcome(4));
    const okRes = await sync.triggerSync(false, "auto");
    expect(okRes?.rev).toBe(4);
    expect(beforeFlush).toHaveBeenCalledTimes(2);
    expect(apiMocks.prepareSyncPlan).toHaveBeenCalledTimes(1);
    expect(sync.dirtySinceLastSync).toBe(false);
    sync.clearScheduledSync();
  });

  it("tracks commitPendingPlan and refreshPendingPlanAfterStale in inFlightSyncPromise to block concurrent sync and coordinate syncBeforeLeave", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    sync.pendingPlan = makePendingSummary("sp_inflight");
    sync.showPreviewModal = true;

    // 1. commitPendingPlan in flight
    const commitDef = createDeferred<SyncReport>();
    apiMocks.commitSyncPlan.mockReturnValueOnce(commitDef.promise);

    const commitPromise = sync.commitPendingPlan();
    expect(sync.syncing).toBe(true);

    // Concurrent triggerSync must be rejected while commit is in flight
    const concurrentRes = await sync.triggerSync(false, "auto");
    expect(concurrentRes).toBeNull();
    expect(apiMocks.prepareSyncPlan).not.toHaveBeenCalled();

    // syncBeforeLeave must wait until commit finishes before resolving
    let leaveDone = false;
    const leavePromise = sync.syncBeforeLeave(5000).then(() => {
      leaveDone = true;
    });
    await Promise.resolve();
    expect(leaveDone).toBe(false);

    commitDef.resolve(makeReport(7));
    const commitRes = await commitPromise;
    await leavePromise;
    expect(commitRes.status).toBe("committed");
    expect(leaveDone).toBe(true);

    // 2. refreshPendingPlanAfterStale in flight
    const refreshDef = createDeferred<SyncPrepareOutcome>();
    apiMocks.prepareSyncPlan.mockReturnValueOnce(refreshDef.promise);

    const refreshPromise = sync.refreshPendingPlanAfterStale();
    expect(sync.syncing).toBe(true);

    const concurrentDuringRefresh = await sync.triggerSync(true, "manual");
    expect(concurrentDuringRefresh).toBeNull();
    expect(apiMocks.prepareSyncPlan).toHaveBeenCalledTimes(1);

    let leaveDone2 = false;
    const leavePromise2 = sync.syncBeforeLeave(5000).then(() => {
      leaveDone2 = true;
    });
    await Promise.resolve();
    expect(leaveDone2).toBe(false);

    refreshDef.resolve({ outcome: "pending", summary: makePendingSummary("sp_refreshed_2") });
    const refreshRes = await refreshPromise;
    await leavePromise2;
    expect(refreshRes.status).toBe("refreshed");
    expect(leaveDone2).toBe(true);
    sync.clearScheduledSync();
  });

  it("resetSyncBaseline clears queued auto-sync debounce timer and restores scheduling on failure", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    apiMocks.resetSyncBaseline.mockResolvedValueOnce(undefined);

    sync.notifyLocalChange("typing");
    expect(vi.getTimerCount()).toBe(1);

    await sync.resetSyncBaseline();
    expect(apiMocks.resetSyncBaseline).toHaveBeenCalledTimes(1);
    expect(vi.getTimerCount()).toBe(0);

    await vi.advanceTimersByTimeAsync(120_000);
    expect(apiMocks.prepareSyncPlan).not.toHaveBeenCalled();

    // Failure during resetSyncBaseline must preserve dirty auto-sync scheduling
    sync.notifyLocalChange("typing");
    expect(vi.getTimerCount()).toBe(1);
    apiMocks.resetSyncBaseline.mockRejectedValueOnce(new Error("重置基线磁盘错误"));
    await expect(sync.resetSyncBaseline()).rejects.toThrow("重置基线磁盘错误");
    expect(vi.getTimerCount()).toBe(1);
    sync.clearScheduledSync();
  });

  it("blocks manual/startup/leave triggerSync on beforeSyncFlush failure and unlocks after non-stale commit error", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    const beforeFlush = vi.fn<() => Promise<boolean>>().mockResolvedValue(false);
    sync.setBeforeSyncFlushCallback(beforeFlush);

    expect(await sync.triggerSync(true, "manual")).toBeNull();
    expect(await sync.triggerSync(false, "startup")).toBeNull();
    expect(await sync.triggerSync(false, "leave")).toBeNull();
    expect(apiMocks.prepareSyncPlan).not.toHaveBeenCalled();

    // Non-stale commit error must reset syncing and release inFlightSyncPromise
    sync.pendingPlan = makePendingSummary("sp_err");
    apiMocks.commitSyncPlan.mockRejectedValueOnce(new Error("网络中断"));
    await expect(sync.commitPendingPlan()).rejects.toThrow("网络中断");
    expect(sync.syncing).toBe(false);

    beforeFlush.mockResolvedValue(true);
    apiMocks.prepareSyncPlan.mockResolvedValueOnce(makeCompletedOutcome(9));
    const afterErr = await sync.triggerSync(true, "manual");
    expect(afterErr?.rev).toBe(9);
    sync.clearScheduledSync();
  });
});
