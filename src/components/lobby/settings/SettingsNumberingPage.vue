<script setup lang="ts">
import { computed } from "vue";
import type { AppSelectOption } from "@/components/common/AppSelect.vue";
import SettingsSelectRow from "@/components/lobby/settings/SettingsSelectRow.vue";
import { useUiStore } from "@/stores/ui";
import {
  CHAPTER_STYLE_OPTIONS,
  COUNT_MODE_OPTIONS,
  VOLUME_STYLE_OPTIONS,
  formatNumberingPreview,
  type ChapterCountMode,
  type NumberingStyle,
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

const countModeOptions = computed<AppSelectOption[]>(() =>
  COUNT_MODE_OPTIONS.map((mode) => ({
    value: mode.value,
    label: mode.label,
    description: mode.desc,
  })),
);

const volumeStyleValue = computed({
  get: () => ui.numbering.volumeStyle,
  set: (val: string) => {
    ui.numbering.volumeStyle = val as NumberingStyle;
  },
});

const chapterStyleValue = computed({
  get: () => ui.numbering.chapterStyle,
  set: (val: string) => {
    ui.numbering.chapterStyle = val as NumberingStyle;
  },
});

const countModeValue = computed({
  get: () => ui.numbering.chapterCountMode,
  set: (val: string) => {
    ui.numbering.chapterCountMode = val as ChapterCountMode;
  },
});

const volumePreviewDesc = computed(
  () => `当前预览：${formatNumberingPreview("volume", ui.numbering.volumeStyle)}`,
);

const chapterPreviewDesc = computed(
  () => `当前预览：${formatNumberingPreview("chapter", ui.numbering.chapterStyle)}`,
);

const activeCountModeDesc = computed(
  () => COUNT_MODE_OPTIONS.find((m) => m.value === ui.numbering.chapterCountMode)?.desc ?? "",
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

    <div class="numbering-list">
      <SettingsSelectRow
        v-model="volumeStyleValue"
        label="分卷编号格式"
        :description="volumePreviewDesc"
        :options="volumeStyleOptions"
      />

      <div class="settings-divider" />

      <SettingsSelectRow
        v-model="chapterStyleValue"
        label="章节编号格式"
        :description="chapterPreviewDesc"
        :options="chapterStyleOptions"
      />

      <div class="settings-divider" />

      <SettingsSelectRow
        v-model="countModeValue"
        label="跨分卷章节编号"
        :description="activeCountModeDesc"
        :options="countModeOptions"
      />
    </div>
  </section>
</template>

<style scoped src="./settingsShared.css"></style>
<style scoped>
.numbering-list {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.settings-divider {
  height: 1px;
  background: var(--border-subtle);
}
</style>
