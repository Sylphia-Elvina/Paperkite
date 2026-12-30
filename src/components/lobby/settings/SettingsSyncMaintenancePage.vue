<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { AlertCircle, HardDrive, RefreshCw, RotateCcw, Trash2 } from "@lucide/vue";
import { useDialogStore } from "@/stores/dialog";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import type { RemoteStorageUsage } from "@/types/models";
import { formatErrorMessage } from "@/utils/error";

const emit = defineEmits<{
  (e: "busy-change", busy: boolean): void;
}>();

const sync = useSyncStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const operationLock = useOperationLockStore();

const checkingUsage = ref(false);
const storageUsage = ref<RemoteStorageUsage | null>(null);
const usageStale = ref(false);
const actionError = ref<string | null>(null);
const errorBannerRef = ref<HTMLElement | null>(null);

const savedRemoteBasePath = computed(() => sync.config?.remoteBasePath?.trim() || "");

const isBusy = computed(() => checkingUsage.value || operationLock.isLocked || sync.syncing);

let activePauseCount = 0;
let confirming = false;
let isUnmounted = false;

function acquireAutoSyncPause(): () => void {
  let released = false;
  activePauseCount += 1;
  sync.pauseAutoSync();
  return () => {
    if (released) return;
    released = true;
    if (activePauseCount <= 0) return;
    activePauseCount -= 1;
    sync.resumeAutoSync();
  };
}

watch(
  isBusy,
  (busy) => {
    emit("busy-change", busy);
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  isUnmounted = true;
  while (activePauseCount > 0) {
    activePauseCount -= 1;
    sync.resumeAutoSync();
  }
  emit("busy-change", false);
});

function setActionError(err: unknown) {
  actionError.value = formatErrorMessage(err);
  void nextTick(() => {
    errorBannerRef.value?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  });
}

function formatByteSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

async function handleQueryRemoteUsage() {
  if (isBusy.value || confirming || !sync.hasSavedTarget) return;
  checkingUsage.value = true;
  actionError.value = null;
  const releasePause = acquireAutoSyncPause();
  try {
    const usage = await sync.getRemoteStorageUsage(24);
    if (isUnmounted) return;
    storageUsage.value = usage;
    usageStale.value = false;
  } catch (err) {
    if (isUnmounted) return;
    if (storageUsage.value) {
      usageStale.value = true;
    }
    setActionError(err);
  } finally {
    releasePause();
    checkingUsage.value = false;
  }
}

async function handlePruneRemoteBlobs() {
  if (isBusy.value || confirming || !sync.hasSavedTarget) return;
  confirming = true;
  const releasePause = acquireAutoSyncPause();
  try {
    const ok = await dialog.confirm({
      title: "清理云端历史对象",
      message:
        "仅清理云端超过 24 小时且未被当前同步清单引用的冗余历史对象，以及超过保留期的过期删除记录，以释放网盘空间。正在使用的稿件与 24 小时内的新对象不会被删除。确认开始清理吗？",
      confirmText: "开始清理",
    });
    if (!ok || isUnmounted) return;
    if (sync.syncing || operationLock.isLocked) {
      ws.showToast("当前正在执行同步或关键操作，请稍后再试");
      return;
    }

    actionError.value = null;
    await operationLock.runLocked(
      {
        title: "正在清理云端历史对象",
        detail: "正在检查并清理冗余历史对象，请稍候…",
      },
      async () => {
        try {
          const report = await sync.pruneRemoteBlobs(24);
          storageUsage.value = null;
          usageStale.value = false;
          const tombstoneCount = report.prunedTombstones ?? 0;
          const tombstoneText = tombstoneCount > 0 ? `、${tombstoneCount} 条过期删除记录` : "";
          if (report.deleted > 0) {
            const sizeText =
              report.freedBytes > 0 ? `，释放约 ${formatByteSize(report.freedBytes)}` : "";
            const failText = report.failed > 0 ? `（${report.failed} 个删除失败）` : "";
            ws.showToast(
              `已清理 ${report.deleted} 个云端历史对象${tombstoneText}${sizeText}${failText}`,
            );
          } else if (tombstoneCount > 0) {
            const failText = report.failed > 0 ? `（${report.failed} 项删除失败）` : "";
            ws.showToast(`已清理 ${tombstoneCount} 条过期删除记录${failText}`);
          } else if (report.skippedRecent > 0 || report.skippedUnknownTime > 0) {
            ws.showToast("暂无超过安全宽限期的冗余历史对象可清理");
          } else {
            ws.showToast("云端存储干净，暂无未引用的历史对象");
          }
        } catch (err) {
          setActionError(err);
        }
      },
    );
  } finally {
    releasePause();
    confirming = false;
  }
}

