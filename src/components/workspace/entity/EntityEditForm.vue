<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Plus, X } from "@lucide/vue";
import ChipListEditor from "@/components/common/ChipListEditor.vue";
import type { SummaryField } from "@/types/models";
import {
  ENTITY_ICON_OPTIONS,
  HIGHLIGHT_COLOR_OPTIONS,
  resolveEntityIcon,
} from "@/utils/entityIcons";

const props = defineProps<{
  name: string;
  icon: string;
  colorToken: string;
  aliases: string[];
  tags: string[];
  highlightEnabled: boolean;
  summaryFields: SummaryField[];
  detailMarkdown: string;
  availableBookTags: string[];
}>();

const emit = defineEmits<{
  (e: "update:name", value: string): void;
  (e: "update:icon", value: string): void;
  (e: "update:colorToken", value: string): void;
  (e: "update:aliases", value: string[]): void;
  (e: "update:tags", value: string[]): void;
  (e: "update:highlightEnabled", value: boolean): void;
  (e: "update:detailMarkdown", value: string): void;
  (e: "add-summary-field"): void;
  (e: "remove-summary-field", index: number): void;
  (e: "change"): void;
}>();

const showIconPicker = ref(false);
const detailTextareaRef = ref<HTMLTextAreaElement | null>(null);
const nameInputRef = ref<HTMLInputElement | null>(null);
let resizeRafId: number | null = null;
let lastDetailLength = 0;
let lastDetailLines = 0;

function countLines(text: string): number {
  let lines = 1;
  for (let i = 0; i < text.length; i += 1) {
    if (text.charCodeAt(i) === 10) lines += 1;
  }
  return lines;
}

function performResizeDetailTextarea(forceReset = false) {
  const el = detailTextareaRef.value;
  if (!el) return;
  const val = el.value;
  const curLen = val.length;
  const curLines = countLines(val);
  // Reset height to auto whenever shrinking, reducing line count, or switching cards
  if (forceReset || curLen < lastDetailLength || curLines < lastDetailLines || !el.style.height) {
    el.style.height = "auto";
  }
  const nextHeight = Math.max(140, el.scrollHeight);
  const nextCss = `${nextHeight}px`;
  if (el.style.height !== nextCss) {
    el.style.height = nextCss;
  }
  lastDetailLength = curLen;
  lastDetailLines = curLines;
}

function autoResizeDetailTextarea(forceReset = false) {
  if (typeof window === "undefined" || typeof window.requestAnimationFrame !== "function") {
    performResizeDetailTextarea(forceReset);
    return;
  }
  if (resizeRafId !== null) {
    if (!forceReset) return;
    window.cancelAnimationFrame(resizeRafId);
    resizeRafId = null;
  }
  resizeRafId = window.requestAnimationFrame(() => {
    resizeRafId = null;
    performResizeDetailTextarea(forceReset);
  });
}

function selectIcon(nextIcon: string) {
  if (props.icon === nextIcon) return;
  emit("update:icon", nextIcon);
  emit("change");
}

function selectColor(nextColor: string) {
  if (props.colorToken === nextColor) return;
  emit("update:colorToken", nextColor);
  emit("change");
}

function handleNameInput(event: Event) {
  emit("update:name", (event.target as HTMLInputElement).value);
  emit("change");
}

function handleAliasesUpdate(next: string[]) {
  emit("update:aliases", next);
  emit("change");
}

function handleTagsUpdate(next: string[]) {
  emit("update:tags", next);
  emit("change");
}

function handleHighlightChange(event: Event) {
  emit("update:highlightEnabled", (event.target as HTMLInputElement).checked);
  emit("change");
}

function handleDetailInput(event: Event) {
  emit("update:detailMarkdown", (event.target as HTMLTextAreaElement).value);
  autoResizeDetailTextarea();
  emit("change");
}

function closeIconPicker() {
  showIconPicker.value = false;
}

function focusNameInput() {
  nameInputRef.value?.focus();
}

