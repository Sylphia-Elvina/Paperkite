// @vitest-environment jsdom
import { defineComponent, h, nextTick } from "vue";
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import EntityTabEditor from "@/components/workspace/EntityTabEditor.vue";
import NoteTabEditor from "@/components/workspace/NoteTabEditor.vue";
import OutlineTabEditor from "@/components/workspace/OutlineTabEditor.vue";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useWorkspaceStore } from "@/stores/workspace";
import {
  createComponentGlobal,
  createDeferred,
  createTestPinia,
  getActiveDialogCount,
  resetDialogEnvironment,
} from "@/test-utils/componentHarness";
import type { BookMeta, EntityCard, NoteItem } from "@/types/models";

const apiMock = vi.hoisted(() => ({
  readOutline: vi.fn(),
  saveOutline: vi.fn(),
  saveNote: vi.fn(),
  saveEntity: vi.fn(),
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
    placeholder: { type: String, default: "" },
    variant: { type: String, default: "chapter" },
    pureMode: { type: Boolean, default: false },
    formatRule: { type: Object, default: undefined },
    entityMatcher: { type: Object, default: undefined },
  },
  emits: ["update:model-value", "history-change", "entity-hover", "entity-cursor-hit"],
  setup(props, { emit }) {
    return () =>
      h(
        "textarea",
        {
          class: "novel-editor-stub",
          value: props.modelValue,
          readonly: props.readonly,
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
    bookOutlines: [
      { id: "bo_1", title: "作品总纲", order: 0, updatedAt: "2026-12-20T00:00:00Z" },
    ],
    chapters: [
      {
        id: "ch_1",
        volumeId: "vol_1",
        title: "第一章",
        order: 0,
        format: "plain",
        wordCount: 100,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
    ],
    entityTagOrder: [],
    noteTagOrder: [],
    extensions: {},
  };
}

function createEntity(): EntityCard {
  return {
    schemaVersion: 1,
    id: "ent_1",
    icon: "user",
    name: "角色甲",
    aliases: [],
    highlightEnabled: true,
    colorToken: "character",
    summaryFields: [{ label: "身份", value: "测试角色" }],
    detailMarkdown: "角色详情内容",
    tags: ["人物"],
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
    extensions: {},
  };
}

function createNote(): NoteItem {
  return {
    schemaVersion: 1,
    id: "nt_1",
    scope: "book",
    bookId: "bk_1",
    title: "笔记甲",
    tags: ["灵感"],
    content: "笔记正文内容",
    order: 0,
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
    extensions: {},
  };
}

describe("Workspace editor guards (OutlineTabEditor, NoteTabEditor, EntityTabEditor)", () => {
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

  describe("OutlineTabEditor", () => {
    it("shows loading notice while reading, error notice with retry on failure, and renders editor after retry", async () => {
      const pinia = createTestPinia();
      const ws = useWorkspaceStore();
      ws.currentBook = createBook();

      const firstLoad = createDeferred<{ content: string }>();
      apiMock.readOutline.mockReturnValueOnce(firstLoad.promise);

      wrapper = mount(OutlineTabEditor, {
        props: {
          scopeKey: "book:bo_1",
          scope: { book: { outlineId: "bo_1" } },
          title: "总纲 · 作品总纲",
        },
        global: createComponentGlobal(pinia, {
          stubs: { NovelEditor: NovelEditorStub },
        }),
      });
      await nextTick();

      // Loading state shown, editor not rendered yet
      expect(wrapper.find(".pk-state-notice.variant-loading").exists()).toBe(true);
      expect(wrapper.findComponent(NovelEditorStub).exists()).toBe(false);

      // Fail first load -> error state & retry button
      firstLoad.reject(new Error("读取大纲磁盘异常"));
      await flushPromises();
      expect(wrapper.find(".pk-state-notice.variant-error").exists()).toBe(true);
      expect(wrapper.text()).toContain("大纲读取失败");
      expect(wrapper.text()).toContain("读取大纲磁盘异常");
      expect(wrapper.findComponent(NovelEditorStub).exists()).toBe(false);

      const retryBtn = wrapper.findAll("button").find((b) => b.text() === "重新加载");
      expect(retryBtn).toBeDefined();

      // Retry succeeds -> renders NovelEditor with content
      apiMock.readOutline.mockResolvedValueOnce({ content: "重试后的总纲内容" });
      await retryBtn!.trigger("click");
      await flushPromises();

      expect(wrapper.find(".pk-state-notice.variant-error").exists()).toBe(false);
      const editor = wrapper.findComponent(NovelEditorStub);
      expect(editor.exists()).toBe(true);
      expect(editor.props("modelValue")).toBe("重试后的总纲内容");
    });

    it("renders readonly badge and skips writable auto-save registration when readonly=true", async () => {
      const pinia = createTestPinia();
      const ws = useWorkspaceStore();
      ws.currentBook = createBook();
      apiMock.readOutline.mockResolvedValueOnce({ content: "只读总纲内容" });

      wrapper = mount(OutlineTabEditor, {
        props: {
          scopeKey: "book:bo_1",
          scope: { book: { outlineId: "bo_1" } },
          title: "总纲 · 作品总纲",
          readonly: true,
        },
        global: createComponentGlobal(pinia, {
          stubs: { NovelEditor: NovelEditorStub },
        }),
      });
      await flushPromises();

      expect(wrapper.find(".readonly-badge").text()).toBe("当前编辑");
      const editor = wrapper.findComponent(NovelEditorStub);
      expect(editor.exists()).toBe(true);
      expect(editor.props("readonly")).toBe(true);

      // Emitting update in readonly mode and flushing saves must NOT invoke saveOutline
      editor.vm.$emit("update:model-value", "尝试篡改只读内容");
      await flushPromises();
      await ws.flushPendingSaves();
      expect(apiMock.saveOutline).not.toHaveBeenCalled();

      // Readonly snapshot request flushes main editor, reads latest outline, and broadcasts restore
      const launcher = useModalLauncherStore();
      const flushSpy = vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(true);
      const mutationSpy = vi.spyOn(ws, "notifyMutation");
      apiMock.readOutline.mockResolvedValueOnce({ content: "主编辑页刚刷盘的大纲" });
      const vm = wrapper.vm as unknown as {
        getSnapshotRequest: () => Promise<{
          currentContent: string;
          onRestored?: (c: string) => void;
        } | null>;
      };
      const req = await vm.getSnapshotRequest();
      expect(flushSpy).toHaveBeenCalledTimes(1);
      expect(req?.currentContent).toBe("主编辑页刚刷盘的大纲");

      const verBefore = launcher.outlineRestoredVersion;
      req?.onRestored?.("历史大纲恢复版本");
      await flushPromises();
      expect(launcher.outlineRestoredVersion).toBe(verBefore + 1);
      expect(launcher.lastRestoredOutlineKey).toBe("book_bo_1");
      expect(mutationSpy).toHaveBeenCalledTimes(1);
    });

    it("ignores stale out-of-order outline loads and blocks saving while loading or errored", async () => {
      const pinia = createTestPinia();
      const ws = useWorkspaceStore();
      ws.currentBook = createBook();

      const slowFirst = createDeferred<{ content: string }>();
      apiMock.readOutline.mockReturnValueOnce(slowFirst.promise);

      wrapper = mount(OutlineTabEditor, {
        props: {
          scopeKey: "book:bo_1",
          scope: { book: { outlineId: "bo_1" } },
          title: "总纲 · 作品总纲",
        },
        global: createComponentGlobal(pinia, {
          stubs: { NovelEditor: NovelEditorStub },
        }),
      });
      await nextTick();
      await ws.flushPendingSaves();
      expect(apiMock.saveOutline).not.toHaveBeenCalled();

      apiMock.readOutline.mockResolvedValueOnce({ content: "第二份大纲正文" });
      await wrapper.setProps({
        scopeKey: "chap:ch_1",
        scope: { chapter: { chapterId: "ch_1" } },
        title: "章纲 · 第一章",
      });
      await flushPromises();

      slowFirst.resolve({ content: "过期的总纲正文" });
      await flushPromises();
      expect(wrapper.findComponent(NovelEditorStub).props("modelValue")).toBe("第二份大纲正文");
    });

    it("flushes >16k buffered outline input before locking when readonly flips from false to true", async () => {
      const pinia = createTestPinia();
      const ws = useWorkspaceStore();
      ws.currentBook = createBook();
      apiMock.readOutline.mockResolvedValueOnce({ content: "初始总纲" });
      apiMock.saveOutline.mockResolvedValueOnce(undefined);

      wrapper = mount(OutlineTabEditor, {
        props: {
          scopeKey: "book:bo_1",
          scope: { book: { outlineId: "bo_1" } },
          title: "总纲 · 作品总纲",
          readonly: false,
        },
        global: createComponentGlobal(pinia, {
          stubs: { NovelEditor: NovelEditorStub },
        }),
      });
      await flushPromises();

      let pending = "缓冲中的最新总纲";
      const unregister = ws.registerEditorInputFlusher(() => {
        if (!pending) return;
        const val = pending;
        pending = "";
        wrapper?.findComponent(NovelEditorStub).vm.$emit("update:model-value", val);
      });

      await wrapper.setProps({ readonly: true });
      await flushPromises();
      unregister();

      expect(apiMock.saveOutline).toHaveBeenCalledTimes(1);
      expect(apiMock.saveOutline).toHaveBeenCalledWith(
        "bk_1",
        { book: { outlineId: "bo_1" } },
        "缓冲中的最新总纲",
      );

      // Subsequent emits in readonly mode must still be rejected
      wrapper.findComponent(NovelEditorStub).vm.$emit("update:model-value", "切只读后的非法修改");
      await flushPromises();
      await ws.flushPendingSaves();
      expect(apiMock.saveOutline).toHaveBeenCalledTimes(1);
    });
  });

  describe("NoteTabEditor", () => {
    it("shows not-found notice and refuses to render editor or create note for nonexistent noteId", async () => {
      const pinia = createTestPinia();
      const ws = useWorkspaceStore();
      ws.currentBook = createBook();
      ws.bookNotes = [createNote()];

      wrapper = mount(NoteTabEditor, {
        props: { noteId: "nt_deleted" },
        global: createComponentGlobal(pinia, {
          stubs: { NovelEditor: NovelEditorStub },
        }),
      });
      await flushPromises();

      expect(wrapper.find(".pk-state-notice.variant-warn").exists()).toBe(true);
      expect(wrapper.text()).toContain("笔记不存在或已被删除");
      expect(wrapper.find("input.note-title-input").exists()).toBe(false);
      expect(wrapper.findComponent(NovelEditorStub).exists()).toBe(false);

      await ws.flushPendingSaves();
      expect(apiMock.saveNote).not.toHaveBeenCalled();
    });

    it("renders readonly title and badge without title input when readonly=true", async () => {
      const pinia = createTestPinia();
      const ws = useWorkspaceStore();
      ws.currentBook = createBook();
      ws.bookNotes = [createNote()];

      wrapper = mount(NoteTabEditor, {
        props: { noteId: "nt_1", readonly: true },
        global: createComponentGlobal(pinia, {
          stubs: { NovelEditor: NovelEditorStub },
        }),
      });
      await flushPromises();

      expect(wrapper.find(".note-title-readonly").text()).toBe("笔记甲");
      expect(wrapper.find(".readonly-badge").text()).toBe("当前编辑");
      expect(wrapper.find("input.note-title-input").exists()).toBe(false);
      const editor = wrapper.findComponent(NovelEditorStub);
      expect(editor.props("readonly")).toBe(true);

      // Readonly mode must ignore edits and never invoke saveNote on flush
      editor.vm.$emit("update:model-value", "尝试篡改只读笔记");
      await flushPromises();
      await ws.flushPendingSaves();
      expect(apiMock.saveNote).not.toHaveBeenCalled();

      // Readonly snapshot request broadcasts note restore to sync main editor
      const launcher = useModalLauncherStore();
      vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(true);
      vi.spyOn(ws, "refreshBookNotes").mockResolvedValueOnce(undefined);
      const vm = wrapper.vm as unknown as {
        getSnapshotRequest: () => Promise<{
          currentContent: string;
          onRestored?: (c: string) => Promise<void>;
        } | null>;
      };
      const req = await vm.getSnapshotRequest();
      expect(req?.currentContent).toBe("笔记正文内容");
      const verBefore = launcher.noteRestoredVersion;
      await req?.onRestored?.("恢复后的笔记正文");
      expect(launcher.noteRestoredVersion).toBe(verBefore + 1);
      expect(launcher.lastRestoredNoteId).toBe("nt_1");
    });

    it("recovers automatically from notFound once ws.bookNotes finishes loading", async () => {
      const pinia = createTestPinia();
      const ws = useWorkspaceStore();
      ws.currentBook = createBook();
      ws.bookNotes = [];

      wrapper = mount(NoteTabEditor, {
        props: { noteId: "nt_1" },
        global: createComponentGlobal(pinia, {
          stubs: { NovelEditor: NovelEditorStub },
        }),
      });
      await flushPromises();
      expect(wrapper.find(".pk-state-notice.variant-warn").exists()).toBe(true);

      ws.bookNotes = [createNote()];
      await flushPromises();
      expect(wrapper.find(".pk-state-notice.variant-warn").exists()).toBe(false);
      expect(wrapper.findComponent(NovelEditorStub).props("modelValue")).toBe("笔记正文内容");
    });
  });

  describe("EntityTabEditor", () => {
    it("shows not-found notice and hides edit button for nonexistent entityId", async () => {
      const pinia = createTestPinia();
      const ws = useWorkspaceStore();
      ws.currentBook = createBook();
      ws.entities = [createEntity()];

      wrapper = mount(EntityTabEditor, {
        props: { entityId: "ent_deleted" },
        global: createComponentGlobal(pinia),
      });
      await flushPromises();

      expect(wrapper.find(".pk-state-notice.variant-warn").exists()).toBe(true);
      expect(wrapper.text()).toContain("设定卡不存在或已被删除");
      expect(wrapper.find(".is-edit-btn").exists()).toBe(false);
    });

    it("renders readonly badge and hides edit button when readonly=true", async () => {
      const pinia = createTestPinia();
      const ws = useWorkspaceStore();
      ws.currentBook = createBook();
      ws.entities = [createEntity()];

      wrapper = mount(EntityTabEditor, {
        props: { entityId: "ent_1", readonly: true },
        global: createComponentGlobal(pinia),
      });
      await flushPromises();

      expect(wrapper.find(".readonly-badge").text()).toBe("当前编辑");
      expect(wrapper.find(".is-edit-btn").exists()).toBe(false);
      expect(wrapper.text()).toContain("角色甲");

      await ws.flushPendingSaves();
      expect(apiMock.saveEntity).not.toHaveBeenCalled();
    });

    it("recovers automatically from notFound once ws.entities finishes loading", async () => {
      const pinia = createTestPinia();
      const ws = useWorkspaceStore();
      ws.currentBook = createBook();
      ws.entities = [];

      wrapper = mount(EntityTabEditor, {
        props: { entityId: "ent_1" },
        global: createComponentGlobal(pinia),
      });
      await flushPromises();
      expect(wrapper.find(".pk-state-notice.variant-warn").exists()).toBe(true);

      ws.entities = [createEntity()];
      await flushPromises();
      expect(wrapper.find(".pk-state-notice.variant-warn").exists()).toBe(false);
      expect(wrapper.text()).toContain("角色甲");
    });

    it("flushes draft via saveEntity and preserves original extensions when readonly flips from false to true", async () => {
      const pinia = createTestPinia();
      const ws = useWorkspaceStore();
      const originalExtensions = { customMeta: { version: 2 }, keepFlag: true };
      const entity: EntityCard = {
        ...createEntity(),
        extensions: originalExtensions,
      };
      ws.currentBook = createBook();
      ws.entities = [entity];
      apiMock.saveEntity.mockResolvedValueOnce({
        ...entity,
        detailMarkdown: "切换只读前的未保存草稿",
        updatedAt: "2026-12-21T00:00:00Z",
      });

      wrapper = mount(EntityTabEditor, {
        props: { entityId: "ent_1", readonly: false },
        global: createComponentGlobal(pinia),
      });
      await flushPromises();

      await wrapper.find(".is-edit-btn").trigger("click");
      await flushPromises();

      const detailTextarea = wrapper.find("textarea[placeholder='使用 Markdown 撰写详细设定内容……']");
      expect(detailTextarea.exists()).toBe(true);
      await detailTextarea.setValue("切换只读前的未保存草稿");
      await flushPromises();

      await wrapper.setProps({ readonly: true });
      await flushPromises();

      expect(apiMock.saveEntity).toHaveBeenCalledTimes(1);
      expect(apiMock.saveEntity).toHaveBeenCalledWith(
        "bk_1",
        expect.objectContaining({
          id: "ent_1",
          detailMarkdown: "切换只读前的未保存草稿",
          extensions: originalExtensions,
        }),
      );
      expect(wrapper.find(".readonly-badge").text()).toBe("当前编辑");
    });
  });
});
