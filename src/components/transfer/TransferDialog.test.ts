// @vitest-environment jsdom
import { nextTick } from "vue";
import { flushPromises, mount } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import TransferDialog from "@/components/transfer/TransferDialog.vue";
import type { TransferDialogRequest } from "@/stores/modalLauncher";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import type { BookMeta, BookSummary, ImportBookBundlePreview } from "@/types/models";
import {
  createComponentGlobal,
  createDeferred,
  createPointerEvent,
  createTestPinia,
  dispatchWindowKeydown,
  getActiveDialogCount,
  resetDialogEnvironment,
} from "@/test-utils/componentHarness";
import { tryCloseTopDialog } from "@/utils/dialogStack";

const runtimeState = vi.hoisted(() => ({
  isTauri: false,
}));

const apiMocks = vi.hoisted(() => ({
  exportAndSave: vi.fn(),
  exportBook: vi.fn(),
  pickImportFile: vi.fn(),
  previewImportBookBundlePath: vi.fn(),
  executeImportBookBundlePath: vi.fn(),
  previewImportBookBundle: vi.fn(),
  executeImportBookBundle: vi.fn(),
  discardStagedImportFile: vi.fn(),
  previewImportTxt: vi.fn(),
  importTxtAsNewBook: vi.fn(),
  executeImportTxt: vi.fn(),
  previewImportEntities: vi.fn(),
  executeImportEntities: vi.fn(),
  previewImportOutlines: vi.fn(),
  executeImportOutlines: vi.fn(),
  previewImportNotes: vi.fn(),
  executeImportNotes: vi.fn(),
  readOutline: vi.fn(),
  writeClientLog: vi.fn(),
}));

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => runtimeState.isTauri,
  api: apiMocks,
}));

function makeBookSummary(overrides: Partial<BookSummary> = {}): BookSummary {
  return {
    id: "bk_1",
    title: "测试作品",
    status: "ongoing",
    updatedAt: "2026-12-28T00:00:00Z",
    order: 0,
    totalWords: 1200,
    coverPath: null,
    ...overrides,
  };
}

function makeBookMeta(overrides: Partial<BookMeta> = {}): BookMeta {
  return {
    schemaVersion: 1,
    id: "bk_new",
    title: "导入作品",
    author: "",
    summary: "",
    status: "ongoing",
    createdAt: "2026-12-28T00:00:00Z",
    updatedAt: "2026-12-28T00:00:00Z",
    volumes: [],
    chapters: [],
    bookOutlines: [],
    entityTagOrder: [],
    noteTagOrder: [],
    extensions: {},
    ...overrides,
  };
}

function makeBundlePreview(overrides: Partial<ImportBookBundlePreview> = {}): ImportBookBundlePreview {
  return {
    title: "书包测试作品",
    author: "测试作者",
    summary: "简介",
    volumeCount: 1,
    chapterCount: 3,
    totalWords: 5000,
    entityCount: 2,
    outlineCount: 1,
    noteCount: 1,
    hasCover: true,
    ...overrides,
  };
}

function triggerBackdropClick(maskEl: HTMLElement) {
  maskEl.dispatchEvent(createPointerEvent("pointerdown", { button: 0, pointerType: "mouse" }));
  maskEl.dispatchEvent(createPointerEvent("pointerup", { button: 0, pointerType: "mouse" }));
  maskEl.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
}

function setFileInputFiles(inputEl: HTMLInputElement, files: File[]) {
  Object.defineProperty(inputEl, "files", {
    value: files,
    configurable: true,
  });
}

