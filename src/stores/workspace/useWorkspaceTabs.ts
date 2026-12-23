import { computed, ref, type ComputedRef, type Ref } from "vue";
import type { BookMeta, EntityCard, NoteItem, OutlineScope } from "@/types/models";

export type EditorTab =
  | { key: string; kind: "chapter"; id: string; title: string }
  | { key: string; kind: "entity"; id: string; title: string }
  | { key: string; kind: "outline"; scopeKey: string; scope: OutlineScope; title: string }
  | { key: string; kind: "note"; id: string; title: string };

export function outlineScopeToKey(scope: OutlineScope): string {
  if ("book" in scope) return `book:${scope.book.outlineId}`;
  if ("volume" in scope) return `vol:${scope.volume.volumeId}`;
  return `chap:${scope.chapter.chapterId}`;
}

export function outlineScopeToSnapshotTargetId(scope: OutlineScope): string {
  if ("book" in scope) return `book_${scope.book.outlineId}`;
  if ("volume" in scope) return `vol_${scope.volume.volumeId}`;
  return `chap_${scope.chapter.chapterId}`;
}

export function outlineScopeKeyToSnapshotTargetId(scopeKey: string): string {
  if (scopeKey.startsWith("book:")) return `book_${scopeKey.slice("book:".length)}`;
  if (scopeKey.startsWith("vol:")) return `vol_${scopeKey.slice("vol:".length)}`;
  if (scopeKey.startsWith("chap:")) return `chap_${scopeKey.slice("chap:".length)}`;
  return scopeKey;
}

export interface UseWorkspaceTabsDeps {
  currentBook: Ref<BookMeta | null>;
  entityById: ComputedRef<Map<string, EntityCard>>;
  bookNotes: Ref<NoteItem[]>;
  flushAndNotifyLeaveIfDirty: () => Promise<void>;
  selectChapter: (chapterId: string) => Promise<void>;
  clearActiveChapterState: () => void;
}

/**
 * Manages per-book unified multi-document tabs (chapters, entities, outlines, notes).
 */
