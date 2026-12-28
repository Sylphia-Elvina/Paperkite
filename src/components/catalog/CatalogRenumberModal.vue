<script setup lang="ts">
import { X } from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";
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
  <Teleport to="body">
    <AppModalShell
      class="renumber-mask"
      aria-label="批量重编号预览"
      :close-disabled="applying"
      @close="emit('close')"
    >
      <div class="renumber-dialog" @click.stop>
        <div class="renumber-head">
          <h3>确认按当前顺序一键重编号</h3>
          <button class="renumber-close" title="关闭" @click="emit('close')">
            <X :size="15" />
          </button>
        </div>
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
        <div class="renumber-foot">
          <button class="rn-btn-ghost" @click="emit('close')">取消</button>
          <button class="rn-btn-primary" :disabled="applying" @click="emit('confirm')">
            {{ applying ? "重编号中…" : "确认重编号" }}
          </button>
        </div>
      </div>
    </AppModalShell>
  </Teleport>
</template>

<style scoped>
.renumber-mask {
  position: fixed;
  inset: 0;
  z-index: 230;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
  background: rgba(15, 23, 42, 0.36);
  backdrop-filter: blur(2px);
}

.renumber-dialog {
  width: min(500px, 100%);
  max-height: 75vh;
  display: flex;
  flex-direction: column;
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  overflow: hidden;
}

.renumber-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 13px 16px;
  border-bottom: 1px solid var(--border-subtle);
}

.renumber-head h3 {
  margin: 0;
  font-size: 14.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.renumber-close {
  width: 26px;
  height: 26px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.renumber-close:hover {
  background: var(--bg-hover);
}

.renumber-sub {
  padding: 10px 16px 6px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.renumber-list {
  flex: 1;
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

.renumber-foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding: 12px 16px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
}

.rn-btn-ghost {
  padding: 6px 14px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  color: var(--text-secondary);
}

.rn-btn-ghost:hover {
  background: var(--bg-hover);
}

.rn-btn-primary {
  padding: 6px 16px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 12.5px;
  font-weight: 500;
}

.rn-btn-primary:hover:not(:disabled) {
  background: var(--accent-hover);
}

.rn-btn-primary:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
</style>
