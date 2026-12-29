<script setup lang="ts">
import {
  CheckSquare,
  ChevronDown,
  ChevronRight,
  FileText,
  GripVertical,
  MinusSquare,
  MoreVertical,
  Square,
} from "@lucide/vue";
import type { ChapterMeta, VolumeMeta } from "@/types/models";

const props = defineProps<{
  chapterTotalCount: number;
  rootChapters: ChapterMeta[];
  volumes: VolumeMeta[];
  getChaptersInVolume: (volumeId: string) => ChapterMeta[];
  isVolumeCollapsed: (volumeId: string) => boolean;
  activeScopeKey: string | null;
  selectionActive: boolean;
  selectedIds: ReadonlySet<string>;
  isGroupFullySelected: (ids: string[]) => boolean;
  isGroupPartiallySelected: (ids: string[]) => boolean;
  menuTargetKey: string | null;
  sortMode: boolean;
  isMobileViewport: boolean;
  draggingId: string | null;
  isDropState: (
    kind: "volume" | "chapter",
    id: string,
    pos: "before" | "after" | "inside",
  ) => boolean;
}>();

const emit = defineEmits<{
  (e: "open", ch: ChapterMeta): void;
  (e: "toggleVolumeCollapse", volumeId: string): void;
  (e: "toggleVolumeSelect", volumeId: string): void;
  (e: "pointerDown", event: PointerEvent, ch: ChapterMeta): void;
  (e: "pointerMove", event: PointerEvent): void;
  (e: "pointerEnd", event: PointerEvent): void;
  (e: "handlePointerDown", event: PointerEvent, ch: ChapterMeta, sourceVolumeId: string | null): void;
  (e: "contextMenu", event: MouseEvent, ch: ChapterMeta): void;
  (e: "moreClick", event: MouseEvent, ch: ChapterMeta): void;
}>();

function volumeChapterIds(volumeId: string): string[] {
  return props.getChaptersInVolume(volumeId).map((c) => c.id);
}
</script>

