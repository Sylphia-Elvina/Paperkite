<script setup lang="ts">
import { computed, ref, watch } from "vue";
import AppDialogFrame from "@/components/common/AppDialogFrame.vue";
import { useUiStore } from "@/stores/ui";

const props = withDefaults(
  defineProps<{
    mode: "create" | "edit";
    initialTitle?: string;
    initialSummary?: string;
    submitting?: boolean;
  }>(),
  {
    initialTitle: "",
    initialSummary: "",
    submitting: false,
  },
);

const emit = defineEmits<{
  (e: "close"): void;
  (e: "submit", payload: { title: string; summary: string }): void;
}>();

const ui = useUiStore();
const titleDraft = ref(props.initialTitle);
const summaryDraft = ref(props.initialSummary);
const titleDirty = ref(false);
const summaryDirty = ref(false);

watch(
  () => props.mode,
  () => {
    titleDirty.value = false;
    summaryDirty.value = false;
    titleDraft.value = props.initialTitle;
    summaryDraft.value = props.initialSummary;
  },
);

watch(
  () => props.initialTitle,
  (title) => {
    if (!titleDirty.value) {
      titleDraft.value = title;
    }
  },
);

watch(
  () => props.initialSummary,
  (summary) => {
    if (!summaryDirty.value) {
      summaryDraft.value = summary;
    }
  },
);

const dialogTitle = computed(() => (props.mode === "create" ? "新建书籍" : "编辑书籍信息"));
const submitLabel = computed(() => {
  if (props.mode === "create") {
    return props.submitting ? "创建中…" : "确认创建";
  }
  return props.submitting ? "保存中…" : "保存修改";
});

function handleTitleKeydown(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229) return;
  handleSubmit();
}

function handleSubmit() {
  const trimmed = titleDraft.value.trim();
  if (!trimmed || props.submitting) return;
  emit("submit", {
    title: trimmed,
    summary: summaryDraft.value.trim(),
  });
}
</script>

<template>
  <AppDialogFrame
    :title="dialogTitle"
    size="md"
    :close-disabled="submitting"
    @close="emit('close')"
  >
    <label class="field">
      <span>书名</span>
      <input
        v-model="titleDraft"
        type="text"
        placeholder="输入书名"
        :data-autofocus="!ui.isMobileViewport ? '' : undefined"
        @input="titleDirty = true"
        @keydown.enter="handleTitleKeydown"
      />
    </label>

    <label class="field">
      <span>{{ mode === "create" ? "简介（可选）" : "简介" }}</span>
      <textarea
        v-model="summaryDraft"
        :rows="mode === 'create' ? 3 : 4"
        placeholder="输入作品简介……"
        @input="summaryDirty = true"
      />
    </label>

    <template #footer>
      <button type="button" class="btn-ghost" :disabled="submitting" @click="emit('close')">
        取消
      </button>
      <button
        type="button"
        class="btn-primary"
        :disabled="!titleDraft.trim() || submitting"
        @click="handleSubmit"
      >
        {{ submitLabel }}
      </button>
    </template>
  </AppDialogFrame>
</template>

<style scoped>
.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.field input,
.field textarea {
  width: 100%;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13.5px;
  resize: vertical;
}

.btn-ghost,
.btn-primary {
  padding: 7px 14px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  font-weight: 500;
}

.btn-ghost {
  color: var(--text-secondary);
}

.btn-ghost:active:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.btn-primary {
  background: var(--accent);
  color: #ffffff;
}

.btn-primary:active:not(:disabled) {
  background: var(--accent-hover);
}

.btn-ghost:disabled,
.btn-primary:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

@media (hover: hover) and (pointer: fine) {
  .btn-ghost:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .btn-primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }
}
</style>