watch(
  () => props.detailMarkdown,
  () => {
    void nextTick(() => autoResizeDetailTextarea());
  },
);

watch(
  () => props.name,
  () => {
    void nextTick(() => autoResizeDetailTextarea(true));
  },
);

onMounted(() => {
  void nextTick(() => autoResizeDetailTextarea(true));
});

onBeforeUnmount(() => {
  if (resizeRafId !== null && typeof window !== "undefined") {
    window.cancelAnimationFrame(resizeRafId);
    resizeRafId = null;
  }
  lastDetailLength = 0;
  lastDetailLines = 0;
});

defineExpose({
  closeIconPicker,
  focusNameInput,
  autoResizeDetailTextarea,
});
</script>

<template>
  <!-- Basic Information Card -->
  <section class="section-box">
    <div class="section-head">
      <span>基本信息</span>
    </div>

    <div class="name-icon-row">
      <div class="icon-picker-wrap" @click.stop>
        <span class="field-lbl">图标</span>
        <button
          type="button"
          class="icon-trigger-btn pk-entity-tone"
          :class="`tone-${colorToken || 'character'}`"
          title="选择设定图标与配色"
          @click="showIconPicker = !showIconPicker"
        >
          <component :is="resolveEntityIcon(icon)" :size="18" />
        </button>

        <div v-if="showIconPicker" class="icon-popover">
          <div class="pop-sub-title">选择图标</div>
          <div class="icon-grid">
            <button
              v-for="opt in ENTITY_ICON_OPTIONS"
              :key="opt.id"
              type="button"
              class="icon-opt"
              :class="{ active: icon === opt.id }"
              :title="opt.label"
              @click="selectIcon(opt.id)"
            >
              <component :is="opt.component" :size="16" />
            </button>
          </div>
          <div class="pop-sub-title color-title">高亮色调</div>
          <div class="color-row">
            <button
              v-for="c in HIGHLIGHT_COLOR_OPTIONS"
              :key="c.token"
              type="button"
              class="color-dot-btn"
              :class="{ active: colorToken === c.token }"
              :title="c.label"
              @click="selectColor(c.token)"
            >
              <span class="c-dot" :style="{ background: c.swatch }" />
              <span>{{ c.label }}</span>
            </button>
          </div>
        </div>
      </div>

      <label class="field flex-1">
        <span>主设定名</span>
        <input
          ref="nameInputRef"
          :value="name"
          type="text"
          placeholder="输入主设定名称"
          @input="handleNameInput"
        />
      </label>
    </div>

    <div class="meta-grid">
      <div class="field">
        <span>别名</span>
        <ChipListEditor
          :model-value="aliases"
          variant="alias"
          empty-placeholder="添加别名"
          editor-placeholder="每行输入一个别名"
          popover-title="编辑别名"
          @update:model-value="handleAliasesUpdate"
        />
      </div>

      <div class="field">
        <span>标签</span>
        <ChipListEditor
          :model-value="tags"
          variant="tag"
          empty-placeholder="添加标签"
          editor-placeholder="每行输入一个标签"
          popover-title="编辑标签"
          :suggestions="availableBookTags"
          @update:model-value="handleTagsUpdate"
        />
      </div>
    </div>

    <label class="check-field">
      <input :checked="highlightEnabled" type="checkbox" @change="handleHighlightChange" />
      <span>在正文和大纲中高亮</span>
    </label>
  </section>

  <!-- Hover Card Summary Fields -->
  <section class="section-box">
    <div class="section-head">
      <span>悬浮卡摘要字段</span>
      <button type="button" class="btn-text" @click="emit('add-summary-field')">
        <Plus :size="13" />
        <span>添加字段</span>
      </button>
    </div>
    <div class="kv-list">
      <div v-for="(field, idx) in summaryFields" :key="idx" class="kv-row">
        <input
          v-model="field.label"
          class="kv-k"
          type="text"
          placeholder="字段名"
          @input="emit('change')"
        />
        <input
          v-model="field.value"
          class="kv-v"
          type="text"
          placeholder="内容摘要"
          @input="emit('change')"
        />
        <button
          type="button"
          class="kv-del"
          title="移除字段"
          @click="emit('remove-summary-field', idx)"
        >
          <X :size="13" />
        </button>
      </div>
    </div>
  </section>

  <!-- Detail Markdown Editor -->
  <section class="section-box">
    <div class="section-head">
      <span>详细设定（支持 Markdown）</span>
    </div>

    <textarea
      ref="detailTextareaRef"
      :value="detailMarkdown"
      class="detail-area"
      placeholder="使用 Markdown 撰写详细设定内容……"
      @input="handleDetailInput"
    />
  </section>
