import { computed, type Ref } from "vue";
import { api } from "@/api/tauri";
import type { BookMeta, EntityCard, NoteItem, OutlineScope } from "@/types/models";
import { outlineScopeToSnapshotTargetId } from "@/utils/outlineScope";

export interface UseOutlineAndTagActionsDeps {
  currentBook: Ref<BookMeta | null>;
  entities: Ref<EntityCard[]>;
  bookNotes: Ref<NoteItem[]>;
  currentChapterId: Ref<string | null>;
  flushPendingSaves?: (options?: { excludeDocKeys?: Iterable<string> }) => Promise<boolean>;
  suspendPendingSaves?: (docKeys: Iterable<string>) => void;
  abandonPendingSaves?: (docKeys: Iterable<string>) => void;
  awaitInFlightPendingSaves?: (docKeys: Iterable<string>) => Promise<void>;
  resumePendingSaves?: (docKeys: Iterable<string>) => void;
  syncChapterOutlineFromTab: (
    chapterId: string,
    content: string,
    options?: { bookId?: string; force?: boolean },
  ) => void;
  onOutlineCleared?: (targetId: string) => void;
  onOutlinesCleared?: () => void;
  refreshCurrentBookTree: () => Promise<void>;
  updateTabTitle: (tabKey: string, title: string) => void;
  closeTab: (tabKey: string, options?: { skipFlush?: boolean }) => Promise<void>;
  showToast: (msg: string) => void;
  notifyMutation: (kind?: "typing" | "leave" | "other") => void;
}

/**
 * Manages book-level outlines (CRUD, batch delete/clear, reordering)
 * and cross-item entity/note tag ordering & deletion.
 */
