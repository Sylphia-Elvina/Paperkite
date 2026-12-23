<script setup lang="ts">
import { computed } from "vue";
import AppSelect, { type AppSelectOption } from "@/components/common/AppSelect.vue";
import { useUiStore } from "@/stores/ui";
import {
  CHAPTER_STYLE_OPTIONS,
  COUNT_MODE_OPTIONS,
  VOLUME_STYLE_OPTIONS,
  formatNumberingPreview,
} from "@/utils/numbering";

const ui = useUiStore();

const volumeStyleOptions = computed<AppSelectOption[]>(() =>
  VOLUME_STYLE_OPTIONS.map((opt) => ({
    value: opt.value,
    label: opt.label,
    hint: opt.sample,
  })),
);

const chapterStyleOptions = computed<AppSelectOption[]>(() =>
  CHAPTER_STYLE_OPTIONS.map((opt) => ({
    value: opt.value,
    label: opt.label,
    hint: opt.sample,
  })),
);
</script>

<template>
  <section class="card">
    <div>
      <div class="card-title">全局默认编号规则</div>
      <div class="card-sub">
        新建分卷或章节时自动预填序号前缀，可在各书目录栏右上角单独覆盖
      </div>
    </div>

    <div class="numbering-grid">
      <div class="field">
        <span>分卷编号格式（预览：{{ formatNumberingPreview("volume", ui.numbering.volumeStyle) }}）</span>
        <AppSelect v-model="ui.numbering.volumeStyle" :options="volumeStyleOptions" />
      </div>

      <div class="field">
        <span>章节编号格式（预览：{{ formatNumberingPreview("chapter", ui.numbering.chapterStyle) }}）</span>
        <AppSelect v-model="ui.numbering.chapterStyle" :options="chapterStyleOptions" />
      </div>
    </div>

    <div class="count-mode-row">
      <button
        v-for="mode in COUNT_MODE_OPTIONS"
        :key="mode.value"
        class="mode-card"
        :class="{ active: ui.numbering.chapterCountMode === mode.value }"
        @click="ui.numbering.chapterCountMode = mode.value"
      >
        <strong>{{ mode.label }}</strong>
        <span>{{ mode.desc }}</span>
      </button>
    </div>
  </section>
</template>

<style scoped src="./settingsShared.css"></style>
<style scoped>
.numbering-grid,
.count-mode-row {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px 16px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12px;
  color: var(--text-secondary);
}

.select-input {
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13px;
}

.mode-card {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
  text-align: left;
}

.mode-card.active {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.mode-card strong {
  font-size: 12.5px;
  color: var(--text-primary);
}

.mode-card span {
  font-size: 11.5px;
  color: var(--text-secondary);
  line-height: 1.4;
}

@media (max-width: 767px) {
  .numbering-grid,
  .count-mode-row {
    grid-template-columns: 1fr;
  }
}
</style>
