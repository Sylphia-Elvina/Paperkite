import { ref } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { BookMeta, EntityCard, NoteItem } from "@/types/models";
import { useOutlineAndTagActions } from "./useOutlineAndTagActions";

const apiMocks = vi.hoisted(() => ({
  createBookOutline: vi.fn(),
  updateBookOutline: vi.fn(),
  deleteBookOutline: vi.fn(),
  saveOutline: vi.fn(),
  reorderBookOutlines: vi.fn(),
  updateBook: vi.fn(),
  saveEntity: vi.fn(),
  listEntities: vi.fn(),
  saveNote: vi.fn(),
  listNotes: vi.fn(),
}));

vi.mock("@/api/tauri", () => ({
  api: apiMocks,
}));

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
    chapters: [],
    bookOutlines: [
      { id: "bo_2", title: "次总纲", order: 1, updatedAt: "2026-12-20T00:00:00Z" },
      { id: "bo_1", title: "主总纲", order: 0, updatedAt: "2026-12-20T00:00:00Z" },
    ],
    entityTagOrder: ["标签一", "标签二"],
    noteTagOrder: ["笔记甲"],
    extensions: {},
  };
}

describe("useOutlineAndTagActions", () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it("orders book outlines and clears active chapter outline when batch clearing", async () => {
    const currentBook = ref<BookMeta | null>(makeBook());
    const syncChapterOutlineFromTab = vi.fn();
    const onOutlinesCleared = vi.fn();
    const showToast = vi.fn();
    const notifyMutation = vi.fn();
    apiMocks.saveOutline.mockResolvedValue({ bookId: "bk_1", scope: { chapter: { chapterId: "ch_1" } }, content: "" });

    const actions = useOutlineAndTagActions({
      currentBook,
      entities: ref<EntityCard[]>([]),
      bookNotes: ref<NoteItem[]>([]),
      currentChapterId: ref<string | null>("ch_1"),
      syncChapterOutlineFromTab,
      onOutlinesCleared,
      refreshCurrentBookTree: vi.fn().mockResolvedValue(undefined),
      updateTabTitle: vi.fn(),
      closeTab: vi.fn().mockResolvedValue(undefined),
      showToast,
      notifyMutation,
    });

    expect(actions.orderedBookOutlines.value.map((o) => o.id)).toEqual(["bo_1", "bo_2"]);

    await actions.batchClearOutlines([{ chapter: { chapterId: "ch_1" } }]);
    expect(syncChapterOutlineFromTab).toHaveBeenCalledWith("ch_1", "", {
      bookId: "bk_1",
      force: true,
    });
    expect(onOutlinesCleared).toHaveBeenCalledTimes(1);
    expect(notifyMutation).toHaveBeenCalledTimes(1);
  });

  it("rolls back optimistic outline reorder on API failure", async () => {
    const currentBook = ref<BookMeta | null>(makeBook());
    apiMocks.reorderBookOutlines.mockRejectedValue(new Error("boom"));

    const actions = useOutlineAndTagActions({
      currentBook,
      entities: ref<EntityCard[]>([]),
      bookNotes: ref<NoteItem[]>([]),
      currentChapterId: ref<string | null>(null),
      syncChapterOutlineFromTab: vi.fn(),
      refreshCurrentBookTree: vi.fn().mockResolvedValue(undefined),
      updateTabTitle: vi.fn(),
      closeTab: vi.fn().mockResolvedValue(undefined),
      showToast: vi.fn(),
      notifyMutation: vi.fn(),
    });

    await expect(actions.reorderBookOutlines(["bo_2", "bo_1"])).rejects.toThrow("boom");
    expect(actions.orderedBookOutlines.value.map((o) => o.id)).toEqual(["bo_1", "bo_2"]);
  });

  it("deletes tag across matching entities and updates tag order", async () => {
    const currentBook = ref<BookMeta | null>(makeBook());
    const entities = ref<EntityCard[]>([
      {
        schemaVersion: 1,
        id: "ent_1",
        name: "角色甲",
        icon: "user",
        aliases: [],
        highlightEnabled: true,
        colorToken: "character",
        summaryFields: [],
        detailMarkdown: "",
        tags: ["标签一", "标签二"],
        createdAt: "2026-12-20T00:00:00Z",
        updatedAt: "2026-12-20T00:00:00Z",
        extensions: {},
      },
    ]);
    apiMocks.saveEntity.mockResolvedValue(entities.value[0]);
    apiMocks.listEntities.mockResolvedValue([{ ...entities.value[0], tags: ["标签二"] }]);
    apiMocks.updateBook.mockResolvedValue({ ...makeBook(), entityTagOrder: ["标签二"] });

    const actions = useOutlineAndTagActions({
      currentBook,
      entities,
      bookNotes: ref<NoteItem[]>([]),
      currentChapterId: ref<string | null>(null),
      syncChapterOutlineFromTab: vi.fn(),
      refreshCurrentBookTree: vi.fn().mockResolvedValue(undefined),
      updateTabTitle: vi.fn(),
      closeTab: vi.fn().mockResolvedValue(undefined),
      showToast: vi.fn(),
      notifyMutation: vi.fn(),
    });

    await actions.deleteTagAcrossItems("entity", "标签一");
    expect(apiMocks.saveEntity).toHaveBeenCalledTimes(1);
    expect(apiMocks.updateBook).toHaveBeenCalledWith({
      bookId: "bk_1",
      entityTagOrder: ["标签二"],
    });
    expect(entities.value[0].tags).toEqual(["标签二"]);
  });
});
