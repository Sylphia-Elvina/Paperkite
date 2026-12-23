<script setup lang="ts">
import { computed } from "vue";
import { RotateCcw } from "@lucide/vue";
import { useUiStore, type FontPreset, type ThemeMode } from "@/stores/ui";

const props = withDefaults(
  defineProps<{
    showMaxWidth?: boolean;
    compactLabels?: boolean;
  }>(),
  {
    showMaxWidth: false,
    compactLabels: false,
  },
);

const ui = useUiStore();

const fontOptions: Array<{ value: FontPreset; label: string }> = [
  { value: "sans", label: "黑体" },
  { value: "serif", label: "宋体" },
  { value: "kai", label: "文楷" },
];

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
          class="seg-btn"
          :class="{ active: ui.typography.fontPreset === opt.value }"
          @click="ui.typography.fontPreset = opt.value"
        >
          {{ opt.label }}
        </button>
      </div>
    </div>

    <label class="ctrl-group">
      <div class="ctrl-head">
        <span>字号</span>
        <strong>{{ ui.typography.fontSize }}px</strong>
      </div>
      <input v-model.number="ui.typography.fontSize" type="range" min="13" max="24" step="1" />
    </label>

    <label class="ctrl-group">
      <div class="ctrl-head">
        <span>行距</span>
        <strong>{{ ui.typography.lineHeight.toFixed(2) }}</strong>
      </div>
      <input
        v-model.number="ui.typography.lineHeight"
        type="range"
        min="1.4"
        max="2.4"
        step="0.05"
      />
    </label>

    <label class="ctrl-group">
      <div class="ctrl-head">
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

    <label v-if="showMaxWidth" class="ctrl-group">
      <div class="ctrl-head">
        <span>版心宽度</span>
        <strong>{{ ui.typography.maxWidth }}px</strong>
      </div>
      <input
        v-model.number="ui.typography.maxWidth"
        type="range"
        min="560"
        max="960"
        step="20"
      />
    </label>

    <label class="check-row">
      <input v-model="ui.typography.firstLineIndent" type="checkbox" />
      <span>首行缩进</span>
    </label>

    <label class="check-row">
      <input v-model="ui.typography.paragraphBlankLine" type="checkbox" />
      <span>段间空行</span>
    </label>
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

.check-row {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  color: var(--text-primary);
  padding-top: 4px;
}

.appearance-section.compact .check-row {
  gap: 7px;
  font-size: 12px;
  color: var(--text-secondary);
  cursor: pointer;
}
</style>