<template>
  <div v-if="chapterTotalCount === 0" class="muted-empty">
    暂无章节，点击右上角新建章节并编辑章纲。
  </div>

  <div
    v-for="ch in rootChapters"
    :key="ch.id"
    data-drop-kind="chapter"
    :data-drop-id="ch.id"
    role="button"
    tabindex="0"
    class="outline-row"
    :class="{
      active: activeScopeKey === `chap:${ch.id}`,
      selected: selectionActive && selectedIds.has(ch.id),
      'is-menu-target': menuTargetKey === `chap:${ch.id}`,
      dragging: draggingId === ch.id,
      'drop-before': isDropState('chapter', ch.id, 'before'),
      'drop-after': isDropState('chapter', ch.id, 'after'),
    }"
    @pointerdown="emit('pointerDown', $event, ch)"
    @pointermove="emit('pointerMove', $event)"
    @pointerup="emit('pointerEnd', $event)"
    @pointercancel="emit('pointerEnd', $event)"
    @click="emit('open', ch)"
    @contextmenu="emit('contextMenu', $event, ch)"
  >
    <span
      v-if="selectionActive"
      class="select-check"
      :class="{ checked: selectedIds.has(ch.id) }"
    >
      <CheckSquare v-if="selectedIds.has(ch.id)" :size="15" />
      <Square v-else :size="15" />
    </span>
    <FileText v-else :size="14" class="row-icon" />
    <span class="row-text" :title="ch.title">{{ ch.title }}</span>
    <button
      v-if="sortMode"
      type="button"
      class="drag-handle-btn"
      title="按住拖动排序"
      @click.stop
      @pointerdown.stop="emit('handlePointerDown', $event, ch, null)"
    >
      <GripVertical :size="15" />
    </button>
    <button
      v-else-if="isMobileViewport && !selectionActive"
      type="button"
      class="row-more-btn"
      title="章纲操作"
      @pointerdown.stop
      @click.stop="emit('moreClick', $event, ch)"
    >
      <MoreVertical :size="14" />
    </button>
  </div>

  <template v-for="vol in volumes" :key="`chgrp-${vol.id}`">
    <div
      v-if="getChaptersInVolume(vol.id).length > 0 || sortMode"
      data-drop-kind="volume"
      :data-drop-id="vol.id"
      role="button"
      tabindex="0"
      class="sub-vol-header"
      :class="{ 'drop-inside': isDropState('volume', vol.id, 'inside') }"
      @click="emit('toggleVolumeCollapse', vol.id)"
    >
      <button
        v-if="selectionActive && volumeChapterIds(vol.id).length > 0"
        type="button"
        class="vol-select-btn"
        :class="{
          checked:
            isGroupFullySelected(volumeChapterIds(vol.id)) ||
            isGroupPartiallySelected(volumeChapterIds(vol.id)),
        }"
        title="全选或取消本卷章纲"
        @pointerdown.stop
        @click.stop="emit('toggleVolumeSelect', vol.id)"
      >
        <CheckSquare v-if="isGroupFullySelected(volumeChapterIds(vol.id))" :size="15" />
        <MinusSquare v-else-if="isGroupPartiallySelected(volumeChapterIds(vol.id))" :size="15" />
        <Square v-else :size="15" />
      </button>
      <ChevronRight v-if="isVolumeCollapsed(vol.id)" :size="14" class="vol-chevron" />
      <ChevronDown v-else :size="14" class="vol-chevron" />
      <span class="vol-title" :title="vol.title">{{ vol.title }}</span>
      <span class="vol-count">{{ getChaptersInVolume(vol.id).length }}</span>
    </div>

    <template v-if="!isVolumeCollapsed(vol.id)">
      <div
        v-for="ch in getChaptersInVolume(vol.id)"
        :key="ch.id"
        data-drop-kind="chapter"
        :data-drop-id="ch.id"
        role="button"
        tabindex="0"
        class="outline-row indented"
        :class="{
          active: activeScopeKey === `chap:${ch.id}`,
          selected: selectionActive && selectedIds.has(ch.id),
          'is-menu-target': menuTargetKey === `chap:${ch.id}`,
          dragging: draggingId === ch.id,
          'drop-before': isDropState('chapter', ch.id, 'before'),
          'drop-after': isDropState('chapter', ch.id, 'after'),
        }"
        @pointerdown="emit('pointerDown', $event, ch)"
        @pointermove="emit('pointerMove', $event)"
        @pointerup="emit('pointerEnd', $event)"
        @pointercancel="emit('pointerEnd', $event)"
        @click="emit('open', ch)"
        @contextmenu="emit('contextMenu', $event, ch)"
      >
        <span
          v-if="selectionActive"
          class="select-check"
          :class="{ checked: selectedIds.has(ch.id) }"
        >
          <CheckSquare v-if="selectedIds.has(ch.id)" :size="15" />
          <Square v-else :size="15" />
        </span>
        <FileText v-else :size="14" class="row-icon" />
        <span class="row-text" :title="ch.title">{{ ch.title }}</span>
        <button
          v-if="sortMode"
          type="button"
          class="drag-handle-btn"
          title="按住拖动排序"
          @click.stop
          @pointerdown.stop="emit('handlePointerDown', $event, ch, vol.id)"
        >
          <GripVertical :size="15" />
        </button>
        <button
          v-else-if="isMobileViewport && !selectionActive"
          type="button"
          class="row-more-btn"
          title="章纲操作"
          @pointerdown.stop
          @click.stop="emit('moreClick', $event, ch)"
        >
          <MoreVertical :size="14" />
        </button>
      </div>
    </template>
  </template>
</template>

<style scoped>
.muted-empty {
  padding: 18px 8px;
  font-size: 12px;
  color: var(--text-muted);
  text-align: center;
}

.sub-vol-header {
  display: flex;
  align-items: center;
  gap: 6px;
  min-height: 34px;
  padding: 4px 8px;
  margin-top: 4px;
  border-radius: var(--radius-sm);
  color: var(--text-primary);
  font-size: 12.5px;
  font-weight: 600;
  cursor: pointer;
  user-select: none;
  transition: background var(--transition-fast);
}

@media (hover: hover) and (pointer: fine) {
  .sub-vol-header:hover {
    background: var(--bg-hover);
  }
}

.sub-vol-header.drop-inside {
  background: var(--accent-soft);
  box-shadow: inset 0 0 0 1.5px var(--accent);
}

.vol-chevron {
  flex-shrink: 0;
  color: var(--text-muted);
}

.vol-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.vol-count {
  font-size: 11px;
  color: var(--text-muted);
  font-weight: 400;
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

.outline-row.indented {
  padding-left: 22px;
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

.select-check,
.vol-select-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
  flex-shrink: 0;
}

.select-check.checked,
.vol-select-btn.checked {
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
  .sub-vol-header,
  .outline-row {
    min-height: 40px;
    font-size: 14px;
  }
}
</style>
