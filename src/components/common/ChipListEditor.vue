<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import { X } from "@lucide/vue";
import { joinLineList, parseLineList } from "@/utils/tags";

const props = withDefaults(
  defineProps<{
    modelValue: string[];
    variant?: "tag" | "alias";
    emptyPlaceholder?: string;
    editorPlaceholder?: string;
    popoverTitle?: string;
    suggestions?: string[];
  }>(),
  {
    variant: "tag",
    emptyPlaceholder: "添加标签",
    editorPlaceholder: "每行输入一项",
    popoverTitle: "",
    suggestions: () => [],
  },
);

const emit = defineEmits<{
  (e: "update:modelValue", value: string[]): void;
}>();

const triggerRef = ref<HTMLElement | null>(null);
const popoverRef = ref<HTMLElement | null>(null);
const textareaRef = ref<HTMLTextAreaElement | null>(null);
const isOpen = ref(false);
const draftText = ref("");
const popoverStyle = ref<Record<string, string>>({});

const resolvedTitle = computed(
  () => props.popoverTitle || (props.variant === "alias" ? "编辑别名" : "编辑标签"),
);

const currentSet = computed(() => new Set(props.modelValue));

function arraysEqual(a: string[], b: string[]): boolean {
  if (a.length !== b.length) return false;
  for (let i = 0; i < a.length; i += 1) {
    if (a[i] !== b[i]) return false;
  }
  return true;
}

function updatePopoverPosition() {
  const trigger = triggerRef.value;
  if (!trigger) return;
  const rect = trigger.getBoundingClientRect();
  const margin = 12;
  const width = Math.min(340, Math.max(240, window.innerWidth - margin * 2));
  let left = rect.left;
  if (left + width > window.innerWidth - margin) {
    left = Math.max(margin, window.innerWidth - width - margin);
  }
  const estimatedHeight = props.suggestions.length > 0 ? 230 : 168;
  const spaceBelow = window.innerHeight - rect.bottom - margin;
  const openAbove = spaceBelow < estimatedHeight && rect.top > spaceBelow;

  if (openAbove) {
    popoverStyle.value = {
      left: `${Math.round(left)}px`,
      bottom: `${Math.round(window.innerHeight - rect.top + 6)}px`,
      width: `${Math.round(width)}px`,
    };
  } else {
    popoverStyle.value = {
      left: `${Math.round(left)}px`,
      top: `${Math.round(rect.bottom + 6)}px`,
      width: `${Math.round(width)}px`,
    };
  }
}

function openEditor() {
  if (isOpen.value) {
    void nextTick(() => textareaRef.value?.focus());
    return;
  }
  draftText.value = joinLineList(props.modelValue);
  isOpen.value = true;
  updatePopoverPosition();
  bindGlobalListeners();
  void nextTick(() => {
    updatePopoverPosition();
    const el = textareaRef.value;
    if (el) {
      el.focus();
      const len = el.value.length;
      el.setSelectionRange(len, len);
    }
  });
}

function closeEditor() {
  if (!isOpen.value) return;
  isOpen.value = false;
  unbindGlobalListeners();
}

function handleTextInput() {
  const next = parseLineList(draftText.value);
  if (!arraysEqual(next, props.modelValue)) {
    emit("update:modelValue", next);
  }
}

function toggleSuggestion(item: string) {
  const list = parseLineList(draftText.value);
  const idx = list.indexOf(item);
  if (idx >= 0) {
    list.splice(idx, 1);
  } else {
    list.push(item);
  }
  draftText.value = joinLineList(list);
  emit("update:modelValue", list);
  void nextTick(() => textareaRef.value?.focus());
}

function handleDocumentPointerDown(event: PointerEvent) {
  const target = event.target as Node | null;
  if (!target) return;
  if (popoverRef.value?.contains(target)) return;
  if (triggerRef.value?.contains(target)) return;
  closeEditor();
}

function handleWindowKeyDown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopPropagation();
    event.stopImmediatePropagation();
    closeEditor();
  }
}

function handleViewportChange() {
  if (isOpen.value) {
    updatePopoverPosition();
  }
}

function bindGlobalListeners() {
  window.addEventListener("pointerdown", handleDocumentPointerDown, true);
  window.addEventListener("keydown", handleWindowKeyDown, true);
  window.addEventListener("resize", handleViewportChange);
  window.addEventListener("scroll", handleViewportChange, true);
}

function unbindGlobalListeners() {
  window.removeEventListener("pointerdown", handleDocumentPointerDown, true);
  window.removeEventListener("keydown", handleWindowKeyDown, true);
  window.removeEventListener("resize", handleViewportChange);
  window.removeEventListener("scroll", handleViewportChange, true);
}

watch(
  () => props.modelValue,
  (next) => {
    if (!isOpen.value) return;
    if (!arraysEqual(parseLineList(draftText.value), next)) {
      draftText.value = joinLineList(next);
    }
  },
);

onBeforeUnmount(() => {
  unbindGlobalListeners();
});
</script>

