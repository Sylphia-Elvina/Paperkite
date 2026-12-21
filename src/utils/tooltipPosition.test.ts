import { describe, expect, it } from "vitest";
import { computeTooltipPosition } from "./tooltipPosition";

describe("computeTooltipPosition", () => {
  it("places tooltip centered below the anchor when space is sufficient", () => {
    const pos = computeTooltipPosition({
      anchor: { left: 200, top: 40, right: 230, bottom: 70, width: 30, height: 30 },
      tooltipWidth: 100,
      tooltipHeight: 28,
      viewportWidth: 1280,
      viewportHeight: 800,
    });

    expect(pos).toEqual({
      left: 165,
      top: 78,
      placement: "bottom",
    });
  });

  it("flips tooltip above the anchor near the bottom viewport edge", () => {
    const pos = computeTooltipPosition({
      anchor: { left: 100, top: 770, right: 160, bottom: 796, width: 60, height: 26 },
      tooltipWidth: 120,
      tooltipHeight: 28,
      viewportWidth: 1280,
      viewportHeight: 800,
    });

    expect(pos).toEqual({
      left: 70,
      top: 734,
      placement: "top",
    });
  });

  it("clamps horizontally when anchor is close to the right edge", () => {
    const pos = computeTooltipPosition({
      anchor: { left: 1238, top: 0, right: 1280, bottom: 44, width: 42, height: 44 },
      tooltipWidth: 80,
      tooltipHeight: 28,
      viewportWidth: 1280,
      viewportHeight: 800,
    });

    expect(pos).toEqual({
      left: 1192,
      top: 52,
      placement: "bottom",
    });
  });

  it("clamps horizontally when anchor is close to the left edge", () => {
    const pos = computeTooltipPosition({
      anchor: { left: 4, top: 100, right: 42, bottom: 138, width: 38, height: 38 },
      tooltipWidth: 120,
      tooltipHeight: 28,
      viewportWidth: 1280,
      viewportHeight: 800,
    });

    expect(pos).toEqual({
      left: 8,
      top: 146,
      placement: "bottom",
    });
  });

  it("keeps tooltip inside viewport when both sides are tight", () => {
    const pos = computeTooltipPosition({
      anchor: { left: 50, top: 20, right: 80, bottom: 40, width: 30, height: 20 },
      tooltipWidth: 100,
      tooltipHeight: 40,
      viewportWidth: 200,
      viewportHeight: 60,
    });

    expect(pos.top).toBeGreaterThanOrEqual(8);
    expect(pos.top + 40).toBeLessThanOrEqual(60);
    expect(pos.left).toBeGreaterThanOrEqual(8);
  });
});
