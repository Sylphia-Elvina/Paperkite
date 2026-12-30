import { ref } from "vue";
import { api } from "@/api/tauri";
import { formatDocumentContent } from "@/editor/novelFormatting";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import {
  formatBlankLineModeLabel,
  useUiStore,
  type DocumentFormattingKind,
} from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { OutlineScope } from "@/types/models";
import { outlineScopeToSnapshotTargetId } from "@/utils/outlineScope";

const SYSTEM_SNAPSHOT_REASON = "pre-batch-format";

function describeRule(kind: DocumentFormattingKind): string {
  const ui = useUiStore();
  const rule = ui.typography.docFormatting[kind];
  const indentText = rule.firstLineIndent ? "视觉首行缩进（清理旧段首空格）" : "无首行缩进（清理段首空格）";
  const blankText = formatBlankLineModeLabel(rule.paragraphBlankLine);
  return `${indentText} · 段落${blankText}`;
}

/**
 * Directory-level batch auto-formatting for chapters, outlines, and notes.
 * - Prompts for confirmation with the active per-document typography rule
 * - Only saves documents whose text actually changes
 * - Records an automatic `pre-batch-format` system snapshot before overwriting each changed doc
 */
export function useBatchFormatting() {
  const ws = useWorkspaceStore();
  const ui = useUiStore();
  const dialog = useDialogStore();
  const launcher = useModalLauncherStore();
  const operationLock = useOperationLockStore();
  const sync = useSyncStore();
  const formatting = ref(false);

  async function formatBookChapters() {
    const book = ws.currentBook;
    if (!book || formatting.value) return;
    if (sync.syncing) {
      ws.showToast("正在同步云端数据，请等待完成后再批量排版");
      return;
    }
    const chapters = [...book.chapters];
    if (chapters.length === 0) {
      ws.showToast("当前作品暂无章节可排版");
      return;
    }

    const ok = await dialog.confirm({
      title: "一键排版全部章节",
      message: `将按当前「章节」排版设置（${describeRule("chapter")}）整理全书共 ${chapters.length} 个章节。仅改写有变化的章节，改写前会自动生成系统快照以便随时恢复。`,
      confirmText: "开始排版",
    });
    if (!ok) return;

    formatting.value = true;
    const bookId = book.id;
    sync.pauseAutoSync();
    try {
      await operationLock.runLocked(
        {
          title: "正在批量排版章节…",
          detail: "排版期间暂禁编辑与切换，改写前自动生成系统快照。",
          delayMs: 180,
        },
        async () => {
          if (sync.syncing) {
            throw new Error("正在同步云端数据，请等待完成后再批量排版");
          }
          const flushed = await ws.flushPendingSaves();
          if (!flushed) {
            throw new Error("当前文档保存失败，已中止批量排版以防覆盖最新修改");
          }
          const rule = ui.typography.docFormatting.chapter;
          let changedCount = 0;
          let currentChapterNextContent: string | null = null;
          let completed = false;

          try {
            for (const ch of chapters) {
              const doc = await api.readChapter(bookId, ch.id);
              const next = formatDocumentContent(doc.content, rule);
              if (next === doc.content) continue;
              await api.createSystemSnapshot(bookId, ch.id, SYSTEM_SNAPSHOT_REASON, "chapter");
              await api.saveChapter(bookId, ch.id, next, 0);
              changedCount += 1;
              if (ws.currentChapterId === ch.id) {
                currentChapterNextContent = next;
              }
            }
            completed = true;
          } finally {
            const isSameBook = ws.currentBook?.id === bookId;
            if (isSameBook && currentChapterNextContent !== null) {
              ws.applyRestoredChapterContent(currentChapterNextContent);
            }
            if (changedCount > 0) {
              if (isSameBook) {
                try {
                  await ws.refreshCurrentBookTree();
                } catch {
                  // Keep original formatting error if partial refresh also fails
                }
                launcher.notifyAllChaptersUpdated();
              }
              ws.notifyMutation();
            }
          }

          if (completed) {
            if (changedCount > 0) {
              ws.showToast(`已完成排版，共整理 ${changedCount} 个章节`);
            } else {
              ws.showToast("全部章节排版均已规范，无需调整");
            }
          }
        },
      );
    } catch (err) {
      ws.setError(err);
    } finally {
      sync.resumeAutoSync();
      formatting.value = false;
    }
  }

  async function formatBookOutlines() {
    const book = ws.currentBook;
    if (!book || formatting.value) return;
    if (sync.syncing) {
      ws.showToast("正在同步云端数据，请等待完成后再批量排版");
      return;
    }

    const scopes: OutlineScope[] = [
      ...ws.orderedBookOutlines.map((o): OutlineScope => ({ book: { outlineId: o.id } })),
      ...ws.orderedVolumes.map((v): OutlineScope => ({ volume: { volumeId: v.id } })),
      ...book.chapters.map((c): OutlineScope => ({ chapter: { chapterId: c.id } })),
    ];
    if (scopes.length === 0) {
      ws.showToast("当前作品暂无大纲可排版");
      return;
    }

    const ok = await dialog.confirm({
      title: "一键排版全部大纲",
      message: `将按当前「大纲」排版设置（${describeRule("outline")}）整理当前作品全部总纲、卷纲与章纲。仅改写有变化的大纲，改写前会自动生成系统快照以便随时恢复。`,
      confirmText: "开始排版",
    });
    if (!ok) return;

    formatting.value = true;
    const bookId = book.id;
    sync.pauseAutoSync();
    try {
      await operationLock.runLocked(
        {
          title: "正在批量排版大纲…",
          detail: "排版期间暂禁编辑与切换，改写前自动生成系统快照。",
          delayMs: 180,
        },
        async () => {
          if (sync.syncing) {
            throw new Error("正在同步云端数据，请等待完成后再批量排版");
          }
          const flushed = await ws.flushPendingSaves();
          if (!flushed) {
            throw new Error("当前文档保存失败，已中止批量排版以防覆盖最新修改");
          }
          const rule = ui.typography.docFormatting.outline;
          let changedCount = 0;
          let currentChapterOutlineNext: { chapterId: string; content: string } | null = null;
          let completed = false;

          try {
            for (const scope of scopes) {
              const doc = await api.readOutline(bookId, scope);
              if (!doc.content) continue;
              const next = formatDocumentContent(doc.content, rule);
              if (next === doc.content) continue;
              const targetId = outlineScopeToSnapshotTargetId(scope);
              await api.createSystemSnapshot(bookId, targetId, SYSTEM_SNAPSHOT_REASON, "outline");
              await api.saveOutline(bookId, scope, next);
              changedCount += 1;
              if ("chapter" in scope && ws.currentChapterId === scope.chapter.chapterId) {
                currentChapterOutlineNext = {
                  chapterId: scope.chapter.chapterId,
                  content: next,
                };
              }
            }
            completed = true;
          } finally {
            const isSameBook = ws.currentBook?.id === bookId;
            if (isSameBook && currentChapterOutlineNext !== null) {
              ws.syncChapterOutlineFromTab(
                currentChapterOutlineNext.chapterId,
                currentChapterOutlineNext.content,
                { bookId, force: true },
              );
            }
            if (changedCount > 0) {
              if (isSameBook) {
                launcher.notifyAllOutlinesUpdated();
              }
              ws.notifyMutation();
            }
          }

          if (completed) {
            if (changedCount > 0) {
              ws.showToast(`已完成排版，共整理 ${changedCount} 篇大纲`);
            } else {
              ws.showToast("全部大纲排版均已规范，无需调整");
            }
          }
        },
      );
    } catch (err) {
      ws.setError(err);
    } finally {
      sync.resumeAutoSync();
      formatting.value = false;
    }
  }

  async function formatBookNotes() {
    const book = ws.currentBook;
    if (!book || formatting.value) return;
    if (sync.syncing) {
      ws.showToast("正在同步云端数据，请等待完成后再批量排版");
      return;
    }
    if (ws.bookNotes.length === 0) {
      ws.showToast("当前作品暂无笔记可排版");
      return;
    }

    const ok = await dialog.confirm({
      title: "一键排版全部笔记",
      message: `将按当前「笔记」排版设置（${describeRule("note")}）整理当前作品共 ${ws.bookNotes.length} 条笔记。仅改写有变化的笔记，改写前会自动生成系统快照以便随时恢复。`,
      confirmText: "开始排版",
    });
    if (!ok) return;

    formatting.value = true;
    const bookId = book.id;
    sync.pauseAutoSync();
    try {
      await operationLock.runLocked(
        {
          title: "正在批量排版笔记…",
          detail: "排版期间暂禁编辑与切换，改写前自动生成系统快照。",
          delayMs: 180,
        },
        async () => {
          if (sync.syncing) {
            throw new Error("正在同步云端数据，请等待完成后再批量排版");
          }
          const flushed = await ws.flushPendingSaves();
          if (!flushed) {
            throw new Error("当前文档保存失败，已中止批量排版以防覆盖最新修改");
          }
          const freshNotes = await api.listNotes("book", bookId);
          const rule = ui.typography.docFormatting.note;
          let changedCount = 0;
          let completed = false;

          try {
            for (const note of freshNotes) {
              if (!note.content) continue;
              const next = formatDocumentContent(note.content, rule);
              if (next === note.content) continue;
              await api.createSystemSnapshot(bookId, note.id, SYSTEM_SNAPSHOT_REASON, "note");
              await api.saveNote({
                id: note.id,
                scope: "book",
                bookId,
                title: note.title,
                tags: note.tags,
                content: next,
                extensions: note.extensions,
              });
              changedCount += 1;
            }
            completed = true;
          } finally {
            if (changedCount > 0) {
              if (ws.currentBook?.id === bookId) {
                try {
                  await ws.refreshBookNotes();
                } catch {
                  // Keep original formatting error if partial refresh also fails
                }
                launcher.notifyAllNotesUpdated();
              }
              ws.notifyMutation();
            }
          }

          if (completed) {
            if (changedCount > 0) {
              ws.showToast(`已完成排版，共整理 ${changedCount} 条笔记`);
            } else {
              ws.showToast("全部笔记排版均已规范，无需调整");
            }
          }
        },
      );
    } catch (err) {
      ws.setError(err);
    } finally {
      sync.resumeAutoSync();
      formatting.value = false;
    }
  }

  return {
    formatting,
    formatBookChapters,
    formatBookOutlines,
    formatBookNotes,
  };
}
