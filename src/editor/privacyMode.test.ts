import { EditorSelection, EditorState } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import { describe, expect, it } from "vitest";
import { computePrivacyFocusRange, findSentenceBounds } from "./privacyMode";

function createMockView(
  docText: string,
  selection: { anchor: number; head?: number },
  wrapWidth = 10,
): EditorView {
  const state = EditorState.create({
    doc: docText,
    selection: EditorSelection.single(selection.anchor, selection.head ?? selection.anchor),
  });

  // Deterministic fake visual line wrapping (wrapWidth chars per visual line inside each paragraph)
  const moveToLineBoundary = (
    start: ReturnType<typeof EditorSelection.cursor>,
    forward: boolean,
    includeWrap?: boolean,
  ) => {
    const line = state.doc.lineAt(start.head);
    if (!includeWrap || wrapWidth <= 0) {
      return EditorSelection.cursor(forward ? line.to : line.from);
    }
    const rel = start.head - line.from;
    const maxChunk = Math.max(0, Math.floor((Math.max(line.length, 1) - 1) / wrapWidth));
    let chunk = Math.min(maxChunk, Math.floor(rel / wrapWidth));
    if (rel > 0 && rel % wrapWidth === 0 && start.assoc < 0) {
      chunk = Math.max(0, chunk - 1);
    }
    const chunkStart = line.from + chunk * wrapWidth;
    const chunkEnd = Math.min(line.to, chunkStart + wrapWidth);
    return EditorSelection.cursor(forward ? chunkEnd : chunkStart);
  };

  return {
    state,
    moveToLineBoundary,
  } as unknown as EditorView;
}

describe("findSentenceBounds", () => {
  it("handles empty lines and lines without sentence punctuation", () => {
    expect(findSentenceBounds("", 0)).toEqual({ from: 0, to: 0 });
    expect(findSentenceBounds("测试正文段落内容", 3)).toEqual({ from: 0, to: 8 });
  });

  it("splits Chinese sentences including trailing quotes and stacked punctuation", () => {
    const line = "“第一句话！”第二句话……第三句。";
    expect(findSentenceBounds(line, 2)).toEqual({ from: 0, to: 7 });
    expect(findSentenceBounds(line, 7)).toEqual({ from: 7, to: 13 });
    expect(findSentenceBounds(line, 13)).toEqual({ from: 13, to: 17 });
    expect(findSentenceBounds(line, line.length)).toEqual({ from: 13, to: 17 });
  });

  it("handles English punctuation and mixed clauses", () => {
    const line = "Hello world! Next sentence? End.";
    expect(findSentenceBounds(line, 5)).toEqual({ from: 0, to: 12 });
    expect(findSentenceBounds(line, 14)).toEqual({ from: 12, to: 27 });
    expect(findSentenceBounds(line, 28)).toEqual({ from: 27, to: 32 });
  });
});

describe("computePrivacyFocusRange", () => {
  it("computes paragraph scope across the active logical line", () => {
    const doc = "第一段文字内容。\n\n第二段第一句。第二段第二句。";
    const view = createMockView(doc, { anchor: 14 });
    const range = computePrivacyFocusRange(view, "paragraph");
    expect(doc.slice(range.from, range.to)).toBe("第二段第一句。第二段第二句。");
  });

  it("computes sentence scope inside a multi-sentence paragraph", () => {
    const doc = "第一句内容。第二句内容！第三句内容。";
    const view = createMockView(doc, { anchor: 8 });
    const range = computePrivacyFocusRange(view, "sentence");
    expect(doc.slice(range.from, range.to)).toBe("第二句内容！");
  });

  it("computes single visual wrapped line scope", () => {
    const doc = "一二三四五六七八九十甲乙丙丁戊己庚辛壬癸";
    const view = createMockView(doc, { anchor: 13 }, 10);
    const range = computePrivacyFocusRange(view, "visual-line");
    expect(doc.slice(range.from, range.to)).toBe("甲乙丙丁戊己庚辛壬癸");
  });

  it("computes visual-line-prev within a wrapped paragraph", () => {
    const doc = "一二三四五六七八九十甲乙丙丁戊己庚辛壬癸子丑寅卯";
    const view = createMockView(doc, { anchor: 21 }, 10);
    const range = computePrivacyFocusRange(view, "visual-line-prev");
    expect(doc.slice(range.from, range.to)).toBe("甲乙丙丁戊己庚辛壬癸子丑寅卯");
  });

  it("skips blank paragraph separator lines in visual-line-prev mode", () => {
    const doc = "一二三四五六七八九十甲乙丙丁\n\n子丑寅卯辰巳";
    const caret = doc.indexOf("寅");
    const view = createMockView(doc, { anchor: caret }, 10);
    const range = computePrivacyFocusRange(view, "visual-line-prev");
    expect(doc.slice(range.from, range.to)).toBe("甲乙丙丁\n\n子丑寅卯辰巳");
  });

  it("unions non-empty user selections into the focus range", () => {
    const doc = "第一句。第二句。第三句。";
    const view = createMockView(doc, { anchor: 1, head: 10 });
    const range = computePrivacyFocusRange(view, "sentence");
    expect(range.from).toBeLessThanOrEqual(1);
    expect(range.to).toBeGreaterThanOrEqual(10);
  });
});
