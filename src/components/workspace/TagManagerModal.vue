<script setup lang="ts">
import { computed, ref } from "vue";
import { ArrowDown, ArrowUp, GripVertical, Tag, Trash2 } from "@lucide/vue";
import AppDialogFrame from "@/components/common/AppDialogFrame.vue";
import AppStateNotice from "@/components/common/AppStateNotice.vue";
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
const busy = ref(false);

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
  isDisabled: () => busy.value,
  onReorder: async (names) => {
    if (busy.value) return;
    busy.value = true;
    try {
      await ws.saveTagOrder(props.kind, names);
    } catch (err) {
      ws.setError(err);
    } finally {
      busy.value = false;
    }
  },
});

async function moveTag(index: number, delta: -1 | 1) {
  if (busy.value) return;
  const target = index + delta;
  if (target < 0 || target >= orderedTags.value.length) return;
  const names = orderedTags.value.map((t) => t.name);
  [names[index], names[target]] = [names[target], names[index]];
  busy.value = true;
  try {
    await ws.saveTagOrder(props.kind, names);
  } catch (err) {
    ws.setError(err);
  } finally {
    busy.value = false;
  }
}

async function deleteTag(tag: string, count: number) {
  if (busy.value) return;
  const targetName = props.kind === "entity" ? "设定" : "笔记";
  const ok = await dialog.confirm({
    title: "删除标签",
    message: `确定删除标签「${tag}」吗？\n这将从 ${count} 条${targetName}中移除该标签，但不会删除${targetName}本身。`,
    confirmText: "确认删除",
    danger: true,
  });
  if (!ok) return;
  busy.value = true;
  try {
    await ws.deleteTagAcrossItems(props.kind, tag);
    emit("tag-deleted", tag);
  } catch (err) {
    ws.setError(err);
  } finally {
    busy.value = false;
  }
}
</script>

<template>
  <AppDialogFrame
    :title="titleLabel"
    size="md"
    :close-disabled="busy"
    @close="emit('close')"
  >
    <template #header-extra>
      <Tag :size="15" />
    </template>

    <div ref="bodyRef" class="tag-body-inner">
      <AppStateNotice
        v-if="orderedTags.length === 0"
        variant="empty"
        message="当前暂无自定义标签。编辑或新建条目时，按行添加多个标签后即可在此排序或管理。"
        compact
      />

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
                type="button"
                class="mini-btn"
                :disabled="busy || idx === 0"
                title="上移"
                @click="moveTag(idx, -1)"
              >
                <ArrowUp :size="13" />
              </button>
              <button
                type="button"
                class="mini-btn"
                :disabled="busy || idx === orderedTags.length - 1"
                title="下移"
                @click="moveTag(idx, 1)"
              >
                <ArrowDown :size="13" />
              </button>
              <button
                type="button"
                class="mini-btn danger"
                :disabled="busy"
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

    <template #footer>
      <button type="button" class="btn-primary" :disabled="busy" @click="emit('close')">完成</button>
    </template>

    <Teleport to="body">
      <div
        v-if="dragSession?.active"
        class="list-drag-ghost"
        :style="{ left: `${dragSession.x + 12}px`, top: `${dragSession.y + 10}px` }"
      >
        <GripVertical :size="13" />
        <span>{{ dragSession.label }}</span>
      </div>
    </Teleport>
  </AppDialogFrame>
</template>

<style scoped>
.tag-body-inner {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.hint-text {
  font-size: 12px;
  color: var(--text-muted);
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

.drag-handle:active {
  cursor: grabbing;
}

.list-drag-ghost {
  position: fixed;
  z-index: var(--z-context-menu);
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

.mini-btn:active:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.mini-btn.danger:active:not(:disabled) {
  background: rgba(220, 38, 38, 0.1);
  color: var(--status-danger);
}

.btn-primary:active:not(:disabled) {
  background: var(--accent-hover);
}

.btn-primary:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.mini-btn:disabled {
  opacity: 0.3;
  cursor: not-allowed;
}

.btn-primary {
  padding: 6px 16px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 13px;
  font-weight: 500;
}

@media (hover: hover) and (pointer: fine) {
  .drag-handle:hover {
    color: var(--text-primary);
  }

  .mini-btn:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .mini-btn.danger:hover:not(:disabled) {
    background: rgba(220, 38, 38, 0.1);
    color: var(--status-danger);
  }

  .btn-primary:hover {
    background: var(--accent-hover);
  }
}
</style>