describe("TransferDialog", () => {
  const mountedWrappers: Array<{ unmount: () => void }> = [];
  let savedCreateObjectUrlDesc: PropertyDescriptor | undefined;
  let savedRevokeObjectUrlDesc: PropertyDescriptor | undefined;
  let savedScrollIntoViewDesc: PropertyDescriptor | undefined;

  beforeEach(() => {
    vi.clearAllMocks();
    for (const fn of Object.values(apiMocks)) {
      fn.mockReset();
    }
    runtimeState.isTauri = false;
    apiMocks.discardStagedImportFile.mockResolvedValue(undefined);
    apiMocks.writeClientLog.mockResolvedValue(undefined);
    savedCreateObjectUrlDesc = Object.getOwnPropertyDescriptor(URL, "createObjectURL");
    savedRevokeObjectUrlDesc = Object.getOwnPropertyDescriptor(URL, "revokeObjectURL");
    savedScrollIntoViewDesc = Object.getOwnPropertyDescriptor(
      HTMLElement.prototype,
      "scrollIntoView",
    );
    if (typeof HTMLElement.prototype.scrollIntoView !== "function") {
      Object.defineProperty(HTMLElement.prototype, "scrollIntoView", {
        value: () => {},
        configurable: true,
        writable: true,
      });
    }
    resetDialogEnvironment();
  });

  afterEach(() => {
    let activeDialogs = 0;
    try {
      while (mountedWrappers.length > 0) {
        mountedWrappers.pop()?.unmount();
      }
      activeDialogs = getActiveDialogCount();
    } finally {
      vi.useRealTimers();
      vi.restoreAllMocks();
      if (savedCreateObjectUrlDesc) {
        Object.defineProperty(URL, "createObjectURL", savedCreateObjectUrlDesc);
      } else if ("createObjectURL" in URL) {
        delete (URL as unknown as Record<string, unknown>).createObjectURL;
      }
      if (savedRevokeObjectUrlDesc) {
        Object.defineProperty(URL, "revokeObjectURL", savedRevokeObjectUrlDesc);
      } else if ("revokeObjectURL" in URL) {
        delete (URL as unknown as Record<string, unknown>).revokeObjectURL;
      }
      if (savedScrollIntoViewDesc) {
        Object.defineProperty(HTMLElement.prototype, "scrollIntoView", savedScrollIntoViewDesc);
      } else if ("scrollIntoView" in HTMLElement.prototype) {
        delete (HTMLElement.prototype as unknown as Record<string, unknown>).scrollIntoView;
      }
      resetDialogEnvironment();
    }
    expect(activeDialogs).toBe(0);
  });

  function mountDialog(request: TransferDialogRequest) {
    const pinia = createTestPinia();
    const ws = useWorkspaceStore();
    const launcher = useModalLauncherStore();
    const sync = useSyncStore();

    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);
    vi.spyOn(ws, "refreshWorkspace").mockResolvedValue();
    vi.spyOn(ws, "refreshBookCovers").mockResolvedValue();
    vi.spyOn(ws, "refreshCurrentBookTree").mockResolvedValue();
    vi.spyOn(ws, "refreshEntities").mockResolvedValue();
    vi.spyOn(ws, "refreshBookNotes").mockResolvedValue();
    vi.spyOn(ws, "openBookInTab").mockResolvedValue();
    vi.spyOn(ws, "notifyMutation").mockImplementation(() => {});
    vi.spyOn(ws, "showToast").mockImplementation(() => {});

    const wrapper = mount(TransferDialog, {
      props: { request },
      global: createComponentGlobal(pinia),
      attachTo: document.body,
    });
    mountedWrappers.push(wrapper);
    return { wrapper, ws, launcher, sync };
  }

  async function selectExportFormat(wrapper: ReturnType<typeof mount>, labelSubstring: string) {
    const trigger = wrapper.find(".app-select-trigger");
    vi.spyOn(trigger.element, "getBoundingClientRect").mockReturnValue({
      x: 100,
      y: 100,
      top: 100,
      left: 100,
      right: 300,
      bottom: 136,
      width: 200,
      height: 36,
      toJSON: () => ({}),
    } as DOMRect);
    await trigger.trigger("click");
    await nextTick();
    const opts = Array.from(document.body.querySelectorAll<HTMLButtonElement>('[role="option"]'));
    const target = opts.find((el) => el.textContent?.includes(labelSubstring));
    expect(target).toBeDefined();
    target!.click();
    await nextTick();
  }

  it("handles export-book format switch to paperkiteZip, Tauri cancelled/saved, and non-Tauri markdown downgrade download", async () => {
    // Tauri runtime
    runtimeState.isTauri = true;
    const { wrapper } = mountDialog({ mode: "export-book", book: makeBookSummary() });

    expect(wrapper.text()).toContain("排版选项");
    const initialExtraCheckboxes = wrapper.findAll('input[type="checkbox"]').slice(0, 3);
    expect(initialExtraCheckboxes).toHaveLength(3);
    for (const cb of initialExtraCheckboxes) {
      expect((cb.element as HTMLInputElement).checked).toBe(false);
    }

    await selectExportFormat(wrapper, "Paperkite 书包");
    expect(wrapper.text()).not.toContain("排版选项");

    const checkboxes = wrapper.findAll('input[type="checkbox"]');
    expect(checkboxes).toHaveLength(3);
    for (const cb of checkboxes) {
      expect((cb.element as HTMLInputElement).checked).toBe(true);
    }

    // Cancelled keeps modal open
    apiMocks.exportAndSave.mockResolvedValueOnce({
      saved: false,
      cancelled: true,
      savedPath: null,
      suggestedFilename: "test.zip",
    });
    await wrapper.find(".td-btn-primary").trigger("click");
    await flushPromises();
    expect(wrapper.emitted("close")).toBeUndefined();

    // Saved emits close and passes expected exportAndSave params
    apiMocks.exportAndSave.mockResolvedValueOnce({
      saved: true,
      cancelled: false,
      savedPath: "D:/Exports/test.zip",
      suggestedFilename: "test.zip",
    });
    await wrapper.find(".td-btn-primary").trigger("click");
    await flushPromises();
    expect(apiMocks.exportAndSave).toHaveBeenCalledWith(
      expect.objectContaining({
        bookId: "bk_1",
        scope: "book",
        format: "paperkiteZip",
        options: expect.objectContaining({
          includeEntities: true,
          includeOutlines: true,
          includeNotes: true,
        }),
      }),
    );
    expect(wrapper.emitted("close")).toHaveLength(1);

    wrapper.unmount();
    mountedWrappers.pop();

    // Exporting busy state disables submit/cancel/close & blocks tryCloseTopDialog,
    // plus handleExport flush failure and backend rejection recovery
    const expDlg = mountDialog({ mode: "export-book", book: makeBookSummary() });
    const exportDeferred = createDeferred<{
      saved: boolean;
      cancelled: boolean;
      savedPath: string | null;
      suggestedFilename: string;
    }>();
    vi.spyOn(expDlg.ws, "flushPendingSaves").mockResolvedValueOnce(true);
    apiMocks.exportAndSave.mockReturnValueOnce(exportDeferred.promise);
    await expDlg.wrapper.find(".td-btn-primary").trigger("click");
    await nextTick();
    await nextTick();
    expect((expDlg.wrapper.find(".td-btn-primary").element as HTMLButtonElement).disabled).toBe(true);
    expect((expDlg.wrapper.find(".td-btn-ghost").element as HTMLButtonElement).disabled).toBe(true);
    expect((expDlg.wrapper.find(".pk-wf-close-btn").element as HTMLButtonElement).disabled).toBe(true);
    dispatchWindowKeydown("Escape");
    triggerBackdropClick(expDlg.wrapper.find(".pk-wf-mask").element as HTMLElement);
    expect(tryCloseTopDialog()).toBe(true);
    expect(expDlg.wrapper.emitted("close")).toBeUndefined();

    exportDeferred.reject(new Error("导出写入失败"));
    await flushPromises();
    expect(expDlg.wrapper.text()).toContain("导出写入失败");
    expect((expDlg.wrapper.find(".td-btn-primary").element as HTMLButtonElement).disabled).toBe(false);
    expect((expDlg.wrapper.find(".td-btn-ghost").element as HTMLButtonElement).disabled).toBe(false);

    vi.spyOn(expDlg.ws, "flushPendingSaves").mockResolvedValueOnce(false);
    await expDlg.wrapper.find(".td-btn-primary").trigger("click");
    await flushPromises();
    expect(expDlg.wrapper.text()).toContain("未保存成功");
    expect((expDlg.wrapper.find(".td-btn-primary").element as HTMLButtonElement).disabled).toBe(false);

    expDlg.wrapper.unmount();
    mountedWrappers.pop();

    // Non-Tauri runtime downgrades paperkiteZip to markdown and triggers browser download
    runtimeState.isTauri = false;
    vi.useFakeTimers();
    if (typeof URL.createObjectURL !== "function") {
      Object.defineProperty(URL, "createObjectURL", {
        value: () => "",
        configurable: true,
        writable: true,
      });
    }
    if (typeof URL.revokeObjectURL !== "function") {
      Object.defineProperty(URL, "revokeObjectURL", {
        value: () => {},
        configurable: true,
        writable: true,
      });
    }
    const createObjectUrlSpy = vi.spyOn(URL, "createObjectURL").mockReturnValue("blob:mock-url");
    const revokeObjectUrlSpy = vi.spyOn(URL, "revokeObjectURL").mockImplementation(() => {});
    const clickSpy = vi.spyOn(HTMLAnchorElement.prototype, "click").mockImplementation(() => {});

    const web = mountDialog({ mode: "export-book", book: makeBookSummary() });
    await selectExportFormat(web.wrapper, "Paperkite 书包");
    apiMocks.exportBook.mockResolvedValueOnce({
      suggestedFilename: "测试作品.md",
      content: "# 测试作品",
    });
    await web.wrapper.find(".td-btn-primary").trigger("click");
    await flushPromises();

    expect(apiMocks.exportBook).toHaveBeenCalledWith(
      expect.objectContaining({ format: "markdown" }),
    );
    expect(createObjectUrlSpy).toHaveBeenCalledTimes(1);
    expect(clickSpy).toHaveBeenCalledTimes(1);
    expect(revokeObjectUrlSpy).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1000);
    expect(revokeObjectUrlSpy).toHaveBeenCalledWith("blob:mock-url");
    expect(vi.getTimerCount()).toBe(0);
    expect(web.wrapper.emitted("close")).toHaveLength(1);
  });

  it("supports preview and submit across import-book, import-chapters, import-entities, import-outlines, and import-notes", async () => {
    // 1. import-book
    apiMocks.previewImportTxt.mockResolvedValueOnce([
      { title: "第一章", wordCount: 50, excerpt: "正文" },
    ]);
    apiMocks.importTxtAsNewBook.mockResolvedValueOnce({
      book: makeBookMeta({ id: "bk_imp", title: "测试新书" }),
      chapters: [{ id: "ch_1" }],
    });
    const bookDlg = mountDialog({ mode: "import-book" });
    await bookDlg.wrapper.find("input.td-input").setValue("测试新书");
    await bookDlg.wrapper.find("textarea.td-textarea").setValue("第一章\n正文内容");
    await bookDlg.wrapper.findAll("button").find((b) => b.text().includes("预览切分"))!.trigger("click");
    await flushPromises();
    expect(bookDlg.wrapper.find(".td-preview-box").text()).toContain("已识别 1 个章节");
    await bookDlg.wrapper.find(".td-btn-primary").trigger("click");
    await flushPromises();
    expect(bookDlg.ws.openBookInTab).toHaveBeenCalledWith("bk_imp");
    expect(bookDlg.wrapper.emitted("close")).toHaveLength(1);
    bookDlg.wrapper.unmount();
    mountedWrappers.pop();

    // 2. import-chapters (via file input pick)
    apiMocks.previewImportTxt.mockResolvedValueOnce([
      { title: "第二章", wordCount: 30, excerpt: "内容" },
    ]);
    apiMocks.executeImportTxt.mockResolvedValueOnce([{ id: "ch_2" }]);
    const chapDlg = mountDialog({ mode: "import-chapters", bookId: "bk_1", bookTitle: "测试作品" });
    const chapInput = chapDlg.wrapper.find('input[type="file"]');
    const txtFile = new File(["第二章\n内容"], "chapters.txt", { type: "text/plain" });
    Object.defineProperty(txtFile, "text", { value: async () => "第二章\n内容", configurable: true });
    setFileInputFiles(chapInput.element as HTMLInputElement, [txtFile]);
    await chapInput.trigger("change");
    await flushPromises();
    expect(chapDlg.wrapper.find(".td-preview-box").text()).toContain("第二章");
    await chapDlg.wrapper.find(".td-btn-primary").trigger("click");
    await flushPromises();
    expect(chapDlg.ws.refreshCurrentBookTree).toHaveBeenCalledTimes(1);
    expect(chapDlg.wrapper.emitted("close")).toHaveLength(1);
    chapDlg.wrapper.unmount();
    mountedWrappers.pop();

    // 3. import-entities
    apiMocks.previewImportEntities.mockResolvedValueOnce([
      { name: "角色甲", aliases: [], tags: [], fieldCount: 2, wordCount: 20, hasConflict: false },
    ]);
    apiMocks.executeImportEntities.mockResolvedValueOnce({
      importedCount: 1,
      overwrittenCount: 0,
      skippedCount: 0,
    });
    const entDlg = mountDialog({ mode: "import-entities", bookId: "bk_1", bookTitle: "测试作品" });
    await entDlg.wrapper.find("textarea.td-textarea").setValue("=== 设定：角色甲 ===\n名称: 角色甲");
    await entDlg.wrapper.find(".td-link-btn").trigger("click");
    await flushPromises();
    expect(entDlg.wrapper.find(".td-preview-box").text()).toContain("角色甲");
    await entDlg.wrapper.find(".td-btn-primary").trigger("click");
    await flushPromises();
    expect(entDlg.ws.refreshEntities).toHaveBeenCalledTimes(1);
    expect(entDlg.wrapper.emitted("close")).toHaveLength(1);
    entDlg.wrapper.unmount();
    mountedWrappers.pop();

    // 4. import-outlines (also refreshes current chapter outline when matching active book/chapter)
    apiMocks.previewImportOutlines.mockResolvedValueOnce([
      {
        kind: "book",
        title: "总纲",
        targetLabel: "总纲",
        wordCount: 40,
        hasConflict: false,
        fallbackToBook: false,
        note: null,
      },
    ]);
    apiMocks.executeImportOutlines.mockResolvedValueOnce({
      importedCount: 1,
      overwrittenCount: 0,
      skippedCount: 0,
    });
    apiMocks.readOutline.mockResolvedValueOnce({ content: "最新章节大纲" });
    const outDlg = mountDialog({ mode: "import-outlines", bookId: "bk_1", bookTitle: "测试作品" });
    outDlg.ws.currentBook = makeBookMeta({ id: "bk_1", title: "测试作品" });
    outDlg.ws.currentChapterId = "ch_1";
    const syncOutlineSpy = vi
      .spyOn(outDlg.ws, "syncChapterOutlineFromTab")
      .mockImplementation(() => {});
    const notifyOutSpy = vi.spyOn(outDlg.launcher, "notifyAllOutlinesUpdated");
    await outDlg.wrapper.find("textarea.td-textarea").setValue("=== 大纲：总纲 ===");
    await outDlg.wrapper.find(".td-link-btn").trigger("click");
    await flushPromises();
    await outDlg.wrapper.find(".td-btn-primary").trigger("click");
    await flushPromises();
    expect(apiMocks.readOutline).toHaveBeenCalledWith("bk_1", {
      chapter: { chapterId: "ch_1" },
    });
    expect(syncOutlineSpy).toHaveBeenCalledWith("ch_1", "最新章节大纲");
    expect(notifyOutSpy).toHaveBeenCalledTimes(1);
    expect(outDlg.wrapper.emitted("close")).toHaveLength(1);
    outDlg.wrapper.unmount();
    mountedWrappers.pop();

    // 4b. post-import refresh failure reports ws.setError without blocking close
    apiMocks.executeImportOutlines.mockResolvedValueOnce({
      importedCount: 1,
      overwrittenCount: 0,
      skippedCount: 0,
    });
    const outErrDlg = mountDialog({ mode: "import-outlines", bookId: "bk_1", bookTitle: "测试作品" });
    vi.spyOn(outErrDlg.ws, "refreshCurrentBookTree").mockRejectedValueOnce(new Error("刷新目录树失败"));
    const setErrorSpy = vi.spyOn(outErrDlg.ws, "setError");
    await outErrDlg.wrapper.find("textarea.td-textarea").setValue("=== 大纲：总纲 ===");
    await outErrDlg.wrapper.find(".td-btn-primary").trigger("click");
    await flushPromises();
    expect(setErrorSpy).toHaveBeenCalledWith(
      expect.objectContaining({ message: expect.stringContaining("刷新目录树失败") }),
    );
    expect(outErrDlg.wrapper.emitted("close")).toHaveLength(1);
    outErrDlg.wrapper.unmount();
    mountedWrappers.pop();

    // 5. import-notes
    apiMocks.previewImportNotes.mockResolvedValueOnce([
      { title: "笔记甲", tags: [], wordCount: 15, hasConflict: false },
    ]);
    apiMocks.executeImportNotes.mockResolvedValueOnce({
      importedCount: 1,
      overwrittenCount: 0,
      skippedCount: 0,
    });
    const noteDlg = mountDialog({ mode: "import-notes", bookId: "bk_1", bookTitle: "测试作品" });
    const notifyNoteSpy = vi.spyOn(noteDlg.launcher, "notifyAllNotesUpdated");
    await noteDlg.wrapper.find("textarea.td-textarea").setValue("=== 笔记：笔记甲 ===");
    await noteDlg.wrapper.find(".td-link-btn").trigger("click");
    await flushPromises();
    await noteDlg.wrapper.find(".td-btn-primary").trigger("click");
    await flushPromises();
    expect(noteDlg.ws.refreshBookNotes).toHaveBeenCalledTimes(1);
    expect(notifyNoteSpy).toHaveBeenCalledTimes(1);
    expect(noteDlg.wrapper.emitted("close")).toHaveLength(1);
  });

  it("handles Tauri native zip bundle pick, clear/unmount discard, and skips discard after successful submit", async () => {
    runtimeState.isTauri = true;
    apiMocks.pickImportFile.mockResolvedValue({
      picked: true,
      cancelled: false,
      path: "tmp/staged-1.zip",
      displayName: "测试书包.zip",
      isStaged: true,
    });
    apiMocks.previewImportBookBundlePath.mockResolvedValue(makeBundlePreview());
    apiMocks.executeImportBookBundlePath.mockResolvedValueOnce(
      makeBookMeta({ id: "bk_zip", title: "书包测试作品" }),
    );

    // Pick then clear -> discards staged file
    const dlg1 = mountDialog({ mode: "import-book" });
    const pickBtn = dlg1.wrapper.findAll("button").find((b) => b.text().includes("选择 .zip 书包"));
    await pickBtn!.trigger("click");
    await flushPromises();
    expect(dlg1.wrapper.find(".td-bundle-card").exists()).toBe(true);
    await dlg1.wrapper.find(".td-file-clear").trigger("click");
    expect(apiMocks.discardStagedImportFile).toHaveBeenCalledWith("tmp/staged-1.zip");
    dlg1.wrapper.unmount();
    mountedWrappers.pop();

    // Pick then unmount without submit -> discards staged file
    apiMocks.discardStagedImportFile.mockClear();
    apiMocks.pickImportFile.mockResolvedValueOnce({
      picked: true,
      cancelled: false,
      path: "tmp/staged-2.zip",
      displayName: "测试书包2.zip",
      isStaged: true,
    });
    const dlg2 = mountDialog({ mode: "import-book" });
    await dlg2.wrapper.findAll("button").find((b) => b.text().includes("选择 .zip 书包"))!.trigger("click");
    await flushPromises();
    dlg2.wrapper.unmount();
    mountedWrappers.pop();
    expect(apiMocks.discardStagedImportFile).toHaveBeenCalledWith("tmp/staged-2.zip");

    // Pick then submit successfully -> does NOT discard staged file again
    apiMocks.discardStagedImportFile.mockClear();
    apiMocks.pickImportFile.mockResolvedValueOnce({
      picked: true,
      cancelled: false,
      path: "tmp/staged-3.zip",
      displayName: "测试书包3.zip",
      isStaged: true,
    });
    const dlg3 = mountDialog({ mode: "import-book" });
    await dlg3.wrapper.findAll("button").find((b) => b.text().includes("选择 .zip 书包"))!.trigger("click");
    await flushPromises();
    await dlg3.wrapper.find(".td-btn-primary").trigger("click");
    await flushPromises();
    expect(apiMocks.executeImportBookBundlePath).toHaveBeenCalledWith(
      expect.objectContaining({ path: "tmp/staged-3.zip" }),
    );
    expect(dlg3.ws.refreshBookCovers).toHaveBeenCalledTimes(1);
    expect(dlg3.wrapper.emitted("close")).toHaveLength(1);
    dlg3.wrapper.unmount();
    mountedWrappers.pop();
    expect(apiMocks.discardStagedImportFile).not.toHaveBeenCalled();
  });

  it("rejects zip via file input in Tauri, discards stale staged preview, blocks close while busy, and recovers from errors", async () => {
    runtimeState.isTauri = true;
    const { wrapper } = mountDialog({ mode: "import-book" });

    // 1. Selecting .zip via <input type="file"> in Tauri is rejected without calling previewImportBookBundle
    const fileInput = wrapper.find('input[type="file"]');
    const zipFile = new File(["dummy"], "book.paperkite.zip", { type: "application/zip" });
    setFileInputFiles(fileInput.element as HTMLInputElement, [zipFile]);
    await fileInput.trigger("change");
    await flushPromises();
    expect(apiMocks.previewImportBookBundle).not.toHaveBeenCalled();
    expect(wrapper.text()).toContain("请点击「选择书包文件 (.zip)」按钮导入整书压缩包");

    // 2. Concurrent stale native bundle preview is discarded on late arrival
    const pickDeferred = createDeferred<{
      picked: boolean;
      cancelled: boolean;
      path: string;
      displayName: string;
      isStaged: boolean;
    }>();
    apiMocks.pickImportFile.mockReturnValueOnce(pickDeferred.promise);
    const pickBtn = wrapper.findAll("button").find((b) => b.text().includes("选择 .zip 书包"));
    await pickBtn!.trigger("click");
    await nextTick();

    // While previewing -> closeDisabled blocks close and editing
    const closeBtn = wrapper.find(".pk-wf-close-btn");
    expect((closeBtn.element as HTMLButtonElement).disabled).toBe(true);
    expect((wrapper.find("textarea.td-textarea").element as HTMLTextAreaElement).disabled).toBe(true);
    dispatchWindowKeydown("Escape");
    triggerBackdropClick(wrapper.find(".pk-wf-mask").element as HTMLElement);
    await closeBtn.trigger("click");
    expect(wrapper.emitted("close")).toBeUndefined();

    // Unmount bumps previewSeq so late picked staged file is discarded
    wrapper.unmount();
    mountedWrappers.pop();
    pickDeferred.resolve({
      picked: true,
      cancelled: false,
      path: "tmp/stale.zip",
      displayName: "stale.zip",
      isStaged: true,
    });
    await flushPromises();
    expect(apiMocks.discardStagedImportFile).toHaveBeenCalledWith("tmp/stale.zip");

    // 2b. In-place setProps({ request }) switch bumps previewSeq and discards late staged preview
    apiMocks.discardStagedImportFile.mockClear();
    const switchPickDeferred = createDeferred<{
      picked: boolean;
      cancelled: boolean;
      path: string;
      displayName: string;
      isStaged: boolean;
    }>();
    apiMocks.pickImportFile.mockReturnValueOnce(switchPickDeferred.promise);
    const switchDlg = mountDialog({ mode: "import-book" });
    await switchDlg.wrapper.findAll("button").find((b) => b.text().includes("选择 .zip 书包"))!.trigger("click");
    await nextTick();
    await switchDlg.wrapper.setProps({
      request: { mode: "import-notes", bookId: "bk_1", bookTitle: "测试作品" },
    });
    await nextTick();
    switchPickDeferred.resolve({
      picked: true,
      cancelled: false,
      path: "tmp/stale-switch.zip",
      displayName: "stale-switch.zip",
      isStaged: true,
    });
    await flushPromises();
    expect(apiMocks.discardStagedImportFile).toHaveBeenCalledWith("tmp/stale-switch.zip");
    switchDlg.wrapper.unmount();
    mountedWrappers.pop();

    // 2c. Unmount while previewImportBookBundlePath is pending also discards staged file
    apiMocks.discardStagedImportFile.mockClear();
    const previewDeferred = createDeferred<ImportBookBundlePreview>();
    apiMocks.pickImportFile.mockResolvedValueOnce({
      picked: true,
      cancelled: false,
      path: "tmp/stale-preview.zip",
      displayName: "stale-preview.zip",
      isStaged: true,
    });
    apiMocks.previewImportBookBundlePath.mockReturnValueOnce(previewDeferred.promise);
    const prevDlg = mountDialog({ mode: "import-book" });
    await prevDlg.wrapper.findAll("button").find((b) => b.text().includes("选择 .zip 书包"))!.trigger("click");
    await flushPromises();
    prevDlg.wrapper.unmount();
    mountedWrappers.pop();
    previewDeferred.resolve(makeBundlePreview());
    await flushPromises();
    expect(apiMocks.discardStagedImportFile).toHaveBeenCalledWith("tmp/stale-preview.zip");

    // 2c. previewImportBookBundlePath rejection discards staged file and recovers with error notice
    apiMocks.discardStagedImportFile.mockClear();
    apiMocks.pickImportFile.mockResolvedValueOnce({
      picked: true,
      cancelled: false,
      path: "tmp/bad-preview.zip",
      displayName: "bad-preview.zip",
      isStaged: true,
    });
    apiMocks.previewImportBookBundlePath.mockRejectedValueOnce(new Error("压缩包结构损坏"));
    const badDlg = mountDialog({ mode: "import-book" });
    await badDlg.wrapper.findAll("button").find((b) => b.text().includes("选择 .zip 书包"))!.trigger("click");
    await flushPromises();
    expect(apiMocks.discardStagedImportFile).toHaveBeenCalledWith("tmp/bad-preview.zip");
    expect(badDlg.wrapper.text()).toContain("压缩包结构损坏");
    expect((badDlg.wrapper.find(".pk-wf-close-btn").element as HTMLButtonElement).disabled).toBe(false);
    badDlg.wrapper.unmount();
    mountedWrappers.pop();

    // 3. Flush failure, importing busy lock, and backend rejection release lock and display AppStateNotice
    const dlg = mountDialog({ mode: "import-book" });
    await dlg.wrapper.find("input.td-input").setValue("测试作品");
    await dlg.wrapper.find("textarea.td-textarea").setValue("第一章\n正文");

    vi.spyOn(dlg.ws, "flushPendingSaves").mockResolvedValueOnce(false);
    await dlg.wrapper.find(".td-btn-primary").trigger("click");
    await flushPromises();
    expect(apiMocks.importTxtAsNewBook).not.toHaveBeenCalled();
    expect(dlg.wrapper.text()).toContain("未保存成功");
    expect((dlg.wrapper.find(".pk-wf-close-btn").element as HTMLButtonElement).disabled).toBe(false);

    const impDeferred = createDeferred<{ book: BookMeta; chapters: Array<{ id: string }> }>();
    vi.spyOn(dlg.ws, "flushPendingSaves").mockResolvedValueOnce(true);
    apiMocks.importTxtAsNewBook.mockReturnValueOnce(impDeferred.promise);
    await dlg.wrapper.find(".td-btn-primary").trigger("click");
    await nextTick();
    await nextTick();
    expect((dlg.wrapper.find(".td-btn-primary").element as HTMLButtonElement).disabled).toBe(true);
    expect((dlg.wrapper.find(".td-btn-ghost").element as HTMLButtonElement).disabled).toBe(true);
    expect((dlg.wrapper.find(".pk-wf-close-btn").element as HTMLButtonElement).disabled).toBe(true);
    dispatchWindowKeydown("Escape");
    triggerBackdropClick(dlg.wrapper.find(".pk-wf-mask").element as HTMLElement);
    expect(tryCloseTopDialog()).toBe(true);
    expect(dlg.wrapper.emitted("close")).toBeUndefined();

    impDeferred.reject(new Error("导入磁盘异常"));
    await flushPromises();
    expect(dlg.wrapper.text()).toContain("导入磁盘异常");
    expect((dlg.wrapper.find(".pk-wf-close-btn").element as HTMLButtonElement).disabled).toBe(false);
    expect((dlg.wrapper.find(".td-btn-primary").element as HTMLButtonElement).disabled).toBe(false);
    expect(dlg.ws.errorMessage).toBeNull();
  });

  it("blocks handleImportSubmit when sync.syncing is true before and after flushPendingSaves", async () => {
    const dlg = mountDialog({ mode: "import-book" });
    await dlg.wrapper.find("input.td-input").setValue("同步中测试作品");
    await dlg.wrapper.find("textarea.td-textarea").setValue("第一章\n正文内容");

    // 1. Already syncing before click
    dlg.sync.syncing = true;
    const flushSpy = vi.spyOn(dlg.ws, "flushPendingSaves");
    await dlg.wrapper.find(".td-btn-primary").trigger("click");
    await flushPromises();

    expect(flushSpy).not.toHaveBeenCalled();
    expect(apiMocks.importTxtAsNewBook).not.toHaveBeenCalled();
    expect(dlg.wrapper.text()).toContain("正在执行云端同步");
    expect(dlg.sync.autoSyncPaused).toBe(false);
    expect((dlg.wrapper.find(".pk-wf-close-btn").element as HTMLButtonElement).disabled).toBe(false);

    // 2. Sync starts while flushPendingSaves is pending
    dlg.sync.syncing = false;
    const flushDeferred = createDeferred<boolean>();
    flushSpy.mockReturnValueOnce(flushDeferred.promise);
    await dlg.wrapper.find(".td-btn-primary").trigger("click");
    await nextTick();
    expect(dlg.sync.autoSyncPaused).toBe(true);

    dlg.sync.syncing = true;
    flushDeferred.resolve(true);
    await flushPromises();

    expect(apiMocks.importTxtAsNewBook).not.toHaveBeenCalled();
    expect(dlg.wrapper.text()).toContain("正在执行云端同步");
    expect(dlg.sync.autoSyncPaused).toBe(false);
    expect((dlg.wrapper.find(".pk-wf-close-btn").element as HTMLButtonElement).disabled).toBe(false);
  });
});
