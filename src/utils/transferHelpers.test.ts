import { afterEach, describe, expect, it, vi } from "vitest";
import type { BookSummary } from "@/types/models";
import {
  arrayBufferToBase64,
  buildExportScope,
  CONFLICT_STRATEGY_OPTIONS,
  formatBatchResult,
  getDefaultExportFormat,
  getExportFormatOptions,
  getImportFileAccept,
  getTransferDialogTitle,
  getTransferTargetSummary,
  isExportTransferMode,
  isStructuredImportMode,
  mergeStructuredImportFiles,
  stripTextExtension,
  triggerBrowserDownload,
} from "@/utils/transferHelpers";

function makeBookSummary(overrides: Partial<BookSummary> = {}): BookSummary {
  return {
    id: "book-1",
    title: "测试作品",
    status: "ongoing",
    updatedAt: "2026-01-01T00:00:00Z",
    order: 0,
    totalWords: 1200,
    coverPath: null,
    ...overrides,
  };
}

describe("transferHelpers", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("identifies export and structured import modes", () => {
    expect(isExportTransferMode("export-book")).toBe(true);
    expect(isExportTransferMode("export-notes")).toBe(true);
    expect(isExportTransferMode("import-book")).toBe(false);
    expect(isExportTransferMode("import-chapters")).toBe(false);

    expect(isStructuredImportMode("import-entities")).toBe(true);
    expect(isStructuredImportMode("import-outlines")).toBe(true);
    expect(isStructuredImportMode("import-notes")).toBe(true);
    expect(isStructuredImportMode("import-book")).toBe(false);
    expect(isStructuredImportMode("import-chapters")).toBe(false);
  });

  it("computes dialog titles and target summaries across modes", () => {
    const book = makeBookSummary();
    expect(getTransferDialogTitle({ mode: "import-book" })).toBe("导入书籍");
    expect(getTransferDialogTitle({ mode: "export-book", book })).toBe("导出书籍");
    expect(
      getTransferDialogTitle({
        mode: "export-chapters",
        bookId: book.id,
        bookTitle: book.title,
        scope: { volume: { volumeId: "vol-1" } },
        scopeLabel: "分卷：第一卷",
      }),
    ).toBe("导出分卷");
    expect(
      getTransferDialogTitle({
        mode: "export-chapters",
        bookId: book.id,
        bookTitle: book.title,
        scope: { chapters: { chapterIds: ["ch-1"] } },
        scopeLabel: "已选 1 章",
      }),
    ).toBe("导出章节");
    expect(
      getTransferDialogTitle({
        mode: "import-entities",
        bookId: book.id,
        bookTitle: book.title,
      }),
    ).toBe("导入设定");
    expect(
      getTransferDialogTitle({
        mode: "export-outlines",
        bookId: book.id,
        bookTitle: book.title,
        scopes: null,
        scopeLabel: "全部大纲",
      }),
    ).toBe("导出大纲");
    expect(
      getTransferDialogTitle({
        mode: "import-notes",
        bookId: book.id,
        bookTitle: book.title,
      }),
    ).toBe("导入笔记");

    expect(getTransferTargetSummary({ mode: "import-book" })).toBe("");
    expect(getTransferTargetSummary({ mode: "export-book", book })).toBe("《测试作品》 · 整本书");
    expect(
      getTransferTargetSummary({
        mode: "export-notes",
        bookId: book.id,
        bookTitle: book.title,
        noteIds: null,
        scopeLabel: "全部笔记",
      }),
    ).toBe("《测试作品》 · 全部笔记");
    expect(
      getTransferTargetSummary({
        mode: "import-chapters",
        bookId: book.id,
        bookTitle: book.title,
      }),
    ).toBe("《测试作品》");
  });

  it("returns default formats, format options, file accept filters, and conflict strategies", () => {
    expect(getDefaultExportFormat("export-book")).toBe("txt");
    expect(getDefaultExportFormat("export-chapters")).toBe("txt");
    expect(getDefaultExportFormat("export-entities")).toBe("markdown");
    expect(getDefaultExportFormat("export-outlines")).toBe("markdown");
    expect(getDefaultExportFormat("export-notes")).toBe("markdown");

    expect(getExportFormatOptions("export-book").map((o) => o.value)).toEqual([
      "txt",
      "markdown",
      "paperkiteZip",
    ]);
    expect(getExportFormatOptions("export-chapters").map((o) => o.value)).toEqual([
      "txt",
      "markdown",
    ]);
    expect(getExportFormatOptions("export-notes").map((o) => o.value)).toEqual([
      "markdown",
      "txt",
    ]);

    expect(getImportFileAccept("import-book")).toContain(".zip");
    expect(getImportFileAccept("import-chapters")).not.toContain(".zip");
    expect(CONFLICT_STRATEGY_OPTIONS.map((o) => o.value)).toEqual([
      "keepBoth",
      "overwrite",
      "skip",
    ]);
  });

  it("strips supported text extensions case-insensitively", () => {
    expect(stripTextExtension("第一章.txt")).toBe("第一章");
    expect(stripTextExtension("设定甲.MD")).toBe("设定甲");
    expect(stripTextExtension("大纲.markdown")).toBe("大纲");
    expect(stripTextExtension("书包.zip")).toBe("书包.zip");
  });

  it("encodes ArrayBuffer to base64 across multiple chunks", () => {
    const empty = new Uint8Array(0);
    expect(arrayBufferToBase64(empty.buffer)).toBe("");

    const hello = new TextEncoder().encode("Hello Paperkite!");
    expect(arrayBufferToBase64(hello.buffer)).toBe(btoa("Hello Paperkite!"));

    const largeLen = 0x8000 + 257;
    const large = new Uint8Array(largeLen);
    for (let i = 0; i < largeLen; i += 1) {
      large[i] = i % 256;
    }
    const encoded = arrayBufferToBase64(large.buffer);
    const decoded = atob(encoded);
    expect(decoded.length).toBe(largeLen);
    expect(decoded.charCodeAt(0)).toBe(0);
    expect(decoded.charCodeAt(0x8000)).toBe(0);
    expect(decoded.charCodeAt(largeLen - 1)).toBe((largeLen - 1) % 256);
  });

  it("merges structured import files and wraps plain files with headers", () => {
    const entities = mergeStructuredImportFiles("import-entities", [
      { name: "角色甲.md", content: "  简介内容  " },
      { name: "空白.txt", content: "   " },
      { name: "已格式化.md", content: "=== 设定：角色乙 ===\n名称: 角色乙\n---\n内容" },
    ]);
    expect(entities).toBe(
      "=== 设定：角色甲 ===\n名称: 角色甲\n---\n简介内容\n\n\n=== 设定：角色乙 ===\n名称: 角色乙\n---\n内容",
    );

    const outlines = mergeStructuredImportFiles("import-outlines", [
      { name: "总纲一.txt", content: "主线概览" },
      { name: "已格式化.md", content: "=== 大纲：卷一 ===\n类型: 卷纲\n---\n内容" },
    ]);
    expect(outlines).toBe(
      "=== 大纲：总纲一 ===\n类型: 总纲\n标题: 总纲一\n---\n主线概览\n\n\n=== 大纲：卷一 ===\n类型: 卷纲\n---\n内容",
    );

    const notes = mergeStructuredImportFiles("import-notes", [
      { name: "笔记一.markdown", content: "灵感记录" },
      { name: "已格式化.md", content: "=== 笔记：笔记二 ===\n标题: 笔记二\n---\n内容" },
    ]);
    expect(notes).toBe(
      "=== 笔记：笔记一 ===\n标题: 笔记一\n---\n灵感记录\n\n\n=== 笔记：笔记二 ===\n标题: 笔记二\n---\n内容",
    );
  });

  it("builds export scopes and returns null for import requests", () => {
    const book = makeBookSummary();
    expect(buildExportScope({ mode: "export-book", book })).toEqual({
      bookId: "book-1",
      scope: "book",
    });
    expect(
      buildExportScope({
        mode: "export-chapters",
        bookId: "book-1",
        bookTitle: "测试作品",
        scope: { volume: { volumeId: "vol-1" } },
        scopeLabel: "分卷：第一卷",
      }),
    ).toEqual({
      bookId: "book-1",
      scope: { volume: { volumeId: "vol-1" } },
    });
    expect(
      buildExportScope({
        mode: "export-entities",
        bookId: "book-1",
        bookTitle: "测试作品",
        entityIds: ["ent-1"],
        scopeLabel: "已选 1 项",
      }),
    ).toEqual({
      bookId: "book-1",
      scope: { entities: { entityIds: ["ent-1"] } },
    });
    expect(
      buildExportScope({
        mode: "export-outlines",
        bookId: "book-1",
        bookTitle: "测试作品",
        scopes: [{ book: { outlineId: "outline-1" } }],
        scopeLabel: "总纲",
      }),
    ).toEqual({
      bookId: "book-1",
      scope: { outlines: { scopes: [{ book: { outlineId: "outline-1" } }] } },
    });
    expect(
      buildExportScope({
        mode: "export-notes",
        bookId: "book-1",
        bookTitle: "测试作品",
        noteIds: null,
        scopeLabel: "全部笔记",
      }),
    ).toEqual({
      bookId: "book-1",
      scope: { notes: { noteIds: null } },
    });
    expect(buildExportScope({ mode: "import-book" })).toBeNull();
  });

  it("formats batch import summaries", () => {
    expect(
      formatBatchResult("设定", { importedCount: 2, overwrittenCount: 1, skippedCount: 3 }),
    ).toBe("设定导入完成：新增 2，覆盖 1，跳过 3");
    expect(
      formatBatchResult("大纲", { importedCount: 1, overwrittenCount: 0, skippedCount: 0 }),
    ).toBe("大纲导入完成：新增 1");
    expect(
      formatBatchResult("笔记", { importedCount: 0, overwrittenCount: 0, skippedCount: 0 }),
    ).toBe("未导入新的笔记");
  });

  it("triggers a browser blob download and revokes object URL after 1000ms", () => {
    vi.useFakeTimers();
    try {
      const createObjectURL = vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:test-url");
      const revokeObjectURL = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => {});
      const anchor = {
        href: "",
        download: "",
        click: vi.fn(),
      };
      const appendChild = vi.fn();
      const removeChild = vi.fn();
      vi.stubGlobal("document", {
        createElement: vi.fn(() => anchor),
        body: {
          appendChild,
          removeChild,
        },
      });

      triggerBrowserDownload("测试作品.txt", "正文内容");

      expect(createObjectURL).toHaveBeenCalledTimes(1);
      const blobArg = createObjectURL.mock.calls[0][0] as Blob;
      expect(blobArg).toBeInstanceOf(Blob);
      expect(blobArg.type).toBe("text/plain;charset=utf-8");
      expect(anchor.href).toBe("blob:test-url");
      expect(anchor.download).toBe("测试作品.txt");
      expect(appendChild).toHaveBeenCalledWith(anchor);
      expect(anchor.click).toHaveBeenCalledTimes(1);
      expect(removeChild).toHaveBeenCalledWith(anchor);

      expect(revokeObjectURL).not.toHaveBeenCalled();
      vi.advanceTimersByTime(999);
      expect(revokeObjectURL).not.toHaveBeenCalled();
      vi.advanceTimersByTime(1);
      expect(revokeObjectURL).toHaveBeenCalledWith("blob:test-url");
    } finally {
      vi.useRealTimers();
    }
  });
});
