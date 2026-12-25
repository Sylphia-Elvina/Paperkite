<script setup lang="ts">
import { computed, ref } from "vue";
import { RotateCcw } from "@lucide/vue";
import AppRangeSlider from "@/components/common/AppRangeSlider.vue";
import { formatDocumentContent } from "@/editor/novelFormatting";
import {
  formatBlankLineModeLabel,
  useUiStore,
  type DocumentFormattingKind,
  type FontPreset,
  type ParagraphBlankLineMode,
} from "@/stores/ui";

const ui = useUiStore();

const fontOptions: Array<{ value: FontPreset; label: string }> = [
  { value: "sans", label: "系统黑体" },
  { value: "serif", label: "思源宋体" },
  { value: "kai", label: "霞鹜文楷" },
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

const activeDocKind = ref<DocumentFormattingKind>("chapter");

const activeRule = computed(() => ui.typography.docFormatting[activeDocKind.value]);

const activeDocLabel = computed(
  () => docKindOptions.find((o) => o.value === activeDocKind.value)?.label ?? "章节",
);

const SAMPLE_BODY = [
  "清晨的微风拂过长街，石板路上还留着昨夜细雨的湿痕。远处钟声轻响，整座城镇在淡金色的日光里缓缓苏醒。",
  "",
  "「今天的风势正好，适合出发。」同行者合上手中的记事簿，抬头望向天际舒展的云层，语气平静而笃定。",
  "",
  "",
  "行囊早已收拾妥当，未写完的篇章也在纸页间静静等待。随着车轮向前滚动，新的旅程在晨光中正式展开。",
].join("\n");

const previewLines = computed(() =>
  formatDocumentContent(SAMPLE_BODY, activeRule.value).split("\n"),
);
</script>

<template>
  <section class="card">
    <div class="card-head-row">
      <div class="card-title">基础阅读排版</div>
      <button class="btn-ghost small" @click="ui.resetTypography()">
        <RotateCcw :size="13" />
        <span>恢复默认排版</span>
      </button>
    </div>

    <div class="typo-grid">
      <div class="typo-item full-span">
        <span class="typo-label">正文字体</span>
        <div class="seg-group">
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
      />

      <AppRangeSlider
        v-model="ui.typography.lineHeight"
        label="行距"
        :value-text="ui.typography.lineHeight.toFixed(2)"
        :min="1.4"
        :max="2.4"
        :step="0.05"
      />

      <AppRangeSlider
        v-model="ui.typography.paragraphSpacing"
        label="段距"
        :value-text="`${ui.typography.paragraphSpacing.toFixed(1)}em`"
        :min="0"
        :max="2.0"
        :step="0.1"
      />

      <AppRangeSlider
        v-model="ui.typography.maxWidth"
        label="版心宽度"
        :value-text="`${ui.typography.maxWidth}px`"
        :min="560"
        :max="960"
        :step="20"
      />
    </div>
  </section>

  <section class="card">
    <div class="card-head-row">
      <div class="card-title">文档缩进与空行</div>
      <span class="preview-meta">章节、大纲与笔记分别生效</span>
    </div>

    <div class="seg-group" role="tablist" aria-label="文档类型切换">
      <button
        v-for="opt in docKindOptions"
        :key="opt.value"
        type="button"
        role="tab"
        class="seg-btn"
        :aria-selected="activeDocKind === opt.value"
        :class="{ active: activeDocKind === opt.value }"
        @click="activeDocKind = opt.value"
      >
        {{ opt.label }}
      </button>
    </div>

    <div class="rule-panel">
      <div class="switch-row">
        <div class="switch-text">
          <span class="switch-title">首行缩进</span>
          <span class="switch-sub">纯视觉缩进两格，不影响正文纯文本内容</span>
        </div>
        <button
          type="button"
          class="pk-switch"
          role="switch"
          :aria-checked="activeRule.firstLineIndent"
          :class="{ on: activeRule.firstLineIndent }"
          @click="
            ui.updateDocFormatRule(activeDocKind, {
              firstLineIndent: !activeRule.firstLineIndent,
            })
          "
        >
          <span class="pk-switch-thumb" />
        </button>
      </div>

      <div class="typo-item">
        <div class="typo-label-row">
          <span>段落空行</span>
          <strong>{{ formatBlankLineModeLabel(activeRule.paragraphBlankLine) }}</strong>
        </div>
        <div class="seg-group" role="radiogroup" aria-label="段落空行模式">
          <button
            v-for="opt in blankLineOptions"
            :key="opt.value"
            type="button"
            class="seg-btn"
            :class="{ active: activeRule.paragraphBlankLine === opt.value }"
            @click="
              ui.updateDocFormatRule(activeDocKind, {
                paragraphBlankLine: opt.value,
              })
            "
          >
            {{ opt.label }}
          </button>
        </div>
        <p class="rule-hint">
          <template v-if="activeRule.paragraphBlankLine === 'single'">
            每次换行自动执行两次换行；一键排版统一为段间空一行。
          </template>
          <template v-else-if="activeRule.paragraphBlankLine === 'multiple'">
            正常单次换行，可自由留出多个空行；一键排版保留已有空行数。
          </template>
          <template v-else>
            正常单次换行；一键排版自动移除段落间全部空行。
          </template>
        </p>
      </div>
    </div>
  </section>

  <section class="card preview-card">
    <div class="card-head-row">
      <div class="card-title">{{ activeDocLabel }}排版示例</div>
      <span class="preview-meta">
        {{ ui.typography.fontSize }}px · 行距 {{ ui.typography.lineHeight.toFixed(2) }} ·
        {{ activeRule.firstLineIndent ? "首行缩进" : "无缩进" }} ·
        {{ formatBlankLineModeLabel(activeRule.paragraphBlankLine) }}
      </span>
    </div>

    <div class="preview-stage">
      <article
        class="preview-canvas"
        :class="{ 'visual-indent': activeRule.firstLineIndent }"
        aria-label="排版效果预览"
      >
        <div
          v-for="(line, idx) in previewLines"
          :key="idx"
          class="preview-line"
          :class="{ empty: line.length === 0 }"
        >
          {{ line || "\u00A0" }}
        </div>
      </article>
    </div>
  </section>
</template>

<style scoped src="./settingsShared.css"></style>
<style scoped>
.typo-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 14px 18px;
}

