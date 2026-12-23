import { computed, ref } from "vue";
import { describe, expect, it, vi } from "vitest";
import {
  outlineScopeKeyToSnapshotTargetId,
  outlineScopeToKey,
  outlineScopeToSnapshotTargetId,
  useWorkspaceTabs,
} from "./useWorkspaceTabs";
import type { BookMeta, EntityCard, NoteItem } from "@/types/models";

function makeBook(): BookMeta {
  return {
    schemaVersion: 1,
    id: "bk_1",
    title: "测试作品",
    author: "",
    summary: "",
    status: "ongoing",
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
    volumes: [],
    bookOutlines: [
      { id: "bo_1", title: "作品总纲", order: 0, updatedAt: "2026-12-20T00:00:00Z" },
    ],
    entityTagOrder: [],
    noteTagOrder: [],
    chapters: [
      {
        id: "ch_1",
        volumeId: null,
        title: "第一章",
        order: 0,
        format: "plain",
        wordCount: 100,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
      {
        id: "ch_2",
        volumeId: null,
        title: "第二章",
        order: 1,
        format: "plain",
        wordCount: 200,
        updatedAt: "2026-12-20T00:00:00Z",
        hasConflict: false,
      },
    ],
    extensions: {},
  };
}

describe("useWorkspaceTabs", () => {
  it("maps outline scopes to stable unique keys", () => {
    expect(outlineScopeToKey({ book: { outlineId: "bo_1" } })).toBe("book:bo_1");
    expect(outlineScopeToKey({ volume: { volumeId: "v1" } })).toBe("vol:v1");
    expect(outlineScopeToKey({ chapter: { chapterId: "c1" } })).toBe("chap:c1");
  });

  it("maps outline scopes and keys to backend underscore snapshot target IDs", () => {
    expect(outlineScopeToSnapshotTargetId({ book: { outlineId: "bo_1" } })).toBe("book_bo_1");
    expect(outlineScopeToSnapshotTargetId({ volume: { volumeId: "vol_01" } })).toBe("vol_vol_01");
    expect(outlineScopeToSnapshotTargetId({ chapter: { chapterId: "ch_01" } })).toBe("chap_ch_01");
    expect(outlineScopeKeyToSnapshotTargetId("book:bo_1")).toBe("book_bo_1");
    expect(outlineScopeKeyToSnapshotTargetId("vol:vol_01")).toBe("vol_vol_01");
    expect(outlineScopeKeyToSnapshotTargetId("chap:ch_01")).toBe("chap_ch_01");
    expect(outlineScopeKeyToSnapshotTargetId("vol_vol_01")).toBe("vol_vol_01");
  });

  it("opens, replaces, updates, prunes, and closes tabs cleanly", async () => {
    const book = makeBook();
    const currentBook = ref<BookMeta | null>(book);
    const entities = ref<EntityCard[]>([
      {
        schemaVersion: 1,
        id: "ent_1",
        icon: "user",
        name: "角色甲",
        aliases: [],
        highlightEnabled: true,
        colorToken: "character",
        summaryFields: [],
        detailMarkdown: "",
        tags: [],
        createdAt: "2026-12-20T00:00:00Z",
        updatedAt: "2026-12-20T00:00:00Z",
        extensions: {},
      },
    ]);
    const entityById = computed(() => new Map(entities.value.map((e) => [e.id, e])));
    const bookNotes = ref<NoteItem[]>([]);
    const flushAndNotifyLeaveIfDirty = vi.fn(async () => {});
    const selectChapter = vi.fn(async () => {});
    const clearActiveChapterState = vi.fn();

    const tabs = useWorkspaceTabs({
      currentBook,
      entityById,
      bookNotes,
      flushAndNotifyLeaveIfDirty,
      selectChapter,
      clearActiveChapterState,
    });

    await tabs.openChapterTab("ch_1");
    await tabs.openEntityTab("new");
    expect(tabs.currentBookTabs.value.map((t) => t.key)).toEqual(["chapter:ch_1", "entity:new"]);
    expect(tabs.activeTabKey.value).toBe("entity:new");

    tabs.replaceTabKey("entity:new", {
      key: "entity:ent_1",
      kind: "entity",
      id: "ent_1",
      title: "角色甲",
    });
    expect(tabs.activeTabKey.value).toBe("entity:ent_1");

    tabs.updateTabTitle("chapter:ch_1", "第一章 改");
    expect(tabs.currentBookTabs.value[0].title).toBe("第一章 改");

    await tabs.closeTab("entity:ent_1");
    expect(tabs.activeTabKey.value).toBe("chapter:ch_1");
    expect(selectChapter).toHaveBeenCalledWith("ch_1");

    await tabs.closeTab("chapter:ch_1");
    expect(tabs.activeTabKey.value).toBeNull();
    expect(clearActiveChapterState).toHaveBeenCalledTimes(1);

    // Pruning drops deleted chapters and leaves activeTabKey null when empty
    await tabs.openChapterTab("ch_2");
    const prunedBook: BookMeta = { ...book, chapters: [book.chapters[0]] };
    await tabs.restoreBookTabs(prunedBook, entities.value, bookNotes.value);
    expect(tabs.currentBookTabs.value).toEqual([]);
    expect(tabs.activeTabKey.value).toBeNull();

    // closeOtherTabs & closeAllTabs
    await tabs.openChapterTab("ch_1");
    await tabs.openChapterTab("ch_2");
    await tabs.openEntityTab("ent_1");
    await tabs.closeOtherTabs("chapter:ch_2");
    expect(tabs.currentBookTabs.value.map((t) => t.key)).toEqual(["chapter:ch_2"]);
    expect(tabs.activeTabKey.value).toBe("chapter:ch_2");

    await tabs.closeAllTabs();
    expect(tabs.currentBookTabs.value).toEqual([]);
    expect(tabs.activeTabKey.value).toBeNull();
  });
});
