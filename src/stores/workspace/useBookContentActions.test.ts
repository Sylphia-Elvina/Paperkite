import { ref } from "vue";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { BookMeta, EntityCard, NoteItem, SnapshotMeta, TrashConfig, TrashItem, WorkspaceIndex } from "@/types/models";
import { useBookContentActions } from "./useBookContentActions";

const apiMocks = vi.hoisted(() => ({
  saveEntity: vi.fn(),
  listEntities: vi.fn(),
  deleteEntity: vi.fn(),
  saveNote: vi.fn(),
  listNotes: vi.fn(),
  deleteNote: vi.fn(),
  listTrash: vi.fn(),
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
    bookOutlines: [],
    entityTagOrder: [],
    noteTagOrder: [],
    extensions: {},
  };
}

function makeEntity(id: string, name: string, tags: string[] = []): EntityCard {
  return {
    schemaVersion: 1,
    id,
    name,
    icon: "user",
    aliases: [],
    highlightEnabled: true,
    colorToken: "character",
    summaryFields: [],
    detailMarkdown: "详情",
    tags,
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
    extensions: {},
  };
}

function makeNote(id: string, title: string, tags: string[] = []): NoteItem {
  return {
    schemaVersion: 1,
    id,
    scope: "book",
    bookId: "bk_1",
    title,
    tags,
    content: "正文",
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
    extensions: {},
  };
}

function createHarness() {
  const flushPendingSaves = vi.fn().mockResolvedValue(true);
  const suspendPendingSaves = vi.fn();
  const abandonPendingSaves = vi.fn();
  const awaitInFlightPendingSaves = vi.fn().mockResolvedValue(undefined);
  const resumePendingSaves = vi.fn();
  const closeTab = vi.fn().mockResolvedValue(undefined);
  const entities = ref<EntityCard[]>([makeEntity("ent_1", "角色甲", ["标签一"])]);
  const bookNotes = ref<NoteItem[]>([makeNote("nt_1", "笔记甲", ["标签一"])]);

  const actions = useBookContentActions({
    workspace: ref<WorkspaceIndex | null>(null),
    currentBook: ref<BookMeta | null>(makeBook()),
    currentChapterId: ref<string | null>(null),
    chapterContent: ref(""),
    entities,
    bookNotes,
    snapshots: ref<SnapshotMeta[]>([]),
    trashItems: ref<TrashItem[]>([]),
    trashConfig: ref<TrashConfig>({ schemaVersion: 1, autoPurgeDays: 30 }),
    flushPendingSaves,
    suspendPendingSaves,
    abandonPendingSaves,
    awaitInFlightPendingSaves,
    resumePendingSaves,
    refreshCurrentBookTree: vi.fn().mockResolvedValue(undefined),
    refreshBookCovers: vi.fn().mockResolvedValue(undefined),
    replaceTabKey: vi.fn(),
    updateTabTitle: vi.fn(),
    closeTab,
    showToast: vi.fn(),
    notifyMutation: vi.fn(),
  });

  return {
    actions,
    entities,
    bookNotes,
    flushPendingSaves,
    suspendPendingSaves,
    abandonPendingSaves,
    awaitInFlightPendingSaves,
    resumePendingSaves,
    closeTab,
  };
}

describe("useBookContentActions", () => {
  beforeEach(() => {
    vi.clearAllMocks();
    apiMocks.deleteEntity.mockResolvedValue(undefined);
    apiMocks.deleteNote.mockResolvedValue(undefined);
    apiMocks.listEntities.mockResolvedValue([]);
    apiMocks.listNotes.mockResolvedValue([]);
    apiMocks.listTrash.mockResolvedValue([]);
  });

  it("excludes deleted entity from flush, abandons open editor, and skips flush on closeTab", async () => {
    const h = createHarness();
    await h.actions.deleteEntity("ent_1");

    expect(h.flushPendingSaves).toHaveBeenCalledWith({ excludeDocKeys: ["entity:ent_1"] });
    expect(h.suspendPendingSaves).toHaveBeenCalledWith(["entity:ent_1"]);
    expect(apiMocks.deleteEntity).toHaveBeenCalledWith("bk_1", "ent_1");
    expect(h.abandonPendingSaves).toHaveBeenCalledWith(["entity:ent_1"]);
    expect(h.closeTab).toHaveBeenCalledWith("entity:ent_1", { skipFlush: true });
    expect(apiMocks.saveEntity).not.toHaveBeenCalled();
  });

  it("aborts deleting note when non-target pending save flush fails", async () => {
    const h = createHarness();
    h.flushPendingSaves.mockResolvedValueOnce(false);

    await expect(h.actions.deleteNote("nt_1")).rejects.toThrow("未保存成功");
    expect(apiMocks.deleteNote).not.toHaveBeenCalled();
    expect(h.abandonPendingSaves).not.toHaveBeenCalled();
  });

  it("flushes and reloads fresh notes before batchUpdateNoteTags", async () => {
    const h = createHarness();
    const freshNote = { ...makeNote("nt_1", "笔记甲", ["标签一"]), content: "最新落盘正文" };
    apiMocks.listNotes.mockResolvedValueOnce([freshNote]).mockResolvedValueOnce([
      { ...freshNote, tags: ["标签一", "标签二"] },
    ]);
    apiMocks.saveNote.mockResolvedValue(freshNote);

    await h.actions.batchUpdateNoteTags(["nt_1"], "add", ["标签二"]);

    expect(h.flushPendingSaves).toHaveBeenCalledTimes(1);
    expect(apiMocks.saveNote).toHaveBeenCalledWith(
      expect.objectContaining({
        id: "nt_1",
        content: "最新落盘正文",
        tags: ["标签一", "标签二"],
      }),
    );
  });

  it("waits for in-flight save before deleteEntity and resumes timer if delete fails", async () => {
    const h = createHarness();
    const order: string[] = [];
    h.suspendPendingSaves.mockImplementation(() => order.push("suspend"));
    h.awaitInFlightPendingSaves.mockImplementation(async () => {
      order.push("await-in-flight");
    });
    apiMocks.deleteEntity.mockImplementationOnce(async () => {
      order.push("delete-api");
      throw new Error("磁盘错误");
    });

    await expect(h.actions.deleteEntity("ent_1")).rejects.toThrow("磁盘错误");
    expect(order).toEqual(["suspend", "await-in-flight", "delete-api"]);
    expect(h.resumePendingSaves).toHaveBeenCalledWith(["entity:ent_1"]);
    expect(h.abandonPendingSaves).not.toHaveBeenCalled();
  });

  it("refreshes partial deletions and resumes remaining keys when batchDeleteNotes fails mid-way", async () => {
    const h = createHarness();
    apiMocks.deleteNote
      .mockResolvedValueOnce(undefined)
      .mockRejectedValueOnce(new Error("第二条失败"));
    apiMocks.listNotes.mockResolvedValueOnce([makeNote("nt_2", "笔记乙")]);

    await expect(h.actions.batchDeleteNotes(["nt_1", "nt_2"])).rejects.toThrow("第二条失败");

    expect(h.abandonPendingSaves).toHaveBeenCalledWith(["note:nt_1"]);
    expect(h.resumePendingSaves).toHaveBeenCalledWith(["note:nt_2"]);
    expect(apiMocks.listNotes).toHaveBeenCalledWith("book", "bk_1");
    expect(apiMocks.listTrash).toHaveBeenCalledTimes(1);
    expect(h.bookNotes.value.map((n) => n.id)).toEqual(["nt_2"]);
  });
});
