<script setup lang="ts">
import {
  ArrowDown,
  ArrowUp,
  FilePlus,
  FolderInput,
  Pencil,
  Trash2,
} from "@lucide/vue";
import type { ChapterMeta, VolumeMeta } from "@/types/models";

export interface CatalogContextMenuState {
  kind: "volume" | "chapter";
  id: string;
  x: number;
  y: number;
}

defineProps<{
  menu: CatalogContextMenuState;
  volume: VolumeMeta | null;
  chapter: ChapterMeta | null;
  orderedVolumes: VolumeMeta[];
  isMobile: boolean;
}>();

const emit = defineEmits<{
  (e: "createInVolume", volumeId: string): void;
  (e: "rename", kind: "volume" | "chapter", id: string, title: string): void;
  (e: "moveVolume", volume: VolumeMeta, delta: -1 | 1): void;
  (e: "moveChapter", chapter: ChapterMeta, delta: -1 | 1): void;
  (e: "moveChapterToVolume", chapter: ChapterMeta, targetVolumeId: string | null): void;
  (e: "deleteVolume", volume: VolumeMeta): void;
  (e: "deleteChapter", chapter: ChapterMeta): void;
}>();
</script>

<template>
  <Teleport to="body">
    <div class="ctx-menu" :style="{ left: `${menu.x}px`, top: `${menu.y}px` }" @click.stop>
      <template v-if="volume">
        <button class="ctx-item" @click="emit('createInVolume', volume.id)">
          <FilePlus :size="13" />
          <span>在此卷新建章节</span>
        </button>
        <button class="ctx-item" @click="emit('rename', 'volume', volume.id, volume.title)">
          <Pencil :size="13" />
          <span>重命名分卷</span>
        </button>
        <template v-if="isMobile && orderedVolumes.length > 1">
          <div class="ctx-divider" />
          <button class="ctx-item" @click="emit('moveVolume', volume, -1)">
            <ArrowUp :size="13" />
            <span>上移分卷</span>
          </button>
          <button class="ctx-item" @click="emit('moveVolume', volume, 1)">
            <ArrowDown :size="13" />
            <span>下移分卷</span>
          </button>
        </template>
        <div class="ctx-divider" />
        <button class="ctx-item danger" @click="emit('deleteVolume', volume)">
          <Trash2 :size="13" />
          <span>删除分卷</span>
        </button>
      </template>

      <template v-else-if="chapter">
        <button class="ctx-item" @click="emit('rename', 'chapter', chapter.id, chapter.title)">
          <Pencil :size="13" />
          <span>重命名章节</span>
        </button>
        <template v-if="isMobile">
          <div class="ctx-divider" />
          <button class="ctx-item" @click="emit('moveChapter', chapter, -1)">
            <ArrowUp :size="13" />
            <span>上移一章</span>
          </button>
          <button class="ctx-item" @click="emit('moveChapter', chapter, 1)">
            <ArrowDown :size="13" />
            <span>下移一章</span>
          </button>
          <button
            v-if="chapter.volumeId !== null"
            class="ctx-item"
            @click="emit('moveChapterToVolume', chapter, null)"
          >
            <FolderInput :size="13" />
            <span>移出分卷（无卷）</span>
          </button>
          <button
            v-for="v in orderedVolumes.filter((vol) => vol.id !== chapter?.volumeId)"
            :key="v.id"
            class="ctx-item"
            @click="emit('moveChapterToVolume', chapter, v.id)"
          >
            <FolderInput :size="13" />
            <span>移至「{{ v.title }}」</span>
          </button>
        </template>
        <div class="ctx-divider" />
        <button class="ctx-item danger" @click="emit('deleteChapter', chapter)">
          <Trash2 :size="13" />
          <span>移入回收站</span>
        </button>
      </template>
    </div>
  </Teleport>
</template>

<style>
.ctx-menu {
  position: fixed;
  z-index: 200;
  width: 152px;
  padding: 5px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.ctx-item {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 9px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  color: var(--text-primary);
  text-align: left;
  background: transparent;
  border: none;
  cursor: pointer;
}

.ctx-item:hover {
  background: var(--bg-hover);
}

.ctx-item.danger {
  color: var(--status-danger);
}

.ctx-divider {
  height: 1px;
  background: var(--border-subtle);
  margin: 3px 4px;
}
</style>
