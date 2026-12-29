<script setup lang="ts">
import AppDialogFrame from "@/components/common/AppDialogFrame.vue";
import type { RenumberChangeItem } from "@/utils/numbering";

defineProps<{
  items: RenumberChangeItem[];
  applying: boolean;
}>();

const emit = defineEmits<{
  (e: "confirm"): void;
  (e: "close"): void;
}>();
</script>

<template>
  <AppDialogFrame
    title="确认按当前顺序一键重编号"
    size="lg"
    body-padding="none"
    :close-disabled="applying"
    @close="emit('close')"
  >
    <div class="renumber-body">
      <div class="renumber-sub">
        共将更新 {{ items.length }} 项标题的序号前缀，副标题与无编号特殊章保持不变：
      </div>
      <div class="renumber-list">
        <div v-for="item in items" :key="`${item.kind}-${item.id}`" class="renumber-row">
          <span class="rn-badge">{{ item.kind === "volume" ? "分卷" : "章节" }}</span>
          <span class="rn-old" :title="item.oldTitle">{{ item.oldTitle }}</span>
          <span class="rn-arrow">→</span>
          <span class="rn-new" :title="item.newTitle">{{ item.newTitle }}</span>
        </div>
      </div>
    </div>

    <template #footer>
      <button type="button" class="rn-btn-ghost" :disabled="applying" @click="emit('close')">
        取消
      </button>
      <button type="button" class="rn-btn-primary" :disabled="applying" @click="emit('confirm')">
        {{ applying ? "重编号中…" : "确认重编号" }}
      </button>
    </template>
  </AppDialogFrame>
</template>

<style scoped>
.renumber-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.renumber-sub {
  padding: 12px 16px 6px;
  font-size: 12.5px;
  color: var(--text-secondary);
  flex-shrink: 0;
}

.renumber-list {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 6px 16px 14px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.renumber-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-sidebar);
  font-size: 12.5px;
}

.rn-badge {
  font-size: 10.5px;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--accent-soft);
  color: var(--accent);
  flex-shrink: 0;
}

.rn-old {
  color: var(--text-muted);
  text-decoration: line-through;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 40%;
}

.rn-arrow {
  color: var(--text-muted);
  flex-shrink: 0;
}

.rn-new {
  color: var(--text-primary);
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  flex: 1;
}

.rn-btn-ghost {
  padding: 6px 14px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  color: var(--text-secondary);
}

.rn-btn-primary {
  padding: 6px 16px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 12.5px;
  font-weight: 500;
}

.rn-btn-ghost:active:not(:disabled) {
  background: var(--bg-hover);
}

.rn-btn-primary:active:not(:disabled) {
  background: var(--accent-hover);
}

.rn-btn-ghost:disabled,
.rn-btn-primary:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

@media (hover: hover) and (pointer: fine) {
  .rn-btn-ghost:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .rn-btn-primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
}
</style>
