// @vitest-environment jsdom
import { defineComponent, h } from "vue";
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import MobileDrawerChapterPreview from "@/components/mobile/MobileDrawerChapterPreview.vue";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import {
  createComponentGlobal,
  createDeferred,
  createImeEnterEvent,
  createTestPinia,
  getActiveDialogCount,
  resetDialogEnvironment,
} from "@/test-utils/componentHarness";
import type { BookMeta } from "@/types/models";

const apiMock = vi.hoisted(() => ({
  readChapter: vi.fn(),
  readOutline: vi.fn(),
  saveChapter: vi.fn(),
  updateChapterMeta: vi.fn(),
  writeClientLog: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => true,
  api: apiMock,
}));

const NovelEditorStub = defineComponent({
  name: "NovelEditor",
  props: {
    modelValue: { type: String, default: "" },
    docKey: { type: String, default: "" },
    readonly: { type: Boolean, default: false },
    variant: { type: String, default: "outline" },
    placeholder: { type: String, default: "" },
    pureMode: { type: Boolean, default: false },
    formatRule: { type: Object, default: undefined },
    entityMatcher: { type: Object, default: undefined },
  },
  emits: ["update:model-value"],
  setup(props, { emit }) {
    return () =>
      h(
        "textarea",
        {
          class: "novel-editor-stub",
          value: props.modelValue,
          onInput: (e: Event) => {
            emit("update:model-value", (e.target as HTMLTextAreaElement).value);
          },
        },
        props.modelValue,
      );
  },
});

