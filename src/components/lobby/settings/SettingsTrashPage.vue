<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { RotateCcw } from "@lucide/vue";
import { isTauriRuntime } from "@/api/tauri";
import type { AppSelectOption } from "@/components/common/AppSelect.vue";
import AppStateNotice from "@/components/common/AppStateNotice.vue";
import SettingsSelectRow from "@/components/lobby/settings/SettingsSelectRow.vue";
import { useDialogStore } from "@/stores/dialog";
import { useWorkspaceStore } from "@/stores/workspace";
import type { TrashItemKind } from "@/types/models";
import { formatShortDateTime, safeDateTimestamp } from "@/utils/dateFormat";
import { formatErrorMessage } from "@/utils/error";

const emit = defineEmits<{
  (e: "busy-change", busy: boolean): void;
}>();

const ws = useWorkspaceStore();
const dialog = useDialogStore();

const loading = ref(false);
const loadError = ref<string | null>(null);
const updatingRetention = ref(false);
const acting = ref(false);
const isMutating = computed(() => acting.value || updatingRetention.value);
const isInteractionDisabled = computed(() => loading.value || isMutating.value);

watch(
  isMutating,
  (busy) => {
    emit("busy-change", busy);
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  emit("busy-change", false);
});

const RETENTION_OPTIONS: AppSelectOption[] = [
  { value: "7", label: "7 天" },
  { value: "15", label: "15 天" },
  { value: "30", label: "30 天" },
  { value: "90", label: "90 天" },
  { value: "0", label: "永不自动清理" },
];

const retentionValue = computed(() => String(ws.trashConfig.autoPurgeDays));
const retentionDescription = computed(() =>
  ws.trashConfig.autoPurgeDays === 0
    ? "当前已关闭自动清理，条目会永久保留在回收站"
    : "到期条目将在启动应用与打开回收站时自动删除",
);

const KIND_LABEL: Record<TrashItemKind, string> = {
  book: "作品",
  chapter: "章节",
  entity: "设定",
  note: "笔记",
};

function formatTime(iso: string): string {
  return formatShortDateTime(iso);
}

function remainingRetentionLabel(deletedAt: string): string | null {
  const days = ws.trashConfig.autoPurgeDays;
  if (!days || days <= 0) return null;
  const deletedMs = safeDateTimestamp(deletedAt);
  if (deletedMs <= 0) return null;
  const expireAt = deletedMs + days * 86_400_000;
  const remainMs = expireAt - Date.now();
  if (remainMs <= 86_400_000) {
    return "不足 1 天后清理";
  }
  return `剩余 ${Math.ceil(remainMs / 86_400_000)} 天自动清理`;
}

async function handleRetentionChange(nextRaw: string) {
  const nextDays = Number(nextRaw);
  const prevDays = ws.trashConfig.autoPurgeDays;
  if (Number.isNaN(nextDays) || nextDays === prevDays || isInteractionDisabled.value) return;

  const isShortening = nextDays > 0 && (prevDays === 0 || nextDays < prevDays);
  if (isShortening) {
    const cutoffMs = Date.now() - nextDays * 86_400_000;
    const expiredCount = ws.trashItems.filter((item) => {
      const ts = safeDateTimestamp(item.deletedAt);
      return ts > 0 && ts <= cutoffMs;
    }).length;
    if (expiredCount > 0) {
      const ok = await dialog.confirm({
        title: "缩短回收站保留时长",
        message: `将保留时长调整为 ${nextDays} 天后，回收站中已有 ${expiredCount} 条超过 ${nextDays} 天的记录将被立即彻底删除，确定继续吗？`,
        confirmText: "确认并清理",
        danger: true,
      });
      if (!ok) {
        return;
      }
    }
  }

  updatingRetention.value = true;
  try {
    await ws.updateTrashConfig(nextDays);
  } catch (err) {
    ws.setError(err);
  } finally {
    updatingRetention.value = false;
  }
}

async function handleRestore(id: string) {
  if (isInteractionDisabled.value) return;
  acting.value = true;
  try {
    await ws.restoreTrashItem(id);
  } catch (err) {
    ws.setError(err);
  } finally {
    acting.value = false;
  }
}

async function handleEmpty() {
  if (ws.trashItems.length === 0 || isInteractionDisabled.value) return;
  const ok = await dialog.confirm({
    title: "清空回收站",
    message: "确定彻底清空回收站吗？此操作无法撤销。",
    confirmText: "彻底清空",
    danger: true,
  });
  if (!ok) return;
  acting.value = true;
  try {
    await ws.emptyTrash();
  } catch (err) {
    ws.setError(err);
  } finally {
    acting.value = false;
  }
}

async function handlePurge(id: string, title: string) {
  if (isInteractionDisabled.value) return;
  const ok = await dialog.confirm({
    title: "彻底删除",
    message: `确定彻底删除「${title}」吗？此操作无法撤销。`,
    confirmText: "彻底删除",
    danger: true,
  });
  if (!ok) return;
  acting.value = true;
  try {
    await ws.purgeTrashItem(id);
  } catch (err) {
    ws.setError(err);
  } finally {
    acting.value = false;
  }
}

async function loadTrash() {
  if (!isTauriRuntime() || isInteractionDisabled.value) return;
  loading.value = true;
  loadError.value = null;
  try {
    await ws.refreshTrash();
  } catch (err) {
    loadError.value = formatErrorMessage(err);
  } finally {
    loading.value = false;
  }
}

