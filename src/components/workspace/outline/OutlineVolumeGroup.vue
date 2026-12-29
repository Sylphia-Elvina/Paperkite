<script setup lang="ts">
import { CheckSquare, FolderOpen, GripVertical, MoreVertical, Square } from "@lucide/vue";
import type { VolumeMeta } from "@/types/models";

defineProps<{
  volumes: VolumeMeta[];
  activeScopeKey: string | null;
  selectionActive: boolean;
  selectedIds: ReadonlySet<string>;
  menuTargetKey: string | null;
  sortMode: boolean;
  isMobileViewport: boolean;
  draggingId: string | null;
  isDropState: (id: string, pos: "before" | "after") => boolean;
}>();

const emit = defineEmits<{
  (e: "open", vol: VolumeMeta): void;
  (e: "pointerDown", event: PointerEvent, vol: VolumeMeta): void;
  (e: "pointerMove", event: PointerEvent): void;
  (e: "pointerEnd", event: PointerEvent): void;
  (e: "handlePointerDown", event: PointerEvent, vol: VolumeMeta): void;
  (e: "contextMenu", event: MouseEvent, vol: VolumeMeta): void;
  (e: "moreClick", event: MouseEvent, vol: VolumeMeta): void;
}>();
</script>

<template>
  <div v-if="volumes.length === 0" class="muted-empty">
    暂无分卷，点击右上角新建分卷并编辑卷纲。
  </div>
  <div
    v-for="vol in volumes"
    :key="vol.id"
    data-drop-kind="volume"
    :data-drop-id="vol.id"
    role="button"
    tabindex="0"
    class="outline-row"
    :class="{
      active: activeScopeKey === `vol:${vol.id}`,
      selected: selectionActive && selectedIds.has(vol.id),
      'is-menu-target': menuTargetKey === `vol:${vol.id}`,
      dragging: draggingId === vol.id,
      'drop-before': isDropState(vol.id, 'before'),
      'drop-after': isDropState(vol.id, 'after'),
    }"
    @pointerdown="emit('pointerDown', $event, vol)"
    @pointermove="emit('pointerMove', $event)"
    @pointerup="emit('pointerEnd', $event)"
    @pointercancel="emit('pointerEnd', $event)"
    @click="emit('open', vol)"
    @contextmenu="emit('contextMenu', $event, vol)"
  >
    <span
      v-if="selectionActive"
      class="select-check"
      :class="{ checked: selectedIds.has(vol.id) }"
    >
      <CheckSquare v-if="selectedIds.has(vol.id)" :size="15" />
      <Square v-else :size="15" />
    </span>
    <FolderOpen v-else :size="14" class="row-icon" />
    <span class="row-text" :title="vol.title">{{ vol.title }}</span>
    <button
      v-if="sortMode"
      type="button"
      class="drag-handle-btn"
      title="按住拖动分卷排序"
      @click.stop
      @pointerdown.stop="emit('handlePointerDown', $event, vol)"
    >
      <GripVertical :size="15" />
    </button>
    <button
      v-else-if="isMobileViewport && !selectionActive"
      type="button"
      class="row-more-btn"
      title="卷纲操作"
      @pointerdown.stop
      @click.stop="emit('moreClick', $event, vol)"
    >
      <MoreVertical :size="14" />
    </button>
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

@media (max-width: 767px) {
  .outline-row {
    min-height: 40px;
    font-size: 14px;
  }
}
</style>
