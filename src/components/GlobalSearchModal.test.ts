// @vitest-environment jsdom
import { nextTick } from "vue";
import { flushPromises, mount, type VueWrapper } from "@vue/test-utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import GlobalSearchModal from "@/components/GlobalSearchModal.vue";
import AppWorkflowShell from "@/components/common/AppWorkflowShell.vue";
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
import type { WorkspaceSearchMatch } from "@/types/models";

const apiMock = vi.hoisted(() => ({
  searchWorkspace: vi.fn(),
  writeClientLog: vi.fn().mockResolvedValue(undefined),
}));

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => true,
  api: apiMock,
}));

function createMatch(partial: Partial<WorkspaceSearchMatch>): WorkspaceSearchMatch {
  return {
    bookId: "b1",
    bookTitle: "测试作品甲",
    scope: "chapters",
    targetId: "c1",
    title: "第一章",
    subtitle: null,
    line: 2,
    matchCount: 2,
    snippet: "角色甲在第一章出场",
    ...partial,
  };
}

describe("GlobalSearchModal", () => {
  let wrapper: VueWrapper | null = null;

  beforeEach(() => {
    apiMock.searchWorkspace.mockReset();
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

  function mountModal() {
    const pinia = createTestPinia();
    const ws = useWorkspaceStore();
    vi.spyOn(ws, "flushPendingSaves").mockResolvedValue(true);
    wrapper = mount(GlobalSearchModal, {
      global: createComponentGlobal(pinia),
      attachTo: document.body,
    });
    return { wrapper, ws };
  }

  it("searches on Enter and button click, groups by book, renders safe <mark> highlights, and re-searches on caseSensitive toggle", async () => {
    const sampleMatches: WorkspaceSearchMatch[] = [
      createMatch({
        bookId: "b1",
        bookTitle: "测试作品甲",
        scope: "chapters",
        targetId: "c1",
        title: "第一章",
        matchCount: 2,
        snippet: '<img src=x onerror="alert(1)"> 角色甲 <b>原文</b>',
      }),
      createMatch({
        bookId: "b2",
        bookTitle: "测试作品乙",
        scope: "notes",
        targetId: "n1",
        title: "创作笔记",
        matchCount: 1,
        snippet: "记录角色甲动机",
      }),
    ];
    apiMock.searchWorkspace.mockResolvedValue(sampleMatches);

    const { wrapper: w } = mountModal();
    await nextTick();

    const input = w.find("input[type='text']");
    await input.setValue("角色甲");
    await input.trigger("keydown.enter");
    await flushPromises();

    expect(apiMock.searchWorkspace).toHaveBeenCalledTimes(1);
    expect(apiMock.searchWorkspace).toHaveBeenCalledWith({
      query: "角色甲",
      scope: "all",
      caseSensitive: false,
    });

    const cards = w.findAll(".pk-search-card");
    expect(cards).toHaveLength(2);
    expect(cards[0].text()).toContain("测试作品甲");
    expect(cards[1].text()).toContain("测试作品乙");

    const marks = w.findAll("mark.pk-search-hl");
    expect(marks).toHaveLength(2);
    expect(marks[0].text()).toBe("角色甲");
    // HTML special characters must be rendered strictly as text without injection
    expect(w.find("img").exists()).toBe(false);
    expect(w.find("b").exists()).toBe(false);
    expect(w.find(".row-snippet").text()).toContain('<img src=x onerror="alert(1)">');

    // Click button re-runs search
    await w.find(".search-go-btn").trigger("click");
    await flushPromises();
    expect(apiMock.searchWorkspace).toHaveBeenCalledTimes(2);

    // Toggling caseSensitive while searched triggers automatic re-search and updates case-sensitive highlighting
    apiMock.searchWorkspace.mockResolvedValueOnce([
      createMatch({
        bookId: "b1",
        bookTitle: "测试作品甲",
        scope: "chapters",
        targetId: "c1",
        title: "第一章",
        matchCount: 2,
        snippet: "Hero and hero appear here",
      }),
    ]);
    await input.setValue("Hero");
    await input.trigger("keydown.enter");
    await flushPromises();

    // Case-insensitive mode highlights both "Hero" and "hero"
    const insensitiveMarks = w.findAll("mark.pk-search-hl");
    expect(insensitiveMarks.map((m) => m.text())).toEqual(["Hero", "hero"]);

    apiMock.searchWorkspace.mockResolvedValueOnce([
      createMatch({
        bookId: "b1",
        bookTitle: "测试作品甲",
        scope: "chapters",
        targetId: "c1",
        title: "第一章",
        matchCount: 1,
        snippet: "Hero and hero appear here",
      }),
    ]);
    await w.find(".pk-search-filter-btn").trigger("click");
    await nextTick();
    const caseCheckbox = w.find(".pk-search-filter-popover input[type='checkbox']");
    await caseCheckbox.setValue(true);
    await flushPromises();

    expect(apiMock.searchWorkspace).toHaveBeenCalledTimes(4);
    expect(apiMock.searchWorkspace).toHaveBeenLastCalledWith({
      query: "Hero",
      scope: "all",
      caseSensitive: true,
    });
    const sensitiveMarks = w.findAll("mark.pk-search-hl");
    expect(sensitiveMarks.map((m) => m.text())).toEqual(["Hero"]);
  });

  it("blocks IME composition Enter and disables/ignores empty or whitespace queries", async () => {
    const { wrapper: w } = mountModal();
    await nextTick();

    const searchBtn = w.find(".search-go-btn");
    const input = w.find("input[type='text']");

    expect((searchBtn.element as HTMLButtonElement).disabled).toBe(true);

    await input.setValue("   ");
    expect((searchBtn.element as HTMLButtonElement).disabled).toBe(true);
    await input.trigger("keydown.enter");
    await flushPromises();
    expect(apiMock.searchWorkspace).not.toHaveBeenCalled();

    await input.setValue("测试");
    expect((searchBtn.element as HTMLButtonElement).disabled).toBe(false);

    input.element.dispatchEvent(createImeEnterEvent("isComposing"));
    input.element.dispatchEvent(createImeEnterEvent("keyCode229"));
    await flushPromises();
    expect(apiMock.searchWorkspace).not.toHaveBeenCalled();
  });

  it("filters scope tabs with counts, folds/expands groups, and clears with focus restored", async () => {
    apiMock.searchWorkspace.mockResolvedValue([
      createMatch({ bookId: "b1", bookTitle: "测试作品甲", scope: "chapters", targetId: "c1", matchCount: 2 }),
      createMatch({ bookId: "b1", bookTitle: "测试作品甲", scope: "outlines", targetId: "book:o1", matchCount: 4 }),
      createMatch({ bookId: "b2", bookTitle: "测试作品乙", scope: "notes", targetId: "n1", matchCount: 3 }),
    ]);

    const { wrapper: w } = mountModal();
    await nextTick();

    const input = w.find("input[type='text']");
    await input.setValue("关键词");
    await input.trigger("keydown.enter");
    await flushPromises();

    const tabs = w.findAll("button[role='tab']");
    expect(tabs.map((t) => t.text())).toEqual(["全部9", "正文2", "大纲4", "设定0", "笔记3"]);

    // Filter to notes
    await tabs[4].trigger("click");
    await nextTick();
    expect(w.findAll(".pk-search-card")).toHaveLength(1);
    expect(w.find(".pk-search-foot-summary").text()).toContain("共 1 部作品 · 3 处结果");

    // Filter to empty scope
    await tabs[3].trigger("click");
    await nextTick();
    expect(w.findAll(".pk-search-card")).toHaveLength(0);
    expect(w.text()).toContain("当前分类下未找到");

    // Back to all and fold/expand
    await tabs[0].trigger("click");
    await nextTick();
    expect(w.findAll(".doc-list")).toHaveLength(2);

    await w.find(".pk-search-fold-btn").trigger("click");
    await nextTick();
    expect(w.findAll(".doc-list")).toHaveLength(1);

    await w.find(".book-head-main").trigger("click");
    await nextTick();
    expect(w.findAll(".doc-list")).toHaveLength(2);

    await w.find("button[aria-label='全部收起']").trigger("click");
    await nextTick();
    expect(w.findAll(".doc-list")).toHaveLength(0);

    await w.find("button[aria-label='全部展开']").trigger("click");
    await nextTick();
    expect(w.findAll(".doc-list")).toHaveLength(2);

    // Clear resets state and refocuses input
    await w.find("button[aria-label='清空输入']").trigger("click");
    await nextTick();
    expect((input.element as HTMLInputElement).value).toBe("");
    expect(w.findAll(".pk-search-card")).toHaveLength(0);
    expect(document.activeElement).toBe(input.element);
  });

  it("closes only the filter popover on outside pointerdown or Escape without emitting modal close", async () => {
    const { wrapper: w } = mountModal();
    await nextTick();

    const filterBtn = w.find(".pk-search-filter-btn");
    await filterBtn.trigger("click");
    await nextTick();
    expect(w.find(".pk-search-filter-popover").exists()).toBe(true);

    // Pointerdown inside filter wrapper keeps popover open
    w.find(".pk-search-filter-popover").element.dispatchEvent(createPointerEvent("pointerdown"));
    await nextTick();
    expect(w.find(".pk-search-filter-popover").exists()).toBe(true);

    // Outside pointerdown closes popover only
    document.body.dispatchEvent(createPointerEvent("pointerdown"));
    await nextTick();
    expect(w.find(".pk-search-filter-popover").exists()).toBe(false);
    expect(w.emitted("close")).toBeUndefined();

    // Reopen popover, Escape closes only popover via registerTopPopover
    await filterBtn.trigger("click");
    await nextTick();
    expect(w.find(".pk-search-filter-popover").exists()).toBe(true);
    dispatchWindowKeydown("Escape");
    await nextTick();
    expect(w.find(".pk-search-filter-popover").exists()).toBe(false);
    expect(w.emitted("close")).toBeUndefined();

    // Second Escape closes the modal
    dispatchWindowKeydown("Escape");
    await nextTick();
    expect(w.emitted("close")).toHaveLength(1);
  });

  it("navigates with skipFocusRestore=true and closes popover, emits close on close button, and ignores late responses after unmount", async () => {
    const externalTrigger = document.createElement("button");
    externalTrigger.textContent = "打开查找";
    document.body.appendChild(externalTrigger);
    externalTrigger.focus();
    expect(document.activeElement).toBe(externalTrigger);

    const match = createMatch({ targetId: "c9", title: "第九章" });
    apiMock.searchWorkspace.mockResolvedValueOnce([match]);

    const { wrapper: w } = mountModal();
    await nextTick();

    const input = w.find("input[type='text']");
    await input.setValue("第九");
    await input.trigger("keydown.enter");
    await flushPromises();

    // Open filter popover before navigating
    await w.find(".pk-search-filter-btn").trigger("click");
    await nextTick();
    expect(w.find(".pk-search-filter-popover").exists()).toBe(true);

    await w.find(".result-row").trigger("click");
    await nextTick();

    expect(w.find(".pk-search-filter-popover").exists()).toBe(false);
    expect(w.emitted("navigate")).toEqual([[match]]);
    expect(w.findComponent(AppWorkflowShell).props("skipFocusRestore")).toBe(true);

    // Close button emits close
    await w.find(".pk-wf-close-btn").trigger("click");
    expect(w.emitted("close")).toHaveLength(1);

    // Unmount with skipFocusRestore=true does not steal focus back to externalTrigger
    const prevActive = document.activeElement;
    w.unmount();
    wrapper = null;
    expect(prevActive).not.toBe(externalTrigger);
    expect(document.activeElement).not.toBe(externalTrigger);

    // Verify late rejection and late resolution after unmount are discarded cleanly
    const lateRejectDeferred = createDeferred<WorkspaceSearchMatch[]>();
    apiMock.searchWorkspace.mockReturnValueOnce(lateRejectDeferred.promise);
    const second = mountModal();
    const secondErrorSpy = vi.spyOn(second.ws, "setError");
    await nextTick();
    await second.wrapper.find("input[type='text']").setValue("慢查询失败");
    await second.wrapper.find("input[type='text']").trigger("keydown.enter");
    await flushPromises();
    expect(apiMock.searchWorkspace).toHaveBeenCalledTimes(2);
    expect((second.wrapper.find(".search-go-btn").element as HTMLButtonElement).disabled).toBe(true);
    expect(second.wrapper.text()).toContain("正在检索全库内容…");

    second.wrapper.unmount();
    wrapper = null;
    lateRejectDeferred.reject(new Error("late error"));
    await flushPromises();
    expect(secondErrorSpy).not.toHaveBeenCalled();

    const lateResolveDeferred = createDeferred<WorkspaceSearchMatch[]>();
    apiMock.searchWorkspace.mockReturnValueOnce(lateResolveDeferred.promise);
    const third = mountModal();
    const thirdErrorSpy = vi.spyOn(third.ws, "setError");
    await nextTick();
    await third.wrapper.find("input[type='text']").setValue("慢查询成功");
    await third.wrapper.find("input[type='text']").trigger("keydown.enter");
    await flushPromises();
    expect(apiMock.searchWorkspace).toHaveBeenCalledTimes(3);
    expect((third.wrapper.find(".search-go-btn").element as HTMLButtonElement).disabled).toBe(true);
    expect(third.wrapper.text()).toContain("正在检索全库内容…");

    third.wrapper.unmount();
    wrapper = null;
    lateResolveDeferred.resolve([createMatch({ targetId: "late" })]);
    await flushPromises();
    expect(thirdErrorSpy).not.toHaveBeenCalled();
  });

  it("reports error and exits loading state when flushPendingSaves fails or searchWorkspace throws", async () => {
    const { wrapper: w, ws } = mountModal();
    const setErrorSpy = vi.spyOn(ws, "setError");
    const flushSpy = vi.spyOn(ws, "flushPendingSaves");

    // Case 1: flushPendingSaves returns false
    flushSpy.mockResolvedValueOnce(false);
    await w.find("input[type='text']").setValue("测试");
    await w.find("input[type='text']").trigger("keydown.enter");
    await flushPromises();

    expect(apiMock.searchWorkspace).not.toHaveBeenCalled();
    expect(setErrorSpy).toHaveBeenCalledTimes(1);
    expect(setErrorSpy).toHaveBeenCalledWith("当前修改尚未保存成功，请先保存后再执行全库查找");
    expect((w.find(".search-go-btn").element as HTMLButtonElement).disabled).toBe(false);
    expect(w.find(".search-go-btn").text()).toBe("查找");
    expect(w.text()).not.toContain("正在检索全库内容…");

    // Case 2: searchWorkspace throws
    const networkErr = new Error("网络异常");
    flushSpy.mockResolvedValueOnce(true);
    apiMock.searchWorkspace.mockRejectedValueOnce(networkErr);
    await w.find(".search-go-btn").trigger("click");
    await flushPromises();

    expect(setErrorSpy).toHaveBeenCalledTimes(2);
    expect(setErrorSpy).toHaveBeenLastCalledWith(networkErr);
    expect((w.find(".search-go-btn").element as HTMLButtonElement).disabled).toBe(false);
    expect(w.find(".search-go-btn").text()).toBe("查找");
    expect(w.text()).not.toContain("正在检索全库内容…");
  });
});
