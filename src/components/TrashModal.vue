<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { Clock, RotateCcw, Trash2, X } from "@lucide/vue";
import { isTauriRuntime } from "@/api/tauri";
import AppModalShell from "@/components/common/AppModalShell.vue";
import AppSelect, { type AppSelectOption } from "@/components/common/AppSelect.vue";
import { useDialogStore } from "@/stores/dialog";
import { useWorkspaceStore } from "@/stores/workspace";
import type { TrashItemKind } from "@/types/models";
import { formatShortDateTime } from "@/utils/dateFormat";

const emit = defineEmits<{
  (e: "close"): void;
}>();

const ws = useWorkspaceStore();
const dialog = useDialogStore();
const updatingRetention = ref(false);
const acting = ref(false);
const isBusy = computed(() => acting.value || updatingRetention.value);

function handleClose() {
  if (isBusy.value) return;
  emit("close");
}

defineExpose({
  isBusy: () => isBusy.value,
});

const RETENTION_OPTIONS: AppSelectOption[] = [
  { value: "7", label: "7 天" },
  { value: "15", label: "15 天" },
  { value: "30", label: "30 天" },
  { value: "90", label: "90 天" },
  { value: "0", label: "永不自动清理" },
];

const retentionValue = computed(() => String(ws.trashConfig.autoPurgeDays));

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
  const deletedMs = new Date(deletedAt).getTime();
  if (Number.isNaN(deletedMs)) return null;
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
  if (Number.isNaN(nextDays) || nextDays === prevDays) return;

  const isShortening = nextDays > 0 && (prevDays === 0 || nextDays < prevDays);
  if (isShortening) {
    const cutoffMs = Date.now() - nextDays * 86_400_000;
    const expiredCount = ws.trashItems.filter((item) => {
      const ts = new Date(item.deletedAt).getTime();
      return !Number.isNaN(ts) && ts <= cutoffMs;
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
  if (acting.value) return;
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
  if (ws.trashItems.length === 0 || acting.value) return;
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
  if (acting.value) return;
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

onMounted(() => {
  if (isTauriRuntime()) {
    void ws.refreshTrash().catch((err) => ws.setError(err));
  }
});
</script>

<template>
  <AppModalShell
    class="modal-mask"
    aria-label="回收站"
    :close-disabled="isBusy"
    @close="handleClose"
  >
    <div class="modal-card">
      <div class="modal-head">
        <div class="head-title">
          <Trash2 :size="16" />
          <span>回收站（{{ ws.trashItems.length }}）</span>
        </div>
        <div class="head-actions">
          <button
            v-if="ws.trashItems.length > 0"
            class="danger-btn"
            :disabled="isBusy"
            @click="handleEmpty"
          >
            清空回收站
          </button>
          <button class="close-btn" title="关闭" :disabled="isBusy" @click="handleClose">
            <X :size="16" />
          </button>
        </div>
      </div>

      <div class="trash-retention-bar">
        <div class="retention-left">
          <Clock :size="13" class="retention-ico" />
          <span>自动清理时长</span>
          <span class="retention-hint">
            {{
              ws.trashConfig.autoPurgeDays === 0
                ? "当前已关闭自动清理"
                : "到期条目将在启动与打开回收站时自动删除"
            }}
          </span>
        </div>
        <div class="retention-select-wrap">
          <AppSelect
            :model-value="retentionValue"
            :options="RETENTION_OPTIONS"
            :disabled="updatingRetention"
            @update:model-value="handleRetentionChange"
          />
        </div>
      </div>

      <div class="trash-body">
        <div v-if="ws.trashItems.length === 0" class="empty-tip">
          回收站干干净净，所有软删除的章节、设定、笔记和作品都会安全暂存在这里。
        </div>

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
            <button class="restore-btn" :disabled="acting" @click="handleRestore(item.id)">
              <RotateCcw :size="13" />
              <span>还原</span>
            </button>
            <button class="purge-btn" :disabled="acting" @click="handlePurge(item.id, item.title)">
              彻底删除
            </button>
          </div>
        </div>
      </div>
    </div>
  </AppModalShell>
</template>

<style scoped>
.modal-mask {
  position: fixed;
  inset: 0;
  background: rgba(15, 23, 42, 0.42);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 100;
  padding: 20px;
}

.modal-card {
  width: min(640px, 100%);
  max-height: 82vh;
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.modal-head {
  height: 50px;
  padding: 0 16px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  border-bottom: 1px solid var(--border-subtle);
}

.head-title {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 14px;
  font-weight: 600;
}

.head-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.danger-btn {
  padding: 5px 10px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  color: var(--status-danger);
}

.danger-btn:hover {
  background: rgba(220, 38, 38, 0.08);
}

.close-btn {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.close-btn:hover {
  background: var(--bg-hover);
}

.trash-retention-bar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 9px 16px;
  background: var(--bg-sidebar);
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
  flex-wrap: wrap;
}

.retention-left {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12.5px;
  color: var(--text-primary);
  flex-wrap: wrap;
}

.retention-ico {
  color: var(--text-muted);
  flex-shrink: 0;
}

.retention-hint {
  font-size: 11.5px;
  color: var(--text-muted);
}

.retention-select-wrap {
  min-width: 148px;
  flex-shrink: 0;
}

.trash-remain {
  color: var(--text-secondary);
}

.trash-body {
  flex: 1;
  overflow-y: auto;
  padding: 12px 16px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.trash-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
}

.trash-info {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.trash-top {
  display: flex;
  align-items: center;
  gap: 7px;
}

.kind-badge {
  font-size: 11px;
  padding: 1px 6px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
}

.trash-title {
  font-size: 13.5px;
  font-weight: 500;
}

.trash-meta {
  font-size: 11.5px;
  color: var(--text-muted);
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
}

.restore-btn:hover {
  background: var(--accent);
  color: #ffffff;
}

.purge-btn {
  padding: 5px 8px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  color: var(--text-muted);
}

.purge-btn:hover {
  color: var(--status-danger);
  background: rgba(220, 38, 38, 0.08);
}

.empty-tip {
  padding: 36px 16px;
  text-align: center;
  font-size: 13px;
  color: var(--text-muted);
}

@media (max-width: 767px) {
  .modal-mask {
    padding: 0;
  }

  .modal-card {
    width: 100%;
    height: 100%;
    max-height: 100%;
    border-radius: 0;
    border: none;
    padding-bottom: env(safe-area-inset-bottom);
  }

  .modal-head {
    height: auto;
    min-height: calc(50px + env(safe-area-inset-top));
    padding: env(safe-area-inset-top) 14px 0;
  }

  .trash-row {
    flex-direction: column;
    align-items: flex-start;
  }

  .trash-actions {
    width: 100%;
    justify-content: flex-end;
  }
}
</style>
