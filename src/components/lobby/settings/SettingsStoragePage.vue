<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { FolderOpen, Trash2 } from "@lucide/vue";
import { api, isTauriRuntime, type AppInfo } from "@/api/tauri";
import { useWorkspaceStore } from "@/stores/workspace";
import type { LogInfo } from "@/types/models";
import { formatErrorMessage } from "@/utils/error";

const props = defineProps<{
  appInfo: AppInfo | null;
}>();

const ws = useWorkspaceStore();

const logInfo = ref<LogInfo | null>(null);
const clearingLogs = ref(false);

const isMobilePlatform = computed(
  () => props.appInfo?.platform === "android" || props.appInfo?.platform === "ios",
);

function formatLogSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

async function refreshLogInfo() {
  if (!isTauriRuntime()) return;
  try {
    logInfo.value = await api.getLogInfo();
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function handleOpenFolder() {
  if (!isTauriRuntime()) return;
  try {
    await api.openWorkspaceFolder();
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function handleOpenLogsFolder() {
  if (!isTauriRuntime()) return;
  try {
    await api.openLogsFolder();
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function handleClearLogs() {
  if (!isTauriRuntime() || clearingLogs.value) return;
  clearingLogs.value = true;
  try {
    logInfo.value = await api.clearLogs();
    ws.showToast("运行日志已清空");
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  } finally {
    clearingLogs.value = false;
  }
}

onMounted(() => {
  void refreshLogInfo();
});
</script>

<template>
  <section class="card">
    <div class="card-title">本地工作区目录</div>
    <div class="card-sub">所有稿件、设定、大纲、笔记与本地快照均以开放文件形式保存在本机目录。</div>
    <div class="path-row">
      <code class="path-box">{{ props.appInfo?.workspacePath || "本地工作区目录" }}</code>
      <button v-if="!isMobilePlatform" class="btn-outline" @click="handleOpenFolder">
        <FolderOpen :size="14" />
        <span>打开文件夹</span>
      </button>
    </div>
  </section>

  <section class="card">
    <div class="card-head-row">
      <div>
        <div class="card-title">运行日志</div>
        <div class="card-sub">
          自动记录运行报错与异常，单文件上限 1 MB、最多轮转保留 4 份（总上限 4 MB），高频重复报错会自动合并，防止占用过大空间。
        </div>
      </div>
    </div>
    <div class="path-row">
      <code class="path-box">{{ logInfo?.dirPath || "本地日志目录" }}</code>
      <button v-if="!isMobilePlatform" class="btn-outline" @click="handleOpenLogsFolder">
        <FolderOpen :size="14" />
        <span>打开日志目录</span>
      </button>
    </div>
    <div class="log-meta-row">
      <span class="log-size-text">
        当前占用：{{ formatLogSize(logInfo?.totalBytes ?? 0) }} / 上限
        {{ formatLogSize(logInfo?.maxTotalBytes ?? 4 * 1024 * 1024) }}
        （{{ logInfo?.fileCount ?? 0 }} 个文件）
      </span>
      <button
        class="btn-ghost small"
        :disabled="clearingLogs || (logInfo?.totalBytes ?? 0) === 0"
        @click="handleClearLogs"
      >
        <Trash2 :size="13" />
        <span>{{ clearingLogs ? "清空中…" : "清空日志" }}</span>
      </button>
    </div>
  </section>
</template>

<style scoped src="./settingsShared.css"></style>
<style scoped>
.path-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}

.path-box {
  flex: 1;
  min-width: 0;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
  font-family: var(--font-mono);
  font-size: 12px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.log-meta-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}

.log-size-text {
  font-size: 12px;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
}
</style>
