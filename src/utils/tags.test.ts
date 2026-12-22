import { describe, expect, it } from "vitest";
import { computeOrderedTags, joinLineList, parseLineList } from "./tags";

describe("tags utilities", () => {
  it("splits strictly by newlines and preserves internal punctuation such as middots or dunhao", () => {
    expect(parseLineList("角色甲\n阿尔托·塞伦\n标签甲、标签乙\n\n角色甲\r\n")).toEqual([
      "角色甲",
      "阿尔托·塞伦",
      "标签甲、标签乙",
    ]);
    expect(joinLineList(["标签甲", "  ", "标签乙"])).toBe("标签甲\n标签乙");
  });

  it("orders tags by persisted order first and appends unordered new tags", () => {
    const items = [
      { tags: ["标签乙", "标签丙"] },
      { tags: ["标签丙", "标签甲"] },
      { tags: [] },
    ];
    expect(computeOrderedTags(items, ["标签甲", "已移除标签", "标签乙"])).toEqual([
      { name: "标签甲", count: 1 },
      { name: "标签乙", count: 1 },
      { name: "标签丙", count: 2 },
    ]);
  });
});
