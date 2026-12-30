// @vitest-environment jsdom
import { nextTick } from "vue";
import { flushPromises, mount } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import SyncPreviewModal from "@/components/SyncPreviewModal.vue";
import { useDialogStore } from "@/stores/dialog";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import type {
  PendingSyncAction,
  PendingSyncItemDetail,
  PendingSyncItemKind,
  PendingSyncItemSummary,
  PendingSyncSummary,
} from "@/types/models";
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
    computeLineDiffResult: (before: string, after: string) => {
      const result = actual.computeLineDiffResult(before, after);
      return diffState.degraded ? { ...result, degraded: true } : result;
    },
  };
});

function makeItem(
  relPath: string,
  title: string,
  overrides: { action?: PendingSyncAction; kind?: PendingSyncItemKind } = {},
): PendingSyncItemSummary {
  return {
    relPath,
    action: overrides.action ?? "modify",
    kind: overrides.kind ?? "chapter",
    bookId: "bk_1",
    bookTitle: "测试作品",
    title,
    subtitle: "正文",
    addedLines: 2,
    deletedLines: 1,
    summaryText: null,
    remoteSizeBytes: 300,
    localSizeBytes: 240,
    contentCached: true,
    isBinary: false,
  };
}

function makeSummary(items: PendingSyncItemSummary[]): PendingSyncSummary {
  return {
    planId: "plan_1",
    createdAt: "2026-12-28T00:00:00Z",
    remoteRev: 9,
    lightweightMode: false,
    degradedReason: null,
    totalRemoteBytes: 1024,
    addCount: items.filter((i) => i.action === "add").length,
    modifyCount: items.filter((i) => i.action === "modify").length,
    deleteCount: items.filter((i) => i.action === "delete").length,
    mergeCount: 0,
    conflictCount: items.filter((i) => i.action === "conflict").length,
    localUploadCount: 1,
    localDeleteRemoteCount: 0,
    items,
  };
}

function triggerBackdropClick(maskEl: HTMLElement) {
  maskEl.dispatchEvent(createPointerEvent("pointerdown", { button: 0, pointerType: "mouse" }));
  maskEl.dispatchEvent(createPointerEvent("pointerup", { button: 0, pointerType: "mouse" }));
  maskEl.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
}

