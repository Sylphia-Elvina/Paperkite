<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { Download, FileText, Upload } from "@lucide/vue";
import { api, isTauriRuntime } from "@/api/tauri";
import AppStateNotice from "@/components/common/AppStateNotice.vue";
import AppWorkflowShell from "@/components/common/AppWorkflowShell.vue";
import type { AppSelectOption } from "@/components/common/AppSelect.vue";
import TransferExportPanel from "@/components/transfer/TransferExportPanel.vue";
import TransferImportPanel from "@/components/transfer/TransferImportPanel.vue";
import { useModalLauncherStore, type TransferDialogRequest } from "@/stores/modalLauncher";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type {
  ExportFormat,
  ImportBookBundlePreview,
  ImportChapterPreview,
  ImportConflictStrategy,
  ImportEntityPreview,
  ImportNotePreview,
  ImportOutlinePreview,
} from "@/types/models";
import { formatErrorMessage } from "@/utils/error";
import {
  arrayBufferToBase64,
  buildExportScope,
  formatBatchResult,
  getDefaultExportFormat,
  getExportFormatOptions,
  getImportFileAccept,
  getTransferDialogTitle,
  getTransferTargetSummary,
  isExportTransferMode,
  mergeStructuredImportFiles,
  stripTextExtension,
  triggerBrowserDownload,
} from "@/utils/transferHelpers";

const props = defineProps<{
  request: TransferDialogRequest;
}>();

const emit = defineEmits<{
  (e: "close"): void;
}>();

const ws = useWorkspaceStore();
const ui = useUiStore();
const sync = useSyncStore();
const operationLock = useOperationLockStore();
const launcher = useModalLauncherStore();

const isExportMode = computed(() => isExportTransferMode(props.request.mode));
const dialogTitle = computed(() => getTransferDialogTitle(props.request));
const targetBookSummary = computed(() => getTransferTargetSummary(props.request));

// ---------- Export State ----------
const exportFormat = ref<ExportFormat>("txt");
const indentParagraphs = ref(ui.typography.docFormatting.chapter.firstLineIndent);
const blankLineBetweenParagraphs = ref(
  ui.typography.docFormatting.chapter.paragraphBlankLine !== "none",
);
const includeTitles = ref(true);
const includeEntities = ref(false);
const includeOutlines = ref(false);
const includeNotes = ref(false);
const exporting = ref(false);

const exportFormatOptions = computed<AppSelectOption[]>(() =>
  getExportFormatOptions(props.request.mode),
);

const showTypographyOptions = computed(
  () =>
    (props.request.mode === "export-book" || props.request.mode === "export-chapters") &&
    exportFormat.value !== "paperkiteZip",
);

// ---------- Import State ----------
const importTitle = ref("");
const importRawText = ref("");
const importFilename = ref<string | null>(null);
const importPattern = ref("");
const importVolumeId = ref("");
const importStrategy = ref<ImportConflictStrategy>("keepBoth");
const importing = ref(false);
const previewing = ref(false);
let previewSeq = 0;
const errorMsg = ref<string | null>(null);
const isBusy = computed(() => exporting.value || importing.value || previewing.value);

function handleClose() {
  if (isBusy.value) return;
  emit("close");
}

defineExpose({
  isBusy: () => isBusy.value,
});

const chapterPreviews = ref<ImportChapterPreview[]>([]);
const entityPreviews = ref<ImportEntityPreview[]>([]);
const outlinePreviews = ref<ImportOutlinePreview[]>([]);
const notePreviews = ref<ImportNotePreview[]>([]);

// Zip book bundle state (import-book only)
const zipBase64 = ref<string | null>(null);
const zipFilePath = ref<string | null>(null);
const zipFileStaged = ref(false);
const zipFilename = ref("");
const bundlePreview = ref<ImportBookBundlePreview | null>(null);
const bundleIncludeEntities = ref(true);
const bundleIncludeOutlines = ref(true);
const bundleIncludeNotes = ref(true);
const bundleIncludeCover = ref(true);

const supportsNativeBundlePicker = computed(
  () => props.request.mode === "import-book" && isTauriRuntime(),
);

const isBundleSelected = computed(
  () =>
    props.request.mode === "import-book" &&
    Boolean((zipFilePath.value || zipBase64.value) && bundlePreview.value),
);

