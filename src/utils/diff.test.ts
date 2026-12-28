import { describe, expect, it } from "vitest";
import {
  computeLineDiff,
  computeLineDiffResult,
  computeSideBySideBlocks,
  computeSideBySideBlocksResult,
} from "./diff";

function normalizeLineEndings(text: string): string {
  return text.replace(/\r\n?/g, "\n");
}

function createMulberry32(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

describe("diff utilities", () => {
  it("handles identical text and normalizes CRLF and standalone CR line endings", () => {
    const res = computeLineDiffResult("第一段\r\n第二段\r第三段", "第一段\n第二段\n第三段");
    expect(res.degraded).toBe(false);
    expect(res.lines).toEqual([
      { type: "same", text: "第一段" },
      { type: "same", text: "第二段" },
      { type: "same", text: "第三段" },
    ]);
  });

  it("handles empty strings consistently", () => {
    expect(computeLineDiffResult("", "")).toEqual({
      lines: [{ type: "same", text: "" }],
      degraded: false,
    });
    expect(computeLineDiff("甲\n乙", "")).toEqual([
      { type: "del", text: "甲" },
      { type: "del", text: "乙" },
      { type: "add", text: "" },
    ]);
  });

  it("trims common prefix and suffix before diffing middle lines", () => {
    const oldLines = [
      ...Array.from({ length: 1200 }, (_, i) => `prefix-${i}`),
      "old-mid-1",
      "old-mid-2",
      ...Array.from({ length: 1200 }, (_, i) => `suffix-${i}`),
    ];
    const newLines = [
      ...Array.from({ length: 1200 }, (_, i) => `prefix-${i}`),
      "new-mid-1",
      ...Array.from({ length: 1200 }, (_, i) => `suffix-${i}`),
    ];

    const res = computeLineDiffResult(oldLines.join("\n"), newLines.join("\n"));
    expect(res.degraded).toBe(false);
    expect(res.lines.filter((l) => l.type === "del")).toEqual([
      { type: "del", text: "old-mid-1" },
      { type: "del", text: "old-mid-2" },
    ]);
    expect(res.lines.filter((l) => l.type === "add")).toEqual([
      { type: "add", text: "new-mid-1" },
    ]);
  });

  it("computes minimal edits via Patience anchors and Myers SES", () => {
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

  it("uses Patience unique anchors to stay aligned after inserting lines at the top", () => {
    const body = Array.from({ length: 800 }, (_, i) => `第${i}段正文`);
    const oldText = [...body, "结尾句"].join("\n");
    const newText = ["新增题记", "新增导语", ...body, "修改后的结尾句"].join("\n");

    const res = computeLineDiffResult(oldText, newText);
    expect(res.degraded).toBe(false);
    expect(res.lines.filter((l) => l.type === "same").length).toBe(800);
    expect(res.lines.filter((l) => l.type === "add").map((l) => l.text)).toEqual([
      "新增题记",
      "新增导语",
      "修改后的结尾句",
    ]);
    expect(res.lines.filter((l) => l.type === "del").map((l) => l.text)).toEqual(["结尾句"]);
  });

  it("does not treat blank or whitespace-only lines as Patience unique anchors", () => {
    // Two 450-line completely different blocks -> total Myers edit distance 1800 > MAX_D(1600).
    // If the single blank line in the middle acted as a Patience anchor, each half would have
    // distance 900 <= 1600 and degraded would stay false.
    const makeBlock = (prefix: string, count: number) =>
      Array.from({ length: count }, (_, i) => `${prefix}-${i}`);

    const oldBlank = [...makeBlock("oldA", 450), "", ...makeBlock("oldB", 450)].join("\n");
    const newBlank = [...makeBlock("newA", 450), "", ...makeBlock("newB", 450)].join("\n");
    expect(computeLineDiffResult(oldBlank, newBlank).degraded).toBe(true);

    const oldSpaces = [...makeBlock("oldA", 450), "   \t  ", ...makeBlock("oldB", 450)].join("\n");
    const newSpaces = [...makeBlock("newA", 450), "   \t  ", ...makeBlock("newB", 450)].join("\n");
    expect(computeLineDiffResult(oldSpaces, newSpaces).degraded).toBe(true);
  });

  it("handles thousands of anchored lines iteratively without stack overflow", () => {
    const oldLines: string[] = [];
    const newLines: string[] = [];
    for (let i = 0; i < 4000; i += 1) {
      oldLines.push(`anchor-${i}`);
      newLines.push(`anchor-${i}`);
      if (i % 20 === 0) {
        oldLines.push(`old-gap-${i}`);
        newLines.push(`new-gap-${i}`);
      }
    }

    const res = computeLineDiffResult(oldLines.join("\n"), newLines.join("\n"));
    expect(res.degraded).toBe(false);
    expect(res.lines.filter((l) => l.type === "same").length).toBe(4000);
    expect(res.lines.filter((l) => l.type === "del").length).toBe(200);
    expect(res.lines.filter((l) => l.type === "add").length).toBe(200);
  });

  it("computes minimal Myers SES on repeated lines with no unique anchors", () => {
    const a = ["x", "y", "x", "y", "x", "y"].join("\n");
    const b = ["x", "x", "y", "y", "x"].join("\n");
    const res = computeLineDiffResult(a, b);
    expect(res.degraded).toBe(false);

    const editCount = res.lines.filter((l) => l.type !== "same").length;
    expect(editCount).toBe(3);
    expect(res.lines.filter((l) => l.type !== "add").map((l) => l.text).join("\n")).toBe(a);
    expect(res.lines.filter((l) => l.type !== "del").map((l) => l.text).join("\n")).toBe(b);
  });

  it("marks very large high-difference inputs as degraded while preserving exact reconstruction", () => {
    const oldText = Array.from({ length: 1200 }, (_, i) => `old-line-${i}`).join("\n");
    const newText = Array.from({ length: 1200 }, (_, i) => `new-line-${i}`).join("\n");

    const res = computeLineDiffResult(oldText, newText);
    expect(res.degraded).toBe(true);
    expect(res.lines.filter((l) => l.type !== "add").map((l) => l.text).join("\n")).toBe(oldText);
    expect(res.lines.filter((l) => l.type !== "del").map((l) => l.text).join("\n")).toBe(newText);

    const sideBySide = computeSideBySideBlocksResult(oldText, newText);
    expect(sideBySide.degraded).toBe(true);
    expect(sideBySide.blocks.length).toBeGreaterThan(0);
  });

  it("degrades reliably when Myers inner loop and snake ops exceed total op budget", () => {
    // All lines are duplicated (zero Patience unique anchors) with long repeated snakes.
    const repeat = (line: string, count: number) => Array.from({ length: count }, () => line);
    const oldLines: string[] = [];
    const newLines: string[] = [];
    for (let i = 0; i < 650; i += 1) {
      oldLines.push(`a-${i}`, `a-${i}`);
      newLines.push(`b-${i}`, `b-${i}`);
    }
    const oldText = [...oldLines, ...repeat("common", 2500), "tailA", "tailA"].join("\n");
    const newText = [...newLines, ...repeat("common", 2500), "tailB", "tailB"].join("\n");

    const res = computeLineDiffResult(oldText, newText);
    expect(res.degraded).toBe(true);
    expect(res.lines.filter((l) => l.type !== "add").map((l) => l.text).join("\n")).toBe(oldText);
    expect(res.lines.filter((l) => l.type !== "del").map((l) => l.text).join("\n")).toBe(newText);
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

  it("preserves exact reconstruction identity across 250 deterministic fuzz rounds", () => {
    const rand = createMulberry32(0x20260401);
    const alphabet = ["alpha", "beta", "gamma", "delta", "", "  ", "dup", "dup", "line-A", "line-B"];
    const endings = ["\n", "\r\n", "\r"];

    for (let round = 0; round < 250; round += 1) {
      const lenA = Math.floor(rand() * 45);
      const lenB = Math.floor(rand() * 45);
      const uniquePool = Array.from({ length: 8 }, (_, idx) => `u-${round}-${idx}`);

      const pickLine = () => {
        const roll = rand();
        if (roll < 0.35) {
          return uniquePool[Math.floor(rand() * uniquePool.length)];
        }
        return alphabet[Math.floor(rand() * alphabet.length)];
      };

      const joinWithRandomEndings = (lines: string[]) => {
        let out = "";
        for (let i = 0; i < lines.length; i += 1) {
          if (i > 0) out += endings[Math.floor(rand() * endings.length)];
          out += lines[i];
        }
        return out;
      };

      const oldText = joinWithRandomEndings(Array.from({ length: lenA }, pickLine));
      const newText = joinWithRandomEndings(Array.from({ length: lenB }, pickLine));

      const { lines, degraded } = computeLineDiffResult(oldText, newText);
      expect(degraded).toBe(false);

      const rebuiltOld = lines
        .filter((l) => l.type !== "add")
        .map((l) => l.text)
        .join("\n");
      const rebuiltNew = lines
        .filter((l) => l.type !== "del")
        .map((l) => l.text)
        .join("\n");

      expect(rebuiltOld).toBe(normalizeLineEndings(oldText));
      expect(rebuiltNew).toBe(normalizeLineEndings(newText));
    }
  });
});
