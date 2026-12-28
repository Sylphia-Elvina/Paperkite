<script setup lang="ts">
import { computed, ref } from "vue";
import { ArrowDown, ArrowUp, GripVertical, Tag, Trash2, X } from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";
import { useListDragReorder } from "@/composables/useListDragReorder";
import { useDialogStore } from "@/stores/dialog";
import { useWorkspaceStore } from "@/stores/workspace";
import { computeOrderedTags } from "@/utils/tags";

const props = defineProps<{
  kind: "entity" | "note";
}>();

const emit = defineEmits<{
  (e: "close"): void;
  (e: "tag-deleted", tag: string): void;
}>();

const ws = useWorkspaceStore();
const dialog = useDialogStore();
const bodyRef = ref<HTMLElement | null>(null);

const titleLabel = computed(() =>
  props.kind === "entity" ? "设定标签管理" : "笔记标签管理",
);

const orderedTags = computed(() => {
  const items = props.kind === "entity" ? ws.entities : ws.bookNotes;
  const savedOrder =
    props.kind === "entity"
      ? ws.currentBook?.entityTagOrder ?? []
      : ws.currentBook?.noteTagOrder ?? [];
  return computeOrderedTags(items, savedOrder);
});

const { dragSession, startPointerTrack, isDragging, isDropState } = useListDragReorder<string>({
  listRef: bodyRef,
  getOrderedIds: () => orderedTags.value.map((t) => t.name),
  onReorder: (names) => ws.saveTagOrder(props.kind, names),
});

async function moveTag(index: number, delta: -1 | 1) {
  const target = index + delta;
  if (target < 0 || target >= orderedTags.value.length) return;
  const names = orderedTags.value.map((t) => t.name);
  [names[index], names[target]] = [names[target], names[index]];
  await ws.saveTagOrder(props.kind, names);
}

async function deleteTag(tag: string, count: number) {
  const targetName = props.kind === "entity" ? "设定" : "笔记";
  const ok = await dialog.confirm({
    title: "删除标签",
    message: `确定删除标签「${tag}」吗？\n这将从 ${count} 条${targetName}中移除该标签，但不会删除${targetName}本身。`,
    confirmText: "确认删除",
    danger: true,
  });
  if (!ok) return;
  await ws.deleteTagAcrossItems(props.kind, tag);
  emit("tag-deleted", tag);
}
</script>

<template>
  <Teleport to="body">
    <AppModalShell
      class="dialog-mask"
      aria-label="标签管理"
      @close="emit('close')"
    >
      <div class="dialog-card">
        <div class="dialog-head">
          <div class="head-left">
            <Tag :size="15" />
            <h3>{{ titleLabel }}</h3>
          </div>
          <button class="icon-close" title="关闭" @click="emit('close')">
            <X :size="15" />
          </button>
        </div>

        <div ref="bodyRef" class="dialog-body">
          <div v-if="orderedTags.length === 0" class="empty-tip">
            当前暂无自定义标签。编辑或新建条目时，按行添加多个标签后即可在此排序或管理。
          </div>

          <template v-else>
            <div class="hint-text">拖动条目或使用右侧按钮调整标签排列顺序。</div>
            <div class="tag-list">
              <div
                v-for="(tag, idx) in orderedTags"
                :key="tag.name"
                class="tag-row"
                :class="{
                  dragging: isDragging(tag.name),
                  'drop-before': isDropState(tag.name, 'before'),
                  'drop-after': isDropState(tag.name, 'after'),
                }"
                :data-drag-item-id="tag.name"
                @pointerdown="startPointerTrack($event, tag.name, tag.name)"
              >
                <div class="tag-info">
                  <span
                    class="drag-handle"
                    title="拖动排序"
                    @pointerdown.stop="
                      startPointerTrack($event, tag.name, tag.name, { fromHandle: true })
                    "
                  >
                    <GripVertical :size="14" />
                  </span>
                  <span class="tag-name">{{ tag.name }}</span>
                  <span class="tag-count">{{ tag.count }} 项</span>
                </div>
                <div class="tag-actions">
                  <button
                    class="mini-btn"
                    :disabled="idx === 0"
                    title="上移"
                    @click="moveTag(idx, -1)"
                  >
                    <ArrowUp :size="13" />
                  </button>
                  <button
                    class="mini-btn"
                    :disabled="idx === orderedTags.length - 1"
                    title="下移"
                    @click="moveTag(idx, 1)"
                  >
                    <ArrowDown :size="13" />
                  </button>
                  <button
                    class="mini-btn danger"
                    title="删除标签"
                    @click="deleteTag(tag.name, tag.count)"
                  >
                    <Trash2 :size="13" />
                  </button>
                </div>
              </div>
            </div>
          </template>
        </div>

        <div class="dialog-foot">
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
  width: min(420px, 100%);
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

.empty-tip {
  padding: 18px 8px;
  font-size: 12.5px;
  line-height: 1.65;
  color: var(--text-muted);
  text-align: center;
}

.tag-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.tag-row {
  position: relative;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
  user-select: none;
}

.tag-row.dragging {
  opacity: 0.42;
}

.tag-row.drop-before::before,
.tag-row.drop-after::after {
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

.tag-row.drop-before::before {
  top: -4px;
}

.tag-row.drop-after::after {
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

.tag-info {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.tag-name {
  font-size: 13px;
  font-weight: 500;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tag-count {
  font-size: 11.5px;
  color: var(--text-muted);
  flex-shrink: 0;
}

.tag-actions {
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

.mini-btn.danger:hover:not(:disabled) {
  background: rgba(220, 38, 38, 0.1);
  color: var(--status-danger);
}

.dialog-foot {
  display: flex;
  justify-content: flex-end;
  padding: 11px 16px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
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
