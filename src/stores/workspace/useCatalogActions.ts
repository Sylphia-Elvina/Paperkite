import { computed, type Ref } from "vue";
import { api } from "@/api/tauri";
import type { BookMeta, ChapterMeta, TrashItem, VolumeMeta, WorkspaceIndex } from "@/types/models";
import {
  buildCatalogRenumberPlan,
  computeNextOrdinal,
  formatNumberingPrefix,
  parseBookNumberingOverride,
  sortItemsByTitleOrdinal,
  type BookNumberingOverride,
  type CatalogNumberingConfig,
  type RenumberChangeItem,
} from "@/utils/numbering";

export interface UseCatalogActionsDeps {
  workspace: Ref<WorkspaceIndex | null>;
  currentBook: Ref<BookMeta | null>;
  trashItems: Ref<TrashItem[]>;
  getGlobalNumbering: () => CatalogNumberingConfig;
  flushPendingSaves: (options?: { excludeDocKeys?: Iterable<string> }) => Promise<boolean>;
  suspendPendingSaves?: (docKeys: Iterable<string>) => void;
  abandonPendingSaves?: (docKeys: Iterable<string>) => void;
  awaitInFlightPendingSaves?: (docKeys: Iterable<string>) => Promise<void>;
  resumePendingSaves?: (docKeys: Iterable<string>) => void;
  refreshCurrentBookTree: () => Promise<void>;
  openChapterTab: (chapterId: string) => Promise<void>;
  closeTab: (tabKey: string, options?: { skipFlush?: boolean }) => Promise<void>;
  updateTabTitle: (tabKey: string, title: string) => void;
  showToast: (
    msg: string,
    action?: { label: string; onClick: () => void | Promise<void> } | null,
  ) => void;
  notifyMutation: (kind?: "typing" | "leave" | "other") => void;
}

/**
 * Manages book catalog tree ordering, volume/chapter CRUD, auto-numbering rules,
 * ordinal sorting, and batch renumbering.
 */
