import { computed, type Ref } from "vue";
import { api } from "@/api/tauri";
import { countMentionedEntities, EntityMatcher } from "@/editor/entityMatcher";
import type { EditorTabInput } from "@/stores/workspace/useWorkspaceTabs";
import type {
  BookMeta,
  EntityCard,
  NoteItem,
  SaveEntityInput,
  SaveNoteInput,
  SnapshotMeta,
  TrashConfig,
  TrashItem,
  WorkspaceIndex,
} from "@/types/models";

export interface UseBookContentActionsDeps {
  workspace: Ref<WorkspaceIndex | null>;
  currentBook: Ref<BookMeta | null>;
  currentChapterId: Ref<string | null>;
  chapterContent: Ref<string>;
  entities: Ref<EntityCard[]>;
  bookNotes: Ref<NoteItem[]>;
  snapshots: Ref<SnapshotMeta[]>;
  trashItems: Ref<TrashItem[]>;
  trashConfig: Ref<TrashConfig>;
  flushPendingSaves: (options?: { excludeDocKeys?: Iterable<string> }) => Promise<boolean>;
  suspendPendingSaves?: (docKeys: Iterable<string>) => void;
  abandonPendingSaves?: (docKeys: Iterable<string>) => void;
  awaitInFlightPendingSaves?: (docKeys: Iterable<string>) => Promise<void>;
  resumePendingSaves?: (docKeys: Iterable<string>) => void;
  applyRestoredChapterContent?: (content: string) => void;
  refreshCurrentBookTree: () => Promise<void>;
  refreshBookCovers: () => Promise<void>;
  replaceTabKey: (oldKey: string, nextTab: EditorTabInput) => void;
  updateTabTitle: (tabKey: string, title: string) => void;
  closeTab: (tabKey: string, options?: { skipFlush?: boolean }) => Promise<void>;
  showToast: (msg: string) => void;
  notifyMutation: (kind?: "typing" | "leave" | "other") => void;
}

/**
 * Manages book-scoped entities (and Aho-Corasick matcher), notes, chapter snapshots, and trash.
 */
