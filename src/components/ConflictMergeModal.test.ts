// @vitest-environment jsdom
import { nextTick } from "vue";
import { flushPromises, mount } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import ConflictMergeModal from "@/components/ConflictMergeModal.vue";
import UnifiedLineDiffViewer from "@/components/common/UnifiedLineDiffViewer.vue";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useOperationLockStore } from "@/stores/operationLock";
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
    computeLineDiffResult: (oldText: string, newText: string) => {
      const result = actual.computeLineDiffResult(oldText, newText);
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
    itemTitle: "第一章",
    conflictFileName: "ch_1.conflict.txt",
    createdAt: "2026-12-28T12:00:00Z",
    currentContent: "公共行\n本地段落",
    conflictContent: "公共行\n云端段落",
    currentWordCount: 7,
    conflictWordCount: 7,
    targetMissing: false,
    readError: null,
    localError: null,
    remoteError: null,
    canAdoptLocal: true,
    canAdoptRemote: true,
    ...overrides,
  };
}

function triggerBackdropClick(maskEl: HTMLElement) {
  maskEl.dispatchEvent(createPointerEvent("pointerdown", { button: 0, pointerType: "mouse" }));
  maskEl.dispatchEvent(createPointerEvent("pointerup", { button: 0, pointerType: "mouse" }));
  maskEl.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
}

