import type { AppSelectOption } from "@/components/common/AppSelect.vue";
import type { TransferDialogRequest } from "@/stores/modalLauncher";
import type {
  ExportFormat,
  ExportScope,
  ImportBatchResult,
} from "@/types/models";

export const CONFLICT_STRATEGY_OPTIONS: AppSelectOption[] = [
  { value: "keepBoth", label: "保留两份", hint: "重名自动加序号" },
  { value: "overwrite", label: "覆盖同名项", hint: "替换现有内容" },
  { value: "skip", label: "跳过同名项", hint: "仅导入新条目" },
];

export function isExportTransferMode(mode: TransferDialogRequest["mode"]): boolean {
  return mode.startsWith("export-");
}

export function isStructuredImportMode(mode: TransferDialogRequest["mode"]): boolean {
  return (
    mode === "import-entities" ||
    mode === "import-outlines" ||
    mode === "import-notes"
  );
}

export function getTransferDialogTitle(request: TransferDialogRequest): string {
  switch (request.mode) {
    case "import-book":
      return "导入书籍";
    case "export-book":
      return "导出书籍";
    case "import-chapters":
      return "导入章节";
    case "export-chapters":
      return request.scopeLabel.startsWith("分卷") ? "导出分卷" : "导出章节";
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
}

export function getTransferTargetSummary(request: TransferDialogRequest): string {
  if (request.mode === "export-book") {
    return `《${request.book.title}》 · 整本书`;
  }
  if (request.mode === "import-book") {
    return "";
  }
  if ("scopeLabel" in request) {
    return `《${request.bookTitle}》 · ${request.scopeLabel}`;
  }
  return `《${request.bookTitle}》`;
}

export function getDefaultExportFormat(mode: TransferDialogRequest["mode"]): ExportFormat {
  if (mode === "export-entities" || mode === "export-outlines" || mode === "export-notes") {
    return "markdown";
  }
  return "txt";
}

export function getExportFormatOptions(mode: TransferDialogRequest["mode"]): AppSelectOption[] {
  if (mode === "export-book") {
    return [
      { value: "txt", label: "TXT 纯文本 (.txt)", hint: "通用阅读" },
      { value: "markdown", label: "Markdown (.md)", hint: "带标题层级" },
      { value: "paperkiteZip", label: "Paperkite 书包 (.zip)", hint: "完整无损" },
    ];
  }
  if (mode === "export-chapters") {
    return [
      { value: "txt", label: "TXT 纯文本 (.txt)" },
      { value: "markdown", label: "Markdown (.md)" },
    ];
  }
  return [
    { value: "markdown", label: "Markdown (.md)", hint: "推荐，便于阅读与导回" },
    { value: "txt", label: "TXT 纯文本 (.txt)" },
  ];
}

export function getImportFileAccept(mode: TransferDialogRequest["mode"]): string {
  if (mode === "import-book") {
    return ".txt,.md,.markdown,.zip,text/plain,application/zip";
  }
  return ".txt,.md,.markdown,text/plain";
}

export function stripTextExtension(filename: string): string {
  return filename.replace(/\.(txt|md|markdown)$/i, "");
}

export function arrayBufferToBase64(buffer: ArrayBuffer): string {
  const bytes = new Uint8Array(buffer);
  const chunkSize = 0x8000;
  let binary = "";
  for (let i = 0; i < bytes.length; i += chunkSize) {
    binary += String.fromCharCode(...bytes.subarray(i, i + chunkSize));
  }
  return btoa(binary);
}

export function mergeStructuredImportFiles(
  mode: TransferDialogRequest["mode"],
  files: ReadonlyArray<{ name: string; content: string }>,
): string {
  const mergedParts: string[] = [];
  for (const file of files) {
    const text = file.content.trim();
    if (!text) continue;
    const stem = stripTextExtension(file.name);
    if (mode === "import-entities" && !text.includes("=== 设定")) {
      mergedParts.push(`=== 设定：${stem} ===\n名称: ${stem}\n---\n${text}`);
    } else if (mode === "import-outlines" && !text.includes("=== 大纲")) {
      mergedParts.push(`=== 大纲：${stem} ===\n类型: 总纲\n标题: ${stem}\n---\n${text}`);
    } else if (mode === "import-notes" && !text.includes("=== 笔记")) {
      mergedParts.push(`=== 笔记：${stem} ===\n标题: ${stem}\n---\n${text}`);
    } else {
      mergedParts.push(text);
    }
  }
  return mergedParts.join("\n\n\n");
}

export function buildExportScope(
  request: TransferDialogRequest,
): { bookId: string; scope: ExportScope } | null {
  switch (request.mode) {
    case "export-book":
      return { bookId: request.book.id, scope: "book" };
    case "export-chapters":
      return { bookId: request.bookId, scope: request.scope };
    case "export-entities":
      return {
        bookId: request.bookId,
        scope: { entities: { entityIds: request.entityIds } },
      };
    case "export-outlines":
      return {
        bookId: request.bookId,
        scope: { outlines: { scopes: request.scopes } },
      };
    case "export-notes":
      return {
        bookId: request.bookId,
        scope: { notes: { noteIds: request.noteIds } },
      };
    default:
      return null;
  }
}

export function formatBatchResult(
  label: string,
  res: Pick<ImportBatchResult, "importedCount" | "overwrittenCount" | "skippedCount">,
): string {
  const parts: string[] = [];
  if (res.importedCount > 0) parts.push(`新增 ${res.importedCount}`);
  if (res.overwrittenCount > 0) parts.push(`覆盖 ${res.overwrittenCount}`);
  if (res.skippedCount > 0) parts.push(`跳过 ${res.skippedCount}`);
  return parts.length > 0 ? `${label}导入完成：${parts.join("，")}` : `未导入新的${label}`;
}

export function triggerBrowserDownload(
  filename: string,
  content: string,
  mimeType = "text/plain;charset=utf-8",
): void {
  const blob = new Blob([content], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  const timerHost = typeof window !== "undefined" ? window : globalThis;
  timerHost.setTimeout(() => URL.revokeObjectURL(url), 1000);
}
