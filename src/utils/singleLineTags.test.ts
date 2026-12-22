import { describe, expect, it } from "vitest";
import { computeSingleLineVisibleCount } from "./singleLineTags";

describe("computeSingleLineVisibleCount", () => {
  const badgeWidth = (hidden: number) => (hidden >= 10 ? 32 : 26);

  it("shows all tags when they fit within container width", () => {
    expect(computeSingleLineVisibleCount(180, [40, 50, 45], badgeWidth, 4)).toBe(3);
  });

  it("reserves room for the trailing +N pill when overflowing", () => {
    // 40 + 4 + 50 + 4 + 45 = 143 > 130
    // k=2: 40 + 4 + 50 + 4 + 26 = 124 <= 130
    expect(computeSingleLineVisibleCount(130, [40, 50, 45], badgeWidth, 4)).toBe(2);
    // k=2 needs 124 > 110 -> falls back to k=1 (40 + 4 + 26 = 70 <= 110)
    expect(computeSingleLineVisibleCount(110, [40, 50, 45], badgeWidth, 4)).toBe(1);
  });

  it("keeps at least the first tag even when it alone exceeds container width", () => {
    expect(computeSingleLineVisibleCount(60, [120, 40], badgeWidth, 4)).toBe(1);
    expect(computeSingleLineVisibleCount(60, [120], badgeWidth, 4)).toBe(1);
  });

  it("handles empty tag lists gracefully", () => {
    expect(computeSingleLineVisibleCount(150, [], badgeWidth, 4)).toBe(0);
  });
});
