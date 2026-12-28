<script setup lang="ts">
import { computed, ref } from "vue";
import { FolderInput, X } from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";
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
  <Teleport to="body">
    <AppModalShell
      class="bm-mask"
      aria-label="批量移动到分卷"
      @close="emit('close')"
    >
      <div class="bm-card" @click.stop>
        <div class="bm-head">
          <div class="bm-title">
            <FolderInput :size="15" class="bm-ico" />
            <span>{{ title || "移至分卷" }}</span>
          </div>
          <button class="bm-close" title="关闭" @click="emit('close')">
            <X :size="15" />
          </button>
        </div>

        <div class="bm-body">
          <p class="bm-desc">将已选的 {{ selectedCount }} 个章节移动至目标分卷：</p>
          <AppSelect v-model="targetVolumeId" :options="volumeOptions" />
        </div>

        <div class="bm-foot">
          <button class="bm-btn-ghost" @click="emit('close')">取消</button>
          <button class="bm-btn-primary" @click="handleConfirm">确认移动</button>
        </div>
      </div>
    </AppModalShell>
  </Teleport>
</template>

<style scoped>
.bm-mask {
  position: fixed;
  inset: 0;
  z-index: 220;
  background: rgba(15, 23, 42, 0.42);
  backdrop-filter: blur(2px);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
}

.bm-card {
  width: min(380px, 100%);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  overflow: hidden;
}

.bm-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 13px 16px;
  border-bottom: 1px solid var(--border-subtle);
}

.bm-title {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
}

.bm-ico {
  color: var(--accent);
}

.bm-close {
  width: 26px;
  height: 26px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
}

.bm-close:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.bm-body {
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.bm-desc {
  font-size: 12.5px;
  color: var(--text-secondary);
}

.bm-foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding: 11px 16px;
  border-top: 1px solid var(--border-subtle);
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

.bm-btn-ghost:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.bm-btn-primary {
  background: var(--accent);
  color: #fff;
}

.bm-btn-primary:hover {
  background: var(--accent-hover);
}
</style>
