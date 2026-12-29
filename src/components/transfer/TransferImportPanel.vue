<script setup lang="ts">
import { ref } from "vue";
import { Archive, FileArchive, FileText, FolderOpen, X } from "@lucide/vue";
import AppSelect, { type AppSelectOption } from "@/components/common/AppSelect.vue";
import TransferPreviewList from "@/components/transfer/TransferPreviewList.vue";
import type { TransferDialogRequest } from "@/stores/modalLauncher";
import type {
  ImportBookBundlePreview,
  ImportChapterPreview,
  ImportConflictStrategy,
  ImportEntityPreview,
  ImportNotePreview,
  ImportOutlinePreview,
} from "@/types/models";
import { CONFLICT_STRATEGY_OPTIONS, isStructuredImportMode } from "@/utils/transferHelpers";

withDefaults(
  defineProps<{
    mode: TransferDialogRequest["mode"];
    fileAccept: string;
    supportsNativeBundlePicker?: boolean;
    isBundleSelected: boolean;
    zipFilename: string;
    importFilename: string | null;
    bundlePreview: ImportBookBundlePreview | null;
    bundleIncludeEntities: boolean;
    bundleIncludeOutlines: boolean;
    bundleIncludeNotes: boolean;
    bundleIncludeCover: boolean;
    importTitle: string;
    importVolumeId: string;
    volumeOptions: AppSelectOption[];
    importStrategy: ImportConflictStrategy;
    importPattern: string;
    importRawText: string;
    previewing: boolean;
    disabled?: boolean;
    chapterPreviews: ImportChapterPreview[];
    entityPreviews: ImportEntityPreview[];
    outlinePreviews: ImportOutlinePreview[];
    notePreviews: ImportNotePreview[];
  }>(),
  {
    disabled: false,
  },
);

const emit = defineEmits<{
  (e: "file-picked", event: Event): void;
  (e: "pick-native-bundle"): void;
  (e: "clear-bundle"): void;
  (e: "run-preview"): void;
  (e: "update:bundleIncludeEntities", value: boolean): void;
  (e: "update:bundleIncludeOutlines", value: boolean): void;
  (e: "update:bundleIncludeNotes", value: boolean): void;
  (e: "update:bundleIncludeCover", value: boolean): void;
  (e: "update:importTitle", value: string): void;
  (e: "update:importVolumeId", value: string): void;
  (e: "update:importStrategy", value: ImportConflictStrategy): void;
  (e: "update:importPattern", value: string): void;
  (e: "update:importRawText", value: string): void;
}>();

const fileInputRef = ref<HTMLInputElement | null>(null);

function isChecked(event: Event): boolean {
  return (event.target as HTMLInputElement).checked;
}

function getInputValue(event: Event): string {
  return (event.target as HTMLInputElement | HTMLTextAreaElement).value;
}
</script>

