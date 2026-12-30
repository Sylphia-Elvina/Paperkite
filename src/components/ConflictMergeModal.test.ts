// @vitest-environment jsdom
import { nextTick } from "vue";
import { flushPromises, mount } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import ConflictMergeModal from "@/components/ConflictMergeModal.vue";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import type { ConflictItem } from "@/types/models";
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

const diffState = vi.hoisted(() => ({
  degraded: false,
}));

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => true,
  api: {
    writeClientLog: vi.fn().mockResolvedValue(undefined),
  },
}));

vi.mock("@/utils/diff", async (importOriginal) => {
  const actual = await importOriginal<typeof import("@/utils/diff")>();
  return {
    ...actual,
    computeSideBySideBlocksResult: (left: string, right: string) => {
      const result = actual.computeSideBySideBlocksResult(left, right);
      return diffState.degraded ? { ...result, degraded: true } : result;
    },
  };
});

function makeConflict(overrides: Partial<ConflictItem> = {}): ConflictItem {
  return {
    id: "cf_1",
    targetPath: "books/bk_1/chapters/ch_1.txt",
    kind: "chapter",
    bookId: "bk_1",
    bookTitle: "测试作品",
    chapterId: "ch_1",
    chapterTitle: "第一章",
    conflictFileName: "ch_1.conflict.txt",
    createdAt: "2026-12-28T12:00:00Z",
    currentContent: "公共行\n主版本段落",
    conflictContent: "公共行\n副本段落",
    currentWordCount: 8,
    conflictWordCount: 7,
    targetMissing: false,
    readError: null,
    ...overrides,
  };
}

function triggerBackdropClick(maskEl: HTMLElement) {
  maskEl.dispatchEvent(createPointerEvent("pointerdown", { button: 0, pointerType: "mouse" }));
  maskEl.dispatchEvent(createPointerEvent("pointerup", { button: 0, pointerType: "mouse" }));
  maskEl.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
}

