import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { api, isTauriRuntime } from "@/api/tauri";
import type { AutoSaveController } from "@/composables/useAutoSaveController";
import { formatErrorMessage } from "@/utils/error";
import { logError } from "@/utils/logger";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useUiStore, type LobbyTab } from "@/stores/ui";
import { useBookContentActions } from "@/stores/workspace/useBookContentActions";
import { useCatalogActions } from "@/stores/workspace/useCatalogActions";
import { useChapterDraft } from "@/stores/workspace/useChapterDraft";
import { useOutlineAndTagActions } from "@/stores/workspace/useOutlineAndTagActions";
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

export interface PendingSaveFlusherOptions {
  getDocKey?: () => string | null;
  isDirty?: () => boolean;
  onSuspend?: () => void;
  onAbandon?: () => void;
  waitForInFlight?: () => Promise<void>;
  onResume?: () => void;
}

export type AutoSaveControllerLike = Pick<
  AutoSaveController,
  "flush" | "hasPending" | "suspend" | "reset" | "waitForInFlight" | "resume"
>;

export interface RegisterAutoSaveControllerOptions {
  getDocKey: () => string | null;
  flush?: () => Promise<boolean>;
  onAbandon?: () => void;
  canResume?: () => boolean;
}

export type RegisterAutoSaveControllerFn = (
  controller: AutoSaveControllerLike,
  options: RegisterAutoSaveControllerOptions,
) => () => void;

