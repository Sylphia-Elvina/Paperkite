<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { RotateCcw } from "@lucide/vue";
import AppRangeSlider from "@/components/common/AppRangeSlider.vue";
import {
  useUiStore,
  type DocumentFormattingKind,
  type FontPreset,
  type ParagraphBlankLineMode,
  type ThemeMode,
} from "@/stores/ui";

const props = withDefaults(
  defineProps<{
    showMaxWidth?: boolean;
    compactLabels?: boolean;
    docKind?: DocumentFormattingKind;
  }>(),
  {
    showMaxWidth: false,
    compactLabels: false,
    docKind: "chapter",
  },
);

const ui = useUiStore();

const fontOptions: Array<{ value: FontPreset; label: string }> = [
  { value: "sans", label: "黑体" },
  { value: "serif", label: "宋体" },
  { value: "kai", label: "文楷" },
];

const docKindOptions: Array<{ value: DocumentFormattingKind; label: string }> = [
  { value: "chapter", label: "章节" },
  { value: "outline", label: "大纲" },
  { value: "note", label: "笔记" },
];

const blankLineOptions: Array<{ value: ParagraphBlankLineMode; label: string }> = [
  { value: "none", label: "不空行" },
  { value: "single", label: "空一行" },
  { value: "multiple", label: "空多行" },
];

const selectedDocKind = ref<DocumentFormattingKind>(props.docKind);

watch(
  () => props.docKind,
  (next) => {
    selectedDocKind.value = next;
  },
);

const activeRule = computed(() => ui.typography.docFormatting[selectedDocKind.value]);

const themeOptions = computed<Array<{ value: ThemeMode; label: string }>>(() =>
  props.compactLabels
    ? [
        { value: "light", label: "纯白" },
        { value: "paper", label: "暖纸" },
        { value: "dark", label: "暗黑" },
      ]
    : [
        { value: "light", label: "极简纯白" },
        { value: "paper", label: "护眼暖纸" },
        { value: "dark", label: "深灰暗黑" },
      ],
);
</script>

