import { defineStore } from "pinia";
import { computed, ref } from "vue";
import { api, isTauriRuntime } from "@/api/tauri";
import { formatErrorMessage } from "@/utils/error";
import type {
  ClearRemoteSyncResult,
  ConflictItem,
  ExportPendingSyncZipResult,
  PendingSyncItemDetail,
  PendingSyncSummary,
  PruneRemoteBlobsReport,
  RemoteStorageUsage,
  SaveSyncConfigInput,
  SyncConfigView,
  SyncConnectionTestResult,
  SyncReport,
  SyncStatusSnapshot,
  TestSyncConnectionInput,
} from "@/types/models";

export type SyncUiState =
  | "unconfigured"
  | "idle"
  | "syncing"
  | "pending_pull"
  | "synced"
  | "offline"
  | "backoff"
  | "conflict"
  | "error";

export type SyncTriggerOrigin = "manual" | "startup" | "auto" | "leave";

export type CommitPendingPlanResult =
  | { status: "committed"; report: SyncReport }
  | { status: "stale"; message: string };

export function isSyncPlanStaleError(err: unknown): boolean {
  if (typeof err === "object" && err !== null) {
    const code = (err as { code?: unknown }).code;
    if (code === "SYNC_PLAN_STALE") {
      return true;
    }
  }
  const msg = formatErrorMessage(err, "");
  return msg.includes("SYNC_PLAN_STALE") || msg.includes("Sync plan stale");
}

