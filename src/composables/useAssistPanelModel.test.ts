import { describe, expect, it, vi } from "vitest";
import { createPinia, setActivePinia } from "pinia";
import { ref, type Component } from "vue";
import { EntityMatcher } from "@/editor/entityMatcher";
import { useUiStore, type QuickToolId } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { EntityCard } from "@/types/models";
import {
  computeMentionedEntities,
  extractQuickToolMetas,
  filterAndOrderQuickTools,
  resolveAssistDocMeta,
  useAssistPanelModel,
  type AssistQuickToolItem,
} from "./useAssistPanelModel";

vi.mock("@/api/tauri", () => ({
  isTauriRuntime: () => false,
  api: {
    exportBook: vi.fn(),
  },
}));

vi.mock("@/utils/clipboard", () => ({
  copyTextToClipboard: vi.fn(async () => true),
}));

function makeEntity(id: string, name: string, aliases: string[] = []): EntityCard {
  return {
    schemaVersion: 1,
    id,
    name,
    icon: "user",
    aliases,
    highlightEnabled: true,
    colorToken: "character",
    summaryFields: [],
    detailMarkdown: "",
    tags: [],
    order: 0,
    createdAt: "2026-01-01T00:00:00Z",
    updatedAt: "2026-01-01T00:00:00Z",
    extensions: {},
  };
}

describe("useAssistPanelModel helpers", () => {
  it("resolves document classification and labels across document kinds", () => {
    expect(resolveAssistDocMeta("chapter", true)).toEqual({
      isChapterDoc: true,
      isOutlineDoc: false,
      isNoteDoc: false,
      isWritableTextDoc: true,
      docWordLabel: "本章字数",
      appearancesTitle: "本章出场设定",
    });

    expect(resolveAssistDocMeta("chapter", false)).toEqual({
      isChapterDoc: false,
      isOutlineDoc: false,
      isNoteDoc: false,
      isWritableTextDoc: false,
      docWordLabel: "本章字数",
      appearancesTitle: "本章出场设定",
    });

    expect(resolveAssistDocMeta("outline", false)).toEqual({
      isChapterDoc: false,
      isOutlineDoc: true,
      isNoteDoc: false,
      isWritableTextDoc: true,
      docWordLabel: "大纲字数",
      appearancesTitle: "大纲出场设定",
    });

    expect(resolveAssistDocMeta("note", false)).toEqual({
      isChapterDoc: false,
      isOutlineDoc: false,
      isNoteDoc: true,
      isWritableTextDoc: true,
      docWordLabel: "笔记字数",
      appearancesTitle: "笔记出场设定",
    });

    expect(resolveAssistDocMeta("entity", true).isWritableTextDoc).toBe(false);
    expect(resolveAssistDocMeta(null, true).isWritableTextDoc).toBe(false);
  });

  it("counts and sorts mentioned entities in descending frequency order", () => {
    const a = makeEntity("e1", "角色甲", ["甲"]);
    const b = makeEntity("e2", "角色乙", []);
    const c = makeEntity("e3", "地点丙", []);
    const matcher = new EntityMatcher([a, b, c]);
    const entityById = new Map<string, EntityCard>([
      [a.id, a],
      [b.id, b],
    ]);

    const content = "角色乙来到地点丙，角色乙又遇到角色乙；角色甲只出现一次，甲也在场。";
    const result = computeMentionedEntities(matcher, entityById, content);

    // e3 is omitted when absent from entityById; e2 (3) ranks above e1 (2).
    expect(result.map((item) => [item.card.id, item.count])).toEqual([
      ["e2", 3],
      ["e1", 2],
    ]);
  });

  it("extracts tool metas and filters/orders quick tools", () => {
    const dummyIcon: Component = () => null;
    const makeItem = (id: QuickToolId, label: string): AssistQuickToolItem => ({
      id,
      label,
      icon: dummyIcon,
      onClick: () => {},
    });
    const registry: Partial<Record<QuickToolId, AssistQuickToolItem | undefined>> = {
      copy: makeItem("copy", "一键复制"),
      snapshots: makeItem("snapshots", "历史快照"),
      format: makeItem("format", "一键排版"),
      theme: undefined,
    };

    expect(extractQuickToolMetas(registry).map((m) => m.id)).toEqual([
      "copy",
      "snapshots",
      "format",
    ]);

    expect(
      filterAndOrderQuickTools(
        registry,
        ["format", "theme", "copy", "snapshots", "focus"],
        ["copy"],
      ).map((t) => t.id),
    ).toEqual(["format", "snapshots"]);
  });
});

describe("useAssistPanelModel composable", () => {
  it("switches document context, word counts, and quick tools cleanly", () => {
    setActivePinia(createPinia());
    const ui = useUiStore();
    const ws = useWorkspaceStore();

    const docKind = ref<"chapter" | "outline" | "note" | "entity" | null>("outline");
    const docWordCount = ref(420);
    const docContent = ref("大纲内容占位");
    const onCopyDoc = vi.fn();
    const onAfterCopy = vi.fn();
    const onFormatDoc = vi.fn();

    ws.todayActiveSeconds = 185;

    const model = useAssistPanelModel({
      docKind,
      docWordCount,
      docContent,
      canCopyDoc: true,
      canFormatDoc: false,
      onCopyDoc,
      onAfterCopy,
      onFormatDoc,
      extraTools: () => ({
        focus: { id: "focus", label: "专注模式", icon: () => null, onClick: () => {} },
      }),
    });

    expect(model.todayMinutes.value).toBe(3);
    expect(model.isOutlineDoc.value).toBe(true);
    expect(model.isWritableTextDoc.value).toBe(true);
    expect(model.docWordLabel.value).toBe("大纲字数");
    expect(model.docWordCount.value).toBe(420);
    expect(model.appearancesTitle.value).toBe("大纲出场设定");

    // Non-chapter doc delegates quick copy and triggers onAfterCopy.
    void model.handleQuickCopyChapter();
    expect(onCopyDoc).toHaveBeenCalledTimes(1);
    expect(onAfterCopy).toHaveBeenCalledTimes(1);

    // Quick tools reflect configured order and hidden list.
    ui.quickToolOrder = ["focus", "copy", "format", "snapshots", "pure", "privacy", "plot"];
    ui.hiddenQuickTools = ["privacy", "plot"];
    expect(model.visibleTools.value.map((t) => t.id)).toEqual([
      "focus",
      "copy",
      "format",
      "snapshots",
      "pure",
    ]);

    const formatTool = model.visibleTools.value.find((t) => t.id === "format");
    expect(formatTool?.disabled).toBe(true);

    // Switching to entity hides writable stats & mentioned list.
    docKind.value = "entity";
    expect(model.isWritableTextDoc.value).toBe(false);
    expect(model.docWordCount.value).toBe(0);
    expect(model.mentionedEntities.value).toEqual([]);
  });
});
