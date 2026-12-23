<script setup lang="ts">
import { computed, ref, watch } from "vue";
import {
  Archive,
  CheckCircle2,
  Download,
  FileArchive,
  FileText,
  FolderOpen,
  Upload,
  X,
} from "@lucide/vue";
import { api, isTauriRuntime } from "@/api/tauri";
import AppSelect, { type AppSelectOption } from "@/components/common/AppSelect.vue";
import type { TransferDialogRequest } from "@/stores/modalLauncher";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type {
  ExportFormat,
  ExportScope,
  ImportBookBundlePreview,
  ImportChapterPreview,
  ImportConflictStrategy,
  ImportEntityPreview,
  ImportNotePreview,
  ImportOutlinePreview,
} from "@/types/models";
import { formatErrorMessage } from "@/utils/error";

const props = defineProps<{
  request: TransferDialogRequest;
}>();

const emit = defineEmits<{
  (e: "close"): void;
}>();

const ws = useWorkspaceStore();
const ui = useUiStore();

const isExportMode = computed(() => props.request.mode.startsWith("export-"));

const dialogTitle = computed(() => {
  switch (props.request.mode) {
    case "import-book":
      return "导入书籍";
    case "export-book":
      return "导出书籍";
    case "import-chapters":
      return "导入章节";
    case "export-chapters":
      return props.request.scopeLabel.startsWith("分卷") ? "导出分卷" : "导出章节";
    case "import-entities":
      return "导入设定";
    case "export-entities":
      return "导出设定";
    case "import-outlines":
      return "导入大纲";
    case "export-outlines":
      return "导出大纲";
    case "import-notes":
      return "导入笔记";
    case "export-notes":
      return "导出笔记";
  }
});

const targetBookSummary = computed(() => {
  if (props.request.mode === "export-book") {
    return `《${props.request.book.title}》 · 整本书`;
  }
  if (props.request.mode === "import-book") {
    return "";
  }
  if ("scopeLabel" in props.request) {
    return `《${props.request.bookTitle}》 · ${props.request.scopeLabel}`;
  }
  return `《${props.request.bookTitle}》`;
});

// ---------- Export State ----------
const exportFormat = ref<ExportFormat>("txt");
const indentParagraphs = ref(ui.typography.firstLineIndent);
const blankLineBetweenParagraphs = ref(ui.typography.paragraphBlankLine);
const includeTitles = ref(true);
const includeEntities = ref(false);
const includeOutlines = ref(false);
const includeNotes = ref(false);
const exporting = ref(false);

const exportFormatOptions = computed<AppSelectOption[]>(() => {
  if (props.request.mode === "export-book") {
    return [
      { value: "txt", label: "TXT 纯文本 (.txt)", hint: "通用阅读" },
      { value: "markdown", label: "Markdown (.md)", hint: "带标题层级" },
      { value: "paperkiteZip", label: "Paperkite 书包 (.zip)", hint: "完整无损" },
    ];
  }
  if (props.request.mode === "export-chapters") {
    return [
      { value: "txt", label: "TXT 纯文本 (.txt)" },
      { value: "markdown", label: "Markdown (.md)" },
    ];
  }
  return [
    { value: "markdown", label: "Markdown (.md)", hint: "推荐，便于阅读与导回" },
    { value: "txt", label: "TXT 纯文本 (.txt)" },
  ];
});

const showTypographyOptions = computed(
  () =>
    (props.request.mode === "export-book" || props.request.mode === "export-chapters") &&
    exportFormat.value !== "paperkiteZip",
);