export function useOutlineAndTagActions(deps: UseOutlineAndTagActionsDeps) {
  const orderedBookOutlines = computed(() => {
    if (!deps.currentBook.value) return [];
    return [...(deps.currentBook.value.bookOutlines ?? [])].sort((a, b) => a.order - b.order);
  });

  async function createBookOutline(title: string) {
    if (!deps.currentBook.value) return null;
    const created = await api.createBookOutline(deps.currentBook.value.id, title);
    await deps.refreshCurrentBookTree();
    deps.showToast(`已新建总纲「${created.title}」`);
    deps.notifyMutation();
    return created;
  }

  async function renameBookOutline(outlineId: string, title: string) {
    if (!deps.currentBook.value) return null;
    const updated = await api.updateBookOutline(deps.currentBook.value.id, outlineId, title);
    await deps.refreshCurrentBookTree();
    deps.updateTabTitle(`outline:book:${outlineId}`, `总纲 · ${updated.title}`);
    deps.notifyMutation();
    return updated;
  }

  async function ensureFlushed(excludeDocKeys?: Iterable<string>) {
    if (!deps.flushPendingSaves) return;
    const flushed = await deps.flushPendingSaves(
      excludeDocKeys ? { excludeDocKeys } : undefined,
    );
    if (!flushed) {
      throw new Error("当前存在未保存成功的修改，请先保存后再执行操作");
    }
  }

  async function deleteBookOutline(outlineId: string) {
    if (!deps.currentBook.value) return;
    const bookId = deps.currentBook.value.id;
    const targetKey = `outline:book:${outlineId}`;
    await ensureFlushed([targetKey]);
    if (deps.currentBook.value?.id !== bookId) return;
    deps.suspendPendingSaves?.([targetKey]);
    await deps.awaitInFlightPendingSaves?.([targetKey]);
    if (deps.currentBook.value?.id !== bookId) {
      deps.resumePendingSaves?.([targetKey]);
      return;
    }
    try {
      deps.currentBook.value = await api.deleteBookOutline(bookId, outlineId);
    } catch (err) {
      deps.resumePendingSaves?.([targetKey]);
      throw err;
    }
    deps.abandonPendingSaves?.([targetKey]);
    await deps.closeTab(targetKey, { skipFlush: true });
    deps.showToast("已删除总纲");
    deps.notifyMutation();
  }

  async function batchDeleteBookOutlines(outlineIds: string[]) {
    if (!deps.currentBook.value || outlineIds.length === 0) return;
    const bookId = deps.currentBook.value.id;
    const targetKeys = outlineIds.map((id) => `outline:book:${id}`);
    await ensureFlushed(targetKeys);
    if (deps.currentBook.value?.id !== bookId) return;
    deps.suspendPendingSaves?.(targetKeys);
    await deps.awaitInFlightPendingSaves?.(targetKeys);
    if (deps.currentBook.value?.id !== bookId) {
      deps.resumePendingSaves?.(targetKeys);
      return;
    }
    const deletedKeys = new Set<string>();
    let firstError: unknown = null;
    for (const id of outlineIds) {
      const targetKey = `outline:book:${id}`;
      try {
        deps.currentBook.value = await api.deleteBookOutline(bookId, id);
        deletedKeys.add(targetKey);
        deps.abandonPendingSaves?.([targetKey]);
        await deps.closeTab(targetKey, { skipFlush: true });
      } catch (err) {
        if (!firstError) firstError = err;
      }
    }
    const remainingKeys = targetKeys.filter((k) => !deletedKeys.has(k));
    if (remainingKeys.length > 0) {
      deps.resumePendingSaves?.(remainingKeys);
    }
    if (deletedKeys.size > 0) {
      deps.showToast(`已删除 ${deletedKeys.size} 份总纲`);
      deps.notifyMutation();
    }
    if (firstError) {
      await deps.refreshCurrentBookTree().catch(() => {});
      throw firstError;
    }
  }

  async function batchClearOutlines(scopes: OutlineScope[]) {
    if (!deps.currentBook.value || scopes.length === 0) return;
    const bookId = deps.currentBook.value.id;
    await ensureFlushed();
    if (deps.currentBook.value?.id !== bookId) return;
    let clearedCount = 0;
    let firstError: unknown = null;
    for (const scope of scopes) {
      try {
        await api.saveOutline(bookId, scope, "");
        if ("chapter" in scope && deps.currentChapterId.value === scope.chapter.chapterId) {
          deps.syncChapterOutlineFromTab(scope.chapter.chapterId, "", { bookId, force: true });
        }
        deps.onOutlineCleared?.(outlineScopeToSnapshotTargetId(scope));
        clearedCount += 1;
      } catch (err) {
        if (!firstError) firstError = err;
      }
    }
    if (clearedCount > 0) {
      deps.onOutlinesCleared?.();
      deps.showToast(
        clearedCount === 1 ? "已清空大纲内容" : `已清空 ${clearedCount} 篇大纲内容`,
      );
      deps.notifyMutation();
    }
    if (firstError) throw firstError;
  }

  async function reorderBookOutlines(outlineIds: string[]) {
    if (!deps.currentBook.value) return;
    const prev = [...(deps.currentBook.value.bookOutlines ?? [])];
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
    deps.currentBook.value = { ...deps.currentBook.value, bookOutlines: optimistic };
    try {
      const next = await api.reorderBookOutlines(deps.currentBook.value.id, outlineIds);
      if (deps.currentBook.value) {
        deps.currentBook.value = { ...deps.currentBook.value, bookOutlines: next };
      }
      deps.notifyMutation();
    } catch (err) {
      if (deps.currentBook.value) {
        deps.currentBook.value = { ...deps.currentBook.value, bookOutlines: prev };
      }
      throw err;
    }
  }

  async function saveTagOrder(kind: "entity" | "note", order: string[]) {
    if (!deps.currentBook.value) return;
    const updated = await api.updateBook(
      kind === "entity"
        ? { bookId: deps.currentBook.value.id, entityTagOrder: order }
        : { bookId: deps.currentBook.value.id, noteTagOrder: order },
    );
    deps.currentBook.value = updated;
    deps.notifyMutation();
  }

  async function deleteTagAcrossItems(kind: "entity" | "note", tag: string) {
    if (!deps.currentBook.value) return;
    await ensureFlushed();
    const bid = deps.currentBook.value.id;
    let firstError: unknown = null;
    if (kind === "entity") {
      const affected = deps.entities.value.filter((e) => e.tags.includes(tag));
      for (const card of affected) {
        try {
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
        } catch (err) {
          if (!firstError) firstError = err;
        }
      }
      deps.entities.value = await api.listEntities(bid);
      if (!firstError) {
        const nextOrder = (deps.currentBook.value.entityTagOrder ?? []).filter((t) => t !== tag);
        await saveTagOrder("entity", nextOrder);
      }
    } else {
      const affected = deps.bookNotes.value.filter((n) => n.tags.includes(tag));
      for (const note of affected) {
        try {
          await api.saveNote({
            id: note.id,
            scope: "book",
            bookId: bid,
            title: note.title,
            tags: note.tags.filter((t) => t !== tag),
            content: note.content,
            extensions: note.extensions,
          });
        } catch (err) {
          if (!firstError) firstError = err;
        }
      }
      deps.bookNotes.value = await api.listNotes("book", bid);
      if (!firstError) {
        const nextOrder = (deps.currentBook.value.noteTagOrder ?? []).filter((t) => t !== tag);
        await saveTagOrder("note", nextOrder);
      }
    }
    if (firstError) throw firstError;
    deps.showToast(`已删除标签「${tag}」`);
    deps.notifyMutation();
  }

  return {
    orderedBookOutlines,
    createBookOutline,
    renameBookOutline,
    deleteBookOutline,
    batchDeleteBookOutlines,
    batchClearOutlines,
    reorderBookOutlines,
    saveTagOrder,
    deleteTagAcrossItems,
  };
}
