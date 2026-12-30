// @vitest-environment jsdom
import { nextTick } from "vue";
import { flushPromises, mount } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import SnapshotModal from "@/components/SnapshotModal.vue";
import { useDialogStore } from "@/stores/dialog";
import { useSyncStore } from "@/stores/sync";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { SnapshotMeta, SnapshotModalRequest, SnapshotRecord } from "@/types/models";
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

const apiMocks = vi.hoisted(() => ({
  listSnapshots: vi.fn(),
  readSnapshot: vi.fn(),
  createManualSnapshot: vi.fn(),
  deleteSnapshot: vi.fn(),
  restoreSnapshot: vi.fn(),
  writeClientLog: vi.fn(),
}));

const diffState = vi.hoisted(() => ({
  degraded: false,
}));

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => true,
  api: apiMocks,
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

function makeMeta(overrides: Partial<SnapshotMeta> = {}): SnapshotMeta {
  return {
    id: "snap_1",
    bookId: "bk_1",
    chapterId: "ch_1",
    targetKind: "chapter",
    targetId: "ch_1",
    createdAt: "2026-12-28T10:00:00Z",
    wordCount: 120,
    reason: "auto",
    excerpt: "测试章节摘要",
    ...overrides,
  };
}

function makeRecord(overrides: Partial<SnapshotRecord> = {}): SnapshotRecord {
  const meta = makeMeta(overrides);
  return {
    ...meta,
    schemaVersion: 1,
    content: "第一行旧稿\n第二行相同",
    ...overrides,
  };
}

function makeRequest(overrides: Partial<SnapshotModalRequest> = {}): SnapshotModalRequest {
  return {
    targetKind: "chapter",
    bookId: "bk_1",
    targetId: "ch_1",
    title: "第一章",
    currentContent: "第一行新稿\n第二行相同",
    ...overrides,
  };
}

function triggerBackdropClick(maskEl: HTMLElement) {
  maskEl.dispatchEvent(createPointerEvent("pointerdown", { button: 0, pointerType: "mouse" }));
  maskEl.dispatchEvent(createPointerEvent("pointerup", { button: 0, pointerType: "mouse" }));
  maskEl.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true }));
}

