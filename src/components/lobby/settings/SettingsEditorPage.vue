<script setup lang="ts">
import { RotateCcw } from "@lucide/vue";
import { useUiStore, type FontPreset } from "@/stores/ui";

const ui = useUiStore();

const fontOptions: Array<{ value: FontPreset; label: string }> = [
  { value: "sans", label: "系统黑体" },
  { value: "serif", label: "思源宋体" },
  { value: "kai", label: "霞鹜文楷" },
];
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

@media (max-width: 767px) {
  .typo-grid {
    grid-template-columns: 1fr;
  }
}
</style>
