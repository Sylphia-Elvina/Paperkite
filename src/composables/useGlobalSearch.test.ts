import { describe, expect, it, vi } from "vitest";
import { useGlobalSearch } from "@/composables/useGlobalSearch";
import type { WorkspaceSearchMatch } from "@/types/models";

function createMatch(partial: Partial<WorkspaceSearchMatch>): WorkspaceSearchMatch {
  return {
    bookId: "b1",
    bookTitle: "测试作品甲",
    scope: "chapters",
    targetId: "c1",
    title: "第一章",
    subtitle: null,
    line: 3,
    matchCount: 2,
    snippet: "片段内容包含关键词",
    ...partial,
  };
}

describe("useGlobalSearch", () => {
  it("drops stale out-of-order search responses using searchSeq guard", async () => {
    let resolveFirst!: (items: WorkspaceSearchMatch[]) => void;
    let resolveSecond!: (items: WorkspaceSearchMatch[]) => void;
    const searchWorkspace = vi
      .fn()
      .mockImplementationOnce(
        () =>
          new Promise<WorkspaceSearchMatch[]>((resolve) => {
            resolveFirst = resolve;
          }),
      )
      .mockImplementationOnce(
        () =>
          new Promise<WorkspaceSearchMatch[]>((resolve) => {
            resolveSecond = resolve;
          }),
      );

    const state = useGlobalSearch({
      isRuntimeReady: () => true,
      flushPendingSaves: async () => true,
      searchWorkspace,
      onError: vi.fn(),
    });

    state.query.value = "旧关键词";
    const p1 = state.runSearch();
    await Promise.resolve();
    state.query.value = "新关键词";
    const p2 = state.runSearch();
    await Promise.resolve();

    resolveSecond([createMatch({ targetId: "c2", title: "新命中", matchCount: 1 })]);
    await p2;
    expect(state.lastSearchedQuery.value).toBe("新关键词");
    expect(state.filteredMatches.value.map((m) => m.targetId)).toEqual(["c2"]);

    resolveFirst([createMatch({ targetId: "c1", title: "过期命中", matchCount: 5 })]);
    await p1;
    expect(state.lastSearchedQuery.value).toBe("新关键词");
    expect(state.filteredMatches.value.map((m) => m.targetId)).toEqual(["c2"]);
    expect(state.searching.value).toBe(false);
  });

  it("aborts search and reports error when flushPendingSaves fails", async () => {
    const searchWorkspace = vi.fn();
    const onError = vi.fn();
    const state = useGlobalSearch({
      isRuntimeReady: () => true,
      flushPendingSaves: async () => false,
      searchWorkspace,
      onError,
    });

    state.query.value = "测试";
    await state.runSearch();

    expect(searchWorkspace).not.toHaveBeenCalled();
    expect(onError).toHaveBeenCalledTimes(1);
    expect(state.searched.value).toBe(false);
    expect(state.searching.value).toBe(false);
  });

  it("filters scopes, counts occurrences, and collapses/expands book groups", async () => {
    const matches: WorkspaceSearchMatch[] = [
      createMatch({ bookId: "b1", bookTitle: "测试作品甲", scope: "chapters", targetId: "c1", matchCount: 2 }),
      createMatch({ bookId: "b1", bookTitle: "测试作品甲", scope: "notes", targetId: "n1", matchCount: 3 }),
      createMatch({ bookId: "b2", bookTitle: "测试作品乙", scope: "entities", targetId: "e1", matchCount: 1 }),
    ];
    const state = useGlobalSearch({
      isRuntimeReady: () => true,
      flushPendingSaves: async () => true,
      searchWorkspace: async () => matches,
      onError: vi.fn(),
    });

    state.query.value = "角色甲";
    await state.runSearch();

    expect(state.occurrenceCountForScope("all")).toBe(6);
    expect(state.occurrenceCountForScope("chapters")).toBe(2);
    expect(state.occurrenceCountForScope("notes")).toBe(3);
    expect(state.occurrenceCountForScope("entities")).toBe(1);
    expect(state.occurrenceCountForScope("outlines")).toBe(0);
    expect(state.groupedMatches.value).toHaveLength(2);

    state.activeScope.value = "notes";
    expect(state.filteredMatches.value).toHaveLength(1);
    expect(state.totalOccurrenceCount.value).toBe(3);

    state.activeScope.value = "all";
    state.collapseAll();
    expect(state.collapsedBookIds.value.has("b1")).toBe(true);
    expect(state.collapsedBookIds.value.has("b2")).toBe(true);

    state.toggleBookCollapse("b1");
    expect(state.collapsedBookIds.value.has("b1")).toBe(false);
    state.expandAll();
    expect(state.collapsedBookIds.value.size).toBe(0);

    state.clearSearch();
    expect(state.searched.value).toBe(false);
    expect(state.filteredMatches.value).toEqual([]);
  });

  it("resets state without searching when runtime is not ready", async () => {
    const flushPendingSaves = vi.fn(async () => true);
    const searchWorkspace = vi.fn(async () => [createMatch({ targetId: "c1" })]);
    const onError = vi.fn();
    let ready = true;
    const state = useGlobalSearch({
      isRuntimeReady: () => ready,
      flushPendingSaves,
      searchWorkspace,
      onError,
    });

    state.query.value = "初始词";
    await state.runSearch();
    state.collapseAll();
    expect(state.searched.value).toBe(true);
    expect(state.lastSearchedQuery.value).toBe("初始词");
    expect(state.allMatches.value).toHaveLength(1);
    expect(state.collapsedBookIds.value.size).toBe(1);

    ready = false;
    flushPendingSaves.mockClear();
    searchWorkspace.mockClear();
    state.query.value = "离线词";
    state.searching.value = true;
    await state.runSearch();

    expect(flushPendingSaves).not.toHaveBeenCalled();
    expect(searchWorkspace).not.toHaveBeenCalled();
    expect(onError).not.toHaveBeenCalled();
    expect(state.lastSearchedQuery.value).toBe("");
    expect(state.allMatches.value).toEqual([]);
    expect(state.searched.value).toBe(false);
    expect(state.searching.value).toBe(false);
    expect(state.collapsedBookIds.value.size).toBe(0);
  });

  it("clears state without calling flush or search for whitespace-only query", async () => {
    const flushPendingSaves = vi.fn(async () => true);
    const searchWorkspace = vi.fn(async () => [createMatch({ targetId: "c1" })]);
    const onError = vi.fn();
    const state = useGlobalSearch({
      isRuntimeReady: () => true,
      flushPendingSaves,
      searchWorkspace,
      onError,
    });

    state.query.value = "角色甲";
    await state.runSearch();
    state.collapseAll();
    expect(state.searched.value).toBe(true);
    expect(state.collapsedBookIds.value.size).toBe(1);

    flushPendingSaves.mockClear();
    searchWorkspace.mockClear();

    state.query.value = "   \t\n  ";
    await state.runSearch();

    expect(flushPendingSaves).not.toHaveBeenCalled();
    expect(searchWorkspace).not.toHaveBeenCalled();
    expect(onError).not.toHaveBeenCalled();
    expect(state.query.value).toBe("");
    expect(state.lastSearchedQuery.value).toBe("");
    expect(state.allMatches.value).toEqual([]);
    expect(state.searched.value).toBe(false);
    expect(state.searching.value).toBe(false);
    expect(state.collapsedBookIds.value.size).toBe(0);
  });

  it("reports error and exits searching state when searchWorkspace rejects", async () => {
    const boom = new Error("检索服务异常");
    const onError = vi.fn();
    const state = useGlobalSearch({
      isRuntimeReady: () => true,
      flushPendingSaves: async () => true,
      searchWorkspace: vi.fn().mockRejectedValueOnce(boom),
      onError,
    });

    state.query.value = "测试";
    await state.runSearch();

    expect(onError).toHaveBeenCalledTimes(1);
    expect(onError).toHaveBeenCalledWith(boom);
    expect(state.searching.value).toBe(false);
    expect(state.searched.value).toBe(false);
  });

  it("discards late response after cancelPending() is called", async () => {
    let resolvePending!: (items: WorkspaceSearchMatch[]) => void;
    const searchWorkspace = vi.fn().mockImplementationOnce(
      () =>
        new Promise<WorkspaceSearchMatch[]>((resolve) => {
          resolvePending = resolve;
        }),
    );
    const onError = vi.fn();
    const state = useGlobalSearch({
      isRuntimeReady: () => true,
      flushPendingSaves: async () => true,
      searchWorkspace,
      onError,
    });

    state.query.value = "慢请求";
    const pending = state.runSearch();
    await Promise.resolve();
    expect(state.searching.value).toBe(true);

    state.cancelPending();
    expect(state.searching.value).toBe(false);

    resolvePending([createMatch({ targetId: "late", title: "迟到命中", matchCount: 3 })]);
    await pending;

    expect(state.allMatches.value).toEqual([]);
    expect(state.searched.value).toBe(false);
    expect(state.lastSearchedQuery.value).toBe("");
    expect(state.searching.value).toBe(false);
    expect(onError).not.toHaveBeenCalled();
  });

  it("discards late rejection after cancelPending() without calling onError", async () => {
    let rejectPending!: (err: unknown) => void;
    const searchWorkspace = vi.fn().mockImplementationOnce(
      () =>
        new Promise<WorkspaceSearchMatch[]>((_, reject) => {
          rejectPending = reject;
        }),
    );
    const onError = vi.fn();
    const state = useGlobalSearch({
      isRuntimeReady: () => true,
      flushPendingSaves: async () => true,
      searchWorkspace,
      onError,
    });

    state.query.value = "慢失败请求";
    const pending = state.runSearch();
    await Promise.resolve();
    expect(state.searching.value).toBe(true);

    state.cancelPending();
    expect(state.searching.value).toBe(false);

    rejectPending(new Error("迟到异常"));
    await pending;

    expect(state.allMatches.value).toEqual([]);
    expect(state.searched.value).toBe(false);
    expect(state.lastSearchedQuery.value).toBe("");
    expect(state.searching.value).toBe(false);
    expect(onError).not.toHaveBeenCalled();
  });
});