<template>
  <div ref="triggerRef" class="chip-editor-trigger" :class="{ open: isOpen }">
    <template v-if="modelValue.length > 0">
      <button
        v-for="item in modelValue"
        :key="item"
        type="button"
        class="chip-item"
        :class="`variant-${variant}`"
        :title="`点击${resolvedTitle}`"
        @click.stop="openEditor"
      >
        {{ item }}
      </button>
    </template>
    <button
      v-else
      type="button"
      class="chip-placeholder"
      :class="`variant-${variant}`"
      @click.stop="openEditor"
    >
      {{ emptyPlaceholder }}
    </button>

    <Teleport to="body">
      <div
        v-if="isOpen"
        ref="popoverRef"
        class="chip-popover"
        :style="popoverStyle"
        @click.stop
      >
        <div class="chip-popover-head">
          <div class="chip-popover-title-wrap">
            <span class="chip-popover-title">{{ resolvedTitle }}</span>
            <span class="chip-popover-hint">每行一项</span>
          </div>
          <button
            type="button"
            class="chip-popover-close"
            title="完成编辑"
            @click="closeEditor"
          >
            <X :size="14" />
          </button>
        </div>

        <textarea
          ref="textareaRef"
          v-model="draftText"
          class="chip-popover-textarea"
          rows="4"
          :placeholder="editorPlaceholder"
          @input="handleTextInput"
        />

        <div v-if="suggestions.length > 0" class="chip-suggestions">
          <span class="chip-suggestions-lbl">已有标签</span>
          <div class="chip-suggestions-list">
            <button
              v-for="s in suggestions"
              :key="s"
              type="button"
              class="suggestion-chip"
              :class="{ active: currentSet.has(s) }"
              @click="toggleSuggestion(s)"
            >
              {{ s }}
            </button>
          </div>
        </div>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.chip-editor-trigger {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
  min-height: 26px;
}

.chip-item {
  display: inline-flex;
  align-items: center;
  max-width: 100%;
  line-height: 1.4;
  font-size: 12px;
  cursor: pointer;
  transition:
    background var(--transition-fast),
    border-color var(--transition-fast),
    color var(--transition-fast);
}

.chip-item.variant-tag {
  padding: 2px 10px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
  border: 1px solid color-mix(in srgb, var(--accent) 22%, transparent);
  font-weight: 500;
}

@media (hover: hover) and (pointer: fine) {
  .chip-item.variant-tag:hover {
    border-color: var(--accent);
  }
}

.chip-item.variant-alias {
  padding: 2px 8px;
  border-radius: 5px;
  background: var(--bg-subtle);
  color: var(--text-secondary);
  border: 1px solid var(--border-subtle);
}

@media (hover: hover) and (pointer: fine) {
  .chip-item.variant-alias:hover {
    background: var(--bg-hover);
    border-color: var(--border-strong);
    color: var(--text-primary);
  }
}

.chip-placeholder {
  display: inline-flex;
  align-items: center;
  line-height: 1.4;
  font-size: 12px;
  color: var(--text-muted);
  background: transparent;
  border: 1px dashed var(--border-strong);
  cursor: pointer;
  opacity: 0.78;
  transition:
    opacity var(--transition-fast),
    border-color var(--transition-fast),
    color var(--transition-fast),
    background var(--transition-fast);
}

.chip-placeholder.variant-tag {
  padding: 2px 10px;
  border-radius: 999px;
}

.chip-placeholder.variant-alias {
  padding: 2px 8px;
  border-radius: 5px;
}

@media (hover: hover) and (pointer: fine) {
  .chip-placeholder:hover {
    opacity: 1;
    color: var(--text-secondary);
    border-color: var(--accent);
    background: var(--bg-subtle);
  }
}

.chip-popover {
  position: fixed;
  z-index: 280;
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md);
  box-shadow: var(--shadow-popover);
  padding: 10px 12px 12px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.chip-popover-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.chip-popover-title-wrap {
  display: flex;
  align-items: baseline;
  gap: 6px;
}

.chip-popover-title {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.chip-popover-hint {
  font-size: 11px;
  color: var(--text-muted);
}

.chip-popover-close {
  width: 24px;
  height: 24px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
}

@media (hover: hover) and (pointer: fine) {
  .chip-popover-close:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.chip-popover-textarea {
  width: 100%;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
  color: var(--text-primary);
  font-size: 13px;
  line-height: 1.6;
  resize: vertical;
  min-height: 82px;
}

.chip-popover-textarea:focus {
  outline: none;
  border-color: var(--accent);
  background: var(--bg-canvas);
}

.chip-suggestions {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding-top: 2px;
}

.chip-suggestions-lbl {
  font-size: 11px;
  color: var(--text-muted);
}

.chip-suggestions-list {
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  max-height: 96px;
  overflow-y: auto;
}

.suggestion-chip {
  padding: 2px 9px;
  border-radius: 999px;
  font-size: 11.5px;
  background: var(--bg-subtle);
  color: var(--text-secondary);
  border: 1px solid transparent;
  transition: background var(--transition-fast), color var(--transition-fast), border-color var(--transition-fast);
}

@media (hover: hover) and (pointer: fine) {
  .suggestion-chip:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.suggestion-chip.active {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
  font-weight: 600;
}
</style>