watch(
  () => props.request,
  (req) => {
    errorMsg.value = null;
    if (req.mode === "export-entities" || req.mode === "export-outlines" || req.mode === "export-notes") {
      exportFormat.value = "markdown";
    } else {
      exportFormat.value = "txt";
    }
    indentParagraphs.value = ui.typography.firstLineIndent;
    blankLineBetweenParagraphs.value = ui.typography.paragraphBlankLine;
    includeTitles.value = true;
    includeEntities.value = false;
    includeOutlines.value = false;
    includeNotes.value = false;

    // Reset import states
    importTitle.value = "";
    importRawText.value = "";
    importFilename.value = null;
    importPattern.value = "";
    importVolumeId.value = req.mode === "import-chapters" ? req.defaultVolumeId ?? "" : "";
    importStrategy.value = "keepBoth";
    chapterPreviews.value = [];
    entityPreviews.value = [];
    outlinePreviews.value = [];
    notePreviews.value = [];
    zipBase64.value = null;
    zipFilename.value = "";
    bundlePreview.value = null;
    bundleIncludeEntities.value = true;
    bundleIncludeOutlines.value = true;
    bundleIncludeNotes.value = true;
    bundleIncludeCover.value = true;
  },
  { immediate: true },
);

watch(exportFormat, (fmt, prev) => {
  if (props.request.mode === "export-book") {
    if (fmt === "paperkiteZip" && prev !== "paperkiteZip") {
      includeEntities.value = true;
      includeOutlines.value = true;
      includeNotes.value = true;
    }
  }
});

// ---------- Import State ----------
const fileInputRef = ref<HTMLInputElement | null>(null);
const importTitle = ref("");
const importRawText = ref("");
const importFilename = ref<string | null>(null);
const importPattern = ref("");
const importVolumeId = ref("");
const importStrategy = ref<ImportConflictStrategy>("keepBoth");
const importing = ref(false);
const previewing = ref(false);
const errorMsg = ref<string | null>(null);

const chapterPreviews = ref<ImportChapterPreview[]>([]);
const entityPreviews = ref<ImportEntityPreview[]>([]);
const outlinePreviews = ref<ImportOutlinePreview[]>([]);
const notePreviews = ref<ImportNotePreview[]>([]);

// Zip book bundle state (import-book only)
const zipBase64 = ref<string | null>(null);
const zipFilename = ref("");
const bundlePreview = ref<ImportBookBundlePreview | null>(null);
const bundleIncludeEntities = ref(true);
const bundleIncludeOutlines = ref(true);
const bundleIncludeNotes = ref(true);
const bundleIncludeCover = ref(true);

const isBundleSelected = computed(
  () => props.request.mode === "import-book" && Boolean(zipBase64.value && bundlePreview.value),
);

const fileAccept = computed(() => {
  if (props.request.mode === "import-book") {
    return ".txt,.md,.markdown,.zip,text/plain,application/zip";
  }
  return ".txt,.md,.markdown,text/plain";
});

const volumeOptions = computed<AppSelectOption[]>(() => {
  const opts: AppSelectOption[] = [{ value: "", label: "无卷直属" }];
  const vols = [...(ws.currentBook?.volumes ?? [])].sort((a, b) => a.order - b.order);
  for (const v of vols) {
    opts.push({ value: v.id, label: v.title });
  }
  return opts;
});

const conflictStrategyOptions: AppSelectOption[] = [
  { value: "keepBoth", label: "保留两份", hint: "重名自动加序号" },
  { value: "overwrite", label: "覆盖同名项", hint: "替换现有内容" },
  { value: "skip", label: "跳过同名项", hint: "仅导入新条目" },
];

function arrayBufferToBase64(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  const chunkSize = 0x8000;
  let binary = "";
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunkSize));
  }
  return btoa(binary);
}

function clearBundleSelection() {
  zipBase64.value = null;
  zipFilename.value = "";
  bundlePreview.value = null;
  errorMsg.value = null;
}

