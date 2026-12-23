<script setup lang="ts">
import AppSelect, { type AppSelectOption } from "@/components/common/AppSelect.vue";
import type { TransferDialogRequest } from "@/stores/modalLauncher";
import type { ExportFormat } from "@/types/models";

defineProps<{
  mode: TransferDialogRequest["mode"];
  exportFormat: ExportFormat;
  exportFormatOptions: AppSelectOption[];
  showTypographyOptions: boolean;
  includeTitles: boolean;
  indentParagraphs: boolean;
  blankLineBetweenParagraphs: boolean;
  includeEntities: boolean;
  includeOutlines: boolean;
  includeNotes: boolean;
}>();

const emit = defineEmits<{
  (e: "update:exportFormat", value: ExportFormat): void;
  (e: "update:includeTitles", value: boolean): void;
  (e: "update:indentParagraphs", value: boolean): void;
  (e: "update:blankLineBetweenParagraphs", value: boolean): void;
  (e: "update:includeEntities", value: boolean): void;
  (e: "update:includeOutlines", value: boolean): void;
  (e: "update:includeNotes", value: boolean): void;
}>();

function isChecked(event: Event): boolean {
  return (event.target as HTMLInputElement).checked;
}
</script>

<template>
  <div class="td-field">
    <span class="td-label">导出格式</span>
    <AppSelect
      :model-value="exportFormat"
      :options="exportFormatOptions"
      @update:model-value="(val) => emit('update:exportFormat', val as ExportFormat)"
    />
  </div>

  <div v-if="mode === 'export-book'" class="td-section">
    <span class="td-label">附加内容</span>
    <div class="td-check-group">
      <label class="td-check">
        <input
          :checked="includeEntities"
          type="checkbox"
          @change="emit('update:includeEntities', isChecked($event))"
        />
        <span>同时导出设定集</span>
      </label>
      <label class="td-check">
        <input
          :checked="includeOutlines"
          type="checkbox"
          @change="emit('update:includeOutlines', isChecked($event))"
        />
        <span>同时导出大纲（总纲 / 卷纲 / 章纲）</span>
      </label>
      <label class="td-check">
        <input
          :checked="includeNotes"
          type="checkbox"
          @change="emit('update:includeNotes', isChecked($event))"
        />
        <span>同时导出笔记</span>
      </label>
    </div>
    <p class="td-hint">
      {{
        exportFormat === "paperkiteZip"
          ? "书包归档为标准 .zip 压缩文件，解压可直接阅读目录内容，并可在主界面一键无损导回。"
          : "勾选的附加内容将以清晰分区排版附于文末。"
      }}
    </p>
  </div>

  <div v-if="showTypographyOptions" class="td-section">
    <span class="td-label">排版选项</span>
    <div class="td-check-group">
      <label class="td-check">
        <input
          :checked="includeTitles"
          type="checkbox"
          @change="emit('update:includeTitles', isChecked($event))"
        />
        <span>包含标题</span>
      </label>
      <label class="td-check">
        <input
          :checked="indentParagraphs"
          type="checkbox"
          @change="emit('update:indentParagraphs', isChecked($event))"
        />
        <span>段落首行空两格（全角缩进）</span>
      </label>
      <label class="td-check">
        <input
          :checked="blankLineBetweenParagraphs"
          type="checkbox"
          @change="emit('update:blankLineBetweenParagraphs', isChecked($event))"
        />
        <span>段落之间空一行</span>
      </label>
    </div>
  </div>

  <p v-if="mode === 'export-entities'" class="td-hint">
    导出文件采用可读键值对头部与 Markdown 正文，便于查阅编辑并支持再次无损导回。
  </p>
  <p v-else-if="mode === 'export-outlines' || mode === 'export-notes'" class="td-hint">
    导出文件保留结构化标题与标签元信息，既可直接阅读也支持导回软件。
  </p>
</template>

<style scoped>
.td-field,
.td-section {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.td-label {
  font-size: 12px;
  font-weight: 500;
  color: var(--text-secondary);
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

.td-hint {
  font-size: 12px;
  color: var(--text-muted);
  line-height: 1.5;
}
</style>