async function handleResetBaseline() {
  if (isBusy.value || confirming) return;
  confirming = true;
  const releasePause = acquireAutoSyncPause();
  try {
    const ok = await dialog.confirm({
      title: "重置本地同步基线",
      message:
        "作用说明：\n• 仅清除本机保存的上次同步对照记录（sync-state.json 与 sync-bases/），绝不删除任何本地稿件，也不改动云端文件。\n• 下次同步会重新比对本机与云端全部文件：仅本机有的会自动补传云端，仅云端有的会拉回本机（开启预览确认时会先弹窗），两边都有且内容不同的文档会保持本地不动并将云端版本保存为冲突副本供二选一。\n• 适用于云端清单丢失触发防误删保护，或希望安全重新对齐双端数据时使用。\n\n确认重置本地同步基线吗？",
      confirmText: "确认重置",
      danger: true,
    });
    if (!ok || isUnmounted) return;
    if (sync.syncing || operationLock.isLocked) {
      ws.showToast("当前正在执行同步或关键操作，请稍后再试");
      return;
    }

    actionError.value = null;
    await operationLock.runLocked(
      {
        title: "正在重置本地同步基线",
        detail: "正在清理本地同步对照记录…",
      },
      async () => {
        try {
          await sync.resetSyncBaseline();
          ws.showToast("已重置本地同步基线");
        } catch (err) {
          setActionError(err);
        }
      },
    );
  } finally {
    releasePause();
    confirming = false;
  }
}

async function handleClearRemoteSyncData() {
  if (isBusy.value || confirming || !sync.hasSavedTarget) return;
  const targetDir = savedRemoteBasePath.value;
  const savedEndpoint = (sync.config?.endpoint?.trim() || "").replace(/\/+$/, "");
  if (!targetDir) {
    setActionError("请先保存非空的云端同步目录后再执行清空");
    return;
  }
  confirming = true;
  const releasePause = acquireAutoSyncPause();
  try {
    const ok = await dialog.confirm({
      title: "清空云端全部同步数据",
      message: `将永久清空云端目录「${targetDir}」（${savedEndpoint}/${targetDir}/）下的全部文件与子目录（仅保留空的同步根目录壳子），同时重置本机同步基线并自动关闭同步开关。本地所有作品与稿件完整保留；其他已连接设备下次同步将触发保护提示，不会误删本地书库。此操作不可撤销，确认继续吗？`,
      confirmText: "确认清空云端",
      danger: true,
    });
    if (!ok || isUnmounted) return;
    if (sync.syncing || operationLock.isLocked) {
      ws.showToast("当前正在执行同步或关键操作，请稍后再试");
      return;
    }

    actionError.value = null;
    await operationLock.runLocked(
      {
        title: "正在清空云端同步数据",
        detail: "正在清空云端目录内容并重置本机同步基线，请勿关闭应用…",
      },
      async () => {
        try {
          const res = await sync.clearRemoteSyncData();
          storageUsage.value = null;
          usageStale.value = false;
          ws.showToast(`已清空云端目录「${res.remotePath}」内全部数据，并已重置本机基线、关闭云同步`);
        } catch (err) {
          setActionError(err);
        }
      },
    );
  } finally {
    releasePause();
    confirming = false;
  }
}

onMounted(async () => {
  if (!sync.config) {
    await sync.init();
  }
});
</script>

