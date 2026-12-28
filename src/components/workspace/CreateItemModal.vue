<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { X } from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";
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

const props = withDefaults(
  defineProps<{
    kind: CreateModalKind;
    defaultVolumeId?: string | null;
    confirmLabel?: string;
    subtitleHint?: string;
    allowCatalogKindSwitch?: boolean;
  }>(),
  {
    allowCatalogKindSwitch: false,
  },
);

const emit = defineEmits<{
  (e: "close"): void;
  (e: "submit", payload: CreateModalPayload): void;
}>();

const ws = useWorkspaceStore();

const cardRef = ref<HTMLElement | null>(null);
const titleInputRef = ref<HTMLInputElement | null>(null);
const activeKind = ref<CreateModalKind>(props.kind);
const title = ref("");
const selectedVolumeId = ref<string>(props.defaultVolumeId ?? "__root__");
const tagsText = ref("");
let lastAutoPrefix = "";
let lastCardTop: number | null = null;
let flipCleanupTimer: number | null = null;

const canSwitchCatalogKind = computed(
  () =>
    props.allowCatalogKindSwitch &&
    (props.kind === "chapter" || props.kind === "volume"),
);

const modalTitle = computed(() => {
  if (canSwitchCatalogKind.value) {
    return activeKind.value === "volume" ? "新建分卷" : "新建章节";
  }
  switch (activeKind.value) {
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
  switch (activeKind.value) {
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
  switch (activeKind.value) {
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

const supportsTags = computed(
  () => activeKind.value === "note" || activeKind.value === "entity",
);

const existingTags = computed(() => {
  if (activeKind.value === "entity") {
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

function initDefaultsForKind(targetKind: CreateModalKind) {
  if (targetKind === "volume") {
    const prefix = ws.getNextVolumeTitlePrefix();
    title.value = prefix;
    lastAutoPrefix = prefix;
  } else if (targetKind === "chapter") {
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

function captureCardTop() {
  const el = cardRef.value;
  if (!el) return;
  lastCardTop = el.getBoundingClientRect().top;
}

function animateCardFlip() {
  const el = cardRef.value;
  if (!el) return;
  const nextTop = el.getBoundingClientRect().top;
  if (lastCardTop === null) {
    lastCardTop = nextTop;
    return;
  }
  const deltaY = lastCardTop - nextTop;
  lastCardTop = nextTop;
  if (Math.abs(deltaY) < 4) return;

  if (flipCleanupTimer !== null) {
    window.clearTimeout(flipCleanupTimer);
    flipCleanupTimer = null;
  }
  el.style.transition = "none";
  el.style.transform = `translate3d(0, ${deltaY}px, 0)`;
  void el.offsetHeight;
  el.style.transition = "transform 220ms cubic-bezier(0.22, 1, 0.36, 1)";
  el.style.transform = "translate3d(0, 0, 0)";
  flipCleanupTimer = window.setTimeout(() => {
    flipCleanupTimer = null;
    if (cardRef.value) {
      cardRef.value.style.transition = "";
      cardRef.value.style.transform = "";
      lastCardTop = cardRef.value.getBoundingClientRect().top;
    }
  }, 240);
}

async function switchCatalogKind(nextKind: "chapter" | "volume") {
  if (activeKind.value === nextKind) return;
  captureCardTop();
  const prevTitle = title.value;
  const prevAutoPrefix = lastAutoPrefix;
  activeKind.value = nextKind;
  if (nextKind === "volume") {
    const nextPrefix = ws.getNextVolumeTitlePrefix();
    if (!prevTitle.trim() || prevTitle === prevAutoPrefix) {
      title.value = nextPrefix;
    } else if (prevAutoPrefix && prevTitle.startsWith(prevAutoPrefix)) {
      title.value = `${nextPrefix}${prevTitle.slice(prevAutoPrefix.length)}`;
    }
    lastAutoPrefix = nextPrefix;
  } else {
    if (
      selectedVolumeId.value === "__root__" &&
      ws.orderedVolumes.length > 0 &&
      props.defaultVolumeId === undefined
    ) {
      selectedVolumeId.value = ws.orderedVolumes[ws.orderedVolumes.length - 1].id;
    }
    const nextPrefix = ws.getNextChapterTitlePrefix(resolveVolumeIdValue());
    if (!prevTitle.trim() || prevTitle === prevAutoPrefix) {
      title.value = nextPrefix;
    } else if (prevAutoPrefix && prevTitle.startsWith(prevAutoPrefix)) {
      title.value = `${nextPrefix}${prevTitle.slice(prevAutoPrefix.length)}`;
    }
    lastAutoPrefix = nextPrefix;
  }

  await nextTick();
  animateCardFlip();
  const el = titleInputRef.value;
  if (el) {
    el.focus();
    const len = el.value.length;
    el.setSelectionRange(len, len);
  }
}

watch(selectedVolumeId, () => {
  if (activeKind.value !== "chapter") return;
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
  if (activeKind.value === "volume") {
    emit("submit", { kind: "volume", title: trimmed });
  } else if (activeKind.value === "chapter") {
    emit("submit", { kind: "chapter", title: trimmed, volumeId: resolveVolumeIdValue() });
  } else if (activeKind.value === "book-outline") {
    emit("submit", { kind: "book-outline", title: trimmed });
  } else if (activeKind.value === "entity") {
    emit("submit", { kind: "entity", title: trimmed, tags: parseLineList(tagsText.value) });
  } else {
    emit("submit", { kind: "note", title: trimmed, tags: parseLineList(tagsText.value) });
  }
}

function handleViewportResize() {
  requestAnimationFrame(() => {
    animateCardFlip();
  });
}

onMounted(async () => {
  initDefaultsForKind(activeKind.value);
  await nextTick();
  captureCardTop();
  window.addEventListener("resize", handleViewportResize);
  window.visualViewport?.addEventListener("resize", handleViewportResize);

  requestAnimationFrame(() => {
    captureCardTop();
    const el = titleInputRef.value;
    if (el) {
      el.focus();
      const len = el.value.length;
      el.setSelectionRange(len, len);
    }
  });
});

onBeforeUnmount(() => {
  if (flipCleanupTimer !== null) {
    window.clearTimeout(flipCleanupTimer);
    flipCleanupTimer = null;
  }
  window.removeEventListener("resize", handleViewportResize);
  window.visualViewport?.removeEventListener("resize", handleViewportResize);
});
</script>

<template>
  <Teleport to="body">
    <Transition name="pk-modal" appear>
      <AppModalShell
        class="dialog-mask"
        aria-label="新建条目"
        @close="emit('close')"
      >
        <div ref="cardRef" class="dialog-card">
          <div class="dialog-head">
            <h3>{{ modalTitle }}</h3>
            <button class="icon-close" title="关闭" @click="emit('close')">
              <X :size="15" />
            </button>
          </div>

          <div class="dialog-body">
            <p v-if="subtitleHint" class="modal-hint">{{ subtitleHint }}</p>

            <div v-if="canSwitchCatalogKind" class="kind-seg" role="tablist" aria-label="新建类型">
              <button
                type="button"
                role="tab"
                class="kind-seg-btn"
                :aria-selected="activeKind === 'chapter'"
                :class="{ active: activeKind === 'chapter' }"
                @click="switchCatalogKind('chapter')"
              >
                章节
              </button>
              <button
                type="button"
                role="tab"
                class="kind-seg-btn"
                :aria-selected="activeKind === 'volume'"
                :class="{ active: activeKind === 'volume' }"
                @click="switchCatalogKind('volume')"
              >
                分卷
              </button>
            </div>

            <div v-if="activeKind === 'chapter'" class="field">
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
      </AppModalShell>
    </Transition>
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
  touch-action: manipulation;
}

.dialog-card {
  width: min(420px, 100%);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  overflow: hidden;
  will-change: transform;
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

.kind-seg {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 4px;
  padding: 3px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
}

.kind-seg-btn {
  padding: 6px 8px;
  border-radius: 5px;
  font-size: 13px;
  color: var(--text-secondary);
  transition:
    background var(--transition-fast),
    color var(--transition-fast);
}

.kind-seg-btn.active {
  background: var(--bg-elevated);
  color: var(--text-primary);
  font-weight: 600;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.08);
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
  gap: 6px;
}

.field > span {
  font-size: 12px;
  font-weight: 500;
  color: var(--text-secondary);
}

.field input,
.tags-textarea {
  width: 100%;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13.5px;
  line-height: 1.5;
}

.field input:focus,
.tags-textarea:focus {
  border-color: var(--accent);
}

.tags-textarea {
  resize: vertical;
  min-height: 68px;
  font-family: inherit;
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
  padding: 3px 9px;
  border-radius: 999px;
  font-size: 11.5px;
  background: var(--accent-soft);
  color: var(--accent);
  border: 1px solid transparent;
}

.qt-chip.active {
  background: var(--accent);
  color: #ffffff;
}

.dialog-foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding: 12px 16px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
}

.btn-ghost {
  padding: 7px 14px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--text-secondary);
}

.btn-ghost:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.btn-primary {
  padding: 7px 16px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  font-weight: 500;
  background: var(--accent);
  color: #ffffff;
}

.btn-primary:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
</style>
