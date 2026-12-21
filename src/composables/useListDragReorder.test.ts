import { describe, expect, it } from "vitest";
import { computeReorderedList } from "./useListDragReorder";

describe("computeReorderedList", () => {
  const items = ["a", "b", "c", "d"] as const;

  it("moves an earlier item after a later item", () => {
    expect(computeReorderedList(items, "a", "c", "after")).toEqual(["b", "c", "a", "d"]);
  });

  it("moves an earlier item before a later item", () => {
    expect(computeReorderedList(items, "a", "d", "before")).toEqual(["b", "c", "a", "d"]);
  });

  it("moves a later item before an earlier item", () => {
    expect(computeReorderedList(items, "d", "b", "before")).toEqual(["a", "d", "b", "c"]);
  });

  it("moves a later item after an earlier item", () => {
    expect(computeReorderedList(items, "d", "a", "after")).toEqual(["a", "d", "b", "c"]);
  });

  it("returns null when drop produces the same order", () => {
    expect(computeReorderedList(items, "b", "a", "after")).toBeNull();
    expect(computeReorderedList(items, "b", "c", "before")).toBeNull();
    expect(computeReorderedList(items, "b", "b", "before")).toBeNull();
  });

  it("returns null when either id is missing", () => {
    expect(computeReorderedList(items, "x", "b", "before")).toBeNull();
    expect(computeReorderedList(items, "a", "x", "after")).toBeNull();
  });
});