const fileAccept = computed(() =>
  supportsNativeBundlePicker.value ? ".txt,.md,.markdown" : getImportFileAccept(props.request.mode),
);

const volumeOptions = computed<AppSelectOption[]>(() => {
  const opts: AppSelectOption[] = [{ value: "", label: "无卷直属" }];
  const vols = [...(ws.currentBook?.volumes ?? [])].sort((a, b) => a.order - b.order);
  for (const v of vols) {
    opts.push({ value: v.id, label: v.title });
  }
  return opts;
});

watch(
  () => props.request,
  (req) => {
    errorMsg.value = null;
    exportFormat.value = getDefaultExportFormat(req.mode);
    indentParagraphs.value = ui.typography.docFormatting.chapter.firstLineIndent;
    blankLineBetweenParagraphs.value =
      ui.typography.docFormatting.chapter.paragraphBlankLine !== "none";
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
    previewSeq += 1;
    previewing.value = false;
    chapterPreviews.value = [];
    entityPreviews.value = [];
    outlinePreviews.value = [];
    notePreviews.value = [];
    cleanupStagedBundle();
    zipBase64.value = null;
    zipFilePath.value = null;
    zipFileStaged.value = false;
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
  if (props.request.mode === "export-book" && fmt === "paperkiteZip" && prev !== "paperkiteZip") {
    includeEntities.value = true;
    includeOutlines.value = true;
    includeNotes.value = true;
  }
});

function cleanupStagedBundle() {
  if (zipFilePath.value && zipFileStaged.value && isTauriRuntime()) {
    const stalePath = zipFilePath.value;
    void api.discardStagedImportFile(stalePath).catch(() => {});
  }
}

function clearBundleSelection() {
  previewSeq += 1;
  previewing.value = false;
  cleanupStagedBundle();
  zipBase64.value = null;
  zipFilePath.value = null;
  zipFileStaged.value = false;
  zipFilename.value = "";
  bundlePreview.value = null;
  errorMsg.value = null;
}

async function handlePickNativeBundle() {
  if (props.request.mode !== "import-book" || !isTauriRuntime() || isBusy.value) return;
  const seq = ++previewSeq;
  errorMsg.value = null;
  previewing.value = true;
  let pickedPath: string | null = null;
  let pickedIsStaged = false;
  try {
    const picked = await api.pickImportFile("bundle");
    if (seq !== previewSeq) {
      if (picked.picked && picked.path && picked.isStaged) {
        void api.discardStagedImportFile(picked.path).catch(() => {});
      }
      return;
    }
    if (picked.cancelled || !picked.picked || !picked.path) {
      return;
    }
    pickedPath = picked.path;
    pickedIsStaged = picked.isStaged;
    const preview = await api.previewImportBookBundlePath(picked.path);
    if (seq !== previewSeq) {
      if (pickedPath && pickedIsStaged) {
        void api.discardStagedImportFile(pickedPath).catch(() => {});
      }
      return;
    }
    cleanupStagedBundle();
    zipBase64.value = null;
    zipFilePath.value = picked.path;
    zipFileStaged.value = picked.isStaged;
    zipFilename.value = picked.displayName || "book.paperkite.zip";
    bundlePreview.value = preview;
    importTitle.value = preview.title;
    importRawText.value = "";
    chapterPreviews.value = [];
    bundleIncludeEntities.value = preview.entityCount > 0;
    bundleIncludeOutlines.value = preview.outlineCount > 0;
    bundleIncludeNotes.value = preview.noteCount > 0;
    bundleIncludeCover.value = preview.hasCover;
    pickedPath = null;
    pickedIsStaged = false;
  } catch (err) {
    if (pickedPath && pickedIsStaged) {
      void api.discardStagedImportFile(pickedPath).catch(() => {});
    }
    if (seq === previewSeq) {
      errorMsg.value = formatErrorMessage(err);
    }
  } finally {
    if (seq === previewSeq) {
      previewing.value = false;
    }
  }
}

onBeforeUnmount(() => {
  previewSeq += 1;
  cleanupStagedBundle();
});