describe("SnapshotModal", () => {
  const mountedWrappers: Array<{ unmount: () => void }> = [];

  beforeEach(() => {
    vi.clearAllMocks();
    apiMocks.listSnapshots.mockReset().mockResolvedValue([]);
    apiMocks.readSnapshot.mockReset();
    apiMocks.createManualSnapshot.mockReset().mockResolvedValue(undefined);
    apiMocks.deleteSnapshot.mockReset().mockResolvedValue(undefined);
    apiMocks.restoreSnapshot.mockReset();
    apiMocks.writeClientLog.mockReset().mockResolvedValue(undefined);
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

  function mountModal(options: { request?: SnapshotModalRequest; mobile?: boolean } = {}) {
    const pinia = createTestPinia();
    const ui = useUiStore();
    const ws = useWorkspaceStore();
    const dialog = useDialogStore();
    const sync = useSyncStore();
    ui.isMobileViewport = options.mobile ?? false;

    const wrapper = mount(SnapshotModal, {
      props: {
        request: options.request ?? makeRequest(),
      },
      global: createComponentGlobal(pinia),
      attachTo: document.body,
    });
    mountedWrappers.push(wrapper);
    return { wrapper, ui, ws, dialog, sync };
  }

  it("loads list on desktop, auto-selects first snapshot, switches filters and view modes, and shows degraded banner", async () => {
    const autoSnap = makeMeta({ id: "snap_auto", reason: "auto", excerpt: "自动备份内容" });
    const sysSnap = makeMeta({ id: "snap_sys", reason: "before_drop", excerpt: "骤减前旧稿" });
    const manualSnap = makeMeta({ id: "snap_manual", reason: "manual", excerpt: "手动留档内容" });
    apiMocks.listSnapshots.mockResolvedValueOnce([autoSnap, sysSnap, manualSnap]);
    apiMocks.readSnapshot.mockImplementation(async (_b: string, _t: string, id: string) =>
      id === "snap_manual"
        ? makeRecord({ ...manualSnap, content: "手动正文全文" })
        : id === "snap_sys"
          ? makeRecord({ ...sysSnap, content: "骤减前完整旧稿" })
          : makeRecord({ ...autoSnap, content: "第一行旧稿\n第二行相同" }),
    );
    diffState.degraded = true;

    const { wrapper } = mountModal();
    await flushPromises();

    // Auto-selects first item and renders diff + degraded banner
    expect(apiMocks.readSnapshot).toHaveBeenCalledWith("bk_1", "ch_1", "snap_auto", "chapter");
    expect(wrapper.findAll(".snap-item")[0].classes()).toContain("active");
    expect(wrapper.find(".diff-summary-bar").text()).toContain("+1 行");
    expect(wrapper.find(".diff-summary-bar").text()).toContain("-1 行");
    expect(wrapper.find(".diff-degraded-banner").exists()).toBe(true);
    expect(wrapper.find(".diff-box").exists()).toBe(true);

    // Switch to raw view
    const rawBtn = wrapper.findAll(".seg-btn").find((b) => b.text().includes("快照全文预览"));
    expect(rawBtn).toBeDefined();
    await rawBtn!.trigger("click");
    expect(wrapper.find(".raw-box").text()).toContain("第一行旧稿");
    expect(wrapper.find(".diff-degraded-banner").exists()).toBe(false);

    // Filter to manual -> auto-switches selected snapshot to manual
    const tabs = wrapper.findAll('[role="tab"]');
    expect(tabs).toHaveLength(4);
    await tabs[1].trigger("click");
    await flushPromises();
    expect(wrapper.findAll(".snap-item")).toHaveLength(1);
    expect(wrapper.find(".raw-box").text()).toContain("手动正文全文");

    // Filter to system protection
    await tabs[2].trigger("click");
    await flushPromises();
    expect(wrapper.findAll(".snap-item")).toHaveLength(1);
    expect(wrapper.find(".snap-reason").text()).toContain("骤减前保护");
    expect(wrapper.find(".raw-box").text()).toContain("骤减前完整旧稿");

    // Filter to auto
    await tabs[3].trigger("click");
    await flushPromises();
    expect(wrapper.findAll(".snap-item")).toHaveLength(1);
    expect(wrapper.find(".snap-excerpt").text()).toContain("自动备份内容");

    // Filter back to all
    await tabs[0].trigger("click");
    await flushPromises();
    expect(wrapper.findAll(".snap-item")).toHaveLength(3);
  });

  it("renders entity snapshots as readable Chinese text instead of raw JSON", async () => {
    const entitySnapJson = JSON.stringify({
      name: "角色甲",
      icon: "user",
      aliases: ["甲别名"],
      highlightEnabled: true,
      colorToken: "character",
      summaryFields: [{ label: "身份", value: "初版身份" }],
      detailMarkdown: "旧版设定详情",
      tags: ["核心"],
      extensions: {},
    });
    const currentEntityJson = JSON.stringify({
      name: "角色甲",
      icon: "user",
      aliases: ["甲别名"],
      highlightEnabled: false,
      colorToken: "faction",
      summaryFields: [{ label: "身份", value: "新版身份" }],
      detailMarkdown: "新版设定详情",
      tags: ["核心"],
      extensions: {},
    });
    const snapMeta = makeMeta({
      id: "snap_ent_1",
      targetKind: "entity",
      targetId: "ent_1",
      reason: "auto",
      excerpt: "角色甲 · 别名：甲别名",
    });
    apiMocks.listSnapshots.mockResolvedValueOnce([snapMeta]);
    apiMocks.readSnapshot.mockResolvedValueOnce(
      makeRecord({
        ...snapMeta,
        content: entitySnapJson,
      }),
    );

    const { wrapper } = mountModal({
      request: makeRequest({
        targetKind: "entity",
        targetId: "ent_1",
        title: "角色甲",
        currentContent: currentEntityJson,
      }),
    });
    await flushPromises();

    expect(wrapper.find(".modal-head-title").text()).toContain("设定历史快照 · 角色甲");
    const rawBtn = wrapper.findAll(".seg-btn").find((b) => b.text().includes("快照全文预览"));
    await rawBtn!.trigger("click");
    const rawText = wrapper.find(".raw-box").text();
    expect(rawText).toContain("名称：角色甲");
    expect(rawText).toContain("身份：初版身份");
    expect(rawText).toContain("旧版设定详情");
    expect(rawText).not.toContain("{");
  });

  it("handles empty filter results, keyboard Enter/Space selection, and initial listSnapshots failure", async () => {
    const auto1 = makeMeta({ id: "snap_a1", reason: "auto", excerpt: "自动一" });
    const auto2 = makeMeta({ id: "snap_a2", reason: "auto", excerpt: "自动二" });
    apiMocks.listSnapshots.mockResolvedValueOnce([auto1, auto2]);
    apiMocks.readSnapshot.mockImplementation(async (_b: string, _t: string, id: string) =>
      makeRecord({ id, reason: "auto", content: id === "snap_a2" ? "第二项正文" : "第一项正文" }),
    );

    const { wrapper, ws } = mountModal();
    await flushPromises();
    expect(wrapper.findAll(".snap-item")[0].classes()).toContain("active");

    // Keyboard Enter selects second item
    await wrapper.findAll(".snap-item")[1].trigger("keydown.enter");
    await flushPromises();
    expect(apiMocks.readSnapshot).toHaveBeenLastCalledWith("bk_1", "ch_1", "snap_a2", "chapter");
    expect(wrapper.findAll(".snap-item")[1].classes()).toContain("active");

    // Keyboard Space selects first item
    await wrapper.findAll(".snap-item")[0].trigger("keydown.space");
    await flushPromises();
    expect(apiMocks.readSnapshot).toHaveBeenLastCalledWith("bk_1", "ch_1", "snap_a1", "chapter");
    expect(wrapper.findAll(".snap-item")[0].classes()).toContain("active");

    // Empty manual filter clears right selection and renders empty tips
    const tabs = wrapper.findAll('[role="tab"]');
    await tabs[1].trigger("click");
    await flushPromises();
    expect(wrapper.findAll(".snap-item")).toHaveLength(0);
    expect(wrapper.find(".snap-list .empty-tip").text()).toContain("暂无手动快照记录");
    expect(wrapper.find(".preview-bar").exists()).toBe(false);
    expect(wrapper.find(".snap-preview .empty-tip").text()).toContain("选择左侧快照以查看差异对比与恢复");

    // Initial listSnapshots failure records error
    wrapper.unmount();
    mountedWrappers.pop();
    apiMocks.listSnapshots.mockRejectedValueOnce(new Error("读取列表失败"));
    const failed = mountModal();
    await flushPromises();
    expect(failed.ws.errorMessage).toContain("读取列表失败");
    expect(ws.errorMessage).toBeNull();
  });

  it("handles mobile two-level navigation so Escape and tryCloseTopDialog return to list before closing", async () => {
    const snap = makeMeta({ id: "snap_m1", reason: "manual", excerpt: "移动端快照" });
    apiMocks.listSnapshots.mockResolvedValueOnce([snap]);
    apiMocks.readSnapshot.mockResolvedValueOnce(makeRecord({ ...snap, content: "移动端详情正文" }));

    const { wrapper } = mountModal({ mobile: true });
    await flushPromises();

    // Mobile does not auto-open detail on mount
    expect(wrapper.find(".mobile-detail-layer").exists()).toBe(false);

    // Open detail subpage
    await wrapper.find(".snap-item").trigger("click");
    await flushPromises();
    expect(wrapper.find(".mobile-detail-layer").exists()).toBe(true);

    // First Escape returns to list without closing modal
    dispatchWindowKeydown("Escape");
    await nextTick();
    expect(wrapper.find(".mobile-detail-layer").exists()).toBe(false);
    expect(wrapper.emitted("close")).toBeUndefined();

    // Re-open detail and verify tryCloseTopDialog returns to list first
    await wrapper.find(".snap-item").trigger("click");
    await flushPromises();
    expect(wrapper.find(".mobile-detail-layer").exists()).toBe(true);
    expect(tryCloseTopDialog()).toBe(true);
    await nextTick();
    expect(wrapper.find(".mobile-detail-layer").exists()).toBe(false);
    expect(wrapper.emitted("close")).toBeUndefined();

    // Second Escape from list emits close
    dispatchWindowKeydown("Escape");
    await nextTick();
    expect(wrapper.emitted("close")).toHaveLength(1);
  });

  it("flushes before creating manual snapshot, switches auto filter back to all, selects new manual snapshot, and restores cleanly", async () => {
    const autoSnap = makeMeta({ id: "snap_auto", reason: "auto", excerpt: "自动快照" });
    const manualSnap = makeMeta({ id: "snap_new", reason: "manual", excerpt: "新手动留档" });
    apiMocks.listSnapshots
      .mockResolvedValueOnce([autoSnap])
      .mockResolvedValueOnce([manualSnap, autoSnap])
      .mockResolvedValueOnce([manualSnap, autoSnap]);
    apiMocks.readSnapshot.mockImplementation(async (_b: string, _t: string, id: string) =>
      id === "snap_new"
        ? makeRecord({ ...manualSnap, content: "最新手动内容" })
        : makeRecord({ ...autoSnap, content: "自动内容" }),
    );
    apiMocks.restoreSnapshot.mockResolvedValueOnce("已恢复的正文");

    const onRestored = vi.fn();
    const { wrapper, ws, dialog } = mountModal({ request: makeRequest({ onRestored }) });
    await flushPromises();

    // Switch filter to auto (tabs[3]) before creating manual snapshot
    const tabs = wrapper.findAll('[role="tab"]');
    await tabs[3].trigger("click");
    await flushPromises();
    expect(tabs[3].attributes("aria-selected")).toBe("true");

    const callOrder: string[] = [];
    const flushSpy = vi.spyOn(ws, "flushPendingSaves").mockImplementation(async () => {
      callOrder.push("flush");
      return true;
    });
    apiMocks.createManualSnapshot.mockImplementationOnce(async () => {
      callOrder.push("create");
      return true;
    });

    const manualBtn = wrapper.findAll("button").find((b) => b.text().includes("立即留档"));
    await manualBtn!.trigger("click");
    await flushPromises();

    expect(callOrder).toEqual(["flush", "create"]);
    expect(flushSpy).toHaveBeenCalledTimes(1);
    expect(tabs[0].attributes("aria-selected")).toBe("true");
    expect(wrapper.findAll(".snap-item")[0].classes()).toContain("active");
    expect(apiMocks.readSnapshot).toHaveBeenLastCalledWith("bk_1", "ch_1", "snap_new", "chapter");

    // Confirm restore (must also flush before restoring)
    apiMocks.restoreSnapshot.mockReset().mockImplementationOnce(async () => {
      callOrder.push("restore");
      return "已恢复的正文";
    });
    vi.spyOn(dialog, "confirm").mockResolvedValueOnce(true);
    const restoreBtn = wrapper.findAll("button").find((b) => b.text().includes("恢复此版本"));
    await restoreBtn!.trigger("click");
    await flushPromises();

    expect(callOrder).toEqual(["flush", "create", "flush", "restore"]);
    expect(flushSpy).toHaveBeenCalledTimes(2);
    expect(apiMocks.restoreSnapshot).toHaveBeenCalledWith("bk_1", "ch_1", "snap_new", "chapter");
    expect(onRestored).toHaveBeenCalledWith("已恢复的正文");
    expect(wrapper.emitted("close")).toHaveLength(1);
  });

  it("discards stale readSnapshot responses when switching rapidly", async () => {
    const snap1 = makeMeta({ id: "snap_1", excerpt: "第一条" });
    const snap2 = makeMeta({ id: "snap_2", excerpt: "第二条" });
    const d1 = createDeferred<SnapshotRecord>();
    const d2 = createDeferred<SnapshotRecord>();

    apiMocks.listSnapshots.mockResolvedValueOnce([snap1, snap2]);
    apiMocks.readSnapshot.mockImplementation((_b: string, _t: string, id: string) =>
      id === "snap_1" ? d1.promise : d2.promise,
    );

    const { wrapper, ws } = mountModal();
    await flushPromises();

    // Switch to raw view to inspect selected content directly
    const rawBtn = wrapper.findAll(".seg-btn").find((b) => b.text().includes("快照全文预览"));
    await rawBtn!.trigger("click");

    // Click snap_2 before snap_1 resolves
    const items = wrapper.findAll(".snap-item");
    await items[1].trigger("click");

    // Resolve snap_2 first, then stale snap_1
    d2.resolve(makeRecord({ ...snap2, content: "第二条最新内容" }));
    await flushPromises();
    expect(wrapper.find(".raw-box").text()).toContain("第二条最新内容");

    d1.resolve(makeRecord({ ...snap1, content: "第一条过期内容" }));
    await flushPromises();
    expect(wrapper.find(".raw-box").text()).toContain("第二条最新内容");
    expect(wrapper.find(".raw-box").text()).not.toContain("第一条过期内容");

    // Stale readSnapshot rejection is also dropped by readSeq without error
    const d3 = createDeferred<SnapshotRecord>();
    const d4 = createDeferred<SnapshotRecord>();
    apiMocks.readSnapshot
      .mockReturnValueOnce(d3.promise)
      .mockReturnValueOnce(d4.promise);
    await items[0].trigger("click");
    await items[1].trigger("click");
    d4.resolve(makeRecord({ ...snap2, content: "第二次最新内容" }));
    await flushPromises();
    d3.reject(new Error("过期快照读取报错"));
    await flushPromises();
    expect(ws.errorMessage).toBeNull();
    expect(wrapper.find(".error-tip").exists()).toBe(false);
    expect(wrapper.find(".raw-box").text()).toContain("第二次最新内容");
  });

  it("handles flush failure, action rejections, detail retry recovery, and blocks close while acting", async () => {
    const snap = makeMeta({ id: "snap_1", reason: "manual", excerpt: "可操作快照" });
    const snap2 = makeMeta({ id: "snap_2", reason: "auto", excerpt: "另一条快照" });
    apiMocks.listSnapshots.mockResolvedValue([snap, snap2]);
    apiMocks.readSnapshot
      .mockRejectedValueOnce(new Error("读取快照失败"))
      .mockResolvedValueOnce(makeRecord({ ...snap, content: "重试成功正文" }));

    const { wrapper, ws, dialog } = mountModal();
    await flushPromises();

    // Detail read error displays retry button and recovers on click
    expect(wrapper.find(".error-tip").text()).toContain("读取快照失败");
    await wrapper.find(".retry-btn").trigger("click");
    await flushPromises();
    expect(wrapper.find(".error-tip").exists()).toBe(false);
    expect(wrapper.find(".diff-box").exists()).toBe(true);
    const rawBtn = wrapper.findAll(".seg-btn").find((b) => b.text().includes("快照全文预览"));
    await rawBtn!.trigger("click");
    expect(wrapper.find(".raw-box").text()).toContain("重试成功正文");

    // flushPendingSaves returns false aborts manual snapshot and releases acting
    const flushSpy = vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(false);
    const setErrorSpy = vi.spyOn(ws, "setError");
    const manualBtn = wrapper.findAll("button").find((b) => b.text().includes("立即留档"));
    await manualBtn!.trigger("click");
    await flushPromises();
    expect(flushSpy).toHaveBeenCalledTimes(1);
    expect(apiMocks.createManualSnapshot).not.toHaveBeenCalled();
    expect(setErrorSpy).toHaveBeenCalledWith(expect.stringContaining("中止创建快照"));
    expect((wrapper.vm as unknown as { isBusy: () => boolean }).isBusy()).toBe(false);

    // createManualSnapshot rejection releases acting and records error
    flushSpy.mockResolvedValueOnce(true);
    apiMocks.createManualSnapshot.mockRejectedValueOnce(new Error("磁盘空间不足"));
    await manualBtn!.trigger("click");
    await flushPromises();
    expect(ws.errorMessage).toContain("磁盘空间不足");
    expect((wrapper.vm as unknown as { isBusy: () => boolean }).isBusy()).toBe(false);

    // deleteSnapshot confirm cancelled -> skips API call
    const confirmSpy = vi.spyOn(dialog, "confirm").mockResolvedValueOnce(false);
    const delBtn = wrapper.find(".danger-ghost-btn");
    await delBtn.trigger("click");
    await flushPromises();
    expect(apiMocks.deleteSnapshot).not.toHaveBeenCalled();
    expect((wrapper.vm as unknown as { isBusy: () => boolean }).isBusy()).toBe(false);

    // deleteSnapshot rejection releases acting and records error
    confirmSpy.mockResolvedValueOnce(true);
    apiMocks.deleteSnapshot.mockRejectedValueOnce(new Error("删除失败"));
    await delBtn.trigger("click");
    await flushPromises();
    expect(ws.errorMessage).toContain("删除失败");
    expect((wrapper.vm as unknown as { isBusy: () => boolean }).isBusy()).toBe(false);

    // restore confirm cancelled -> skips API call
    const restoreBtn = wrapper.findAll("button").find((b) => b.text().includes("恢复此版本"));
    confirmSpy.mockResolvedValueOnce(false);
    await restoreBtn!.trigger("click");
    await flushPromises();
    expect(apiMocks.restoreSnapshot).not.toHaveBeenCalled();
    expect((wrapper.vm as unknown as { isBusy: () => boolean }).isBusy()).toBe(false);

    // restore with flushPendingSaves returning false -> aborts restore and releases lock
    confirmSpy.mockResolvedValueOnce(true);
    flushSpy.mockResolvedValueOnce(false);
    await restoreBtn!.trigger("click");
    await flushPromises();
    expect(apiMocks.restoreSnapshot).not.toHaveBeenCalled();
    expect(setErrorSpy).toHaveBeenLastCalledWith(expect.stringContaining("中止恢复快照"));
    expect((wrapper.vm as unknown as { isBusy: () => boolean }).isBusy()).toBe(false);

    // Pending restore sets closeDisabled = true, disables buttons/list switching, and blocks close
    const restoreDeferred = createDeferred<string>();
    confirmSpy.mockResolvedValueOnce(true);
    flushSpy.mockResolvedValueOnce(true);
    apiMocks.restoreSnapshot.mockReturnValueOnce(restoreDeferred.promise);
    apiMocks.readSnapshot.mockClear();

    await restoreBtn!.trigger("click");
    await flushPromises();

    expect((wrapper.vm as unknown as { isBusy: () => boolean }).isBusy()).toBe(true);
    const closeBtn = wrapper.find(".pk-wf-close-btn");
    expect((closeBtn.element as HTMLButtonElement).disabled).toBe(true);
    expect((manualBtn!.element as HTMLButtonElement).disabled).toBe(true);
    expect((restoreBtn!.element as HTMLButtonElement).disabled).toBe(true);
    expect((delBtn.element as HTMLButtonElement).disabled).toBe(true);
    for (const itemDel of wrapper.findAll(".snap-del-btn")) {
      expect((itemDel.element as HTMLButtonElement).disabled).toBe(true);
    }

    // Clicking another snapshot item while acting is ignored
    await wrapper.findAll(".snap-item")[1].trigger("click");
    expect(apiMocks.readSnapshot).not.toHaveBeenCalled();
    expect(wrapper.findAll(".snap-item")[0].classes()).toContain("active");

    dispatchWindowKeydown("Escape");
    triggerBackdropClick(wrapper.find(".pk-wf-mask").element as HTMLElement);
    expect(tryCloseTopDialog()).toBe(true);
    await closeBtn.trigger("click");
    await nextTick();
    expect(wrapper.emitted("close")).toBeUndefined();

    // Reject restore -> releases acting and exposes error
    restoreDeferred.reject(new Error("恢复写入失败"));
    await flushPromises();
    expect(ws.errorMessage).toContain("恢复写入失败");
    expect((wrapper.vm as unknown as { isBusy: () => boolean }).isBusy()).toBe(false);
    expect((closeBtn.element as HTMLButtonElement).disabled).toBe(false);
    expect((manualBtn!.element as HTMLButtonElement).disabled).toBe(false);
    expect((restoreBtn!.element as HTMLButtonElement).disabled).toBe(false);
    expect((delBtn.element as HTMLButtonElement).disabled).toBe(false);
  });

  it("auto-selects and loads next snapshot after deleting selected item on desktop, and ignores read rejection after unmount", async () => {
    const snap1 = makeMeta({ id: "snap_1", reason: "auto", excerpt: "待删快照" });
    const snap2 = makeMeta({ id: "snap_2", reason: "manual", excerpt: "下一条快照" });
    const snap3 = makeMeta({ id: "snap_3", reason: "auto", excerpt: "第三条快照" });
    const d3 = createDeferred<SnapshotRecord>();

    apiMocks.listSnapshots
      .mockResolvedValueOnce([snap1, snap2, snap3])
      .mockResolvedValueOnce([snap2, snap3]);
    apiMocks.readSnapshot.mockImplementation((_b: string, _t: string, id: string) => {
      if (id === "snap_3") return d3.promise;
      return Promise.resolve(
        makeRecord({
          id,
          reason: id === "snap_2" ? "manual" : "auto",
          content: id === "snap_2" ? "第二条自动选中正文" : "第一条待删正文",
        }),
      );
    });

    const { wrapper, ws, dialog } = mountModal();
    await flushPromises();
    expect(wrapper.findAll(".snap-item")[0].classes()).toContain("active");

    const rawBtn = wrapper.findAll(".seg-btn").find((b) => b.text().includes("快照全文预览"));
    await rawBtn!.trigger("click");
    expect(wrapper.find(".raw-box").text()).toContain("第一条待删正文");

    vi.spyOn(dialog, "confirm").mockResolvedValueOnce(true);
    await wrapper.find(".danger-ghost-btn").trigger("click");
    await flushPromises();

    expect(apiMocks.deleteSnapshot).toHaveBeenCalledWith("bk_1", "ch_1", "snap_1", "chapter");
    expect(apiMocks.readSnapshot).toHaveBeenCalledWith("bk_1", "ch_1", "snap_2", "chapter");
    expect(wrapper.findAll(".snap-item")).toHaveLength(2);
    expect(wrapper.findAll(".snap-item")[0].classes()).toContain("active");
    expect(wrapper.find(".raw-box").text()).toContain("第二条自动选中正文");

    // Start in-flight readSnapshot on snap_3, unmount, then reject -> must not pollute ws.errorMessage
    await wrapper.findAll(".snap-item")[1].trigger("click");
    await nextTick();
    wrapper.unmount();
    mountedWrappers.pop();
    d3.reject(new Error("卸载后快照读取失败"));
    await flushPromises();
    expect(ws.errorMessage).toBeNull();
  });

  it("switches filter back to all after creating manual snapshot on mobile viewport", async () => {
    const sysSnap = makeMeta({ id: "snap_sys", reason: "before_drop", excerpt: "系统保护" });
    const manualSnap = makeMeta({ id: "snap_new", reason: "manual", excerpt: "移动端手动留档" });
    apiMocks.listSnapshots
      .mockResolvedValueOnce([sysSnap])
      .mockResolvedValueOnce([manualSnap, sysSnap]);
    apiMocks.createManualSnapshot.mockResolvedValueOnce(true);

    const { wrapper, ws } = mountModal({ mobile: true });
    await flushPromises();
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValueOnce(true);

    const tabs = wrapper.findAll('[role="tab"]');
    await tabs[2].trigger("click");
    await flushPromises();
    expect(tabs[2].attributes("aria-selected")).toBe("true");

    const manualBtn = wrapper.findAll("button").find((b) => b.text().includes("立即留档"));
    await manualBtn!.trigger("click");
    await flushPromises();

    expect(tabs[0].attributes("aria-selected")).toBe("true");
    expect(wrapper.findAll(".snap-item")).toHaveLength(2);
    expect(wrapper.findAll(".snap-item")[0].text()).toContain("移动端手动留档");
  });

  it("pauses auto-sync while restore confirmation is open and resumes after cancel", async () => {
    const snap = makeMeta({ id: "snap_sync_1", reason: "manual", excerpt: "同步暂停测试" });
    apiMocks.listSnapshots.mockResolvedValueOnce([snap]);
    apiMocks.readSnapshot.mockResolvedValueOnce(makeRecord({ ...snap, content: "旧版正文" }));

    const { wrapper, dialog, sync } = mountModal();
    await flushPromises();

    const confirmDeferred = createDeferred<boolean>();
    vi.spyOn(dialog, "confirm").mockReturnValueOnce(confirmDeferred.promise);

    expect(sync.autoSyncPaused).toBe(false);
    const restoreBtn = wrapper.findAll("button").find((b) => b.text().includes("恢复此版本"));
    expect(restoreBtn).toBeDefined();
    await restoreBtn!.trigger("click");
    await nextTick();

    expect(sync.autoSyncPaused).toBe(true);
    expect(apiMocks.restoreSnapshot).not.toHaveBeenCalled();

    confirmDeferred.resolve(false);
    await flushPromises();

    expect(sync.autoSyncPaused).toBe(false);
    expect(apiMocks.restoreSnapshot).not.toHaveBeenCalled();
  });

  it("blocks restore, manual snapshot, and delete when sync.syncing is true", async () => {
    const snap = makeMeta({ id: "snap_sync_block", reason: "manual", excerpt: "同步中拦截测试" });
    apiMocks.listSnapshots.mockResolvedValueOnce([snap]);
    apiMocks.readSnapshot.mockResolvedValueOnce(makeRecord({ ...snap, content: "旧版正文" }));

    const { wrapper, ws, sync } = mountModal();
    await flushPromises();

    sync.syncing = true;
    await nextTick();

    // Manual snapshot blocked
    ws.errorMessage = null;
    const manualBtn = wrapper.findAll("button").find((b) => b.text().includes("立即留档"));
    await manualBtn!.trigger("click");
    await flushPromises();
    expect(apiMocks.createManualSnapshot).not.toHaveBeenCalled();
    expect(ws.errorMessage).toContain("正在执行云端同步");

    // Delete snapshot blocked
    ws.errorMessage = null;
    await wrapper.find(".danger-ghost-btn").trigger("click");
    await flushPromises();
    expect(apiMocks.deleteSnapshot).not.toHaveBeenCalled();
    expect(ws.errorMessage).toContain("正在执行云端同步");

    // Restore snapshot blocked
    ws.errorMessage = null;
    const restoreBtn = wrapper.findAll("button").find((b) => b.text().includes("恢复此版本"));
    await restoreBtn!.trigger("click");
    await flushPromises();
    expect(apiMocks.restoreSnapshot).not.toHaveBeenCalled();
    expect(ws.errorMessage).toContain("正在执行云端同步");
    expect(sync.autoSyncPaused).toBe(false);
  });
});