export const useSyncStore = defineStore("sync", () => {
  const config = ref<SyncConfigView | null>(null);
  const status = ref<SyncStatusSnapshot | null>(null);
  const conflicts = ref<ConflictItem[]>([]);
  const syncing = ref(false);
  const lastReport = ref<SyncReport | null>(null);
  const lastError = ref<string | null>(null);
  const lastSyncedAt = ref<string | null>(null);
  const pendingPlan = ref<PendingSyncSummary | null>(null);
  const showPreviewModal = ref(false);
  const localChangeVersion = ref(0);
  const syncedVersion = ref(0);
  const dirtySinceLastSync = computed(() => localChangeVersion.value > syncedVersion.value);
  const manualCooldownActive = ref(false);

  let debounceTimer: number | null = null;
  let manualCooldownTimer: number | null = null;
  let lastAttemptMs = 0;
  let lastRunFailed = false;
  let inFlightSyncPromise: Promise<unknown> | null = null;
  let beforeSyncFlushCb: (() => Promise<boolean>) | null = null;
  let afterRemoteChangeCb: (() => Promise<void>) | null = null;
  const autoSyncPauseDepth = ref(0);
  const autoSyncPaused = computed(() => autoSyncPauseDepth.value > 0);

  const hasSavedTarget = computed(() =>
    Boolean(
      config.value?.endpoint?.trim() &&
        config.value?.username?.trim() &&
        config.value?.remoteBasePath?.trim() &&
        config.value?.hasPassword,
    ),
  );

  const isConfigured = computed(() =>
    Boolean(
      config.value?.enabled &&
        config.value?.endpoint?.trim() &&
        config.value?.username?.trim() &&
        config.value?.remoteBasePath?.trim(),
    ),
  );

  const conflictCount = computed(() => conflicts.value.length);
  const hasPendingPull = computed(() => Boolean(pendingPlan.value && pendingPlan.value.items.length > 0));
  const pendingPullCount = computed(() => pendingPlan.value?.items.length ?? 0);

  const uiState = computed<SyncUiState>(() => {
    if (syncing.value) return "syncing";
    if (
      !config.value?.enabled ||
      !config.value?.endpoint?.trim() ||
      !config.value?.username?.trim() ||
      !config.value?.remoteBasePath?.trim()
    ) {
      return "unconfigured";
    }
    if (hasPendingPull.value) return "pending_pull";
    if (conflicts.value.length > 0) return "conflict";
    if (lastError.value) {
      if (lastError.value.includes("限流") || lastError.value.includes("退避")) {
        return "backoff";
      }
      if (
        lastError.value.includes("网络") ||
        lastError.value.includes("timeout") ||
        lastError.value.includes("connect")
      ) {
        return "offline";
      }
      return "error";
    }
    if (status.value?.state === "backoff") return "backoff";
    if (lastSyncedAt.value) return "synced";
    return "idle";
  });

  function setBeforeSyncFlushCallback(cb: () => Promise<boolean>) {
    beforeSyncFlushCb = cb;
  }

  function setAfterRemoteChangeCallback(cb: () => Promise<void>) {
    afterRemoteChangeCb = cb;
  }

  async function init() {
    if (!isTauriRuntime()) return;
    try {
      const [cfg, st, cf] = await Promise.all([
        api.getSyncConfig(),
        api.getSyncStatus(),
        api.listConflicts(),
      ]);
      config.value = cfg;
      status.value = st;
      conflicts.value = cf;
      lastSyncedAt.value = st.lastSyncedAt ?? cfg.lastSyncedAt;

      if (cfg.enabled && cfg.autoSync && cfg.hasPassword) {
        void triggerSync(false, "startup");
      }
    } catch (err) {
      lastError.value = formatErr(err);
    }
  }

  async function refreshStatusAndConflicts() {
    if (!isTauriRuntime()) return;
    try {
      const [st, cf] = await Promise.all([api.getSyncStatus(), api.listConflicts()]);
      status.value = st;
      conflicts.value = cf;
      lastSyncedAt.value = st.lastSyncedAt ?? lastSyncedAt.value;
    } catch {
      // Non-fatal background refresh
    }
  }

  function clearDebounceTimer() {
    if (debounceTimer !== null) {
      window.clearTimeout(debounceTimer);
      debounceTimer = null;
    }
  }

  async function saveConfig(input: SaveSyncConfigInput): Promise<SyncConfigView> {
    const saved = await api.saveSyncConfig(input);
    config.value = saved;
    if (!saved.enabled || !saved.autoSync || !saved.hasPassword) {
      clearDebounceTimer();
    }
    pendingPlan.value = null;
    showPreviewModal.value = false;
    lastError.value = null;
    await refreshStatusAndConflicts();
    return saved;
  }

  async function testConnection(
    input?: TestSyncConnectionInput | null,
  ): Promise<SyncConnectionTestResult> {
    return api.testSyncConnection(input);
  }

  function notifyLocalChange(kind: "typing" | "leave" | "other") {
    localChangeVersion.value += 1;
    if (!isTauriRuntime()) return;
    const cfg = config.value;
    if (!cfg || !cfg.enabled || !cfg.autoSync || !cfg.hasPassword) return;
    if (hasPendingPull.value) return;

    // Respect user's "sync while typing" sub-toggle: when disabled, typing only marks dirty
    // and defers cloud push until leaving the chapter/book or exiting the app.
    if (kind === "typing" && !cfg.syncOnTyping) {
      return;
    }

    if (kind === "leave") {
      scheduleAutoSync(true);
    } else {
      scheduleAutoSync(false);
    }
  }

  function scheduleAutoSync(immediate = false) {
    if (!isTauriRuntime()) return;
    if (autoSyncPauseDepth.value > 0) return;
    if (hasPendingPull.value) return;
    const cfg = config.value;
    if (!cfg || !cfg.enabled || !cfg.autoSync || !cfg.hasPassword) return;
    if (!dirtySinceLastSync.value) return;

    clearDebounceTimer();

    const rawDebounce = Number.isFinite(cfg.debounceSecs) ? cfg.debounceSecs : 15;
    const clampedDebounceSecs = Math.min(120, Math.max(5, rawDebounce));
    const rawMinInterval = Number.isFinite(cfg.minIntervalSecs) ? cfg.minIntervalSecs : 60;
    const clampedMinIntervalSecs = Math.min(600, Math.max(15, rawMinInterval));
    const debounceMs = immediate ? 300 : clampedDebounceSecs * 1000;
    const minIntervalMs = clampedMinIntervalSecs * 1000;
    const elapsed = Date.now() - lastAttemptMs;
    const waitMs = Math.max(debounceMs, elapsed < minIntervalMs ? minIntervalMs - elapsed : 0);

    debounceTimer = window.setTimeout(() => {
      debounceTimer = null;
      const latestCfg = config.value;
      if (
        latestCfg &&
        latestCfg.enabled &&
        latestCfg.autoSync &&
        latestCfg.hasPassword &&
        dirtySinceLastSync.value &&
        !hasPendingPull.value
      ) {
        void triggerSync(false, "auto");
      }
    }, waitMs);
  }

  function startManualCooldown() {
    manualCooldownActive.value = true;
    if (manualCooldownTimer !== null) window.clearTimeout(manualCooldownTimer);
    manualCooldownTimer = window.setTimeout(() => {
      manualCooldownActive.value = false;
      manualCooldownTimer = null;
    }, 3000);
  }

  async function triggerSync(
    force = false,
    origin: SyncTriggerOrigin = force ? "manual" : "auto",
  ): Promise<SyncReport | null> {
    if (!isTauriRuntime()) return null;
    if (syncing.value || inFlightSyncPromise) return null;
    if (!isConfigured.value && !force) return null;
    if (!force && origin === "auto" && (!config.value?.autoSync || !config.value?.hasPassword)) {
      return null;
    }

    clearDebounceTimer();

    if (force) {
      startManualCooldown();
    }

    syncing.value = true;
    lastAttemptMs = Date.now();
    const run = async (): Promise<SyncReport | null> => {
      lastRunFailed = false;
      try {
        if (beforeSyncFlushCb) {
          const flushed = await beforeSyncFlushCb();
          if (!flushed) {
            return null;
          }
        }
        const capturedVersion = localChangeVersion.value;
        const outcome = await api.prepareSyncPlan(force, origin === "leave");
        if (outcome.outcome === "completed") {
          const report = outcome.report;
          pendingPlan.value = null;
          showPreviewModal.value = false;
          lastReport.value = report;
          lastSyncedAt.value = report.syncedAt;
          lastError.value = null;
          syncedVersion.value = Math.max(syncedVersion.value, capturedVersion);
          await refreshStatusAndConflicts();

          if (
            (report.downloaded > 0 ||
              report.deletedLocal > 0 ||
              report.merged > 0 ||
              report.conflictsCreated > 0) &&
            afterRemoteChangeCb
          ) {
            await afterRemoteChangeCb();
          }
          return report;
        }

        if (outcome.outcome === "pending") {
          pendingPlan.value = outcome.summary;
          lastError.value = null;
          await refreshStatusAndConflicts();
          if (origin === "manual" || origin === "startup") {
            showPreviewModal.value = true;
          }
          return null;
        }

        // SkippedPendingPull (leave/background): do not block app close or write remote pull
        return null;
      } catch (err) {
        lastRunFailed = true;
        lastError.value = formatErr(err);
        await refreshStatusAndConflicts();
        if (force) {
          throw err;
        }
        return null;
      } finally {
        syncing.value = false;
        inFlightSyncPromise = null;
        if (
          !hasPendingPull.value &&
          autoSyncPauseDepth.value === 0 &&
          localChangeVersion.value > syncedVersion.value &&
          config.value?.enabled &&
          config.value?.autoSync &&
          config.value?.hasPassword
        ) {
          scheduleAutoSync(false);
        }
      }
    };

    const promise = run();
    inFlightSyncPromise = promise;
    return promise;
  }

  function openPendingPreview() {
    if (hasPendingPull.value) {
      showPreviewModal.value = true;
    }
  }

  async function loadPendingItemDetail(relPath: string): Promise<PendingSyncItemDetail> {
    const plan = pendingPlan.value;
    if (!plan) {
      throw new Error("当前没有待确认的同步变更计划");
    }
    const detail = await api.getPendingSyncItemDetail(plan.planId, relPath);
    if (pendingPlan.value?.planId === plan.planId) {
      const target = pendingPlan.value.items.find((item) => item.relPath === relPath);
      if (target) {
        target.contentCached = true;
      }
    }
    return detail;
  }

  async function commitPendingPlan(): Promise<CommitPendingPlanResult> {
    const plan = pendingPlan.value;
    if (!plan) {
      return { status: "stale", message: "待确认的同步预览计划已失效" };
    }
    if (syncing.value || inFlightSyncPromise) {
      throw new Error("当前已有同步任务正在执行，请稍后再试");
    }
    const capturedVersion = localChangeVersion.value;
    syncing.value = true;
    const run = async (): Promise<CommitPendingPlanResult> => {
      try {
        const report = await api.commitSyncPlan(plan.planId);
        pendingPlan.value = null;
        showPreviewModal.value = false;
        lastReport.value = report;
        lastSyncedAt.value = report.syncedAt;
        lastError.value = null;
        syncedVersion.value = Math.max(syncedVersion.value, capturedVersion);
        await refreshStatusAndConflicts();

        if (
          (report.downloaded > 0 ||
            report.deletedLocal > 0 ||
            report.merged > 0 ||
            report.conflictsCreated > 0) &&
          afterRemoteChangeCb
        ) {
          await afterRemoteChangeCb();
        }
        return { status: "committed", report };
      } catch (err) {
        if (isSyncPlanStaleError(err)) {
          // Keep current pendingPlan mounted until refreshed so SyncPreviewModal does not unmount/flicker or lose errors
          await refreshStatusAndConflicts();
          return { status: "stale", message: formatErr(err) };
        }
        lastError.value = formatErr(err);
        await refreshStatusAndConflicts();
        throw err;
      } finally {
        syncing.value = false;
        inFlightSyncPromise = null;
      }
    };
    const promise = run();
    inFlightSyncPromise = promise;
    return promise;
  }

  async function refreshPendingPlanAfterStale(): Promise<
    | { status: "refreshed"; summary: PendingSyncSummary }
    | { status: "completed"; report: SyncReport }
  > {
    if (syncing.value || inFlightSyncPromise) {
      throw new Error("当前已有同步任务正在执行，请稍后再试");
    }
    const capturedVersion = localChangeVersion.value;
    syncing.value = true;
    const run = async (): Promise<
      | { status: "refreshed"; summary: PendingSyncSummary }
      | { status: "completed"; report: SyncReport }
    > => {
      try {
        const outcome = await api.prepareSyncPlan(true, false);
        if (outcome.outcome === "completed") {
          pendingPlan.value = null;
          showPreviewModal.value = false;
          lastReport.value = outcome.report;
          lastSyncedAt.value = outcome.report.syncedAt;
          lastError.value = null;
          syncedVersion.value = Math.max(syncedVersion.value, capturedVersion);
          await refreshStatusAndConflicts();
          if (
            (outcome.report.downloaded > 0 ||
              outcome.report.deletedLocal > 0 ||
              outcome.report.merged > 0 ||
              outcome.report.conflictsCreated > 0) &&
            afterRemoteChangeCb
          ) {
            await afterRemoteChangeCb();
          }
          return { status: "completed", report: outcome.report };
        }
        if (outcome.outcome === "pending") {
          pendingPlan.value = outcome.summary;
          showPreviewModal.value = true;
          lastError.value = null;
          clearScheduledSync();
          await refreshStatusAndConflicts();
          return { status: "refreshed", summary: outcome.summary };
        }
        // Fallback: should not happen with skipPullIfPending=false
        pendingPlan.value = null;
        showPreviewModal.value = false;
        throw new Error("未能获取到最新云端同步清单");
      } catch (err) {
        lastError.value = formatErr(err);
        await refreshStatusAndConflicts();
        throw err;
      } finally {
        syncing.value = false;
        inFlightSyncPromise = null;
      }
    };
    const promise = run();
    inFlightSyncPromise = promise;
    return promise;
  }

  async function exportPendingPlanZip(): Promise<ExportPendingSyncZipResult> {
    const plan = pendingPlan.value;
    if (!plan) {
      throw new Error("当前没有待确认的同步变更计划");
    }
    const result = await api.exportPendingSyncZip(plan.planId);
    if (result.saved && !result.cancelled) {
      config.value = result.config;
      pendingPlan.value = null;
      showPreviewModal.value = false;
      clearScheduledSync();
      await refreshStatusAndConflicts();
    }
    return result;
  }

  async function cancelPendingPlan(disableAutoSync = true): Promise<SyncConfigView> {
    const planId = pendingPlan.value?.planId ?? null;
    const updatedCfg = await api.cancelSyncPlan(planId, disableAutoSync);
    config.value = updatedCfg;
    pendingPlan.value = null;
    showPreviewModal.value = false;
    clearScheduledSync();
    await refreshStatusAndConflicts();
    return updatedCfg;
  }

  async function raceWithTimeout<T>(promise: Promise<T>, ms: number): Promise<void> {
    if (ms <= 0) return;
    let timerId: number | null = null;
    try {
      await Promise.race([
        promise.then(
          () => undefined,
          () => undefined,
        ),
        new Promise<void>((resolve) => {
          timerId = window.setTimeout(resolve, ms);
        }),
      ]);
    } finally {
      if (timerId !== null) {
        window.clearTimeout(timerId);
      }
    }
  }

  /**
   * Best-effort bounded sync when leaving the app (Windows close or Android background).
   * Waits for any in-flight sync first and pushes remaining incremental edits within the timeout budget.
   */
  async function syncBeforeLeave(timeoutMs = 5000): Promise<void> {
    if (!isTauriRuntime()) return;
    const cfg = config.value;
    if (!cfg || !cfg.enabled || !cfg.autoSync || !cfg.hasPassword) return;
    if (!dirtySinceLastSync.value && !inFlightSyncPromise) return;

    const deadline = Date.now() + timeoutMs;
    clearScheduledSync();

    try {
      const hadInFlight = inFlightSyncPromise !== null;
      if (inFlightSyncPromise) {
        await raceWithTimeout(inFlightSyncPromise, deadline - Date.now());
      }

      const remaining = deadline - Date.now();
      if (
        (!hadInFlight || !lastRunFailed) &&
        dirtySinceLastSync.value &&
        !inFlightSyncPromise &&
        remaining > 100
      ) {
        await raceWithTimeout(triggerSync(false, "leave"), remaining);
      }
    } finally {
      clearScheduledSync();
    }
  }

  async function resolveConflict(conflictId: string, resolvedContent: string) {
    await api.resolveConflict(conflictId, resolvedContent);
    localChangeVersion.value += 1;
    await refreshStatusAndConflicts();
    if (afterRemoteChangeCb) {
      await afterRemoteChangeCb();
    }
    scheduleAutoSync(true);
  }

  async function discardConflict(conflictId: string) {
    await api.discardConflict(conflictId);
    await refreshStatusAndConflicts();
  }

  async function resetSyncBaseline() {
    pauseAutoSync();
    let succeeded = false;
    try {
      await api.resetSyncBaseline();
      succeeded = true;
      clearScheduledSync();
      pendingPlan.value = null;
      showPreviewModal.value = false;
      lastSyncedAt.value = null;
      lastError.value = null;
      await refreshStatusAndConflicts();
    } finally {
      if (succeeded) {
        if (autoSyncPauseDepth.value > 0) {
          autoSyncPauseDepth.value -= 1;
        }
        clearScheduledSync();
      } else {
        resumeAutoSync();
      }
    }
  }

  async function pruneRemoteBlobs(graceHours?: number): Promise<PruneRemoteBlobsReport> {
    return api.pruneRemoteBlobs(graceHours);
  }

  async function getRemoteStorageUsage(graceHours?: number): Promise<RemoteStorageUsage> {
    return api.getRemoteStorageUsage(graceHours);
  }

  async function clearRemoteSyncData(): Promise<ClearRemoteSyncResult> {
    const result = await api.clearRemoteSyncData();
    clearScheduledSync();
    pendingPlan.value = null;
    showPreviewModal.value = false;
    lastSyncedAt.value = null;
    lastError.value = null;
    const [cfg, st, cf] = await Promise.all([
      api.getSyncConfig(),
      api.getSyncStatus(),
      api.listConflicts(),
    ]);
    config.value = cfg;
    status.value = st;
    conflicts.value = cf;
    return result;
  }

  function pauseAutoSync() {
    autoSyncPauseDepth.value += 1;
    if (debounceTimer !== null) {
      window.clearTimeout(debounceTimer);
      debounceTimer = null;
    }
  }

  function resumeAutoSync() {
    if (autoSyncPauseDepth.value <= 0) return;
    autoSyncPauseDepth.value -= 1;
    if (
      autoSyncPauseDepth.value === 0 &&
      !hasPendingPull.value &&
      dirtySinceLastSync.value &&
      config.value?.enabled &&
      config.value?.autoSync &&
      config.value?.hasPassword
    ) {
      scheduleAutoSync(false);
    }
  }

  function clearScheduledSync() {
    if (debounceTimer !== null) {
      window.clearTimeout(debounceTimer);
      debounceTimer = null;
    }
    if (manualCooldownTimer !== null) {
      window.clearTimeout(manualCooldownTimer);
      manualCooldownTimer = null;
    }
    manualCooldownActive.value = false;
  }

  return {
    config,
    status,
    conflicts,
    syncing,
    lastReport,
    lastError,
    lastSyncedAt,
    pendingPlan,
    showPreviewModal,
    hasPendingPull,
    pendingPullCount,
    dirtySinceLastSync,
    manualCooldownActive,
    autoSyncPaused,
    hasSavedTarget,
    isConfigured,
    conflictCount,
    uiState,
    setBeforeSyncFlushCallback,
    setAfterRemoteChangeCallback,
    init,
    refreshStatusAndConflicts,
    saveConfig,
    testConnection,
    notifyLocalChange,
    scheduleAutoSync,
    triggerSync,
    openPendingPreview,
    loadPendingItemDetail,
    commitPendingPlan,
    refreshPendingPlanAfterStale,
    exportPendingPlanZip,
    cancelPendingPlan,
    syncBeforeLeave,
    resolveConflict,
    discardConflict,
    resetSyncBaseline,
    pruneRemoteBlobs,
    getRemoteStorageUsage,
    clearRemoteSyncData,
    pauseAutoSync,
    resumeAutoSync,
    clearScheduledSync,
  };
});

function formatErr(err: unknown): string {
  return formatErrorMessage(err);
}
