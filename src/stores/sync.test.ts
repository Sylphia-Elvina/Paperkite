import { createPinia, setActivePinia } from "pinia";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SyncConfigView, SyncReport, SyncStatusSnapshot } from "@/types/models";

const apiMocks = vi.hoisted(() => ({
  getSyncConfig: vi.fn(),
  getSyncStatus: vi.fn(),
  listConflicts: vi.fn(),
  triggerSync: vi.fn(),
  resolveConflict: vi.fn(),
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

describe("useSyncStore version tracking & syncBeforeLeave", () => {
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

    const firstSync = createDeferred<SyncReport>();
    apiMocks.triggerSync.mockReturnValueOnce(firstSync.promise);

    sync.notifyLocalChange("other");
    expect(sync.dirtySinceLastSync).toBe(true);

    const runPromise = sync.triggerSync(false);
    expect(sync.syncing).toBe(true);

    // User saves a new edit while sync #1 is still running.
    sync.notifyLocalChange("typing");

    firstSync.resolve(makeReport(2));
    await runPromise;

    // Because localChangeVersion incremented during sync #1, dirtySinceLastSync MUST stay true!
    expect(sync.dirtySinceLastSync).toBe(true);
    sync.clearScheduledSync();
  });

  it("syncBeforeLeave waits for in-flight sync, pushes remaining edits, and cleans up timers", async () => {
    const clearSpy = vi.spyOn(globalThis.window, "clearTimeout");
    const sync = useSyncStore();
    sync.config = makeConfig();

    const firstSync = createDeferred<SyncReport>();
    const secondSync = createDeferred<SyncReport>();
    apiMocks.triggerSync
      .mockReturnValueOnce(firstSync.promise)
      .mockReturnValueOnce(secondSync.promise);

    sync.notifyLocalChange("other");
    const inFlight = sync.triggerSync(false);

    // Edit happens during first sync, then user leaves app.
    sync.notifyLocalChange("leave");
    const leavePromise = sync.syncBeforeLeave(5000);

    // First sync completes -> syncBeforeLeave should immediately trigger second sync for the remaining edit.
    firstSync.resolve(makeReport(2));
    await inFlight;
    await vi.waitFor(() => {
      expect(apiMocks.triggerSync).toHaveBeenCalledTimes(2);
    });

    secondSync.resolve(makeReport(3));
    await leavePromise;

    expect(sync.dirtySinceLastSync).toBe(false);
    expect(clearSpy).toHaveBeenCalled();
    sync.clearScheduledSync();
  });

  it("does not advance syncedVersion when sync fails", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    apiMocks.triggerSync.mockRejectedValueOnce(new Error("网络异常"));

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

    const firstSync = createDeferred<SyncReport>();
    apiMocks.triggerSync.mockReturnValueOnce(firstSync.promise);

    sync.notifyLocalChange("other");
    const inFlight = sync.triggerSync(false);
    const leavePromise = sync.syncBeforeLeave(5000);

    firstSync.reject(new Error("云端限流 429"));
    await inFlight;
    await leavePromise;

    expect(apiMocks.triggerSync).toHaveBeenCalledTimes(1);
    expect(sync.dirtySinceLastSync).toBe(true);
    expect(vi.getTimerCount()).toBe(0);
  });

  it("syncBeforeLeave times out cleanly and clears scheduled timers when in-flight sync hangs", async () => {
    const clearSpy = vi.spyOn(globalThis.window, "clearTimeout");
    const sync = useSyncStore();
    sync.config = makeConfig();

    const hangingSync = createDeferred<SyncReport>();
    apiMocks.triggerSync.mockReturnValueOnce(hangingSync.promise);

    sync.notifyLocalChange("other");
    void sync.triggerSync(false);

    const leavePromise = sync.syncBeforeLeave(500);
    await vi.advanceTimersByTimeAsync(500);
    await leavePromise;

    expect(apiMocks.triggerSync).toHaveBeenCalledTimes(1);
    expect(clearSpy).toHaveBeenCalled();
    expect(vi.getTimerCount()).toBe(0);

    hangingSync.resolve(makeReport(2));
    await Promise.resolve();
  });

  it("pauses background auto-sync scheduling while paused and resumes when still dirty", async () => {
    const sync = useSyncStore();
    sync.config = makeConfig();
    apiMocks.triggerSync.mockResolvedValue(makeReport(2));

    sync.pauseAutoSync();
    expect(sync.autoSyncPaused).toBe(true);

    sync.notifyLocalChange("other");
    sync.scheduleAutoSync(true);
    expect(vi.getTimerCount()).toBe(0);

    await vi.advanceTimersByTimeAsync(120_000);
    expect(apiMocks.triggerSync).not.toHaveBeenCalled();

    sync.resumeAutoSync();
    expect(sync.autoSyncPaused).toBe(false);
    expect(vi.getTimerCount()).toBe(1);

    await vi.advanceTimersByTimeAsync(60_000);
    expect(apiMocks.triggerSync).toHaveBeenCalledTimes(1);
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
    apiMocks.triggerSync.mockResolvedValueOnce({
      pushed: 0,
      pulled: 0,
      deletedLocal: 0,
      deletedRemote: 0,
      conflicts: 0,
      newRev: 1,
      syncedAt: "2026-12-28T00:00:01Z",
      message: "ok",
    });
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
});