async function handleFilePicked(event: Event) {
  const input = event.target as HTMLInputElement;
  const files = Array.from(input.files ?? []);
  input.value = "";
  if (files.length === 0) return;

  errorMsg.value = null;
  const first = files[0];

  if (props.request.mode === "import-book" && first.name.toLowerCase().endsWith(".zip")) {
    previewing.value = true;
    try {
      const buf = await first.arrayBuffer();
      const b64 = arrayBufferToBase64(buf);
      const preview = await api.previewImportBookBundle(b64);
      zipBase64.value = b64;
      zipFilename.value = first.name;
      bundlePreview.value = preview;
      importTitle.value = preview.title;
      importRawText.value = "";
      chapterPreviews.value = [];
      bundleIncludeEntities.value = preview.entityCount > 0;
      bundleIncludeOutlines.value = preview.outlineCount > 0;
      bundleIncludeNotes.value = preview.noteCount > 0;
      bundleIncludeCover.value = preview.hasCover;
    } catch (err) {
      clearBundleSelection();
      errorMsg.value = formatErrorMessage(err);
    } finally {
      previewing.value = false;
    }
    return;
  }

  clearBundleSelection();

  if (files.length === 1) {
    importFilename.value = first.name;
    if (props.request.mode === "import-book" && !importTitle.value.trim()) {
      importTitle.value = first.name.replace(/\.(txt|md|markdown)$/i, "");
    }
    importRawText.value = await first.text();
  } else {
    // Multiple structured files picked (entities / outlines / notes)
    const mergedParts: string[] = [];
    for (const file of files) {
      const text = (await file.text()).trim();
      if (!text) continue;
      const stem = file.name.replace(/\.(txt|md|markdown)$/i, "");
      if (props.request.mode === "import-entities" && !text.includes("=== 设定")) {
        mergedParts.push(`=== 设定：${stem} ===\n名称: ${stem}\n---\n${text}`);
      } else if (props.request.mode === "import-outlines" && !text.includes("=== 大纲")) {
        mergedParts.push(`=== 大纲：${stem} ===\n类型: 总纲\n标题: ${stem}\n---\n${text}`);
      } else if (props.request.mode === "import-notes" && !text.includes("=== 笔记")) {
        mergedParts.push(`=== 笔记：${stem} ===\n标题: ${stem}\n---\n${text}`);
      } else {
        mergedParts.push(text);
      }
    }
    importFilename.value = files[0].name;
    importRawText.value = mergedParts.join("\n\n\n");
  }

  await runPreview();
}

async function runPreview() {
  errorMsg.value = null;
  if (!importRawText.value.trim()) {
    chapterPreviews.value = [];
    entityPreviews.value = [];
    outlinePreviews.value = [];
    notePreviews.value = [];
    return;
  }
  previewing.value = true;
  try {
    switch (props.request.mode) {
      case "import-book":
      case "import-chapters":
        chapterPreviews.value = await api.previewImportTxt(
          importRawText.value,
          importPattern.value.trim() || null,
        );
        break;
      case "import-entities":
        entityPreviews.value = await api.previewImportEntities({
          bookId: props.request.bookId,
          rawText: importRawText.value,
          filename: importFilename.value,
        });
        break;
      case "import-outlines":
        outlinePreviews.value = await api.previewImportOutlines({
          bookId: props.request.bookId,
          rawText: importRawText.value,
          filename: importFilename.value,
        });
        break;
      case "import-notes":
        notePreviews.value = await api.previewImportNotes({
          bookId: props.request.bookId,
          rawText: importRawText.value,
          filename: importFilename.value,
        });
        break;
    }
  } catch (err) {
    errorMsg.value = formatErrorMessage(err);
  } finally {
    previewing.value = false;
  }
}

function buildExportRequest(): { bookId: string; scope: ExportScope } | null {
  switch (props.request.mode) {
    case "export-book":
      return { bookId: props.request.book.id, scope: "book" };
    case "export-chapters":
      return { bookId: props.request.bookId, scope: props.request.scope };
    case "export-entities":
      return {
        bookId: props.request.bookId,
        scope: { entities: { entityIds: props.request.entityIds } },
      };
    case "export-outlines":
      return {
        bookId: props.request.bookId,
        scope: { outlines: { scopes: props.request.scopes } },
      };
    case "export-notes":
      return {
        bookId: props.request.bookId,
        scope: { notes: { noteIds: props.request.noteIds } },
      };
    default:
      return null;
  }
}

