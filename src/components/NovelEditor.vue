<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import { getActivePinia } from "pinia";
import { useWorkspaceStore } from "@/stores/workspace";
import {
  createNovelEditor,
  type NovelEditorHandle,
  type NovelEditorVariant,
} from "@/editor/createEditor";
import type { EntityCursorPayload, EntityHoverPayload } from "@/editor/entityHighlight";
import { EntityMatcher } from "@/editor/entityMatcher";
import type {
  DocumentFormatRule,
  NovelFormatOptions,
  ParagraphBlankLineMode,
} from "@/editor/novelFormatting";
import {
  DEFAULT_PRIVACY_EDITOR_CONFIG,
  type PrivacyEditorConfig,
} from "@/editor/privacyMode";

const props = withDefaults(
  defineProps<{
    modelValue: string;
    docKey?: string;
    placeholder?: string;
    readonly?: boolean;
    pureMode?: boolean;
    privacyConfig?: PrivacyEditorConfig;
    firstLineIndent?: boolean;
    paragraphBlankLine?: ParagraphBlankLineMode | boolean;
    formatRule?: DocumentFormatRule;
    variant?: NovelEditorVariant;
    entityMatcher?: EntityMatcher;
  }>(),
  {
    placeholder: "在这里开始书写你的故事……",
    readonly: false,
    pureMode: false,
    firstLineIndent: false,
    paragraphBlankLine: "none",
    variant: "novel",
  },
);

const emit = defineEmits<{
  (e: "update:modelValue", value: string): void;
  (e: "historyChange", state: { canUndo: boolean; canRedo: boolean }): void;
  (e: "entityHover", payload: EntityHoverPayload | null): void;
  (e: "entityCursorHit", payload: EntityCursorPayload | null): void;
}>();

const containerRef = ref<HTMLElement | null>(null);
let handle: NovelEditorHandle | null = null;
let unregisterInputFlusher: (() => void) | null = null;

onMounted(() => {
  if (!containerRef.value) return;
  handle = createNovelEditor({
    parent: containerRef.value,
    initialDoc: props.modelValue,
    placeholderText: props.placeholder,
    readonly: props.readonly,
    pureMode: props.pureMode,
    privacyConfig: props.privacyConfig ?? DEFAULT_PRIVACY_EDITOR_CONFIG,
    firstLineIndent: props.formatRule ? props.formatRule.firstLineIndent : props.firstLineIndent,
    paragraphBlankLine: props.formatRule
      ? props.formatRule.paragraphBlankLine
      : props.paragraphBlankLine,
    variant: props.variant,
    entityMatcher: props.entityMatcher,
    onChange: (next) => emit("update:modelValue", next),
    onHistoryChange: (st) => emit("historyChange", st),
    onEntityHover: (payload) => emit("entityHover", payload),
    onEntityCursorHit: (payload) => emit("entityCursorHit", payload),
  });
  if (getActivePinia()) {
    const ws = useWorkspaceStore();
    unregisterInputFlusher = ws.registerEditorInputFlusher(
      () => {
        handle?.flushPendingChange();
      },
      {
        getDocKey: () => props.docKey ?? null,
      },
    );
  }
});

watch(
  () => props.placeholder,
  (next) => {
    handle?.setPlaceholderText(next);
  },
);

watch(
  () => props.readonly,
  (next) => {
    handle?.setReadonly(next);
  },
);

watch(
  () => props.docKey,
  () => {
    handle?.resetDocument(props.modelValue);
  },
);

watch(
  () => props.modelValue,
  (next) => {
    if (handle && handle.getContent() !== next) {
      handle.setContent(next);
    }
  },
);

watch(
  () => props.pureMode,
  (pure) => {
    handle?.setPureMode(pure);
  },
);

watch(
  () => props.privacyConfig,
  (cfg) => {
    handle?.setPrivacyConfig(cfg ?? DEFAULT_PRIVACY_EDITOR_CONFIG);
  },
  { deep: true },
);

watch(
  () => props.formatRule,
  (rule) => {
    if (rule) {
      handle?.setFormatRule(rule);
    }
  },
  { deep: true },
);

watch(
  () => props.firstLineIndent,
  (enabled) => {
    if (!props.formatRule) {
      handle?.setFirstLineIndent(enabled);
    }
  },
);

watch(
  () => props.paragraphBlankLine,
  (mode) => {
    if (!props.formatRule) {
      handle?.setParagraphBlankLine(mode);
    }
  },
);

watch(
  () => props.entityMatcher,
  (matcher) => {
    if (matcher) {
      handle?.setEntityMatcher(matcher);
    }
  },
);

onBeforeUnmount(() => {
  handle?.flushPendingChange();
  unregisterInputFlusher?.();
  unregisterInputFlusher = null;
  handle?.destroy();
  handle = null;
});

function insertSnippet(snippet: string, cursorOffsetFromEnd = 0) {
  handle?.insertText(snippet, cursorOffsetFromEnd);
}

function undo() {
  return handle?.undo() ?? false;
}

function redo() {
  return handle?.redo() ?? false;
}

function handleHostMouseDown(event: MouseEvent) {
  if (!handle || props.readonly) return;
  const target = event.target as HTMLElement | null;
  if (
    target === containerRef.value ||
    target?.classList.contains("cm-scroller") ||
    target?.classList.contains("cm-editor")
  ) {
    event.preventDefault();
    const docLen = handle.view.state.doc.length;
    handle.view.dispatch({ selection: { anchor: docLen } });
    handle.focus();
  }
}

function formatContent(options: NovelFormatOptions) {
  return handle?.formatContent(options) ?? false;
}

function focus() {
  handle?.focus();
}

function flushPendingChange() {
  handle?.flushPendingChange();
}

defineExpose({
  insertSnippet,
  formatContent,
  flushPendingChange,
  undo,
  redo,
  focus,
});
</script>

<template>
  <div
    ref="containerRef"
    class="novel-editor-host"
    :class="`variant-${variant}`"
    @mousedown="handleHostMouseDown"
  />
</template>

<style scoped>
.novel-editor-host.variant-novel {
  flex: 1 0 auto;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.novel-editor-host.variant-outline,
.novel-editor-host.variant-note {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.novel-editor-host.variant-compact {
  width: 100%;
  display: block;
}
</style>