function makeBookSnapshot(id = "bk_1") {
  return {
    schemaVersion: 1,
    id,
    title: "测试作品",
    author: "",
    summary: "",
    status: "ongoing" as const,
    createdAt: "2026-12-28T00:00:00Z",
    updatedAt: "2026-12-28T00:00:00Z",
    volumes: [],
    chapters: [],
    bookOutlines: [],
    entityTagOrder: [],
    noteTagOrder: [],
    extensions: {},
  };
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

  function mountMergeModal(
    options: {
      conflicts?: ConflictItem[];
      focusChapterId?: string | null;
      loadConflictsImpl?: (sync: ReturnType<typeof useSyncStore>) => Promise<ConflictItem[]>;
      initialEmpty?: boolean;
    } = {},
  ) {
    const pinia = createTestPinia();
    const sync = useSyncStore();
    const ws = useWorkspaceStore();
    const dialog = useDialogStore();
    const launcher = useModalLauncherStore();
    const operationLock = useOperationLockStore();

    const targetConflicts = options.conflicts ?? [makeConflict()];
    sync.conflicts = options.initialEmpty ? [] : [...targetConflicts];

    const pauseSpy = vi.spyOn(sync, "pauseAutoSync");
    const resumeSpy = vi.spyOn(sync, "resumeAutoSync");
    const refreshSpy = vi.spyOn(sync, "refreshStatusAndConflicts").mockResolvedValue();
    const loadConflictsSpy = vi.spyOn(sync, "loadConflicts").mockImplementation(async () => {
      if (options.loadConflictsImpl) {
        return options.loadConflictsImpl(sync);
      }
      sync.conflicts = [...targetConflicts];
      return sync.conflicts;
    });

    const wrapper = mount(ConflictMergeModal, {
      props: {
        focusChapterId: options.focusChapterId ?? null,
      },
      global: createComponentGlobal(pinia),
      attachTo: document.body,
    });
    mountedWrappers.push(wrapper);

    return {
      wrapper,
      sync,
      ws,
      dialog,
      launcher,
      operationLock,
      pauseSpy,
      resumeSpy,
      refreshSpy,
      loadConflictsSpy,
    };
  }

  it("pauses auto-sync, loads conflicts on demand, preselects focusChapterId, and retries after load error", async () => {
    const c1 = makeConflict({ id: "cf_1", chapterId: "ch_1", chapterTitle: "第一章", itemTitle: "第一章" });
    const c2 = makeConflict({ id: "cf_2", chapterId: "ch_2", chapterTitle: "第二章", itemTitle: "第二章" });

    let shouldFail = true;
    const { wrapper, pauseSpy, refreshSpy, loadConflictsSpy } = mountMergeModal({
      conflicts: [c1, c2],
      focusChapterId: "ch_2",
      initialEmpty: true,
      loadConflictsImpl: async (sync) => {
        if (shouldFail) {
          throw new Error("读取磁盘冲突失败");
        }
        sync.conflicts = [c1, c2];
        return sync.conflicts;
      },
    });
    await flushPromises();

    expect(pauseSpy).toHaveBeenCalledTimes(1);
    expect(loadConflictsSpy).toHaveBeenCalledTimes(1);
    expect(refreshSpy).not.toHaveBeenCalled();

    // Error state with retry button
    expect(wrapper.text()).toContain("读取冲突列表失败");
    const retryBtn = wrapper.findAll("button").find((b) => b.text().includes("重新加载"));
    expect(retryBtn).toBeDefined();

    // Retry succeeds and preselects focusChapterId
    shouldFail = false;
    await retryBtn!.trigger("click");
    await flushPromises();

    expect(loadConflictsSpy).toHaveBeenCalledTimes(2);
    const items = wrapper.findAll(".conflict-item");
    expect(items).toHaveLength(2);
    expect(items[1].classes()).toContain("active");
  });

  it("renders unified line diff with folding/expansion and degraded banner (D1)", async () => {
    const localLong = [
      "未变1",
      "未变2",
      "未变3",
      "未变4",
      "未变5",
      "本地旧句子",
      "未变7",
      "未变8",
    ].join("\n");
    const remoteLong = [
      "未变1",
      "未变2",
      "未变3",
      "未变4",
      "未变5",
      "云端新句子",
      "未变7",
      "未变8",
    ].join("\n");
    diffState.degraded = true;

    const { wrapper } = mountMergeModal({
      conflicts: [makeConflict({ currentContent: localLong, conflictContent: remoteLong })],
    });
    await flushPromises();

    const diffViewer = wrapper.findComponent(UnifiedLineDiffViewer);
    expect(diffViewer.exists()).toBe(true);
    expect(diffViewer.props("foldUnchanged")).toBe(true);
    expect(wrapper.find(".diff-degraded-banner").exists()).toBe(true);

    // Folded unchanged block exists before clicking
    const foldBtn = wrapper.find(".diff-fold");
    expect(foldBtn.exists()).toBe(true);
    expect(wrapper.text()).not.toContain("未变1");

    // Clicking fold expands hidden lines
    await foldBtn.trigger("click");
    await nextTick();
    expect(wrapper.text()).toContain("未变1");
    expect(wrapper.text()).toContain("本地旧句子");
    expect(wrapper.text()).toContain("云端新句子");
  });

  it("formats entity, note, and profile.json into readable Chinese text without raw JSON keys", async () => {
    const entityConflict = makeConflict({
      id: "cf_entity",
      kind: "entity",
      targetPath: "books/bk_1/entities/ent_1.json",
      chapterId: null,
      chapterTitle: null,
      itemTitle: "角色甲",
      currentContent: JSON.stringify({
        schemaVersion: 1,
        name: "角色甲",
        icon: "user",
        aliases: ["甲哥"],
        highlightEnabled: true,
        colorToken: "character",
        summaryFields: [{ label: "阵营", value: "青云" }],
        detailMarkdown: "旧版设定详情",
        tags: ["主角"],
        extensions: {},
      }),
      conflictContent: JSON.stringify({
        schemaVersion: 1,
        name: "角色甲",
        icon: "user",
        aliases: ["甲哥", "小甲"],
        highlightEnabled: true,
        colorToken: "character",
        summaryFields: [{ label: "阵营", value: "赤霞" }],
        detailMarkdown: "新版设定详情",
        tags: ["主角", "核心"],
        extensions: {},
      }),
    });

    const noteConflict = makeConflict({
      id: "cf_note",
      kind: "note",
      targetPath: "books/bk_1/notes/note_1.json",
      chapterId: null,
      chapterTitle: null,
      itemTitle: "灵感草稿",
      currentContent: JSON.stringify({
        schemaVersion: 1,
        title: "灵感草稿",
        tags: ["伏笔"],
        content: "本地笔记内容",
        extensions: {},
      }),
      conflictContent: JSON.stringify({
        schemaVersion: 1,
        title: "灵感草稿",
        tags: ["伏笔", "主线"],
        content: "云端笔记内容",
        extensions: {},
      }),
    });

    const profileConflict = makeConflict({
      id: "cf_profile",
      kind: "other",
      targetPath: "profile.json",
      bookId: null,
      bookTitle: null,
      chapterId: null,
      chapterTitle: null,
      itemTitle: "作者资料",
      currentContent: JSON.stringify({
        schemaVersion: 1,
        nickname: "作者甲",
        avatarPath: null,
        bio: "旧版个人简介",
        extensions: {},
      }),
      conflictContent: JSON.stringify({
        schemaVersion: 1,
        nickname: "作者乙",
        avatarPath: "avatar.png",
        bio: "新版个人简介",
        extensions: {},
      }),
    });

    const { wrapper } = mountMergeModal({
      conflicts: [entityConflict, noteConflict, profileConflict],
    });
    await flushPromises();

    // 1. Entity (expand folded header lines to verify full readable Chinese output)
    const entityFold = wrapper.find(".diff-fold");
    if (entityFold.exists()) {
      await entityFold.trigger("click");
      await nextTick();
    }
    expect(wrapper.find(".diff-container").text()).toContain("名称：角色甲");
    expect(wrapper.find(".diff-container").text()).toContain("旧版设定详情");
    expect(wrapper.find(".diff-container").text()).toContain("新版设定详情");
    expect(wrapper.find(".diff-container").text()).not.toContain('"schemaVersion"');
    expect(wrapper.find(".diff-container").text()).not.toContain('"detailMarkdown"');
    expect(wrapper.find(".diff-container").text()).not.toContain("{");

    // 2. Note
    await wrapper.findAll(".conflict-item")[1].trigger("click");
    await nextTick();
    const noteFold = wrapper.find(".diff-fold");
    if (noteFold.exists()) {
      await noteFold.trigger("click");
      await nextTick();
    }
    expect(wrapper.find(".diff-container").text()).toContain("标题：灵感草稿");
    expect(wrapper.find(".diff-container").text()).toContain("【笔记正文】");
    expect(wrapper.find(".diff-container").text()).toContain("本地笔记内容");
    expect(wrapper.find(".diff-container").text()).toContain("云端笔记内容");
    expect(wrapper.find(".diff-container").text()).not.toContain('"schemaVersion"');
    expect(wrapper.find(".diff-container").text()).not.toContain('"content"');
    expect(wrapper.find(".diff-container").text()).not.toContain("{");

    // 3. Profile
    await wrapper.findAll(".conflict-item")[2].trigger("click");
    await nextTick();
    expect(wrapper.findAll(".conflict-item")[2].text()).toContain("作者资料");
    expect(wrapper.find(".diff-container").text()).toContain("笔名：作者甲");
    expect(wrapper.find(".diff-container").text()).toContain("笔名：作者乙");
    expect(wrapper.find(".diff-container").text()).toContain("【个人签名】");
    expect(wrapper.find(".diff-container").text()).not.toContain('"schemaVersion"');
    expect(wrapper.find(".diff-container").text()).not.toContain('"nickname"');
    expect(wrapper.find(".diff-container").text()).not.toContain("{");
  });

  it("supports fulltext side-by-side mode and mobile segmented switcher (F1)", async () => {
    const { wrapper } = mountMergeModal({
      conflicts: [
        makeConflict({
          currentContent: "本地全文第一行\n本地全文第二行",
          conflictContent: "云端全文第一行\n云端全文第二行",
        }),
      ],
    });
    await flushPromises();

    // Switch to fulltext mode
    const fulltextTab = wrapper.findAll(".mode-tab").find((b) => b.text().includes("查看全文"));
    expect(fulltextTab).toBeDefined();
    await fulltextTab!.trigger("click");
    await nextTick();

    const panes = wrapper.findAll(".fulltext-pane");
    expect(panes).toHaveLength(2);
    expect(panes[0].text()).toContain("本地全文第一行");
    expect(panes[1].text()).toContain("云端全文第一行");

    // Default mobile side is local -> remote pane is mobile-hidden
    expect(panes[0].classes()).not.toContain("mobile-hidden");
    expect(panes[1].classes()).toContain("mobile-hidden");

    // Switch mobile segment to remote
    const switchBtns = wrapper.findAll(".side-switch-btn");
    expect(switchBtns).toHaveLength(2);
    await switchBtns[1].trigger("click");
    await nextTick();
    expect(panes[0].classes()).toContain("mobile-hidden");
    expect(panes[1].classes()).not.toContain("mobile-hidden");

    // Switch mobile segment back to local
    await switchBtns[0].trigger("click");
    await nextTick();
    expect(panes[0].classes()).not.toContain("mobile-hidden");
    expect(panes[1].classes()).toContain("mobile-hidden");
  });

  it("hides abnormal cleanup on healthy conflicts, flushes before adopting, refreshes stores by kind, and toasts after auto-close", async () => {
    const conflicts: ConflictItem[] = [
      makeConflict({
        id: "cf_ch",
        kind: "chapter",
        targetPath: "books/bk_1/chapters/ch_1.txt",
        bookId: "bk_1",
        chapterId: "ch_1",
        itemTitle: "第一章",
      }),
      makeConflict({
        id: "cf_out",
        kind: "outline",
        targetPath: "books/bk_1/outlines/chap_ch_1.md",
        bookId: "bk_1",
        chapterId: null,
        itemTitle: "第一章大纲",
      }),
      makeConflict({
        id: "cf_note",
        kind: "note",
        targetPath: "books/bk_1/notes/note_1.json",
        bookId: "bk_1",
        chapterId: null,
        itemTitle: "笔记甲",
        currentContent: JSON.stringify({ title: "笔记甲", tags: [], content: "本地" }),
        conflictContent: JSON.stringify({ title: "笔记甲", tags: [], content: "云端" }),
      }),
      makeConflict({
        id: "cf_ent",
        kind: "entity",
        targetPath: "books/bk_1/entities/ent_1.json",
        bookId: "bk_1",
        chapterId: null,
        itemTitle: "角色甲",
        currentContent: JSON.stringify({ name: "角色甲", detailMarkdown: "本地" }),
        conflictContent: JSON.stringify({ name: "角色甲", detailMarkdown: "云端" }),
      }),
      makeConflict({
        id: "cf_prof",
        kind: "other",
        targetPath: "profile.json",
        bookId: null,
        bookTitle: null,
        chapterId: null,
        itemTitle: "作者资料",
        currentContent: JSON.stringify({ nickname: "作者甲", bio: "本地" }),
        conflictContent: JSON.stringify({ nickname: "作者乙", bio: "云端" }),
      }),
    ];

    const { wrapper, sync, ws, launcher, resumeSpy } = mountMergeModal({ conflicts });
    await flushPromises();

    // Healthy conflict only renders local & remote buttons, NO abnormal cleanup button
    expect(wrapper.find(".danger-outline-btn").exists()).toBe(false);
    expect(wrapper.find(".local-btn").text()).toContain("采用本地版本");
    expect(wrapper.find(".remote-btn").text()).toContain("采用云端版本");

    ws.currentBook = makeBookSnapshot("bk_1");
    ws.currentChapterId = "ch_1";

    const flushSpy = vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(false);
    const setErrorSpy = vi.spyOn(ws, "setError");
    const toastSpy = vi.spyOn(ws, "showToast");
    const applyChapterSpy = vi.spyOn(ws, "applyRestoredChapterContent").mockImplementation(() => {});
    const notifyChapterSpy = vi.spyOn(launcher, "notifyChapterRestored");
    const refreshTreeSpy = vi.spyOn(ws, "refreshCurrentBookTree").mockResolvedValue();
    const syncOutlineSpy = vi.spyOn(ws, "syncChapterOutlineFromTab").mockImplementation(() => {});
    const notifyOutlineSpy = vi.spyOn(launcher, "notifyOutlineRestored");
    const refreshNotesSpy = vi.spyOn(ws, "refreshBookNotes").mockResolvedValue();
    const notifyNoteSpy = vi.spyOn(launcher, "notifyNoteRestored");
    const refreshEntitiesSpy = vi.spyOn(ws, "refreshEntities").mockResolvedValue();
    const notifyEntitySpy = vi.spyOn(launcher, "notifyEntityRestored");
    const refreshProfileSpy = vi.spyOn(ws, "refreshAuthorProfile").mockResolvedValue();
    const resolveSpy = vi.spyOn(sync, "resolveConflict").mockImplementation(async (id: string) => {
      sync.conflicts = sync.conflicts.filter((c) => c.id !== id);
    });
    const triggerClearedSpy = vi
      .spyOn(sync, "triggerSyncAfterConflictsCleared")
      .mockReturnValue("auto_triggered");

    // Flush failure blocks resolution and reports error
    await wrapper.find(".local-btn").trigger("click");
    await flushPromises();
    expect(resolveSpy).not.toHaveBeenCalled();
    expect(setErrorSpy).toHaveBeenCalledWith("当前存在未保存成功的修改，请先重试保存后再裁决冲突");

    // Now flush succeeds
    flushSpy.mockResolvedValue(true);

    // 1. chapter -> choose remote (M9: reloadAfterSync via sync.ts is single source; modal emits cross-tab notify only)
    await wrapper.find(".remote-btn").trigger("click");
    await flushPromises();
    expect(resolveSpy).toHaveBeenNthCalledWith(1, "cf_ch", "remote");
    expect(applyChapterSpy).not.toHaveBeenCalled();
    expect(notifyChapterSpy).toHaveBeenCalledWith("ch_1");
    expect(refreshTreeSpy).not.toHaveBeenCalled();
    expect(wrapper.emitted("close")).toBeUndefined();

    // 2. outline -> choose remote
    await wrapper.find(".remote-btn").trigger("click");
    await flushPromises();
    expect(resolveSpy).toHaveBeenNthCalledWith(2, "cf_out", "remote");
    expect(syncOutlineSpy).not.toHaveBeenCalled();
    expect(notifyOutlineSpy).toHaveBeenCalledWith("chap_ch_1");

    // 3. note -> choose local (M9: local primary untouched; only refresh book tree badges, do NOT reset open note form)
    await wrapper.find(".local-btn").trigger("click");
    await flushPromises();
    expect(resolveSpy).toHaveBeenNthCalledWith(3, "cf_note", "local");
    expect(refreshTreeSpy).toHaveBeenCalledTimes(1);
    expect(refreshNotesSpy).not.toHaveBeenCalled();
    expect(notifyNoteSpy).not.toHaveBeenCalled();

    // 4. entity -> choose local (M9: does NOT reset open entity form)
    await wrapper.find(".local-btn").trigger("click");
    await flushPromises();
    expect(resolveSpy).toHaveBeenNthCalledWith(4, "cf_ent", "local");
    expect(refreshTreeSpy).toHaveBeenCalledTimes(2);
    expect(refreshEntitiesSpy).not.toHaveBeenCalled();
    expect(notifyEntitySpy).not.toHaveBeenCalled();
    expect(wrapper.emitted("close")).toBeUndefined();

    // 5. profile (last conflict) -> emits close; profile refresh is handled by reloadAfterSync, not duplicated in modal
    await wrapper.find(".remote-btn").trigger("click");
    await flushPromises();
    expect(resolveSpy).toHaveBeenNthCalledWith(5, "cf_prof", "remote");
    expect(refreshProfileSpy).not.toHaveBeenCalled();
    expect(wrapper.emitted("close")).toHaveLength(1);

    // Unmount triggers resumeAutoSync({ skipSchedule: true }) BEFORE triggerSyncAfterConflictsCleared() and toasts auto_triggered
    wrapper.unmount();
    mountedWrappers.pop();
    expect(resumeSpy).toHaveBeenCalledTimes(1);
    expect(resumeSpy).toHaveBeenCalledWith({ skipSchedule: true });
    expect(triggerClearedSpy).toHaveBeenCalledTimes(1);
    expect(resumeSpy.mock.invocationCallOrder[0]).toBeLessThan(
      triggerClearedSpy.mock.invocationCallOrder[0],
    );
    expect(toastSpy).toHaveBeenCalledWith("全部冲突已解决，正在后台自动同步…");
  });

  it("toasts manual_ready when unmounting after resolving all conflicts in manual mode", async () => {
    const { wrapper, sync, ws, resumeSpy } = mountMergeModal({
      conflicts: [makeConflict({ id: "cf_only" })],
    });
    await flushPromises();

    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);
    const toastSpy = vi.spyOn(ws, "showToast");
    vi.spyOn(sync, "resolveConflict").mockImplementation(async (id: string) => {
      sync.conflicts = sync.conflicts.filter((c) => c.id !== id);
    });
    const triggerClearedSpy = vi
      .spyOn(sync, "triggerSyncAfterConflictsCleared")
      .mockReturnValue("manual_ready");

    await wrapper.find(".local-btn").trigger("click");
    await flushPromises();
    expect(wrapper.emitted("close")).toHaveLength(1);

    wrapper.unmount();
    mountedWrappers.pop();
    expect(resumeSpy).toHaveBeenCalledTimes(1);
    expect(triggerClearedSpy).toHaveBeenCalledTimes(1);
    expect(toastSpy).toHaveBeenCalledWith("全部冲突已解决，已恢复同步（点击同步即可上传）");
  });

  it("handles targetMissing, single-side corruption, dual-side corruption cleanup, and sync/operationLock locks", async () => {
    const missingItem = makeConflict({
      id: "cf_miss",
      targetMissing: true,
      canAdoptLocal: false,
      canAdoptRemote: true,
    });
    const { wrapper, sync, dialog, operationLock } = mountMergeModal({
      conflicts: [missingItem],
    });
    await flushPromises();

    const localBtn = () => wrapper.find(".local-btn");
    const remoteBtn = () => wrapper.find(".remote-btn");
    const cleanupBtn = () => wrapper.find(".danger-outline-btn");

    // 1. targetMissing with healthy remote (H4): local disabled, remote enabled, cleanup HIDDEN (must adopt remote)
    expect(wrapper.find(".abnormal-banner").exists()).toBe(true);
    expect((localBtn().element as HTMLButtonElement).disabled).toBe(true);
    expect((remoteBtn().element as HTMLButtonElement).disabled).toBe(false);
    expect(cleanupBtn().exists()).toBe(false);

    // 2. Local corrupted only: local disabled, remote enabled
    sync.conflicts = [
      makeConflict({
        id: "cf_local_bad",
        targetMissing: false,
        localError: "本地 JSON 损坏",
        remoteError: null,
        canAdoptLocal: false,
        canAdoptRemote: true,
      }),
    ];
    await nextTick();
    expect(wrapper.find(".abnormal-banner").text()).toContain("本地 JSON 损坏");
    expect((localBtn().element as HTMLButtonElement).disabled).toBe(true);
    expect((remoteBtn().element as HTMLButtonElement).disabled).toBe(false);
    expect(cleanupBtn().exists()).toBe(false);

    // 3. Remote corrupted only: remote disabled, local enabled
    sync.conflicts = [
      makeConflict({
        id: "cf_remote_bad",
        targetMissing: false,
        localError: null,
        remoteError: "云端副本损坏",
        canAdoptLocal: true,
        canAdoptRemote: false,
      }),
    ];
    await nextTick();
    expect(wrapper.find(".abnormal-banner").text()).toContain("云端副本损坏");
    expect((localBtn().element as HTMLButtonElement).disabled).toBe(false);
    expect((remoteBtn().element as HTMLButtonElement).disabled).toBe(true);
    expect(cleanupBtn().exists()).toBe(false);

    // 4. Both sides corrupted: both disabled, cleanup shown and requires dialog.confirm
    sync.conflicts = [
      makeConflict({
        id: "cf_both_bad",
        targetMissing: false,
        localError: "本地损坏",
        remoteError: "云端损坏",
        canAdoptLocal: false,
        canAdoptRemote: false,
      }),
    ];
    await nextTick();
    expect((localBtn().element as HTMLButtonElement).disabled).toBe(true);
    expect((remoteBtn().element as HTMLButtonElement).disabled).toBe(true);
    expect(cleanupBtn().exists()).toBe(true);

    // sync.syncing locks everything and displays busy banner
    sync.syncing = true;
    await nextTick();
    expect(wrapper.find(".sync-busy-banner").exists()).toBe(true);
    expect((cleanupBtn().element as HTMLButtonElement).disabled).toBe(true);
    sync.syncing = false;
    await nextTick();
    expect(wrapper.find(".sync-busy-banner").exists()).toBe(false);

    // operationLock.isLocked also disables all buttons AND locks modal close (M11)
    const lockToken = operationLock.beginLock({ title: "后台操作中" });
    await nextTick();
    expect((cleanupBtn().element as HTMLButtonElement).disabled).toBe(true);
    expect((wrapper.find(".mode-tab").element as HTMLButtonElement).disabled).toBe(true);
    expect((wrapper.find(".pk-wf-close-btn").element as HTMLButtonElement).disabled).toBe(true);
    dispatchWindowKeydown("Escape");
    triggerBackdropClick(wrapper.find(".pk-wf-mask").element as HTMLElement);
    expect(tryCloseTopDialog()).toBe(true);
    expect(wrapper.emitted("close")).toBeUndefined();
    operationLock.endLock(lockToken);
    await nextTick();
    expect((cleanupBtn().element as HTMLButtonElement).disabled).toBe(false);
    expect((wrapper.find(".pk-wf-close-btn").element as HTMLButtonElement).disabled).toBe(false);

    // Confirm cancelled -> discardConflict is not called
    const confirmSpy = vi.spyOn(dialog, "confirm").mockResolvedValueOnce(false);
    const discardSpy = vi.spyOn(sync, "discardConflict").mockImplementation(async (id: string) => {
      sync.conflicts = sync.conflicts.filter((c) => c.id !== id);
    });
    await cleanupBtn().trigger("click");
    await flushPromises();
    expect(confirmSpy).toHaveBeenCalledTimes(1);
    expect(discardSpy).not.toHaveBeenCalled();

    // Confirm accepted -> discards conflict and closes modal
    confirmSpy.mockResolvedValueOnce(true);
    await cleanupBtn().trigger("click");
    await flushPromises();
    expect(discardSpy).toHaveBeenCalledWith("cf_both_bad");
    expect(sync.conflicts).toHaveLength(0);
    expect(wrapper.emitted("close")).toHaveLength(1);
  });

  it("locks close, Escape, backdrop, and action buttons while resolving an async write", async () => {
    const { wrapper, sync, ws } = mountMergeModal({
      conflicts: [makeConflict({ id: "cf_lock" })],
    });
    await flushPromises();

    const localBtn = () => wrapper.find(".local-btn");
    const remoteBtn = () => wrapper.find(".remote-btn");
    const resolveDef = createDeferred<void>();
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(true);
    vi.spyOn(sync, "resolveConflict").mockReturnValueOnce(resolveDef.promise);
    const setErrorSpy = vi.spyOn(ws, "setError");
    const closeBtn = wrapper.find(".pk-wf-close-btn");

    await localBtn().trigger("click");
    await nextTick();
    await nextTick();

    expect((closeBtn.element as HTMLButtonElement).disabled).toBe(true);
    expect((localBtn().element as HTMLButtonElement).disabled).toBe(true);
    expect((remoteBtn().element as HTMLButtonElement).disabled).toBe(true);
    dispatchWindowKeydown("Escape");
    triggerBackdropClick(wrapper.find(".pk-wf-mask").element as HTMLElement);
    expect(tryCloseTopDialog()).toBe(true);
    await closeBtn.trigger("click");
    await nextTick();
    expect(wrapper.emitted("close")).toBeUndefined();

    resolveDef.reject(new Error("写入失败"));
    await flushPromises();
    expect(setErrorSpy).toHaveBeenCalledWith(
      expect.objectContaining({ message: expect.stringContaining("写入失败") }),
    );
    expect((closeBtn.element as HTMLButtonElement).disabled).toBe(false);
    expect((localBtn().element as HTMLButtonElement).disabled).toBe(false);
  });

  it("does not trigger post-clear auto-sync when closing with remaining conflicts, and shows accurate abnormal/toast copy", async () => {
    const c1 = makeConflict({
      id: "cf_miss_remote_ok",
      targetMissing: true,
      canAdoptLocal: false,
      canAdoptRemote: true,
      currentContent: "",
      conflictContent: "云端恢复内容",
    });
    const c2 = makeConflict({
      id: "cf_both_err",
      targetMissing: false,
      localError: "本地编码错误",
      remoteError: "云端编码错误",
      canAdoptLocal: false,
      canAdoptRemote: false,
      currentContent: "",
      conflictContent: "",
    });
    const { wrapper, sync, ws, resumeSpy } = mountMergeModal({ conflicts: [c1, c2] });
    await flushPromises();

    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);
    const toastSpy = vi.spyOn(ws, "showToast");
    vi.spyOn(sync, "resolveConflict").mockImplementation(async (id: string) => {
      sync.conflicts = sync.conflicts.filter((c) => c.id !== id);
    });
    const triggerClearedSpy = vi.spyOn(sync, "triggerSyncAfterConflictsCleared");

    // L1: targetMissing adopting remote MUST NOT claim local version was snapshotted
    await wrapper.find(".remote-btn").trigger("click");
    await flushPromises();
    expect(toastSpy).toHaveBeenCalledWith("已采用云端版本");
    expect(wrapper.emitted("close")).toBeUndefined();

    // L2: Remaining conflict has both localError and remoteError -> verify toolbar-summary & F1 pane symmetry
    expect(wrapper.find(".toolbar-summary .local").text()).toContain("本地：异常");
    expect(wrapper.find(".toolbar-summary .remote").text()).toContain("云端：异常");

    const fulltextTab = wrapper.findAll(".mode-tab").find((b) => b.text().includes("查看全文"));
    await fulltextTab!.trigger("click");
    await nextTick();
    const panes = wrapper.findAll(".fulltext-pane");
    expect(panes[0].find(".pane-meta").text()).toContain("文件异常");
    expect(panes[0].find(".fulltext-empty").text()).toContain("本地文件读取异常");
    expect(panes[1].find(".pane-meta").text()).toContain("副本异常");
    expect(panes[1].find(".fulltext-empty").text()).toContain("云端副本读取异常");

    // Close modal with 1 conflict still unresolved -> unmount resumes auto-sync normally and does NOT triggerSyncAfterConflictsCleared
    wrapper.unmount();
    mountedWrappers.pop();
    expect(resumeSpy).toHaveBeenCalledWith({ skipSchedule: false });
    expect(triggerClearedSpy).not.toHaveBeenCalled();
  });

  it("holds operationLock during handleChoose and handleAbnormalCleanup, disables empty-state close when locked, and warns on newer local schema", async () => {
    const schemaConflict = makeConflict({
      id: "cf_schema_newer",
      targetMissing: false,
      localError: "本地 schemaVersion 高于当前应用支持版本",
      remoteError: null,
      canAdoptLocal: false,
      canAdoptRemote: false,
    });
    const { wrapper, sync, ws, dialog, operationLock } = mountMergeModal({
      conflicts: [schemaConflict],
    });
    await flushPromises();

    // 1. Newer local schema warning + abnormal cleanup button visible
    expect(wrapper.find(".abnormal-banner").text()).toContain("为防止降级覆写更高版本本地文件");
    expect(wrapper.find(".danger-outline-btn").exists()).toBe(true);
    expect(wrapper.find(".danger-outline-btn").text()).toContain("清理异常冲突副本");
    expect((wrapper.find(".local-btn").element as HTMLButtonElement).disabled).toBe(true);
    expect((wrapper.find(".remote-btn").element as HTMLButtonElement).disabled).toBe(true);

    // 2. handleAbnormalCleanup holds operationLock while running and releases on completion
    const discardDef = createDeferred<void>();
    vi.spyOn(dialog, "confirm").mockResolvedValueOnce(true);
    vi.spyOn(sync, "discardConflict").mockImplementationOnce(() => discardDef.promise);
    await wrapper.find(".danger-outline-btn").trigger("click");
    await flushPromises();
    expect(operationLock.isLocked).toBe(true);
    sync.conflicts = [];
    discardDef.resolve();
    await flushPromises();
    expect(operationLock.isLocked).toBe(false);

    // 3. Empty-state fallback close button respects operationLock (fresh mount with no conflicts)
    const emptyModal = mountMergeModal({ conflicts: [] });
    await flushPromises();
    const emptyCloseBtn = emptyModal.wrapper.find(".empty-all button");
    expect(emptyCloseBtn.exists()).toBe(true);
    expect(emptyCloseBtn.text()).toBe("关闭");
    const token = emptyModal.operationLock.beginLock({ title: "锁测试" });
    await nextTick();
    expect((emptyCloseBtn.element as HTMLButtonElement).disabled).toBe(true);
    await emptyCloseBtn.trigger("click");
    expect(emptyModal.wrapper.emitted("close")).toBeUndefined();
    emptyModal.operationLock.endLock(token);
    await nextTick();
    expect((emptyCloseBtn.element as HTMLButtonElement).disabled).toBe(false);
    await emptyCloseBtn.trigger("click");
    expect(emptyModal.wrapper.emitted("close")).toHaveLength(1);

    // 4. handleChoose holds operationLock while running and releases on completion
    const chooseModal = mountMergeModal({
      conflicts: [makeConflict({ id: "cf_choose_lock" })],
    });
    await flushPromises();
    const resolveDef = createDeferred<void>();
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(true);
    vi.spyOn(sync, "resolveConflict").mockImplementationOnce(() => resolveDef.promise);
    await chooseModal.wrapper.find(".local-btn").trigger("click");
    await nextTick();
    await nextTick();
    expect(chooseModal.operationLock.isLocked).toBe(true);
    resolveDef.resolve();
    await flushPromises();
    expect(chooseModal.operationLock.isLocked).toBe(false);
  });
});
