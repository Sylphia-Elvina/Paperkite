import { defineStore } from "pinia";
import { ref } from "vue";
import { api } from "@/api/tauri";
import { entityCardToSnapshotJson } from "@/utils/entitySnapshot";
import { outlineScopeToSnapshotTargetId } from "@/utils/outlineScope";
import { useWorkspaceStore } from "@/stores/workspace";
import type {
  BookSummary,
  ExportScope,
  OutlineScope,
  SnapshotModalRequest,
} from "@/types/models";

export type TransferDialogRequest =
  | {
      mode: "import-book";
    }
  | {
      mode: "export-book";
      book: BookSummary;
    }
  | {
      mode: "import-chapters";
      bookId: string;
      bookTitle: string;
      defaultVolumeId?: string | null;
    }
  | {
      mode: "export-chapters";
      bookId: string;
      bookTitle: string;
      scope: ExportScope;
      scopeLabel: string;
    }
  | {
      mode: "import-entities";
      bookId: string;
      bookTitle: string;
    }
  | {
      mode: "export-entities";
      bookId: string;
      bookTitle: string;
      entityIds: string[] | null;
      scopeLabel: string;
    }
  | {
      mode: "import-outlines";
      bookId: string;
      bookTitle: string;
    }
  | {
      mode: "export-outlines";
      bookId: string;
      bookTitle: string;
      scopes: OutlineScope[] | null;
      scopeLabel: string;
    }
  | {
      mode: "import-notes";
      bookId: string;
      bookTitle: string;
    }
  | {
      mode: "export-notes";
      bookId: string;
      bookTitle: string;
      noteIds: string[] | null;
      scopeLabel: string;
    };

