// @vitest-environment jsdom
import { nextTick } from "vue";
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import BookSearchSidebar from "@/components/workspace/BookSearchSidebar.vue";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import {
  createComponentGlobal,
  createDeferred,
  createImeEnterEvent,
  createPointerEvent,
  createTestPinia,
  dispatchWindowKeydown,
  getActiveDialogCount,
  resetDialogEnvironment,
} from "@/test-utils/componentHarness";
import type { BookMeta, ReplaceReport, SearchMatch } from "@/types/models";

const apiMock = vi.hoisted(() => ({
  searchBook: vi.fn(),
  replaceInBook: vi.fn(),
  writeClientLog: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => true,
  api: apiMock,
}));

function createBook(id = "b1", title = "测试作品"): BookMeta {
  return {
    schemaVersion: 1,
    id,
    title,
    author: "作者甲",
    summary: "简介",
    status: "ongoing",
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    volumes: [{ id: "v1", title: "第一卷", order: 0, collapsed: false }],
    chapters: [
      {
        id: "c1",
        volumeId: "v1",
        title: "第一章",
        order: 0,
        format: "plain",
        wordCount: 100,
        updatedAt: "2026-01-01T00:00:00Z",
        hasConflict: false,
      },
      {
        id: "c2",
        volumeId: "v1",
        title: "第二章",
        order: 1,
        format: "plain",
        wordCount: 120,
        updatedAt: "2026-01-01T00:00:00Z",
        hasConflict: false,
      },
    ],
    bookOutlines: [{ id: "bo1", title: "主线", order: 0, updatedAt: "2026-01-01T00:00:00Z" }],
    entityTagOrder: [],
    noteTagOrder: [],
    extensions: {},
  };
}

function createMatch(partial: Partial<SearchMatch>): SearchMatch {
  return {
    scope: "chapters",
    targetId: "c1",
    title: "第一章",
    subtitle: "第一卷",
    line: 1,
    matchCount: 2,
    snippet: "角色甲出现于片段",
    occurrences: [
      {
        line: 1,
        fieldLabel: "正文",
        before: "前文",
        matched: "角色甲",
        after: "后文",
      },
    ],
    ...partial,
  };
}

function createSampleMatches(): SearchMatch[] {
  return [
    createMatch({
      scope: "chapters",
      targetId: "c1",
      title: "第一章",
      matchCount: 2,
    }),
    createMatch({
      scope: "chapters",
      targetId: "c2",
      title: "第二章",
      matchCount: 1,
      occurrences: [],
      snippet: "兜底片段角色甲",
    }),
    createMatch({
      scope: "notes",
      targetId: "n1",
      title: "笔记甲",
      subtitle: null,
      matchCount: 3,
    }),
    createMatch({
      scope: "entities",
      targetId: "e1",
      title: "角色甲卡片",
      subtitle: "人物",
      matchCount: 1,
    }),
    createMatch({
      scope: "outlines",
      targetId: "book:bo1",
      title: "总纲 · 主线",
      subtitle: null,
      matchCount: 2,
    }),
  ];
}

