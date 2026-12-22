<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from "vue";
import { X } from "@lucide/vue";
import AppSelect, { type AppSelectOption } from "@/components/common/AppSelect.vue";
import { useWorkspaceStore } from "@/stores/workspace";
import { computeOrderedTags, joinLineList, parseLineList } from "@/utils/tags";

export type CreateModalKind = "volume" | "chapter" | "book-outline" | "note" | "entity";

export type CreateModalPayload =
  | { kind: "volume"; title: string }
  | { kind: "chapter"; title: string; volumeId: string | null }
  | { kind: "book-outline"; title: string }
  | { kind: "note"; title: string; tags: string[] }
  | { kind: "entity"; title: string; tags: string[] };

const props = defineProps<{
  kind: CreateModalKind;
  defaultVolumeId?: string | null;
  confirmLabel?: string;
  subtitleHint?: string;
}>();

const emit = defineEmits<{
  (e: "close"): void;
  (e: "submit", payload: CreateModalPayload): void;
}>();

const ws = useWorkspaceStore();

const titleInputRef = ref<HTMLInputElement | null>(null);
const title = ref("");
const selectedVolumeId = ref<string>(props.defaultVolumeId ?? "__root__");
const tagsText = ref("");
let lastAutoPrefix = "";

const modalTitle = computed(() => {
  switch (props.kind) {
    case "volume":
      return "新建分卷";
    case "chapter":
      return "新建章节";
    case "book-outline":
      return "新建总纲";
    case "note":
      return "新建笔记";
    case "entity":
      return "新建设定";
  }
});

const nameLabel = computed(() => {
  switch (props.kind) {
    case "volume":
      return "分卷名称";
    case "chapter":
      return "章节名称";
    case "book-outline":
      return "总纲名称";
    case "note":
      return "笔记名称";
    case "entity":
      return "设定名称";
  }
});

const namePlaceholder = computed(() => {
  switch (props.kind) {
    case "volume":
      return "输入分卷名称";
    case "chapter":
      return "输入章节名称";
    case "book-outline":
      return "输入总纲名称";
    case "note":
      return "输入笔记名称";
    case "entity":
      return "输入设定名称";
  }
});

const supportsTags = computed(() => props.kind === "note" || props.kind === "entity");

const existingTags = computed(() => {
  if (props.kind === "entity") {
    return computeOrderedTags(ws.entities, ws.currentBook?.entityTagOrder ?? []).map((t) => t.name);
  }
  return computeOrderedTags(ws.bookNotes, ws.currentBook?.noteTagOrder ?? []).map((t) => t.name);
});

const volumeOptions = computed<AppSelectOption[]>(() => [
  { value: "__root__", label: "无" },
  ...ws.orderedVolumes.map((vol) => ({
    value: vol.id,
    label: vol.title,
  })),
]);

const currentTagSet = computed(() => new Set(parseLineList(tagsText.value)));

function resolveVolumeIdValue(): string | null {
  return selectedVolumeId.value === "__root__" ? null : selectedVolumeId.value;
}

function initDefaults() {
  if (props.kind === "volume") {
    const prefix = ws.getNextVolumeTitlePrefix();
    title.value = prefix;
    lastAutoPrefix = prefix;
  } else if (props.kind === "chapter") {
    if (props.defaultVolumeId !== undefined && props.defaultVolumeId !== null) {
      selectedVolumeId.value = props.defaultVolumeId;
    } else if (ws.orderedVolumes.length > 0 && props.defaultVolumeId === undefined) {
      selectedVolumeId.value = ws.orderedVolumes[ws.orderedVolumes.length - 1].id;
    } else {
      selectedVolumeId.value = "__root__";
    }
    const prefix = ws.getNextChapterTitlePrefix(resolveVolumeIdValue());
    title.value = prefix;
    lastAutoPrefix = prefix;
  } else {
    title.value = "";
    lastAutoPrefix = "";
    tagsText.value = "";
  }
}

watch(selectedVolumeId, () => {
  if (props.kind !== "chapter") return;
  const nextPrefix = ws.getNextChapterTitlePrefix(resolveVolumeIdValue());
  if (!title.value.trim() || title.value === lastAutoPrefix) {
    title.value = nextPrefix;
  } else if (lastAutoPrefix && title.value.startsWith(lastAutoPrefix)) {
    title.value = `${nextPrefix}${title.value.slice(lastAutoPrefix.length)}`;
  }
  lastAutoPrefix = nextPrefix;
});

function toggleTag(tag: string) {
  const list = parseLineList(tagsText.value);
  const idx = list.indexOf(tag);
  if (idx >= 0) {
    list.splice(idx, 1);
  } else {
    list.push(tag);
  }
  tagsText.value = joinLineList(list);
}

