import { computed, ref, type Ref } from "vue";
import { api, isTauriRuntime } from "@/api/tauri";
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
}

/**
 * Manages active chapter content & chapter outline drafts, debounced auto-saving,
 * active writing duration tracking, and word-count computations.
 */
export function useChapterDraft(deps: UseChapterDraftDeps) {
  const currentChapterId = ref<string | null>(null);
  const chapterContent = ref("");
  const chapterOutline = ref("");
  const saveState = ref<"saved" | "saving" | "dirty">("saved");
  const outlineSaveState = ref<"saved" | "saving" | "dirty">("saved");

  const dailyStats = ref<DailyStatsLog | null>(null);
  const todayNetWords = ref(0);
  const todayActiveSeconds = ref(0);

  let chapterSaveTimer: number | null = null;
  let outlineSaveTimer: number | null = null;
  let chapterDirtySinceLeave = false;

  // Active typing duration tracker (counts seconds while typing within 30s idle window)
  let pendingActiveSeconds = 0;
  let lastActivityMs = 0;
  let activityTickTimer: number | null = null;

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

  function applyDailyStats(stats: DailyStatsLog) {
    dailyStats.value = stats;
    const today = getTodayKey();
    const todayEntry = stats.entries.find((e) => e.date === today);
    todayNetWords.value = todayEntry?.netWords ?? 0;
    todayActiveSeconds.value = todayEntry?.activeSeconds ?? 0;
  }

  function clearActiveChapterState() {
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

  async function saveCurrentChapterNow() {
    if (!isTauriRuntime() || !deps.currentBook.value || !currentChapterId.value) return;
    saveState.value = "saving";
    const secsToSend = pendingActiveSeconds;
    pendingActiveSeconds = 0;
    try {
      const bookId = deps.currentBook.value.id;
      const chapterId = currentChapterId.value;
      const res = await api.saveChapter(bookId, chapterId, chapterContent.value, secsToSend);
      const target = deps.currentBook.value.chapters.find((c) => c.id === chapterId);
      if (target) {
        target.wordCount = res.chapter.wordCount;
        target.updatedAt = res.chapter.updatedAt;
      }
      if (deps.workspace.value) {
        const wsBook = deps.workspace.value.books.find((b) => b.id === bookId);
        if (wsBook) {
          wsBook.totalWords = res.totalBookWords;
          wsBook.updatedAt = res.chapter.updatedAt;
        }
      }
      todayNetWords.value = res.todayNetWords;
      saveState.value = "saved";
      if (res.snapshotCreated) {
        deps.snapshots.value = await api.listSnapshots(bookId, chapterId);
      }
      deps.notifyMutation("typing");
    } catch (err) {
      pendingActiveSeconds += secsToSend;
      saveState.value = "dirty";
      deps.errorMessage.value = formatErrorMessage(err);
    }
  }

  async function saveCurrentOutlineNow() {
    if (!isTauriRuntime() || !deps.currentBook.value || !currentChapterId.value) return;
    outlineSaveState.value = "saving";
    try {
      await api.saveOutline(
        deps.currentBook.value.id,
        { chapter: { chapterId: currentChapterId.value } },
        chapterOutline.value,
      );
      outlineSaveState.value = "saved";
      deps.notifyMutation("typing");
    } catch (err) {
      outlineSaveState.value = "dirty";
      deps.errorMessage.value = formatErrorMessage(err);
    }
  }

  async function flushPendingSaves() {
    if (chapterSaveTimer !== null) {
      window.clearTimeout(chapterSaveTimer);
      chapterSaveTimer = null;
      await saveCurrentChapterNow();
    }
    if (outlineSaveTimer !== null) {
      window.clearTimeout(outlineSaveTimer);
      outlineSaveTimer = null;
      await saveCurrentOutlineNow();
    }
  }

  async function flushAndNotifyLeaveIfDirty() {
    const hadPending =
      chapterSaveTimer !== null || outlineSaveTimer !== null || chapterDirtySinceLeave;
    await flushPendingSaves();
    if (hadPending) {
      chapterDirtySinceLeave = false;
      deps.notifyMutation("leave");
    }
  }

  async function selectChapter(chapterId: string) {
    if (!deps.currentBook.value) return;
    if (currentChapterId.value === chapterId && saveState.value === "dirty") {
      return;
    }
    const leavingChapter =
      currentChapterId.value !== null && currentChapterId.value !== chapterId;
    if (leavingChapter) {
      await flushAndNotifyLeaveIfDirty();
    } else {
      await flushPendingSaves();
    }
    const bookId = deps.currentBook.value.id;
    const [chDoc, outlineDoc, snapList] = await Promise.all([
      api.readChapter(bookId, chapterId),
      api.readOutline(bookId, { chapter: { chapterId } }),
      api.listSnapshots(bookId, chapterId),
    ]);
    currentChapterId.value = chapterId;
    chapterContent.value = chDoc.content;
    chapterOutline.value = outlineDoc.content;
    deps.snapshots.value = snapList;
    saveState.value = "saved";
    outlineSaveState.value = "saved";
  }

  function updateChapterDraft(nextContent: string) {
    chapterContent.value = nextContent;
    touchWritingActivity();
    if (!isTauriRuntime() || !deps.currentBook.value || !currentChapterId.value) return;
    saveState.value = "dirty";
    chapterDirtySinceLeave = true;
    if (chapterSaveTimer !== null) window.clearTimeout(chapterSaveTimer);
    chapterSaveTimer = window.setTimeout(() => {
      chapterSaveTimer = null;
      void saveCurrentChapterNow();
    }, 2000);
  }

  function updateChapterOutlineDraft(nextContent: string) {
    chapterOutline.value = nextContent;
    touchWritingActivity();
    if (!isTauriRuntime() || !deps.currentBook.value || !currentChapterId.value) return;
    outlineSaveState.value = "dirty";
    chapterDirtySinceLeave = true;
    if (outlineSaveTimer !== null) window.clearTimeout(outlineSaveTimer);
    outlineSaveTimer = window.setTimeout(() => {
      outlineSaveTimer = null;
      void saveCurrentOutlineNow();
    }, 2000);
  }

  function syncChapterOutlineFromTab(chapterId: string, content: string) {
    if (currentChapterId.value === chapterId) {
      chapterOutline.value = content;
      outlineSaveState.value = "saved";
    }
  }

  function setChapterOutlineContent(chapterId: string, content: string) {
    if (currentChapterId.value === chapterId) {
      chapterOutline.value = content;
    }
  }

  function applyRestoredChapterContent(content: string) {
    chapterContent.value = content;
    saveState.value = "saved";
  }

  return {
    currentChapterId,
    currentChapter,
    chapterContent,
    chapterOutline,
    saveState,
    outlineSaveState,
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
