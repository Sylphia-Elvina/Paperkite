import { computed, ref, type Ref } from "vue";
import { api, isTauriRuntime } from "@/api/tauri";
import { useAutoSaveController } from "@/composables/useAutoSaveController";
import { formatErrorMessage } from "@/utils/error";
import { countNovelWords } from "@/utils/wordCount";
import type {
  BookMeta,
  ChapterMeta,
  DailyStatsLog,
  SnapshotMeta,
  WorkspaceIndex,
} from "@/types/models";

export function getTodayKey(): string {
  const now = new Date();
  const y = now.getFullYear();
  const m = String(now.getMonth() + 1).padStart(2, "0");
  const d = String(now.getDate()).padStart(2, "0");
  return `${y}-${m}-${d}`;
}

export interface UseChapterDraftDeps {
  workspace: Ref<WorkspaceIndex | null>;
  currentBook: Ref<BookMeta | null>;
  snapshots: Ref<SnapshotMeta[]>;
  errorMessage: Ref<string | null>;
  notifyMutation: (kind?: "typing" | "leave" | "other") => void;
  registerPendingSaveFlusher?: (
    flusher: () => Promise<boolean>,
    options?: {
      getDocKey?: () => string | null;
      isDirty?: () => boolean;
      onSuspend?: () => void;
      onAbandon?: () => void;
      waitForInFlight?: () => Promise<void>;
      onResume?: () => void;
    },
  ) => () => void;
}

/**
 * Manages active chapter content & chapter outline drafts, debounced auto-saving,
 * active writing duration tracking, and word-count computations.
 */