<template>
  <div v-if="actionError" ref="errorBannerRef" class="result-banner err">
    <AlertCircle :size="14" class="banner-icon" />
    <span>{{ actionError }}</span>
  </div>

  <!-- Query Remote Storage Usage -->
  <section class="card">
    <div class="action-row">
      <div class="action-info">
        <div class="card-title">查询云端占用</div>
        <div class="card-sub">
          仅发送 2 次只读请求，统计云端总占用、当前有效占用、历史旧对象体积及超过 24 小时可清理空间。
        </div>
      </div>
      <button
        type="button"
        class="btn-outline"
        :disabled="isBusy || !sync.hasSavedTarget"
        @click="handleQueryRemoteUsage"
      >
        <RefreshCw v-if="checkingUsage" :size="13" class="spin" />
        <HardDrive v-else :size="13" />
        <span>{{ checkingUsage ? "查询中…" : storageUsage ? "重新查询" : "查询云端占用" }}</span>
      </button>
    </div>

    <div v-if="storageUsage" class="usage-panel">
      <div v-if="usageStale" class="usage-note stale">
        重新查询失败，以下为上次查询结果，可能已过期。
      </div>
      <div v-if="!storageUsage.manifestExists" class="usage-note">
        云端尚未生成同步清单（尚未同步或已清空）。
      </div>
      <div class="usage-grid">
        <div class="usage-cell">
          <span class="usage-label">云端总占用</span>
          <strong class="usage-value">{{ formatByteSize(storageUsage.totalBytes) }}</strong>
          <span class="usage-sub">
            {{ storageUsage.totalObjects }} 个对象{{
              storageUsage.manifestExists ? ` · 清单 ${formatByteSize(storageUsage.manifestBytes)}` : ""
            }}
          </span>
        </div>
        <div class="usage-cell">
          <span class="usage-label">当前有效占用</span>
          <strong class="usage-value">{{ formatByteSize(storageUsage.activeBytes) }}</strong>
          <span class="usage-sub">{{ storageUsage.activeObjects }} 个活跃对象</span>
        </div>
        <div class="usage-cell">
          <span class="usage-label">历史旧对象</span>
          <strong class="usage-value">{{ formatByteSize(storageUsage.staleBytes) }}</strong>
          <span class="usage-sub">
            {{ storageUsage.staleObjects }} 个对象 · 超 {{ storageUsage.graceHours }}h 可清理
            {{ formatByteSize(storageUsage.prunableBytes) }}（{{ storageUsage.prunableObjects }} 个）
          </span>
        </div>
      </div>
    </div>
  </section>

  <!-- Prune Remote Blobs -->
  <section class="card">
    <div class="action-row">
      <div class="action-info">
        <div class="card-title">清理历史对象</div>
        <div class="card-sub">
          仅清理云端超过 24 小时且不再被引用的旧版本历史文件及过期删除记录，不影响当前全部稿件与同步清单，用于释放网盘空间。
        </div>
      </div>
      <button
        type="button"
        class="btn-outline"
        :disabled="isBusy || !sync.hasSavedTarget"
        @click="handlePruneRemoteBlobs"
      >
        <Trash2 :size="13" />
        <span>清理历史对象</span>
      </button>
    </div>
  </section>

  <!-- Reset Local Baseline -->
  <section class="card">
    <div class="action-row">
      <div class="action-info">
        <div class="card-title">重置同步基线</div>
        <div class="card-sub list-sub">
          <div>· 仅清除本机上次同步对照记录（sync-state.json 与 sync-bases/），绝不删除本地稿件，也不改动云端文件。</div>
          <div>· 下次同步会重新比对双端全部文件：补齐各自独有内容，双端内容不同的文档会保持本地不动并生成云端冲突副本供二选一。</div>
          <div>· 适用于云端清单缺失触发防误删保护，或希望安全重新对齐双端数据时使用。</div>
        </div>
      </div>
      <button
        type="button"
        class="btn-outline"
        :disabled="isBusy"
        @click="handleResetBaseline"
      >
        <RotateCcw :size="13" />
        <span>重置同步基线</span>
      </button>
    </div>
  </section>

  <!-- Clear All Remote Sync Data -->
  <section class="card danger-card">
    <div class="action-row">
      <div class="action-info">
        <div class="card-title danger-title">清空云端全部同步数据</div>
        <div class="card-sub">
          清空云端同步目录内的全部文件与子目录，仅保留空的云端同步根目录壳子（当前已保存目录：{{
            savedRemoteBasePath || "未配置"
          }}），完成后自动重置本机同步基线并关闭云同步开关，本地全部作品与稿件不受影响。
        </div>
      </div>
      <button
        type="button"
        class="danger-btn"
        :disabled="isBusy || !sync.hasSavedTarget"
        @click="handleClearRemoteSyncData"
      >
        <Trash2 :size="13" />
        <span>清空云端数据</span>
      </button>
    </div>
  </section>
</template>

<style scoped src="./settingsShared.css"></style>
<style scoped>
.action-row {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 14px;
  flex-wrap: wrap;
}

.action-info {
  flex: 1;
  min-width: 220px;
}

.list-sub {
  display: flex;
  flex-direction: column;
  gap: 3px;
  line-height: 1.55;
}

.usage-panel {
  padding: 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.usage-note {
  font-size: 12px;
  color: var(--text-secondary);
}

.usage-note.stale {
  color: var(--status-warn);
}

.usage-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
}

.usage-cell {
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.usage-label {
  font-size: 11.5px;
  color: var(--text-muted);
}

.usage-value {
  font-size: 15px;
  font-weight: 700;
  color: var(--text-primary);
  font-variant-numeric: tabular-nums;
}

.usage-sub {
  font-size: 11.5px;
  color: var(--text-secondary);
  line-height: 1.4;
}

.danger-card {
  border-color: rgba(220, 38, 38, 0.28);
}

.danger-title {
  color: var(--status-danger);
}

.danger-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 7px 13px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  font-weight: 500;
  background: var(--status-danger);
  color: #ffffff;
  flex-shrink: 0;
}

.danger-btn:active:not(:disabled) {
  opacity: 0.92;
}

@media (hover: hover) and (pointer: fine) {
  .danger-btn:hover:not(:disabled) {
    opacity: 0.92;
  }
}

.danger-btn:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

@media (max-width: 640px) {
  .usage-grid {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
