// @vitest-environment jsdom
import { nextTick } from "vue";
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import BookEditModal from "@/components/lobby/BookEditModal.vue";
import BookshelfPanel from "@/components/lobby/BookshelfPanel.vue";
import { useContextMenuStore, type ContextMenuEntry } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import {
  createComponentGlobal,
  createDeferred,
  createTestPinia,
  getActiveDialogCount,
  resetDialogEnvironment,
} from "@/test-utils/componentHarness";
import type { BookMeta, BookSummary } from "@/types/models";

const apiMocks = vi.hoisted(() => ({
  getBookTree: vi.fn(),
}));

const imageCompressMocks = vi.hoisted(() => ({
  compressImageFileToDataUrl: vi.fn(),
}));

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => false,
  api: apiMocks,
}));

vi.mock("@/utils/imageCompress", () => ({
  compressImageFileToDataUrl: imageCompressMocks.compressImageFileToDataUrl,
}));

function makeBookSummary(overrides: Partial<BookSummary> & { id: string; title: string }): BookSummary {
  return {
    status: "ongoing",
    updatedAt: "2026-01-01T00:00:00Z",
    order: 0,
    totalWords: 1200,
    coverPath: null,
    ...overrides,
  };
}

function makeBookMeta(overrides: Partial<BookMeta> & { id: string; title: string }): BookMeta {
  return {
    schemaVersion: 1,
    author: "作者甲",
    summary: "简介测试",
    status: "ongoing",
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    volumes: [],
    chapters: [],
    bookOutlines: [],
    entityTagOrder: [],
    noteTagOrder: [],
    extensions: {},
    ...overrides,
  };
}

function findMenuItem(items: ContextMenuEntry[], id: string) {
  return items.find(
    (entry): entry is Extract<ContextMenuEntry, { id: string; action: () => void | Promise<void> }> =>
      entry.type !== "divider" && entry.id === id,
  );
}