async function handleFilePicked(event: Event) {
  const input = event.target as HTMLInputElement;
  const files = Array.from(input.files ?? []);
  input.value = "";
  if (files.length === 0 || isBusy.value) return;

  errorMsg.value = null;
  const first = files[0];

  if (props.request.mode === "import-book" && first.name.toLowerCase().endsWith(".zip")) {
    clearBundleSelection();
    if (isTauriRuntime()) {
      errorMsg.value = "请点击「选择书包文件 (.zip)」按钮导入整书压缩包";
      return;
    }
    const seq = ++previewSeq;
    previewing.value = true;
    try {
      const buf = await first.arrayBuffer();
      if (seq !== previewSeq) return;
      const b64 = arrayBufferToBase64(buf);
      const preview = await api.previewImportBookBundle(b64);
      if (seq !== previewSeq) return;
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
      if (seq === previewSeq) {
        clearBundleSelection();
        errorMsg.value = formatErrorMessage(err);
      }
    } finally {
      if (seq === previewSeq) {
        previewing.value = false;
      }
    }
    return;
  }

  const wasBundle = isBundleSelected.value;
  clearBundleSelection();
  if (wasBundle) {
    importTitle.value = "";
  }
  const seq = ++previewSeq;
  previewing.value = true;
  let readyForPreview = false;
  try {
    if (files.length === 1) {
      const text = await first.text();
      if (seq !== previewSeq) return;
      importFilename.value = first.name;
      if (props.request.mode === "import-book" && (wasBundle || !importTitle.value.trim())) {
        importTitle.value = stripTextExtension(first.name);
      }
      importRawText.value = text;
    } else {
      const fileContents = await Promise.all(
        files.map(async (file) => ({ name: file.name, content: await file.text() })),
      );
      if (seq !== previewSeq) return;
      importFilename.value = files[0].name;
      importRawText.value = mergeStructuredImportFiles(props.request.mode, fileContents);
    }
    readyForPreview = true;
  } catch (err) {
    if (seq === previewSeq) {
      errorMsg.value = formatErrorMessage(err);
    }
  } finally {
    if (!readyForPreview && seq === previewSeq) {
      previewing.value = false;
    }
  }

  if (readyForPreview) {
    await runPreview();
  }
}

async function runPreview() {
  if (exporting.value || importing.value) return;
  const seq = ++previewSeq;
  errorMsg.value = null;
  if (!importRawText.value.trim()) {
    chapterPreviews.value = [];
    entityPreviews.value = [];
    outlinePreviews.value = [];
    notePreviews.value = [];
    previewing.value = false;
    return;
  }
  previewing.value = true;
  try {
    switch (props.request.mode) {
      case "import-book":
      case "import-chapters": {
        const res = await api.previewImportTxt(
          importRawText.value,
          importPattern.value.trim() || null,
        );
        if (seq !== previewSeq) return;
        chapterPreviews.value = res;
        break;
      }
      case "import-entities": {
        const res = await api.previewImportEntities({
          bookId: props.request.bookId,
          rawText: importRawText.value,
          filename: importFilename.value,
        });
        if (seq !== previewSeq) return;
        entityPreviews.value = res;
        break;
      }
      case "import-outlines": {
        const res = await api.previewImportOutlines({
          bookId: props.request.bookId,
          rawText: importRawText.value,
          filename: importFilename.value,
        });
        if (seq !== previewSeq) return;
        outlinePreviews.value = res;
        break;
      }
      case "import-notes": {
        const res = await api.previewImportNotes({
          bookId: props.request.bookId,
          rawText: importRawText.value,
          filename: importFilename.value,
        });
        if (seq !== previewSeq) return;
        notePreviews.value = res;
        break;
      }
    }
  } catch (err) {
    if (seq === previewSeq) {
      errorMsg.value = formatErrorMessage(err);
    }
  } finally {
    if (seq === previewSeq) {
      previewing.value = false;
    }
  }
}

async function handleExport() {
  const req = buildExportScope(props.request);
  if (!req || exporting.value) return;
  errorMsg.value = null;
  exporting.value = true;
  try {
    const flushed = await ws.flushPendingSaves();
    if (!flushed) {
      errorMsg.value = "当前存在未保存成功的修改，请先保存后再执行导出";
      return;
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
      const downgradeZip = exportFormat.value === "paperkiteZip";
      const out = await api.exportBook({
        bookId: req.bookId,
        scope: req.scope,
        format: downgradeZip ? "markdown" : exportFormat.value,
        options,
      });
      triggerBrowserDownload(out.suggestedFilename, out.content);
      ws.showToast(
        downgradeZip
          ? "浏览器预览环境暂不支持便携书包，已改用 Markdown 导出"
          : `已导出 ${out.suggestedFilename}`,
      );
      emit("close");
    }
  } catch (err) {
    errorMsg.value = formatErrorMessage(err);
  } finally {
    exporting.value = false;
  }
}