<template>
  <input
    ref="fileInputRef"
    type="file"
    :accept="fileAccept"
    :multiple="mode !== 'import-book' && mode !== 'import-chapters'"
    :disabled="disabled"
    class="hidden-input"
    @change="emit('file-picked', $event)"
  />

  <div class="td-pick-row">
    <button
      v-if="mode === 'import-book' && supportsNativeBundlePicker"
      type="button"
      class="td-btn-outline"
      :disabled="disabled"
      @click="emit('pick-native-bundle')"
    >
      <FileArchive :size="14" />
      <span>选择 .zip 书包</span>
    </button>
    <button type="button" class="td-btn-outline" :disabled="disabled" @click="fileInputRef?.click()">
      <FolderOpen :size="14" />
      <span>{{
        mode === "import-book"
          ? supportsNativeBundlePicker
            ? "选择本地文本"
            : "选择本地文本或 .zip 书包"
          : "选择本地文件"
      }}</span>
    </button>
    <span v-if="zipFilename" class="td-file-tag">
      <FileArchive :size="13" />
      <span>{{ zipFilename }}</span>
      <button
        type="button"
        class="td-file-clear"
        title="清除已选书包"
        :disabled="disabled"
        @click="emit('clear-bundle')"
      >
        <X :size="12" />
      </button>
    </span>
    <span v-else-if="importFilename" class="td-file-tag">
      <FileText :size="13" />
      <span>{{ importFilename }}</span>
    </span>
  </div>

  <!-- Zip Book Bundle Preview -->
  <template v-if="isBundleSelected && bundlePreview">
    <div class="td-field">
      <span class="td-label">导入后的书名</span>
      <input
        :value="importTitle"
        type="text"
        class="td-input"
        placeholder="输入导入后的书名"
        :disabled="disabled"
        @input="emit('update:importTitle', getInputValue($event))"
      />
    </div>

    <div class="td-bundle-card">
      <div class="td-bundle-head">
        <Archive :size="15" />
        <span>已识别 Paperkite 完整书包</span>
      </div>
      <div class="td-bundle-stats">
        <span>{{ bundlePreview.volumeCount }} 个分卷</span>
        <span>·</span>
        <span>{{ bundlePreview.chapterCount }} 个章节</span>
        <span>·</span>
        <span>{{ bundlePreview.totalWords.toLocaleString() }} 字</span>
      </div>
      <div class="td-check-group">
        <label v-if="bundlePreview.entityCount > 0" class="td-check">
          <input
            :checked="bundleIncludeEntities"
            type="checkbox"
            :disabled="disabled"
            @change="emit('update:bundleIncludeEntities', isChecked($event))"
          />
          <span>导入设定集（{{ bundlePreview.entityCount }} 项）</span>
        </label>
        <label v-if="bundlePreview.outlineCount > 0" class="td-check">
          <input
            :checked="bundleIncludeOutlines"
            type="checkbox"
            :disabled="disabled"
            @change="emit('update:bundleIncludeOutlines', isChecked($event))"
          />
          <span>导入大纲（{{ bundlePreview.outlineCount }} 篇）</span>
        </label>
        <label v-if="bundlePreview.noteCount > 0" class="td-check">
          <input
            :checked="bundleIncludeNotes"
            type="checkbox"
            :disabled="disabled"
            @change="emit('update:bundleIncludeNotes', isChecked($event))"
          />
          <span>导入笔记（{{ bundlePreview.noteCount }} 条）</span>
        </label>
        <label v-if="bundlePreview.hasCover" class="td-check">
          <input
            :checked="bundleIncludeCover"
            type="checkbox"
            :disabled="disabled"
            @change="emit('update:bundleIncludeCover', isChecked($event))"
          />
          <span>导入书籍封面</span>
        </label>
      </div>
    </div>
  </template>

  <!-- Plain Text / Structured Import -->
  <template v-else>
    <div v-if="mode === 'import-book'" class="td-field">
      <span class="td-label">新书书名</span>
      <input
        :value="importTitle"
        type="text"
        class="td-input"
        placeholder="输入导入后的书名"
        :disabled="disabled"
        @input="emit('update:importTitle', getInputValue($event))"
      />
    </div>

    <div v-if="mode === 'import-chapters'" class="td-field">
      <span class="td-label">导入至分卷</span>
      <AppSelect
        :model-value="importVolumeId"
        :options="volumeOptions"
        :disabled="disabled"
        @update:model-value="emit('update:importVolumeId', $event)"
      />
    </div>

    <div v-if="isStructuredImportMode(mode)" class="td-field">
      <span class="td-label">同名或冲突处理</span>
      <AppSelect
        :model-value="importStrategy"
        :options="CONFLICT_STRATEGY_OPTIONS"
        :disabled="disabled"
        @update:model-value="(val) => emit('update:importStrategy', val as ImportConflictStrategy)"
      />
    </div>

    <div v-if="mode === 'import-book' || mode === 'import-chapters'" class="td-field">
      <span class="td-label">自定义分章正则表达式（可选）</span>
      <div class="td-inline-row">
        <input
          :value="importPattern"
          type="text"
          class="td-input"
          placeholder="留空使用默认分章识别规则"
          :disabled="disabled"
          @input="emit('update:importPattern', getInputValue($event))"
        />
        <button
          type="button"
          class="td-btn-outline"
          :disabled="disabled || previewing"
          @click="emit('run-preview')"
        >
          {{ previewing ? "识别中…" : "预览切分" }}
        </button>
      </div>
    </div>

    <div class="td-field">
      <div class="td-label-row">
        <span class="td-label">或直接粘贴内容</span>
        <button
          v-if="isStructuredImportMode(mode)"
          type="button"
          class="td-link-btn"
          :disabled="disabled || previewing || !importRawText.trim()"
          @click="emit('run-preview')"
        >
          {{ previewing ? "解析中…" : "刷新预览" }}
        </button>
      </div>
      <textarea
        :value="importRawText"
        rows="5"
        class="td-textarea"
        :disabled="disabled"
        :placeholder="
          mode === 'import-book' || mode === 'import-chapters'
            ? '在此粘贴小说正文，点击「预览切分」查看自动识别的章节……'
            : '在此粘贴本软件导出的结构化文本或普通纯文本……'
        "
        @input="emit('update:importRawText', getInputValue($event))"
      />
    </div>

    <TransferPreviewList
      :chapter-previews="chapterPreviews"
      :entity-previews="entityPreviews"
      :outline-previews="outlinePreviews"
      :note-previews="notePreviews"
    />
  </template>
</template>

<style scoped>
.td-field {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.td-label-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
}

.td-label {
  font-size: 12px;
  font-weight: 500;
  color: var(--text-secondary);
}

.td-input,
.td-textarea {
  width: 100%;
  padding: 8px 11px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13px;
}

.td-input:focus,
.td-textarea:focus {
  outline: none;
  border-color: var(--accent);
}

.td-textarea {
  resize: vertical;
  line-height: 1.55;
  font-family: inherit;
}

.td-inline-row {
  display: flex;
  align-items: center;
  gap: 8px;
}

.td-inline-row .td-input {
  flex: 1;
}

.td-pick-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.td-file-tag {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 4px 9px;
  border-radius: var(--radius-sm);
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
  font-size: 12px;
  color: var(--text-secondary);
  max-width: 100%;
}

.td-file-tag span {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  max-width: 260px;
}

.td-file-clear {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
}

.td-check-group {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
}

.td-check {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  color: var(--text-primary);
  cursor: pointer;
}

.td-bundle-card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 12px;
  border-radius: var(--radius-md);
  background: var(--bg-canvas);
  border: 1px solid var(--border-strong);
}

.td-bundle-head {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 13px;
  font-weight: 600;
  color: var(--accent);
}

.td-bundle-stats {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.td-btn-outline {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 7px 14px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  font-weight: 500;
  white-space: nowrap;
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
}

.td-btn-outline:active:not(:disabled) {
  background: var(--bg-hover);
}

.td-btn-outline:disabled,
.td-file-clear:disabled,
.td-input:disabled,
.td-textarea:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.td-link-btn {
  font-size: 12px;
  color: var(--accent);
}

.td-link-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.hidden-input {
  display: none;
}

@media (hover: hover) and (pointer: fine) {
  .td-btn-outline:hover:not(:disabled) {
    background: var(--bg-hover);
  }
}

@media (max-width: 767px) {
  .td-inline-row {
    flex-direction: column;
    align-items: stretch;
  }
}
</style>
