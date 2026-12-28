<script setup lang="ts">
import { computed } from "vue";
import { AlertTriangle, Cloud, CloudDownload, CloudOff, RefreshCw } from "@lucide/vue";
import { useSyncStore } from "@/stores/sync";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";

const emit = defineEmits<{
  (e: "clickSync"): void;
  (e: "openSyncSettings"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const sync = useSyncStore();

const syncTimePrefix = computed(() => {
  if (!sync.lastSyncedAt) return "";
  const t = new Date(sync.lastSyncedAt).toLocaleTimeString("zh-CN", { hour12: false });
  return `(${t}) `;
});

const syncStatusText = computed(() => {
  switch (sync.uiState) {
    case "syncing":
      return "同步中…";
    case "pending_pull":
      return `${sync.pendingPullCount} 项云端更新待确认`;
    case "synced":
      return `${syncTimePrefix.value}已同步`;
    case "conflict":
      return `${sync.conflictCount} 处冲突待合并`;
    case "backoff":
      return "限流退避中";
    case "offline":
      return "离线待同步";
    case "error":
      return "同步异常";
    case "idle":
      return "待同步";
    default:
      return "未配置云同步";
  }
});

const syncTooltip = computed(() => {
  if (sync.uiState === "pending_pull") {
    return "检测到云端更新待确认，点击预览变更差异后再决定是否写入本机";
  }
  if (sync.lastError) return `WebDAV 提示：${sync.lastError}（点击打开同步设置）`;
  if (sync.uiState === "conflict") return "存在双端离线编辑冲突，点击打开左右 Diff 合并视图";
  if (sync.isConfigured) return "点击立即触发增量同步（前往「我的」修改 WebDAV 配置）";
  return "点击配置全自动增量 WebDAV 云同步";
});

const saveStateText = computed(() => {
  if (ws.saveState === "saving") return "存盘中…";
  if (ws.saveState === "dirty") return "编辑中";
  return "已保存";
});
</script>

<template>
  <footer class="global-statusbar">
    <div class="status-left">
      <button
        class="status-sync-btn"
        :class="`state-${sync.uiState}`"
        :title="syncTooltip"
        @click="emit('clickSync')"
      >
        <RefreshCw v-if="sync.uiState === 'syncing'" :size="13" class="spin" />
        <CloudDownload v-else-if="sync.uiState === 'pending_pull'" :size="13" />
        <AlertTriangle v-else-if="sync.uiState === 'conflict'" :size="13" />
        <CloudOff
          v-else-if="
            sync.uiState === 'offline' || sync.uiState === 'backoff' || sync.uiState === 'error'
          "
          :size="13"
        />
        <Cloud v-else :size="13" />
        <span>{{ syncStatusText }}</span>
      </button>
    </div>

    <div class="status-right">
      <template v-if="ui.surface === 'lobby'">
        <span>共 {{ ws.workspace?.books.length ?? 0 }} 本书</span>
        <span class="dot">·</span>
        <span>总计 {{ ws.totalWorkspaceWords.toLocaleString() }} 字</span>
        <span class="dot">·</span>
        <span>{{ saveStateText }}</span>
      </template>
      <template v-else>
        <span v-if="ws.currentChapter">
          本章 {{ ws.currentChapterWords.toLocaleString() }} 字
        </span>
        <span v-if="ws.currentChapter" class="dot">·</span>
        <span>全书 {{ ws.totalBookWords.toLocaleString() }} 字</span>
        <span class="dot">·</span>
        <span>{{ saveStateText }}</span>
      </template>
    </div>
  </footer>
</template>

<style scoped>
.global-statusbar {
  height: var(--statusbar-height);
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 12px;
  background: var(--bg-chrome);
  border-top: 1px solid var(--border-subtle);
  font-size: 12px;
  color: var(--text-secondary);
  user-select: none;
}

.status-left,
.status-right {
  display: flex;
  align-items: center;
  gap: 6px;
}

.status-sync-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 2px 7px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  color: var(--text-secondary);
  transition: background var(--transition-fast), color var(--transition-fast);
}

.status-sync-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.status-sync-btn.state-synced {
  color: var(--status-ok);
}

.status-sync-btn.state-syncing {
  color: var(--accent);
}

.status-sync-btn.state-pending_pull {
  color: var(--accent);
  background: var(--accent-soft);
  font-weight: 500;
}

.status-sync-btn.state-conflict,
.status-sync-btn.state-error {
  color: var(--status-danger);
  font-weight: 500;
}

.status-sync-btn.state-backoff,
.status-sync-btn.state-offline {
  color: var(--status-warn);
}

.dot {
  color: var(--text-muted);
}

.spin {
  animation: spin 1s linear infinite;
}

@keyframes spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}
</style>