const canSubmitImport = computed(() => {
  if (previewing.value) return false;
  if (importing.value) return false;
  if (props.request.mode === "import-book") {
    if (isBundleSelected.value) {
      return Boolean(importTitle.value.trim());
    }
    return Boolean(importTitle.value.trim() && importRawText.value.trim());
  }
  return Boolean(importRawText.value.trim());
});

async function runPostImportEffect(task: () => Promise<void>) {
  try {
    await task();
  } catch (err) {
    ws.setError(err);
  }
}

async function handleImportSubmit() {
  if (!canSubmitImport.value || operationLock.isLocked) return;
  if (sync.syncing) {
    errorMsg.value = "当前正在执行云端同步，请等待同步完成后再执行导入";
    return;
  }
  errorMsg.value = null;
  importing.value = true;
  sync.pauseAutoSync();
  try {
    const flushed = await ws.flushPendingSaves();
    if (!flushed) {
      errorMsg.value = "当前存在未保存成功的修改，请先保存后再执行导入";
      return;
    }
    if (operationLock.isLocked) return;
    if (sync.syncing) {
      errorMsg.value = "当前正在执行云端同步，请等待同步完成后再执行导入";
      return;
    }
    await operationLock.runLocked(
      {
        title: "正在导入数据",
        detail: "请勿关闭窗口，等待导入完成…",
        delayMs: 0,
      },
      async () => {
        if (props.request.mode === "import-book") {
          if (isBundleSelected.value && (zipFilePath.value || zipBase64.value)) {
            const bundleOptions = {
              titleOverride: importTitle.value.trim() || null,
              includeEntities: bundleIncludeEntities.value,
              includeOutlines: bundleIncludeOutlines.value,
              includeNotes: bundleIncludeNotes.value,
              includeCover: bundleIncludeCover.value,
            };
            const created = zipFilePath.value
              ? await api.executeImportBookBundlePath({
                  path: zipFilePath.value,
                  options: bundleOptions,
                })
              : await api.executeImportBookBundle({
                  zipBase64: zipBase64.value!,
                  options: bundleOptions,
                });
            // Staged file is consumed and removed by backend on execute
            zipFilePath.value = null;
            zipFileStaged.value = false;
            await runPostImportEffect(async () => {
              await ws.refreshWorkspace();
              await ws.refreshBookCovers();
            });
            ws.notifyMutation();
            await runPostImportEffect(() => ws.openBookInTab(created.id));
            ws.showToast(`已导入《${created.title}》，共 ${created.chapters.length} 章`);
            emit("close");
            return;
          }

          const title = importTitle.value.trim();
          const imported = await api.importTxtAsNewBook({
            title,
            author: "",
            summary: "",
            rawText: importRawText.value,
            pattern: importPattern.value.trim() || null,
            fallbackTitle: title,
          });
          await runPostImportEffect(() => ws.refreshWorkspace());
          ws.notifyMutation();
          await runPostImportEffect(() => ws.openBookInTab(imported.book.id));
          ws.showToast(`已导入《${imported.book.title}》，共 ${imported.chapters.length} 章`);
          emit("close");
          return;
        }

        if (props.request.mode === "import-chapters") {
          const chapters = await api.executeImportTxt({
            bookId: props.request.bookId,
            volumeId: importVolumeId.value || null,
            rawText: importRawText.value,
            pattern: importPattern.value.trim() || null,
            fallbackTitle: importFilename.value ? stripTextExtension(importFilename.value) : null,
          });
          await runPostImportEffect(() => ws.refreshCurrentBookTree());
          launcher.notifyAllChaptersUpdated();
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
          await runPostImportEffect(() => ws.refreshEntities());
          launcher.notifyEntityRestored("*");
          ws.notifyMutation();
          ws.showToast(formatBatchResult("设定", res));
          emit("close");
          return;
        }

        if (props.request.mode === "import-outlines") {
          const bookId = props.request.bookId;
          const res = await api.executeImportOutlines({
            bookId,
            rawText: importRawText.value,
            filename: importFilename.value,
            strategy: importStrategy.value,
          });
          await runPostImportEffect(async () => {
            await ws.refreshCurrentBookTree();
            if (ws.currentBook?.id === bookId && ws.currentChapterId) {
              const fresh = await api.readOutline(bookId, {
                chapter: { chapterId: ws.currentChapterId },
              });
              ws.syncChapterOutlineFromTab(ws.currentChapterId, fresh.content);
            }
          });
          launcher.notifyAllOutlinesUpdated();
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
          await runPostImportEffect(() => ws.refreshBookNotes());
          launcher.notifyAllNotesUpdated();
          ws.notifyMutation();
          ws.showToast(formatBatchResult("笔记", res));
          emit("close");
        }
      },
    );
  } catch (err) {
    errorMsg.value = formatErrorMessage(err);
  } finally {
    sync.resumeAutoSync();
    importing.value = false;
  }
}
</script>

