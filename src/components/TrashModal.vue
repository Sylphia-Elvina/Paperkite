<script setup lang="ts">
import { onMounted } from "vue";
import { RotateCcw, Trash2, X } from "@lucide/vue";
import { useDialogStore } from "@/stores/dialog";
import { useWorkspaceStore } from "@/stores/workspace";
import type { TrashItemKind } from "@/types/models";

const emit = defineEmits<{
  (e: "close"): void;
}>();

const ws = useWorkspaceStore();
const dialog = useDialogStore();

const KIND_LABEL: Record<TrashItemKind, string> = {
  book: "作品",
  chapter: "章节",
  entity: "设定",
  note: "笔记",
};

function formatTime(iso: string): string {
  return new Date(iso).toLocaleString("zh-CN", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

async function handleEmpty() {
  if (ws.trashItems.length === 0) return;
  const ok = await dialog.confirm({
    title: "清空回收站",
    message: "确定彻底清空回收站吗？此操作无法撤销。",
    confirmText: "彻底清空",
    danger: true,
  });
  if (!ok) return;
  await ws.emptyTrash();
}

async function handlePurge(id: string, title: string) {
  const ok = await dialog.confirm({
    title: "彻底删除",
    message: `确定彻底删除「${title}」吗？此操作无法撤销。`,
    confirmText: "彻底删除",
    danger: true,
  });
  if (!ok) return;
  await ws.purgeTrashItem(id);
}

onMounted(() => {
  void ws.refreshTrash();
});
</script>

<template>
  <div class="modal-mask" v-backdrop-close="() => emit('close')">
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
            @click="handleEmpty"
          >
            清空回收站
          </button>
          <button class="close-btn" @click="emit('close')">
            <X :size="16" />
          </button>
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
            </div>
          </div>

          <div class="trash-actions">
            <button class="restore-btn" @click="ws.restoreTrashItem(item.id)">
              <RotateCcw :size="13" />
              <span>还原</span>
            </button>
            <button class="purge-btn" @click="handlePurge(item.id, item.title)">
              彻底删除
            </button>
          </div>
        </div>
      </div>
    </div>
  </div>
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
  .modal-backdrop {
    padding: 0;
  }

  .modal-card {
    width: 100%;
    height: 100%;
    max-height: 100%;
    border-radius: 0;
    border: none;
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
