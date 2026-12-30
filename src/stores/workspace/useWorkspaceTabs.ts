import { computed, ref, type ComputedRef, type Ref } from "vue";
import type { BookMeta, EntityCard, NoteItem, OutlineScope } from "@/types/models";
import {
  outlineScopeKeyToSnapshotTargetId,
  outlineScopeToKey,
  outlineScopeToSnapshotTargetId,
} from "@/utils/outlineScope";

export {
  outlineScopeKeyToSnapshotTargetId,
  outlineScopeToKey,
  outlineScopeToSnapshotTargetId,
};

export type EditorTabInput =
  | { key: string; kind: "chapter"; id: string; title: string }
  | { key: string; kind: "entity"; id: string; title: string }
  | { key: string; kind: "outline"; scopeKey: string; scope: OutlineScope; title: string }
  | { key: string; kind: "note"; id: string; title: string };

export type EditorTab = EditorTabInput & { instanceKey: string };

let nextTabInstanceSeq = 1;
function createTabInstanceKey(kind: EditorTab["kind"]): string {
  return `tab-${kind}-${nextTabInstanceSeq++}`;
}

export interface UseWorkspaceTabsDeps {
  currentBook: Ref<BookMeta | null>;
  currentChapterId?: Ref<string | null>;
  entityById: ComputedRef<Map<string, EntityCard>>;
  bookNotes: Ref<NoteItem[]>;
  flushAndNotifyLeaveIfDirty: () => Promise<boolean>;
  selectChapter: (chapterId: string) => Promise<void>;
  clearActiveChapterState: () => void;
}

/**
 * Manages per-book unified multi-document tabs (chapters, entities, outlines, notes).
 */
