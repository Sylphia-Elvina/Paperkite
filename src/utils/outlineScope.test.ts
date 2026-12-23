import { describe, expect, it } from "vitest";
import type { BookMeta } from "@/types/models";
import {
  outlineScopeKeyToSnapshotTargetId,
  outlineScopeToKey,
  outlineScopeToSnapshotTargetId,
  resolveOutlineTarget,
} from "./outlineScope";

const mockBook: BookMeta = {
  schemaVersion: 1,
  id: "bk_1",
  title: "测试作品",
  author: "",
  summary: "",
  status: "ongoing",
  createdAt: "2026-12-20T00:00:00Z",
  updatedAt: "2026-12-20T00:00:00Z",
  volumes: [{ id: "vol_1", title: "第一卷", order: 0, collapsed: false }],
  chapters: [
    {
      id: "ch_1",
      volumeId: "vol_1",
      title: "第一章",
      order: 0,
      format: "plain",
      wordCount: 100,
      updatedAt: "2026-12-20T00:00:00Z",
      hasConflict: false,
    },
  ],
  bookOutlines: [{ id: "bo_1", title: "主线总纲", order: 0, updatedAt: "2026-12-20T00:00:00Z" }],
  entityTagOrder: [],
  noteTagOrder: [],
  extensions: {},
};

describe("outlineScope utils", () => {
  it("converts outline scopes to keys and snapshot target ids", () => {
    expect(outlineScopeToKey({ book: { outlineId: "bo_1" } })).toBe("book:bo_1");
    expect(outlineScopeToKey({ volume: { volumeId: "vol_1" } })).toBe("vol:vol_1");
    expect(outlineScopeToKey({ chapter: { chapterId: "ch_1" } })).toBe("chap:ch_1");

    expect(outlineScopeToSnapshotTargetId({ book: { outlineId: "bo_1" } })).toBe("book_bo_1");
    expect(outlineScopeKeyToSnapshotTargetId("vol:vol_1")).toBe("vol_vol_1");
    expect(outlineScopeKeyToSnapshotTargetId("chap:ch_1")).toBe("chap_ch_1");
    expect(outlineScopeKeyToSnapshotTargetId("raw_key")).toBe("raw_key");
  });

  it("resolves book/volume/chapter outline targets with graceful fallbacks", () => {
    expect(resolveOutlineTarget("book:bo_1", mockBook)).toEqual({
      scope: { book: { outlineId: "bo_1" } },
      scopeKey: "book:bo_1",
      title: "总纲 · 主线总纲",
    });
    expect(resolveOutlineTarget("vol:vol_1", mockBook)?.title).toBe("卷纲 · 第一卷");
    expect(resolveOutlineTarget("chap:ch_1", mockBook)?.title).toBe("章纲 · 第一章");
    expect(resolveOutlineTarget("book:missing", mockBook)?.title).toBe("总纲");
    expect(resolveOutlineTarget("unknown:1", mockBook)).toBeNull();
  });
});