async function handleExport() {
  const req = buildExportRequest();
  if (!req || exporting.value) return;
  errorMsg.value = null;
  exporting.value = true;
  try {
    if (ws.currentBook?.id === req.bookId) {
      await ws.flushPendingSaves();
    }
    const options = {
      indentParagraphs: indentParagraphs.value,
      blankLineBetweenParagraphs: blankLineBetweenParagraphs.value,
      includeTitles: includeTitles.value,
      includeEntities: props.request.mode === "export-book" ? includeEntities.value : false,
      includeOutlines: props.request.mode === "export-book" ? includeOutlines.value : false,
      includeNotes: props.request.mode === "export-book" ? includeNotes.value : false,
    };

    if (isTauriRuntime()) {
      const res = await api.exportAndSave({
        bookId: req.bookId,
        scope: req.scope,
        format: exportFormat.value,
        options,
      });
      if (res.cancelled) {
        return;
      }
      if (res.saved) {
        const destLabel = res.savedPath || res.suggestedFilename;
        ws.showToast(`导出成功：${destLabel}`);
        emit("close");
      }
    } else {
      const out = await api.exportBook({
        bookId: req.bookId,
        scope: req.scope,
        format: exportFormat.value === "paperkiteZip" ? "markdown" : exportFormat.value,
        options,
      });
      const blob = new Blob([out.content], { type: "text/plain;charset=utf-8" });
      const url = URL.createObjectURL(blob);
      const a = document.createElement("a");
      a.href = url;
      a.download = out.suggestedFilename;
      document.body.appendChild(a);
      a.click();
      document.body.removeChild(a);
      URL.revokeObjectURL(url);
      ws.showToast(`已导出 ${out.suggestedFilename}`);
      emit("close");
    }
  } catch (err) {
    errorMsg.value = formatErrorMessage(err);
  } finally {
    exporting.value = false;
  }
}

const canSubmitImport = computed(() => {
  if (importing.value) return false;
  if (props.request.mode === "import-book") {
    if (isBundleSelected.value) {
      return Boolean(importTitle.value.trim());
    }
    return Boolean(importTitle.value.trim() && importRawText.value.trim());
  }
  return Boolean(importRawText.value.trim());
});