interface PendingSaveFlusherEntry extends PendingSaveFlusherOptions {
  flusher: () => Promise<boolean>;
}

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
  const statsLoading = ref(false);
  const statsError = ref<string | null>(null);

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
  let bookLoadSeq = 0;
  let coverRefreshSeq = 0;
  let reloadSeq = 0;
  let statsRefreshSeq = 0;
  let pendingStatsPromise: Promise<void> | null = null;
  let mobileNavBusy = false;
  const mutationListeners = new Set<(kind: "typing" | "leave" | "other") => void>();
  const editorInputFlushers = new Set<{
    flusher: () => void;
    getDocKey?: () => string | null;
  }>();
  const pendingSaveFlushers = new Set<PendingSaveFlusherEntry>();
  const inFlightBackgroundSaves = new Set<Promise<boolean>>();

  function registerEditorInputFlusher(
    flusher: () => void,
    options?: { getDocKey?: () => string | null },
  ): () => void {
    const entry = { flusher, getDocKey: options?.getDocKey };
    editorInputFlushers.add(entry);
    return () => editorInputFlushers.delete(entry);
  }

  function flushEditorInputBuffers(excludeSet?: Set<string> | null) {
    for (const entry of editorInputFlushers) {
      if (excludeSet) {
        const key = entry.getDocKey?.();
        if (key && excludeSet.has(key)) continue;
      }
      try {
        entry.flusher();
      } catch {
        // Ignore individual editor buffer flush errors so remaining editors still sync
      }
    }
  }

  function registerPendingSaveFlusher(
    flusher: () => Promise<boolean>,
    options?: PendingSaveFlusherOptions,
  ): () => void {
    const entry: PendingSaveFlusherEntry = { flusher, ...options };
    pendingSaveFlushers.add(entry);
    return () => pendingSaveFlushers.delete(entry);
  }

  function registerAutoSaveController(
    controller: AutoSaveControllerLike,
    options: RegisterAutoSaveControllerOptions,
  ): () => void {
    return registerPendingSaveFlusher(options.flush ?? (() => controller.flush()), {
      getDocKey: options.getDocKey,
      isDirty: () => controller.hasPending(),
      onSuspend: () => controller.suspend(),
      onAbandon: () => {
        options.onAbandon?.();
        controller.reset("saved");
      },
      waitForInFlight: () => controller.waitForInFlight(),
      onResume: () => {
        if (options.canResume ? options.canResume() : true) {
          controller.resume();
        }
      },
    });
  }

  function suspendPendingSaves(docKeys: Iterable<string>) {
    const keySet = new Set(docKeys);
    if (keySet.size === 0) return;
    for (const entry of pendingSaveFlushers) {
      const key = entry.getDocKey?.();
      if (key && keySet.has(key)) {
        entry.onSuspend?.();
      }
    }
  }

  function abandonPendingSaves(docKeys: Iterable<string>) {
    const keySet = new Set(docKeys);
    if (keySet.size === 0) return;
    for (const entry of pendingSaveFlushers) {
      const key = entry.getDocKey?.();
      if (key && keySet.has(key)) {
        entry.onAbandon?.();
      }
    }
  }

  async function awaitInFlightPendingSaves(docKeys: Iterable<string>): Promise<void> {
    const keySet = new Set(docKeys);
    if (keySet.size === 0) return;
    const waits: Array<Promise<void>> = [];
    for (const entry of pendingSaveFlushers) {
      const key = entry.getDocKey?.();
      if (key && keySet.has(key) && entry.waitForInFlight) {
        waits.push(Promise.resolve().then(() => entry.waitForInFlight!()).catch(() => {}));
      }
    }
    if (waits.length > 0) {
      await Promise.all(waits);
    }
  }

  function resumePendingSaves(docKeys: Iterable<string>) {
    const keySet = new Set(docKeys);
    if (keySet.size === 0) return;
    for (const entry of pendingSaveFlushers) {
      const key = entry.getDocKey?.();
      if (key && keySet.has(key)) {
        entry.onResume?.();
      }
    }
  }

  function isDocPendingSave(docKey: string): boolean {
    for (const entry of pendingSaveFlushers) {
      if (entry.getDocKey?.() === docKey && entry.isDirty?.()) {
        return true;
      }
    }
    return false;
  }

  function trackPendingBackgroundSave(promise: Promise<boolean>): Promise<boolean> {
    const tracked = Promise.resolve(promise).catch(() => false);
    inFlightBackgroundSaves.add(tracked);
    void tracked.finally(() => {
      inFlightBackgroundSaves.delete(tracked);
    });
    return tracked;
  }

  function registerMutationListener(cb: (kind: "typing" | "leave" | "other") => void): () => void {
    mutationListeners.add(cb);
    return () => mutationListeners.delete(cb);
  }

  function notifyMutation(kind: "typing" | "leave" | "other" = "other") {
    for (const cb of mutationListeners) {
      cb(kind);
    }
  }

  function setError(err: unknown) {
    errorMessage.value = formatErrorMessage(err);
  }

  function clearError() {
    errorMessage.value = null;
  }

  function setSnapshots(list: SnapshotMeta[]) {
    snapshots.value = list;
  }

  async function refreshWorkspace() {
    if (!isTauriRuntime()) return;
    workspace.value = await api.getWorkspace();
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
    const seq = ++coverRefreshSeq;
    const books = workspace.value.books;
    const next: Record<string, string> = {};
    await Promise.all(
      books.map(async (b) => {
        if (!b.coverPath) return;
        try {
          const url = await api.readAssetDataUrl(b.coverPath);
          if (url) next[b.id] = url;
        } catch {
          // Ignore individual cover load failures
        }
      }),
    );
    if (seq !== coverRefreshSeq) return;
    bookCoverUrls.value = next;
  }

  async function refreshWorkspaceStats(force = false): Promise<void> {
    if (!isTauriRuntime()) return;
    if (pendingStatsPromise && !force) {
      return pendingStatsPromise;
    }
    const seq = ++statsRefreshSeq;
    statsLoading.value = true;
    statsError.value = null;
    const promise = (async () => {
      try {
        const next = await api.getWorkspaceStats();
        if (seq !== statsRefreshSeq) return;
        workspaceStats.value = next;
        statsError.value = null;
      } catch (err) {
        if (seq !== statsRefreshSeq) return;
        statsError.value = formatErrorMessage(err);
      } finally {
        if (seq === statsRefreshSeq) {
          statsLoading.value = false;
          pendingStatsPromise = null;
        }
      }
    })();
    pendingStatsPromise = promise;
    return promise;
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
    registerAutoSaveController,
  });

  async function flushPendingSaves(options?: {
    excludeDocKeys?: Iterable<string>;
  }): Promise<boolean> {
    const excludeSet = options?.excludeDocKeys ? new Set(options.excludeDocKeys) : null;
    // First synchronously drain debounced editor buffers into Vue/auto-save controllers
    flushEditorInputBuffers(excludeSet);
    const flusherTasks = Array.from(pendingSaveFlushers)
      .filter((entry) => {
        if (!excludeSet) return true;
        const key = entry.getDocKey?.();
        return !key || !excludeSet.has(key);
      })
      .map((entry) =>
        Promise.resolve()
          .then(() => entry.flusher())
          .catch(() => false),
      );
    const tasks: Array<Promise<boolean>> = [
      ...flusherTasks,
      ...Array.from(inFlightBackgroundSaves),
    ];
    const results = await Promise.all(tasks);
    return results.every(Boolean);
  }

  async function flushAllAndNotifyLeaveIfDirty(): Promise<boolean> {
    // Synchronously flush editor buffers before checking leave dirty state
    flushEditorInputBuffers();
    const hadChapterLeaveDirty = draft.hasDirtySinceLeave();
    const tasks: Array<Promise<boolean>> = [
      ...Array.from(pendingSaveFlushers).map((entry) =>
        Promise.resolve()
          .then(() => entry.flusher())
          .catch(() => false),
      ),
      ...Array.from(inFlightBackgroundSaves),
    ];
    const results = await Promise.all(tasks);
    const ok = results.every(Boolean);
    if (ok && hadChapterLeaveDirty) {
      draft.markLeaveSynced();
      notifyMutation("leave");
    }
    return ok;
  }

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
    flushPendingSaves,
    suspendPendingSaves,
    abandonPendingSaves,
    awaitInFlightPendingSaves,
    resumePendingSaves,
    applyRestoredChapterContent: draft.applyRestoredChapterContent,
    refreshCurrentBookTree,
    refreshBookCovers,
    replaceTabKey: (oldKey, nextTab) => tabs.replaceTabKey(oldKey, nextTab),
    updateTabTitle: (tabKey, title) => tabs.updateTabTitle(tabKey, title),
    closeTab: (tabKey, options) => tabs.closeTab(tabKey, options),
    showToast,
    notifyMutation,
  });

  // Domain 3: Per-book unified document tabs
  const tabs = useWorkspaceTabs({
    currentBook,
    currentChapterId: draft.currentChapterId,
    entityById: contentActions.entityById,
    bookNotes,
    flushAndNotifyLeaveIfDirty: flushAllAndNotifyLeaveIfDirty,
    selectChapter: draft.selectChapter,
    clearActiveChapterState: draft.clearActiveChapterState,
  });

  // Domain 4: Catalog tree ordering, numbering overrides, and volume/chapter CRUD
  const catalog = useCatalogActions({
    workspace,
    currentBook,
    trashItems,
    getGlobalNumbering: () => ui.numbering,
    flushPendingSaves,
    suspendPendingSaves,
    abandonPendingSaves,
    awaitInFlightPendingSaves,
    resumePendingSaves,
    refreshCurrentBookTree,
    openChapterTab: tabs.openChapterTab,
    closeTab: tabs.closeTab,
    updateTabTitle: tabs.updateTabTitle,
    showToast,
    notifyMutation,
  });

  // Domain 5: Book outlines CRUD/batch/reorder and entity/note tag ordering & deletion
  const outlineAndTag = useOutlineAndTagActions({
    currentBook,
    entities,
    bookNotes,
    currentChapterId: draft.currentChapterId,
    flushPendingSaves,
    suspendPendingSaves,
    abandonPendingSaves,
    awaitInFlightPendingSaves,
    resumePendingSaves,
    syncChapterOutlineFromTab: draft.syncChapterOutlineFromTab,
    onOutlineCleared: (targetId) => useModalLauncherStore().notifyOutlineRestored(targetId),
    onOutlinesCleared: () => useModalLauncherStore().notifyAllOutlinesUpdated(),
    refreshCurrentBookTree,
    updateTabTitle: tabs.updateTabTitle,
    closeTab: tabs.closeTab,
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
      statsError.value = null;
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
    flushEditorInputBuffers();
    const seq = ++reloadSeq;
    try {
      const [ws, profile, trash, tCfg, stats] = await Promise.all([
        api.getWorkspace(),
        api.getAuthorProfile(),
        api.listTrash(),
        api.getTrashConfig(),
        api.getWorkspaceStats(),
      ]);
      if (seq !== reloadSeq) return;
      workspace.value = ws;
      authorProfile.value = profile;
      trashItems.value = trash;
      trashConfig.value = tCfg;
      workspaceStats.value = stats;
      statsError.value = null;
      await refreshBookCovers();
      if (seq !== reloadSeq) return;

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
        if (seq !== reloadSeq || currentBook.value?.id !== bid) return;
        currentBook.value = book;
        entities.value = ents;
        bookNotes.value = notes;
        draft.applyDailyStats(bStats);

        if (draft.currentChapterId.value) {
          const cid = draft.currentChapterId.value;
          if (book.chapters.some((c) => c.id === cid)) {
            flushEditorInputBuffers();
            const wasChapterClean = draft.saveState.value === "saved";
            const chapterVerBefore = draft.chapterEditVersion.value;
            const [chDoc, outlineDoc, snapList] = await Promise.all([
              api.readChapter(bid, cid),
              api.readOutline(bid, { chapter: { chapterId: cid } }),
              api.listSnapshots(bid, cid),
            ]);
            if (seq !== reloadSeq || currentBook.value?.id !== bid || draft.currentChapterId.value !== cid) {
              return;
            }
            flushEditorInputBuffers();
            if (
              wasChapterClean &&
              draft.saveState.value === "saved" &&
              draft.chapterEditVersion.value === chapterVerBefore
            ) {
              draft.chapterContent.value = chDoc.content;
            }
            if (!isDocPendingSave(`outline:chap:${cid}`)) {
              draft.chapterOutline.value = outlineDoc.content;
            }
            snapshots.value = snapList;
          } else {
            draft.clearActiveChapterState();
          }
        }
        const tabSyncResult = await tabs.reconcileBookTabsAfterSync(book, ents, notes, {
          allowSelectChapter: !ui.isMobileViewport,
        });
        if (seq !== reloadSeq || currentBook.value?.id !== bid) return;
        if (!ui.isMobileViewport && tabSyncResult.closedActiveTab) {
          showToast("当前打开的文档已在云端删除");
        }
        const mobileSyncResult = ui.reconcileMobilePagesAfterSync(book, ents, notes);
        if (ui.isMobileViewport && mobileSyncResult.clearedTop) {
          draft.clearActiveChapterState();
          showToast("当前查看的文档已在云端删除，已返回书籍主页");
        } else if (
          ui.isMobileViewport &&
          ui.mobileLeftDrawerOpen &&
          mobileSyncResult.clearedDrawerDetail
        ) {
          showToast("当前查看的参考文档已在云端删除");
        }
        const launcher = useModalLauncherStore();
        launcher.notifyAllChaptersUpdated();
        launcher.notifyAllOutlinesUpdated();
        launcher.notifyAllNotesUpdated();
        launcher.notifyEntityRestored("*");
      } else if (ui.surface === "book") {
        currentBook.value = null;
        draft.clearActiveChapterState();
        entities.value = [];
        bookNotes.value = [];
        snapshots.value = [];
        if (ui.isMobileViewport) {
          ui.leaveMobileBookToLobby();
        } else {
          ui.surface = "lobby";
        }
      }
    } catch (err) {
      errorMessage.value = formatErrorMessage(err);
    }
  }

  async function goToLobby(tab?: LobbyTab): Promise<boolean> {
    const targetTab = tab ?? ui.lobbyTab;
    if (ui.meSubpageBackLocked && targetTab !== "me") {
      return false;
    }
    if (ui.surface === "book") {
      const ok = await flushAllAndNotifyLeaveIfDirty();
      if (!ok) return false;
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
    return true;
  }

  async function openBookInTab(bookId: string) {
    if (ui.isMobileViewport) {
      // Mobile never preserves previously opened chapters; always land on the book hub page.
      await selectBook(bookId, false);
      ui.enterMobileBookHub();
      return;
    }
    if (currentBook.value?.id !== bookId) {
      await selectBook(bookId, true);
    }
    if (currentBook.value?.id !== bookId) return;
    if (!openBookIds.value.includes(bookId)) {
      openBookIds.value = [...openBookIds.value, bookId];
    }
    ui.navDirection = "none";
    ui.surface = "book";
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
    if (mobileNavBusy || !currentBook.value) return;
    const bookId = currentBook.value.id;
    const ch = currentBook.value.chapters.find((c) => c.id === chapterId);
    if (!ch) return;
    mobileNavBusy = true;
    try {
      const ok = await flushAllAndNotifyLeaveIfDirty();
      if (!ok || currentBook.value?.id !== bookId) return;
      await draft.selectChapter(ch.id);
      if (currentBook.value?.id !== bookId) return;
      if (push) {
        ui.pushMobilePage({ page: "chapter", chapterId: ch.id });
      } else {
        ui.openMobileChapterPage(returnToDetail, ch.id);
      }
    } finally {
      mobileNavBusy = false;
    }
  }

  async function openMobileDetail(
    detail: import("@/stores/ui").MobileLeftDetail,
    push = false,
  ): Promise<boolean> {
    if (mobileNavBusy) return false;
    mobileNavBusy = true;
    try {
      const ok = await flushAllAndNotifyLeaveIfDirty();
      if (!ok) return false;
      draft.clearActiveChapterState();
      if (push) {
        ui.pushMobilePage({ page: "detail", detail });
      } else {
        ui.openMobileDetailPage(detail, false);
      }
      return true;
    } finally {
      mobileNavBusy = false;
    }
  }

  async function exitMobileChapterToHubUnlocked() {
    const ok = await flushAllAndNotifyLeaveIfDirty();
    if (!ok) return;
    const prev = ui.backFromMobileChapter();
    if (prev?.page === "chapter" && prev.chapterId) {
      await draft.selectChapter(prev.chapterId);
    } else {
      draft.clearActiveChapterState();
    }
  }

  async function exitMobileChapterToHub() {
    if (mobileNavBusy) return;
    mobileNavBusy = true;
    try {
      await exitMobileChapterToHubUnlocked();
    } finally {
      mobileNavBusy = false;
    }
  }

  async function popMobileWorkspacePage() {
    if (mobileNavBusy) return;
    mobileNavBusy = true;
    try {
      if (ui.mobileBookPage === "chapter") {
        await exitMobileChapterToHubUnlocked();
        return;
      }
      const ok = await flushAllAndNotifyLeaveIfDirty();
      if (!ok) return;
      const prev = ui.popMobilePage();
      if (prev?.page === "chapter" && prev.chapterId) {
        if (draft.currentChapterId.value !== prev.chapterId) {
          await draft.selectChapter(prev.chapterId);
        }
      }
    } finally {
      mobileNavBusy = false;
    }
  }

  async function closeBookTab(bookId: string) {
    const isActive = ui.surface === "book" && currentBook.value?.id === bookId;
    if (isActive) {
      const ok = await flushAllAndNotifyLeaveIfDirty();
      if (!ok) return;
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
      const ok = await flushAllAndNotifyLeaveIfDirty();
      if (!ok) return;
    }
    openBookIds.value = [keepBookId];
    if (!staying && ui.surface === "book") {
      await selectBook(keepBookId);
    }
  }

  async function closeAllBookTabs() {
    if (ui.surface === "book") {
      const ok = await flushAllAndNotifyLeaveIfDirty();
      if (!ok) return;
    }
    openBookIds.value = [];
    currentBook.value = null;
    draft.clearActiveChapterState();
    entities.value = [];
    bookNotes.value = [];
    ui.surface = "lobby";
  }

  async function selectBook(bookId: string, restoreDesktopTabs = !ui.isMobileViewport) {
    const seq = ++bookLoadSeq;
    const leavingBook = currentBook.value !== null && currentBook.value.id !== bookId;
    const ok = leavingBook
      ? await flushAllAndNotifyLeaveIfDirty()
      : await flushPendingSaves();
    if (!ok) {
      throw new Error("当前文档保存失败，已中止切换作品以防丢稿");
    }
    if (seq !== bookLoadSeq) return;

    const [book, ents, notes, stats] = await Promise.all([
      api.getBookTree(bookId),
      api.listEntities(bookId),
      api.listNotes("book", bookId),
      api.getDailyStats(bookId),
    ]);
    if (seq !== bookLoadSeq) return;
    currentBook.value = book;
    draft.clearActiveChapterState();
    entities.value = ents;
    bookNotes.value = notes;
    draft.applyDailyStats(stats);

    if (!restoreDesktopTabs) {
      return;
    }

    await tabs.restoreBookTabs(book, ents, notes);
    if (seq !== bookLoadSeq) return;
  }

  async function createBook(title: string, summary = "", openImmediately = false) {
    const flushed = await flushPendingSaves();
    if (!flushed) {
      throw new Error("当前文档保存失败，已中止创建作品以防丢稿");
    }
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
    const flushed = await flushPendingSaves();
    if (!flushed) {
      throw new Error("当前文档保存失败，已中止删除作品以防丢稿");
    }
    await api.deleteBook(bookId);
    coverRefreshSeq += 1;
    if (Object.prototype.hasOwnProperty.call(bookCoverUrls.value, bookId)) {
      const nextCovers = { ...bookCoverUrls.value };
      delete nextCovers[bookId];
      bookCoverUrls.value = nextCovers;
    }
    useUiStore().removeBookSidebarState(bookId);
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
    statsLoading,
    statsError,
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
    chapterEditVersion: draft.chapterEditVersion,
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
    orderedBookOutlines: outlineAndTag.orderedBookOutlines,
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
    setError,
    clearError,
    setSnapshots,
    refreshWorkspace,
    showToast,
    triggerToastAction,
    registerEditorInputFlusher,
    flushEditorInputBuffers,
    registerPendingSaveFlusher,
    registerAutoSaveController,
    suspendPendingSaves,
    abandonPendingSaves,
    awaitInFlightPendingSaves,
    resumePendingSaves,
    isDocPendingSave,
    trackPendingBackgroundSave,
    registerMutationListener,
    notifyMutation,
    stopActivityTimer: draft.stopActivityTimer,
    init,
    reloadAfterSync,
    flushPendingSaves,
    flushAllAndNotifyLeaveIfDirty,
    refreshBookCovers,
    refreshWorkspaceStats,
    refreshAuthorProfile,
    saveAuthorProfile,
    setBookCover,
    reorderBooks,
    goToLobby,
    openBookInTab,
    openMobileChapter,
    openMobileDetail,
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
    updateTabTitle: tabs.updateTabTitle,
    closeTab: tabs.closeTab,
    closeOtherTabs: tabs.closeOtherTabs,
    closeAllTabs: tabs.closeAllTabs,
    createBookOutline: outlineAndTag.createBookOutline,
    renameBookOutline: outlineAndTag.renameBookOutline,
    deleteBookOutline: outlineAndTag.deleteBookOutline,
    batchDeleteBookOutlines: outlineAndTag.batchDeleteBookOutlines,
    batchClearOutlines: outlineAndTag.batchClearOutlines,
    reorderBookOutlines: outlineAndTag.reorderBookOutlines,
    saveTagOrder: outlineAndTag.saveTagOrder,
    deleteTagAcrossItems: outlineAndTag.deleteTagAcrossItems,
    createBook,
    updateBookMeta,
    updateCurrentBook,
    deleteBook,
    refreshCurrentBookTree,
    selectChapter: draft.selectChapter,
    updateChapterDraft: draft.updateChapterDraft,
    saveCurrentChapterNow: draft.saveCurrentChapterNow,
    syncChapterOutlineFromTab: draft.syncChapterOutlineFromTab,
    setChapterOutlineContent: draft.setChapterOutlineContent,
    applyRestoredChapterContent: draft.applyRestoredChapterContent,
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