export const useModalLauncherStore = defineStore("modalLauncher", () => {
  const transferRequest = ref<TransferDialogRequest | null>(null);
  const snapshotRequest = ref<SnapshotModalRequest | null>(null);
  const chapterRestoredVersion = ref(0);
  const lastRestoredChapterId = ref<string | null>(null);
  const outlineRestoredVersion = ref(0);
  const lastRestoredOutlineKey = ref<string | null>(null);
  const noteRestoredVersion = ref(0);
  const lastRestoredNoteId = ref<string | null>(null);
  const entityRestoredVersion = ref(0);
  const lastRestoredEntityId = ref<string | null>(null);

  function openTransfer(request: TransferDialogRequest) {
    transferRequest.value = request;
  }

  function closeTransfer() {
    transferRequest.value = null;
  }

  function buildChapterRestoredHandler(bookId: string, chapterId: string) {
    return async (restored: string) => {
      const ws = useWorkspaceStore();
      if (ws.currentBook?.id === bookId && ws.currentChapterId === chapterId) {
        ws.applyRestoredChapterContent(restored);
      }
      notifyChapterRestored(chapterId);
      if (ws.currentBook?.id === bookId) {
        await ws.refreshCurrentBookTree();
      } else {
        await ws.refreshWorkspace();
        await ws.refreshBookCovers();
      }
      ws.notifyMutation();
    };
  }

  async function ensurePendingSavesFlushed(): Promise<boolean> {
    const ws = useWorkspaceStore();
    const ok = await ws.flushPendingSaves();
    if (!ok) {
      ws.setError("当前存在未保存成功的修改，请先重试保存后再打开历史快照");
    }
    return ok;
  }

  async function openSnapshotModal(request?: SnapshotModalRequest) {
    const ws = useWorkspaceStore();
    if (request) {
      if (!(await ensurePendingSavesFlushed())) return;
      snapshotRequest.value =
        request.targetKind === "chapter" && !request.onRestored
          ? {
              ...request,
              onRestored: buildChapterRestoredHandler(request.bookId, request.targetId),
            }
          : request;
      return;
    }
    if (!ws.currentBook || !ws.currentChapterId) return;
    if (!(await ensurePendingSavesFlushed())) return;
    const bookId = ws.currentBook.id;
    const chapterId = ws.currentChapterId;
    snapshotRequest.value = {
      targetKind: "chapter",
      bookId,
      targetId: chapterId,
      title: ws.currentChapter?.title ?? "未命名章节",
      currentContent: ws.chapterContent,
      onRestored: buildChapterRestoredHandler(bookId, chapterId),
    };
  }

  async function openChapterSnapshots(bookId: string, chapterId: string, title?: string) {
    const ws = useWorkspaceStore();
    try {
      if (!(await ensurePendingSavesFlushed())) return;
      const isCurrent = ws.currentBook?.id === bookId && ws.currentChapterId === chapterId;
      let currentContent = "";
      let resolvedTitle = title ?? "";
      if (isCurrent) {
        currentContent = ws.chapterContent;
        resolvedTitle = resolvedTitle || ws.currentChapter?.title || "未命名章节";
      } else {
        const doc = await api.readChapter(bookId, chapterId);
        currentContent = doc.content;
        const meta = ws.currentBook?.chapters.find((c) => c.id === chapterId);
        resolvedTitle = resolvedTitle || meta?.title || "未命名章节";
      }
      snapshotRequest.value = {
        targetKind: "chapter",
        bookId,
        targetId: chapterId,
        title: resolvedTitle,
        currentContent,
        onRestored: buildChapterRestoredHandler(bookId, chapterId),
      };
    } catch (err) {
      ws.setError(err);
    }
  }

  async function openOutlineSnapshots(
    bookId: string,
    scope: OutlineScope,
    title: string,
    options?: {
      currentContent?: string;
      onRestored?: (content: string) => void | Promise<void>;
    },
  ) {
    const ws = useWorkspaceStore();
    try {
      if (!(await ensurePendingSavesFlushed())) return;
      const targetId = outlineScopeToSnapshotTargetId(scope);
      let currentContent = options?.currentContent;
      if (currentContent === undefined) {
        if ("chapter" in scope && ws.currentBook?.id === bookId && ws.currentChapterId === scope.chapter.chapterId) {
          currentContent = ws.chapterOutline;
        } else {
          const doc = await api.readOutline(bookId, scope);
          currentContent = doc.content;
        }
      }
      snapshotRequest.value = {
        targetKind: "outline",
        bookId,
        targetId,
        title,
        currentContent,
        onRestored: async (restored) => {
          if ("chapter" in scope && ws.currentBook?.id === bookId && ws.currentChapterId === scope.chapter.chapterId) {
            ws.syncChapterOutlineFromTab(scope.chapter.chapterId, restored);
          }
          lastRestoredOutlineKey.value = targetId;
          outlineRestoredVersion.value += 1;
          await options?.onRestored?.(restored);
          ws.notifyMutation();
        },
      };
    } catch (err) {
      ws.setError(err);
    }
  }

  async function openNoteSnapshots(
    bookId: string,
    noteId: string,
    title?: string,
    options?: {
      currentContent?: string;
      onRestored?: (content: string) => void | Promise<void>;
    },
  ) {
    const ws = useWorkspaceStore();
    try {
      if (!(await ensurePendingSavesFlushed())) return;
      const cached = ws.bookNotes.find((n) => n.id === noteId);
      const resolvedTitle = title || cached?.title || "无标题笔记";
      const currentContent = options?.currentContent ?? cached?.content ?? "";
      snapshotRequest.value = {
        targetKind: "note",
        bookId,
        targetId: noteId,
        title: resolvedTitle,
        currentContent,
        onRestored: async (restored) => {
          await ws.refreshBookNotes();
          lastRestoredNoteId.value = noteId;
          noteRestoredVersion.value += 1;
          await options?.onRestored?.(restored);
          ws.notifyMutation();
        },
      };
    } catch (err) {
      ws.setError(err);
    }
  }

  async function openEntitySnapshots(
    bookId: string,
    entityId: string,
    title?: string,
    options?: {
      currentContent?: string;
      onRestored?: (content: string) => void | Promise<void>;
    },
  ) {
    const ws = useWorkspaceStore();
    try {
      if (!(await ensurePendingSavesFlushed())) return;
      let cached = ws.entities.find((e) => e.id === entityId);
      if (!cached && ws.currentBook?.id === bookId) {
        await ws.refreshEntities();
        cached = ws.entities.find((e) => e.id === entityId);
      }
      const resolvedTitle = title || cached?.name || "未命名设定";
      const currentContent =
        options?.currentContent ?? (cached ? entityCardToSnapshotJson(cached) : "");
      snapshotRequest.value = {
        targetKind: "entity",
        bookId,
        targetId: entityId,
        title: resolvedTitle,
        currentContent,
        onRestored: async (restored) => {
          await ws.refreshEntities();
          const refreshed = ws.entities.find((e) => e.id === entityId);
          if (refreshed) {
            ws.updateTabTitle(`entity:${entityId}`, refreshed.name);
          }
          lastRestoredEntityId.value = entityId;
          entityRestoredVersion.value += 1;
          await options?.onRestored?.(restored);
          ws.notifyMutation();
        },
      };
    } catch (err) {
      ws.setError(err);
    }
  }

  function closeSnapshotModal() {
    snapshotRequest.value = null;
  }

  function notifyChapterRestored(chapterId: string) {
    lastRestoredChapterId.value = chapterId;
    chapterRestoredVersion.value += 1;
  }

  function notifyOutlineRestored(targetId: string) {
    lastRestoredOutlineKey.value = targetId;
    outlineRestoredVersion.value += 1;
  }

  function notifyNoteRestored(noteId: string) {
    lastRestoredNoteId.value = noteId;
    noteRestoredVersion.value += 1;
  }

  function notifyEntityRestored(entityId: string) {
    lastRestoredEntityId.value = entityId;
    entityRestoredVersion.value += 1;
  }

  function notifyAllChaptersUpdated() {
    notifyChapterRestored("*");
  }

  function notifyAllOutlinesUpdated() {
    notifyOutlineRestored("*");
  }

  function notifyAllNotesUpdated() {
    notifyNoteRestored("*");
  }

  return {
    transferRequest,
    snapshotRequest,
    chapterRestoredVersion,
    lastRestoredChapterId,
    outlineRestoredVersion,
    lastRestoredOutlineKey,
    noteRestoredVersion,
    lastRestoredNoteId,
    entityRestoredVersion,
    lastRestoredEntityId,
    openTransfer,
    closeTransfer,
    openSnapshotModal,
    openChapterSnapshots,
    openOutlineSnapshots,
    openNoteSnapshots,
    openEntitySnapshots,
    closeSnapshotModal,
    notifyChapterRestored,
    notifyOutlineRestored,
    notifyNoteRestored,
    notifyEntityRestored,
    notifyAllChaptersUpdated,
    notifyAllOutlinesUpdated,
    notifyAllNotesUpdated,
  };
});
