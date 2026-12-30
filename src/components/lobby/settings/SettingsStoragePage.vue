<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { FolderOpen, Trash2 } from "@lucide/vue";
import { api, isTauriRuntime, type AppInfo } from "@/api/tauri";
import type { AppSelectOption } from "@/components/common/AppSelect.vue";
import AppStateNotice from "@/components/common/AppStateNotice.vue";
import SettingsSelectRow from "@/components/lobby/settings/SettingsSelectRow.vue";
import { sanitizeAutoSaveDelaySecs, useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { LogInfo } from "@/types/models";
import { formatErrorMessage } from "@/utils/error";

const props = defineProps<{
  appInfo: AppInfo | null;
}>();

const emit = defineEmits<{
  (e: "busy-change", busy: boolean): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();

const AUTO_SAVE_DELAY_OPTIONS: AppSelectOption[] = [
  { value: "1", label: "1 秒", description: "停笔后最快落盘，适合极度看重防丢稿的场景" },
  { value: "2", label: "2 秒（默认）", description: "兼顾即时保存与磁盘写入频率，双端最均衡" },
  { value: "3", label: "3 秒", description: "略微减少短暂停顿时的磁盘写入次数" },
  { value: "5", label: "5 秒", description: "减少频繁落盘，切页与退出前仍会自动立即保存" },
];

const SNAPSHOT_INTERVAL_OPTIONS: AppSelectOption[] = [
  { value: "1", label: "每 1 分钟", description: "高频自动留档，每篇日常自动快照滚动保留 30 份" },
  { value: "3", label: "每 3 分钟", description: "较密自动留档，适合精修与大幅改稿阶段" },
  { value: "5", label: "每 5 分钟（默认）", description: "推荐默认间隔，兼顾可回溯粒度与存储占用" },
  { value: "10", label: "每 10 分钟", description: "适中频率自动留档" },
  { value: "15", label: "每 15 分钟", description: "较低频率自动留档" },
  { value: "30", label: "每 30 分钟", description: "长间隔自动留档，仅保留关键阶段版本" },
  { value: "0", label: "关闭日常自动快照", description: "不定时自动备份；手动留档与恢复/同步/替换/骤减前系统保护仍始终生效" },
];

const ALLOWED_SNAPSHOT_INTERVAL_MINS = new Set([0, 1, 3, 5, 10, 15, 30]);

const logInfo = ref<LogInfo | null>(null);
const clearingLogs = ref(false);
const snapshotIntervalMins = ref<number>(5);
const loadingSnapshotConfig = ref(false);
const savingSnapshotConfig = ref(false);
const snapshotConfigLoadFailed = ref(false);
const snapshotConfigError = ref<string | null>(null);

const isBusy = computed(() => clearingLogs.value || savingSnapshotConfig.value);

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

const isMobilePlatform = computed(
  () => props.appInfo?.platform === "android" || props.appInfo?.platform === "ios",
);

const autoSaveDelayValue = computed({
  get: () => String(ui.autoSaveDelaySecs),
  set: (val: string) => {
    const clean = sanitizeAutoSaveDelaySecs(val);
    if (clean === ui.autoSaveDelaySecs) return;
    ui.autoSaveDelaySecs = clean;
    ws.showToast(`已将本地停笔自动保存调整为 ${clean} 秒`);
  },
});

const autoSaveDelayDescription = computed(
  () =>
    AUTO_SAVE_DELAY_OPTIONS.find((opt) => opt.value === String(ui.autoSaveDelaySecs))
      ?.description ?? "停笔后自动写入本地文件，仅在本机生效",
);

const snapshotIntervalValue = computed(() => String(snapshotIntervalMins.value));

const snapshotIntervalDescription = computed(() => {
  if (snapshotIntervalMins.value === 0) {
    return "已关闭定时自动快照；手动留档与恢复/替换/同步/骤减前系统保护快照仍始终生效。";
  }
  return `正文、大纲、设定与笔记有变动时，距上次快照满 ${snapshotIntervalMins.value} 分钟自动留存 1 份（仅存本机，不上传云端）。`;
});

async function refreshSnapshotConfig() {
  if (!isTauriRuntime() || loadingSnapshotConfig.value) return;
  loadingSnapshotConfig.value = true;
  snapshotConfigError.value = null;
  try {
    const cfg = await api.getSnapshotConfig();
    snapshotIntervalMins.value = cfg.autoIntervalMins;
    snapshotConfigLoadFailed.value = false;
  } catch (err) {
    snapshotConfigLoadFailed.value = true;
    snapshotConfigError.value = formatErrorMessage(err);
  } finally {
    loadingSnapshotConfig.value = false;
  }
}

async function handleSnapshotIntervalChange(nextRaw: string) {
  const nextMins = Number(nextRaw);
  if (
    !Number.isInteger(nextMins) ||
    !ALLOWED_SNAPSHOT_INTERVAL_MINS.has(nextMins) ||
    (!snapshotConfigLoadFailed.value && nextMins === snapshotIntervalMins.value) ||
    loadingSnapshotConfig.value ||
    savingSnapshotConfig.value
  ) {
    return;
  }
  if (!isTauriRuntime()) {
    snapshotIntervalMins.value = nextMins;
    snapshotConfigLoadFailed.value = false;
    return;
  }
  savingSnapshotConfig.value = true;
  snapshotConfigError.value = null;
  try {
    const updated = await api.setSnapshotConfig(nextMins);
    snapshotIntervalMins.value = updated.autoIntervalMins;
    snapshotConfigLoadFailed.value = false;
    ws.showToast(
      updated.autoIntervalMins === 0
        ? "已关闭日常自动快照（手动与系统保护快照仍照常生效）"
        : `已将自动快照间隔调整为每 ${updated.autoIntervalMins} 分钟`,
    );
  } catch (err) {
    snapshotConfigError.value = formatErrorMessage(err);
  } finally {
    savingSnapshotConfig.value = false;
  }
}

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
  void refreshSnapshotConfig();
  void refreshLogInfo();
});
</script>

<template>
  <section class="card">
    <div class="card-title">自动保存与历史快照</div>
    <div class="card-sub">
      所有设置仅在当前设备生效，不影响 WebDAV 云端同步频率。系统保护快照（恢复、替换、同步、字数骤减前）始终独立留底，不受日常配额挤占。
    </div>

    <SettingsSelectRow
      v-model="autoSaveDelayValue"
      label="停笔自动保存时间"
      :description="autoSaveDelayDescription"
      :options="AUTO_SAVE_DELAY_OPTIONS"
    />

    <div class="settings-divider" />

    <SettingsSelectRow
      label="历史快照自动备份间隔"
      :description="snapshotIntervalDescription"
      :model-value="snapshotIntervalValue"
      :options="SNAPSHOT_INTERVAL_OPTIONS"
      :disabled="loadingSnapshotConfig || savingSnapshotConfig"
      @update:model-value="handleSnapshotIntervalChange"
    />

    <AppStateNotice
      v-if="snapshotConfigError"
      variant="error"
      compact
      :message="`自动快照配置读取或保存失败：${snapshotConfigError}`"
    >
      <template v-if="snapshotConfigLoadFailed" #action>
        <button
          type="button"
          class="btn-ghost small"
          :disabled="loadingSnapshotConfig"
          @click="refreshSnapshotConfig"
        >
          {{ loadingSnapshotConfig ? "重试中…" : "重试" }}
        </button>
      </template>
    </AppStateNotice>
  </section>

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
.settings-divider {
  height: 1px;
  background: var(--border-subtle);
}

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
