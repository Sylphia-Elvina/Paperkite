<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { RotateCcw, Trash2, Upload } from "@lucide/vue";
import { isTauriRuntime } from "@/api/tauri";
import AppRangeSlider from "@/components/common/AppRangeSlider.vue";
import type { AppSelectOption } from "@/components/common/AppSelect.vue";
import AppStateNotice from "@/components/common/AppStateNotice.vue";
import SettingsSelectRow from "@/components/lobby/settings/SettingsSelectRow.vue";
import SettingsSwitchRow from "@/components/lobby/settings/SettingsSwitchRow.vue";
import { formatDocumentContent } from "@/editor/novelFormatting";
import {
  formatBlankLineModeLabel,
  useUiStore,
  type DocumentFormattingKind,
  type FontPreset,
  type ParagraphBlankLineMode,
} from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import { formatErrorMessage } from "@/utils/error";

const emit = defineEmits<{
  (e: "busy-change", busy: boolean): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();

const fontActionBusy = ref(false);
const fontActionError = ref<string | null>(null);

const isFontBusy = computed(() => fontActionBusy.value || ui.customFontLoading);

watch(
  isFontBusy,
  (busy) => {
    emit("busy-change", busy);
  },
  { immediate: true },
);

const BASE_FONT_OPTIONS: AppSelectOption[] = [
  { value: "sans", label: "系统黑体", description: "清爽现代的无衬线字体，适合长时码字" },
  { value: "serif", label: "思源宋体", description: "典雅印刷风衬线体，层次分明" },
  { value: "kai", label: "霞鹜文楷", description: "内置离线手写风楷体，阅读温润自然" },
];

const fontOptions = computed<AppSelectOption[]>(() => {
  if (!ui.customFontInfo) {
    return BASE_FONT_OPTIONS;
  }
  return [
    ...BASE_FONT_OPTIONS,
    {
      value: "custom",
      label: "自定义字体",
      description: `当前本机字体：${ui.customFontInfo.displayName}`,
    },
  ];
});

const docKindOptions: AppSelectOption[] = [
  { value: "chapter", label: "章节" },
  { value: "outline", label: "大纲" },
  { value: "note", label: "笔记" },
];

const blankLineOptions: AppSelectOption[] = [
  { value: "none", label: "不空行", description: "正常单次换行；一键排版自动移除段落间全部空行" },
  { value: "single", label: "空一行", description: "每次换行自动空一行；一键排版统一为段间空一行" },
  { value: "multiple", label: "空多行", description: "正常单次换行，可自由留出多个空行；一键排版保留已有空行数" },
];

const activeDocKind = ref<DocumentFormattingKind>("chapter");

const activeRule = computed(() => ui.typography.docFormatting[activeDocKind.value]);

const activeDocLabel = computed(
  () => docKindOptions.find((o) => o.value === activeDocKind.value)?.label ?? "章节",
);

const fontPresetValue = computed({
  get: () => ui.typography.fontPreset,
  set: (val: string) => {
    fontActionError.value = null;
    ui.clearCustomFontError();
    ui.typography.fontPreset = val as FontPreset;
  },
});

const fontPresetDescription = computed(() => {
  if (ui.typography.fontPreset === "custom" && ui.customFontInfo) {
    return `已启用本机字体：${ui.customFontInfo.displayName}`;
  }
  return BASE_FONT_OPTIONS.find((o) => o.value === ui.typography.fontPreset)?.description ?? "";
});

function formatFontBytes(bytes: number): string {
  if (bytes >= 1024 * 1024) {
    return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
  }
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

async function handleImportCustomFont() {
  if (isFontBusy.value) return;
  fontActionBusy.value = true;
  fontActionError.value = null;
  ui.clearCustomFontError();
  try {
    const res = await ui.importCustomFont();
    if (res.imported && res.info) {
      ws.showToast(`已导入并启用自定义字体：${res.info.displayName}`);
    }
  } catch (err) {
    fontActionError.value = formatErrorMessage(err);
  } finally {
    fontActionBusy.value = false;
  }
}

async function handleClearCustomFont() {
  if (isFontBusy.value) return;
  fontActionBusy.value = true;
  fontActionError.value = null;
  ui.clearCustomFontError();
  try {
    await ui.clearCustomFont();
    ws.showToast("已删除本机自定义字体");
  } catch (err) {
    fontActionError.value = formatErrorMessage(err);
  } finally {
    fontActionBusy.value = false;
  }
}

onMounted(() => {
  if (isTauriRuntime() && !ui.customFontInitialized && !ui.customFontLoading) {
    void ui.initCustomFont({
      onFallback: (msg) => ws.showToast(msg),
    });
  }
});

function handleResetTypography() {
  fontActionError.value = null;
  ui.clearCustomFontError();
  ui.resetTypography();
}

const docKindValue = computed({
  get: () => activeDocKind.value,
  set: (val: string) => {
    activeDocKind.value = val as DocumentFormattingKind;
  },
});

const blankLineValue = computed({
  get: () => activeRule.value.paragraphBlankLine,
  set: (val: string) => {
    ui.updateDocFormatRule(activeDocKind.value, {
      paragraphBlankLine: val as ParagraphBlankLineMode,
    });
  },
});

const blankLineDescription = computed(
  () => blankLineOptions.find((o) => o.value === activeRule.value.paragraphBlankLine)?.description ?? "",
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
      <button
        type="button"
        class="btn-ghost small"
        :disabled="isFontBusy"
        @click="handleResetTypography"
      >
        <RotateCcw :size="13" />
        <span>恢复默认排版</span>
      </button>
    </div>

    <SettingsSelectRow
      v-model="fontPresetValue"
      label="正文字体"
      :description="fontPresetDescription"
      :options="fontOptions"
      :disabled="isFontBusy"
    />

    <div class="custom-font-section">
      <div class="custom-font-row">
        <div class="custom-font-copy">
          <span class="custom-font-title">导入本机字体</span>
          <span v-if="ui.customFontInfo" class="custom-font-sub" :title="ui.customFontInfo.displayName">
            {{ ui.customFontInfo.displayName }} ·
            {{ formatFontBytes(ui.customFontInfo.sizeBytes) }} ·
            {{ ui.customFontInfo.format.toUpperCase() }} · 仅存本机
          </span>
          <span v-else class="custom-font-sub">
            支持 .ttf、.otf、.woff2（≤32MB，仅存本机、不上传云端），导入后即可在正文字体中选择
          </span>
        </div>

        <div class="custom-font-actions">
          <button
            type="button"
            class="btn-outline small"
            :disabled="isFontBusy"
            @click="handleImportCustomFont"
          >
            <Upload :size="13" />
            <span>
              {{
                isFontBusy
                  ? "正在处理…"
                  : ui.customFontInfo
                    ? "更换字体"
                    : "导入字体"
              }}
            </span>
          </button>
          <button
            v-if="ui.customFontInfo"
            type="button"
            class="btn-ghost small danger-text"
            :disabled="isFontBusy"
            @click="handleClearCustomFont"
          >
            <Trash2 :size="13" />
            <span>删除</span>
          </button>
        </div>
      </div>

      <AppStateNotice
        v-if="fontActionError || ui.customFontError"
        variant="error"
        compact
        :message="fontActionError || ui.customFontError || ''"
      />
    </div>

    <div class="settings-divider" />

    <div class="typo-grid">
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
    </div>

    <div class="rule-panel">
      <SettingsSelectRow
        v-model="docKindValue"
        label="作用文档"
        description="章节、大纲与笔记分别独立生效"
        :options="docKindOptions"
      />

      <div class="settings-divider" />

      <SettingsSwitchRow
        label="首行缩进"
        description="纯视觉缩进两格，不影响正文纯文本内容"
        :model-value="activeRule.firstLineIndent"
        @update:model-value="
          ui.updateDocFormatRule(activeDocKind, {
            firstLineIndent: $event,
          })
        "
      />

      <div class="settings-divider" />

      <SettingsSelectRow
        v-model="blankLineValue"
        label="段落空行"
        :description="blankLineDescription"
        :options="blankLineOptions"
      />
    </div>
  </section>

  <section class="card preview-card">
    <div class="card-head-row preview-head-row">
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
.settings-divider {
  height: 1px;
  background: var(--border-subtle);
}

.custom-font-section {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.custom-font-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px 14px;
  flex-wrap: wrap;
}

.custom-font-copy {
  flex: 1;
  min-width: 180px;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.custom-font-title {
  font-size: 13.5px;
  font-weight: 500;
  color: var(--text-primary);
}

.custom-font-sub {
  font-size: 12px;
  line-height: 1.5;
  color: var(--text-muted);
  word-break: break-word;
}

.custom-font-actions {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.danger-text {
  color: var(--status-danger);
}

.typo-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 14px 18px;
}

.rule-panel {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.preview-card {
  gap: 12px;
}

.preview-head-row {
  flex-wrap: wrap;
  row-gap: 4px;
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