<template>
  <AppWorkflowShell
    :title="dialogTitle"
    aria-label="导入与导出"
    size="md"
    height="auto"
    :z-index-offset="5"
    :close-disabled="isBusy"
    @close="handleClose"
  >
    <template #icon>
      <Upload v-if="isExportMode" :size="16" />
      <Download v-else :size="16" />
    </template>

    <div class="td-body">
      <div v-if="targetBookSummary" class="td-target-banner">
        <FileText :size="14" />
        <span>{{ targetBookSummary }}</span>
      </div>

      <TransferExportPanel
        v-if="isExportMode"
        v-model:export-format="exportFormat"
        v-model:include-titles="includeTitles"
        v-model:indent-paragraphs="indentParagraphs"
        v-model:blank-line-between-paragraphs="blankLineBetweenParagraphs"
        v-model:include-entities="includeEntities"
        v-model:include-outlines="includeOutlines"
        v-model:include-notes="includeNotes"
        :mode="request.mode"
        :export-format-options="exportFormatOptions"
        :show-typography-options="showTypographyOptions"
      />

      <TransferImportPanel
        v-else
        v-model:bundle-include-entities="bundleIncludeEntities"
        v-model:bundle-include-outlines="bundleIncludeOutlines"
        v-model:bundle-include-notes="bundleIncludeNotes"
        v-model:bundle-include-cover="bundleIncludeCover"
        v-model:import-title="importTitle"
        v-model:import-volume-id="importVolumeId"
        v-model:import-strategy="importStrategy"
        v-model:import-pattern="importPattern"
        v-model:import-raw-text="importRawText"
        :mode="request.mode"
        :file-accept="fileAccept"
        :supports-native-bundle-picker="supportsNativeBundlePicker"
        :is-bundle-selected="isBundleSelected"
        :zip-filename="zipFilename"
        :import-filename="importFilename"
        :bundle-preview="bundlePreview"
        :volume-options="volumeOptions"
        :previewing="previewing"
        :disabled="isBusy"
        :chapter-previews="chapterPreviews"
        :entity-previews="entityPreviews"
        :outline-previews="outlinePreviews"
        :note-previews="notePreviews"
        @file-picked="handleFilePicked"
        @pick-native-bundle="handlePickNativeBundle"
        @clear-bundle="clearBundleSelection"
        @run-preview="runPreview"
      />

      <AppStateNotice v-if="errorMsg" variant="error" :message="errorMsg" compact />
    </div>

    <template #footer>
      <button type="button" class="td-btn-ghost" :disabled="isBusy" @click="handleClose">取消</button>
      <button
        v-if="isExportMode"
        type="button"
        class="td-btn-primary"
        :disabled="exporting"
        @click="handleExport"
      >
        {{ exporting ? "正在导出…" : "选择路径并导出" }}
      </button>
      <button
        v-else
        type="button"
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
    </template>
  </AppWorkflowShell>
</template>

<style scoped>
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
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
  font-size: 13px;
  font-weight: 500;
  color: var(--text-primary);
}

.td-btn-primary,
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

.td-btn-primary:active:not(:disabled) {
  background: var(--accent-hover);
}

.td-btn-primary:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.td-btn-ghost {
  color: var(--text-secondary);
}

.td-btn-ghost:active:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

@media (hover: hover) and (pointer: fine) {
  .td-btn-primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }

  .td-btn-ghost:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

@media (max-width: 767px) {
  .td-body {
    padding: 14px 14px 20px;
  }
}
</style>