export function useChapterDraft(deps: UseChapterDraftDeps) {
  const currentChapterId = ref<string | null>(null);
  const chapterContent = ref("");
  const chapterOutline = ref("");

  const dailyStats = ref<DailyStatsLog | null>(null);
  const todayNetWords = ref(0);
  const todayActiveSeconds = ref(0);

  let chapterDirtySinceLeave = false;
  let chapterLoadSeq = 0;

  // Active typing duration tracker (counts seconds while typing within 30s idle window)
  let pendingActiveSeconds = 0;
  let lastActivityMs = 0;
  let activityTickTimer: number | null = null;

  function takePendingActiveSeconds(): number {
    const secs = pendingActiveSeconds;
    pendingActiveSeconds = 0;
    return secs;
  }

  function touchWritingActivity() {
    lastActivityMs = Date.now();
    if (activityTickTimer === null) {
      activityTickTimer = window.setInterval(() => {
        if (Date.now() - lastActivityMs <= 30_000) {
          pendingActiveSeconds += 1;
          todayActiveSeconds.value += 1;
        } else if (activityTickTimer !== null) {
          window.clearInterval(activityTickTimer);
          activityTickTimer = null;
        }
      }, 1000);
    }
  }

  function stopActivityTimer() {
    if (activityTickTimer !== null) {
      window.clearInterval(activityTickTimer);
      activityTickTimer = null;
    }
  }

  const chapterSaver = useAutoSaveController({
    delayMs: 2000,
    canSave: () =>
      isTauriRuntime() && Boolean(deps.currentBook.value && currentChapterId.value),
    capture: () => ({
      bookId: deps.currentBook.value!.id,
      chapterId: currentChapterId.value!,
      content: chapterContent.value,
      secsToSend: takePendingActiveSeconds(),
    }),
    persist: async (snap) => {
      const res = await api.saveChapter(
        snap.bookId,
        snap.chapterId,
        snap.content,
        snap.secsToSend,
      );
      if (deps.currentBook.value?.id === snap.bookId) {
        const target = deps.currentBook.value.chapters.find((c) => c.id === snap.chapterId);
        if (target) {
          target.wordCount = res.chapter.wordCount;
          target.updatedAt = res.chapter.updatedAt;
        }
        todayNetWords.value = res.todayNetWords;
      }
      if (deps.workspace.value) {
        const wsBook = deps.workspace.value.books.find((b) => b.id === snap.bookId);
        if (wsBook) {
          wsBook.totalWords = res.totalBookWords;
          wsBook.updatedAt = res.chapter.updatedAt;
        }
      }
      deps.notifyMutation("typing");
      if (
        res.snapshotCreated &&
        deps.currentBook.value?.id === snap.bookId &&
        currentChapterId.value === snap.chapterId
      ) {
        try {
          const list = await api.listSnapshots(snap.bookId, snap.chapterId);
          if (
            deps.currentBook.value?.id === snap.bookId &&
            currentChapterId.value === snap.chapterId
          ) {
            deps.snapshots.value = list;
          }
        } catch {
          // Non-fatal snapshot list refresh failure must not mark chapter save as failed
        }
      }
    },
    onError: (err, snap) => {
      pendingActiveSeconds += snap.secsToSend;
      deps.errorMessage.value = formatErrorMessage(err);
    },
  });

  const outlineSaver = useAutoSaveController({
    delayMs: 2000,
    canSave: () =>
      isTauriRuntime() && Boolean(deps.currentBook.value && currentChapterId.value),
    capture: () => ({
      bookId: deps.currentBook.value!.id,
      chapterId: currentChapterId.value!,
      content: chapterOutline.value,
    }),
    persist: async (snap) => {
      await api.saveOutline(
        snap.bookId,
        { chapter: { chapterId: snap.chapterId } },
        snap.content,
      );
      deps.notifyMutation("typing");
    },
    onError: (err) => {
      deps.errorMessage.value = formatErrorMessage(err);
    },
  });

  const saveState = chapterSaver.saveState;
  const outlineSaveState = outlineSaver.saveState;

  deps.registerPendingSaveFlusher?.(() => chapterSaver.flush(), {
    getDocKey: () => (currentChapterId.value ? `chapter:${currentChapterId.value}` : null),
    isDirty: () => chapterSaver.hasPending(),
    onSuspend: () => {
      chapterSaver.suspend();
    },
    onAbandon: () => {
      chapterSaver.reset("saved");
      chapterDirtySinceLeave = false;
    },
    waitForInFlight: () => chapterSaver.waitForInFlight(),
    onResume: () => {
      chapterSaver.resume();
    },
  });

  deps.registerPendingSaveFlusher?.(() => outlineSaver.flush(), {
    getDocKey: () => (currentChapterId.value ? `outline:chap:${currentChapterId.value}` : null),
    isDirty: () => outlineSaver.hasPending(),
    onSuspend: () => {
      outlineSaver.suspend();
    },
    onAbandon: () => {
      outlineSaver.reset("saved");
    },
    waitForInFlight: () => outlineSaver.waitForInFlight(),
    onResume: () => {
      outlineSaver.resume();
    },
  });

  function applyDailyStats(stats: DailyStatsLog) {
    dailyStats.value = stats;
    const today = getTodayKey();
    const todayEntry = stats.entries.find((e) => e.date === today);
    todayNetWords.value = todayEntry?.netWords ?? 0;
    todayActiveSeconds.value = todayEntry?.activeSeconds ?? 0;
  }

  function clearActiveChapterState() {
    chapterLoadSeq += 1;
    chapterSaver.reset("saved");
    outlineSaver.reset("saved");
    chapterDirtySinceLeave = false;
    currentChapterId.value = null;
    chapterContent.value = "";
    chapterOutline.value = "";
    deps.snapshots.value = [];
  }

  const currentChapter = computed<ChapterMeta | null>(() => {
    if (!deps.currentBook.value || !currentChapterId.value) return null;
    return deps.currentBook.value.chapters.find((c) => c.id === currentChapterId.value) ?? null;
  });

  const currentChapterWords = computed(() => countNovelWords(chapterContent.value));

  const totalBookWords = computed(() => {
    if (!deps.currentBook.value) return 0;
    let total = 0;
    for (const ch of deps.currentBook.value.chapters) {
      if (ch.id === currentChapterId.value) {
        total += currentChapterWords.value;
      } else {
        total += ch.wordCount;
      }
    }
    return total;
  });

  const totalWorkspaceWords = computed(() => {
    if (!deps.workspace.value) return 0;
    return deps.workspace.value.books.reduce((sum, b) => {
      if (deps.currentBook.value && b.id === deps.currentBook.value.id) {
        return sum + totalBookWords.value;
      }
      return sum + (b.totalWords ?? 0);
    }, 0);
  });

  const todaySpeed = computed(() => {
    if (todayNetWords.value <= 0 || todayActiveSeconds.value < 60) return 0;
    return Math.round(todayNetWords.value / (todayActiveSeconds.value / 60));
  });

  async function saveCurrentChapterNow(): Promise<boolean> {
    return chapterSaver.saveNow();
  }

  async function saveCurrentOutlineNow(): Promise<boolean> {
    return outlineSaver.saveNow();
  }

  async function flushPendingSaves(): Promise<boolean> {
    const [chOk, outOk] = await Promise.all([chapterSaver.flush(), outlineSaver.flush()]);
    return chOk && outOk;
  }

  function hasDirtySinceLeave(): boolean {
    return chapterSaver.hasPending() || outlineSaver.hasPending() || chapterDirtySinceLeave;
  }

  function markLeaveSynced() {
    chapterDirtySinceLeave = false;
  }

  async function flushAndNotifyLeaveIfDirty(): Promise<boolean> {
    const hadPending = hasDirtySinceLeave();
    const ok = await flushPendingSaves();
    if (ok && hadPending) {
      markLeaveSynced();
      deps.notifyMutation("leave");
    }
    return ok;
  }

  async function selectChapter(chapterId: string) {
    if (!deps.currentBook.value) return;
    if (
      currentChapterId.value === chapterId &&
      (chapterSaver.hasPending() || outlineSaver.hasPending())
    ) {
      return;
    }
    const seq = ++chapterLoadSeq;
    const bookId = deps.currentBook.value.id;
    const leavingChapter =
      currentChapterId.value !== null && currentChapterId.value !== chapterId;
    const flushed = leavingChapter
      ? await flushAndNotifyLeaveIfDirty()
      : await flushPendingSaves();
    if (!flushed) {
      throw new Error("当前章节保存失败，已中止切换以防丢稿，请重试保存");
    }
    if (seq !== chapterLoadSeq || deps.currentBook.value?.id !== bookId) {
      return;
    }

    const sameChapter = currentChapterId.value === chapterId;
    const chVerBefore = chapterSaver.editVersion.value;
    const outVerBefore = outlineSaver.editVersion.value;

    const [chDoc, outlineDoc] = await Promise.all([
      api.readChapter(bookId, chapterId),
      api.readOutline(bookId, { chapter: { chapterId } }),
    ]);
    if (seq !== chapterLoadSeq || deps.currentBook.value?.id !== bookId) {
      return;
    }
    currentChapterId.value = chapterId;
    const chapterEditedDuringRead =
      sameChapter && (chapterSaver.hasPending() || chapterSaver.editVersion.value !== chVerBefore);
    const outlineEditedDuringRead =
      sameChapter && (outlineSaver.hasPending() || outlineSaver.editVersion.value !== outVerBefore);
    if (!chapterEditedDuringRead) {
      chapterContent.value = chDoc.content;
      chapterSaver.reset("saved");
    }
    if (!outlineEditedDuringRead) {
      chapterOutline.value = outlineDoc.content;
      outlineSaver.reset("saved");
    }
    if (!chapterEditedDuringRead && !outlineEditedDuringRead) {
      chapterDirtySinceLeave = false;
    }

    try {
      const snapList = await api.listSnapshots(bookId, chapterId);
      if (seq === chapterLoadSeq && deps.currentBook.value?.id === bookId && currentChapterId.value === chapterId) {
        deps.snapshots.value = snapList;
      }
    } catch {
      // Non-fatal: snapshot list lookup failure must not block chapter loading.
      if (seq === chapterLoadSeq && deps.currentBook.value?.id === bookId && currentChapterId.value === chapterId) {
        deps.snapshots.value = [];
      }
    }
  }

  function updateChapterDraft(nextContent: string) {
    chapterContent.value = nextContent;
    touchWritingActivity();
    if (!isTauriRuntime() || !deps.currentBook.value || !currentChapterId.value) return;
    chapterDirtySinceLeave = true;
    chapterSaver.markDirty();
  }

  function updateChapterOutlineDraft(nextContent: string) {
    chapterOutline.value = nextContent;
    touchWritingActivity();
    if (!isTauriRuntime() || !deps.currentBook.value || !currentChapterId.value) return;
    chapterDirtySinceLeave = true;
    outlineSaver.markDirty();
  }

  function syncChapterOutlineFromTab(
    chapterId: string,
    content: string,
    options?: { bookId?: string; force?: boolean },
  ) {
    if (options?.bookId && deps.currentBook.value?.id !== options.bookId) return;
    if (currentChapterId.value === chapterId) {
      if (!options?.force && outlineSaver.hasPending()) return;
      outlineSaver.reset("saved");
      chapterOutline.value = content;
    }
  }

  function setChapterOutlineContent(chapterId: string, content: string, bookId?: string) {
    if (bookId && deps.currentBook.value?.id !== bookId) return;
    if (currentChapterId.value === chapterId && !outlineSaver.hasPending()) {
      chapterOutline.value = content;
    }
  }

  function applyRestoredChapterContent(content: string) {
    chapterSaver.reset("saved");
    chapterContent.value = content;
  }

  return {
    currentChapterId,
    currentChapter,
    chapterContent,
    chapterOutline,
    saveState,
    outlineSaveState,
    chapterEditVersion: chapterSaver.editVersion,
    outlineEditVersion: outlineSaver.editVersion,
    dailyStats,
    todayNetWords,
    todayActiveSeconds,
    todaySpeed,
    currentChapterWords,
    totalBookWords,
    totalWorkspaceWords,
    stopActivityTimer,
    applyDailyStats,
    clearActiveChapterState,
    flushPendingSaves,
    flushAndNotifyLeaveIfDirty,
    hasDirtySinceLeave,
    markLeaveSynced,
    selectChapter,
    updateChapterDraft,
    saveCurrentChapterNow,
    updateChapterOutlineDraft,
    saveCurrentOutlineNow,
    syncChapterOutlineFromTab,
    setChapterOutlineContent,
    applyRestoredChapterContent,
  };
}