describe("SyncPreviewModal", () => {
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

  function mountPreviewModal(summary?: PendingSyncSummary) {
    const pinia = createTestPinia();
    const sync = useSyncStore();
    const ws = useWorkspaceStore();
    const dialog = useDialogStore();

    sync.pendingPlan =
      summary ??
      makeSummary([
        makeItem("books/bk_1/chapters/ch_1.txt", "第一章", { action: "modify", kind: "chapter" }),
        makeItem("books/bk_1/entities/ent_1.json", "角色甲", { action: "add", kind: "entity" }),
        makeItem("books/bk_1/notes/note_1.json", "灵感笔记", { action: "delete", kind: "note" }),
      ]);

    const pauseSpy = vi.spyOn(sync, "pauseAutoSync");
    const resumeSpy = vi.spyOn(sync, "resumeAutoSync");

    const wrapper = mount(SyncPreviewModal, {
      global: createComponentGlobal(pinia),
      attachTo: document.body,
    });
    mountedWrappers.push(wrapper);
    return { wrapper, sync, ws, dialog, pauseSpy, resumeSpy };
  }

  it("pauses auto-sync on mount, resumes on unmount, and supports category tab click & keyboard navigation", async () => {
    const { wrapper, pauseSpy, resumeSpy } = mountPreviewModal();
    await nextTick();

    expect(pauseSpy).toHaveBeenCalledTimes(1);

    const tabs = wrapper.findAll('[role="tab"]');
    // Tabs: 全部(3), 章节(1), 设定(1), 笔记(1)
    expect(tabs.map((t) => t.find(".tab-label").text())).toEqual(["全部", "章节", "设定", "笔记"]);
    expect(wrapper.find(".summary-pills").text()).toContain("新增 1");
    expect(wrapper.find(".summary-pills").text()).toContain("修改 1");
    expect(wrapper.find(".summary-pills").text()).toContain("删除 1");

    // ArrowRight moves to 章节
    (tabs[0].element as HTMLElement).focus();
    await tabs[0].trigger("keydown", { key: "ArrowRight" });
    expect(tabs[1].attributes("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(tabs[1].element);
    expect(wrapper.findAll(".change-row")).toHaveLength(1);
    expect(wrapper.find(".summary-pills").text()).toContain("修改 1");
    expect(wrapper.find(".summary-pills").text()).not.toContain("新增 1");

    // End moves to 笔记
    await tabs[1].trigger("keydown", { key: "End" });
    expect(tabs[3].attributes("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(tabs[3].element);
    expect(wrapper.find(".summary-pills").text()).toContain("删除 1");

    // ArrowLeft moves to 设定
    await tabs[3].trigger("keydown", { key: "ArrowLeft" });
    expect(tabs[2].attributes("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(tabs[2].element);
    expect(wrapper.find(".summary-pills").text()).toContain("新增 1");

    // Home returns to 全部
    await tabs[2].trigger("keydown", { key: "Home" });
    expect(tabs[0].attributes("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(tabs[0].element);
    expect(wrapper.findAll(".change-row")).toHaveLength(3);

    // Wrap-around: ArrowLeft on first tab jumps to last tab
    await tabs[0].trigger("keydown", { key: "ArrowLeft" });
    expect(tabs[3].attributes("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(tabs[3].element);

    // Wrap-around: ArrowRight on last tab jumps to first tab
    await tabs[3].trigger("keydown", { key: "ArrowRight" });
    expect(tabs[0].attributes("aria-selected")).toBe("true");
    expect(document.activeElement).toBe(tabs[0].element);

    // Click tab directly
    await tabs[1].trigger("click");
    expect(tabs[1].attributes("aria-selected")).toBe("true");

    wrapper.unmount();
    mountedWrappers.pop();
    expect(resumeSpy).toHaveBeenCalledTimes(1);
  });

  it("opens detail view, expands folded lines, toggles full text, handles retry and degraded banner, and returns to list on Escape/tryCloseTopDialog", async () => {
    const localLines = Array.from({ length: 10 }, (_, idx) => `第${idx + 1}行原内容`);
    const remoteLines = [...localLines];
    remoteLines[0] = "第1行改动内容";
    const detailPayload: PendingSyncItemDetail = {
      relPath: "books/bk_1/chapters/ch_1.txt",
      action: "modify",
      kind: "chapter",
      bookTitle: "测试作品",
      title: "第一章",
      isBinary: false,
      localContent: localLines.join("\n"),
      remoteContent: remoteLines.join("\n"),
      note: null,
    };

    diffState.degraded = true;
    const { wrapper, sync, dialog } = mountPreviewModal();
    const confirmSpy = vi.spyOn(dialog, "confirm");
    const loadSpy = vi
      .spyOn(sync, "loadPendingItemDetail")
      .mockRejectedValueOnce(new Error("网络超时"))
      .mockResolvedValueOnce(detailPayload);

    // Enter detail view and hit error
    await wrapper.find(".change-row").trigger("click");
    await flushPromises();
    expect(wrapper.find(".detail-state.error").text()).toContain("网络超时");

    // Retry recovers detail and displays semantic diff legend labels (M10)
    await wrapper.find(".detail-state.error button").trigger("click");
    await flushPromises();
    expect(loadSpy).toHaveBeenCalledTimes(2);
    expect(wrapper.find(".diff-degraded-banner").exists()).toBe(true);
    expect(wrapper.find(".diff-legend").text()).toContain("本地当前");
    expect(wrapper.find(".diff-legend").text()).toContain("云端待写入");

    // Fold button exists and expands unchanged lines
    const foldBtn = wrapper.find(".diff-fold");
    expect(foldBtn.exists()).toBe(true);
    await foldBtn.trigger("click");
    expect(wrapper.find(".diff-fold").exists()).toBe(false);
    expect(wrapper.find(".diff-viewer").text()).toContain("第10行原内容");

    // Toggle to full text view
    const fullTextBtn = wrapper.findAll(".toggle-chip").find((b) => b.text().includes("查看全文"));
    await fullTextBtn!.trigger("click");
    expect(wrapper.find(".fulltext-viewer").text()).toContain("第1行改动内容");
    expect(wrapper.find(".diff-degraded-banner").exists()).toBe(false);

    // Escape returns to list without triggering cancel confirmation
    dispatchWindowKeydown("Escape");
    await nextTick();
    expect(wrapper.find(".change-list").exists()).toBe(true);
    expect(confirmSpy).not.toHaveBeenCalled();

    // Re-open detail and test tryCloseTopDialog
    loadSpy.mockResolvedValueOnce(detailPayload);
    await wrapper.find(".change-row").trigger("click");
    await flushPromises();
    expect(wrapper.find(".detail-toolbar").exists()).toBe(true);
    expect(tryCloseTopDialog()).toBe(true);
    await nextTick();
    expect(wrapper.find(".change-list").exists()).toBe(true);
    expect(confirmSpy).not.toHaveBeenCalled();

    // detailSeq guard: switching/backing out discards stale detail response and late rejection
    const d1 = createDeferred<PendingSyncItemDetail>();
    const d2 = createDeferred<PendingSyncItemDetail>();
    loadSpy.mockReturnValueOnce(d1.promise).mockReturnValueOnce(d2.promise);

    await wrapper.findAll(".change-row")[0].trigger("click");
    await nextTick();
    expect(tryCloseTopDialog()).toBe(true); // back to list while d1 pending
    await nextTick();
    await wrapper.findAll(".change-row")[1].trigger("click");
    d2.resolve({
      ...detailPayload,
      relPath: "books/bk_1/entities/ent_1.json",
      kind: "entity",
      title: "角色甲",
      remoteContent: "最新实体内容",
    });
    await flushPromises();
    d1.resolve({ ...detailPayload, remoteContent: "过期章节内容" });
    await flushPromises();
    expect(wrapper.find(".diff-viewer").text()).toContain("最新实体内容");
    expect(wrapper.find(".diff-viewer").text()).not.toContain("过期章节内容");

    const d3 = createDeferred<PendingSyncItemDetail>();
    loadSpy.mockReturnValueOnce(d3.promise);
    expect(tryCloseTopDialog()).toBe(true);
    await nextTick();
    await wrapper.findAll(".change-row")[0].trigger("click");
    await nextTick();
    expect(tryCloseTopDialog()).toBe(true);
    await nextTick();
    d3.reject(new Error("过期详情报错"));
    await flushPromises();
    expect(wrapper.find(".change-list").exists()).toBe(true);
    expect(wrapper.find(".detail-state.error").exists()).toBe(false);
  });

  it("locks controls during apply and releases lock with AppStateNotice on flush failure or commit error", async () => {
    const { wrapper, sync, ws, dialog } = mountPreviewModal();
    const confirmSpy = vi.spyOn(dialog, "confirm");
    const commitDeferred = createDeferred<Awaited<ReturnType<typeof sync.commitPendingPlan>>>();
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(true);
    const commitSpy = vi.spyOn(sync, "commitPendingPlan").mockReturnValueOnce(commitDeferred.promise);

    const applyBtn = wrapper.findAll(".preview-foot-bar button").find((b) => b.text().includes("确认应用"));
    const cancelBtn = wrapper.findAll(".preview-foot-bar button").find((b) => b.text().trim() === "取消");
    const exportBtn = wrapper.findAll(".preview-foot-bar button").find((b) => b.text().includes("另存云端变更"));
    await applyBtn!.trigger("click");
    await nextTick();
    await nextTick();

    // Controls are locked while actionBusy
    expect((cancelBtn!.element as HTMLButtonElement).disabled).toBe(true);
    expect((exportBtn!.element as HTMLButtonElement).disabled).toBe(true);
    expect((wrapper.find(".pk-wf-close-btn").element as HTMLButtonElement).disabled).toBe(true);
    expect((wrapper.find(".change-row").element as HTMLButtonElement).disabled).toBe(true);
    expect(applyBtn!.text()).toContain("处理中");

    // Escape / backdrop / tryCloseTopDialog are blocked while actionBusy
    dispatchWindowKeydown("Escape");
    triggerBackdropClick(wrapper.find(".pk-wf-mask").element as HTMLElement);
    expect(tryCloseTopDialog()).toBe(true);
    await nextTick();
    expect(confirmSpy).not.toHaveBeenCalled();

    // Reject commit -> renders AppStateNotice and releases lock
    commitDeferred.reject(new Error("提交同步失败"));
    await flushPromises();
    expect(wrapper.find(".action-error-wrap").text()).toContain("提交同步失败");
    expect((cancelBtn!.element as HTMLButtonElement).disabled).toBe(false);
    expect((exportBtn!.element as HTMLButtonElement).disabled).toBe(false);
    expect((wrapper.find(".pk-wf-close-btn").element as HTMLButtonElement).disabled).toBe(false);

    // flushPendingSaves returning false also displays error, skips second commit, and releases lock
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(false);
    await applyBtn!.trigger("click");
    await flushPromises();
    expect(commitSpy).toHaveBeenCalledTimes(1);
    expect(wrapper.find(".action-error-wrap").text()).toContain("未保存成功");
    expect((cancelBtn!.element as HTMLButtonElement).disabled).toBe(false);

    // Detail view toggle chips are disabled while actionBusy
    const detailPayload: PendingSyncItemDetail = {
      relPath: "books/bk_1/chapters/ch_1.txt",
      action: "modify",
      kind: "chapter",
      bookTitle: "测试作品",
      title: "第一章",
      isBinary: false,
      localContent: "第一行旧稿",
      remoteContent: "第一行新稿",
      note: null,
    };
    const loadSpy = vi.spyOn(sync, "loadPendingItemDetail").mockResolvedValueOnce(detailPayload);
    await wrapper.find(".change-row").trigger("click");
    await flushPromises();
    const toggleChips = wrapper.findAll(".toggle-chip");
    expect(toggleChips).toHaveLength(2);
    const chipCommitDeferred = createDeferred<Awaited<ReturnType<typeof sync.commitPendingPlan>>>();
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(true);
    commitSpy.mockReturnValueOnce(chipCommitDeferred.promise);
    await applyBtn!.trigger("click");
    await nextTick();
    await nextTick();
    for (const chip of toggleChips) {
      expect((chip.element as HTMLButtonElement).disabled).toBe(true);
    }
    chipCommitDeferred.reject(new Error("详情态提交失败"));
    await flushPromises();
    for (const chip of toggleChips) {
      expect((chip.element as HTMLButtonElement).disabled).toBe(false);
    }

    // Detail error retry button is disabled while actionBusy
    expect(tryCloseTopDialog()).toBe(true);
    await nextTick();
    loadSpy.mockRejectedValueOnce(new Error("加载详情失败"));
    await wrapper.find(".change-row").trigger("click");
    await flushPromises();
    const retryBtn = wrapper.find(".detail-state.error button");
    expect(retryBtn.exists()).toBe(true);
    const retryCommitDeferred = createDeferred<Awaited<ReturnType<typeof sync.commitPendingPlan>>>();
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(true);
    commitSpy.mockReturnValueOnce(retryCommitDeferred.promise);
    await applyBtn!.trigger("click");
    await nextTick();
    await nextTick();
    expect((retryBtn.element as HTMLButtonElement).disabled).toBe(true);
    retryCommitDeferred.reject(new Error("重试态提交失败"));
    await flushPromises();
    expect((retryBtn.element as HTMLButtonElement).disabled).toBe(false);
  });

  it("handles cancel and export-zip confirmation, skip on decline, success toast, list-view Escape/back, and backend error recovery", async () => {
    const { wrapper, sync, ws, dialog } = mountPreviewModal();
    const cancelSpy = vi.spyOn(sync, "cancelPendingPlan");
    const exportSpy = vi.spyOn(sync, "exportPendingPlanZip");
    const toastSpy = vi.spyOn(ws, "showToast");

    const cancelBtn = wrapper.findAll(".preview-foot-bar button").find((b) => b.text().trim() === "取消");
    const exportBtn = wrapper.findAll(".preview-foot-bar button").find((b) => b.text().includes("另存云端变更"));

    const confirmSpy = vi.spyOn(dialog, "confirm");

    // List view Escape / tryCloseTopDialog triggers handleCancel confirmation
    confirmSpy.mockResolvedValueOnce(false);
    dispatchWindowKeydown("Escape");
    await flushPromises();
    expect(confirmSpy).toHaveBeenCalledWith(expect.objectContaining({ title: expect.stringContaining("取消本次同步") }));
    expect(cancelSpy).not.toHaveBeenCalled();

    confirmSpy.mockResolvedValueOnce(false);
    expect(tryCloseTopDialog()).toBe(true);
    await flushPromises();
    expect(confirmSpy).toHaveBeenCalledTimes(2);
    expect(cancelSpy).not.toHaveBeenCalled();

    // Decline cancel confirmation
    confirmSpy.mockResolvedValueOnce(false);
    await cancelBtn!.trigger("click");
    await flushPromises();
    expect(cancelSpy).not.toHaveBeenCalled();

    // Decline export confirmation
    confirmSpy.mockResolvedValueOnce(false);
    await exportBtn!.trigger("click");
    await flushPromises();
    expect(exportSpy).not.toHaveBeenCalled();

    // Confirm export but backend fails -> error shown and lock released
    confirmSpy.mockResolvedValueOnce(true);
    exportSpy.mockRejectedValueOnce(new Error("写入压缩包失败"));
    await exportBtn!.trigger("click");
    await flushPromises();
    expect(exportSpy).toHaveBeenCalledTimes(1);
    expect(wrapper.find(".action-error-wrap").text()).toContain("写入压缩包失败");
    expect((exportBtn!.element as HTMLButtonElement).disabled).toBe(false);

    // Confirm export succeeds -> shows toast and releases lock
    const mockConfig = {
      enabled: true,
      provider: "webdav" as const,
      endpoint: "https://dav.example.com/dav",
      username: "tester",
      remoteBasePath: "Paperkite",
      autoSync: false,
      syncOnTyping: false,
      confirmBeforePull: true,
      debounceSecs: 15,
      minIntervalSecs: 60,
      hasPassword: true,
      device: {
        schemaVersion: 1,
        deviceId: "dev_1",
        deviceName: "TestHost",
        platform: "windows" as const,
      },
      lastSyncedAt: null,
      lastRev: 9,
    };
    confirmSpy.mockResolvedValueOnce(true);
    exportSpy.mockResolvedValueOnce({
      saved: true,
      cancelled: false,
      savedPath: "D:/Exports/changes.zip",
      suggestedFilename: "changes.zip",
      itemCount: 3,
      config: mockConfig,
    });
    await exportBtn!.trigger("click");
    await flushPromises();
    expect(toastSpy).toHaveBeenCalledWith(expect.stringContaining("已另存云端变更包（3 项）"));
    expect((exportBtn!.element as HTMLButtonElement).disabled).toBe(false);

    // Confirm cancel fails -> error shown and lock released
    confirmSpy.mockResolvedValueOnce(true);
    cancelSpy.mockRejectedValueOnce(new Error("取消同步接口失败"));
    await cancelBtn!.trigger("click");
    await flushPromises();
    expect(wrapper.find(".action-error-wrap").text()).toContain("取消同步接口失败");
    expect((cancelBtn!.element as HTMLButtonElement).disabled).toBe(false);

    // Confirm cancel succeeds
    confirmSpy.mockResolvedValueOnce(true);
    cancelSpy.mockResolvedValueOnce(mockConfig);
    await cancelBtn!.trigger("click");
    await flushPromises();
    expect(cancelSpy).toHaveBeenCalledWith(true);
  });
});
