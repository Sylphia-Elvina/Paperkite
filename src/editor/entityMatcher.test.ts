import { describe, expect, it } from "vitest";
import { countMentionedEntities, EntityMatcher } from "./entityMatcher";
import type { EntityCard } from "@/types/models";

function makeEntity(overrides: Partial<EntityCard> & { id: string; name: string }): EntityCard {
  return {
    schemaVersion: 1,
    id: overrides.id,
    name: overrides.name,
    icon: overrides.icon ?? "sparkles",
    aliases: overrides.aliases ?? [],
    highlightEnabled: overrides.highlightEnabled ?? true,
    colorToken: overrides.colorToken ?? "",
    summaryFields: [],
    detailMarkdown: "",
    tags: [],
    createdAt: "2026-12-20T00:00:00Z",
    updatedAt: "2026-12-20T00:00:00Z",
    extensions: {},
  };
}

describe("EntityMatcher", () => {
  it("returns empty results when no enabled entities exist", () => {
    const matcher = new EntityMatcher([
      makeEntity({ id: "e1", name: "角色甲", highlightEnabled: false }),
      makeEntity({ id: "e2", name: "   ", aliases: ["  "] }),
    ]);

    expect(matcher.isEmpty).toBe(true);
    expect(matcher.findMatches("角色甲走入大厅")).toEqual([]);
    expect(countMentionedEntities(matcher, "角色甲走入大厅").size).toBe(0);
  });

  it("matches names and aliases and resolves overlaps with leftmost-longest priority", () => {
    const matcher = new EntityMatcher([
      makeEntity({ id: "loc_short", colorToken: "location", name: "组织" }),
      makeEntity({ id: "fac_long", colorToken: "faction", name: "组织乙", aliases: ["组织乙总部"] }),
      makeEntity({ id: "loc_tail", colorToken: "location", name: "织乙总" }),
      makeEntity({ id: "char_1", colorToken: "character", name: "角色甲", aliases: ["甲别名", "甲称呼"] }),
    ]);

    const text = "角色甲与甲称呼来到组织乙总部，远远望见组织乙大门。";
    const matches = matcher.findMatches(text);

    expect(matches.map((m) => [m.term, m.entityId, m.from, m.to])).toEqual([
      ["角色甲", "char_1", 0, 3],
      ["甲称呼", "char_1", 4, 7],
      ["组织乙总部", "fac_long", 9, 14],
      ["组织乙", "fac_long", 19, 22],
    ]);
  });

  it("applies baseOffset and normalizes color tokens", () => {
    const matcher = new EntityMatcher([
      makeEntity({ id: "e_art", name: "器物甲", colorToken: "artifact" }),
      makeEntity({ id: "e_custom", name: "概念乙", colorToken: "faction" }),
      makeEntity({ id: "e_other", name: "词条丙", colorToken: "unknown" }),
    ]);

    const matches = matcher.findMatches("手持器物甲引动概念乙记录词条丙", 100);
    expect(matches).toEqual([
      {
        from: 102,
        to: 105,
        term: "器物甲",
        entityId: "e_art",
        colorToken: "artifact",
      },
      {
        from: 107,
        to: 110,
        term: "概念乙",
        entityId: "e_custom",
        colorToken: "faction",
      },
      {
        from: 112,
        to: 115,
        term: "词条丙",
        entityId: "e_other",
        colorToken: "character",
      },
    ]);
  });

  it("counts aggregated mentions across main name and aliases per entityId", () => {
    const matcher = new EntityMatcher([
      makeEntity({ id: "c1", name: "角色甲", aliases: ["甲别名"] }),
      makeEntity({ id: "l1", name: "地点丙" }),
    ]);

    const counts = countMentionedEntities(matcher, "角色甲初入地点丙，甲别名回头望向地点丙城门。");
    expect(counts.get("c1")).toBe(2);
    expect(counts.get("l1")).toBe(2);
  });
});
