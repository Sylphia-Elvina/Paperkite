import { describe, expect, it } from "vitest";
import { computeOrderedTags, joinDunhaoList, parseDunhaoList } from "./tags";

describe("tags utilities", () => {
  it("splits strictly by Chinese dunhao (、) and preserves other punctuation inside tags", () => {
    expect(parseDunhaoList("标签甲、标签乙、标签丙、标签甲")).toEqual([
      "标签甲",
      "标签乙",
      "标签丙",
    ]);
    // English/Chinese commas do NOT split
    expect(parseDunhaoList("分组一,子项、分组二")).toEqual(["分组一,子项", "分组二"]);
    expect(joinDunhaoList(["标签甲", "标签乙"])).toBe("标签甲、标签乙");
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