.typo-item {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.typo-item.full-span {
  grid-column: 1 / -1;
}

.typo-label-row {
  display: flex;
  justify-content: space-between;
  align-items: center;
}

.typo-label-row strong {
  color: var(--text-primary);
  font-weight: 600;
}

.seg-group {
  display: flex;
  gap: 4px;
  padding: 3px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
}

.seg-btn {
  flex: 1;
  padding: 6px 8px;
  border-radius: 4px;
  font-size: 12.5px;
  color: var(--text-secondary);
  transition:
    background var(--transition-fast),
    color var(--transition-fast);
}

.seg-btn.active {
  background: var(--bg-elevated);
  color: var(--text-primary);
  font-weight: 600;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.06);
}

.rule-panel {
  display: flex;
  flex-direction: column;
  gap: 14px;
  padding-top: 4px;
}

.switch-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.switch-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.switch-title {
  font-size: 13.5px;
  font-weight: 500;
  color: var(--text-primary);
}

.switch-sub {
  font-size: 12px;
  color: var(--text-muted);
}

.pk-switch {
  position: relative;
  width: 38px;
  height: 22px;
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
  width: 18px;
  height: 18px;
  border-radius: 50%;
  background: #ffffff;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.2);
  transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.pk-switch.on .pk-switch-thumb {
  transform: translateX(16px);
}

.rule-hint {
  margin: 0;
  font-size: 12px;
  line-height: 1.5;
  color: var(--text-muted);
}

.preview-card {
  gap: 12px;
}

.preview-meta {
  font-size: 12px;
  color: var(--text-muted);
}

.preview-stage {
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md);
  background: var(--bg-canvas);
  padding: 20px 18px;
  overflow-x: auto;
}

.preview-canvas {
  width: 100%;
  max-width: var(--editor-max-width);
  margin: 0 auto;
  font-family: var(--editor-font-family);
  font-size: var(--editor-font-size);
  line-height: var(--editor-line-height);
  color: var(--text-primary);
  word-break: break-word;
}

.preview-line {
  margin-bottom: var(--editor-paragraph-spacing);
  white-space: pre-wrap;
  text-indent: 0;
}

.preview-canvas.visual-indent .preview-line:not(.empty) {
  text-indent: 2em;
}

.preview-line:last-child {
  margin-bottom: 0;
}

@media (max-width: 767px) {
  .typo-grid {
    grid-template-columns: 1fr;
  }

  .preview-stage {
    padding: 16px 14px;
  }
}
</style>
