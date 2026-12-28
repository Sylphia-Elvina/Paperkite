<script setup lang="ts">
import { computed, ref, type Component } from "vue";
import { ArrowDown, ArrowUp, GripVertical, RotateCcw, SlidersHorizontal, X } from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";
import { useListDragReorder } from "@/composables/useListDragReorder";
import { useUiStore, type QuickToolId } from "@/stores/ui";

export interface QuickToolMeta {
  id: QuickToolId;
  label: string;
  icon: Component;
}

const props = defineProps<{
  tools: QuickToolMeta[];
}>();

const emit = defineEmits<{
  (e: "close"): void;
}>();

const ui = useUiStore();
const bodyRef = ref<HTMLElement | null>(null);

const availableIds = computed(() => props.tools.map((t) => t.id));

const orderedTools = computed(() => {
  const byId = new Map(props.tools.map((t) => [t.id, t]));
  const result: QuickToolMeta[] = [];
  for (const id of ui.quickToolOrder) {
    const item = byId.get(id);
    if (item) result.push(item);
  }
  for (const item of props.tools) {
    if (!result.some((r) => r.id === item.id)) {
      result.push(item);
    }
  }
  return result;
});

function isVisible(id: QuickToolId): boolean {
  return !ui.hiddenQuickTools.includes(id);
}

const { dragSession, startPointerTrack, isDragging, isDropState } = useListDragReorder<QuickToolId>(
  {
    listRef: bodyRef,
    getOrderedIds: () => orderedTools.value.map((t) => t.id),
    onReorder: (ids) => ui.reorderQuickTools(ids),
  },
);
</script>

<template>
  <Teleport to="body">
    <AppModalShell
      class="dialog-mask"
      aria-label="快捷工具配置"
      @close="emit('close')"
    >
      <div class="dialog-card">
        <div class="dialog-head">
          <div class="head-left">
            <SlidersHorizontal :size="15" />
            <h3>自定义常用功能</h3>
          </div>
          <button class="icon-close" title="关闭" @click="emit('close')">
            <X :size="15" />
          </button>
        </div>

        <div ref="bodyRef" class="dialog-body">
          <div class="hint-text">勾选控制显示或隐藏，拖动条目或使用右侧按钮调整排列顺序。</div>

          <div class="tool-list">
            <div
              v-for="(tool, idx) in orderedTools"
              :key="tool.id"
              class="tool-row"
              :class="{
                dragging: isDragging(tool.id),
                'drop-before': isDropState(tool.id, 'before'),
                'drop-after': isDropState(tool.id, 'after'),
              }"
              :data-drag-item-id="tool.id"
              @pointerdown="startPointerTrack($event, tool.id, tool.label)"
            >
              <span
                class="drag-handle"
                title="拖动排序"
                @pointerdown.stop="
                  startPointerTrack($event, tool.id, tool.label, { fromHandle: true })
                "
              >
                <GripVertical :size="14" />
              </span>
              <label class="tool-check">
                <input
                  type="checkbox"
                  :checked="isVisible(tool.id)"
                  @change="ui.toggleQuickToolVisibility(tool.id)"
                />
                <component :is="tool.icon" :size="15" class="tool-icon" />
                <span class="tool-name" :class="{ muted: !isVisible(tool.id) }">
                  {{ tool.label }}
                </span>
              </label>

              <div class="tool-actions">
                <button
                  class="mini-btn"
                  :disabled="idx === 0"
                  title="上移"
                  @click="ui.moveQuickTool(tool.id, -1, availableIds)"
                >
                  <ArrowUp :size="13" />
                </button>
                <button
                  class="mini-btn"
                  :disabled="idx === orderedTools.length - 1"
                  title="下移"
                  @click="ui.moveQuickTool(tool.id, 1, availableIds)"
                >
                  <ArrowDown :size="13" />
                </button>
              </div>
            </div>
          </div>
        </div>

        <div class="dialog-foot">
          <button class="btn-reset" @click="ui.resetQuickTools()">
            <RotateCcw :size="13" />
            <span>恢复默认</span>
          </button>
          <button class="btn-primary" @click="emit('close')">完成</button>
        </div>
      </div>

      <div
        v-if="dragSession?.active"
        class="list-drag-ghost"
        :style="{ left: `${dragSession.x + 12}px`, top: `${dragSession.y + 10}px` }"
      >
        <GripVertical :size="13" />
        <span>{{ dragSession.label }}</span>
      </div>
    </AppModalShell>
  </Teleport>
</template>

<style scoped>
.dialog-mask {
  position: fixed;
  inset: 0;
  z-index: 260;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
  background: rgba(15, 23, 42, 0.42);
  backdrop-filter: blur(2px);
}

.dialog-card {
  width: min(400px, 100%);
  max-height: 78vh;
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.dialog-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 13px 16px;
  border-bottom: 1px solid var(--border-subtle);
}

.head-left {
  display: flex;
  align-items: center;
  gap: 7px;
  color: var(--text-primary);
}

.dialog-head h3 {
  margin: 0;
  font-size: 14.5px;
  font-weight: 600;
}

.icon-close {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.icon-close:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.dialog-body {
  flex: 1;
  overflow-y: auto;
  padding: 14px 16px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.hint-text {
  font-size: 12px;
  color: var(--text-muted);
}

.tool-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.tool-row {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
  user-select: none;
}

.tool-row.dragging {
  opacity: 0.42;
}

.tool-row.drop-before::before,
.tool-row.drop-after::after {
  content: "";
  position: absolute;
  left: 4px;
  right: 4px;
  height: 2px;
  border-radius: 2px;
  background: var(--accent);
  pointer-events: none;
  z-index: 5;
}

.tool-row.drop-before::before {
  top: -4px;
}

.tool-row.drop-after::after {
  bottom: -4px;
}

.drag-handle {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 18px;
  height: 22px;
  color: var(--text-muted);
  cursor: grab;
  touch-action: none;
  flex-shrink: 0;
}

.drag-handle:hover {
  color: var(--text-primary);
}

.drag-handle:active {
  cursor: grabbing;
}

.list-drag-ghost {
  position: fixed;
  z-index: 300;
  pointer-events: none;
  display: inline-flex;
  align-items: center;
  gap: 6px;
  max-width: 240px;
  padding: 6px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  border: 1px solid var(--accent);
  box-shadow: var(--shadow-popover);
  color: var(--text-primary);
  font-size: 12.5px;
  font-weight: 500;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.tool-check {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 8px;
  cursor: pointer;
}

.tool-check input {
  width: 14px;
  height: 14px;
  accent-color: var(--accent);
  flex-shrink: 0;
}

.tool-icon {
  color: var(--text-secondary);
  flex-shrink: 0;
}

.tool-name {
  font-size: 13px;
  color: var(--text-primary);
}

.tool-name.muted {
  color: var(--text-muted);
  text-decoration: line-through;
}

.tool-actions {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}

.mini-btn {
  width: 26px;
  height: 26px;
  border-radius: 5px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.mini-btn:hover:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.mini-btn:disabled {
  opacity: 0.3;
  cursor: not-allowed;
}

.dialog-foot {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 11px 16px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
}

.btn-reset {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 6px 8px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  color: var(--text-secondary);
}

.btn-reset:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.btn-primary {
  padding: 6px 16px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 13px;
  font-weight: 500;
}

.btn-primary:hover {
  background: var(--accent-hover);
}
</style>
