import { describe, expect, it } from "vitest";
import { moveIdInSubset, reorderSubsetInGlobalList } from "@/utils/listReorder";

describe("listReorder", () => {
  it("reorders items directly when visible list equals global list", () => {
    const all = ["a", "b", "c", "d"];
    expect(reorderSubsetInGlobalList(all, all, 0, 2)).toEqual(["b", "c", "a", "d"]);
    expect(reorderSubsetInGlobalList(all, all, 3, 1)).toEqual(["a", "d", "b", "c"]);
  });

  it("only reassigns slots of visible items under a tag filter", () => {
    // a, c, e belong to tag-1; b, d belong to tag-2
    const all = ["a", "b", "c", "d", "e"];
    const visible = ["a", "c", "e"];
    expect(reorderSubsetInGlobalList(all, visible, 2, 0)).toEqual(["e", "b", "a", "d", "c"]);
    expect(reorderSubsetInGlobalList(all, visible, 0, 1)).toEqual(["c", "b", "a", "d", "e"]);
  });

  it("returns copy unchanged on invalid or no-op indices", () => {
    const all = ["a", "b", "c"];
    expect(reorderSubsetInGlobalList(all, ["a", "c"], 1, 1)).toEqual(["a", "b", "c"]);
    expect(reorderSubsetInGlobalList(all, ["a", "c"], -1, 1)).toEqual(["a", "b", "c"]);
    expect(reorderSubsetInGlobalList(all, ["a", "c"], 0, 5)).toEqual(["a", "b", "c"]);
  });

  it("moves item up/down within subset and returns null at boundaries", () => {
    const all = ["a", "x", "b", "y", "c"];
    const visible = ["a", "b", "c"];
    expect(moveIdInSubset(all, visible, "a", -1)).toBeNull();
    expect(moveIdInSubset(all, visible, "c", 1)).toBeNull();
    expect(moveIdInSubset(all, visible, "b", -1)).toEqual(["b", "x", "a", "y", "c"]);
    expect(moveIdInSubset(all, visible, "b", 1)).toEqual(["a", "x", "c", "y", "b"]);
  });
});
