import { ref } from "vue";
import { api } from "@/api/tauri";
import { formatDocumentContent } from "@/editor/novelFormatting";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import {
  formatBlankLineModeLabel,
  useUiStore,
  type DocumentFormattingKind,
} from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { OutlineScope } from "@/types/models";
import { outlineScopeToKey, outlineScopeToSnapshotTargetId } from "@/utils/outlineScope";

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
  const formatting = ref(false);

  async function formatBookChapters() {
    const book = ws.currentBook;
    if (!book || formatting.value) return;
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
    try {
      const flushed = await ws.flushPendingSaves();
      if (!flushed) {
        throw new Error("当前文档保存失败，已中止批量排版以防覆盖最新修改");
      }
      const rule = ui.typography.docFormatting.chapter;
      let changedCount = 0;
      let currentChapterNext: {
        chapterId: string;
        content: string;
        editVersion: number;
      } | null = null;

      for (const ch of chapters) {
        if (ws.currentBook?.id !== bookId) break;
        const wasCurrent = ws.currentChapterId === ch.id;
        const editVerBefore = wasCurrent ? ws.chapterEditVersion : null;
        if (wasCurrent && ws.saveState !== "saved") {
          continue;
        }
        const doc = await api.readChapter(bookId, ch.id);
        if (ws.currentBook?.id !== bookId) break;
        if (
          ws.currentChapterId === ch.id &&
          (!wasCurrent ||
            ws.saveState !== "saved" ||
            ws.chapterEditVersion !== editVerBefore)
        ) {
          continue;
        }
        const next = formatDocumentContent(doc.content, rule);
        if (next === doc.content) continue;
        await api.createSystemSnapshot(bookId, ch.id, SYSTEM_SNAPSHOT_REASON, "chapter");
        if (ws.currentBook?.id !== bookId) break;
        if (
          ws.currentChapterId === ch.id &&
          (!wasCurrent ||
            ws.saveState !== "saved" ||
            ws.chapterEditVersion !== editVerBefore)
        ) {
          continue;
        }
        await api.saveChapter(bookId, ch.id, next, 0);
        changedCount += 1;
        if (wasCurrent && ws.currentChapterId === ch.id && editVerBefore !== null) {
          currentChapterNext = {
            chapterId: ch.id,
            content: next,
            editVersion: editVerBefore,
          };
        }
      }

      if (
        currentChapterNext !== null &&
        ws.currentBook?.id === bookId &&
        ws.currentChapterId === currentChapterNext.chapterId &&
        ws.saveState === "saved" &&
        ws.chapterEditVersion === currentChapterNext.editVersion
      ) {
        ws.applyRestoredChapterContent(currentChapterNext.content);
      }
      if (changedCount > 0) {
        if (ws.currentBook?.id === bookId) {
          await ws.refreshCurrentBookTree();
        }
        ws.notifyMutation();
        ws.showToast(`已完成排版，共整理 ${changedCount} 个章节`);
      } else {
        ws.showToast("全部章节排版均已规范，无需调整");
      }
    } catch (err) {
      ws.setError(err);
    } finally {
      formatting.value = false;
    }
  }

  async function formatBookOutlines() {
    const book = ws.currentBook;
    if (!book || formatting.value) return;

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
    try {
      const flushed = await ws.flushPendingSaves();
      if (!flushed) {
        throw new Error("当前文档保存失败，已中止批量排版以防覆盖最新修改");
      }
      const rule = ui.typography.docFormatting.outline;
      let changedCount = 0;
      let currentChapterOutlineNext: {
        chapterId: string;
        content: string;
        editVersion: number;
      } | null = null;

      for (const scope of scopes) {
        if (ws.currentBook?.id !== bookId) break;
        const docKey = `outline:${outlineScopeToKey(scope)}`;
        if (ws.isDocPendingSave(docKey)) {
          continue;
        }
        const wasCurrentChapterOutline =
          "chapter" in scope && ws.currentChapterId === scope.chapter.chapterId;
        const editVerBefore = wasCurrentChapterOutline ? ws.outlineEditVersion : null;
        if (wasCurrentChapterOutline && ws.outlineSaveState !== "saved") {
          continue;
        }
        const doc = await api.readOutline(bookId, scope);
        if (ws.currentBook?.id !== bookId) break;
        if (ws.isDocPendingSave(docKey)) {
          continue;
        }
        if (
          "chapter" in scope &&
          ws.currentChapterId === scope.chapter.chapterId &&
          (!wasCurrentChapterOutline ||
            ws.outlineSaveState !== "saved" ||
            ws.outlineEditVersion !== editVerBefore)
        ) {
          continue;
        }
        if (!doc.content) continue;
        const next = formatDocumentContent(doc.content, rule);
        if (next === doc.content) continue;
        const targetId = outlineScopeToSnapshotTargetId(scope);
        await api.createSystemSnapshot(bookId, targetId, SYSTEM_SNAPSHOT_REASON, "outline");
        if (ws.currentBook?.id !== bookId) break;
        if (ws.isDocPendingSave(docKey)) {
          continue;
        }
        if (
          "chapter" in scope &&
          ws.currentChapterId === scope.chapter.chapterId &&
          (!wasCurrentChapterOutline ||
            ws.outlineSaveState !== "saved" ||
            ws.outlineEditVersion !== editVerBefore)
        ) {
          continue;
        }
        await api.saveOutline(bookId, scope, next);
        changedCount += 1;
        if (
          wasCurrentChapterOutline &&
          "chapter" in scope &&
          ws.currentChapterId === scope.chapter.chapterId &&
          editVerBefore !== null
        ) {
          currentChapterOutlineNext = {
            chapterId: scope.chapter.chapterId,
            content: next,
            editVersion: editVerBefore,
          };
        }
      }

      if (
        currentChapterOutlineNext !== null &&
        ws.currentBook?.id === bookId &&
        ws.currentChapterId === currentChapterOutlineNext.chapterId &&
        ws.outlineSaveState === "saved" &&
        ws.outlineEditVersion === currentChapterOutlineNext.editVersion
      ) {
        ws.syncChapterOutlineFromTab(
          currentChapterOutlineNext.chapterId,
          currentChapterOutlineNext.content,
          { bookId },
        );
      }
      if (changedCount > 0) {
        launcher.notifyAllOutlinesUpdated();
        ws.notifyMutation();
        ws.showToast(`已完成排版，共整理 ${changedCount} 篇大纲`);
      } else {
        ws.showToast("全部大纲排版均已规范，无需调整");
      }
    } catch (err) {
      ws.setError(err);
    } finally {
      formatting.value = false;
    }
  }

  async function formatBookNotes() {
    const book = ws.currentBook;
    if (!book || formatting.value) return;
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
    try {
      const flushed = await ws.flushPendingSaves();
      if (!flushed) {
        throw new Error("当前文档保存失败，已中止批量排版以防覆盖最新修改");
      }
      const freshNotes = await api.listNotes("book", bookId);
      if (ws.currentBook?.id !== bookId) return;
      const rule = ui.typography.docFormatting.note;
      let changedCount = 0;

      for (const note of freshNotes) {
        if (ws.currentBook?.id !== bookId) break;
        if (ws.isDocPendingSave(`note:${note.id}`)) continue;
        const storeBefore = ws.bookNotes.find((n) => n.id === note.id);
        if (storeBefore && storeBefore.updatedAt !== note.updatedAt) continue;
        if (!note.content) continue;
        const next = formatDocumentContent(note.content, rule);
        if (next === note.content) continue;
        await api.createSystemSnapshot(bookId, note.id, SYSTEM_SNAPSHOT_REASON, "note");
        if (ws.currentBook?.id !== bookId) break;
        if (ws.isDocPendingSave(`note:${note.id}`)) continue;
        const storeAfter = ws.bookNotes.find((n) => n.id === note.id);
        if (!storeAfter || storeAfter.updatedAt !== note.updatedAt) continue;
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

      if (changedCount > 0) {
        if (ws.currentBook?.id === bookId) {
          await ws.refreshBookNotes();
        }
        launcher.notifyAllNotesUpdated();
        ws.notifyMutation();
        ws.showToast(`已完成排版，共整理 ${changedCount} 条笔记`);
      } else {
        ws.showToast("全部笔记排版均已规范，无需调整");
      }
    } catch (err) {
      ws.setError(err);
    } finally {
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
