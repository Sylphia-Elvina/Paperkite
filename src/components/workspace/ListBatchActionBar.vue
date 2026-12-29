<script setup lang="ts">
import { CheckSquare, Square, X } from "@lucide/vue";
import type { Component } from "vue";

export interface BatchActionItem {
  id: string;
  label: string;
  icon: Component;
  danger?: boolean;
  disabled?: boolean;
  onClick: () => void | Promise<void>;
}

defineProps<{
  selectedCount: number;
  allSelected: boolean;
  totalCount: number;
  actions: BatchActionItem[];
}>();

const emit = defineEmits<{
  (e: "toggle-all"): void;
  (e: "exit"): void;
}>();
</script>

<template>
  <div class="batch-bar" @click.stop>
    <div class="batch-top">
      <button
        class="batch-select-all"
        :disabled="totalCount === 0"
        @click="emit('toggle-all')"
      >
        <CheckSquare v-if="allSelected" :size="15" class="ico-accent" />
        <Square v-else :size="15" />
        <span>{{ allSelected ? "取消全选" : "全选" }}</span>
      </button>

      <span class="batch-count">已选 {{ selectedCount }} 项</span>

      <button class="batch-exit-btn" title="退出批量选择" @click="emit('exit')">
        <X :size="14" />
        <span>完成</span>
      </button>
    </div>

    <div class="batch-actions">
      <button
        v-for="act in actions"
        :key="act.id"
        class="batch-act-btn"
        :class="{ danger: act.danger }"
        :disabled="act.disabled || selectedCount === 0"
        @click="act.onClick()"
      >
        <component :is="act.icon" :size="14" />
        <span>{{ act.label }}</span>
      </button>
    </div>
  </div>
</template>

<style scoped>
.batch-bar {
  flex-shrink: 0;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-elevated);
  padding: 8px 10px;
  display: flex;
  flex-direction: column;
  gap: 8px;
  box-shadow: 0 -4px 14px rgba(15, 23, 42, 0.06);
}

.batch-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.batch-select-all,
.batch-exit-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 4px 8px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  color: var(--text-primary);
}

@media (hover: hover) and (pointer: fine) {
  .batch-select-all:hover:not(:disabled),
  .batch-exit-btn:hover {
    background: var(--bg-hover);
  }
}

.batch-select-all:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.ico-accent {
  color: var(--accent);
}

.batch-count {
  font-size: 12px;
  font-weight: 500;
  color: var(--text-secondary);
}

.batch-exit-btn {
  color: var(--accent);
  font-weight: 500;
}

.batch-actions {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
}

.batch-act-btn {
  flex: 1 1 0;
  min-width: 72px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 12px;
  font-weight: 500;
  white-space: nowrap;
}

@media (hover: hover) and (pointer: fine) {
  .batch-act-btn:hover:not(:disabled) {
    background: var(--bg-hover);
    border-color: var(--border-strong);
  }
}

.batch-act-btn.danger {
  color: var(--status-danger);
}

@media (hover: hover) and (pointer: fine) {
  .batch-act-btn.danger:hover:not(:disabled) {
    background: rgba(220, 38, 38, 0.08);
    border-color: rgba(220, 38, 38, 0.35);
  }
}

.batch-act-btn:disabled {
  opacity: 0.42;
  cursor: not-allowed;
}

@media (max-width: 767px) {
  .batch-bar {
    padding: 10px 12px;
  }

  .batch-act-btn {
    padding: 9px 10px;
    font-size: 13px;
  }
}
</style>