<template>
  <div class="appearance-section" :class="{ compact: compactLabels }">
    <div v-if="compactLabels" class="block-head">
      <span>外观与排版</span>
      <button class="reset-link" title="恢复默认排版" @click="ui.resetTypography()">
        <RotateCcw :size="12" />
        <span>重置</span>
      </button>
    </div>

    <div class="ctrl-group">
      <div v-if="!compactLabels" class="ctrl-head">
        <span>主题</span>
        <button class="reset-link" @click="ui.resetTypography()">
          <RotateCcw :size="12" />
          <span>恢复默认</span>
        </button>
      </div>
      <span v-else class="ctrl-lbl">主题</span>

      <div class="seg-row">
        <button
          v-for="opt in themeOptions"
          :key="opt.value"
          type="button"
          class="seg-btn"
          :class="{ active: ui.theme === opt.value }"
          @click="ui.setTheme(opt.value)"
        >
          {{ opt.label }}
        </button>
      </div>
    </div>

    <div class="ctrl-group">
      <span class="ctrl-lbl">正文字体</span>
      <div class="seg-row">
        <button
          v-for="opt in fontOptions"
          :key="opt.value"
          type="button"
          class="seg-btn"
          :class="{ active: ui.typography.fontPreset === opt.value }"
          @click="ui.typography.fontPreset = opt.value"
        >
          {{ opt.label }}
        </button>
      </div>
    </div>

    <AppRangeSlider
      v-model="ui.typography.fontSize"
      label="字号"
      :value-text="`${ui.typography.fontSize}px`"
      :min="13"
      :max="24"
      :step="1"
      :compact="compactLabels"
    />

    <AppRangeSlider
      v-model="ui.typography.lineHeight"
      label="行距"
      :value-text="ui.typography.lineHeight.toFixed(2)"
      :min="1.4"
      :max="2.4"
      :step="0.05"
      :compact="compactLabels"
    />

    <AppRangeSlider
      v-model="ui.typography.paragraphSpacing"
      label="段距"
      :value-text="`${ui.typography.paragraphSpacing.toFixed(1)}em`"
      :min="0"
      :max="2.0"
      :step="0.1"
      :compact="compactLabels"
    />

    <AppRangeSlider
      v-if="showMaxWidth"
      v-model="ui.typography.maxWidth"
      label="版心宽度"
      :value-text="`${ui.typography.maxWidth}px`"
      :min="560"
      :max="960"
      :step="20"
      :compact="compactLabels"
    />

    <div class="format-rules-box">
      <div class="ctrl-group">
        <span class="ctrl-lbl">缩进与空行</span>
        <div class="seg-row" role="tablist" aria-label="文档类型">
          <button
            v-for="opt in docKindOptions"
            :key="opt.value"
            type="button"
            role="tab"
            class="seg-btn"
            :aria-selected="selectedDocKind === opt.value"
            :class="{ active: selectedDocKind === opt.value }"
            @click="selectedDocKind = opt.value"
          >
            {{ opt.label }}
          </button>
        </div>
      </div>

      <div class="switch-row">
        <span class="switch-lbl">首行缩进</span>
        <button
          type="button"
          class="pk-switch"
          role="switch"
          :aria-checked="activeRule.firstLineIndent"
          :class="{ on: activeRule.firstLineIndent }"
          @click="
            ui.updateDocFormatRule(selectedDocKind, {
              firstLineIndent: !activeRule.firstLineIndent,
            })
          "
        >
          <span class="pk-switch-thumb" />
        </button>
      </div>

      <div class="ctrl-group">
        <span class="ctrl-lbl">段落空行</span>
        <div class="seg-row" role="radiogroup" aria-label="段落空行">
          <button
            v-for="opt in blankLineOptions"
            :key="opt.value"
            type="button"
            class="seg-btn"
            :class="{ active: activeRule.paragraphBlankLine === opt.value }"
            @click="
              ui.updateDocFormatRule(selectedDocKind, {
                paragraphBlankLine: opt.value,
              })
            "
          >
            {{ opt.label }}
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.appearance-section {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.appearance-section.compact {
  gap: 12px;
}

.block-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.ctrl-group {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.appearance-section.compact .ctrl-group {
  gap: 5px;
  font-size: 12px;
}

.ctrl-lbl {
  font-size: 12.5px;
  color: var(--text-secondary);
}

.appearance-section.compact .ctrl-lbl {
  font-size: 12px;
}

.ctrl-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.ctrl-head strong {
  color: var(--text-primary);
  font-weight: 600;
}

.appearance-section.compact .ctrl-head strong {
  font-weight: 500;
}

.reset-link {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
  color: var(--accent);
}

.appearance-section.compact .reset-link {
  gap: 3px;
  font-size: 11.5px;
  color: var(--text-muted);
}

.appearance-section.compact .reset-link:hover {
  color: var(--accent);
}

.seg-row {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 4px;
  padding: 3px;
  border-radius: var(--radius-sm);
  background: var(--bg-card);
}

.seg-btn {
  padding: 7px 4px;
  border-radius: 5px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.appearance-section.compact .seg-btn {
  padding: 5px 4px;
  border-radius: 4px;
  font-size: 11.5px;
}

.seg-btn.active {
  background: var(--bg-elevated);
  color: var(--text-primary);
  font-weight: 600;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.08);
}

.appearance-section.compact .seg-btn.active {
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.06);
}

.format-rules-box {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding-top: 10px;
  border-top: 1px solid var(--border-subtle);
  font-size: 12.5px;
  color: var(--text-secondary);
}

.appearance-section.compact .format-rules-box {
  gap: 9px;
  font-size: 12px;
}

.switch-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.switch-lbl {
  font-size: 13px;
  color: var(--text-primary);
}

.appearance-section.compact .switch-lbl {
  font-size: 12.5px;
}

.pk-switch {
  position: relative;
  width: 36px;
  height: 20px;
  border-radius: 999px;
  background: var(--border-strong);
  flex-shrink: 0;
  transition: background var(--transition-fast);
}

.pk-switch.on {
  background: var(--accent);
}

.pk-switch-thumb {
  position: absolute;
  top: 2px;
  left: 2px;
  width: 16px;
  height: 16px;
  border-radius: 50%;
  background: #ffffff;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.2);
  transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.pk-switch.on .pk-switch-thumb {
  transform: translateX(16px);
}
</style>
