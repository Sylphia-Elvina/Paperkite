<script setup lang="ts">
import { computed, ref } from "vue";
import { Plus, Tag } from "@lucide/vue";
import AppDialogFrame from "@/components/common/AppDialogFrame.vue";
import AppSelect, { type AppSelectOption } from "@/components/common/AppSelect.vue";
import { useUiStore } from "@/stores/ui";

export type BatchTagMode = "add" | "remove" | "replace";

const props = defineProps<{
  selectedCount: number;
  existingTags: string[];
  itemLabel?: string;
}>();

const emit = defineEmits<{
  (e: "confirm", payload: { mode: BatchTagMode; tags: string[] }): void;
  (e: "close"): void;
}>();

const ui = useUiStore();
const mode = ref<BatchTagMode>("add");
const pickedTags = ref<string[]>([]);
const customTagInput = ref("");

const modeOptions: AppSelectOption[] = [
  { value: "add", label: "追加标签", hint: "保留原有标签并补充新标签" },
  { value: "remove", label: "移除标签", hint: "从所选项中移除指定标签" },
  { value: "replace", label: "替换为所选标签", hint: "清空原标签并统一覆盖" },
];

const allCandidateTags = computed(() => {
  const set = new Set<string>(props.existingTags);
  for (const t of pickedTags.value) {
    set.add(t);
  }
  return Array.from(set);
});

function toggleTag(tag: string) {
  if (pickedTags.value.includes(tag)) {
    pickedTags.value = pickedTags.value.filter((t) => t !== tag);
  } else {
    pickedTags.value = [...pickedTags.value, tag];
  }
}

function handleCustomTagKeydown(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229) return;
  addCustomTag();
}

function addCustomTag() {
  const trimmed = customTagInput.value.trim();
  if (!trimmed) return;
  if (!pickedTags.value.includes(trimmed)) {
    pickedTags.value = [...pickedTags.value, trimmed];
  }
  customTagInput.value = "";
}

const canConfirm = computed(() => {
  if (mode.value === "replace") return true;
  return pickedTags.value.length > 0;
});

function handleConfirm() {
  if (!canConfirm.value) return;
  emit("confirm", {
    mode: mode.value,
    tags: [...pickedTags.value],
  });
}
</script>

<template>
  <AppDialogFrame
    title="批量修改标签"
    size="md"
    @close="emit('close')"
  >
    <template #header-extra>
      <Tag :size="15" />
    </template>

    <p class="bt-desc">
      将作用于已选的 {{ selectedCount }} 条{{ itemLabel || "条目" }}：
    </p>

    <div class="bt-field">
      <span class="bt-label">修改方式</span>
      <AppSelect v-model="mode" :options="modeOptions" />
    </div>

    <div class="bt-field">
      <span class="bt-label">选择标签</span>
      <div v-if="allCandidateTags.length > 0" class="bt-tags">
        <button
          v-for="tag in allCandidateTags"
          :key="tag"
          type="button"
          class="bt-tag-pill"
          :class="{ active: pickedTags.includes(tag) }"
          @click="toggleTag(tag)"
        >
          {{ tag }}
        </button>
      </div>
      <p v-else class="bt-empty-hint">暂无已有标签，可在下方输入新标签</p>
    </div>

    <div v-if="mode !== 'remove'" class="bt-add-row">
      <input
        v-model="customTagInput"
        type="text"
        class="bt-input"
        placeholder="输入新标签名后回车添加"
        :data-autofocus="!ui.isMobileViewport ? '' : undefined"
        @keydown.enter="handleCustomTagKeydown"
      />
      <button type="button" class="bt-add-btn" :disabled="!customTagInput.trim()" @click="addCustomTag">
        <Plus :size="14" />
        <span>添加</span>
      </button>
    </div>

    <template #footer>
      <button type="button" class="bt-btn-ghost" @click="emit('close')">取消</button>
      <button type="button" class="bt-btn-primary" :disabled="!canConfirm" @click="handleConfirm">
        确认应用
      </button>
    </template>
  </AppDialogFrame>
</template>

<style scoped>
.bt-desc {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.bt-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.bt-label {
  font-size: 12px;
  color: var(--text-secondary);
}

.bt-tags {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  max-height: 150px;
  overflow-y: auto;
}

.bt-tag-pill {
  padding: 4px 10px;
  border-radius: 999px;
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-secondary);
  font-size: 12px;
}

.bt-tag-pill:active {
  background: var(--bg-hover);
}

.bt-tag-pill.active {
  border-color: var(--accent);
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 500;
}

.bt-empty-hint {
  margin: 0;
  font-size: 12px;
  color: var(--text-muted);
}

.bt-add-row {
  display: flex;
  gap: 8px;
}

.bt-input {
  flex: 1;
  min-width: 0;
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 12.5px;
}

.bt-input:focus {
  outline: none;
  border-color: var(--accent);
}

.bt-add-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 6px 11px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 12px;
}

.bt-add-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.bt-btn-ghost,
.bt-btn-primary {
  padding: 6px 14px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  font-weight: 500;
}

.bt-btn-ghost {
  color: var(--text-secondary);
}

.bt-btn-primary {
  background: var(--accent);
  color: #fff;
}

.bt-add-btn:active:not(:disabled),
.bt-btn-ghost:active {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.bt-btn-primary:active:not(:disabled) {
  background: var(--accent-hover);
}

.bt-btn-primary:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

@media (hover: hover) and (pointer: fine) {
  .bt-add-btn:hover:not(:disabled),
  .bt-btn-ghost:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .bt-btn-primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
}
</style>
