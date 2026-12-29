<script setup lang="ts">
import { nextTick, ref, watch } from "vue";
import {
  BookOpen,
  Check,
  CheckSquare,
  GripVertical,
  MoreVertical,
  Square,
  X,
} from "@lucide/vue";
import type { BookOutlineMeta } from "@/types/models";

const props = defineProps<{
  items: BookOutlineMeta[];
  activeScopeKey: string | null;
  selectionActive: boolean;
  selectedIds: ReadonlySet<string>;
  menuTargetKey: string | null;
  sortMode: boolean;
  isMobileViewport: boolean;
  renamingOutlineId: string | null;
  isDragging: (id: string) => boolean;
  isDropState: (id: string, pos: "before" | "after") => boolean;
}>();

const emit = defineEmits<{
  (e: "open", item: BookOutlineMeta): void;
  (e: "startRename", item: BookOutlineMeta): void;
  (e: "submitRename", item: BookOutlineMeta, title: string): void;
  (e: "cancelRename"): void;
  (e: "pointerDown", event: PointerEvent, item: BookOutlineMeta): void;
  (e: "pointerMove", event: PointerEvent): void;
  (e: "pointerEnd", event: PointerEvent): void;
  (e: "handlePointerDown", event: PointerEvent, item: BookOutlineMeta): void;
  (e: "contextMenu", event: MouseEvent, item: BookOutlineMeta): void;
  (e: "moreClick", event: MouseEvent, item: BookOutlineMeta): void;
}>();

const renameDraft = ref("");
const renameInputRef = ref<HTMLInputElement | null>(null);

function setRenameInputRef(el: unknown) {
  renameInputRef.value = el instanceof HTMLInputElement ? el : null;
}

watch(
  () => props.renamingOutlineId,
  async (id) => {
    if (!id) {
      renameDraft.value = "";
      return;
    }
    const target = props.items.find((o) => o.id === id);
    renameDraft.value = target?.title ?? "";
    await nextTick();
    if (renameInputRef.value) {
      renameInputRef.value.focus();
      renameInputRef.value.select();
    }
  },
);

function handleRowClick(item: BookOutlineMeta) {
  if (props.renamingOutlineId === item.id) return;
  emit("open", item);
}

function handleRowDblClick(item: BookOutlineMeta) {
  if (props.selectionActive || props.sortMode || props.renamingOutlineId === item.id) return;
  emit("startRename", item);
}
</script>

<template>
  <div v-if="items.length === 0" class="muted-empty">
    暂无总纲，点击右上角新建作品总纲。
  </div>
  <div
    v-for="item in items"
    :key="item.id"
    :data-drag-item-id="item.id"
    role="button"
    tabindex="0"
    class="outline-row"
    :class="{
      active: activeScopeKey === `book:${item.id}`,
      selected: selectionActive && selectedIds.has(item.id),
      'is-menu-target': menuTargetKey === `book:${item.id}`,
      dragging: isDragging(item.id),
      'drop-before': isDropState(item.id, 'before'),
      'drop-after': isDropState(item.id, 'after'),
    }"
    @pointerdown="emit('pointerDown', $event, item)"
    @pointermove="emit('pointerMove', $event)"
    @pointerup="emit('pointerEnd', $event)"
    @pointercancel="emit('pointerEnd', $event)"
    @click="handleRowClick(item)"
    @dblclick="handleRowDblClick(item)"
    @contextmenu="emit('contextMenu', $event, item)"
  >
    <div v-if="renamingOutlineId === item.id" class="rename-box" @click.stop @pointerdown.stop>
      <input
        :ref="setRenameInputRef"
        v-model="renameDraft"
        type="text"
        class="rename-input"
        @keyup.enter="emit('submitRename', item, renameDraft)"
        @keyup.esc="emit('cancelRename')"
      />
      <button class="mini-icon-btn" title="保存" @click="emit('submitRename', item, renameDraft)">
        <Check :size="13" />
      </button>
      <button class="mini-icon-btn" title="取消" @click="emit('cancelRename')">
        <X :size="13" />
      </button>
    </div>
    <template v-else>
      <span
        v-if="selectionActive"
        class="select-check"
        :class="{ checked: selectedIds.has(item.id) }"
      >
        <CheckSquare v-if="selectedIds.has(item.id)" :size="15" />
        <Square v-else :size="15" />
      </span>
      <BookOpen v-else :size="14" class="row-icon" />
      <span class="row-text" :title="item.title">{{ item.title }}</span>
      <button
        v-if="sortMode"
        type="button"
        class="drag-handle-btn"
        title="按住拖动排序"
        @click.stop
        @pointerdown.stop="emit('handlePointerDown', $event, item)"
      >
        <GripVertical :size="15" />
      </button>
      <button
        v-else-if="isMobileViewport && !selectionActive"
        type="button"
        class="row-more-btn"
        title="总纲操作"
        @pointerdown.stop
        @click.stop="emit('moreClick', $event, item)"
      >
        <MoreVertical :size="14" />
      </button>
    </template>
  </div>
</template>

<style scoped>
.muted-empty {
  padding: 18px 8px;
  font-size: 12px;
  color: var(--text-muted);
  text-align: center;
}

.outline-row {
  position: relative;
  display: flex;
  align-items: center;
  gap: 7px;
  min-height: 34px;
  padding: 5px 8px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--text-secondary);
  cursor: pointer;
  user-select: none;
  -webkit-touch-callout: none;
  transition: background-color 120ms ease;
}

@media (hover: hover) and (pointer: fine) {
  .outline-row:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.outline-row.active {
  background: var(--bg-active);
  color: var(--accent);
  font-weight: 500;
}

.outline-row.selected {
  background: var(--accent-soft);
}

.outline-row.is-menu-target {
  background: var(--bg-hover) !important;
  transition: none !important;
}

.outline-row.dragging {
  opacity: 0.42;
}

.outline-row.drop-before::before,
.outline-row.drop-after::after {
  content: "";
  position: absolute;
  left: 6px;
  right: 6px;
  height: 2px;
  border-radius: 2px;
  background: var(--accent);
  pointer-events: none;
  z-index: 5;
}

.outline-row.drop-before::before {
  top: -1px;
}

.outline-row.drop-after::after {
  bottom: -1px;
}

.select-check {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
  flex-shrink: 0;
}

.select-check.checked {
  color: var(--accent);
}

.row-icon {
  flex-shrink: 0;
  opacity: 0.78;
}

.row-text {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-more-btn,
.drag-handle-btn {
  width: 26px;
  height: 26px;
  border-radius: 5px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
  flex-shrink: 0;
}

.drag-handle-btn {
  cursor: grab;
  touch-action: none;
  color: var(--text-secondary);
}

.drag-handle-btn:active {
  cursor: grabbing;
  color: var(--accent);
}

.rename-box {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 4px;
}

.rename-input {
  flex: 1;
  min-width: 0;
  height: 26px;
  padding: 0 7px;
  border-radius: 4px;
  border: 1px solid var(--accent);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 12.5px;
}

.mini-icon-btn {
  width: 24px;
  height: 24px;
  border-radius: 4px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

@media (hover: hover) and (pointer: fine) {
  .mini-icon-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

@media (max-width: 767px) {
  .outline-row {
    min-height: 40px;
    font-size: 14px;
  }
}
</style>