export function useBookContentActions(deps: UseBookContentActionsDeps) {
  const entityMatcher = computed(() => new EntityMatcher(deps.entities.value));

  const entityById = computed(() => {
    const map = new Map<string, EntityCard>();
    for (const card of deps.entities.value) {
      map.set(card.id, card);
    }
    return map;
  });

  const mentionedEntitiesInCurrentChapter = computed(() => {
    const counts = countMentionedEntities(entityMatcher.value, deps.chapterContent.value);
    const items: Array<{ card: EntityCard; count: number }> = [];
    for (const [id, count] of counts.entries()) {
      const card = entityById.value.get(id);
      if (card) items.push({ card, count });
    }
    items.sort((a, b) => b.count - a.count);
    return items;
  });

  async function saveEntity(
    input: SaveEntityInput,
    options?: { silent?: boolean },
  ): Promise<EntityCard | null> {
    if (!deps.currentBook.value) return null;
    const bookId = deps.currentBook.value.id;
    const wasNew = !input.id;
    const saved = await api.saveEntity(bookId, input);
    if (deps.currentBook.value?.id === bookId) {
      const freshEntities = await api.listEntities(bookId);
      if (deps.currentBook.value?.id === bookId) {
        deps.entities.value = freshEntities;
        if (wasNew) {
          deps.replaceTabKey("entity:new", {
            key: `entity:${saved.id}`,
            kind: "entity",
            id: saved.id,
            title: saved.name,
          });
        } else {
          deps.updateTabTitle(`entity:${saved.id}`, saved.name);
        }
      }
    }
    if (!options?.silent) {
      deps.showToast(`已保存设定「${saved.name}」`);
    }
    deps.notifyMutation();
    return saved;
  }

  async function reorderEntities(orderedIds: string[]): Promise<void> {
    if (!deps.currentBook.value) return;
    const prev = [...deps.entities.value];
    const byId = new Map(prev.map((e) => [e.id, e]));
    const optimistic: EntityCard[] = [];
    for (const id of orderedIds) {
      const card = byId.get(id);
      if (card) {
        optimistic.push({ ...card, order: optimistic.length });
        byId.delete(id);
      }
    }
    for (const rest of byId.values()) {
      optimistic.push({ ...rest, order: optimistic.length });
    }
    deps.entities.value = optimistic;
    try {
      deps.entities.value = await api.reorderEntities(deps.currentBook.value.id, orderedIds);
      deps.notifyMutation();
    } catch (err) {
      deps.entities.value = prev;
      throw err;
    }
  }

  async function deleteEntity(entityId: string) {
    if (!deps.currentBook.value) return;
    const bookId = deps.currentBook.value.id;
    const targetKey = `entity:${entityId}`;
    const flushed = await deps.flushPendingSaves({ excludeDocKeys: [targetKey] });
    if (!flushed) {
      throw new Error("当前存在未保存成功的修改，请先保存后再删除");
    }
    if (deps.currentBook.value?.id !== bookId) return;
    deps.suspendPendingSaves?.([targetKey]);
    await deps.awaitInFlightPendingSaves?.([targetKey]);
    if (deps.currentBook.value?.id !== bookId) {
      deps.resumePendingSaves?.([targetKey]);
      return;
    }
    try {
      await api.deleteEntity(bookId, entityId);
    } catch (err) {
      deps.resumePendingSaves?.([targetKey]);
      throw err;
    }
    deps.abandonPendingSaves?.([targetKey]);
    if (deps.currentBook.value?.id === bookId) {
      deps.entities.value = await api.listEntities(bookId);
    }
    deps.trashItems.value = await api.listTrash();
    await deps.closeTab(targetKey, { skipFlush: true });
    deps.showToast("设定已移入回收站");
    deps.notifyMutation();
  }

  async function batchDeleteEntities(entityIds: string[]) {
    if (!deps.currentBook.value || entityIds.length === 0) return;
    const bookId = deps.currentBook.value.id;
    const targetKeys = entityIds.map((id) => `entity:${id}`);
    const flushed = await deps.flushPendingSaves({ excludeDocKeys: targetKeys });
    if (!flushed) {
      throw new Error("当前存在未保存成功的修改，请先保存后再删除");
    }
    if (deps.currentBook.value?.id !== bookId) return;
    deps.suspendPendingSaves?.(targetKeys);
    await deps.awaitInFlightPendingSaves?.(targetKeys);
    if (deps.currentBook.value?.id !== bookId) {
      deps.resumePendingSaves?.(targetKeys);
      return;
    }
    const deletedKeys = new Set<string>();
    let firstError: unknown = null;
    try {
      for (const id of entityIds) {
        const targetKey = `entity:${id}`;
        await api.deleteEntity(bookId, id);
        deletedKeys.add(targetKey);
        deps.abandonPendingSaves?.([targetKey]);
        await deps.closeTab(targetKey, { skipFlush: true });
      }
    } catch (err) {
      firstError = err;
    } finally {
      const remainingKeys = targetKeys.filter((k) => !deletedKeys.has(k));
      if (remainingKeys.length > 0) {
        deps.resumePendingSaves?.(remainingKeys);
      }
      if (deletedKeys.size > 0) {
        if (deps.currentBook.value?.id === bookId) {
          deps.entities.value = await api.listEntities(bookId).catch((err) => {
            if (!firstError) firstError = err;
            return deps.entities.value;
          });
        }
        deps.trashItems.value = await api.listTrash().catch((err) => {
          if (!firstError) firstError = err;
          return deps.trashItems.value;
        });
        deps.notifyMutation();
      }
    }
    if (firstError) {
      throw firstError;
    }
    deps.showToast(`已将 ${deletedKeys.size} 条设定移入回收站`);
  }

  async function batchUpdateEntityTags(
    entityIds: string[],
    mode: "add" | "remove" | "replace",
    tags: string[],
  ) {
    if (!deps.currentBook.value || entityIds.length === 0) return;
    const bookId = deps.currentBook.value.id;
    const flushed = await deps.flushPendingSaves();
    if (!flushed) {
      throw new Error("当前存在未保存成功的修改，请先保存后再批量修改标签");
    }
    if (deps.currentBook.value?.id !== bookId) return;
    const freshEntities = await api.listEntities(bookId);
    if (deps.currentBook.value?.id !== bookId) return;
    const cleanTags = tags.map((t) => t.trim()).filter(Boolean);
    const idSet = new Set(entityIds);
    let updated = 0;
    for (const card of freshEntities) {
      if (!idSet.has(card.id)) continue;
      let nextTags: string[];
      if (mode === "replace") {
        nextTags = [...cleanTags];
      } else if (mode === "add") {
        const set = new Set(card.tags);
        for (const t of cleanTags) set.add(t);
        nextTags = Array.from(set);
      } else {
        const rm = new Set(cleanTags);
        nextTags = card.tags.filter((t) => !rm.has(t));
      }
      await api.saveEntity(bookId, {
        id: card.id,
        name: card.name,
        icon: card.icon,
        aliases: card.aliases,
        highlightEnabled: card.highlightEnabled,
        colorToken: card.colorToken,
        summaryFields: card.summaryFields,
        detailMarkdown: card.detailMarkdown,
        tags: nextTags,
        extensions: card.extensions,
      });
      updated += 1;
    }
    if (deps.currentBook.value?.id === bookId) {
      deps.entities.value = await api.listEntities(bookId);
    }
    deps.showToast(`已更新 ${updated} 条设定的标签`);
    deps.notifyMutation();
  }

  async function saveNote(input: SaveNoteInput): Promise<NoteItem> {
    const bookId = input.bookId ?? deps.currentBook.value?.id ?? null;
    const wasNew = !input.id;
    const saved = await api.saveNote({
      ...input,
      scope: "book",
      bookId,
    });
    if (bookId && deps.currentBook.value?.id === bookId) {
      const freshNotes = await api.listNotes("book", bookId);
      if (deps.currentBook.value?.id === bookId) {
        deps.bookNotes.value = freshNotes;
        if (wasNew) {
          deps.replaceTabKey("note:new", {
            key: `note:${saved.id}`,
            kind: "note",
            id: saved.id,
            title: saved.title || "无标题笔记",
          });
        } else {
          deps.updateTabTitle(`note:${saved.id}`, saved.title || "无标题笔记");
        }
      }
    }
    deps.notifyMutation();
    return saved;
  }

  async function deleteNote(noteId: string) {
    if (!deps.currentBook.value) return;
    const bookId = deps.currentBook.value.id;
    const targetKey = `note:${noteId}`;
    const flushed = await deps.flushPendingSaves({ excludeDocKeys: [targetKey] });
    if (!flushed) {
      throw new Error("当前存在未保存成功的修改，请先保存后再删除");
    }
    if (deps.currentBook.value?.id !== bookId) return;
    deps.suspendPendingSaves?.([targetKey]);
    await deps.awaitInFlightPendingSaves?.([targetKey]);
    if (deps.currentBook.value?.id !== bookId) {
      deps.resumePendingSaves?.([targetKey]);
      return;
    }
    try {
      await api.deleteNote("book", bookId, noteId);
    } catch (err) {
      deps.resumePendingSaves?.([targetKey]);
      throw err;
    }
    deps.abandonPendingSaves?.([targetKey]);
    if (deps.currentBook.value?.id === bookId) {
      deps.bookNotes.value = await api.listNotes("book", bookId);
    }
    deps.trashItems.value = await api.listTrash();
    await deps.closeTab(targetKey, { skipFlush: true });
    deps.showToast("笔记已移入回收站");
    deps.notifyMutation();
  }

  async function batchDeleteNotes(noteIds: string[]) {
    if (!deps.currentBook.value || noteIds.length === 0) return;
    const bookId = deps.currentBook.value.id;
    const targetKeys = noteIds.map((id) => `note:${id}`);
    const flushed = await deps.flushPendingSaves({ excludeDocKeys: targetKeys });
    if (!flushed) {
      throw new Error("当前存在未保存成功的修改，请先保存后再删除");
    }
    if (deps.currentBook.value?.id !== bookId) return;
    deps.suspendPendingSaves?.(targetKeys);
    await deps.awaitInFlightPendingSaves?.(targetKeys);
    if (deps.currentBook.value?.id !== bookId) {
      deps.resumePendingSaves?.(targetKeys);
      return;
    }
    const deletedKeys = new Set<string>();
    let firstError: unknown = null;
    try {
      for (const id of noteIds) {
        const targetKey = `note:${id}`;
        await api.deleteNote("book", bookId, id);
        deletedKeys.add(targetKey);
        deps.abandonPendingSaves?.([targetKey]);
        await deps.closeTab(targetKey, { skipFlush: true });
      }
    } catch (err) {
      firstError = err;
    } finally {
      const remainingKeys = targetKeys.filter((k) => !deletedKeys.has(k));
      if (remainingKeys.length > 0) {
        deps.resumePendingSaves?.(remainingKeys);
      }
      if (deletedKeys.size > 0) {
        if (deps.currentBook.value?.id === bookId) {
          deps.bookNotes.value = await api.listNotes("book", bookId).catch((err) => {
            if (!firstError) firstError = err;
            return deps.bookNotes.value;
          });
        }
        deps.trashItems.value = await api.listTrash().catch((err) => {
          if (!firstError) firstError = err;
          return deps.trashItems.value;
        });
        deps.notifyMutation();
      }
    }
    if (firstError) {
      throw firstError;
    }
    deps.showToast(`已将 ${deletedKeys.size} 条笔记移入回收站`);
  }

  async function batchUpdateNoteTags(
    noteIds: string[],
    mode: "add" | "remove" | "replace",
    tags: string[],
  ) {
    if (!deps.currentBook.value || noteIds.length === 0) return;
    const bookId = deps.currentBook.value.id;
    const flushed = await deps.flushPendingSaves();
    if (!flushed) {
      throw new Error("当前存在未保存成功的修改，请先保存后再批量修改标签");
    }
    if (deps.currentBook.value?.id !== bookId) return;
    const freshNotes = await api.listNotes("book", bookId);
    if (deps.currentBook.value?.id !== bookId) return;
    const cleanTags = tags.map((t) => t.trim()).filter(Boolean);
    const idSet = new Set(noteIds);
    let updated = 0;
    for (const note of freshNotes) {
      if (!idSet.has(note.id)) continue;
      let nextTags: string[];
      if (mode === "replace") {
        nextTags = [...cleanTags];
      } else if (mode === "add") {
        const set = new Set(note.tags);
        for (const t of cleanTags) set.add(t);
        nextTags = Array.from(set);
      } else {
        const rm = new Set(cleanTags);
        nextTags = note.tags.filter((t) => !rm.has(t));
      }
      await api.saveNote({
        id: note.id,
        scope: "book",
        bookId,
        title: note.title,
        tags: nextTags,
        content: note.content,
        extensions: note.extensions,
      });
      updated += 1;
    }
    if (deps.currentBook.value?.id === bookId) {
      deps.bookNotes.value = await api.listNotes("book", bookId);
    }
    deps.showToast(`已更新 ${updated} 条笔记的标签`);
    deps.notifyMutation();
  }

  async function reorderNotes(orderedIds: string[]): Promise<void> {
    if (!deps.currentBook.value) return;
    const prev = [...deps.bookNotes.value];
    const byId = new Map(prev.map((n) => [n.id, n]));
    const optimistic: NoteItem[] = [];
    for (const id of orderedIds) {
      const note = byId.get(id);
      if (note) {
        optimistic.push({ ...note, order: optimistic.length });
        byId.delete(id);
      }
    }
    for (const rest of byId.values()) {
      optimistic.push({ ...rest, order: optimistic.length });
    }
    deps.bookNotes.value = optimistic;
    try {
      deps.bookNotes.value = await api.reorderNotes("book", deps.currentBook.value.id, orderedIds);
      deps.notifyMutation();
    } catch (err) {
      deps.bookNotes.value = prev;
      throw err;
    }
  }

  async function createManualSnapshot() {
    if (!deps.currentBook.value || !deps.currentChapterId.value) return;
    const ok = await deps.flushPendingSaves();
    if (!ok) {
      throw new Error("当前修改尚未保存成功，已中止创建快照以防漏存最新内容");
    }
    await api.createManualSnapshot(deps.currentBook.value.id, deps.currentChapterId.value);
    deps.snapshots.value = await api.listSnapshots(
      deps.currentBook.value.id,
      deps.currentChapterId.value,
    );
    deps.showToast("已保存当前章节快照");
  }

  async function restoreSnapshot(snapshotId: string) {
    if (!deps.currentBook.value || !deps.currentChapterId.value) return;
    const ok = await deps.flushPendingSaves();
    if (!ok) {
      throw new Error("当前修改尚未保存成功，已中止恢复快照以防覆盖未落盘内容");
    }
    const content = await api.restoreSnapshot(
      deps.currentBook.value.id,
      deps.currentChapterId.value,
      snapshotId,
    );
    if (deps.applyRestoredChapterContent) {
      deps.applyRestoredChapterContent(content);
    } else {
      deps.chapterContent.value = content;
    }
    await deps.refreshCurrentBookTree();
    deps.snapshots.value = await api.listSnapshots(
      deps.currentBook.value.id,
      deps.currentChapterId.value,
    );
    deps.showToast("已恢复至选定历史快照（原稿已自动留档备份）");
    deps.notifyMutation();
  }

  async function refreshTrash() {
    const [items, cfg] = await Promise.all([api.listTrash(), api.getTrashConfig()]);
    deps.trashItems.value = items;
    deps.trashConfig.value = cfg;
  }

  async function updateTrashConfig(autoPurgeDays: number) {
    const cfg = await api.setTrashConfig(autoPurgeDays);
    deps.trashConfig.value = cfg;
    deps.trashItems.value = await api.listTrash();
    deps.showToast(
      autoPurgeDays === 0
        ? "已关闭回收站自动清理"
        : `已设置回收站自动清理时长为 ${autoPurgeDays} 天`,
    );
  }

  async function restoreTrashItem(trashId: string) {
    const item = await api.restoreTrashItem(trashId);
    deps.workspace.value = await api.getWorkspace();
    deps.trashItems.value = await api.listTrash();
    await deps.refreshBookCovers();
    if (deps.currentBook.value) {
      await deps.refreshCurrentBookTree();
      deps.entities.value = await api.listEntities(deps.currentBook.value.id);
      deps.bookNotes.value = await api.listNotes("book", deps.currentBook.value.id);
    }
    deps.showToast(`已从回收站还原「${item.title}」`);
    deps.notifyMutation();
  }

  async function purgeTrashItem(trashId: string) {
    await api.purgeTrashItem(trashId);
    deps.trashItems.value = await api.listTrash();
  }

  async function emptyTrash() {
    await api.emptyTrash();
    deps.trashItems.value = [];
    deps.showToast("已清空回收站");
  }

  return {
    entityMatcher,
    entityById,
    mentionedEntitiesInCurrentChapter,
    saveEntity,
    reorderEntities,
    deleteEntity,
    batchDeleteEntities,
    batchUpdateEntityTags,
    saveNote,
    reorderNotes,
    deleteNote,
    batchDeleteNotes,
    batchUpdateNoteTags,
    createManualSnapshot,
    restoreSnapshot,
    refreshTrash,
    updateTrashConfig,
    restoreTrashItem,
    purgeTrashItem,
    emptyTrash,
  };
}
