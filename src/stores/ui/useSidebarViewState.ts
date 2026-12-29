import { ref, watch } from "vue";

export type AppSurface = "lobby" | "book";
export type LobbyTab = "books" | "stats" | "me";
export type MeSubpage =
  | "root"
  | "sync"
  | "sync-server"
  | "sync-policy"
  | "sync-maintenance"
  | "trash"
  | "settings"
  | "settings-appearance"
  | "settings-editor"
  | "settings-numbering"
  | "settings-storage"
  | "about";
export type MeSubpageDirection = "forward" | "back";

const ME_SUBPAGE_DEPTH: Record<MeSubpage, number> = {
  root: 0,
  sync: 1,
  trash: 1,
  settings: 1,
  about: 1,
  "sync-server": 2,
  "sync-policy": 2,
  "sync-maintenance": 2,
  "settings-appearance": 2,
  "settings-editor": 2,
  "settings-numbering": 2,
  "settings-storage": 2,
};
export type BookLeftTool = "catalog" | "entities" | "outlines" | "notes" | "search";
export type BookRightTab = "general" | "appearances" | "appearance";
export type OutlineGroupTab = "book" | "volume" | "chapter";

export interface BookSidebarViewState {
  outlineGroup: OutlineGroupTab;
  outlineCollapsedVolumeIds: string[];
  entityTagGroup: string;
  entityFilterText: string;
  noteTagGroup: string;
  noteFilterText: string;
}

function createDefaultBookSidebarState(): BookSidebarViewState {
  return {
    outlineGroup: "book",
    outlineCollapsedVolumeIds: [],
    entityTagGroup: "__all__",
    entityFilterText: "",
    noteTagGroup: "__all__",
    noteFilterText: "",
  };
}

/**
 * Manages desktop workspace surface/sidebar visibility state and persistent per-book
 * filter/group/collapse state for outlines, entities, and notes.
 */
export function useSidebarViewState() {
  const surface = ref<AppSurface>("lobby");
  const lobbyTab = ref<LobbyTab>("books");
  const meSubpage = ref<MeSubpage>("root");
  const meSubpageDirection = ref<MeSubpageDirection>("forward");
  const meSubpageBackLocked = ref(false);
  const bookLeftTool = ref<BookLeftTool>("catalog");
  const leftSidebarOpen = ref(true);
  const bookRightTab = ref<BookRightTab>("general");
  const rightSidebarOpen = ref(true);

  // Persistent per-book sidebar view state (survives mobile page transitions & tab switches)
  const bookSidebarStates = ref<Record<string, BookSidebarViewState>>({});

  watch(
    meSubpage,
    (next, prev) => {
      if (!prev || next === prev) return;
      const nextDepth = ME_SUBPAGE_DEPTH[next] ?? 0;
      const prevDepth = ME_SUBPAGE_DEPTH[prev] ?? 0;
      meSubpageDirection.value = nextDepth < prevDepth ? "back" : "forward";
    },
    { flush: "sync" },
  );

  watch(lobbyTab, (next) => {
    if (next !== "me") {
      meSubpage.value = "root";
    }
  });

  function navigateMeSubpage(target: MeSubpage) {
    if (target === meSubpage.value) return;
    const targetDepth = ME_SUBPAGE_DEPTH[target] ?? 0;
    const currentDepth = ME_SUBPAGE_DEPTH[meSubpage.value] ?? 0;
    if (meSubpageBackLocked.value && targetDepth < currentDepth) {
      return;
    }
    meSubpageDirection.value = targetDepth < currentDepth ? "back" : "forward";
    meSubpage.value = target;
  }

  function selectLeftTool(tool: BookLeftTool) {
    if (bookLeftTool.value === tool && leftSidebarOpen.value) {
      leftSidebarOpen.value = false;
    } else {
      bookLeftTool.value = tool;
      leftSidebarOpen.value = true;
    }
  }

  function selectRightTab(tab: BookRightTab) {
    if (bookRightTab.value === tab && rightSidebarOpen.value) {
      rightSidebarOpen.value = false;
    } else {
      bookRightTab.value = tab;
      rightSidebarOpen.value = true;
    }
  }

  function goBackMeSubpage(): boolean {
    if (meSubpageBackLocked.value) {
      return true;
    }
    if (meSubpage.value.startsWith("sync-")) {
      meSubpage.value = "sync";
      return true;
    }
    if (meSubpage.value.startsWith("settings-")) {
      meSubpage.value = "settings";
      return true;
    }
    if (meSubpage.value !== "root") {
      meSubpage.value = "root";
      return true;
    }
    return false;
  }

  function ensureBookSidebarState(bookId: string): BookSidebarViewState {
    let state = bookSidebarStates.value[bookId];
    if (!state) {
      state = createDefaultBookSidebarState();
      bookSidebarStates.value[bookId] = state;
    }
    return state;
  }

  function getBookSidebarState(bookId: string | null | undefined): BookSidebarViewState {
    if (!bookId) {
      return createDefaultBookSidebarState();
    }
    return ensureBookSidebarState(bookId);
  }

  function setOutlineGroup(bookId: string, tab: OutlineGroupTab) {
    ensureBookSidebarState(bookId).outlineGroup = tab;
  }

  function isOutlineVolumeCollapsed(bookId: string | null | undefined, volumeId: string): boolean {
    if (!bookId) return false;
    return ensureBookSidebarState(bookId).outlineCollapsedVolumeIds.includes(volumeId);
  }

  function toggleOutlineVolumeCollapse(bookId: string, volumeId: string) {
    const list = ensureBookSidebarState(bookId).outlineCollapsedVolumeIds;
    const idx = list.indexOf(volumeId);
    if (idx >= 0) {
      list.splice(idx, 1);
    } else {
      list.push(volumeId);
    }
  }

  function expandOutlineVolume(bookId: string, volumeId: string) {
    const list = ensureBookSidebarState(bookId).outlineCollapsedVolumeIds;
    const idx = list.indexOf(volumeId);
    if (idx >= 0) {
      list.splice(idx, 1);
    }
  }

  function setEntityTagGroup(bookId: string, tag: string) {
    ensureBookSidebarState(bookId).entityTagGroup = tag;
  }

  function setEntityFilterText(bookId: string, text: string) {
    ensureBookSidebarState(bookId).entityFilterText = text;
  }

  function setNoteTagGroup(bookId: string, tag: string) {
    ensureBookSidebarState(bookId).noteTagGroup = tag;
  }

  function setNoteFilterText(bookId: string, text: string) {
    ensureBookSidebarState(bookId).noteFilterText = text;
  }

  function removeBookSidebarState(bookId: string) {
    if (!bookId || !(bookId in bookSidebarStates.value)) return;
    const next = { ...bookSidebarStates.value };
    delete next[bookId];
    bookSidebarStates.value = next;
  }

  return {
    surface,
    lobbyTab,
    meSubpage,
    meSubpageDirection,
    meSubpageBackLocked,
    bookLeftTool,
    leftSidebarOpen,
    bookRightTab,
    rightSidebarOpen,
    bookSidebarStates,
    selectLeftTool,
    selectRightTab,
    navigateMeSubpage,
    goBackMeSubpage,
    getBookSidebarState,
    setOutlineGroup,
    isOutlineVolumeCollapsed,
    toggleOutlineVolumeCollapse,
    expandOutlineVolume,
    setEntityTagGroup,
    setEntityFilterText,
    setNoteTagGroup,
    setNoteFilterText,
    removeBookSidebarState,
  };
}