</template>

<style scoped>
.section-box {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 15px 16px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-subtle);
  background: var(--bg-elevated);
}

.section-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-secondary);
}

.name-icon-row {
  display: flex;
  align-items: flex-end;
  gap: 12px;
}

.icon-picker-wrap {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 5px;
  flex-shrink: 0;
}

.field-lbl {
  font-size: 12px;
  color: var(--text-secondary);
}

.icon-trigger-btn {
  width: 38px;
  height: 36px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

@media (hover: hover) and (pointer: fine) {
  .icon-trigger-btn:hover {
    border-color: var(--accent);
  }
}

.icon-popover {
  position: absolute;
  top: 66px;
  left: 0;
  z-index: 60;
  width: 268px;
  padding: 12px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-popover);
}

.pop-sub-title {
  font-size: 11.5px;
  font-weight: 600;
  color: var(--text-muted);
  margin-bottom: 8px;
}

.color-title {
  margin-top: 10px;
}

.icon-grid {
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  gap: 5px;
}

.icon-opt {
  height: 34px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  border: 1px solid transparent;
}

@media (hover: hover) and (pointer: fine) {
  .icon-opt:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.icon-opt.active {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
}

.color-row {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.color-dot-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 4px 8px;
  border-radius: 999px;
  font-size: 11.5px;
  color: var(--text-secondary);
  border: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
}

.color-dot-btn.active {
  border-color: var(--accent);
  background: var(--accent-soft);
  color: var(--text-primary);
  font-weight: 500;
}

.c-dot {
  width: 9px;
  height: 9px;
  border-radius: 50%;
}

.flex-1 {
  flex: 1;
  min-width: 0;
}

.meta-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px 14px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 12px;
  color: var(--text-secondary);
}

.field input[type="text"] {
  height: 36px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13.5px;
}

.field input[type="text"]:focus {
  outline: none;
  border-color: var(--accent);
}

.check-field {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  color: var(--text-primary);
  cursor: pointer;
  width: fit-content;
}

.btn-text {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
  color: var(--accent);
  padding: 3px 6px;
  border-radius: var(--radius-sm);
}

@media (hover: hover) and (pointer: fine) {
  .btn-text:hover {
    background: var(--accent-soft);
  }
}

.kv-list {
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.kv-row {
  display: flex;
  gap: 8px;
  align-items: center;
}

.kv-k {
  width: 130px;
  padding: 7px 9px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  font-size: 12.5px;
  color: var(--text-primary);
}

.kv-v {
  flex: 1;
  min-width: 0;
  padding: 7px 9px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  font-size: 12.5px;
  color: var(--text-primary);
}

.kv-del {
  width: 26px;
  height: 26px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
}

@media (hover: hover) and (pointer: fine) {
  .kv-del:hover {
    background: var(--bg-hover);
    color: var(--status-danger);
  }
}

.detail-area {
  width: 100%;
  min-height: 140px;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 14px;
  line-height: 1.75;
  resize: none;
  overflow: hidden;
}

.detail-area:focus {
  outline: none;
  border-color: var(--accent);
}

@media (max-width: 767px) {
  .meta-grid {
    grid-template-columns: 1fr;
  }

  .kv-k {
    width: 96px;
    min-width: 0;
  }
}
</style>
