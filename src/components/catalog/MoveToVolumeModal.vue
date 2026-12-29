<script setup lang="ts">
import { Check, FolderOpen, Inbox } from "@lucide/vue";
import AppDialogFrame from "@/components/common/AppDialogFrame.vue";
import type { VolumeMeta } from "@/types/models";

defineProps<{
  chapterTitle: string;
  currentVolumeId: string | null;
  volumes: VolumeMeta[];
}>();

const emit = defineEmits<{
  (e: "close"): void;
  (e: "select", targetVolumeId: string | null): void;
}>();
</script>

<template>
  <AppDialogFrame
    title="移至分卷"
    :subtitle="chapterTitle"
    size="sm"
    body-padding="compact"
    @close="emit('close')"
  >
    <button
      type="button"
      class="vol-option"
      :class="{ current: currentVolumeId === null }"
      :disabled="currentVolumeId === null"
      @click="emit('select', null)"
    >
      <Inbox :size="15" class="vol-icon" />
      <span class="vol-name">无分卷（根目录）</span>
      <span v-if="currentVolumeId === null" class="current-badge">
        <Check :size="12" />
        当前
      </span>
    </button>

    <button
      v-for="vol in volumes"
      :key="vol.id"
      type="button"
      class="vol-option"
      :class="{ current: currentVolumeId === vol.id }"
      :disabled="currentVolumeId === vol.id"
      @click="emit('select', vol.id)"
    >
      <FolderOpen :size="15" class="vol-icon" />
      <span class="vol-name">{{ vol.title }}</span>
      <span v-if="currentVolumeId === vol.id" class="current-badge">
        <Check :size="12" />
        当前
      </span>
    </button>
  </AppDialogFrame>
</template>

<style scoped>
.vol-option {
  width: 100%;
  min-height: 40px;
  padding: 8px 12px;
  border-radius: var(--radius-sm);
  display: flex;
  align-items: center;
  gap: 9px;
  text-align: left;
  font-size: 13.5px;
  color: var(--text-primary);
  transition: background var(--transition-fast), color var(--transition-fast);
}

.vol-option:active:not(:disabled) {
  background: var(--bg-hover);
}

.vol-option.current {
  background: var(--bg-subtle);
  color: var(--text-muted);
  cursor: default;
}

.vol-icon {
  flex-shrink: 0;
  color: var(--text-muted);
}

.vol-name {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.current-badge {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  padding: 2px 7px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 11px;
  font-weight: 500;
  flex-shrink: 0;
}

@media (hover: hover) and (pointer: fine) {
  .vol-option:hover:not(:disabled) {
    background: var(--bg-hover);
  }
}
</style>