describe("BookshelfPanel", () => {
  const wrappers: VueWrapper[] = [];

  beforeEach(() => {
    apiMocks.getBookTree.mockReset();
    imageCompressMocks.compressImageFileToDataUrl.mockReset();
    document.body.innerHTML = "";
  });

  afterEach(() => {
    while (wrappers.length > 0) {
      wrappers.pop()?.unmount();
    }
    const activeDialogs = getActiveDialogCount();
    vi.restoreAllMocks();
    resetDialogEnvironment();
    expect(activeDialogs).toBe(0);
  });

  function mountShelf(books: BookSummary[] = [], options?: { mobile?: boolean; sortMode?: "manual" | "updated" }) {
    const pinia = createTestPinia();
    const ui = useUiStore();
    const ws = useWorkspaceStore();
    const dialog = useDialogStore();
    const ctxMenu = useContextMenuStore();
    const launcher = useModalLauncherStore();

    ui.isMobileViewport = options?.mobile ?? false;
    ui.bookSortMode = options?.sortMode ?? "manual";
    ws.workspace = {
      schemaVersion: 1,
      books,
      extensions: {},
    };

    const wrapper = mount(BookshelfPanel, {
      global: createComponentGlobal(pinia),
      attachTo: document.body,
    });
    wrappers.push(wrapper);
    return { wrapper, ui, ws, dialog, ctxMenu, launcher };
  }

  it("shows empty shelf message when there are no books", () => {
    const { wrapper } = mountShelf([]);
    expect(wrapper.find(".empty-shelf").exists()).toBe(true);
    expect(wrapper.find(".empty-shelf").text()).toContain("书架还是空的");
    expect(wrapper.findAll(".book-card")).toHaveLength(0);
  });

  it("switches between manual and updated sort with invalid date fallback, and opens books with error handling", async () => {
    const books = [
      makeBookSummary({ id: "bk_a", title: "作品甲", order: 0, updatedAt: "invalid-date" }),
      makeBookSummary({ id: "bk_b", title: "作品乙", order: 1, updatedAt: "2026-03-01T00:00:00Z" }),
      makeBookSummary({ id: "bk_c", title: "作品丙", order: 2, updatedAt: "" }),
      makeBookSummary({ id: "bk_d", title: "作品丁", order: 3, updatedAt: "2026-02-01T00:00:00Z" }),
    ];
    const { wrapper, ui, ws } = mountShelf(books, { sortMode: "manual" });

    const getTitles = () => wrapper.findAll(".book-title").map((el) => el.text());
    expect(getTitles()).toEqual(["作品甲", "作品乙", "作品丙", "作品丁"]);

    await wrapper.find(".sort-btn").trigger("click");
    expect(ui.bookSortMode).toBe("updated");
    // Valid dates come first (descending), empty/invalid fallback to timestamp 0 while keeping relative order
    expect(getTitles()).toEqual(["作品乙", "作品丁", "作品甲", "作品丙"]);

    await wrapper.find(".sort-btn").trigger("click");
    expect(ui.bookSortMode).toBe("manual");
    expect(getTitles()).toEqual(["作品甲", "作品乙", "作品丙", "作品丁"]);

    const openSpy = vi.spyOn(ws, "openBookInTab").mockResolvedValueOnce(undefined);
    await wrapper.findAll(".cover-box")[0].trigger("click");
    expect(openSpy).toHaveBeenCalledWith("bk_a");

    const openErr = new Error("打开失败");
    const setErrorSpy = vi.spyOn(ws, "setError");
    openSpy.mockRejectedValueOnce(openErr);
    await wrapper.findAll(".book-meta")[1].trigger("click");
    await flushPromises();
    expect(openSpy).toHaveBeenCalledWith("bk_b");
    expect(setErrorSpy).toHaveBeenCalledWith(openErr);
  });

  it("breaks ties by id.localeCompare when books share the same manual order", () => {
    const books = [
      makeBookSummary({ id: "bk_c", title: "作品丙", order: 0 }),
      makeBookSummary({ id: "bk_a", title: "作品甲", order: 0 }),
      makeBookSummary({ id: "bk_b", title: "作品乙", order: 0 }),
      makeBookSummary({ id: "bk_d", title: "作品丁", order: 1 }),
    ];
    const { wrapper } = mountShelf(books, { sortMode: "manual" });
    expect(wrapper.findAll(".book-title").map((el) => el.text())).toEqual([
      "作品甲",
      "作品乙",
      "作品丙",
      "作品丁",
    ]);
  });

  it("handles create book success, lock, and failure keeping modal and user draft open", async () => {
    const { wrapper, ws } = mountShelf([]);
    const setErrorSpy = vi.spyOn(ws, "setError");

    await wrapper.find(".tool-btn.primary").trigger("click");
    await nextTick();
    expect(wrapper.findComponent(BookEditModal).exists()).toBe(true);
    expect(document.body.querySelector(".pk-dialog-title")?.textContent).toBe("新建书籍");

    const titleInput = document.body.querySelector('input[type="text"]') as HTMLInputElement;
    const summaryInput = document.body.querySelector("textarea") as HTMLTextAreaElement;
    titleInput.value = "  失败草稿  ";
    titleInput.dispatchEvent(new Event("input"));
    summaryInput.value = "  失败简介  ";
    summaryInput.dispatchEvent(new Event("input"));
    await nextTick();

    const failDeferred = createDeferred<BookMeta>();
    const createSpy = vi.spyOn(ws, "createBook").mockReturnValueOnce(failDeferred.promise);

    (document.body.querySelector(".btn-primary") as HTMLButtonElement).click();
    await nextTick();
    expect(createSpy).toHaveBeenCalledWith("失败草稿", "失败简介", false);
    expect(wrapper.findComponent(BookEditModal).props("submitting")).toBe(true);
    expect((document.body.querySelector(".btn-primary") as HTMLButtonElement).disabled).toBe(true);

    const createErr = new Error("写盘失败");
    failDeferred.reject(createErr);
    await failDeferred.promise.catch(() => {});
    await flushPromises();

    expect(setErrorSpy).toHaveBeenCalledWith(createErr);
    expect(wrapper.findComponent(BookEditModal).exists()).toBe(true);
    expect(wrapper.findComponent(BookEditModal).props("submitting")).toBe(false);
    expect((document.body.querySelector('input[type="text"]') as HTMLInputElement).value).toBe("  失败草稿  ");
    expect((document.body.querySelector("textarea") as HTMLTextAreaElement).value).toBe("  失败简介  ");

    // Retry succeeds and closes modal
    createSpy.mockResolvedValueOnce(makeBookMeta({ id: "bk_new", title: "成功作品" }));
    titleInput.value = "成功作品";
    titleInput.dispatchEvent(new Event("input"));
    summaryInput.value = "新简介";
    summaryInput.dispatchEvent(new Event("input"));
    await nextTick();

    (document.body.querySelector(".btn-primary") as HTMLButtonElement).click();
    await flushPromises();

    expect(createSpy).toHaveBeenLastCalledWith("成功作品", "新简介", false);
    expect(wrapper.findComponent(BookEditModal).exists()).toBe(false);
    expect(getActiveDialogCount()).toBe(0);
  });

  it("fetches book summary before opening edit modal, prevents concurrent reentry, and retains modal on save error", async () => {
    const book = makeBookSummary({ id: "bk_1", title: "作品甲", order: 0 });
    const { wrapper, ws, ctxMenu } = mountShelf([book]);
    const setErrorSpy = vi.spyOn(ws, "setError");

    // Open menu and trigger edit while getBookTree stays pending
    const treeDeferred = createDeferred<BookMeta>();
    apiMocks.getBookTree.mockReturnValueOnce(treeDeferred.promise);

    await wrapper.find(".cover-more-btn").trigger("click");
    const editItem = findMenuItem(ctxMenu.menu?.items ?? [], "book-edit");
    expect(editItem?.disabled).toBe(false);

    const pendingEditOpen = editItem?.action();
    await nextTick();

    expect(apiMocks.getBookTree).toHaveBeenCalledWith("bk_1");
    expect(wrapper.findComponent(BookEditModal).exists()).toBe(false);

    // Reopening menu while loading shows book-edit disabled and direct action() call is ignored
    ctxMenu.close();
    await wrapper.find(".cover-more-btn").trigger("click");
    const loadingEditItem = findMenuItem(ctxMenu.menu?.items ?? [], "book-edit");
    expect(loadingEditItem?.disabled).toBe(true);
    await loadingEditItem?.action();
    expect(apiMocks.getBookTree).toHaveBeenCalledTimes(1);

    // First fetch rejects: no modal opens and lock releases
    const fetchErr = new Error("读取简介失败");
    treeDeferred.reject(fetchErr);
    await pendingEditOpen;
    await nextTick();

    expect(setErrorSpy).toHaveBeenCalledWith(fetchErr);
    expect(wrapper.findComponent(BookEditModal).exists()).toBe(false);
    ctxMenu.close();
    await wrapper.find(".cover-more-btn").trigger("click");
    expect(findMenuItem(ctxMenu.menu?.items ?? [], "book-edit")?.disabled).toBe(false);

    // Second fetch succeeds and mounts modal with fetched title and summary
    apiMocks.getBookTree.mockResolvedValueOnce(
      makeBookMeta({ id: "bk_1", title: "远端书名", summary: "远端简介" }),
    );
    await findMenuItem(ctxMenu.menu?.items ?? [], "book-edit")?.action();
    await nextTick();

    const modal = wrapper.findComponent(BookEditModal);
    expect(modal.exists()).toBe(true);
    expect(modal.props("initialTitle")).toBe("远端书名");
    expect(modal.props("initialSummary")).toBe("远端简介");

    const titleInput = document.body.querySelector('input[type="text"]') as HTMLInputElement;
    titleInput.value = "修改后书名";
    titleInput.dispatchEvent(new Event("input"));
    await nextTick();

    // Save fails: modal stays open and lock releases
    const saveErr = new Error("保存失败");
    const updateSpy = vi.spyOn(ws, "updateBookMeta").mockRejectedValueOnce(saveErr);
    (document.body.querySelector(".btn-primary") as HTMLButtonElement).click();
    await flushPromises();

    expect(updateSpy).toHaveBeenCalledWith({
      bookId: "bk_1",
      title: "修改后书名",
      summary: "远端简介",
    });
    expect(setErrorSpy).toHaveBeenCalledWith(saveErr);
    expect(wrapper.findComponent(BookEditModal).exists()).toBe(true);
    expect(wrapper.findComponent(BookEditModal).props("submitting")).toBe(false);
    expect((document.body.querySelector('input[type="text"]') as HTMLInputElement).value).toBe("修改后书名");

    // Save with pending deferred: savingEdit blocks concurrent edit modal open (including direct action())
    const saveDeferred = createDeferred<BookMeta>();
    updateSpy.mockReturnValueOnce(saveDeferred.promise);
    (document.body.querySelector(".btn-primary") as HTMLButtonElement).click();
    await nextTick();

    expect(wrapper.findComponent(BookEditModal).props("submitting")).toBe(true);
    ctxMenu.close();
    await wrapper.find(".cover-more-btn").trigger("click");
    const savingEditItem = findMenuItem(ctxMenu.menu?.items ?? [], "book-edit");
    expect(savingEditItem?.disabled).toBe(true);
    await savingEditItem?.action();
    expect(apiMocks.getBookTree).toHaveBeenCalledTimes(2);
    expect(updateSpy).toHaveBeenCalledTimes(2);

    saveDeferred.resolve(makeBookMeta({ id: "bk_1", title: "修改后书名", summary: "远端简介" }));
    await flushPromises();

    expect(wrapper.findComponent(BookEditModal).exists()).toBe(false);
    expect(getActiveDialogCount()).toBe(0);
  });

  it("handles cover upload, cancel, error paths, and conditional clear-cover menu item", async () => {
    const bookNoCover = makeBookSummary({ id: "bk_1", title: "作品甲", order: 0, coverPath: null });
    const bookWithCover = makeBookSummary({
      id: "bk_2",
      title: "作品乙",
      order: 1,
      coverPath: "covers/bk_2.jpg",
    });
    const { wrapper, ws, ctxMenu } = mountShelf([bookNoCover, bookWithCover]);
    const setErrorSpy = vi.spyOn(ws, "setError");
    const setCoverSpy = vi.spyOn(ws, "setBookCover").mockResolvedValue(undefined);
    const fileInput = wrapper.find('input[type="file"]').element as HTMLInputElement;
    vi.spyOn(fileInput, "click").mockImplementation(() => {});

    // No cover: clear-cover item must not appear
    const moreBtns = wrapper.findAll(".cover-more-btn");
    await moreBtns[0].trigger("click");
    expect(findMenuItem(ctxMenu.menu?.items ?? [], "book-clear-cover")).toBeUndefined();

    // Cancel file picker (empty files) does nothing
    findMenuItem(ctxMenu.menu?.items ?? [], "book-cover")?.action();
    Object.defineProperty(fileInput, "files", { value: [], configurable: true });
    fileInput.dispatchEvent(new Event("change"));
    await nextTick();
    expect(imageCompressMocks.compressImageFileToDataUrl).not.toHaveBeenCalled();
    expect(setCoverSpy).not.toHaveBeenCalled();

    // Upload succeeds
    const mockFile = new File(["img"], "cover.png", { type: "image/png" });
    imageCompressMocks.compressImageFileToDataUrl.mockResolvedValueOnce("data:image/jpeg;base64,abc");
    findMenuItem(ctxMenu.menu?.items ?? [], "book-cover")?.action();
    Object.defineProperty(fileInput, "files", { value: [mockFile], configurable: true });
    fileInput.dispatchEvent(new Event("change"));
    await flushPromises();
    expect(imageCompressMocks.compressImageFileToDataUrl).toHaveBeenCalledWith(mockFile, 480, 640, 0.85);
    expect(setCoverSpy).toHaveBeenCalledWith("bk_1", "data:image/jpeg;base64,abc", false);

    // Compression failure reports error and skips setBookCover
    const compressErr = new Error("压缩失败");
    imageCompressMocks.compressImageFileToDataUrl.mockRejectedValueOnce(compressErr);
    findMenuItem(ctxMenu.menu?.items ?? [], "book-cover")?.action();
    Object.defineProperty(fileInput, "files", { value: [mockFile], configurable: true });
    fileInput.dispatchEvent(new Event("change"));
    await flushPromises();
    expect(setErrorSpy).toHaveBeenCalledWith(compressErr);
    expect(setCoverSpy).toHaveBeenCalledTimes(1);

    // Save cover failure reports error
    const saveCoverErr = new Error("封面保存失败");
    imageCompressMocks.compressImageFileToDataUrl.mockResolvedValueOnce("data:image/jpeg;base64,xyz");
    setCoverSpy.mockRejectedValueOnce(saveCoverErr);
    findMenuItem(ctxMenu.menu?.items ?? [], "book-cover")?.action();
    Object.defineProperty(fileInput, "files", { value: [mockFile], configurable: true });
    fileInput.dispatchEvent(new Event("change"));
    await flushPromises();
    expect(setErrorSpy).toHaveBeenCalledWith(saveCoverErr);

    // Switching cover picker to another book while compression is in flight keeps targetBookId snapshot
    const compressFirst = createDeferred<string>();
    const compressSecond = createDeferred<string>();
    imageCompressMocks.compressImageFileToDataUrl
      .mockReturnValueOnce(compressFirst.promise)
      .mockReturnValueOnce(compressSecond.promise);
    setCoverSpy.mockResolvedValue(undefined);
    setCoverSpy.mockClear();

    findMenuItem(ctxMenu.menu?.items ?? [], "book-cover")?.action();
    Object.defineProperty(fileInput, "files", { value: [mockFile], configurable: true });
    fileInput.dispatchEvent(new Event("change"));
    await nextTick();

    // Open menu on bk_2 and start its cover picker while bk_1 compression is still pending
    ctxMenu.close();
    await moreBtns[1].trigger("click");
    findMenuItem(ctxMenu.menu?.items ?? [], "book-cover")?.action();
    Object.defineProperty(fileInput, "files", { value: [mockFile], configurable: true });
    fileInput.dispatchEvent(new Event("change"));
    await nextTick();

    compressFirst.resolve("data:image/jpeg;base64,book1");
    await flushPromises();
    expect(setCoverSpy).toHaveBeenNthCalledWith(1, "bk_1", "data:image/jpeg;base64,book1", false);

    compressSecond.resolve("data:image/jpeg;base64,book2");
    await flushPromises();
    expect(setCoverSpy).toHaveBeenNthCalledWith(2, "bk_2", "data:image/jpeg;base64,book2", false);

    // Consecutive cover selections on the same book discard stale out-of-order compression results
    const sameBookFirst = createDeferred<string>();
    const sameBookSecond = createDeferred<string>();
    imageCompressMocks.compressImageFileToDataUrl
      .mockReturnValueOnce(sameBookFirst.promise)
      .mockReturnValueOnce(sameBookSecond.promise);
    setCoverSpy.mockClear();
    setErrorSpy.mockClear();

    ctxMenu.close();
    await wrapper.findAll(".cover-more-btn")[0].trigger("click");
    findMenuItem(ctxMenu.menu?.items ?? [], "book-cover")?.action();
    Object.defineProperty(fileInput, "files", { value: [mockFile], configurable: true });
    fileInput.dispatchEvent(new Event("change"));
    await nextTick();

    findMenuItem(ctxMenu.menu?.items ?? [], "book-cover")?.action();
    Object.defineProperty(fileInput, "files", { value: [mockFile], configurable: true });
    fileInput.dispatchEvent(new Event("change"));
    await nextTick();

    sameBookSecond.resolve("data:image/jpeg;base64,latest");
    await flushPromises();
    expect(setCoverSpy).toHaveBeenCalledTimes(1);
    expect(setCoverSpy).toHaveBeenCalledWith("bk_1", "data:image/jpeg;base64,latest", false);

    sameBookFirst.resolve("data:image/jpeg;base64,stale");
    await flushPromises();
    expect(setCoverSpy).toHaveBeenCalledTimes(1);
    expect(setErrorSpy).not.toHaveBeenCalled();

    // Stale compression rejection for the same book is also ignored
    const sameBookStaleErr = createDeferred<string>();
    const sameBookLatestOk = createDeferred<string>();
    imageCompressMocks.compressImageFileToDataUrl
      .mockReturnValueOnce(sameBookStaleErr.promise)
      .mockReturnValueOnce(sameBookLatestOk.promise);
    setCoverSpy.mockClear();

    findMenuItem(ctxMenu.menu?.items ?? [], "book-cover")?.action();
    Object.defineProperty(fileInput, "files", { value: [mockFile], configurable: true });
    fileInput.dispatchEvent(new Event("change"));
    await nextTick();

    findMenuItem(ctxMenu.menu?.items ?? [], "book-cover")?.action();
    Object.defineProperty(fileInput, "files", { value: [mockFile], configurable: true });
    fileInput.dispatchEvent(new Event("change"));
    await nextTick();

    sameBookLatestOk.resolve("data:image/jpeg;base64,ok");
    await flushPromises();
    sameBookStaleErr.reject(new Error("过期压缩异常"));
    await flushPromises();
    expect(setCoverSpy).toHaveBeenCalledTimes(1);
    expect(setCoverSpy).toHaveBeenCalledWith("bk_1", "data:image/jpeg;base64,ok", false);
    expect(setErrorSpy).not.toHaveBeenCalled();

    // Book with coverPath shows clear-cover and calls setBookCover(id, null, true)
    ctxMenu.close();
    await moreBtns[1].trigger("click");
    const clearItem = findMenuItem(ctxMenu.menu?.items ?? [], "book-clear-cover");
    expect(clearItem).toBeDefined();
    await clearItem?.action();
    expect(setCoverSpy).toHaveBeenLastCalledWith("bk_2", null, true);

    const clearErr = new Error("恢复失败");
    setCoverSpy.mockRejectedValueOnce(clearErr);
    await clearItem?.action();
    expect(setErrorSpy).toHaveBeenCalledWith(clearErr);
  });

  it("handles delete confirmation, delete error, and import/export launcher actions", async () => {
    const book = makeBookSummary({ id: "bk_1", title: "作品甲", order: 0 });
    const { wrapper, ws, dialog, ctxMenu, launcher } = mountShelf([book]);
    const setErrorSpy = vi.spyOn(ws, "setError");
    const deleteSpy = vi.spyOn(ws, "deleteBook").mockResolvedValue(undefined);
    const transferSpy = vi.spyOn(launcher, "openTransfer").mockImplementation(() => {});

    // Import toolbar button
    const toolbarBtns = wrapper.findAll(".shelf-toolbar .tool-btn");
    await toolbarBtns[1].trigger("click");
    expect(transferSpy).toHaveBeenCalledWith({ mode: "import-book" });

    // Export menu item
    await wrapper.find(".cover-more-btn").trigger("click");
    findMenuItem(ctxMenu.menu?.items ?? [], "book-export")?.action();
    expect(transferSpy).toHaveBeenCalledWith({ mode: "export-book", book });

    // Delete cancelled does not invoke ws.deleteBook
    const confirmSpy = vi.spyOn(dialog, "confirm").mockResolvedValueOnce(false);
    await findMenuItem(ctxMenu.menu?.items ?? [], "book-delete")?.action();
    expect(confirmSpy).toHaveBeenCalledTimes(1);
    expect(deleteSpy).not.toHaveBeenCalled();

    // Delete confirmed succeeds
    confirmSpy.mockResolvedValueOnce(true);
    await findMenuItem(ctxMenu.menu?.items ?? [], "book-delete")?.action();
    expect(deleteSpy).toHaveBeenCalledWith("bk_1");

    // Delete failure calls ws.setError
    const deleteErr = new Error("删除失败");
    confirmSpy.mockResolvedValueOnce(true);
    deleteSpy.mockRejectedValueOnce(deleteErr);
    await findMenuItem(ctxMenu.menu?.items ?? [], "book-delete")?.action();
    expect(setErrorSpy).toHaveBeenCalledWith(deleteErr);
  });

  it("handles desktop/mobile context menu and checks move-prev/next bounds by manual order in updated mode", async () => {
    const books = [
      makeBookSummary({ id: "bk_a", title: "作品甲", order: 0, updatedAt: "2026-01-01T00:00:00Z" }),
      makeBookSummary({ id: "bk_b", title: "作品乙", order: 1, updatedAt: "2026-02-01T00:00:00Z" }),
      makeBookSummary({ id: "bk_c", title: "作品丙", order: 2, updatedAt: "2026-03-01T00:00:00Z" }),
    ];
    const { wrapper, ui, ws, ctxMenu } = mountShelf(books, { sortMode: "updated", mobile: false });
    const setErrorSpy = vi.spyOn(ws, "setError");
    const reorderSpy = vi.spyOn(ws, "reorderBooks").mockResolvedValue(undefined);

    // Visual order in updated mode: [bk_c (order 2), bk_b (order 1), bk_a (order 0)]
    const cards = wrapper.findAll(".book-card");
    expect(cards.map((c) => c.find(".book-title").text())).toEqual(["作品丙", "作品乙", "作品甲"]);

    // Desktop right-click opens menu; bk_c is first in view yet LAST in manual order
    const desktopCtxEvent = new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: 100,
      clientY: 120,
    });
    cards[0].element.dispatchEvent(desktopCtxEvent);
    expect(desktopCtxEvent.defaultPrevented).toBe(true);
    expect(ctxMenu.menu).not.toBeNull();
    expect(findMenuItem(ctxMenu.menu?.items ?? [], "book-move-prev")?.disabled).toBe(false);
    expect(findMenuItem(ctxMenu.menu?.items ?? [], "book-move-next")?.disabled).toBe(true);

    // bk_a is last in view yet FIRST in manual order
    ctxMenu.close();
    await cards[2].find(".cover-more-btn").trigger("click");
    expect(findMenuItem(ctxMenu.menu?.items ?? [], "book-move-prev")?.disabled).toBe(true);
    expect(findMenuItem(ctxMenu.menu?.items ?? [], "book-move-next")?.disabled).toBe(false);

    // Move bk_c one step earlier in manual order -> switches to manual and calls reorderBooks
    ctxMenu.close();
    await cards[0].find(".cover-more-btn").trigger("click");
    await findMenuItem(ctxMenu.menu?.items ?? [], "book-move-prev")?.action();
    expect(ui.bookSortMode).toBe("manual");
    expect(reorderSpy).toHaveBeenCalledWith(["bk_a", "bk_c", "bk_b"]);

    // Reorder error in updated mode reports to ws.setError and keeps sortMode as "updated"
    ui.bookSortMode = "updated";
    const reorderErr = new Error("排序保存失败");
    reorderSpy.mockRejectedValueOnce(reorderErr);
    await findMenuItem(ctxMenu.menu?.items ?? [], "book-move-prev")?.action();
    expect(setErrorSpy).toHaveBeenCalledWith(reorderErr);
    expect(ui.bookSortMode).toBe("updated");

    // In-flight reorder blocks concurrent reentry and disables move menu items
    const reorderDeferred = createDeferred<void>();
    reorderSpy.mockReturnValueOnce(reorderDeferred.promise);
    reorderSpy.mockClear();
    const pendingMove = findMenuItem(ctxMenu.menu?.items ?? [], "book-move-prev")?.action();
    await nextTick();
    expect(reorderSpy).toHaveBeenCalledTimes(1);
    expect(reorderSpy).toHaveBeenCalledWith(["bk_a", "bk_c", "bk_b"]);

    // Reopening menu while reordering shows move items disabled
    ctxMenu.close();
    await cards[1].find(".cover-more-btn").trigger("click");
    expect(findMenuItem(ctxMenu.menu?.items ?? [], "book-move-prev")?.disabled).toBe(true);
    expect(findMenuItem(ctxMenu.menu?.items ?? [], "book-move-next")?.disabled).toBe(true);

    // Calling move action directly while locked is ignored
    await findMenuItem(ctxMenu.menu?.items ?? [], "book-move-next")?.action();
    expect(reorderSpy).toHaveBeenCalledTimes(1);

    reorderDeferred.resolve(undefined);
    await pendingMove;
    await flushPromises();
    expect(ui.bookSortMode).toBe("manual");

    // Execute book-move-next on bk_a (manual index 0) -> swaps with bk_b
    ctxMenu.close();
    const manualCards = wrapper.findAll(".book-card");
    expect(manualCards.map((c) => c.find(".book-title").text())).toEqual(["作品甲", "作品乙", "作品丙"]);
    await manualCards[0].find(".cover-more-btn").trigger("click");
    const moveNextItem = findMenuItem(ctxMenu.menu?.items ?? [], "book-move-next");
    expect(moveNextItem?.disabled).toBe(false);
    await moveNextItem?.action();
    expect(reorderSpy).toHaveBeenLastCalledWith(["bk_b", "bk_a", "bk_c"]);

    // Mobile right-click calls preventDefault and does not open menu
    ctxMenu.close();
    ui.isMobileViewport = true;
    await nextTick();
    const mobileCtxEvent = new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: 40,
      clientY: 60,
    });
    manualCards[0].element.dispatchEvent(mobileCtxEvent);
    expect(mobileCtxEvent.defaultPrevented).toBe(true);
    expect(ctxMenu.menu).toBeNull();
  });

  it("omits move-prev and move-next menu items when only one book exists", async () => {
    const singleBook = makeBookSummary({ id: "bk_only", title: "唯一作品", order: 0 });
    const { wrapper, ctxMenu } = mountShelf([singleBook]);

    await wrapper.find(".cover-more-btn").trigger("click");
    expect(findMenuItem(ctxMenu.menu?.items ?? [], "book-move-prev")).toBeUndefined();
    expect(findMenuItem(ctxMenu.menu?.items ?? [], "book-move-next")).toBeUndefined();
  });
});