function handleSubmit() {
  const trimmed = title.value.trim();
  if (!trimmed) return;
  if (props.kind === "volume") {
    emit("submit", { kind: "volume", title: trimmed });
  } else if (props.kind === "chapter") {
    emit("submit", { kind: "chapter", title: trimmed, volumeId: resolveVolumeIdValue() });
  } else if (props.kind === "book-outline") {
    emit("submit", { kind: "book-outline", title: trimmed });
  } else if (props.kind === "entity") {
    emit("submit", { kind: "entity", title: trimmed, tags: parseLineList(tagsText.value) });
  } else {
    emit("submit", { kind: "note", title: trimmed, tags: parseLineList(tagsText.value) });
  }
}

onMounted(async () => {
  initDefaults();
  await nextTick();
  const el = titleInputRef.value;
  if (el) {
    el.focus();
    const len = el.value.length;
    el.setSelectionRange(len, len);
  }
});
</script>

<template>
  <Teleport to="body">
    <div class="dialog-mask" v-backdrop-close="() => emit('close')">
      <div class="dialog-card">
        <div class="dialog-head">
          <h3>{{ modalTitle }}</h3>
          <button class="icon-close" title="关闭" @click="emit('close')">
            <X :size="15" />
          </button>
        </div>

        <div class="dialog-body">
          <p v-if="subtitleHint" class="modal-hint">{{ subtitleHint }}</p>

          <div v-if="kind === 'chapter'" class="field">
            <span>所属分卷</span>
            <AppSelect v-model="selectedVolumeId" :options="volumeOptions" />
          </div>

          <label class="field">
            <span>{{ nameLabel }}</span>
            <input
              ref="titleInputRef"
              v-model="title"
              type="text"
              :placeholder="namePlaceholder"
              @keyup.enter="handleSubmit"
              @keyup.esc="emit('close')"
            />
          </label>

          <template v-if="supportsTags">
            <label class="field">
              <span>标签（可选，每行一个）</span>
              <textarea
                v-model="tagsText"
                class="tags-textarea"
                rows="3"
                placeholder="每行输入一个标签"
                @keyup.esc="emit('close')"
              />
            </label>

            <div v-if="existingTags.length > 0" class="quick-tags">
              <span class="qt-lbl">已有标签：</span>
              <button
                v-for="tag in existingTags"
                :key="tag"
                type="button"
                class="qt-chip"
                :class="{ active: currentTagSet.has(tag) }"
                @click="toggleTag(tag)"
              >
                {{ tag }}
              </button>
            </div>
          </template>
        </div>

        <div class="dialog-foot">
          <button class="btn-ghost" @click="emit('close')">取消</button>
          <button class="btn-primary" :disabled="!title.trim()" @click="handleSubmit">
            {{ confirmLabel || "确认创建" }}
          </button>
        </div>
      </div>
    </div>
  </Teleport>
</template>

<style scoped>
.dialog-mask {
  position: fixed;
  inset: 0;
  z-index: 260;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
  background: rgba(15, 23, 42, 0.42);
  backdrop-filter: blur(2px);
}

.dialog-card {
  width: min(420px, 100%);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  overflow: hidden;
}

.dialog-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 13px 16px;
  border-bottom: 1px solid var(--border-subtle);
}

.dialog-head h3 {
  margin: 0;
  font-size: 14.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.icon-close {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.icon-close:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.dialog-body {
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 13px;
}

.modal-hint {
  margin: 0;
  font-size: 12px;
  color: var(--text-secondary);
  line-height: 1.5;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.field input,
.select-input {
  height: 36px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13.5px;
}

.field input:focus,
.select-input:focus,
.tags-textarea:focus {
  outline: none;
  border-color: var(--accent);
}

.tags-textarea {
  width: 100%;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13px;
  line-height: 1.6;
  resize: vertical;
  min-height: 72px;
}

.quick-tags {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}

.qt-lbl {
  font-size: 11.5px;
  color: var(--text-muted);
}

.qt-chip {
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 11.5px;
  background: var(--bg-subtle);
  color: var(--text-secondary);
  border: 1px solid transparent;
}

.qt-chip:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.qt-chip.active {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
  font-weight: 600;
}

.dialog-foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding: 12px 16px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
}

.btn-primary,
.btn-ghost {
  padding: 7px 15px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  font-weight: 500;
}

.btn-primary {
  background: var(--accent);
  color: #ffffff;
}

.btn-primary:hover:not(:disabled) {
  background: var(--accent-hover);
}

.btn-primary:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.btn-ghost {
  color: var(--text-secondary);
}

.btn-ghost:hover {
  background: var(--bg-hover);
}
</style>