async function handleImportSubmit() {
  if (!canSubmitImport.value) return;
  errorMsg.value = null;
  importing.value = true;
  try {
    if (props.request.mode === "import-book") {
      if (isBundleSelected.value && zipBase64.value) {
        const created = await api.executeImportBookBundle({
          zipBase64: zipBase64.value,
          options: {
            titleOverride: importTitle.value.trim() || null,
            includeEntities: bundleIncludeEntities.value,
            includeOutlines: bundleIncludeOutlines.value,
            includeNotes: bundleIncludeNotes.value,
            includeCover: bundleIncludeCover.value,
          },
        });
        ws.workspace = await api.getWorkspace();
        ws.notifyMutation();
        emit("close");
        await ws.openBookInTab(created.id);
        ws.showToast(`已导入《${created.title}》，共 ${created.chapters.length} 章`);
        return;
      }

      const title = importTitle.value.trim();
      const created = await api.createBook(title, "", "");
      const chapters = await api.executeImportTxt({
        bookId: created.id,
        volumeId: null,
        rawText: importRawText.value,
        pattern: importPattern.value.trim() || null,
        fallbackTitle: title,
      });
      ws.workspace = await api.getWorkspace();
      ws.notifyMutation();
      emit("close");
      await ws.openBookInTab(created.id);
      ws.showToast(`已导入《${created.title}》，共 ${chapters.length} 章`);
      return;
    }

    if (props.request.mode === "import-chapters") {
      const chapters = await api.executeImportTxt({
        bookId: props.request.bookId,
        volumeId: importVolumeId.value || null,
        rawText: importRawText.value,
        pattern: importPattern.value.trim() || null,
        fallbackTitle: importFilename.value?.replace(/\.(txt|md|markdown)$/i, "") || null,
      });
      await ws.refreshCurrentBookTree();
      ws.notifyMutation();
      ws.showToast(`已导入 ${chapters.length} 个章节`);
      emit("close");
      return;
    }

    if (props.request.mode === "import-entities") {
      const res = await api.executeImportEntities({
        bookId: props.request.bookId,
        rawText: importRawText.value,
        filename: importFilename.value,
        strategy: importStrategy.value,
      });
      await ws.refreshEntities();
      ws.notifyMutation();
      ws.showToast(formatBatchResult("设定", res));
      emit("close");
      return;
    }

    if (props.request.mode === "import-outlines") {
      const res = await api.executeImportOutlines({
        bookId: props.request.bookId,
        rawText: importRawText.value,
        filename: importFilename.value,
        strategy: importStrategy.value,
      });
      await ws.refreshCurrentBookTree();
      ws.notifyMutation();
      ws.showToast(formatBatchResult("大纲", res));
      emit("close");
      return;
    }

    if (props.request.mode === "import-notes") {
      const res = await api.executeImportNotes({
        bookId: props.request.bookId,
        rawText: importRawText.value,
        filename: importFilename.value,
        strategy: importStrategy.value,
      });
      await ws.refreshBookNotes();
      ws.notifyMutation();
      ws.showToast(formatBatchResult("笔记", res));
      emit("close");
    }
  } catch (err) {
    errorMsg.value = formatErrorMessage(err);
  } finally {
    importing.value = false;
  }
}

function formatBatchResult(
  label: string,
  res: { importedCount: number; overwrittenCount: number; skippedCount: number },
): string {
  const parts: string[] = [];
  if (res.importedCount > 0) parts.push(`新增 ${res.importedCount}`);
  if (res.overwrittenCount > 0) parts.push(`覆盖 ${res.overwrittenCount}`);
  if (res.skippedCount > 0) parts.push(`跳过 ${res.skippedCount}`);
  return parts.length > 0 ? `${label}导入完成：${parts.join("，")}` : `未导入新的${label}`;
}
</script>

