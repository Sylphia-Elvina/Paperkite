import { computed, ref } from "vue";
import type { SearchScope, WorkspaceSearchMatch } from "@/types/models";

export interface GlobalSearchDeps {
  isRuntimeReady: () => boolean;
  flushPendingSaves: () => Promise<boolean>;
  searchWorkspace: (params: {
    query: string;
    scope: SearchScope;
    caseSensitive: boolean;
  }) => Promise<WorkspaceSearchMatch[]>;
  onError: (err: unknown) => void;
}

export interface GlobalSearchBookGroup {
  bookId: string;
  bookTitle: string;
  totalMatches: number;
  items: WorkspaceSearchMatch[];
}

export function useGlobalSearch(deps: GlobalSearchDeps) {
  const query = ref("");
  const activeScope = ref<SearchScope>("all");
  const caseSensitive = ref(false);
  const searching = ref(false);
  const searched = ref(false);
  const lastSearchedQuery = ref("");
  const lastCaseSensitive = ref(false);
  const allMatches = ref<WorkspaceSearchMatch[]>([]);
  const collapsedBookIds = ref<Set<string>>(new Set());
  let searchSeq = 0;

  function matchesForScope(scope: SearchScope): WorkspaceSearchMatch[] {
    if (scope === "all") return allMatches.value;
    return allMatches.value.filter((m) => m.scope === scope);
  }

  const filteredMatches = computed(() => matchesForScope(activeScope.value));

  function occurrenceCountForScope(scope: SearchScope): number {
    return matchesForScope(scope).reduce((sum, m) => sum + m.matchCount, 0);
  }

  const totalOccurrenceCount = computed(() =>
    filteredMatches.value.reduce((sum, m) => sum + m.matchCount, 0),
  );

  const groupedMatches = computed<GlobalSearchBookGroup[]>(() => {
    const groups = new Map<string, GlobalSearchBookGroup>();
    for (const m of filteredMatches.value) {
      let g = groups.get(m.bookId);
      if (!g) {
        g = { bookId: m.bookId, bookTitle: m.bookTitle, totalMatches: 0, items: [] };
        groups.set(m.bookId, g);
      }
      g.items.push(m);
      g.totalMatches += m.matchCount;
    }
    return Array.from(groups.values());
  });

  function toggleBookCollapse(bookId: string) {
    const next = new Set(collapsedBookIds.value);
    if (next.has(bookId)) {
      next.delete(bookId);
    } else {
      next.add(bookId);
    }
    collapsedBookIds.value = next;
  }

  function collapseAll() {
    collapsedBookIds.value = new Set(groupedMatches.value.map((g) => g.bookId));
  }

  function expandAll() {
    collapsedBookIds.value = new Set();
  }

  function clearSearch() {
    query.value = "";
    lastSearchedQuery.value = "";
    allMatches.value = [];
    searched.value = false;
    searching.value = false;
    collapsedBookIds.value = new Set();
    searchSeq += 1;
  }

  function cancelPending() {
    searchSeq += 1;
    searching.value = false;
  }

  async function runSearch() {
    const q = query.value.trim();
    if (!q) {
      clearSearch();
      return;
    }
    if (!deps.isRuntimeReady()) {
      searchSeq += 1;
      lastSearchedQuery.value = "";
      allMatches.value = [];
      searched.value = false;
      searching.value = false;
      collapsedBookIds.value = new Set();
      return;
    }
    const seq = ++searchSeq;
    searching.value = true;
    try {
      const flushed = await deps.flushPendingSaves();
      if (seq !== searchSeq) return;
      if (!flushed) {
        deps.onError("当前修改尚未保存成功，请先保存后再执行全库查找");
        return;
      }
      const res = await deps.searchWorkspace({
        query: q,
        scope: "all",
        caseSensitive: caseSensitive.value,
      });
      if (seq !== searchSeq) return;
      allMatches.value = res;
      lastSearchedQuery.value = q;
      lastCaseSensitive.value = caseSensitive.value;
      searched.value = true;
      collapsedBookIds.value = new Set();
    } catch (err) {
      if (seq === searchSeq) {
        deps.onError(err);
      }
    } finally {
      if (seq === searchSeq) {
        searching.value = false;
      }
    }
  }

  return {
    query,
    activeScope,
    caseSensitive,
    searching,
    searched,
    lastSearchedQuery,
    lastCaseSensitive,
    allMatches,
    filteredMatches,
    groupedMatches,
    collapsedBookIds,
    totalOccurrenceCount,
    matchesForScope,
    occurrenceCountForScope,
    toggleBookCollapse,
    collapseAll,
    expandAll,
    clearSearch,
    cancelPending,
    runSearch,
  };
}