defineExpose({
  handleEmpty,
  isBusy: () => isMutating.value,
  isInteractionDisabled: () => isInteractionDisabled.value,
});

onMounted(() => {
  void loadTrash();
});
</script>

<template>
  <section class="card">
    <SettingsSelectRow
      label="自动清理时长"
      :description="retentionDescription"
      :model-value="retentionValue"
      :options="RETENTION_OPTIONS"
      :disabled="isInteractionDisabled"
      @update:model-value="handleRetentionChange"
    />
  </section>

  <section class="card">
    <div class="card-head-row">
      <div>
        <div class="card-title">回收站条目（{{ ws.trashItems.length }}）</div>
        <div class="card-sub">软删除的书籍、章节、设定与笔记可在此一键还原或彻底清理</div>
      </div>
    </div>

    <AppStateNotice
      v-if="loadError && ws.trashItems.length > 0"
      variant="error"
      compact
      :message="`刷新回收站失败，当前显示可能并非最新：${loadError}`"
    >
      <template #action>
        <button
          type="button"
          class="retry-btn"
          :disabled="isInteractionDisabled"
          @click="loadTrash"
        >
          重新加载
        </button>
      </template>
    </AppStateNotice>

    <AppStateNotice
      v-if="loading && ws.trashItems.length === 0"
      variant="loading"
      message="正在加载回收站…"
      bordered
    />
    <AppStateNotice
      v-else-if="loadError && ws.trashItems.length === 0"
      variant="error"
      :message="`加载回收站失败：${loadError}`"
      bordered
    >
      <template #action>
        <button
          type="button"
          class="retry-btn"
          :disabled="isInteractionDisabled"
          @click="loadTrash"
        >
          重新加载
        </button>
      </template>
    </AppStateNotice>
    <AppStateNotice
      v-else-if="ws.trashItems.length === 0"
      variant="empty"
      message="回收站干干净净，所有软删除的章节、设定、笔记和作品都会安全暂存在这里。"
      bordered
    />

    <div v-else class="trash-list">
      <div v-for="item in ws.trashItems" :key="item.id" class="trash-row">
        <div class="trash-info">
          <div class="trash-top">
            <span class="kind-badge">{{ KIND_LABEL[item.kind] }}</span>
            <span class="trash-title">{{ item.title }}</span>
          </div>
          <div class="trash-meta">
            <span v-if="item.bookTitle">所属《{{ item.bookTitle }}》· </span>
            <span>删除于 {{ formatTime(item.deletedAt) }}</span>
            <span v-if="remainingRetentionLabel(item.deletedAt)" class="trash-remain">
              · {{ remainingRetentionLabel(item.deletedAt) }}
            </span>
          </div>
        </div>

        <div class="trash-actions">
          <button
            type="button"
            class="restore-btn"
            :disabled="isInteractionDisabled"
            @click="handleRestore(item.id)"
          >
            <RotateCcw :size="13" />
            <span>还原</span>
          </button>
          <button
            type="button"
            class="purge-btn"
            :disabled="isInteractionDisabled"
            @click="handlePurge(item.id, item.title)"
          >
            彻底删除
          </button>
        </div>
      </div>
    </div>
  </section>
</template>

<style scoped src="./settingsShared.css"></style>
<style scoped>
.trash-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.trash-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 11px 13px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
}

.trash-info {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 4px;
}

.trash-top {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
}

.kind-badge {
  font-size: 11px;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
  flex-shrink: 0;
}

.trash-title {
  font-size: 13.5px;
  font-weight: 500;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.trash-meta {
  font-size: 11.5px;
  color: var(--text-muted);
  line-height: 1.45;
  word-break: break-word;
}

.trash-remain {
  color: var(--text-secondary);
}

.trash-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.restore-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 5px 10px;
  border-radius: var(--radius-sm);
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 12px;
  font-weight: 500;
  white-space: nowrap;
}

.restore-btn:active:not(:disabled) {
  background: var(--accent);
  color: #ffffff;
}

.restore-btn:disabled,
.purge-btn:disabled,
.retry-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.retry-btn {
  padding: 4px 10px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  font-weight: 500;
  color: var(--status-danger);
  border: 1px solid currentColor;
  background: transparent;
  white-space: nowrap;
}

.retry-btn:active:not(:disabled) {
  background: rgba(220, 38, 38, 0.12);
}

.purge-btn {
  padding: 5px 9px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  color: var(--text-muted);
  white-space: nowrap;
}

.purge-btn:active:not(:disabled) {
  color: var(--status-danger);
  background: rgba(220, 38, 38, 0.08);
}

@media (hover: hover) and (pointer: fine) {
  .retry-btn:hover:not(:disabled) {
    background: rgba(220, 38, 38, 0.12);
  }

  .restore-btn:hover:not(:disabled) {
    background: var(--accent);
    color: #ffffff;
  }

  .purge-btn:hover:not(:disabled) {
    color: var(--status-danger);
    background: rgba(220, 38, 38, 0.08);
  }
}

@media (max-width: 767px) {
  .trash-row {
    flex-direction: column;
    align-items: stretch;
  }

  .trash-actions {
    width: 100%;
    justify-content: flex-end;
  }
}
</style>
