<script setup lang="ts">
import { computed } from "vue";
import { RotateCcw } from "@lucide/vue";
import { formatNovelContent } from "@/editor/novelFormatting";
import { useUiStore, type FontPreset } from "@/stores/ui";

const ui = useUiStore();

const fontOptions: Array<{ value: FontPreset; label: string }> = [
  { value: "sans", label: "系统黑体" },
  { value: "serif", label: "思源宋体" },
  { value: "kai", label: "霞鹜文楷" },
];

const SAMPLE_BODY = [
  "清晨的微风拂过长街，石板路上还留着昨夜细雨的湿痕。远处钟声轻响，整座城镇在淡金色的日光里缓缓苏醒。",
  "「今天的风势正好，适合出发。」同行者合上手中的记事簿，抬头望向天际舒展的云层，语气平静而笃定。",
  "行囊早已收拾妥当，未写完的篇章也在纸页间静静等待。随着车轮向前滚动，新的旅程在晨光中正式展开。",
].join("\n");

const previewLines = computed(() =>
  formatNovelContent(SAMPLE_BODY, {
    firstLineIndent: ui.typography.firstLineIndent,
    paragraphBlankLine: ui.typography.paragraphBlankLine,
  }).split("\n"),
);
</script>

<template>
  <section class="card">
    <div class="card-head-row">
      <div class="card-title">正文排版</div>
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
            class="seg-btn"
            :class="{ active: ui.typography.fontPreset === opt.value }"
            @click="ui.typography.fontPreset = opt.value"
          >
            {{ opt.label }}
          </button>
        </div>
      </div>

      <label class="typo-item">
        <div class="typo-label-row">
          <span>字号</span>
          <strong>{{ ui.typography.fontSize }}px</strong>
        </div>
        <input v-model.number="ui.typography.fontSize" type="range" min="13" max="24" step="1" />
      </label>

      <label class="typo-item">
        <div class="typo-label-row">
          <span>行距</span>
          <strong>{{ ui.typography.lineHeight.toFixed(2) }}</strong>
        </div>
        <input v-model.number="ui.typography.lineHeight" type="range" min="1.4" max="2.4" step="0.05" />
      </label>

      <label class="typo-item">
        <div class="typo-label-row">
          <span>段距</span>
          <strong>{{ ui.typography.paragraphSpacing.toFixed(1) }}em</strong>
        </div>
        <input
          v-model.number="ui.typography.paragraphSpacing"
          type="range"
          min="0"
          max="2.0"
          step="0.1"
        />
      </label>

      <label class="typo-item">
        <div class="typo-label-row">
          <span>版心宽度</span>
          <strong>{{ ui.typography.maxWidth }}px</strong>
        </div>
        <input v-model.number="ui.typography.maxWidth" type="range" min="560" max="960" step="20" />
      </label>

      <label class="typo-item checkbox-item">
        <input v-model="ui.typography.firstLineIndent" type="checkbox" />
        <span>首行缩进</span>
      </label>

      <label class="typo-item checkbox-item">
        <input v-model="ui.typography.paragraphBlankLine" type="checkbox" />
        <span>段间空行</span>
      </label>
    </div>
  </section>

  <section class="card preview-card">
    <div class="card-head-row">
      <div class="card-title">正文排版示例</div>
      <span class="preview-meta">
        {{ ui.typography.fontSize }}px · 行距 {{ ui.typography.lineHeight.toFixed(2) }} · 版心 {{ ui.typography.maxWidth }}px
      </span>
    </div>

    <div class="preview-stage">
      <article class="preview-canvas" aria-label="正文排版效果预览">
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
}

.typo-label-row strong {
  color: var(--text-primary);
  font-weight: 500;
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
}

.seg-btn.active {
  background: var(--bg-elevated);
  color: var(--text-primary);
  font-weight: 600;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.06);
}

.checkbox-item {
  flex-direction: row;
  align-items: center;
  gap: 8px;
  grid-column: 1 / -1;
  cursor: pointer;
  color: var(--text-primary);
  font-size: 13.5px;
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