export function useWorkspaceTabs(deps: UseWorkspaceTabsDeps) {
  const openTabsByBook = ref<Record<string, EditorTab[]>>({});
  const activeTabKeyByBook = ref<Record<string, string | null>>({});

  const currentBookTabs = computed<EditorTab[]>(() => {
    if (!deps.currentBook.value) return [];
    return openTabsByBook.value[deps.currentBook.value.id] ?? [];
  });

  const activeTabKey = computed<string | null>(() => {
    if (!deps.currentBook.value) return null;
    return activeTabKeyByBook.value[deps.currentBook.value.id] ?? null;
  });

  const activeTab = computed<EditorTab | null>(() => {
    const key = activeTabKey.value;
    if (!key) return null;
    return currentBookTabs.value.find((t) => t.key === key) ?? null;
  });

  function ensureBookTabsInitialized(bookId: string) {
    if (!openTabsByBook.value[bookId]) {
      openTabsByBook.value[bookId] = [];
    }
    if (!(bookId in activeTabKeyByBook.value)) {
      activeTabKeyByBook.value[bookId] = null;
    }
  }

  function upsertTab(tab: EditorTab) {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    ensureBookTabsInitialized(bid);
    const list = openTabsByBook.value[bid];
    const existing = list.find((t) => t.key === tab.key);
    if (existing) {
      existing.title = tab.title;
    } else {
      openTabsByBook.value[bid] = [...list, tab];
    }
    activeTabKeyByBook.value[bid] = tab.key;
  }

  function replaceTabKey(oldKey: string, nextTab: EditorTab) {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    const list = openTabsByBook.value[bid] ?? [];
    const withoutDup = list.filter((t) => t.key !== nextTab.key || t.key === oldKey);
    openTabsByBook.value[bid] = withoutDup.map((t) => (t.key === oldKey ? nextTab : t));
    if (activeTabKeyByBook.value[bid] === oldKey) {
      activeTabKeyByBook.value[bid] = nextTab.key;
    }
  }

  function updateTabTitle(tabKey: string, title: string) {
    if (!deps.currentBook.value) return;
    const list = openTabsByBook.value[deps.currentBook.value.id] ?? [];
    const found = list.find((t) => t.key === tabKey);
    if (found) found.title = title;
  }

  async function restoreBookTabs(book: BookMeta, ents: EntityCard[], notes: NoteItem[]) {
    const bookId = book.id;
    ensureBookTabsInitialized(bookId);
    const tabs = openTabsByBook.value[bookId];
    const savedActiveKey = activeTabKeyByBook.value[bookId];

    const validChapterIds = new Set(book.chapters.map((c) => c.id));
    const validVolumeIds = new Set(book.volumes.map((v) => v.id));
    const validBookOutlineIds = new Set((book.bookOutlines ?? []).map((o) => o.id));
    const validEntityIds = new Set(ents.map((e) => e.id));
    const validNoteIds = new Set(notes.map((n) => n.id));
    openTabsByBook.value[bookId] = tabs.filter((t) => {
      if (t.kind === "chapter") return validChapterIds.has(t.id);
      if (t.kind === "entity") return t.id === "new" || validEntityIds.has(t.id);
      if (t.kind === "note") return t.id === "new" || validNoteIds.has(t.id);
      if (t.kind === "outline") {
        if ("book" in t.scope) return validBookOutlineIds.has(t.scope.book.outlineId);
        if ("volume" in t.scope) return validVolumeIds.has(t.scope.volume.volumeId);
        return validChapterIds.has(t.scope.chapter.chapterId);
      }
      return true;
    });

    const surviving = openTabsByBook.value[bookId];
    const targetTab = surviving.find((t) => t.key === savedActiveKey) ?? surviving[0] ?? null;

    if (targetTab) {
      await activateTab(targetTab.key);
    } else {
      // Desktop does not auto-open the first chapter when no prior tab state exists.
      deps.clearActiveChapterState();
      activeTabKeyByBook.value[bookId] = null;
    }
  }

  async function openChapterTab(chapterId: string) {
    if (!deps.currentBook.value) return;
    const ch = deps.currentBook.value.chapters.find((c) => c.id === chapterId);
    if (!ch) return;
    upsertTab({
      key: `chapter:${ch.id}`,
      kind: "chapter",
      id: ch.id,
      title: ch.title,
    });
    await deps.selectChapter(ch.id);
  }

  async function openEntityTab(entityId: string) {
    if (!deps.currentBook.value) return;
    await deps.flushAndNotifyLeaveIfDirty();
    if (entityId === "new") {
      upsertTab({
        key: "entity:new",
        kind: "entity",
        id: "new",
        title: "新建设定",
      });
      return;
    }
    const card = deps.entityById.value.get(entityId);
    if (!card) return;
    upsertTab({
      key: `entity:${card.id}`,
      kind: "entity",
      id: card.id,
      title: card.name,
    });
  }

  async function openOutlineTab(scope: OutlineScope, title: string) {
    if (!deps.currentBook.value) return;
    await deps.flushAndNotifyLeaveIfDirty();
    const scopeKey = outlineScopeToKey(scope);
    upsertTab({
      key: `outline:${scopeKey}`,
      kind: "outline",
      scopeKey,
      scope,
      title,
    });
  }

  async function openNoteTab(noteId: string) {
    if (!deps.currentBook.value) return;
    await deps.flushAndNotifyLeaveIfDirty();
    if (noteId === "new") {
      upsertTab({
        key: "note:new",
        kind: "note",
        id: "new",
        title: "新建笔记",
      });
      return;
    }
    const note = deps.bookNotes.value.find((n) => n.id === noteId);
    if (!note) return;
    upsertTab({
      key: `note:${note.id}`,
      kind: "note",
      id: note.id,
      title: note.title || "无标题笔记",
    });
  }

  async function activateTab(tabKey: string) {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    const tab = (openTabsByBook.value[bid] ?? []).find((t) => t.key === tabKey);
    if (!tab) return;

    if (activeTabKeyByBook.value[bid] !== tabKey) {
      await deps.flushAndNotifyLeaveIfDirty();
    }
    activeTabKeyByBook.value[bid] = tabKey;

    if (tab.kind === "chapter") {
      await deps.selectChapter(tab.id);
    }
  }

  async function closeTab(tabKey: string) {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    const list = openTabsByBook.value[bid] ?? [];
    const idx = list.findIndex((t) => t.key === tabKey);
    if (idx === -1) return;

    const closingActive = activeTabKeyByBook.value[bid] === tabKey;
    if (closingActive) {
      await deps.flushAndNotifyLeaveIfDirty();
    }

    const nextList = list.filter((t) => t.key !== tabKey);
    openTabsByBook.value[bid] = nextList;

    if (closingActive) {
      if (nextList.length > 0) {
        const nextTab = nextList[Math.min(idx, nextList.length - 1)];
        await activateTab(nextTab.key);
      } else {
        activeTabKeyByBook.value[bid] = null;
        deps.clearActiveChapterState();
      }
    }
  }

  async function closeOtherTabs(keepKey: string) {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    const list = openTabsByBook.value[bid] ?? [];
    const target = list.find((t) => t.key === keepKey);
    if (!target) return;
    if (activeTabKeyByBook.value[bid] !== keepKey) {
      await deps.flushAndNotifyLeaveIfDirty();
    }
    openTabsByBook.value[bid] = [target];
    if (activeTabKeyByBook.value[bid] !== keepKey) {
      await activateTab(keepKey);
    }
  }

  async function closeAllTabs() {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    await deps.flushAndNotifyLeaveIfDirty();
    openTabsByBook.value[bid] = [];
    activeTabKeyByBook.value[bid] = null;
    deps.clearActiveChapterState();
  }

  return {
    openTabsByBook,
    activeTabKeyByBook,
    currentBookTabs,
    activeTabKey,
    activeTab,
    replaceTabKey,
    updateTabTitle,
    restoreBookTabs,
    openChapterTab,
    openEntityTab,
    openOutlineTab,
    openNoteTab,
    activateTab,
    closeTab,
    closeOtherTabs,
    closeAllTabs,
  };
}