<template>
  <div class="td-mask" v-backdrop-close="() => emit('close')">
    <div class="td-card">
      <div class="td-head">
        <div class="td-title-wrap">
          <Upload v-if="isExportMode" :size="16" class="td-head-ico" />
          <Download v-else :size="16" class="td-head-ico" />
          <h3>{{ dialogTitle }}</h3>
        </div>
        <button class="td-close-btn" title="关闭" @click="emit('close')">
          <X :size="16" />
        </button>
      </div>

      <div class="td-body">
        <div v-if="targetBookSummary" class="td-target-banner">
          <FileText :size="14" />
          <span>{{ targetBookSummary }}</span>
        </div>

        <!-- Export Panel -->
        <template v-if="isExportMode">
          <div class="td-field">
            <span class="td-label">导出格式</span>
            <AppSelect v-model="exportFormat" :options="exportFormatOptions" />
          </div>

          <div v-if="request.mode === 'export-book'" class="td-section">
            <span class="td-label">附加内容</span>
            <div class="td-check-group">
              <label class="td-check">
                <input v-model="includeEntities" type="checkbox" />
                <span>同时导出设定集</span>
              </label>
              <label class="td-check">
                <input v-model="includeOutlines" type="checkbox" />
                <span>同时导出大纲（总纲 / 卷纲 / 章纲）</span>
              </label>
              <label class="td-check">
                <input v-model="includeNotes" type="checkbox" />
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
                <input v-model="includeTitles" type="checkbox" />
                <span>包含标题</span>
              </label>
              <label class="td-check">
                <input v-model="indentParagraphs" type="checkbox" />
                <span>段落首行空两格（全角缩进）</span>
              </label>
              <label class="td-check">
                <input v-model="blankLineBetweenParagraphs" type="checkbox" />
                <span>段落之间空一行</span>
              </label>
            </div>
          </div>

          <p v-if="request.mode === 'export-entities'" class="td-hint">
            导出文件采用可读键值对头部与 Markdown 正文，便于查阅编辑并支持再次无损导回。
          </p>
          <p v-else-if="request.mode === 'export-outlines' || request.mode === 'export-notes'" class="td-hint">
            导出文件保留结构化标题与标签元信息，既可直接阅读也支持导回软件。
          </p>
        </template>

        <!-- Import Panel -->
        <template v-else>
          <input
            ref="fileInputRef"
            type="file"
            :accept="fileAccept"
            :multiple="request.mode !== 'import-book' && request.mode !== 'import-chapters'"
            class="hidden-input"
            @change="handleFilePicked"
          />

          <div class="td-pick-row">
            <button class="td-btn-outline" @click="fileInputRef?.click()">
              <FolderOpen :size="14" />
              <span>{{ request.mode === "import-book" ? "选择本地文本或 .zip 书包" : "选择本地文件" }}</span>
            </button>
            <span v-if="zipFilename" class="td-file-tag">
              <FileArchive :size="13" />
              <span>{{ zipFilename }}</span>
              <button class="td-file-clear" title="清除已选书包" @click="clearBundleSelection">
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
              <input v-model="importTitle" type="text" class="td-input" placeholder="输入导入后的书名" />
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
                  <input v-model="bundleIncludeEntities" type="checkbox" />
                  <span>导入设定集（{{ bundlePreview.entityCount }} 项）</span>
                </label>
                <label v-if="bundlePreview.outlineCount > 0" class="td-check">
                  <input v-model="bundleIncludeOutlines" type="checkbox" />
                  <span>导入大纲（{{ bundlePreview.outlineCount }} 篇）</span>
                </label>
                <label v-if="bundlePreview.noteCount > 0" class="td-check">
                  <input v-model="bundleIncludeNotes" type="checkbox" />
                  <span>导入笔记（{{ bundlePreview.noteCount }} 条）</span>
                </label>
                <label v-if="bundlePreview.hasCover" class="td-check">
                  <input v-model="bundleIncludeCover" type="checkbox" />
                  <span>导入书籍封面</span>
                </label>
              </div>
            </div>
          </template>

          <!-- Plain Text / Structured Import -->
          <template v-else>
            <div v-if="request.mode === 'import-book'" class="td-field">
              <span class="td-label">新书书名</span>
              <input v-model="importTitle" type="text" class="td-input" placeholder="输入导入后的书名" />
            </div>

            <div v-if="request.mode === 'import-chapters'" class="td-field">
              <span class="td-label">导入至分卷</span>
              <AppSelect v-model="importVolumeId" :options="volumeOptions" />
            </div>

            <div
              v-if="
                request.mode === 'import-entities' ||
                request.mode === 'import-outlines' ||
                request.mode === 'import-notes'
              "
              class="td-field"
            >
              <span class="td-label">同名或冲突处理</span>
              <AppSelect v-model="importStrategy" :options="conflictStrategyOptions" />
            </div>

            <div
              v-if="request.mode === 'import-book' || request.mode === 'import-chapters'"
              class="td-field"
            >
              <span class="td-label">自定义分章正则表达式（可选）</span>
              <div class="td-inline-row">
                <input
                  v-model="importPattern"
                  type="text"
                  class="td-input"
                  placeholder="留空使用默认分章识别规则"
                />
                <button class="td-btn-outline" :disabled="previewing" @click="runPreview">
                  {{ previewing ? "识别中…" : "预览切分" }}
                </button>
              </div>
            </div>

            <div class="td-field">
              <div class="td-label-row">
                <span class="td-label">或直接粘贴内容</span>
                <button
                  v-if="
                    request.mode === 'import-entities' ||
                    request.mode === 'import-outlines' ||
                    request.mode === 'import-notes'
                  "
                  class="td-link-btn"
                  :disabled="previewing || !importRawText.trim()"
                  @click="runPreview"
                >
                  {{ previewing ? "解析中…" : "刷新预览" }}
                </button>
              </div>
              <textarea
                v-model="importRawText"
                rows="5"
                class="td-textarea"
                :placeholder="
                  request.mode === 'import-book' || request.mode === 'import-chapters'
                    ? '在此粘贴小说正文，点击「预览切分」查看自动识别的章节……'
                    : '在此粘贴本软件导出的结构化文本或普通纯文本……'
                "
              />
            </div>

            <!-- Chapter Split Preview -->
            <div v-if="chapterPreviews.length > 0" class="td-preview-box">
              <div class="td-preview-head">
                <CheckCircle2 :size="13" />
                <span>已识别 {{ chapterPreviews.length }} 个章节</span>
              </div>
              <div class="td-preview-list">
                <div v-for="(ch, idx) in chapterPreviews.slice(0, 15)" :key="idx" class="td-preview-row">
                  <span class="td-pv-title">{{ ch.title }}</span>
                  <span class="td-pv-meta">{{ ch.wordCount.toLocaleString() }} 字</span>
                </div>
                <div v-if="chapterPreviews.length > 15" class="td-preview-more">
                  其余 {{ chapterPreviews.length - 15 }} 章将在导入时一并创建
                </div>
              </div>
            </div>

            <!-- Entity Preview -->
            <div v-if="entityPreviews.length > 0" class="td-preview-box">
              <div class="td-preview-head">
                <CheckCircle2 :size="13" />
                <span>已解析 {{ entityPreviews.length }} 条设定</span>
              </div>
              <div class="td-preview-list">
                <div v-for="(item, idx) in entityPreviews.slice(0, 20)" :key="idx" class="td-preview-row">
                  <span class="td-pv-title">{{ item.name }}</span>
                  <div class="td-pv-badges">
                    <span v-if="item.fieldCount > 0" class="td-badge">{{ item.fieldCount }} 项属性</span>
                    <span v-if="item.hasConflict" class="td-badge warn">同名</span>
                  </div>
                </div>
              </div>
            </div>

            <!-- Outline Preview -->
            <div v-if="outlinePreviews.length > 0" class="td-preview-box">
              <div class="td-preview-head">
                <CheckCircle2 :size="13" />
                <span>已解析 {{ outlinePreviews.length }} 篇大纲</span>
              </div>
              <div class="td-preview-list">
                <div v-for="(item, idx) in outlinePreviews.slice(0, 20)" :key="idx" class="td-preview-row col">
                  <div class="td-pv-top">
                    <span class="td-pv-title">{{ item.title }}</span>
                    <div class="td-pv-badges">
                      <span class="td-badge">{{ item.targetLabel }}</span>
                      <span v-if="item.hasConflict" class="td-badge warn">已有内容</span>
                    </div>
                  </div>
                  <span v-if="item.note" class="td-pv-note">{{ item.note }}</span>
                </div>
              </div>
            </div>

            <!-- Note Preview -->
            <div v-if="notePreviews.length > 0" class="td-preview-box">
              <div class="td-preview-head">
                <CheckCircle2 :size="13" />
                <span>已解析 {{ notePreviews.length }} 条笔记</span>
              </div>
              <div class="td-preview-list">
                <div v-for="(item, idx) in notePreviews.slice(0, 20)" :key="idx" class="td-preview-row">
                  <span class="td-pv-title">{{ item.title }}</span>
                  <div class="td-pv-badges">
                    <span class="td-pv-meta">{{ item.wordCount.toLocaleString() }} 字</span>
                    <span v-if="item.hasConflict" class="td-badge warn">同名</span>
                  </div>
                </div>
              </div>
            </div>
          </template>
        </template>

        <p v-if="errorMsg" class="td-error">{{ errorMsg }}</p>
      </div>

      <div class="td-foot">
        <button class="td-btn-ghost" @click="emit('close')">取消</button>
        <button
          v-if="isExportMode"
          class="td-btn-primary"
          :disabled="exporting"
          @click="handleExport"
        >
          {{ exporting ? "正在导出…" : "选择路径并导出" }}
        </button>
        <button
          v-else
          class="td-btn-primary"
          :disabled="!canSubmitImport"
          @click="handleImportSubmit"
        >
          {{
            importing
              ? "正在导入…"
              : request.mode === "import-book"
                ? "导入并打开书籍"
                : "确认导入"
          }}
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.td-mask {
  position: fixed;
  inset: 0;
  z-index: 105;
  background: rgba(15, 23, 42, 0.42);
  backdrop-filter: blur(2px);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
}

