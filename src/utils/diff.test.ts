import { describe, expect, it } from "vitest";
import { computeLineDiff, computeSideBySideBlocks } from "./diff";

describe("diff utilities", () => {
  it("handles identical text and normalizes CRLF line endings", () => {
    const diff = computeLineDiff("第一段\r\n第二段", "第一段\n第二段");
    expect(diff).toEqual([
      { type: "same", text: "第一段" },
      { type: "same", text: "第二段" },
    ]);
  });

  it("computes minimal LCS additions, deletions, and unchanged lines", () => {
    const diff = computeLineDiff("甲\n乙\n丙\n丁", "甲\n乙改\n丙\n戊\n丁");
    expect(diff).toEqual([
      { type: "same", text: "甲" },
      { type: "del", text: "乙" },
      { type: "add", text: "乙改" },
      { type: "same", text: "丙" },
      { type: "add", text: "戊" },
      { type: "same", text: "丁" },
    ]);
  });

  it("groups side-by-side blocks cleanly for conflict resolution", () => {
    const blocks = computeSideBySideBlocks(
      "共同开篇\n旧段落一\n旧段落二\n共同结尾",
      "共同开篇\n新段落一\n共同结尾\n新增尾注",
    );

    expect(blocks).toEqual([
      { id: 0, kind: "same", leftLines: ["共同开篇"], rightLines: ["共同开篇"] },
      {
        id: 1,
        kind: "diff",
        leftLines: ["旧段落一", "旧段落二"],
        rightLines: ["新段落一"],
      },
      { id: 2, kind: "same", leftLines: ["共同结尾"], rightLines: ["共同结尾"] },
      { id: 3, kind: "diff", leftLines: [], rightLines: ["新增尾注"] },
    ]);
  });

  it("falls back linearly for very large inputs without throwing", () => {
    const linesA = Array.from({ length: 510 }, (_, i) => `line-${i}`).join("\n");
    const linesB = Array.from({ length: 510 }, (_, i) =>
      i === 250 ? "line-250-edited" : `line-${i}`,
    ).join("\n");

    const diff = computeLineDiff(linesA, linesB);
    expect(diff.filter((d) => d.type === "del")).toEqual([{ type: "del", text: "line-250" }]);
    expect(diff.filter((d) => d.type === "add")).toEqual([
      { type: "add", text: "line-250-edited" },
    ]);
  });
});