export function useCatalogActions(deps: UseCatalogActionsDeps) {
  const EMPTY_CHAPTERS: ChapterMeta[] = [];

  const chaptersByVolumeMap = computed<Map<string | null, ChapterMeta[]>>(() => {
    const map = new Map<string | null, ChapterMeta[]>();
    const book = deps.currentBook.value;
    if (!book) return map;
    for (const ch of book.chapters) {
      const key = ch.volumeId ?? null;
      let list = map.get(key);
      if (!list) {
        list = [];
        map.set(key, list);
      }
      list.push(ch);
    }
    for (const list of map.values()) {
      list.sort((a, b) => a.order - b.order);
    }
    return map;
  });

  const rootChapters = computed(() => chaptersByVolumeMap.value.get(null) ?? EMPTY_CHAPTERS);

  const orderedVolumes = computed(() => {
    if (!deps.currentBook.value) return [];
    return [...deps.currentBook.value.volumes].sort((a, b) => a.order - b.order);
  });

  function chaptersInVolume(volumeId: string): ChapterMeta[] {
    return chaptersByVolumeMap.value.get(volumeId) ?? EMPTY_CHAPTERS;
  }

  const currentBookNumberingOverride = computed<BookNumberingOverride>(() =>
    parseBookNumberingOverride(deps.currentBook.value?.extensions, deps.getGlobalNumbering()),
  );

  const effectiveNumberingConfig = computed<CatalogNumberingConfig>(() => {
    const ov = currentBookNumberingOverride.value;
    return ov.enabled ? ov.config : deps.getGlobalNumbering();
  });

  function getNextVolumeTitlePrefix(): string {
    const cfg = effectiveNumberingConfig.value;
    const titles = orderedVolumes.value.map((v) => v.title);
    const nextIdx = computeNextOrdinal(titles, "volume");
    return formatNumberingPrefix("volume", cfg.volumeStyle, nextIdx);
  }

  function getNextChapterTitlePrefix(volumeId: string | null): string {
    const cfg = effectiveNumberingConfig.value;
    let titles: string[];
    if (cfg.chapterCountMode === "volume") {
      titles =
        volumeId === null
          ? rootChapters.value.map((c) => c.title)
          : chaptersInVolume(volumeId).map((c) => c.title);
    } else {
      titles = (deps.currentBook.value?.chapters ?? []).map((c) => c.title);
    }
    const nextIdx = computeNextOrdinal(titles, "chapter");
    return formatNumberingPrefix("chapter", cfg.chapterStyle, nextIdx);
  }

  async function saveBookNumberingOverride(override: BookNumberingOverride) {
    if (!deps.currentBook.value) return;
    deps.currentBook.value = await api.updateBook({
      bookId: deps.currentBook.value.id,
      extensions: {
        numbering: override,
      },
    });
    deps.showToast(override.enabled ? "已保存本书独立编号设置" : "已恢复跟随全局编号设置");
    deps.notifyMutation();
  }

  async function applyCatalogReorder(
    volumes: Array<{ id: string; order: number }>,
    chapters: Array<{ id: string; volumeId: string | null; order: number }>,
    options?: { toastText?: string; allowUndo?: boolean },
  ) {
    if (!deps.currentBook.value) return;
    const bookId = deps.currentBook.value.id;
    const prevVolumes = deps.currentBook.value.volumes.map((v) => ({ id: v.id, order: v.order }));
    const prevChapters = deps.currentBook.value.chapters.map((c) => ({
      id: c.id,
      volumeId: c.volumeId,
      order: c.order,
    }));

    deps.currentBook.value = await api.reorderCatalog({
      bookId,
      volumes,
      chapters,
    });
    deps.notifyMutation();

    if (options?.allowUndo !== false) {
      deps.showToast(options?.toastText ?? "已调整目录顺序", {
        label: "撤销",
        onClick: async () => {
          if (deps.currentBook.value?.id !== bookId) return;
          deps.currentBook.value = await api.reorderCatalog({
            bookId,
            volumes: prevVolumes,
            chapters: prevChapters,
          });
          deps.notifyMutation();
          deps.showToast("已恢复上一步目录顺序");
        },
      });
    }
  }

  async function sortCatalogByOrdinal() {
    if (!deps.currentBook.value) return;
    const sortedVols = sortItemsByTitleOrdinal(orderedVolumes.value, "volume");
    const sortedRoot = sortItemsByTitleOrdinal(rootChapters.value, "chapter");

    const chapterUpdates: Array<{ id: string; volumeId: string | null; order: number }> = [];
    sortedRoot.forEach((c, order) => {
      chapterUpdates.push({ id: c.id, volumeId: null, order });
    });
    for (const vol of sortedVols) {
      const sortedChs = sortItemsByTitleOrdinal([...chaptersInVolume(vol.id)], "chapter");
      sortedChs.forEach((c, order) => {
        chapterUpdates.push({ id: c.id, volumeId: vol.id, order });
      });
    }

    const volumeChanged = sortedVols.some((v, idx) => v.id !== orderedVolumes.value[idx]?.id);
    const rootChanged = sortedRoot.some((c, idx) => c.id !== rootChapters.value[idx]?.id);
    const volChChanged = sortedVols.some((vol) => {
      const orig = chaptersInVolume(vol.id);
      const next = sortItemsByTitleOrdinal([...orig], "chapter");
      return next.some((c, idx) => c.id !== orig[idx]?.id);
    });

    if (!volumeChanged && !rootChanged && !volChChanged) {
      deps.showToast("当前目录已按序号整齐排列，无需调整");
      return;
    }

    await applyCatalogReorder(
      sortedVols.map((v, order) => ({ id: v.id, order })),
      chapterUpdates,
      { toastText: "已按标题序号一键归位", allowUndo: true },
    );
  }

  function previewCatalogRenumber(): RenumberChangeItem[] {
    if (!deps.currentBook.value) return [];
    return buildCatalogRenumberPlan(
      orderedVolumes.value,
      rootChapters.value,
      (vid) => [...chaptersInVolume(vid)],
      effectiveNumberingConfig.value,
    );
  }

  async function applyCatalogRenumber(items: RenumberChangeItem[]) {
    if (!deps.currentBook.value || items.length === 0) return;
    const bookId = deps.currentBook.value.id;
    for (const item of items) {
      if (item.kind === "volume") {
        await api.updateVolume({ bookId, volumeId: item.id, title: item.newTitle });
        deps.updateTabTitle(`outline:vol:${item.id}`, `卷纲 · ${item.newTitle}`);
      } else {
        await api.updateChapterMeta({ bookId, chapterId: item.id, title: item.newTitle });
        deps.updateTabTitle(`chapter:${item.id}`, item.newTitle);
        deps.updateTabTitle(`outline:chap:${item.id}`, `章纲 · ${item.newTitle}`);
      }
    }
    await deps.refreshCurrentBookTree();
    deps.notifyMutation();
    deps.showToast(`已按当前顺序重编号 ${items.length} 项标题`);
  }

  async function createVolume(title: string): Promise<VolumeMeta | null> {
    if (!deps.currentBook.value) return null;
    const created = await api.createVolume(deps.currentBook.value.id, title);
    await deps.refreshCurrentBookTree();
    deps.showToast(`已新建分卷「${title}」`);
    deps.notifyMutation();
    return created;
  }

  async function toggleVolumeCollapse(volumeId: string) {
    if (!deps.currentBook.value) return;
    const vol = deps.currentBook.value.volumes.find((v) => v.id === volumeId);
    if (!vol) return;
    vol.collapsed = !vol.collapsed;
    await api.updateVolume({
      bookId: deps.currentBook.value.id,
      volumeId,
      collapsed: vol.collapsed,
    });
  }

  async function renameVolume(volumeId: string, title: string) {
    if (!deps.currentBook.value) return;
    await api.updateVolume({ bookId: deps.currentBook.value.id, volumeId, title });
    await deps.refreshCurrentBookTree();
    deps.updateTabTitle(`outline:vol:${volumeId}`, `卷纲 · ${title}`);
    deps.notifyMutation();
  }

  async function deleteVolume(volumeId: string, deleteChapters: boolean) {
    if (!deps.currentBook.value) return;
    const bookId = deps.currentBook.value.id;
    const removedChapterIds = deleteChapters
      ? deps.currentBook.value.chapters.filter((c) => c.volumeId === volumeId).map((c) => c.id)
      : [];
    const targetKeys = [
      `outline:vol:${volumeId}`,
      ...removedChapterIds.flatMap((cid) => [`chapter:${cid}`, `outline:chap:${cid}`]),
    ];
    const flushed = await deps.flushPendingSaves({ excludeDocKeys: targetKeys });
    if (!flushed) {
      throw new Error("当前存在未保存成功的修改，请先保存后再删除");
    }
    deps.suspendPendingSaves?.(targetKeys);
    await deps.awaitInFlightPendingSaves?.(targetKeys);
    try {
      deps.currentBook.value = await api.deleteVolume(bookId, volumeId, deleteChapters);
    } catch (err) {
      deps.resumePendingSaves?.(targetKeys);
      throw err;
    }
    deps.abandonPendingSaves?.(targetKeys);
    deps.workspace.value = await api.getWorkspace();
    deps.trashItems.value = await api.listTrash();
    await deps.closeTab(`outline:vol:${volumeId}`, { skipFlush: true });
    for (const cid of removedChapterIds) {
      await deps.closeTab(`chapter:${cid}`, { skipFlush: true });
      await deps.closeTab(`outline:chap:${cid}`, { skipFlush: true });
    }
    deps.showToast(deleteChapters ? "分卷及章节已移入回收站" : "分卷已移除，章节保留为无卷章节");
    deps.notifyMutation();
  }

  async function createChapter(
    volumeId: string | null,
    title: string,
    options?: { openTab?: boolean },
  ): Promise<ChapterMeta | null> {
    if (!deps.currentBook.value) return null;
    const flushed = await deps.flushPendingSaves();
    if (!flushed) {
      throw new Error("当前存在未保存成功的修改，请先重试保存后再新建章节");
    }
    const ch = await api.createChapter(deps.currentBook.value.id, volumeId, title);
    await deps.refreshCurrentBookTree();
    if (options?.openTab !== false) {
      await deps.openChapterTab(ch.id);
    }
    deps.showToast(`已新建章节「${ch.title}」`);
    deps.notifyMutation();
    return ch;
  }

  async function renameChapter(chapterId: string, title: string) {
    if (!deps.currentBook.value) return;
    const updated = await api.updateChapterMeta({
      bookId: deps.currentBook.value.id,
      chapterId,
      title,
    });
    const target = deps.currentBook.value.chapters.find((c) => c.id === chapterId);
    if (target) target.title = updated.title;
    deps.updateTabTitle(`chapter:${chapterId}`, updated.title);
    deps.updateTabTitle(`outline:chap:${chapterId}`, `章纲 · ${updated.title}`);
    deps.notifyMutation();
  }

  async function moveChapterOrder(chapterId: string, direction: -1 | 1) {
    if (!deps.currentBook.value) return;
    const target = deps.currentBook.value.chapters.find((c) => c.id === chapterId);
    if (!target) return;
    const siblings = [
      ...(target.volumeId === null ? rootChapters.value : chaptersInVolume(target.volumeId)),
    ];
    const idx = siblings.findIndex((c) => c.id === chapterId);
    const swapIdx = idx + direction;
    if (idx === -1 || swapIdx < 0 || swapIdx >= siblings.length) return;

    [siblings[idx], siblings[swapIdx]] = [siblings[swapIdx], siblings[idx]];
    await applyCatalogReorder(
      orderedVolumes.value.map((v, order) => ({ id: v.id, order })),
      siblings.map((c, order) => ({ id: c.id, volumeId: target.volumeId, order })),
    );
  }

  async function moveChapterToVolume(chapterId: string, targetVolumeId: string | null) {
    if (!deps.currentBook.value) return;
    const target = deps.currentBook.value.chapters.find((c) => c.id === chapterId);
    if (!target || target.volumeId === targetVolumeId) return;

    const targetSiblings = [
      ...(targetVolumeId === null ? rootChapters.value : chaptersInVolume(targetVolumeId)),
      target,
    ];
    const updates = targetSiblings.map((c, order) => ({
      id: c.id,
      volumeId: targetVolumeId,
      order,
    }));
    const sourceSiblings = (
      target.volumeId === null ? rootChapters.value : chaptersInVolume(target.volumeId)
    ).filter((c) => c.id !== target.id);
    sourceSiblings.forEach((c, order) => {
      updates.push({ id: c.id, volumeId: target.volumeId, order });
    });

    await applyCatalogReorder(
      orderedVolumes.value.map((v, order) => ({ id: v.id, order })),
      updates,
    );
  }

  async function moveVolumeOrder(volumeId: string, direction: -1 | 1) {
    if (!deps.currentBook.value) return;
    const list = [...orderedVolumes.value];
    const idx = list.findIndex((v) => v.id === volumeId);
    const swapIdx = idx + direction;
    if (idx === -1 || swapIdx < 0 || swapIdx >= list.length) return;
    [list[idx], list[swapIdx]] = [list[swapIdx], list[idx]];
    const allChapters = deps.currentBook.value.chapters.map((c) => ({
      id: c.id,
      volumeId: c.volumeId,
      order: c.order,
    }));
    await applyCatalogReorder(
      list.map((v, order) => ({ id: v.id, order })),
      allChapters,
    );
  }

  async function deleteChapter(chapterId: string) {
    if (!deps.currentBook.value) return;
    const bookId = deps.currentBook.value.id;
    const targetKeys = [`chapter:${chapterId}`, `outline:chap:${chapterId}`];
    const flushed = await deps.flushPendingSaves({ excludeDocKeys: targetKeys });
    if (!flushed) {
      throw new Error("当前存在未保存成功的修改，请先保存后再删除");
    }
    deps.suspendPendingSaves?.(targetKeys);
    await deps.awaitInFlightPendingSaves?.(targetKeys);
    try {
      await api.deleteChapter(bookId, chapterId);
    } catch (err) {
      deps.resumePendingSaves?.(targetKeys);
      throw err;
    }
    deps.abandonPendingSaves?.(targetKeys);
    await deps.refreshCurrentBookTree();
    deps.trashItems.value = await api.listTrash();
    await deps.closeTab(`chapter:${chapterId}`, { skipFlush: true });
    await deps.closeTab(`outline:chap:${chapterId}`, { skipFlush: true });
    deps.showToast("章节已移入回收站");
    deps.notifyMutation();
  }

  async function batchMoveChaptersToVolume(chapterIds: string[], targetVolumeId: string | null) {
    if (!deps.currentBook.value || chapterIds.length === 0) return;
    const idSet = new Set(chapterIds);
    const moving: ChapterMeta[] = [];
    for (const c of rootChapters.value) {
      if (idSet.has(c.id)) moving.push(c);
    }
    for (const v of orderedVolumes.value) {
      for (const c of chaptersInVolume(v.id)) {
        if (idSet.has(c.id)) moving.push(c);
      }
    }
    if (moving.length === 0) return;

    const affectedSourceVols = new Set<string | null>();
    for (const ch of moving) {
      affectedSourceVols.add(ch.volumeId);
    }

    const targetBase = (
      targetVolumeId === null ? rootChapters.value : chaptersInVolume(targetVolumeId)
    ).filter((c) => !idSet.has(c.id));
    const nextTargetList = [...targetBase, ...moving];

    const updates: Array<{ id: string; volumeId: string | null; order: number }> = [];
    nextTargetList.forEach((c, order) => {
      updates.push({ id: c.id, volumeId: targetVolumeId, order });
    });

    for (const srcVolId of affectedSourceVols) {
      if (srcVolId === targetVolumeId) continue;
      const remaining = (
        srcVolId === null ? rootChapters.value : chaptersInVolume(srcVolId)
      ).filter((c) => !idSet.has(c.id));
      remaining.forEach((c, order) => {
        updates.push({ id: c.id, volumeId: srcVolId, order });
      });
    }

    const targetName =
      targetVolumeId === null
        ? "无卷直属"
        : orderedVolumes.value.find((v) => v.id === targetVolumeId)?.title ?? "目标分卷";
    await applyCatalogReorder(
      orderedVolumes.value.map((v, order) => ({ id: v.id, order })),
      updates,
      { toastText: `已将 ${moving.length} 个章节移至「${targetName}」`, allowUndo: true },
    );
  }

  async function batchDeleteChapters(chapterIds: string[]) {
    if (!deps.currentBook.value || chapterIds.length === 0) return;
    const bookId = deps.currentBook.value.id;
    const allTargetKeys = chapterIds.flatMap((cid) => [`chapter:${cid}`, `outline:chap:${cid}`]);
    const flushed = await deps.flushPendingSaves({ excludeDocKeys: allTargetKeys });
    if (!flushed) {
      throw new Error("当前存在未保存成功的修改，请先保存后再删除");
    }
    deps.suspendPendingSaves?.(allTargetKeys);
    await deps.awaitInFlightPendingSaves?.(allTargetKeys);

    const deletedIds: string[] = [];
    const deletedIdSet = new Set<string>();
    let firstError: unknown = null;
    try {
      for (const cid of chapterIds) {
        await api.deleteChapter(bookId, cid);
        deletedIds.push(cid);
        deletedIdSet.add(cid);
        deps.abandonPendingSaves?.([`chapter:${cid}`, `outline:chap:${cid}`]);
      }
    } catch (err) {
      firstError = err;
    } finally {
      const remainingKeys = chapterIds
        .filter((cid) => !deletedIdSet.has(cid))
        .flatMap((cid) => [`chapter:${cid}`, `outline:chap:${cid}`]);
      if (remainingKeys.length > 0) {
        deps.resumePendingSaves?.(remainingKeys);
      }
      if (deletedIds.length > 0) {
        await deps.refreshCurrentBookTree().catch((err) => {
          if (!firstError) firstError = err;
        });
        deps.trashItems.value = await api.listTrash().catch((err) => {
          if (!firstError) firstError = err;
          return deps.trashItems.value;
        });
        for (const cid of deletedIds) {
          await deps.closeTab(`chapter:${cid}`, { skipFlush: true });
          await deps.closeTab(`outline:chap:${cid}`, { skipFlush: true });
        }
      }
    }
    if (deletedIds.length > 0) {
      deps.notifyMutation();
    }
    if (firstError) {
      throw firstError;
    }
    deps.showToast(`已将 ${deletedIds.length} 个章节移入回收站`);
  }

  return {
    rootChapters,
    orderedVolumes,
    chaptersInVolume,
    currentBookNumberingOverride,
    effectiveNumberingConfig,
    getNextVolumeTitlePrefix,
    getNextChapterTitlePrefix,
    saveBookNumberingOverride,
    applyCatalogReorder,
    sortCatalogByOrdinal,
    previewCatalogRenumber,
    applyCatalogRenumber,
    createVolume,
    toggleVolumeCollapse,
    renameVolume,
    deleteVolume,
    createChapter,
    renameChapter,
    moveChapterOrder,
    moveChapterToVolume,
    moveVolumeOrder,
    deleteChapter,
    batchMoveChaptersToVolume,
    batchDeleteChapters,
  };
}