.td-card {
  width: min(600px, 100%);
  max-height: 86vh;
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.td-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 14px 18px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.td-title-wrap {
  display: flex;
  align-items: center;
  gap: 8px;
}

.td-head-ico {
  color: var(--accent);
}

.td-head h3 {
  font-size: 15px;
  font-weight: 600;
  color: var(--text-primary);
}

.td-close-btn {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
}

.td-close-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.td-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 16px 18px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.td-target-banner {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  padding: 9px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
  font-size: 13px;
  font-weight: 500;
  color: var(--text-primary);
}

.td-field,
.td-section {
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

.td-hint {
  font-size: 12px;
  color: var(--text-muted);
  line-height: 1.5;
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

.td-preview-box {
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
  overflow: hidden;
}

.td-preview-head {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 8px 12px;
  border-bottom: 1px solid var(--border-subtle);
  font-size: 12px;
  font-weight: 600;
  color: var(--text-secondary);
}

.td-preview-list {
  max-height: 180px;
  overflow-y: auto;
  padding: 6px 12px;
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.td-preview-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-size: 12.5px;
  color: var(--text-primary);
}

.td-preview-row.col {
  flex-direction: column;
  align-items: stretch;
  gap: 2px;
}

.td-pv-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.td-pv-title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.td-pv-meta {
  font-size: 11.5px;
  color: var(--text-muted);
  flex-shrink: 0;
}

.td-pv-badges {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  flex-shrink: 0;
}

.td-badge {
  font-size: 11px;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--bg-hover);
  color: var(--text-secondary);
}

.td-badge.warn {
  background: rgba(217, 119, 6, 0.14);
  color: var(--warning, #b45309);
}

.td-pv-note {
  font-size: 11px;
  color: var(--text-muted);
}

.td-preview-more {
  font-size: 11.5px;
  color: var(--text-muted);
  padding-top: 2px;
}

.td-error {
  font-size: 12.5px;
  color: var(--danger);
  line-height: 1.5;
}

.td-foot {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  padding: 12px 18px;
  border-top: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.td-btn-primary,
.td-btn-outline,
.td-btn-ghost {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  padding: 7px 14px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  font-weight: 500;
  white-space: nowrap;
}

.td-btn-primary {
  background: var(--accent);
  color: #fff;
}

.td-btn-primary:hover:not(:disabled) {
  background: var(--accent-hover);
}

.td-btn-primary:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.td-btn-outline {
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
}

.td-btn-outline:hover:not(:disabled) {
  background: var(--bg-hover);
}

.td-btn-ghost {
  color: var(--text-secondary);
}

.td-btn-ghost:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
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

@media (max-width: 767px) {
  .td-mask {
    padding: 0;
    align-items: stretch;
  }

  .td-card {
    width: 100%;
    max-width: 100%;
    height: 100%;
    max-height: 100%;
    border-radius: 0;
    border: none;
    padding-top: env(safe-area-inset-top, 0px);
    padding-bottom: env(safe-area-inset-bottom, 0px);
  }

  .td-inline-row {
    flex-direction: column;
    align-items: stretch;
  }
}
</style>
