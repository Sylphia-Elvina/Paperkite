import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { api, isTauriRuntime } from "@/api/tauri";
import { formatErrorMessage } from "@/utils/error";
import { logError } from "@/utils/logger";
import { useUiStore, type LobbyTab } from "@/stores/ui";
import { useBookContentActions } from "@/stores/workspace/useBookContentActions";
import { useCatalogActions } from "@/stores/workspace/useCatalogActions";
import { useChapterDraft } from "@/stores/workspace/useChapterDraft";
import {
  outlineScopeToKey,
  useWorkspaceTabs,
  type EditorTab,
} from "@/stores/workspace/useWorkspaceTabs";
import type {
  AuthorProfileView,
  BookMeta,
  BookStatus,
  EntityCard,
  NoteItem,
  SnapshotMeta,
  TrashConfig,
  TrashItem,
  WorkspaceIndex,
  WorkspaceStatsOverview,
} from "@/types/models";

export { outlineScopeToKey, type EditorTab };

export const useWorkspaceStore = defineStore("workspace", () => {
  const ui = useUiStore();

  const ready = ref(false);
  const loading = ref(false);
  const errorMessage = ref<string | null>(null);
  const toastMessage = ref<string | null>(null);
  const toastAction = ref<{ label: string; onClick: () => void | Promise<void> } | null>(null);

  watch(errorMessage, (msg) => {
    if (msg && msg.trim()) {
      logError("ui", msg);
    }
  });

  const workspace = ref<WorkspaceIndex | null>(null);
  const authorProfile = ref<AuthorProfileView | null>(null);
  const bookCoverUrls = ref<Record<string, string>>({});
  const workspaceStats = ref<WorkspaceStatsOverview | null>(null);

  // Open book tabs in top-left global bar
  const openBookIds = ref<string[]>([]);
  const currentBook = ref<BookMeta | null>(null);

  // Book-scoped collections shared across sub-modules
  const entities = ref<EntityCard[]>([]);
  const bookNotes = ref<NoteItem[]>([]);
  const snapshots = ref<SnapshotMeta[]>([]);
  const trashItems = ref<TrashItem[]>([]);
  const trashConfig = ref<TrashConfig>({ schemaVersion: 1, autoPurgeDays: 30 });

  let toastTimer: number | null = null;
  const mutationListeners = new Set<(kind: "typing" | "leave" | "other") => void>();

  function registerMutationListener(cb: (kind: "typing" | "leave" | "other") => void): () => void {
    mutationListeners.add(cb);
    return () => mutationListeners.delete(cb);
  }

  function notifyMutation(kind: "typing" | "leave" | "other" = "other") {
    for (const cb of mutationListeners) {
      cb(kind);
    }
  }

  function showToast(
    msg: string,
    action?: { label: string; onClick: () => void | Promise<void> } | null,
  ) {
    toastMessage.value = msg;
    toastAction.value = action ?? null;
    if (toastTimer !== null) window.clearTimeout(toastTimer);
    const duration = action ? 5500 : 2600;
    toastTimer = window.setTimeout(() => {
      toastMessage.value = null;
      toastAction.value = null;
    }, duration);
  }

  async function triggerToastAction() {
    const act = toastAction.value;
    if (!act) return;
    toastMessage.value = null;
    toastAction.value = null;
    if (toastTimer !== null) {
      window.clearTimeout(toastTimer);
      toastTimer = null;
    }
    await act.onClick();
  }

  const openBooks = computed(() => {
    const list = workspace.value?.books ?? [];
    const byId = new Map(list.map((b) => [b.id, b]));
    return openBookIds.value
      .map((id) => byId.get(id))
      .filter((b): b is NonNullable<typeof b> => Boolean(b));
  });

  async function refreshBookCovers() {
    if (!isTauriRuntime() || !workspace.value) return;
    const next: Record<string, string> = {};
    await Promise.all(
      workspace.value.books.map(async (b) => {
        if (!b.coverPath) return;
        try {
          const url = await api.readAssetDataUrl(b.coverPath);
          if (url) next[b.id] = url;
        } catch {
          // Ignore individual cover load failures
        }
      }),
    );
    bookCoverUrls.value = next;
  }

  async function refreshWorkspaceStats() {
    if (!isTauriRuntime()) return;
    try {
      workspaceStats.value = await api.getWorkspaceStats();
    } catch {
      // Non-fatal stats refresh
    }
  }

  async function refreshAuthorProfile() {
    if (!isTauriRuntime()) return;
    try {
      authorProfile.value = await api.getAuthorProfile();
    } catch {
      // Non-fatal profile refresh
    }
  }

  async function refreshCurrentBookTree() {
    if (!currentBook.value) return;
    currentBook.value = await api.getBookTree(currentBook.value.id);
    workspace.value = await api.getWorkspace();
  }

  // Domain 1: Active chapter draft, auto-save timers, and word/speed statistics
  const draft = useChapterDraft({
    workspace,
    currentBook,
    snapshots,
    errorMessage,
    notifyMutation,
  });

  // Domain 2: Book entities, notes, snapshots, and trash
  // Note: tab callbacks are wired via forward closures so tabs and content actions stay cleanly decoupled.
  const contentActions = useBookContentActions({
    workspace,
    currentBook,
    currentChapterId: draft.currentChapterId,
    chapterContent: draft.chapterContent,
    entities,
    bookNotes,
    snapshots,
    trashItems,
    trashConfig,
    flushPendingSaves: draft.flushPendingSaves,
    refreshCurrentBookTree,
    refreshBookCovers,
    replaceTabKey: (oldKey, nextTab) => tabs.replaceTabKey(oldKey, nextTab),
    updateTabTitle: (tabKey, title) => tabs.updateTabTitle(tabKey, title),
    closeTab: (tabKey) => tabs.closeTab(tabKey),
    showToast,
    notifyMutation,
  });

  // Domain 3: Per-book unified document tabs
  const tabs = useWorkspaceTabs({
    currentBook,
    entityById: contentActions.entityById,
    bookNotes,
    flushAndNotifyLeaveIfDirty: draft.flushAndNotifyLeaveIfDirty,
    selectChapter: draft.selectChapter,
    clearActiveChapterState: draft.clearActiveChapterState,
  });

  // Domain 4: Catalog tree ordering, numbering overrides, and volume/chapter CRUD
  const catalog = useCatalogActions({
    workspace,
    currentBook,
    trashItems,
    getGlobalNumbering: () => ui.numbering,
    flushPendingSaves: draft.flushPendingSaves,
    refreshCurrentBookTree,
    openChapterTab: tabs.openChapterTab,
    closeTab: tabs.closeTab,
    updateTabTitle: tabs.updateTabTitle,
    showToast,
    notifyMutation,
  });

  async function saveAuthorProfile(params: {
    nickname: string;
    bio: string;
    avatarDataUrl?: string | null;
    clearAvatar?: boolean;
  }) {
    const saved = await api.saveAuthorProfile(params);
    authorProfile.value = saved;
    showToast("作者资料已保存");
    notifyMutation();
    return saved;
  }

  async function setBookCover(
    bookId: string,
    coverDataUrl?: string | null,
    clearCover = false,
  ) {
    await api.setBookCover({ bookId, coverDataUrl, clearCover });
    workspace.value = await api.getWorkspace();
    await refreshBookCovers();
    showToast(clearCover ? "已恢复默认封面" : "书籍封面已更新");
    notifyMutation();
  }

  async function reorderBooks(bookIds: string[]) {
    workspace.value = await api.reorderBooks(bookIds);
    notifyMutation();
  }

  async function init() {
    if (!isTauriRuntime()) {
      ready.value = true;
      return;
    }
    loading.value = true;
    errorMessage.value = null;
    try {
      const [ws, profile, trash, tCfg, stats] = await Promise.all([
        api.getWorkspace(),
        api.getAuthorProfile(),
        api.listTrash(),
        api.getTrashConfig(),
        api.getWorkspaceStats(),
      ]);
      workspace.value = ws;
      authorProfile.value = profile;
      trashItems.value = trash;
      trashConfig.value = tCfg;
      workspaceStats.value = stats;
      await refreshBookCovers();
      ui.surface = "lobby";
      ui.lobbyTab = "books";
      ready.value = true;
    } catch (err) {
      errorMessage.value = formatErrorMessage(err);
    } finally {
      loading.value = false;
    }
  }

  async function reloadAfterSync() {
    if (!isTauriRuntime()) return;
    try {
      const [ws, profile, trash, tCfg, stats] = await Promise.all([
        api.getWorkspace(),
        api.getAuthorProfile(),
        api.listTrash(),
        api.getTrashConfig(),
        api.getWorkspaceStats(),
      ]);
      workspace.value = ws;
      authorProfile.value = profile;
      trashItems.value = trash;
      trashConfig.value = tCfg;
      workspaceStats.value = stats;
      await refreshBookCovers();

      const existingIds = new Set(ws.books.map((b) => b.id));
      openBookIds.value = openBookIds.value.filter((id) => existingIds.has(id));

      if (currentBook.value && existingIds.has(currentBook.value.id)) {
        const bid = currentBook.value.id;
        const [book, ents, notes, bStats] = await Promise.all([
          api.getBookTree(bid),
          api.listEntities(bid),
          api.listNotes("book", bid),
          api.getDailyStats(bid),
        ]);
        currentBook.value = book;
        entities.value = ents;
        bookNotes.value = notes;
        draft.applyDailyStats(bStats);

        if (
          draft.currentChapterId.value &&
          book.chapters.some((c) => c.id === draft.currentChapterId.value)
        ) {
          const cid = draft.currentChapterId.value;
          const [chDoc, outlineDoc, snapList] = await Promise.all([
            api.readChapter(bid, cid),
            api.readOutline(bid, { chapter: { chapterId: cid } }),
            api.listSnapshots(bid, cid),
          ]);
          if (draft.saveState.value === "saved") {
            draft.chapterContent.value = chDoc.content;
          }
          if (draft.outlineSaveState.value === "saved") {
            draft.chapterOutline.value = outlineDoc.content;
          }
          snapshots.value = snapList;
        }
      } else if (ui.surface === "book") {
        currentBook.value = null;
        draft.currentChapterId.value = null;
        ui.surface = "lobby";
      }
    } catch (err) {
      errorMessage.value = formatErrorMessage(err);
    }
  }

  async function goToLobby(tab?: LobbyTab) {
    if (ui.surface === "book") {
      await draft.flushAndNotifyLeaveIfDirty();
    }
    if (tab) {
      ui.lobbyTab = tab;
    }
    if (ui.isMobileViewport) {
      draft.clearActiveChapterState();
      ui.leaveMobileBookToLobby();
    } else {
      ui.navDirection = "none";
      ui.surface = "lobby";
    }
    if (ui.lobbyTab === "stats") {
      void refreshWorkspaceStats();
    }
  }

  async function openBookInTab(bookId: string) {
    if (ui.isMobileViewport) {
      // Mobile never preserves previously opened chapters; always land on the book hub page.
      await selectBook(bookId, false);
      ui.enterMobileBookHub();
      return;
    }
    if (!openBookIds.value.includes(bookId)) {
      openBookIds.value = [...openBookIds.value, bookId];
    }
    ui.navDirection = "none";
    ui.surface = "book";
    if (currentBook.value?.id !== bookId) {
      await selectBook(bookId, true);
    }
  }

  async function refreshBookNotes() {
    if (!currentBook.value) return;
    bookNotes.value = await api.listNotes("book", currentBook.value.id);
  }

  async function refreshEntities() {
    if (!currentBook.value) return;
    entities.value = await api.listEntities(currentBook.value.id);
  }

  async function openMobileChapter(
    chapterId: string,
    returnToDetail: import("@/stores/ui").MobileLeftDetail | null = null,
    push = false,
  ) {
    if (!currentBook.value) return;
    const ch = currentBook.value.chapters.find((c) => c.id === chapterId);
    if (!ch) return;
    await draft.flushAndNotifyLeaveIfDirty();
    await draft.selectChapter(ch.id);
    if (push) {
      ui.pushMobilePage({ page: "chapter", chapterId: ch.id });
    } else {
      ui.openMobileChapterPage(returnToDetail, ch.id);
    }
  }

  async function exitMobileChapterToHub() {
    await draft.flushAndNotifyLeaveIfDirty();
    const prev = ui.backFromMobileChapter();
    if (prev?.page === "chapter" && prev.chapterId) {
      await draft.selectChapter(prev.chapterId);
    } else {
      draft.clearActiveChapterState();
    }
  }

  async function popMobileWorkspacePage() {
    if (ui.mobileBookPage === "chapter") {
      await exitMobileChapterToHub();
      return;
    }
    const prev = ui.popMobilePage();
    if (prev?.page === "chapter" && prev.chapterId) {
      if (draft.currentChapterId.value !== prev.chapterId) {
        await draft.selectChapter(prev.chapterId);
      }
    }
  }

  async function closeBookTab(bookId: string) {
    const isActive = ui.surface === "book" && currentBook.value?.id === bookId;
    if (isActive) {
      await draft.flushAndNotifyLeaveIfDirty();
    }
    const idx = openBookIds.value.indexOf(bookId);
    if (idx === -1) return;
    const nextIds = openBookIds.value.filter((id) => id !== bookId);
    openBookIds.value = nextIds;

    if (isActive) {
      if (nextIds.length > 0) {
        const nextBookId = nextIds[Math.min(idx, nextIds.length - 1)];
        await selectBook(nextBookId);
      } else {
        currentBook.value = null;
        draft.clearActiveChapterState();
        entities.value = [];
        bookNotes.value = [];
        ui.surface = "lobby";
      }
    }
  }

  async function closeOtherBookTabs(keepBookId: string) {
    if (!openBookIds.value.includes(keepBookId)) return;
    const staying = ui.surface === "book" && currentBook.value?.id === keepBookId;
    if (!staying && ui.surface === "book") {
      await draft.flushAndNotifyLeaveIfDirty();
    }
    openBookIds.value = [keepBookId];
    if (!staying && ui.surface === "book") {
      await selectBook(keepBookId);
    }
  }

  async function closeAllBookTabs() {
    if (ui.surface === "book") {
      await draft.flushAndNotifyLeaveIfDirty();
    }
    openBookIds.value = [];
    currentBook.value = null;
    draft.clearActiveChapterState();
    entities.value = [];
    bookNotes.value = [];
    ui.surface = "lobby";
  }

  const orderedBookOutlines = computed(() => {
    if (!currentBook.value) return [];
    return [...(currentBook.value.bookOutlines ?? [])].sort((a, b) => a.order - b.order);
  });

  async function createBookOutline(title: string) {
    if (!currentBook.value) return null;
    const created = await api.createBookOutline(currentBook.value.id, title);
    await refreshCurrentBookTree();
    showToast(`已新建总纲「${created.title}」`);
    notifyMutation();
    return created;
  }

  async function renameBookOutline(outlineId: string, title: string) {
    if (!currentBook.value) return null;
    const updated = await api.updateBookOutline(currentBook.value.id, outlineId, title);
    await refreshCurrentBookTree();
    tabs.updateTabTitle(`outline:book:${outlineId}`, `总纲 · ${updated.title}`);
    notifyMutation();
    return updated;
  }

  async function deleteBookOutline(outlineId: string) {
    if (!currentBook.value) return;
    currentBook.value = await api.deleteBookOutline(currentBook.value.id, outlineId);
    await tabs.closeTab(`outline:book:${outlineId}`);
    showToast("已删除总纲");
    notifyMutation();
  }

  async function batchDeleteBookOutlines(outlineIds: string[]) {
    if (!currentBook.value || outlineIds.length === 0) return;
    const bookId = currentBook.value.id;
    for (const id of outlineIds) {
      currentBook.value = await api.deleteBookOutline(bookId, id);
      await tabs.closeTab(`outline:book:${id}`);
    }
    showToast(`已删除 ${outlineIds.length} 份总纲`);
    notifyMutation();
  }

  async function batchClearOutlines(scopes: import("@/types/models").OutlineScope[]) {
    if (!currentBook.value || scopes.length === 0) return;
    const bookId = currentBook.value.id;
    for (const scope of scopes) {
      await api.saveOutline(bookId, scope, "");
      if ("chapter" in scope && draft.currentChapterId.value === scope.chapter.chapterId) {
        draft.chapterOutline.value = "";
      }
    }
    showToast(`已清空 ${scopes.length} 篇大纲内容`);
    notifyMutation();
  }

  async function reorderBookOutlines(outlineIds: string[]) {
    if (!currentBook.value) return;
    const prev = [...(currentBook.value.bookOutlines ?? [])];
    const byId = new Map(prev.map((o) => [o.id, o]));
    const optimistic = [];
    for (const id of outlineIds) {
      const item = byId.get(id);
      if (item) {
        optimistic.push({ ...item, order: optimistic.length });
        byId.delete(id);
      }
    }
    for (const rest of byId.values()) {
      optimistic.push({ ...rest, order: optimistic.length });
    }
    currentBook.value = { ...currentBook.value, bookOutlines: optimistic };
    try {
      const next = await api.reorderBookOutlines(currentBook.value.id, outlineIds);
      if (currentBook.value) {
        currentBook.value = { ...currentBook.value, bookOutlines: next };
      }
      notifyMutation();
    } catch (err) {
      if (currentBook.value) {
        currentBook.value = { ...currentBook.value, bookOutlines: prev };
      }
      throw err;
    }
  }

  async function saveTagOrder(kind: "entity" | "note", order: string[]) {
    if (!currentBook.value) return;
    const updated = await api.updateBook(
      kind === "entity"
        ? { bookId: currentBook.value.id, entityTagOrder: order }
        : { bookId: currentBook.value.id, noteTagOrder: order },
    );
    currentBook.value = updated;
    notifyMutation();
  }

  async function deleteTagAcrossItems(kind: "entity" | "note", tag: string) {
    if (!currentBook.value) return;
    const bid = currentBook.value.id;
    if (kind === "entity") {
      const affected = entities.value.filter((e) => e.tags.includes(tag));
      for (const card of affected) {
        await api.saveEntity(bid, {
          id: card.id,
          name: card.name,
          icon: card.icon,
          aliases: card.aliases,
          highlightEnabled: card.highlightEnabled,
          colorToken: card.colorToken,
          summaryFields: card.summaryFields,
          detailMarkdown: card.detailMarkdown,
          tags: card.tags.filter((t) => t !== tag),
          extensions: card.extensions,
        });
      }
      entities.value = await api.listEntities(bid);
      const nextOrder = (currentBook.value.entityTagOrder ?? []).filter((t) => t !== tag);
      await saveTagOrder("entity", nextOrder);
    } else {
      const affected = bookNotes.value.filter((n) => n.tags.includes(tag));
      for (const note of affected) {
        await api.saveNote({
          id: note.id,
          scope: "book",
          bookId: bid,
          title: note.title,
          tags: note.tags.filter((t) => t !== tag),
          content: note.content,
          extensions: note.extensions,
        });
      }
      bookNotes.value = await api.listNotes("book", bid);
      const nextOrder = (currentBook.value.noteTagOrder ?? []).filter((t) => t !== tag);
      await saveTagOrder("note", nextOrder);
    }
    showToast(`已删除标签「${tag}」`);
    notifyMutation();
  }

  async function selectBook(bookId: string, restoreDesktopTabs = !ui.isMobileViewport) {
    const leavingBook = currentBook.value !== null && currentBook.value.id !== bookId;
    if (leavingBook) {
      await draft.flushAndNotifyLeaveIfDirty();
    } else {
      await draft.flushPendingSaves();
    }

    const [book, ents, notes, stats] = await Promise.all([
      api.getBookTree(bookId),
      api.listEntities(bookId),
      api.listNotes("book", bookId),
      api.getDailyStats(bookId),
    ]);
    currentBook.value = book;
    entities.value = ents;
    bookNotes.value = notes;
    draft.applyDailyStats(stats);

    if (!restoreDesktopTabs) {
      draft.clearActiveChapterState();
      return;
    }

    await tabs.restoreBookTabs(book, ents, notes);
  }

  async function createBook(title: string, summary = "", openImmediately = false) {
    await draft.flushPendingSaves();
    const book = await api.createBook(title, "", summary);
    workspace.value = await api.getWorkspace();
    if (openImmediately) {
      await openBookInTab(book.id);
    }
    showToast(`已创建作品《${book.title}》`);
    notifyMutation();
    return book;
  }

  async function updateBookMeta(params: {
    bookId: string;
    title?: string;
    author?: string;
    summary?: string;
    status?: BookStatus;
  }) {
    const updated = await api.updateBook(params);
    if (currentBook.value?.id === params.bookId) {
      currentBook.value = updated;
    }
    workspace.value = await api.getWorkspace();
    showToast("作品信息已更新");
    notifyMutation();
    return updated;
  }

  async function updateCurrentBook(params: {
    title?: string;
    author?: string;
    summary?: string;
    status?: BookStatus;
  }) {
    if (!currentBook.value) return;
    await updateBookMeta({ bookId: currentBook.value.id, ...params });
  }

  async function deleteBook(bookId: string) {
    await draft.flushPendingSaves();
    await api.deleteBook(bookId);
    workspace.value = await api.getWorkspace();
    trashItems.value = await api.listTrash();
    await closeBookTab(bookId);
    showToast("作品已移入回收站");
    notifyMutation();
  }

  return {
    ready,
    loading,
    errorMessage,
    toastMessage,
    toastAction,
    workspace,
    authorProfile,
    bookCoverUrls,
    workspaceStats,
    openBookIds,
    openBooks,
    currentBook,
    currentBookTabs: tabs.currentBookTabs,
    activeTabKey: tabs.activeTabKey,
    activeTab: tabs.activeTab,
    currentChapterId: draft.currentChapterId,
    currentChapter: draft.currentChapter,
    chapterContent: draft.chapterContent,
    chapterOutline: draft.chapterOutline,
    saveState: draft.saveState,
    outlineSaveState: draft.outlineSaveState,
    dailyStats: draft.dailyStats,
    todayNetWords: draft.todayNetWords,
    todayActiveSeconds: draft.todayActiveSeconds,
    todaySpeed: draft.todaySpeed,
    currentChapterWords: draft.currentChapterWords,
    totalBookWords: draft.totalBookWords,
    totalWorkspaceWords: draft.totalWorkspaceWords,
    entities,
    entityMatcher: contentActions.entityMatcher,
    entityById: contentActions.entityById,
    mentionedEntitiesInCurrentChapter: contentActions.mentionedEntitiesInCurrentChapter,
    bookNotes,
    snapshots,
    trashItems,
    trashConfig,
    rootChapters: catalog.rootChapters,
    orderedVolumes: catalog.orderedVolumes,
    orderedBookOutlines,
    chaptersInVolume: catalog.chaptersInVolume,
    currentBookNumberingOverride: catalog.currentBookNumberingOverride,
    effectiveNumberingConfig: catalog.effectiveNumberingConfig,
    getNextVolumeTitlePrefix: catalog.getNextVolumeTitlePrefix,
    getNextChapterTitlePrefix: catalog.getNextChapterTitlePrefix,
    saveBookNumberingOverride: catalog.saveBookNumberingOverride,
    applyCatalogReorder: catalog.applyCatalogReorder,
    sortCatalogByOrdinal: catalog.sortCatalogByOrdinal,
    previewCatalogRenumber: catalog.previewCatalogRenumber,
    applyCatalogRenumber: catalog.applyCatalogRenumber,
    showToast,
    triggerToastAction,
    registerMutationListener,
    notifyMutation,
    stopActivityTimer: draft.stopActivityTimer,
    init,
    reloadAfterSync,
    flushPendingSaves: draft.flushPendingSaves,
    refreshBookCovers,
    refreshWorkspaceStats,
    refreshAuthorProfile,
    saveAuthorProfile,
    setBookCover,
    reorderBooks,
    goToLobby,
    openBookInTab,
    openMobileChapter,
    exitMobileChapterToHub,
    popMobileWorkspacePage,
    refreshBookNotes,
    refreshEntities,
    closeBookTab,
    closeOtherBookTabs,
    closeAllBookTabs,
    selectBook,
    openChapterTab: tabs.openChapterTab,
    openEntityTab: tabs.openEntityTab,
    openOutlineTab: tabs.openOutlineTab,
    openNoteTab: tabs.openNoteTab,
    activateTab: tabs.activateTab,
    closeTab: tabs.closeTab,
    closeOtherTabs: tabs.closeOtherTabs,
    closeAllTabs: tabs.closeAllTabs,
    createBookOutline,
    renameBookOutline,
    deleteBookOutline,
    batchDeleteBookOutlines,
    batchClearOutlines,
    reorderBookOutlines,
    saveTagOrder,
    deleteTagAcrossItems,
    createBook,
    updateBookMeta,
    updateCurrentBook,
    deleteBook,
    refreshCurrentBookTree,
    selectChapter: draft.selectChapter,
    updateChapterDraft: draft.updateChapterDraft,
    saveCurrentChapterNow: draft.saveCurrentChapterNow,
    updateChapterOutlineDraft: draft.updateChapterOutlineDraft,
    saveCurrentOutlineNow: draft.saveCurrentOutlineNow,
    syncChapterOutlineFromTab: draft.syncChapterOutlineFromTab,
    createVolume: catalog.createVolume,
    toggleVolumeCollapse: catalog.toggleVolumeCollapse,
    renameVolume: catalog.renameVolume,
    deleteVolume: catalog.deleteVolume,
    createChapter: catalog.createChapter,
    renameChapter: catalog.renameChapter,
    moveChapterOrder: catalog.moveChapterOrder,
    moveChapterToVolume: catalog.moveChapterToVolume,
    moveVolumeOrder: catalog.moveVolumeOrder,
    deleteChapter: catalog.deleteChapter,
    batchMoveChaptersToVolume: catalog.batchMoveChaptersToVolume,
    batchDeleteChapters: catalog.batchDeleteChapters,
    saveEntity: contentActions.saveEntity,
    reorderEntities: contentActions.reorderEntities,
    deleteEntity: contentActions.deleteEntity,
    batchDeleteEntities: contentActions.batchDeleteEntities,
    batchUpdateEntityTags: contentActions.batchUpdateEntityTags,
    saveNote: contentActions.saveNote,
    reorderNotes: contentActions.reorderNotes,
    deleteNote: contentActions.deleteNote,
    batchDeleteNotes: contentActions.batchDeleteNotes,
    batchUpdateNoteTags: contentActions.batchUpdateNoteTags,
    createManualSnapshot: contentActions.createManualSnapshot,
    restoreSnapshot: contentActions.restoreSnapshot,
    refreshTrash: contentActions.refreshTrash,
    updateTrashConfig: contentActions.updateTrashConfig,
    restoreTrashItem: contentActions.restoreTrashItem,
    purgeTrashItem: contentActions.purgeTrashItem,
    emptyTrash: contentActions.emptyTrash,
  };
});
