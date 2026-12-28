<script setup lang="ts">
import { computed, ref } from "vue";
import { Plus, Tag, X } from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";
import AppSelect, { type AppSelectOption } from "@/components/common/AppSelect.vue";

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
  <Teleport to="body">
    <AppModalShell
      class="bt-mask"
      aria-label="批量设置标签"
      @close="emit('close')"
    >
      <div class="bt-card" @click.stop>
        <div class="bt-head">
          <div class="bt-title">
            <Tag :size="15" class="bt-ico" />
            <span>批量修改标签</span>
          </div>
          <button class="bt-close" title="关闭" @click="emit('close')">
            <X :size="15" />
          </button>
        </div>

        <div class="bt-body">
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
              @keyup.enter="addCustomTag"
            />
            <button class="bt-add-btn" :disabled="!customTagInput.trim()" @click="addCustomTag">
              <Plus :size="14" />
              <span>添加</span>
            </button>
          </div>
        </div>

        <div class="bt-foot">
          <button class="bt-btn-ghost" @click="emit('close')">取消</button>
          <button class="bt-btn-primary" :disabled="!canConfirm" @click="handleConfirm">
            确认应用
          </button>
        </div>
      </div>
    </AppModalShell>
  </Teleport>
</template>

<style scoped>
.bt-mask {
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

.bt-card {
  width: min(420px, 100%);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  overflow: hidden;
}

.bt-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 13px 16px;
  border-bottom: 1px solid var(--border-subtle);
}

.bt-title {
  display: inline-flex;
  align-items: center;
  gap: 7px;
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
}

.bt-ico {
  color: var(--accent);
}

.bt-close {
  width: 26px;
  height: 26px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
}

.bt-close:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.bt-body {
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.bt-desc {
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

.bt-tag-pill.active {
  border-color: var(--accent);
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 500;
}

.bt-empty-hint {
  font-size: 12px;
  color: var(--text-muted);
}

.bt-add-row {
  display: flex;
  gap: 8px;
}

.bt-input {
  flex: 1;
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

.bt-add-btn:hover:not(:disabled) {
  background: var(--bg-hover);
}

.bt-add-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.bt-foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding: 11px 16px;
  border-top: 1px solid var(--border-subtle);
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

.bt-btn-ghost:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.bt-btn-primary {
  background: var(--accent);
  color: #fff;
}

.bt-btn-primary:hover:not(:disabled) {
  background: var(--accent-hover);
}

.bt-btn-primary:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
</style>
