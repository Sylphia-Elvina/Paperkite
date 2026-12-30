<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  AlertCircle,
  AlertTriangle,
  ChevronRight,
  Database,
  RefreshCw,
  Server,
  SlidersHorizontal,
} from "@lucide/vue";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import { formatShortDateTime } from "@/utils/dateFormat";
import { formatErrorMessage } from "@/utils/error";

const emit = defineEmits<{
  (e: "open-conflicts"): void;
  (e: "busy-change", busy: boolean): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const sync = useSyncStore();
const operationLock = useOperationLockStore();

const syncingNow = ref(false);
const actionError = ref<string | null>(null);
const isBusy = computed(() => syncingNow.value || sync.syncing || operationLock.isLocked);

watch(
  isBusy,
  (busy) => {
    emit("busy-change", busy);
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  emit("busy-change", false);
});

const lastSyncTimeText = computed(() =>
  formatShortDateTime(sync.lastSyncedAt, { includeSeconds: true, emptyFallback: "尚未同步" }),
);

const serverSummary = computed(() => {
  const cfg = sync.config;
  if (!cfg?.endpoint?.trim() || !cfg?.remoteBasePath?.trim() || !cfg?.username?.trim()) {
    return "尚未配置服务器与账号";
  }
  let host = cfg.endpoint.trim();
  try {
    host = new URL(host).host || host;
  } catch {
    // Keep raw endpoint text
  }
  const dir = cfg.remoteBasePath.trim().replace(/^\/+|\/+$/g, "");
  const pwdTag = cfg.hasPassword ? "" : " · 未保存密码";
  return `${host} · /${dir}${pwdTag}`;
});

const policySummary = computed(() => {
  const cfg = sync.config;
  if (!cfg || !cfg.enabled) {
    return "已关闭";
  }
  const modeText = cfg.autoSync ? "自动同步" : "手动同步";
  const previewText = cfg.confirmBeforePull ? " · 拉取前预览" : "";
  return `已启用 · ${modeText}${previewText}`;
});

const canSyncNow = computed(
  () => sync.isConfigured && sync.hasSavedTarget && sync.conflictCount === 0,
);

async function handleSyncNow() {
  if (operationLock.isLocked) {
    return;
  }
  if (sync.conflictCount > 0) {
    emit("open-conflicts");
    return;
  }
  if (sync.hasPendingPull) {
    sync.openPendingPreview();
    return;
  }
  if (syncingNow.value || sync.syncing || sync.manualCooldownActive || !canSyncNow.value) {
    return;
  }
  syncingNow.value = true;
  actionError.value = null;
  try {
    const flushed = await ws.flushPendingSaves();
    if (!flushed) {
      actionError.value = "当前存在未保存成功的修改，请先重试保存后再同步";
      return;
    }
    if (operationLock.isLocked || sync.syncing) {
      return;
    }
    if (sync.conflictCount > 0) {
      emit("open-conflicts");
      return;
    }
    if (sync.hasPendingPull) {
      sync.openPendingPreview();
      return;
    }
    if (sync.manualCooldownActive || !canSyncNow.value) {
      return;
    }
    const report = await operationLock.runLocked(
      {
        title: "正在同步云端数据",
        detail: "请稍候，同步完成后即可继续操作",
        delayMs: 0,
      },
      () => sync.triggerSync(true, "manual"),
    );
    if (report) {
      ws.showToast(report.message);
    }
  } catch (err) {
    actionError.value = formatErrorMessage(err);
  } finally {
    syncingNow.value = false;
  }
}

onMounted(async () => {
  if (!sync.config) {
    await sync.init();
  }
});
</script>

<template>
  <!-- Device & Sync Status Overview Card -->
  <section class="card status-card">
    <div class="status-top">
      <div class="status-meta">
        <div class="status-device">
          当前设备：<strong>{{ sync.config?.device.deviceName ?? "本机" }}</strong>
          <span class="device-id">({{ sync.config?.device.deviceId ?? "-" }})</span>
        </div>
        <div class="status-sub">
          上次同步：{{ lastSyncTimeText }} · 云端清单版本 rev {{ sync.status?.lastRev ?? 0 }}
        </div>
      </div>

      <div class="status-actions">
        <button
          v-if="sync.hasPendingPull"
          type="button"
          class="pill-accent"
          :disabled="isBusy"
          @click="sync.openPendingPreview()"
        >
          <span>待确认 ({{ sync.pendingPullCount }})</span>
        </button>
        <button
          v-if="sync.conflictCount > 0"
          type="button"
          class="pill-danger"
          :disabled="isBusy"
          @click="emit('open-conflicts')"
        >
          <AlertTriangle :size="12" />
          <span>冲突 ({{ sync.conflictCount }})</span>
        </button>
        <button
          type="button"
          class="btn-outline"
          :disabled="
            isBusy ||
            sync.conflictCount > 0 ||
            (!sync.hasPendingPull && (sync.manualCooldownActive || !canSyncNow))
          "
          :title="
            sync.conflictCount > 0
              ? '当前存在未解决冲突，同步已暂停，请先点击冲突按钮处理'
              : undefined
          "
          @click="handleSyncNow"
        >
          <RefreshCw :size="13" :class="{ spin: syncingNow || sync.syncing }" />
          <span>
            {{
              syncingNow || sync.syncing
                ? "同步中…"
                : sync.manualCooldownActive
                  ? "请稍候…"
                  : "立即同步"
            }}
          </span>
        </button>
      </div>
    </div>

    <div v-if="sync.conflictCount > 0" class="result-banner warn">
      <AlertTriangle :size="14" class="banner-icon" />
      <span>当前存在 {{ sync.conflictCount }} 处未解决冲突，同步已暂停，请先点击冲突按钮处理</span>
    </div>

    <div v-if="actionError || sync.lastError" class="status-err">
      <AlertCircle :size="14" class="err-icon" />
      <span>{{ actionError || sync.lastError }}</span>
    </div>
  </section>

  <!-- Three Parallel Subpage Entries -->
  <section class="menu-card">
    <button
      type="button"
      class="entry-row"
      :disabled="isBusy"
      @click="ui.navigateMeSubpage('sync-server')"
    >
      <div class="entry-icon tint-blue">
        <Server :size="17" />
      </div>
      <div class="entry-main">
        <div class="entry-title">服务器与账号配置</div>
        <div class="entry-sub">{{ serverSummary }}</div>
      </div>
      <ChevronRight :size="16" class="entry-arrow" />
    </button>

    <div class="row-divider" />

    <button
      type="button"
      class="entry-row"
      :disabled="isBusy"
      @click="ui.navigateMeSubpage('sync-policy')"
    >
      <div class="entry-icon tint-indigo">
        <SlidersHorizontal :size="17" />
      </div>
      <div class="entry-main">
        <div class="entry-title">同步策略设置</div>
        <div class="entry-sub">{{ policySummary }}</div>
      </div>
      <ChevronRight :size="16" class="entry-arrow" />
    </button>

    <div class="row-divider" />

    <button
      type="button"
      class="entry-row"
      :disabled="isBusy"
      @click="ui.navigateMeSubpage('sync-maintenance')"
    >
      <div class="entry-icon tint-amber">
        <Database :size="17" />
      </div>
      <div class="entry-main">
        <div class="entry-title">同步维护与数据清理</div>
        <div class="entry-sub">查询云端占用、清理历史对象、重置基线与清空云端</div>
      </div>
      <ChevronRight :size="16" class="entry-arrow" />
    </button>
  </section>
</template>

<style scoped src="./settingsShared.css"></style>
<style scoped>
.status-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

.status-meta {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.status-device {
  font-size: 13.5px;
  color: var(--text-primary);
  word-break: break-word;
}

.device-id {
  margin-left: 4px;
  font-size: 11.5px;
  color: var(--text-muted);
  font-family: var(--font-mono);
}

.status-sub {
  font-size: 12px;
  color: var(--text-secondary);
}

.status-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.status-err {
  display: flex;
  align-items: flex-start;
  gap: 8px;
  padding: 9px 11px;
  border-radius: var(--radius-sm);
  background: rgba(220, 38, 38, 0.1);
  color: var(--status-danger);
  font-size: 12px;
  line-height: 1.5;
  word-break: break-word;
}

.err-icon {
  flex-shrink: 0;
  margin-top: 2px;
}
</style>
