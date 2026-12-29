<script setup lang="ts">
import { computed, ref } from "vue";
import { FolderInput } from "@lucide/vue";
import AppDialogFrame from "@/components/common/AppDialogFrame.vue";
import AppSelect, { type AppSelectOption } from "@/components/common/AppSelect.vue";
import type { VolumeMeta } from "@/types/models";

const props = defineProps<{
  volumes: VolumeMeta[];
  selectedCount: number;
  title?: string;
}>();

const emit = defineEmits<{
  (e: "confirm", volumeId: string | null): void;
  (e: "close"): void;
}>();

const targetVolumeId = ref("");

const volumeOptions = computed<AppSelectOption[]>(() => {
  const list: AppSelectOption[] = [{ value: "", label: "无卷直属" }];
  const sorted = [...props.volumes].sort((a, b) => a.order - b.order);
  for (const v of sorted) {
    list.push({ value: v.id, label: v.title });
  }
  return list;
});

function handleConfirm() {
  emit("confirm", targetVolumeId.value || null);
}
</script>

<template>
  <AppDialogFrame
    :title="title || '移至分卷'"
    size="sm"
    @close="emit('close')"
  >
    <template #header-extra>
      <FolderInput :size="15" />
    </template>

    <p class="bm-desc">将已选的 {{ selectedCount }} 个章节移动至目标分卷：</p>
    <AppSelect v-model="targetVolumeId" :options="volumeOptions" />

    <template #footer>
      <button type="button" class="bm-btn-ghost" @click="emit('close')">取消</button>
      <button type="button" class="bm-btn-primary" @click="handleConfirm">确认移动</button>
    </template>
  </AppDialogFrame>
</template>

<style scoped>
.bm-desc {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.bm-btn-ghost,
.bm-btn-primary {
  padding: 6px 14px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  font-weight: 500;
}

.bm-btn-ghost {
  color: var(--text-secondary);
}

.bm-btn-primary {
  background: var(--accent);
  color: #fff;
}

.bm-btn-ghost:active {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.bm-btn-primary:active {
  background: var(--accent-hover);
}

@media (hover: hover) and (pointer: fine) {
  .bm-btn-ghost:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .bm-btn-primary:hover {
    background: var(--accent-hover);
  }
}
</style>
