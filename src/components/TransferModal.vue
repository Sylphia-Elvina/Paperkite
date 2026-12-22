<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { Copy, Download, Upload, X } from "@lucide/vue";
import { api, isTauriRuntime } from "@/api/tauri";
import { copyTextToClipboard } from "@/utils/clipboard";
import { formatErrorMessage } from "@/utils/error";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { BookMeta, ExportFormat, ExportScope, ImportChapterPreview } from "@/types/models";

const props = withDefaults(
  defineProps<{
    targetBook?: BookMeta | null;
    exportOnly?: boolean;
  }>(),
  {
    targetBook: null,
    exportOnly: false,
  },
);

const emit = defineEmits<{
  (e: "close"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const activeTab = ref<"export" | "import">("export");

const effectiveBook = computed(() => props.targetBook ?? ws.currentBook);
const effectiveVolumes = computed(() =>
  [...(effectiveBook.value?.volumes ?? [])].sort((a, b) => a.order - b.order),
);
const isCurrentOpenBook = computed(() =>
  Boolean(effectiveBook.value && ws.currentBook && effectiveBook.value.id === ws.currentBook.id),
);

watch(
  () => props.exportOnly,
  (only) => {
    if (only) {
      activeTab.value = "export";
    }
  },
  { immediate: true },
);

// Export options
const indentParagraphs = ref(true);
const blankLine = ref(true);
const includeTitles = ref(true);
const exportFormat = ref<ExportFormat>("txt");
const exportTarget = ref<string>("book");

// Import state
const importRawText = ref("");
const importPattern = ref("");
const importTargetVolumeId = ref<string>("__root__");
const importFallbackTitle = ref("导入章节");
const importPreview = ref<ImportChapterPreview[]>([]);
const importError = ref<string | null>(null);

function resolveExportScope(): ExportScope {
  if (exportTarget.value === "book") return "book";
  if (exportTarget.value === "current" && isCurrentOpenBook.value && ws.currentChapterId) {
    return { chapter: { chapterId: ws.currentChapterId } };
  }
  return { volume: { volumeId: exportTarget.value } };
}

async function handleExportDownload() {
  const book = effectiveBook.value;
  if (!book) return;
  if (isCurrentOpenBook.value) {
    await ws.flushPendingSaves();
  }
  const out = await api.exportBook({
    bookId: book.id,
    scope: resolveExportScope(),
    format: exportFormat.value,
    options: {
      indentParagraphs: indentParagraphs.value,
      blankLineBetweenParagraphs: blankLine.value,
      includeTitles: includeTitles.value,
    },
  });

  if (ui.isMobileViewport && isTauriRuntime()) {
    try {
      const savedPath = await api.saveExportFile(out.suggestedFilename, out.content);
      ws.showToast(`已保存至本地导出目录：${savedPath}`);
      return;
    } catch {
      // Fall back to web download below
    }
  }

  const blob = new Blob([out.content], { type: "text/plain;charset=utf-8" });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = out.suggestedFilename;
  a.click();
  URL.revokeObjectURL(url);
  ws.showToast(`已导出 ${out.suggestedFilename}（共 ${out.chapterCount} 章，${out.wordCount} 字）`);
}

async function handleExportCopy() {
  const book = effectiveBook.value;
  if (!book) return;
  if (isCurrentOpenBook.value) {
    await ws.flushPendingSaves();
  }
  const out = await api.exportBook({
    bookId: book.id,
    scope: resolveExportScope(),
    format: exportFormat.value,
    options: {
      indentParagraphs: indentParagraphs.value,
      blankLineBetweenParagraphs: blankLine.value,
      includeTitles: includeTitles.value,
    },
  });
  const copied = await copyTextToClipboard(out.content);
  if (!copied) {
    throw new Error("写入剪贴板失败，请重试");
  }
  ws.showToast(`已复制导出全文至剪贴板（共 ${out.chapterCount} 章，${out.wordCount} 字）`);
}

function handleFileSelect(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  if (!file) return;
  importFallbackTitle.value = file.name.replace(/\.(txt|md)$/i, "");
  const reader = new FileReader();
  reader.onload = () => {
    importRawText.value = String(reader.result ?? "");
    void runImportPreview();
  };
  reader.readAsText(file, "utf-8");
}

async function runImportPreview() {
  importError.value = null;
  if (!importRawText.value.trim()) {
    importPreview.value = [];
    return;
  }
  try {
    importPreview.value = await api.previewImportTxt(
      importRawText.value,
      importPattern.value.trim() || null,
    );
  } catch (err) {
    importError.value = formatErrorMessage(err);
    importPreview.value = [];
  }
}

async function runImportExecute() {
  if (!ws.currentBook || !importRawText.value.trim()) return;
  const created = await api.executeImportTxt({
    bookId: ws.currentBook.id,
    volumeId: importTargetVolumeId.value === "__root__" ? null : importTargetVolumeId.value,
    rawText: importRawText.value,
    pattern: importPattern.value.trim() || null,
    fallbackTitle: importFallbackTitle.value.trim() || null,
  });
  await ws.refreshCurrentBookTree();
  if (created.length > 0) {
    await ws.selectChapter(created[0].id);
  }
  ws.showToast(`已成功导入 ${created.length} 个章节`);
  emit("close");
}
</script>

<template>
  <div class="modal-mask" v-backdrop-close="() => emit('close')">
    <div class="modal-card">
      <div class="modal-head">
        <div class="tabs">
          <button
            class="tab"
            :class="{ active: props.exportOnly || activeTab === 'export' }"
            @click="activeTab = 'export'"
          >
            <Upload :size="14" />
            <span>导出 TXT / MD</span>
          </button>
          <button
            v-if="!props.exportOnly"
            class="tab"
            :class="{ active: activeTab === 'import' }"
            @click="activeTab = 'import'"
          >
            <Download :size="14" />
            <span>导入稿件</span>
          </button>
        </div>
        <button class="close-btn" title="关闭" @click="emit('close')">
          <X :size="16" />
        </button>
      </div>

      <!-- Tab 1: Export TXT / Markdown -->
      <div v-if="props.exportOnly || activeTab === 'export'" class="tab-body">
        <div class="form-grid">
          <label class="field">
            <span>导出范围</span>
            <select v-model="exportTarget">
              <option value="book">整部作品（{{ effectiveBook?.title }}）</option>
              <option v-if="isCurrentOpenBook && ws.currentChapter" value="current">
                仅当前章（{{ ws.currentChapter.title }}）
              </option>
              <option v-for="v in effectiveVolumes" :key="v.id" :value="v.id">
                仅分卷：{{ v.title }}
              </option>
            </select>
          </label>

          <label class="field">
            <span>导出格式</span>
            <select v-model="exportFormat">
              <option value="txt">纯文本 (.txt)</option>
              <option value="markdown">Markdown (.md)</option>
            </select>
          </label>
        </div>

        <div class="option-row">
          <label class="chk">
            <input v-model="indentParagraphs" type="checkbox" />
            <span>段首添加全角缩进</span>
          </label>
          <label class="chk">
            <input v-model="blankLine" type="checkbox" />
            <span>段间保留空行</span>
          </label>
          <label class="chk">
            <input v-model="includeTitles" type="checkbox" />
            <span>包含卷名与章节标题</span>
          </label>
        </div>

        <div class="footer-row">
          <span class="hint-text">底层基于可扩展 Exporter 接口，后续可平滑扩充 DOCX / EPUB。</span>
          <div class="export-actions">
            <button class="secondary-btn" @click="handleExportCopy">
              <Copy :size="14" />
              <span>复制全文</span>
            </button>
            <button class="primary-btn" @click="handleExportDownload">
              <Upload :size="14" />
              <span>{{ ui.isMobileViewport ? "保存导出文件" : "立即导出文件" }}</span>
            </button>
          </div>
        </div>
      </div>

      <!-- Tab 3: Import TXT / Markdown with Regex Chapter Splitting -->
      <div v-else class="tab-body">
        <div class="import-top">
          <label class="file-btn">
            <Download :size="14" />
            <span>选择本地 .txt / .md 文件</span>
            <input type="file" accept=".txt,.md,text/plain" hidden @change="handleFileSelect" />
          </label>

          <select v-model="importTargetVolumeId" class="compact-select">
            <option value="__root__">无</option>
            <option v-for="v in ws.orderedVolumes" :key="v.id" :value="v.id">
              导入至分卷：{{ v.title }}
            </option>
          </select>
        </div>

        <textarea
          v-model="importRawText"
          class="import-textarea"
          rows="5"
          placeholder="在此粘贴整书或单章文本，支持自动分章切分……"
        />

        <div class="regex-row">
          <input
            v-model="importPattern"
            class="text-input"
            placeholder="自定义分章正则（留空使用默认分章规则）"
          />
          <button class="secondary-btn" :disabled="!importRawText.trim()" @click="runImportPreview">
            预览切分
          </button>
        </div>

        <div v-if="importError" class="err-msg">{{ importError }}</div>

        <div v-if="importPreview.length > 0" class="preview-list">
          <div class="preview-summary">将自动切分为 {{ importPreview.length }} 个章节：</div>
          <div v-for="(item, i) in importPreview" :key="i" class="preview-row">
            <span class="p-title">{{ item.title }}</span>
            <span class="p-words">{{ item.wordCount }} 字</span>
          </div>
        </div>

        <div class="footer-row">
          <span class="hint-text">若正文不含章节标题行，则整体作为单章导入。</span>
          <button class="primary-btn" :disabled="!importRawText.trim()" @click="runImportExecute">
            <Download :size="14" />
            <span>确认导入章节</span>
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.modal-mask {
  position: fixed;
  inset: 0;
  background: rgba(15, 23, 42, 0.42);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 100;
  padding: 20px;
}

.modal-card {
  width: min(680px, 100%);
  max-height: 86vh;
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.modal-head {
  height: 50px;
  padding: 0 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  border-bottom: 1px solid var(--border-subtle);
}

.tabs {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
  overflow-x: auto;
}

.tab {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 6px 10px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--text-secondary);
  white-space: nowrap;
  flex-shrink: 0;
}

.tab.active {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 500;
}

.close-btn {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.close-btn:hover {
  background: var(--bg-hover);
}

.tab-body {
  padding: 16px 18px;
  display: flex;
  flex-direction: column;
  gap: 14px;
  overflow-y: auto;
}

.option-row {
  display: flex;
  flex-wrap: wrap;
  gap: 14px;
}

.chk {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 13px;
  cursor: pointer;
}

.chk input {
  accent-color: var(--accent);
}

.form-grid {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 12px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 12px;
  color: var(--text-secondary);
}

.field select,
.compact-select {
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
  font-size: 13px;
}

.import-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}

.file-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 7px 12px;
  border-radius: var(--radius-sm);
  border: 1px dashed var(--border-strong);
  background: var(--bg-sidebar);
  font-size: 13px;
  cursor: pointer;
}

.file-btn:hover {
  border-color: var(--accent);
  color: var(--accent);
}

.import-textarea {
  width: 100%;
  padding: 10px 12px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
  font-size: 13px;
  line-height: 1.7;
  resize: vertical;
}

.regex-row {
  display: flex;
  gap: 8px;
}

.text-input {
  flex: 1;
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
  font-size: 12.5px;
}

.secondary-btn {
  padding: 0 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  font-size: 12.5px;
}

.preview-list {
  max-height: 150px;
  overflow-y: auto;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.preview-summary {
  font-size: 12px;
  font-weight: 600;
  color: var(--accent);
  margin-bottom: 2px;
}

.preview-row {
  display: flex;
  justify-content: space-between;
  font-size: 12.5px;
}

.p-words {
  color: var(--text-muted);
}

.err-msg {
  font-size: 12px;
  color: var(--status-danger);
}

.footer-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  padding-top: 8px;
  border-top: 1px solid var(--border-subtle);
}

.hint-text {
  font-size: 12px;
  color: var(--text-muted);
}

.primary-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 7px 14px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 13px;
}

.primary-btn:disabled,
.secondary-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.export-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.export-actions .secondary-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 7px 12px;
}

@media (max-width: 767px) {
  .modal-mask {
    padding: 0;
  }

  .modal-card {
    width: 100%;
    height: 100%;
    max-height: 100%;
    border-radius: 0;
    border: none;
    padding-bottom: env(safe-area-inset-bottom);
  }

  .modal-head {
    height: auto;
    min-height: calc(50px + env(safe-area-inset-top));
    padding: env(safe-area-inset-top) 12px 0;
  }

  .form-grid {
    grid-template-columns: 1fr;
  }

  .import-top,
  .regex-row,
  .footer-row {
    flex-direction: column;
    align-items: stretch;
  }

  .export-actions {
    justify-content: flex-end;
  }
}
</style>