describe("BookSearchSidebar", () => {
  let wrapper: VueWrapper | null = null;

  beforeEach(() => {
    apiMock.searchBook.mockReset();
    apiMock.replaceInBook.mockReset();
    apiMock.writeClientLog.mockReset().mockResolvedValue(undefined);
    resetDialogEnvironment();
  });

  afterEach(() => {
    wrapper?.unmount();
    wrapper = null;
    const activeDialogs = getActiveDialogCount();
    vi.restoreAllMocks();
    resetDialogEnvironment();
    expect(activeDialogs).toBe(0);
  });

  function mountSidebar(book: BookMeta = createBook()) {
    const pinia = createTestPinia();
    const ws = useWorkspaceStore();
    const ui = useUiStore();
    const dialog = useDialogStore();
    const launcher = useModalLauncherStore();
    const operationLock = useOperationLockStore();
    const sync = useSyncStore();

    ws.currentBook = book;
    ws.currentChapterId = "c1";
    ws.entities = [
      {
        schemaVersion: 1,
        id: "e1",
        name: "角色甲卡片",
        icon: "user",
        aliases: [],
        highlightEnabled: true,
        colorToken: "blue",
        summaryFields: [],
        detailMarkdown: "",
        tags: [],
        createdAt: "2026-01-01T00:00:00Z",
        updatedAt: "2026-01-01T00:00:00Z",
        extensions: {},
      },
    ];
    ws.bookNotes = [
      {
        schemaVersion: 1,
        id: "n1",
        scope: "book",
        bookId: book.id,
        title: "笔记甲",
        content: "笔记内容",
        tags: [],
        order: 0,
        createdAt: "2026-01-01T00:00:00Z",
        updatedAt: "2026-01-01T00:00:00Z",
        extensions: {},
      },
    ];

    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);
    vi.spyOn(ws, "refreshCurrentBookTree").mockResolvedValue();
    vi.spyOn(ws, "selectChapter").mockResolvedValue();
    vi.spyOn(ws, "refreshEntities").mockResolvedValue();
    vi.spyOn(ws, "refreshBookNotes").mockResolvedValue();
    vi.spyOn(ws, "updateTabTitle").mockImplementation(() => {});
    vi.spyOn(ws, "notifyMutation").mockImplementation(() => {});
    vi.spyOn(ws, "showToast").mockImplementation(() => {});
    vi.spyOn(ws, "setError").mockImplementation(() => {});

    wrapper = mount(BookSearchSidebar, {
      global: createComponentGlobal(pinia),
      attachTo: document.body,
    });

    return { wrapper, ws, ui, dialog, launcher, operationLock, sync };
  }

  it("searches on Enter, shows scope counts, folds/expands cards, highlights occurrences & snippet fallback, and re-searches on caseSensitive toggle", async () => {
    apiMock.searchBook.mockResolvedValue(createSampleMatches());

    const { wrapper: w } = mountSidebar();
    await nextTick();

    const searchInput = w.find("input[placeholder='输入关键词并回车查找']");
    await searchInput.setValue("角色甲");
    await searchInput.trigger("keydown.enter");
    await flushPromises();

    expect(apiMock.searchBook).toHaveBeenCalledWith({
      bookId: "b1",
      query: "角色甲",
      scope: "all",
      caseSensitive: false,
    });

    const tabs = w.findAll("button[role='tab']");
    expect(tabs.map((t) => t.text())).toEqual(["全部9", "正文3", "大纲2", "设定1", "笔记3"]);

    expect(w.findAll(".pk-search-card")).toHaveLength(5);
    const marks = w.findAll("mark.pk-search-hl");
    expect(marks).toHaveLength(4);
    expect(marks.every((m) => m.text() === "角色甲")).toBe(true);
    expect(w.text()).toContain("兜底片段角色甲");
    expect(w.text()).toContain("正文");

    // Collapse/expand single card and all cards
    await w.find(".pk-search-fold-btn").trigger("click");
    await nextTick();
    expect(w.findAll(".occ-list")).toHaveLength(4);

    await w.find("button[aria-label='全部收起']").trigger("click");
    await nextTick();
    expect(w.findAll(".occ-list")).toHaveLength(0);

    await w.find("button[aria-label='全部展开']").trigger("click");
    await nextTick();
    expect(w.findAll(".occ-list")).toHaveLength(5);

    // Toggle caseSensitive while searched -> auto re-search
    await w.find(".pk-search-filter-btn").trigger("click");
    await nextTick();
    await w.find(".pk-search-filter-popover input[type='checkbox']").setValue(true);
    await flushPromises();

    expect(apiMock.searchBook).toHaveBeenCalledTimes(2);
    expect(apiMock.searchBook).toHaveBeenLastCalledWith({
      bookId: "b1",
      query: "角色甲",
      scope: "all",
      caseSensitive: true,
    });
  });

  it("blocks IME Enter in both search and replace inputs and prevents replace re-entry while searching", async () => {
    const { wrapper: w, dialog } = mountSidebar();
    const confirmSpy = vi.spyOn(dialog, "confirm").mockResolvedValue(true);
    await nextTick();

    const searchInput = w.find("input[placeholder='输入关键词并回车查找']");
    await searchInput.setValue("角色甲");
    searchInput.element.dispatchEvent(createImeEnterEvent("isComposing"));
    searchInput.element.dispatchEvent(createImeEnterEvent("keyCode229"));
    await flushPromises();
    expect(apiMock.searchBook).not.toHaveBeenCalled();

    // Open replace bar
    await w.find(".mode-btn").trigger("click");
    await nextTick();
    const replaceInput = w.find("input[placeholder='替换为…']");
    await replaceInput.setValue("角色乙");

    replaceInput.element.dispatchEvent(createImeEnterEvent("isComposing"));
    replaceInput.element.dispatchEvent(createImeEnterEvent("keyCode229"));
    await flushPromises();
    expect(apiMock.searchBook).not.toHaveBeenCalled();
    expect(confirmSpy).not.toHaveBeenCalled();
    expect(apiMock.replaceInBook).not.toHaveBeenCalled();

    // Regression: Enter in replace input while searching is in flight must not re-enter
    const pendingSearch = createDeferred<SearchMatch[]>();
    apiMock.searchBook.mockReturnValueOnce(pendingSearch.promise);
    await searchInput.trigger("keydown.enter");
    await nextTick();
    expect((w.find(".inline-replace-btn").element as HTMLButtonElement).disabled).toBe(true);

    await replaceInput.trigger("keydown.enter");
    await flushPromises();
    expect(apiMock.searchBook).toHaveBeenCalledTimes(1);
    expect(confirmSpy).not.toHaveBeenCalled();
    expect(apiMock.replaceInBook).not.toHaveBeenCalled();

    pendingSearch.resolve(createSampleMatches());
    await flushPromises();
  });

  it("supports tri-state scope/all checkboxes, auto-selects all on entering replace mode when empty, and submits only active scope targets", async () => {
    apiMock.searchBook.mockResolvedValue(createSampleMatches());
    apiMock.replaceInBook.mockResolvedValue({
      filesUpdated: 1,
      totalReplacements: 2,
    } satisfies ReplaceReport);

    const { wrapper: w, dialog } = mountSidebar();
    vi.spyOn(dialog, "confirm").mockResolvedValue(true);
    await nextTick();

    const searchInput = w.find("input[placeholder='输入关键词并回车查找']");
    await searchInput.setValue("角色甲");
    await searchInput.trigger("keydown.enter");
    await flushPromises();

    // Enter replace mode (all initially selected)
    await w.find(".mode-btn").trigger("click");
    await nextTick();

    const allCb = w.find(".all-check-wrap input[type='checkbox']").element as HTMLInputElement;
    expect(allCb.checked).toBe(true);
    expect(allCb.indeterminate).toBe(false);

    // Uncheck all -> none
    await w.find(".all-check-wrap input[type='checkbox']").setValue(false);
    await nextTick();
    expect(allCb.checked).toBe(false);
    expect(allCb.indeterminate).toBe(false);
    expect(w.find(".pk-search-foot-summary").text()).toContain("已选 0/5");

    // Exit and re-enter replace mode with 0 selected -> auto-selects all
    await w.find(".mode-btn").trigger("click");
    await nextTick();
    await w.find(".mode-btn").trigger("click");
    await nextTick();
    expect((w.find(".all-check-wrap input[type='checkbox']").element as HTMLInputElement).checked).toBe(true);
    expect(w.find(".pk-search-foot-summary").text()).toContain("已选 5/5");

    // Uncheck one chapter -> chapters scope chip and all checkbox become indeterminate ("some")
    const docCbs = w.findAll(".doc-cb");
    await docCbs[0].setValue(false);
    await nextTick();

    const chaptersScopeCb = w.find("input[aria-label='全选正文结果']").element as HTMLInputElement;
    expect(chaptersScopeCb.checked).toBe(false);
    expect(chaptersScopeCb.indeterminate).toBe(true);
    expect((w.find(".all-check-wrap input[type='checkbox']").element as HTMLInputElement).indeterminate).toBe(true);

    // Click chapters scope checkbox (from some -> all)
    await w.find("input[aria-label='全选正文结果']").trigger("change");
    await nextTick();
    expect((w.find("input[aria-label='取消全选正文结果']").element as HTMLInputElement).checked).toBe(true);

    // Leave only c1 checked inside chapters (notes/entities/outlines still checked)
    const refreshedDocCbs = w.findAll(".doc-cb");
    await refreshedDocCbs[1].setValue(false);
    await nextTick();

    // Switch activeScope to chapters -> submitting replace only sends ["c1"]
    const chapterTabBtn = w.findAll(".pk-scope-tab-btn").find((b) => b.text().startsWith("正文"));
    expect(chapterTabBtn).toBeDefined();
    await chapterTabBtn!.trigger("click");
    await nextTick();

    await w.find("input[placeholder='替换为…']").setValue("角色乙");
    await w.find(".inline-replace-btn").trigger("click");
    await flushPromises();

    expect(apiMock.replaceInBook).toHaveBeenCalledTimes(1);
    expect(apiMock.replaceInBook).toHaveBeenCalledWith({
      bookId: "b1",
      query: "角色甲",
      replacement: "角色乙",
      scope: "all",
      caseSensitive: false,
      targetIds: ["c1"],
    });
  });

  it("enforces condition-changed guard on query/caseSensitive changes, aborts on refresh failure/empty/book switch, and toasts when no targets are checked", async () => {
    const { wrapper: w, ws, dialog } = mountSidebar();
    const confirmSpy = vi.spyOn(dialog, "confirm").mockResolvedValue(true);
    const toastSpy = vi.spyOn(ws, "showToast");
    const errorSpy = vi.spyOn(ws, "setError");
    await nextTick();

    apiMock.searchBook.mockResolvedValueOnce(createSampleMatches());
    const searchInput = w.find("input[placeholder='输入关键词并回车查找']");
    await searchInput.setValue("角色甲");
    await searchInput.trigger("keydown.enter");
    await flushPromises();

    await w.find(".mode-btn").trigger("click");
    await nextTick();

    // No targets checked -> toast guard
    await w.find(".all-check-wrap input[type='checkbox']").setValue(false);
    await nextTick();
    await w.find(".inline-replace-btn").trigger("click");
    await flushPromises();
    expect(toastSpy).toHaveBeenCalledWith("请先勾选要替换的文档");
    expect(confirmSpy).not.toHaveBeenCalled();

    // Modify query -> refreshes search first, toasts, does NOT open confirm
    await searchInput.setValue("角色丙");
    apiMock.searchBook.mockResolvedValueOnce([createMatch({ targetId: "c1", matchCount: 1 })]);
    await w.find(".inline-replace-btn").trigger("click");
    await flushPromises();
    expect(apiMock.searchBook).toHaveBeenLastCalledWith({
      bookId: "b1",
      query: "角色丙",
      scope: "all",
      caseSensitive: false,
    });
    expect(toastSpy).toHaveBeenCalledWith("已按新条件刷新结果，请核对后再次点击替换");
    expect(confirmSpy).not.toHaveBeenCalled();

    // Case sensitive toggle fails initial auto-search, leaving lastCaseSensitive mismatched;
    // clicking replace re-searches and toasts without confirming
    const refreshErr = new Error("刷新失败");
    apiMock.searchBook.mockRejectedValueOnce(refreshErr);
    await w.find(".pk-search-filter-btn").trigger("click");
    await nextTick();
    await w.find(".pk-search-filter-popover input[type='checkbox']").setValue(true);
    await flushPromises();
    expect(errorSpy).toHaveBeenCalledTimes(1);
    expect(errorSpy).toHaveBeenCalledWith(refreshErr);

    toastSpy.mockClear();
    apiMock.searchBook.mockResolvedValueOnce([createMatch({ targetId: "c1", matchCount: 1 })]);
    await w.find(".inline-replace-btn").trigger("click");
    await flushPromises();
    expect(toastSpy).toHaveBeenCalledWith("已按新条件刷新结果，请核对后再次点击替换");
    expect(confirmSpy).not.toHaveBeenCalled();

    // Query change where re-search fails -> aborts with error, no toast/confirm
    toastSpy.mockClear();
    errorSpy.mockClear();
    await searchInput.setValue("失败词");
    const searchErr = new Error("搜索出错");
    apiMock.searchBook.mockRejectedValueOnce(searchErr);
    await w.find(".inline-replace-btn").trigger("click");
    await flushPromises();
    expect(errorSpy).toHaveBeenCalledTimes(1);
    expect(errorSpy).toHaveBeenCalledWith(searchErr);
    expect(toastSpy).not.toHaveBeenCalled();
    expect(confirmSpy).not.toHaveBeenCalled();

    // Query change where re-search returns empty -> aborts silently, no toast/confirm
    await searchInput.setValue("空词");
    apiMock.searchBook.mockResolvedValueOnce([]);
    await w.find(".inline-replace-btn").trigger("click");
    await flushPromises();
    expect(toastSpy).not.toHaveBeenCalled();
    expect(confirmSpy).not.toHaveBeenCalled();

    // Query change where book switches mid-refresh -> aborts silently
    await searchInput.setValue("切书词");
    const deferred = createDeferred<SearchMatch[]>();
    apiMock.searchBook.mockReturnValueOnce(deferred.promise);
    await w.find("input[placeholder='替换为…']").trigger("keydown.enter");
    await flushPromises();
    ws.currentBook = createBook("b2", "测试作品乙");
    deferred.resolve([createMatch({ targetId: "c1" })]);
    await flushPromises();
    expect(toastSpy).not.toHaveBeenCalled();
    expect(confirmSpy).not.toHaveBeenCalled();
  });

  it("handles confirm cancel, book switch during confirm, flush failure, operationLock lifecycle, replace error, and post-replace re-search failure", async () => {
    const { wrapper: w, ws, dialog, launcher, operationLock, sync } = mountSidebar();
    const errorSpy = vi.spyOn(ws, "setError");
    const toastSpy = vi.spyOn(ws, "showToast");
    const flushSpy = vi.spyOn(ws, "flushPendingSaves");
    const outlinesSpy = vi.spyOn(launcher, "notifyAllOutlinesUpdated");
    const notesSpy = vi.spyOn(launcher, "notifyAllNotesUpdated");
    const entitySpy = vi.spyOn(launcher, "notifyEntityRestored");
    await nextTick();

    apiMock.searchBook.mockResolvedValue([createMatch({ targetId: "c1", matchCount: 2 })]);
    const searchInput = w.find("input[placeholder='输入关键词并回车查找']");
    await searchInput.setValue("角色甲");
    await searchInput.trigger("keydown.enter");
    await flushPromises();

    await w.find(".mode-btn").trigger("click");
    await nextTick();
    await w.find("input[placeholder='替换为…']").setValue("角色乙");

    // 1. Confirm cancelled
    const confirmSpy = vi.spyOn(dialog, "confirm").mockResolvedValueOnce(false);
    await w.find(".inline-replace-btn").trigger("click");
    await flushPromises();
    expect(apiMock.replaceInBook).not.toHaveBeenCalled();
    expect(operationLock.isLocked).toBe(false);

    // 2. Book switched while confirm dialog is pending
    const confirmDeferred = createDeferred<boolean>();
    confirmSpy.mockReturnValueOnce(confirmDeferred.promise);
    await w.find(".inline-replace-btn").trigger("click");
    await nextTick();
    ws.currentBook = createBook("b2", "测试作品乙");
    await nextTick();
    confirmDeferred.resolve(true);
    await flushPromises();
    expect(apiMock.replaceInBook).not.toHaveBeenCalled();
    expect(operationLock.isLocked).toBe(false);

    // Re-search on b2
    await searchInput.setValue("角色甲");
    await searchInput.trigger("keydown.enter");
    await flushPromises();

    // 3. flushPendingSaves returns false during locked replace
    confirmSpy.mockResolvedValueOnce(true);
    flushSpy.mockResolvedValueOnce(false);
    await w.find(".inline-replace-btn").trigger("click");
    await flushPromises();
    expect(apiMock.replaceInBook).not.toHaveBeenCalled();
    expect(errorSpy).toHaveBeenCalledTimes(1);
    const flushErr = errorSpy.mock.calls[0][0];
    expect(flushErr).toBeInstanceOf(Error);
    expect((flushErr as Error).message).toBe("当前文档保存失败，已中止批量替换以防覆盖最新修改");
    expect(operationLock.isLocked).toBe(false);

    // 4. api.replaceInBook throws -> guards search input & clear button while replacing, releases lock and reports error
    errorSpy.mockClear();
    flushSpy.mockResolvedValueOnce(true);
    confirmSpy.mockResolvedValueOnce(true);
    const failDeferred = createDeferred<ReplaceReport>();
    apiMock.replaceInBook.mockReturnValueOnce(failDeferred.promise);
    const searchCallsBeforeReplace = apiMock.searchBook.mock.calls.length;
    await w.find(".inline-replace-btn").trigger("click");
    await flushPromises();
    expect(operationLock.isLocked).toBe(true);
    expect(sync.autoSyncPaused).toBe(true);

    // While replacing is in flight: search/replace inputs, filter, clear, and replace controls are disabled
    const clearBtn = w.find("button[aria-label='清空输入']");
    const replaceInput = w.find("input[placeholder='替换为…']");
    const replaceBtn = w.find(".inline-replace-btn");
    const filterBtn = w.find(".pk-search-filter-btn");
    expect((searchInput.element as HTMLInputElement).disabled).toBe(true);
    expect((clearBtn.element as HTMLButtonElement).disabled).toBe(true);
    expect((replaceInput.element as HTMLInputElement).disabled).toBe(true);
    expect((filterBtn.element as HTMLButtonElement).disabled).toBe(true);
    expect((replaceBtn.element as HTMLButtonElement).disabled).toBe(true);
    expect(replaceBtn.text()).toBe("替换中");
    await searchInput.trigger("keydown.enter");
    await clearBtn.trigger("click");
    await flushPromises();
    expect(apiMock.searchBook).toHaveBeenCalledTimes(searchCallsBeforeReplace);
    expect((searchInput.element as HTMLInputElement).value).toBe("角色甲");
    expect(w.findAll(".pk-search-card")).toHaveLength(1);

    const writeErr = new Error("写入失败");
    failDeferred.reject(writeErr);
    await flushPromises();
    expect(operationLock.isLocked).toBe(false);
    expect(sync.autoSyncPaused).toBe(false);
    expect((searchInput.element as HTMLInputElement).disabled).toBe(false);
    expect((clearBtn.element as HTMLButtonElement).disabled).toBe(false);
    expect((replaceInput.element as HTMLInputElement).disabled).toBe(false);
    expect((filterBtn.element as HTMLButtonElement).disabled).toBe(false);
    expect(replaceBtn.text()).toBe("替换");
    expect(errorSpy).toHaveBeenCalledTimes(1);
    expect(errorSpy).toHaveBeenCalledWith(writeErr);
    // P2-1: even when replaceInBook rejects midway, partial disk writes are synced back to memory
    expect(ws.refreshCurrentBookTree).toHaveBeenCalledTimes(1);
    expect(ws.refreshEntities).toHaveBeenCalledTimes(1);
    expect(ws.refreshBookNotes).toHaveBeenCalledTimes(1);
    expect(outlinesSpy).toHaveBeenCalledTimes(1);
    expect(notesSpy).toHaveBeenCalledTimes(1);
    expect(entitySpy).toHaveBeenCalledWith("*");

    // 5. replace succeeds, trailing runSearch fails -> releases lock, reports error, still runs refresh notifications
    errorSpy.mockClear();
    toastSpy.mockClear();
    outlinesSpy.mockClear();
    notesSpy.mockClear();
    entitySpy.mockClear();
    flushSpy.mockResolvedValue(true);
    confirmSpy.mockResolvedValueOnce(true);
    const trailingErr = new Error("收尾重搜失败");
    apiMock.replaceInBook.mockResolvedValueOnce({ filesUpdated: 1, totalReplacements: 2 });
    apiMock.searchBook.mockRejectedValueOnce(trailingErr);
    await w.find(".inline-replace-btn").trigger("click");
    await flushPromises();

    expect(operationLock.isLocked).toBe(false);
    expect(sync.autoSyncPaused).toBe(false);
    expect(ws.refreshCurrentBookTree).toHaveBeenCalled();
    expect(ws.updateTabTitle).toHaveBeenCalledWith("outline:book:bo1", "总纲 · 主线");
    expect(ws.selectChapter).toHaveBeenCalledWith("c1");
    expect(ws.refreshEntities).toHaveBeenCalled();
    expect(ws.refreshBookNotes).toHaveBeenCalled();
    expect(outlinesSpy).toHaveBeenCalledTimes(1);
    expect(notesSpy).toHaveBeenCalledTimes(1);
    expect(entitySpy).toHaveBeenCalledWith("*");
    expect(ws.notifyMutation).toHaveBeenCalled();
    expect(toastSpy).toHaveBeenCalledWith("已更新 1 份文档，共替换 2 处");
    expect(errorSpy).toHaveBeenCalledTimes(1);
    expect(errorSpy).toHaveBeenCalledWith(trailingErr);
  });

  it("drops stale concurrent searchSeq responses and rejections, ignores late reject after unmount, and clears state on book change", async () => {
    const first = createDeferred<SearchMatch[]>();
    const second = createDeferred<SearchMatch[]>();
    const staleReject = createDeferred<SearchMatch[]>();
    const fourth = createDeferred<SearchMatch[]>();
    apiMock.searchBook
      .mockReturnValueOnce(first.promise)
      .mockReturnValueOnce(second.promise)
      .mockReturnValueOnce(staleReject.promise)
      .mockReturnValueOnce(fourth.promise);

    const { wrapper: w, ws } = mountSidebar();
    const errorSpy = vi.spyOn(ws, "setError");
    await nextTick();

    const searchInput = w.find("input[placeholder='输入关键词并回车查找']");
    await searchInput.setValue("旧词");
    await searchInput.trigger("keydown.enter");
    await flushPromises();

    await searchInput.setValue("新词");
    await searchInput.trigger("keydown.enter");
    await flushPromises();

    second.resolve([createMatch({ targetId: "c2", title: "新命中", matchCount: 1 })]);
    await flushPromises();
    expect(w.findAll(".doc-title").map((n) => n.text())).toEqual(["新命中"]);

    first.resolve([createMatch({ targetId: "c1", title: "过期命中", matchCount: 5 })]);
    await flushPromises();
    expect(w.findAll(".doc-title").map((n) => n.text())).toEqual(["新命中"]);

    // Stale rejection superseded by a newer search must be dropped silently
    await searchInput.setValue("过期失败词");
    await searchInput.trigger("keydown.enter");
    await flushPromises();
    await searchInput.setValue("最新词");
    await searchInput.trigger("keydown.enter");
    await flushPromises();

    staleReject.reject(new Error("过期异常"));
    await flushPromises();
    expect(errorSpy).not.toHaveBeenCalled();

    fourth.resolve([createMatch({ targetId: "c2", title: "最新命中", matchCount: 1 })]);
    await flushPromises();
    expect(w.findAll(".doc-title").map((n) => n.text())).toEqual(["最新命中"]);

    // Switching book clears state
    ws.currentBook = createBook("b2", "测试作品乙");
    await nextTick();
    expect((searchInput.element as HTMLInputElement).value).toBe("");
    expect(w.findAll(".pk-search-card")).toHaveLength(0);
    expect(w.text()).toContain("在当前作品内快速检索");

    // Late rejection after unmount must not call ws.setError
    const afterUnmountReject = createDeferred<SearchMatch[]>();
    apiMock.searchBook.mockReturnValueOnce(afterUnmountReject.promise);
    const searchCallsBeforeUnmount = apiMock.searchBook.mock.calls.length;
    await searchInput.setValue("卸载前搜索");
    await searchInput.trigger("keydown.enter");
    await flushPromises();
    expect(apiMock.searchBook).toHaveBeenCalledTimes(searchCallsBeforeUnmount + 1);
    expect(apiMock.searchBook).toHaveBeenLastCalledWith({
      bookId: "b2",
      query: "卸载前搜索",
      scope: "all",
      caseSensitive: false,
    });

    w.unmount();
    wrapper = null;
    afterUnmountReject.reject(new Error("卸载后异常"));
    await flushPromises();
    expect(errorSpy).not.toHaveBeenCalled();
  });

  it("aborts runSearch and reports error when flushPendingSaves returns false", async () => {
    const { wrapper: w, ws } = mountSidebar();
    const errorSpy = vi.spyOn(ws, "setError");
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(false);
    await nextTick();

    const searchInput = w.find("input[placeholder='输入关键词并回车查找']");
    await searchInput.setValue("待搜索词");
    await searchInput.trigger("keydown.enter");
    await flushPromises();

    expect(apiMock.searchBook).not.toHaveBeenCalled();
    expect(errorSpy).toHaveBeenCalledTimes(1);
    expect(errorSpy).toHaveBeenCalledWith("当前修改尚未保存成功，请先保存后再搜索");
    expect(w.findAll(".pk-search-card")).toHaveLength(0);
  });

  it("clears old book results via force clear when book switches while replacing", async () => {
    const { wrapper: w, ws, dialog } = mountSidebar();
    vi.spyOn(dialog, "confirm").mockResolvedValue(true);
    apiMock.searchBook.mockResolvedValueOnce([createMatch({ targetId: "c1", matchCount: 2 })]);
    await nextTick();

    const searchInput = w.find("input[placeholder='输入关键词并回车查找']");
    await searchInput.setValue("角色甲");
    await searchInput.trigger("keydown.enter");
    await flushPromises();
    expect(w.findAll(".pk-search-card")).toHaveLength(1);

    await w.find(".mode-btn").trigger("click");
    await nextTick();
    await w.find("input[placeholder='替换为…']").setValue("角色乙");

    const replaceDeferred = createDeferred<ReplaceReport>();
    apiMock.replaceInBook.mockReturnValueOnce(replaceDeferred.promise);
    await w.find(".inline-replace-btn").trigger("click");
    await flushPromises();

    expect((w.find(".inline-replace-btn").element as HTMLButtonElement).disabled).toBe(true);
    expect(w.find(".inline-replace-btn").text()).toBe("替换中");

    const refreshTreeSpy = vi.spyOn(ws, "refreshCurrentBookTree");
    const refreshEntitiesSpy = vi.spyOn(ws, "refreshEntities");
    const refreshNotesSpy = vi.spyOn(ws, "refreshBookNotes");

    // Switching books while replacing must still clear old results via clearSearch({ force: true })
    ws.currentBook = createBook("b2", "测试作品乙");
    await nextTick();

    expect((searchInput.element as HTMLInputElement).value).toBe("");
    expect(w.findAll(".pk-search-card")).toHaveLength(0);

    replaceDeferred.reject(new Error("已切书旧任务异常"));
    await flushPromises();

    // After switching to b2, finally must NOT refresh b2 with b1's replace lifecycle
    expect(refreshTreeSpy).not.toHaveBeenCalled();
    expect(refreshEntitiesSpy).not.toHaveBeenCalled();
    expect(refreshNotesSpy).not.toHaveBeenCalled();
  });

  it("continues syncing entities, notes, and broadcast notifications even if refreshCurrentBookTree throws in finally", async () => {
    const { wrapper: w, ws, dialog, launcher } = mountSidebar();
    vi.spyOn(dialog, "confirm").mockResolvedValue(true);
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);
    vi.spyOn(ws, "refreshCurrentBookTree").mockRejectedValueOnce(new Error("目录树刷新失败"));
    const refreshEntitiesSpy = vi.spyOn(ws, "refreshEntities").mockResolvedValue(undefined);
    const refreshNotesSpy = vi.spyOn(ws, "refreshBookNotes").mockResolvedValue(undefined);
    const outlinesSpy = vi.spyOn(launcher, "notifyAllOutlinesUpdated");
    const notesSpy = vi.spyOn(launcher, "notifyAllNotesUpdated");
    const entitySpy = vi.spyOn(launcher, "notifyEntityRestored");
    const mutationSpy = vi.spyOn(ws, "notifyMutation");

    apiMock.searchBook.mockResolvedValueOnce([createMatch({ targetId: "c1", matchCount: 1 })]);
    await nextTick();
    await w.find("input[placeholder='输入关键词并回车查找']").setValue("角色甲");
    await w.find("input[placeholder='输入关键词并回车查找']").trigger("keydown.enter");
    await flushPromises();

    await w.find(".mode-btn").trigger("click");
    await nextTick();
    await w.find("input[placeholder='替换为…']").setValue("角色乙");

    apiMock.replaceInBook.mockRejectedValueOnce(new Error("部分替换中途失败"));
    await w.find(".inline-replace-btn").trigger("click");
    await flushPromises();

    expect(refreshEntitiesSpy).toHaveBeenCalledTimes(1);
    expect(refreshNotesSpy).toHaveBeenCalledTimes(1);
    expect(outlinesSpy).toHaveBeenCalledTimes(1);
    expect(notesSpy).toHaveBeenCalledTimes(1);
    expect(entitySpy).toHaveBeenCalledWith("*");
    expect(mutationSpy).toHaveBeenCalledTimes(1);
  });

  it("closes filter popover via Escape/outside pointerdown and routes openMatch across desktop, mobile, drawer, and outline prefixes", async () => {
    const matches: SearchMatch[] = [
      createMatch({ scope: "chapters", targetId: "c1", title: "第一章" }),
      createMatch({ scope: "entities", targetId: "e1", title: "角色甲卡片" }),
      createMatch({ scope: "notes", targetId: "n1", title: "笔记甲" }),
      createMatch({ scope: "outlines", targetId: "book:bo1", title: "总纲 · 主线" }),
      createMatch({ scope: "outlines", targetId: "vol:v1", title: "卷纲 · 第一卷" }),
      createMatch({ scope: "outlines", targetId: "chap:c1", title: "章纲 · 第一章" }),
      createMatch({ scope: "outlines", targetId: "unknown:x1", title: "未知大纲" }),
    ];
    apiMock.searchBook.mockResolvedValue(matches);

    const { wrapper: w, ws, ui } = mountSidebar();
    const openChapterTab = vi.spyOn(ws, "openChapterTab").mockResolvedValue();
    const openEntityTab = vi.spyOn(ws, "openEntityTab").mockResolvedValue();
    const openNoteTab = vi.spyOn(ws, "openNoteTab").mockResolvedValue();
    const openOutlineTab = vi.spyOn(ws, "openOutlineTab").mockResolvedValue();
    const openMobileChapter = vi.spyOn(ws, "openMobileChapter").mockResolvedValue();
    const openMobileDetailPage = vi.spyOn(ui, "openMobileDetailPage").mockImplementation(() => {});
    const openMobileLeftDetail = vi.spyOn(ui, "openMobileLeftDetail").mockImplementation(() => {});
    await nextTick();

    // Filter popover close behaviors
    await w.find(".pk-search-filter-btn").trigger("click");
    await nextTick();
    expect(w.find(".pk-search-filter-popover").exists()).toBe(true);
    dispatchWindowKeydown("Escape");
    await nextTick();
    expect(w.find(".pk-search-filter-popover").exists()).toBe(false);

    await w.find(".pk-search-filter-btn").trigger("click");
    await nextTick();
    document.body.dispatchEvent(createPointerEvent("pointerdown"));
    await nextTick();
    expect(w.find(".pk-search-filter-popover").exists()).toBe(false);

    // Search
    const searchInput = w.find("input[placeholder='输入关键词并回车查找']");
    await searchInput.setValue("角色甲");
    await searchInput.trigger("keydown.enter");
    await flushPromises();

    const heads = w.findAll(".doc-head-main");
    expect(heads).toHaveLength(7);

    // Desktop routing
    ui.isMobileViewport = false;
    for (const head of heads) {
      await head.trigger("click");
    }
    await flushPromises();
    expect(openChapterTab).toHaveBeenCalledWith("c1");
    expect(openEntityTab).toHaveBeenCalledWith("e1");
    expect(openNoteTab).toHaveBeenCalledWith("n1");
    expect(openOutlineTab).toHaveBeenNthCalledWith(1, { book: { outlineId: "bo1" } }, "总纲 · 主线");
    expect(openOutlineTab).toHaveBeenNthCalledWith(2, { volume: { volumeId: "v1" } }, "卷纲 · 第一卷");
    expect(openOutlineTab).toHaveBeenNthCalledWith(3, { chapter: { chapterId: "c1" } }, "章纲 · 第一章");
    expect(openOutlineTab).toHaveBeenCalledTimes(3);

    // Mobile routing (non-drawer)
    ui.isMobileViewport = true;
    ui.mobileLeftDrawerOpen = false;
    for (const head of heads) {
      await head.trigger("click");
    }
    await flushPromises();
    expect(openMobileChapter).toHaveBeenCalledWith("c1");
    expect(openMobileDetailPage).toHaveBeenCalledWith({ kind: "entity", id: "e1" });
    expect(openMobileDetailPage).toHaveBeenCalledWith({ kind: "note", id: "n1" });
    expect(openMobileDetailPage).toHaveBeenCalledWith({
      kind: "outline",
      scope: { book: { outlineId: "bo1" } },
      scopeKey: "book:bo1",
      title: "总纲 · 主线",
    });
    expect(openMobileDetailPage).toHaveBeenCalledWith({
      kind: "outline",
      scope: { volume: { volumeId: "v1" } },
      scopeKey: "vol:v1",
      title: "卷纲 · 第一卷",
    });
    expect(openMobileDetailPage).toHaveBeenCalledWith({
      kind: "outline",
      scope: { chapter: { chapterId: "c1" } },
      scopeKey: "chap:c1",
      title: "章纲 · 第一章",
    });
    expect(openMobileDetailPage).toHaveBeenCalledTimes(5);

    // Mobile left drawer routing
    ui.mobileLeftDrawerOpen = true;
    for (const head of heads) {
      await head.trigger("click");
    }
    await flushPromises();
    expect(openMobileLeftDetail).toHaveBeenCalledWith({ kind: "chapter", chapterId: "c1" });
    expect(openMobileLeftDetail).toHaveBeenCalledWith({ kind: "entity", id: "e1" });
    expect(openMobileLeftDetail).toHaveBeenCalledWith({ kind: "note", id: "n1" });
    expect(openMobileLeftDetail).toHaveBeenCalledWith({
      kind: "outline",
      scope: { book: { outlineId: "bo1" } },
      scopeKey: "book:bo1",
      title: "总纲 · 主线",
    });
    expect(openMobileLeftDetail).toHaveBeenCalledWith({
      kind: "outline",
      scope: { volume: { volumeId: "v1" } },
      scopeKey: "vol:v1",
      title: "卷纲 · 第一卷",
    });
    expect(openMobileLeftDetail).toHaveBeenCalledWith({
      kind: "outline",
      scope: { chapter: { chapterId: "c1" } },
      scopeKey: "chap:c1",
      title: "章纲 · 第一章",
    });
    expect(openMobileLeftDetail).toHaveBeenCalledTimes(6);

    // Clicking .occ-row triggers openMatch navigation
    ui.isMobileViewport = false;
    openChapterTab.mockClear();
    await w.find(".occ-row").trigger("click");
    await flushPromises();
    expect(openChapterTab).toHaveBeenCalledWith("c1");

    // openMatch error routes to ws.setError
    const errorSpy = vi.spyOn(ws, "setError");
    const openErr = new Error("打开匹配项失败");
    openChapterTab.mockRejectedValueOnce(openErr);
    await heads[0].trigger("click");
    await flushPromises();
    expect(errorSpy).toHaveBeenCalledWith(openErr);
  });
});
