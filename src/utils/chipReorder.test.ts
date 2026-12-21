import { describe, expect, it } from "vitest";
import { reorderChipList } from "@/utils/chipReorder";

describe("reorderChipList", () => {
  const base = ["“”", "，", "。", "……"];

  it("moves an item forward before or after a later target", () => {
    expect(reorderChipList(base, 0, 2, "before")).toEqual(["，", "“”", "。", "……"]);
    expect(reorderChipList(base, 0, 2, "after")).toEqual(["，", "。", "“”", "……"]);
    expect(reorderChipList(base, 0, 3, "after")).toEqual(["，", "。", "……", "“”"]);
  });

  it("moves an item backward before or after an earlier target", () => {
    expect(reorderChipList(base, 3, 0, "before")).toEqual(["……", "“”", "，", "。"]);
    expect(reorderChipList(base, 3, 1, "after")).toEqual(["“”", "，", "……", "。"]);
  });

  it("returns null for no-op or invalid indices", () => {
    expect(reorderChipList(base, 0, 1, "before")).toBeNull();
    expect(reorderChipList(base, 2, 1, "after")).toBeNull();
    expect(reorderChipList(base, 1, 1, "before")).toBeNull();
    expect(reorderChipList(base, -1, 2, "before")).toBeNull();
    expect(reorderChipList(base, 0, 99, "after")).toBeNull();
  });
});