describe("ConflictMergeModal", () => {
  const mountedWrappers: Array<{ unmount: () => void }> = [];

  beforeEach(() => {
    vi.clearAllMocks();
    diffState.degraded = false;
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
      vi.restoreAllMocks();
      resetDialogEnvironment();
    }
    expect(activeDialogs).toBe(0);
  });

  function mountMergeModal(options: {
    conflicts?: ConflictItem[];
    focusChapterId?: string | null;
  } = {}) {
    const pinia = createTestPinia();
    const sync = useSyncStore();
    const ws = useWorkspaceStore();
    const dialog = useDialogStore();
    const launcher = useModalLauncherStore();

    sync.conflicts = options.conflicts ?? [makeConflict()];
    const pauseSpy = vi.spyOn(sync, "pauseAutoSync");
    const resumeSpy = vi.spyOn(sync, "resumeAutoSync");
    const refreshSpy = vi.spyOn(sync, "refreshStatusAndConflicts").mockResolvedValue();

    const wrapper = mount(ConflictMergeModal, {
      props: {
        focusChapterId: options.focusChapterId ?? null,
      },
      global: createComponentGlobal(pinia),
      attachTo: document.body,
    });
    mountedWrappers.push(wrapper);
    return { wrapper, sync, ws, dialog, launcher, pauseSpy, resumeSpy, refreshSpy };
  }

  it("pauses/resumes auto-sync, preselects focusChapterId, rebuilds draft via pickBlock/adoptAll, and shows degraded banner", async () => {
    const c1 = makeConflict({ id: "cf_1", chapterId: "ch_1", chapterTitle: "第一章" });
    const c2 = makeConflict({
      id: "cf_2",
      chapterId: "ch_2",
      chapterTitle: "第二章",
      currentContent: "开头\n左侧内容",
      conflictContent: "开头\n右侧内容",
    });
    diffState.degraded = true;

    const { wrapper, pauseSpy, resumeSpy, refreshSpy } = mountMergeModal({
      conflicts: [c1, c2],
      focusChapterId: "ch_2",
    });
    await flushPromises();

    expect(pauseSpy).toHaveBeenCalledTimes(1);
    expect(refreshSpy).toHaveBeenCalledTimes(1);
    expect(wrapper.findAll(".conflict-item")[1].classes()).toContain("active");
    expect(wrapper.find(".diff-degraded-banner").exists()).toBe(true);

    // Pick right block -> switch to editor hides DiffDegradedBanner
    const pickButtons = wrapper.findAll(".pick-btn");
    await pickButtons.find((b) => b.text().includes("采用右侧"))!.trigger("click");
    const editorTab = wrapper.findAll(".seg-btn").find((b) => b.text().includes("最终合并结果编辑"));
    await editorTab!.trigger("click");
    expect(wrapper.find(".diff-degraded-banner").exists()).toBe(false);
    expect((wrapper.find(".final-textarea").element as HTMLTextAreaElement).value).toBe("开头\n右侧内容");

    // Back to split view and pick left block explicitly
    await wrapper.findAll(".seg-btn")[0].trigger("click");
    expect(wrapper.find(".diff-degraded-banner").exists()).toBe(true);
    await wrapper.findAll(".pick-btn").find((b) => b.text().includes("采用左侧"))!.trigger("click");
    await editorTab!.trigger("click");
    expect((wrapper.find(".final-textarea").element as HTMLTextAreaElement).value).toBe("开头\n左侧内容");

    // Back to split view and pick both
    await wrapper.findAll(".seg-btn")[0].trigger("click");
    await wrapper.findAll(".pick-btn").find((b) => b.text().includes("两侧保留"))!.trigger("click");
    await editorTab!.trigger("click");
    expect((wrapper.find(".final-textarea").element as HTMLTextAreaElement).value).toBe("开头\n左侧内容\n右侧内容");

    // Adopt all left / right
    await wrapper.findAll(".quick-adopt button")[0].trigger("click");
    expect((wrapper.find(".final-textarea").element as HTMLTextAreaElement).value).toBe("开头\n左侧内容");
    await wrapper.findAll(".quick-adopt button")[1].trigger("click");
    expect((wrapper.find(".final-textarea").element as HTMLTextAreaElement).value).toBe("开头\n右侧内容");

    wrapper.unmount();
    mountedWrappers.pop();
    expect(resumeSpy).toHaveBeenCalledTimes(1);
  });

  it("guards unsaved manual edits on close, Escape, switch item, pickBlock, and adoptAll", async () => {
    const c1 = makeConflict({ id: "cf_1", chapterId: "ch_1", chapterTitle: "第一章" });
    const c2 = makeConflict({
      id: "cf_2",
      chapterId: "ch_2",
      chapterTitle: "第二章",
      currentContent: "第二章公共行\n第二章主版本段落",
      conflictContent: "第二章公共行\n第二章副本段落",
    });
    const { wrapper, dialog } = mountMergeModal({ conflicts: [c1, c2] });
    await flushPromises();

    // Switch to editor and modify manually
    await wrapper.findAll(".seg-btn")[1].trigger("click");
    const textarea = wrapper.find(".final-textarea");
    await textarea.setValue("手动修改后的正文");
    expect(wrapper.findAll(".seg-btn")[1].text()).toContain("*");

    // Close button cancelled -> keeps modal open and preserves text
    const confirmSpy = vi.spyOn(dialog, "confirm").mockResolvedValueOnce(false);
    await wrapper.find(".pk-wf-close-btn").trigger("click");
    await flushPromises();
    expect(confirmSpy).toHaveBeenCalledTimes(1);
    expect(wrapper.emitted("close")).toBeUndefined();
    expect((textarea.element as HTMLTextAreaElement).value).toBe("手动修改后的正文");

    // Escape cancelled -> keeps modal open
    confirmSpy.mockResolvedValueOnce(false);
    dispatchWindowKeydown("Escape");
    await flushPromises();
    expect(confirmSpy).toHaveBeenCalledTimes(2);
    expect(wrapper.emitted("close")).toBeUndefined();

    // Switch conflict item cancelled -> stays on cf_1 with manual edit intact
    confirmSpy.mockResolvedValueOnce(false);
    await wrapper.findAll(".conflict-item")[1].trigger("click");
    await flushPromises();
    expect(confirmSpy).toHaveBeenCalledTimes(3);
    expect(wrapper.findAll(".conflict-item")[0].classes()).toContain("active");
    expect((textarea.element as HTMLTextAreaElement).value).toBe("手动修改后的正文");

    // adoptAll cancelled -> preserves manual edit
    confirmSpy.mockResolvedValueOnce(false);
    await wrapper.findAll(".quick-adopt button")[1].trigger("click");
    await flushPromises();
    expect(confirmSpy).toHaveBeenCalledTimes(4);
    expect((textarea.element as HTMLTextAreaElement).value).toBe("手动修改后的正文");

    // pickBlock cancelled -> preserves manual edit
    await wrapper.findAll(".seg-btn")[0].trigger("click");
    confirmSpy.mockResolvedValueOnce(false);
    await wrapper.findAll(".pick-btn").find((b) => b.text().includes("采用右侧"))!.trigger("click");
    await flushPromises();
    expect(confirmSpy).toHaveBeenCalledTimes(5);
    await wrapper.findAll(".seg-btn")[1].trigger("click");
    expect((wrapper.find(".final-textarea").element as HTMLTextAreaElement).value).toBe("手动修改后的正文");

    // pickBlock confirmed -> overwrites manual edit
    await wrapper.findAll(".seg-btn")[0].trigger("click");
    confirmSpy.mockResolvedValueOnce(true);
    await wrapper.findAll(".pick-btn").find((b) => b.text().includes("采用右侧"))!.trigger("click");
    await flushPromises();
    expect(confirmSpy).toHaveBeenCalledTimes(6);
    await wrapper.findAll(".seg-btn")[1].trigger("click");
    expect((wrapper.find(".final-textarea").element as HTMLTextAreaElement).value).toBe("公共行\n副本段落");

    // Modify manually again and verify adoptAll confirmed -> overwrites manual edit
    await wrapper.find(".final-textarea").setValue("再次手动修改");
    confirmSpy.mockResolvedValueOnce(true);
    await wrapper.findAll(".quick-adopt button")[0].trigger("click");
    await flushPromises();
    expect(confirmSpy).toHaveBeenCalledTimes(7);
    expect((wrapper.find(".final-textarea").element as HTMLTextAreaElement).value).toBe("公共行\n主版本段落");

    // Modify manually again and verify switch item confirmed -> discards edit and switches to cf_2
    await wrapper.find(".final-textarea").setValue("待丢弃手改");
    confirmSpy.mockResolvedValueOnce(true);
    await wrapper.findAll(".conflict-item")[1].trigger("click");
    await flushPromises();
    expect(confirmSpy).toHaveBeenCalledTimes(8);
    expect(wrapper.findAll(".conflict-item")[1].classes()).toContain("active");
    expect((wrapper.find(".final-textarea").element as HTMLTextAreaElement).value).toBe(
      "第二章公共行\n第二章主版本段落",
    );

    // Modify manually again and verify close confirmed -> emits close
    await wrapper.find(".final-textarea").setValue("准备关闭的手改");
    confirmSpy.mockResolvedValueOnce(true);
    await wrapper.find(".pk-wf-close-btn").trigger("click");
    await flushPromises();
    expect(confirmSpy).toHaveBeenCalledTimes(9);
    expect(wrapper.emitted("close")).toHaveLength(1);
  });

  it("refreshes corresponding stores by conflict kind and closes only when no conflicts remain", async () => {
    const conflicts: ConflictItem[] = [
      makeConflict({
        id: "cf_ch",
        kind: "chapter",
        targetPath: "books/bk_1/chapters/ch_1.txt",
        bookId: "bk_1",
        chapterId: "ch_1",
      }),
      makeConflict({
        id: "cf_out",
        kind: "outline",
        targetPath: "books/bk_1/outlines/chap_ch_1.md",
        bookId: "bk_1",
        chapterId: null,
        chapterTitle: "第一章大纲",
      }),
      makeConflict({
        id: "cf_note",
        kind: "note",
        targetPath: "books/bk_1/notes/note_1.json",
        bookId: "bk_1",
        chapterId: null,
        chapterTitle: "笔记甲",
      }),
      makeConflict({
        id: "cf_ent",
        kind: "entity",
        targetPath: "books/bk_1/entities/ent_1.json",
        bookId: "bk_1",
        chapterId: null,
        chapterTitle: "角色甲",
      }),
    ];

    const { wrapper, sync, ws, launcher } = mountMergeModal({ conflicts });
    await flushPromises();

    ws.currentBook = {
      schemaVersion: 1,
      id: "bk_1",
      title: "测试作品",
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
    };
    ws.currentChapterId = "ch_1";

    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);
    const applyChapterSpy = vi.spyOn(ws, "applyRestoredChapterContent").mockImplementation(() => {});
    const refreshTreeSpy = vi.spyOn(ws, "refreshCurrentBookTree").mockResolvedValue();
    const syncOutlineSpy = vi.spyOn(ws, "syncChapterOutlineFromTab").mockImplementation(() => {});
    const refreshNotesSpy = vi.spyOn(ws, "refreshBookNotes").mockResolvedValue();
    const refreshEntitiesSpy = vi.spyOn(ws, "refreshEntities").mockResolvedValue();
    const notifyOutlineSpy = vi.spyOn(launcher, "notifyOutlineRestored");
    const notifyNoteSpy = vi.spyOn(launcher, "notifyNoteRestored");
    const notifyEntitySpy = vi.spyOn(launcher, "notifyEntityRestored");

    const resolveSpy = vi.spyOn(sync, "resolveConflict").mockImplementation(async (id: string) => {
      sync.conflicts = sync.conflicts.filter((c) => c.id !== id);
    });

    const resolveBtn = () => wrapper.find(".foot-actions .primary-btn");

    // 1. chapter
    await resolveBtn().trigger("click");
    await flushPromises();
    expect(resolveSpy).toHaveBeenNthCalledWith(1, "cf_ch", "公共行\n主版本段落");
    expect(applyChapterSpy).toHaveBeenCalledTimes(1);
    expect(refreshTreeSpy).toHaveBeenCalledTimes(1);
    expect(wrapper.emitted("close")).toBeUndefined();

    // 2. outline
    await resolveBtn().trigger("click");
    await flushPromises();
    expect(resolveSpy).toHaveBeenNthCalledWith(2, "cf_out", "公共行\n主版本段落");
    expect(syncOutlineSpy).toHaveBeenCalledWith("ch_1", "公共行\n主版本段落", {
      bookId: "bk_1",
      force: true,
    });
    expect(notifyOutlineSpy).toHaveBeenCalledWith("chap_ch_1");
    expect(wrapper.emitted("close")).toBeUndefined();

    // 3. note
    await resolveBtn().trigger("click");
    await flushPromises();
    expect(resolveSpy).toHaveBeenNthCalledWith(3, "cf_note", "公共行\n主版本段落");
    expect(refreshNotesSpy).toHaveBeenCalledTimes(1);
    expect(notifyNoteSpy).toHaveBeenCalledWith("note_1");
    expect(wrapper.emitted("close")).toBeUndefined();

    // 4. entity (last conflict -> emits close)
    await resolveBtn().trigger("click");
    await flushPromises();
    expect(resolveSpy).toHaveBeenNthCalledWith(4, "cf_ent", "公共行\n主版本段落");
    expect(refreshEntitiesSpy).toHaveBeenCalledTimes(1);
    expect(notifyEntitySpy).toHaveBeenCalledWith("ent_1");
    expect(wrapper.emitted("close")).toHaveLength(1);
  });

  it("handles syncing lock, targetMissing/readError banners, flush failure, and resolve/discard rejections", async () => {
    const missing = makeConflict({ id: "cf_miss", targetMissing: true });
    const { wrapper, sync, ws, dialog } = mountMergeModal({ conflicts: [missing] });
    await flushPromises();

    // targetMissing disables resolve while discard stays enabled
    const discardBtn = wrapper.find(".foot-actions .danger-ghost-btn");
    const resolveBtn = wrapper.find(".foot-actions .primary-btn");
    expect(wrapper.find(".conflict-alert-banner").exists()).toBe(true);
    expect((resolveBtn.element as HTMLButtonElement).disabled).toBe(true);
    expect((discardBtn.element as HTMLButtonElement).disabled).toBe(false);

    // readError also disables resolve while discard stays enabled
    sync.conflicts = [makeConflict({ id: "cf_err", targetMissing: false, readError: "主文件损坏" })];
    await nextTick();
    expect(wrapper.find(".conflict-alert-banner").text()).toContain("主文件损坏");
    expect((resolveBtn.element as HTMLButtonElement).disabled).toBe(true);
    expect((discardBtn.element as HTMLButtonElement).disabled).toBe(false);

    // sync.syncing = true shows sync banner and disables both actions while close/Escape still emit close
    sync.syncing = true;
    await nextTick();
    expect(wrapper.find(".conflict-sync-banner").exists()).toBe(true);
    expect((resolveBtn.element as HTMLButtonElement).disabled).toBe(true);
    expect((discardBtn.element as HTMLButtonElement).disabled).toBe(true);
    const closeBtn = wrapper.find(".pk-wf-close-btn");
    expect((closeBtn.element as HTMLButtonElement).disabled).toBe(false);
    await closeBtn.trigger("click");
    await nextTick();
    expect(wrapper.emitted("close")).toHaveLength(1);
    dispatchWindowKeydown("Escape");
    await nextTick();
    expect(wrapper.emitted("close")).toHaveLength(2);

    // Reset syncing, test discard rejection releases lock and calls ws.setError
    sync.syncing = false;
    await nextTick();
    const setErrorSpy = vi.spyOn(ws, "setError");
    const confirmSpy = vi.spyOn(dialog, "confirm").mockResolvedValueOnce(true);
    const discardSpy = vi.spyOn(sync, "discardConflict").mockRejectedValueOnce(new Error("丢弃失败"));
    await discardBtn.trigger("click");
    await flushPromises();
    expect(setErrorSpy).toHaveBeenCalledTimes(1);
    expect(setErrorSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ message: expect.stringContaining("丢弃失败") }),
    );
    expect((discardBtn.element as HTMLButtonElement).disabled).toBe(false);

    // Normal item: flush failure skips resolveConflict, releases lock & reports exact error
    sync.conflicts = [makeConflict({ id: "cf_ok", targetMissing: false })];
    await nextTick();
    const resolveSpy = vi.spyOn(sync, "resolveConflict");
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(false);
    await resolveBtn.trigger("click");
    await flushPromises();
    expect(resolveSpy).not.toHaveBeenCalled();
    expect(setErrorSpy).toHaveBeenCalledTimes(2);
    expect(setErrorSpy).toHaveBeenLastCalledWith("当前存在未保存成功的修改，请先重试保存后再合并冲突");
    expect((resolveBtn.element as HTMLButtonElement).disabled).toBe(false);

    // Genuine resolving = true locks close/Escape/backdrop/buttons during async write
    const resolveDeferred = createDeferred<void>();
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(true);
    resolveSpy.mockReturnValueOnce(resolveDeferred.promise);
    await resolveBtn.trigger("click");
    await nextTick();
    await nextTick();

    expect((closeBtn.element as HTMLButtonElement).disabled).toBe(true);
    expect((resolveBtn.element as HTMLButtonElement).disabled).toBe(true);
    expect((discardBtn.element as HTMLButtonElement).disabled).toBe(true);
    dispatchWindowKeydown("Escape");
    triggerBackdropClick(wrapper.find(".pk-wf-mask").element as HTMLElement);
    expect(tryCloseTopDialog()).toBe(true);
    await closeBtn.trigger("click");
    await nextTick();
    expect(wrapper.emitted("close")).toHaveLength(2);

    resolveDeferred.reject(new Error("合并写入失败"));
    await flushPromises();
    expect(setErrorSpy).toHaveBeenCalledTimes(3);
    expect(setErrorSpy).toHaveBeenLastCalledWith(
      expect.objectContaining({ message: expect.stringContaining("合并写入失败") }),
    );
    expect((resolveBtn.element as HTMLButtonElement).disabled).toBe(false);
    expect((closeBtn.element as HTMLButtonElement).disabled).toBe(false);

    // targetMissing discard success empties conflicts and emits close
    sync.conflicts = [makeConflict({ id: "cf_miss_ok", targetMissing: true })];
    await nextTick();
    confirmSpy.mockResolvedValueOnce(true);
    discardSpy.mockImplementationOnce(async (id: string) => {
      sync.conflicts = sync.conflicts.filter((c) => c.id !== id);
    });
    await discardBtn.trigger("click");
    await flushPromises();
    expect(sync.conflicts).toHaveLength(0);
    expect(wrapper.emitted("close")).toHaveLength(3);
  });
});