function createBook(): BookMeta {
  return {
    schemaVersion: 1,
    id: "bk_1",
    title: "测试作品",
    author: "作者甲",
    summary: "",
    status: "ongoing",
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
    volumes: [{ id: "vol_1", title: "第一卷", order: 0, collapsed: false }],
    bookOutlines: [],
    chapters: [
      {
        id: "ch_1",
        volumeId: "vol_1",
        title: "第一章",
        order: 0,
        format: "plain",
        wordCount: 50,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
      {
        id: "ch_2",
        volumeId: "vol_1",
        title: "第二章",
        order: 1,
        format: "plain",
        wordCount: 120,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
    ],
    entityTagOrder: [],
    noteTagOrder: [],
    extensions: {},
  };
}

describe("MobileDrawerChapterPreview", () => {
  let wrapper: VueWrapper | null = null;

  beforeEach(() => {
    vi.clearAllMocks();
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

  it("renders readonly badge and plain text body without inputs for the currently edited chapter", async () => {
    const pinia = createTestPinia();
    const ui = useUiStore();
    const ws = useWorkspaceStore();
    ws.currentBook = createBook();
    ws.currentChapterId = "ch_1";
    ws.chapterContent = "当前正在编辑的正文内容";
    ui.openMobileChapterPage(null, "ch_1");

    wrapper = mount(MobileDrawerChapterPreview, {
      props: { chapterId: "ch_1" },
      global: createComponentGlobal(pinia, {
        stubs: { NovelEditor: NovelEditorStub },
      }),
    });
    await flushPromises();

    expect(wrapper.find(".dcp-badge").text()).toBe("当前编辑");
    expect(wrapper.find(".dcp-body").text()).toBe("当前正在编辑的正文内容");
    expect(wrapper.find("input.dcp-title-input").exists()).toBe(false);
    expect(wrapper.findComponent(NovelEditorStub).exists()).toBe(false);
    expect(apiMock.readChapter).not.toHaveBeenCalled();
  });

  it("renders readonly badge and plain text body when readonly=true on another chapter", async () => {
    const pinia = createTestPinia();
    const ws = useWorkspaceStore();
    ws.currentBook = createBook();
    ws.currentChapterId = "ch_1";
    apiMock.readChapter.mockResolvedValueOnce({ content: "第二章只读正文" });
    apiMock.readOutline.mockResolvedValueOnce({ content: "第二章章纲" });

    wrapper = mount(MobileDrawerChapterPreview, {
      props: { chapterId: "ch_2", readonly: true },
      global: createComponentGlobal(pinia, {
        stubs: { NovelEditor: NovelEditorStub },
      }),
    });
    await flushPromises();

    expect(wrapper.find(".dcp-badge").text()).toBe("当前编辑");
    expect(wrapper.find(".dcp-body").text()).toBe("第二章只读正文");
    expect(wrapper.find("input.dcp-title-input").exists()).toBe(false);
    expect(wrapper.findComponent(NovelEditorStub).exists()).toBe(false);
  });

  it("supports editing another chapter: blocks IME Enter rename, commits on non-composing Enter/blur, and flushes content with 0 active seconds", async () => {
    const pinia = createTestPinia();
    const ws = useWorkspaceStore();
    ws.currentBook = createBook();
    ws.currentChapterId = "ch_1";
    ws.workspace = {
      schemaVersion: 1,
      books: [
        {
          id: "bk_1",
          title: "测试作品",
          status: "ongoing",
          updatedAt: "2026-12-20T00:00:00Z",
          order: 0,
          totalWords: 170,
          coverPath: null,
        },
      ],
      extensions: {},
    };

    apiMock.readChapter.mockResolvedValueOnce({ content: "第二章原始正文" });
    apiMock.readOutline.mockResolvedValueOnce({ content: "第二章章纲" });
    apiMock.updateChapterMeta.mockResolvedValue({
      id: "ch_2",
      volumeId: "vol_1",
      title: "第二章 修订版",
      order: 1,
      format: "plain",
      wordCount: 120,
      updatedAt: "2026-12-21T00:00:00Z",
      hasConflict: false,
    });
    apiMock.saveChapter.mockResolvedValueOnce({
      chapter: {
        id: "ch_2",
        volumeId: "vol_1",
        title: "第二章 修订版",
        order: 1,
        format: "plain",
        wordCount: 234,
        updatedAt: "2026-12-21T00:05:00Z",
        hasConflict: false,
      },
      todayNetWords: 114,
      totalBookWords: 284,
    });

    wrapper = mount(MobileDrawerChapterPreview, {
      props: { chapterId: "ch_2" },
      global: createComponentGlobal(pinia, {
        stubs: { NovelEditor: NovelEditorStub },
      }),
    });
    await flushPromises();

    const titleInput = wrapper.find("input.dcp-title-input");
    const editor = wrapper.findComponent(NovelEditorStub);
    expect(titleInput.exists()).toBe(true);
    expect(editor.exists()).toBe(true);
    expect(editor.props("modelValue")).toBe("第二章原始正文");

    // IME composing Enter must NOT trigger rename
    await titleInput.setValue("第二章 修订版");
    titleInput.element.dispatchEvent(createImeEnterEvent("isComposing"));
    await flushPromises();
    expect(apiMock.updateChapterMeta).not.toHaveBeenCalled();

    // Normal Enter triggers rename
    await titleInput.trigger("keydown", { key: "Enter" });
    await flushPromises();
    expect(apiMock.updateChapterMeta).toHaveBeenCalledTimes(1);
    expect(apiMock.updateChapterMeta).toHaveBeenCalledWith({
      bookId: "bk_1",
      chapterId: "ch_2",
      title: "第二章 修订版",
    });

    // Edit content and call exposed flushSave()
    editor.vm.$emit("update:model-value", "第二章修改后的正文内容");
    await flushPromises();
    const vm = wrapper.vm as unknown as { flushSave: () => Promise<boolean> };
    const saved = await vm.flushSave();
    expect(saved).toBe(true);

    expect(apiMock.saveChapter).toHaveBeenCalledTimes(1);
    expect(apiMock.saveChapter).toHaveBeenCalledWith(
      "bk_1",
      "ch_2",
      "第二章修改后的正文内容",
      0,
    );
    expect(ws.currentBook?.chapters.find((c) => c.id === "ch_2")?.wordCount).toBe(234);
    expect(ws.todayNetWords).toBe(114);
    expect(ws.workspace?.books[0].totalWords).toBe(284);
  });

  it("shows error notice and retry button when api.readChapter fails", async () => {
    const pinia = createTestPinia();
    const ws = useWorkspaceStore();
    ws.currentBook = createBook();
    ws.currentChapterId = "ch_1";
    apiMock.readChapter.mockRejectedValueOnce(new Error("章节文件读取失败"));
    apiMock.readOutline.mockResolvedValueOnce({ content: "" });

    wrapper = mount(MobileDrawerChapterPreview, {
      props: { chapterId: "ch_2" },
      global: createComponentGlobal(pinia, {
        stubs: { NovelEditor: NovelEditorStub },
      }),
    });
    await flushPromises();

    expect(wrapper.find(".pk-state-notice.variant-error").exists()).toBe(true);
    expect(wrapper.text()).toContain("章节读取失败");
    expect(wrapper.text()).toContain("章节文件读取失败");
    const retryBtn = wrapper.findAll("button").find((b) => b.text() === "重新加载");
    expect(retryBtn).toBeDefined();

    // Retry succeeds and renders editor
    apiMock.readChapter.mockResolvedValueOnce({ content: "重试加载成功正文" });
    apiMock.readOutline.mockResolvedValueOnce({ content: "" });
    await retryBtn!.trigger("click");
    await flushPromises();

    expect(wrapper.find(".pk-state-notice.variant-error").exists()).toBe(false);
    expect(wrapper.findComponent(NovelEditorStub).props("modelValue")).toBe("重试加载成功正文");
  });

  it("reverts empty title draft, deduplicates Enter+blur rename, and returns false when save or rename fails", async () => {
    const pinia = createTestPinia();
    const ws = useWorkspaceStore();
    ws.currentBook = createBook();
    ws.currentChapterId = "ch_1";

    apiMock.readChapter.mockResolvedValueOnce({ content: "第二章正文" });
    apiMock.readOutline.mockResolvedValueOnce({ content: "第二章章纲预览" });

    wrapper = mount(MobileDrawerChapterPreview, {
      props: { chapterId: "ch_2" },
      global: createComponentGlobal(pinia, {
        stubs: { NovelEditor: NovelEditorStub },
      }),
    });
    await flushPromises();

    expect(wrapper.find(".dcp-outline-text").text()).toBe("第二章章纲预览");

    const titleInput = wrapper.find("input.dcp-title-input");
    // Empty/whitespace title reverts to original on blur without calling API
    await titleInput.setValue("   ");
    await titleInput.trigger("blur");
    await flushPromises();
    expect((titleInput.element as HTMLInputElement).value).toBe("第二章");
    expect(apiMock.updateChapterMeta).not.toHaveBeenCalled();

    // Concurrent Enter + blur deduplicates into a single rename call
    const renameDef = createDeferred<BookMeta["chapters"][number]>();
    apiMock.updateChapterMeta.mockReturnValueOnce(renameDef.promise);
    await titleInput.setValue("第二章 去重标题");
    await titleInput.trigger("keydown", { key: "Enter" });
    await titleInput.trigger("blur");
    expect(apiMock.updateChapterMeta).toHaveBeenCalledTimes(1);
    renameDef.resolve({
      ...ws.currentBook.chapters[1],
      title: "第二章 去重标题",
    });
    await flushPromises();

    // Rename failure returns false from flushSave and records errorMessage
    apiMock.updateChapterMeta.mockRejectedValueOnce(new Error("重命名写入失败"));
    await titleInput.setValue("第二章 失败标题");
    const vm = wrapper.vm as unknown as { flushSave: () => Promise<boolean> };
    expect(await vm.flushSave()).toBe(false);
    expect(ws.errorMessage).toContain("重命名写入失败");

    // Restore valid title, then verify saveChapter failure returns false
    await titleInput.setValue("第二章 去重标题");
    wrapper.findComponent(NovelEditorStub).vm.$emit("update:model-value", "写盘失败测试正文");
    await flushPromises();
    apiMock.saveChapter.mockRejectedValueOnce(new Error("正文写盘失败"));
    expect(await vm.flushSave()).toBe(false);
    expect(ws.errorMessage).toContain("正文写盘失败");
  });

  it("flushes buffered input and old chapter title before switching chapters, and guards out-of-order loads", async () => {
    const pinia = createTestPinia();
    const ws = useWorkspaceStore();
    const book = createBook();
    book.chapters.push({
      id: "ch_3",
      volumeId: "vol_1",
      title: "第三章",
      order: 2,
      format: "plain",
      wordCount: 80,
      updatedAt: "2026-12-20T00:00:00Z",
      hasConflict: false,
    });
    ws.currentBook = book;
    ws.currentChapterId = "ch_1";

    apiMock.readChapter.mockResolvedValueOnce({ content: "第二章旧文" });
    apiMock.readOutline.mockResolvedValueOnce({ content: "" });

    wrapper = mount(MobileDrawerChapterPreview, {
      props: { chapterId: "ch_2" },
      global: createComponentGlobal(pinia, {
        stubs: { NovelEditor: NovelEditorStub },
      }),
    });
    await flushPromises();

    // Simulate >16k buffered input emitted only when flushEditorInputBuffers runs
    const unregister = ws.registerEditorInputFlusher(() => {
      wrapper?.findComponent(NovelEditorStub).vm.$emit("update:model-value", "第二章缓冲新文");
    });

    await wrapper.find("input.dcp-title-input").setValue("第二章 未失焦标题");
    apiMock.updateChapterMeta.mockResolvedValueOnce({
      ...book.chapters[1],
      title: "第二章 未失焦标题",
    });
    apiMock.saveChapter.mockResolvedValueOnce({
      chapter: { ...book.chapters[1], title: "第二章 未失焦标题", wordCount: 8 },
      todayNetWords: 8,
      totalBookWords: 200,
    });

    const slowCh3 = createDeferred<{ content: string }>();
    apiMock.readChapter.mockReturnValueOnce(slowCh3.promise);
    apiMock.readOutline.mockResolvedValueOnce({ content: "" });

    await wrapper.setProps({ chapterId: "ch_3" });
    await flushPromises();
    unregister();

    // Old chapter ch_2 title and buffered body were flushed to ch_2 (never ch_3)
    expect(apiMock.updateChapterMeta).toHaveBeenCalledWith({
      bookId: "bk_1",
      chapterId: "ch_2",
      title: "第二章 未失焦标题",
    });
    expect(apiMock.saveChapter).toHaveBeenCalledWith("bk_1", "ch_2", "第二章缓冲新文", 0);

    // Out-of-order switch back to ch_2 resolves before slowCh3 -> slowCh3 must be ignored
    apiMock.readChapter.mockResolvedValueOnce({ content: "第二章最新正文" });
    apiMock.readOutline.mockResolvedValueOnce({ content: "" });
    await wrapper.setProps({ chapterId: "ch_2" });
    await flushPromises();

    slowCh3.resolve({ content: "过期的第三章正文" });
    await flushPromises();
    expect(wrapper.findComponent(NovelEditorStub).props("modelValue")).toBe("第二章最新正文");
  });

  it("handles broadcast reload dirty protection, readonly snapshot flush failure, and skips redundant self re-read", async () => {
    const pinia = createTestPinia();
    const ws = useWorkspaceStore();
    const launcher = useModalLauncherStore();
    ws.currentBook = createBook();
    ws.currentChapterId = "ch_1";

    apiMock.readChapter.mockResolvedValueOnce({ content: "第二章初始" });
    apiMock.readOutline.mockResolvedValueOnce({ content: "" });

    wrapper = mount(MobileDrawerChapterPreview, {
      props: { chapterId: "ch_2" },
      global: createComponentGlobal(pinia, {
        stubs: { NovelEditor: NovelEditorStub },
      }),
    });
    await flushPromises();

    // Dirty editor ignores wildcard broadcast reload
    wrapper.findComponent(NovelEditorStub).vm.$emit("update:model-value", "本地未保存编辑");
    await flushPromises();
    launcher.notifyAllChaptersUpdated();
    await flushPromises();
    expect(apiMock.readChapter).toHaveBeenCalledTimes(1);
    expect(wrapper.findComponent(NovelEditorStub).props("modelValue")).toBe("本地未保存编辑");

    // Snapshot restore updates content locally without triggering redundant self api.readChapter
    apiMock.saveChapter.mockResolvedValueOnce({
      chapter: { ...ws.currentBook.chapters[1], wordCount: 7 },
      todayNetWords: 7,
      totalBookWords: 170,
    });
    const vm = wrapper.vm as unknown as {
      getSnapshotRequest: () => Promise<{ onRestored?: (c: string) => Promise<void> } | null>;
    };
    const req = await vm.getSnapshotRequest();
    expect(req).not.toBeNull();
    apiMock.readChapter.mockClear();
    // Mock refreshCurrentBookTree dependency (getBookTree/getWorkspace) via spy
    vi.spyOn(ws, "refreshCurrentBookTree").mockResolvedValueOnce(undefined);
    await req!.onRestored?.("恢复后的历史正文");
    await flushPromises();
    expect(wrapper.findComponent(NovelEditorStub).props("modelValue")).toBe("恢复后的历史正文");
    expect(apiMock.readChapter).not.toHaveBeenCalled();

    // Readonly snapshot request returns null if ws.flushPendingSaves fails
    await wrapper.setProps({ readonly: true });
    await flushPromises();
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(false);
    expect(await vm.getSnapshotRequest()).toBeNull();
  });

  it("flushes >16k buffered input even when chapter flips to readonly/active mid-buffer", async () => {
    const pinia = createTestPinia();
    const ui = useUiStore();
    const ws = useWorkspaceStore();
    ws.currentBook = createBook();
    ws.currentChapterId = "ch_1";
    ui.openMobileChapterPage(null, "ch_1");

    apiMock.readChapter.mockResolvedValueOnce({ content: "第二章初始长正文" });
    apiMock.readOutline.mockResolvedValueOnce({ content: "" });

    wrapper = mount(MobileDrawerChapterPreview, {
      props: { chapterId: "ch_2" },
      global: createComponentGlobal(pinia, {
        stubs: { NovelEditor: NovelEditorStub },
      }),
    });
    await flushPromises();

    // Simulate >16k buffered input that only flushes when ws.flushEditorInputBuffers() runs
    let pendingBuffered = "第二章缓冲末尾新字";
    const unregister = ws.registerEditorInputFlusher(() => {
      if (!pendingBuffered) return;
      const val = pendingBuffered;
      pendingBuffered = "";
      wrapper?.findComponent(NovelEditorStub).vm.$emit("update:model-value", val);
    });

    apiMock.saveChapter.mockResolvedValueOnce({
      chapter: { ...ws.currentBook.chapters[1], wordCount: 9 },
      todayNetWords: 9,
      totalBookWords: 179,
    });

    // Simultaneously flip to readonly via isActiveEditingChapter becoming true
    ws.currentChapterId = "ch_2";
    ui.openMobileChapterPage(null, "ch_2");
    await flushPromises();
    unregister();

    expect(apiMock.saveChapter).toHaveBeenCalledTimes(1);
    expect(apiMock.saveChapter).toHaveBeenCalledWith("bk_1", "ch_2", "第二章缓冲末尾新字", 0);
    expect(wrapper.find(".dcp-badge").text()).toBe("当前编辑");
  });

  it("allows editing and saving ch_1 when mobileBookPage is detail even if ws.currentChapterId is ch_1", async () => {
    const pinia = createTestPinia();
    const ui = useUiStore();
    const ws = useWorkspaceStore();
    ws.currentBook = createBook();
    ws.currentChapterId = "ch_1";
    ui.openMobileDetailPage({ kind: "note", id: "nt_1" });

    apiMock.readChapter.mockResolvedValueOnce({ content: "第一章详情态正文" });
    apiMock.readOutline.mockResolvedValueOnce({ content: "第一章章纲" });
    apiMock.saveChapter.mockResolvedValueOnce({
      chapter: {
        ...ws.currentBook.chapters[0],
        wordCount: 10,
      },
      todayNetWords: 2,
      totalBookWords: 130,
    });

    wrapper = mount(MobileDrawerChapterPreview, {
      props: { chapterId: "ch_1" },
      global: createComponentGlobal(pinia, {
        stubs: { NovelEditor: NovelEditorStub },
      }),
    });
    await flushPromises();

    expect(ui.mobileBookPage).toBe("detail");
    expect(wrapper.find(".dcp-badge").exists()).toBe(false);
    expect(wrapper.find("input.dcp-title-input").exists()).toBe(true);
    const editor = wrapper.findComponent(NovelEditorStub);
    expect(editor.exists()).toBe(true);
    expect(editor.props("modelValue")).toBe("第一章详情态正文");

    editor.vm.$emit("update:model-value", "第一章详情态修改正文");
    await flushPromises();
    const vm = wrapper.vm as unknown as { flushSave: () => Promise<boolean> };
    expect(await vm.flushSave()).toBe(true);
    expect(apiMock.saveChapter).toHaveBeenCalledWith(
      "bk_1",
      "ch_1",
      "第一章详情态修改正文",
      0,
    );
  });
});
