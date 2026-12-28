<script setup lang="ts">
import { Check, FolderOpen, Inbox, X } from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";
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
  <Teleport to="body">
    <AppModalShell
      class="move-vol-mask"
      aria-label="移动到分卷"
      @close="emit('close')"
    >
      <div class="move-vol-card">
        <div class="move-vol-head">
          <div class="head-text">
            <h3>移至分卷</h3>
            <p class="sub-title" :title="chapterTitle">{{ chapterTitle }}</p>
          </div>
          <button class="icon-close" title="关闭" @click="emit('close')">
            <X :size="15" />
          </button>
        </div>

        <div class="move-vol-list">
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
        </div>
      </div>
    </AppModalShell>
  </Teleport>
</template>

<style scoped>
.move-vol-mask {
  position: fixed;
  inset: 0;
  z-index: 270;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
  background: rgba(15, 23, 42, 0.42);
  backdrop-filter: blur(2px);
}

.move-vol-card {
  width: min(380px, 100%);
  max-height: min(72vh, 480px);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.move-vol-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  padding: 13px 16px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.head-text {
  min-width: 0;
  flex: 1;
}

.move-vol-head h3 {
  margin: 0;
  font-size: 14.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.sub-title {
  margin: 3px 0 0;
  font-size: 12px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.icon-close {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  flex-shrink: 0;
}

.icon-close:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.move-vol-list {
  flex: 1;
  overflow-y: auto;
  padding: 8px;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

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

.vol-option:hover:not(:disabled) {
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
</style>