export function useWorkspaceTabs(deps: UseWorkspaceTabsDeps) {
  const openTabsByBook = ref<Record<string, EditorTab[]>>({});
  const activeTabKeyByBook = ref<Record<string, string | null>>({});
  let tabActionSeq = 0;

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

  function upsertTab(tab: EditorTabInput, activate = true) {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    ensureBookTabsInitialized(bid);
    const list = openTabsByBook.value[bid];
    const existing = list.find((t) => t.key === tab.key);
    if (existing) {
      existing.title = tab.title;
    } else {
      openTabsByBook.value[bid] = [
        ...list,
        { ...tab, instanceKey: createTabInstanceKey(tab.kind) },
      ];
    }
    if (activate) {
      activeTabKeyByBook.value[bid] = tab.key;
    }
  }

  function replaceTabKey(oldKey: string, nextTab: EditorTabInput) {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    const list = openTabsByBook.value[bid] ?? [];
    const oldTab = list.find((t) => t.key === oldKey);
    const preservedInstanceKey = oldTab?.instanceKey ?? createTabInstanceKey(nextTab.kind);
    const withoutDup = list.filter((t) => t.key !== nextTab.key || t.key === oldKey);
    openTabsByBook.value[bid] = withoutDup.map((t) =>
      t.key === oldKey ? { ...nextTab, instanceKey: preservedInstanceKey } : t,
    );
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

  function resolveLiveTabTitle(
    tab: EditorTab,
    book: BookMeta,
    ents: EntityCard[],
    notes: NoteItem[],
  ): string {
    if (tab.kind === "chapter") {
      return book.chapters.find((c) => c.id === tab.id)?.title ?? tab.title;
    }
    if (tab.kind === "entity") {
      if (tab.id === "new") return tab.title;
      return ents.find((e) => e.id === tab.id)?.name ?? tab.title;
    }
    if (tab.kind === "note") {
      if (tab.id === "new") return tab.title;
      const note = notes.find((n) => n.id === tab.id);
      return note ? note.title || "无标题笔记" : tab.title;
    }
    if ("book" in tab.scope) {
      const outlineId = tab.scope.book.outlineId;
      const bo = (book.bookOutlines ?? []).find((o) => o.id === outlineId);
      return bo ? `总纲 · ${bo.title}` : tab.title;
    }
    if ("volume" in tab.scope) {
      const volumeId = tab.scope.volume.volumeId;
      const vol = book.volumes.find((v) => v.id === volumeId);
      return vol ? `卷纲 · ${vol.title}` : tab.title;
    }
    const chapterId = tab.scope.chapter.chapterId;
    const ch = book.chapters.find((c) => c.id === chapterId);
    return ch ? `章纲 · ${ch.title}` : tab.title;
  }

  function filterAndSyncTabs(book: BookMeta, ents: EntityCard[], notes: NoteItem[]): EditorTab[] {
    const bookId = book.id;
    ensureBookTabsInitialized(bookId);
    const tabs = openTabsByBook.value[bookId];
    const validChapterIds = new Set(book.chapters.map((c) => c.id));
    const validVolumeIds = new Set(book.volumes.map((v) => v.id));
    const validBookOutlineIds = new Set((book.bookOutlines ?? []).map((o) => o.id));
    const validEntityIds = new Set(ents.map((e) => e.id));
    const validNoteIds = new Set(notes.map((n) => n.id));
    const surviving = tabs
      .filter((t) => {
        if (t.kind === "chapter") return validChapterIds.has(t.id);
        if (t.kind === "entity") return t.id === "new" || validEntityIds.has(t.id);
        if (t.kind === "note") return t.id === "new" || validNoteIds.has(t.id);
        if (t.kind === "outline") {
          if ("book" in t.scope) return validBookOutlineIds.has(t.scope.book.outlineId);
          if ("volume" in t.scope) return validVolumeIds.has(t.scope.volume.volumeId);
          return validChapterIds.has(t.scope.chapter.chapterId);
        }
        return true;
      })
      .map((t) => {
        const nextTitle = resolveLiveTabTitle(t, book, ents, notes);
        return nextTitle === t.title ? t : { ...t, title: nextTitle };
      });
    openTabsByBook.value[bookId] = surviving;
    return surviving;
  }

  async function restoreBookTabs(book: BookMeta, ents: EntityCard[], notes: NoteItem[]) {
    const seq = ++tabActionSeq;
    const bookId = book.id;
    const savedActiveKey = activeTabKeyByBook.value[bookId];
    const surviving = filterAndSyncTabs(book, ents, notes);
    const targetTab = surviving.find((t) => t.key === savedActiveKey) ?? surviving[0] ?? null;

    if (targetTab) {
      await activateTabWithSeq(targetTab.key, seq);
    } else {
      // Desktop does not auto-open the first chapter when no prior tab state exists.
      deps.clearActiveChapterState();
      activeTabKeyByBook.value[bookId] = null;
    }
  }

  async function reconcileBookTabsAfterSync(
    book: BookMeta,
    ents: EntityCard[],
    notes: NoteItem[],
    options?: { allowSelectChapter?: boolean },
  ): Promise<{ closedActiveTab: boolean; closedCount: number }> {
    const seq = ++tabActionSeq;
    const bookId = book.id;
    ensureBookTabsInitialized(bookId);
    const prevTabs = openTabsByBook.value[bookId];
    const savedActiveKey = activeTabKeyByBook.value[bookId];
    const surviving = filterAndSyncTabs(book, ents, notes);
    const closedCount = prevTabs.length - surviving.length;
    const activeStillExists =
      savedActiveKey !== null && surviving.some((t) => t.key === savedActiveKey);
    const closedActiveTab = savedActiveKey !== null && !activeStillExists;

    if (!closedActiveTab) {
      return { closedActiveTab: false, closedCount };
    }

    const nextTab = surviving[0] ?? null;
    if (!nextTab) {
      if (options?.allowSelectChapter !== false) {
        deps.clearActiveChapterState();
      }
      activeTabKeyByBook.value[bookId] = null;
      return { closedActiveTab: true, closedCount };
    }

    if (
      options?.allowSelectChapter !== false &&
      nextTab.kind === "chapter" &&
      deps.currentChapterId?.value !== nextTab.id
    ) {
      await deps.selectChapter(nextTab.id);
      if (seq !== tabActionSeq || deps.currentBook.value?.id !== bookId) {
        return { closedActiveTab: true, closedCount };
      }
    }
    activeTabKeyByBook.value[bookId] = nextTab.key;
    return { closedActiveTab: true, closedCount };
  }

  async function openChapterTab(chapterId: string) {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    const ch = deps.currentBook.value.chapters.find((c) => c.id === chapterId);
    if (!ch) return;
    const targetKey = `chapter:${ch.id}`;
    const alreadyActiveSameChapter =
      activeTabKeyByBook.value[bid] === targetKey &&
      deps.currentChapterId?.value === ch.id;
    if (alreadyActiveSameChapter) {
      return;
    }
    const seq = ++tabActionSeq;
    if (activeTabKeyByBook.value[bid] !== targetKey) {
      const ok = await deps.flushAndNotifyLeaveIfDirty();
      if (!ok || seq !== tabActionSeq || deps.currentBook.value?.id !== bid) return;
    }
    if (deps.currentChapterId?.value !== ch.id) {
      await deps.selectChapter(ch.id);
      if (seq !== tabActionSeq || deps.currentBook.value?.id !== bid) return;
    }
    upsertTab({
      key: targetKey,
      kind: "chapter",
      id: ch.id,
      title: ch.title,
    });
  }

  async function openEntityTab(entityId: string) {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    const seq = ++tabActionSeq;
    const ok = await deps.flushAndNotifyLeaveIfDirty();
    if (!ok || seq !== tabActionSeq || deps.currentBook.value?.id !== bid) return;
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
    const bid = deps.currentBook.value.id;
    const seq = ++tabActionSeq;
    const ok = await deps.flushAndNotifyLeaveIfDirty();
    if (!ok || seq !== tabActionSeq || deps.currentBook.value?.id !== bid) return;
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
    const bid = deps.currentBook.value.id;
    const seq = ++tabActionSeq;
    const ok = await deps.flushAndNotifyLeaveIfDirty();
    if (!ok || seq !== tabActionSeq || deps.currentBook.value?.id !== bid) return;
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

  async function activateTabWithSeq(tabKey: string, seq: number) {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    const tab = (openTabsByBook.value[bid] ?? []).find((t) => t.key === tabKey);
    if (!tab) return;

    const prevKey = activeTabKeyByBook.value[bid] ?? null;
    if (prevKey === tabKey && (tab.kind !== "chapter" || deps.currentChapterId?.value === tab.id)) {
      return;
    }
    if (prevKey !== tabKey) {
      const ok = await deps.flushAndNotifyLeaveIfDirty();
      if (!ok || seq !== tabActionSeq || deps.currentBook.value?.id !== bid) return;
    }

    const latestTab = (openTabsByBook.value[bid] ?? []).find((t) => t.key === tabKey);
    if (!latestTab) return;
    if (latestTab.kind === "chapter" && deps.currentChapterId?.value !== latestTab.id) {
      await deps.selectChapter(latestTab.id);
      if (seq !== tabActionSeq || deps.currentBook.value?.id !== bid) return;
    }
    activeTabKeyByBook.value[bid] = tabKey;
  }

  async function activateTab(tabKey: string) {
    const seq = ++tabActionSeq;
    await activateTabWithSeq(tabKey, seq);
  }

  async function closeTab(tabKey: string, options?: { skipFlush?: boolean }) {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    const list = openTabsByBook.value[bid] ?? [];
    if (!list.some((t) => t.key === tabKey)) return;

    const seq = ++tabActionSeq;
    const closingActive = activeTabKeyByBook.value[bid] === tabKey;
    if (closingActive && !options?.skipFlush) {
      const ok = await deps.flushAndNotifyLeaveIfDirty();
      if (!ok || seq !== tabActionSeq || deps.currentBook.value?.id !== bid) return;
    }

    const latestList = openTabsByBook.value[bid] ?? [];
    const latestIdx = latestList.findIndex((t) => t.key === tabKey);
    if (latestIdx === -1) return;
    const stillClosingActive = activeTabKeyByBook.value[bid] === tabKey;
    const nextList = latestList.filter((t) => t.key !== tabKey);

    if (stillClosingActive) {
      if (
        options?.skipFlush &&
        deps.currentChapterId?.value &&
        tabKey === `chapter:${deps.currentChapterId.value}`
      ) {
        // Clear deleted chapter draft state BEFORE switching to the next chapter tab so
        // selectChapter() cannot resurrect the deleted chapter via a leave flush.
        deps.clearActiveChapterState();
      }
      if (nextList.length > 0) {
        const nextTab = nextList[Math.min(latestIdx, nextList.length - 1)];
        if (nextTab.kind === "chapter" && deps.currentChapterId?.value !== nextTab.id) {
          await deps.selectChapter(nextTab.id);
          if (seq !== tabActionSeq || deps.currentBook.value?.id !== bid) return;
        }
        const finalList = (openTabsByBook.value[bid] ?? []).filter((t) => t.key !== tabKey);
        openTabsByBook.value[bid] = finalList;
        activeTabKeyByBook.value[bid] = finalList.some((t) => t.key === nextTab.key)
          ? nextTab.key
          : finalList[0]?.key ?? null;
      } else {
        openTabsByBook.value[bid] = nextList;
        activeTabKeyByBook.value[bid] = null;
        deps.clearActiveChapterState();
      }
    } else {
      openTabsByBook.value[bid] = nextList;
    }
  }

  async function closeOtherTabs(keepKey: string) {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    const list = openTabsByBook.value[bid] ?? [];
    const target = list.find((t) => t.key === keepKey);
    if (!target) return;
    const seq = ++tabActionSeq;
    const switching = activeTabKeyByBook.value[bid] !== keepKey;
    if (switching) {
      const ok = await deps.flushAndNotifyLeaveIfDirty();
      if (!ok || seq !== tabActionSeq || deps.currentBook.value?.id !== bid) return;
      const latestTarget = (openTabsByBook.value[bid] ?? []).find((t) => t.key === keepKey);
      if (!latestTarget) return;
      if (latestTarget.kind === "chapter" && deps.currentChapterId?.value !== latestTarget.id) {
        await deps.selectChapter(latestTarget.id);
        if (seq !== tabActionSeq || deps.currentBook.value?.id !== bid) return;
      }
    }
    const finalTarget = (openTabsByBook.value[bid] ?? []).find((t) => t.key === keepKey);
    if (!finalTarget) return;
    openTabsByBook.value[bid] = [finalTarget];
    activeTabKeyByBook.value[bid] = keepKey;
  }

  async function closeAllTabs() {
    if (!deps.currentBook.value) return;
    const bid = deps.currentBook.value.id;
    const seq = ++tabActionSeq;
    const ok = await deps.flushAndNotifyLeaveIfDirty();
    if (!ok || seq !== tabActionSeq || deps.currentBook.value?.id !== bid) return;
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
    reconcileBookTabsAfterSync,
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
