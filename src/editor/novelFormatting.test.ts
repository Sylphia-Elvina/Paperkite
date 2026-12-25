import { describe, expect, it } from "vitest";
import {
  FULLWIDTH_INDENT,
  formatDocumentContent,
  formatNovelContent,
  formatPastedText,
  normalizeBlankLineMode,
} from "./novelFormatting";

describe("novelFormatting", () => {
  it("normalizes legacy boolean and string blank-line modes", () => {
    expect(normalizeBlankLineMode(true)).toBe("single");
    expect(normalizeBlankLineMode(false)).toBe("none");
    expect(normalizeBlankLineMode("none")).toBe("none");
    expect(normalizeBlankLineMode("single")).toBe("single");
    expect(normalizeBlankLineMode("multiple")).toBe("multiple");
    expect(normalizeBlankLineMode(undefined)).toBe("single");
  });

  it("strips legacy full-width spaces and joins with single blank line when mode is 'single'", () => {
    const input = `\n\n${FULLWIDTH_INDENT}第一段正文。  \n  第二段正文。\r\n\r\n\r\n${FULLWIDTH_INDENT}第三段已有缩进。\n   \n\n`;
    const out = formatDocumentContent(input, {
      firstLineIndent: true,
      paragraphBlankLine: "single",
    });
    expect(out).toBe("第一段正文。\n\n第二段正文。\n\n第三段已有缩进。");
  });

  it("strips leading spaces and joins with single newline when mode is 'none'", () => {
    const input = `${FULLWIDTH_INDENT}第一段正文。  \n\n  第二段正文。\r\n\r\n${FULLWIDTH_INDENT}第三段。\n   \n`;
    const out = formatNovelContent(input, {
      firstLineIndent: true,
      paragraphBlankLine: "none",
    });
    expect(out).toBe("第一段正文。\n第二段正文。\n第三段。");
  });

  it("preserves exact existing blank line counts (0, 1, 2+) when mode is 'multiple'", () => {
    const input = [
      "",
      "   ",
      `${FULLWIDTH_INDENT}第一段。  `,
      "  紧邻的第二段。",
      "",
      `${FULLWIDTH_INDENT}空一行的第三段。`,
      "   ",
      "",
      "空两行的第四段。  ",
      "",
      "",
      "",
      "空三行的第五段。",
      "  ",
      "",
    ].join("\n");

    const out = formatDocumentContent(input, {
      firstLineIndent: true,
      paragraphBlankLine: "multiple",
    });

    expect(out).toBe(
      [
        "第一段。",
        "紧邻的第二段。",
        "",
        "空一行的第三段。",
        "",
        "",
        "空两行的第四段。",
        "",
        "",
        "",
        "空三行的第五段。",
      ].join("\n"),
    );
  });

  it("returns empty string for whitespace-only document across all modes", () => {
    const blank = `  \n${FULLWIDTH_INDENT}\n\r\n  `;
    expect(formatDocumentContent(blank, { firstLineIndent: true, paragraphBlankLine: "none" })).toBe("");
    expect(formatDocumentContent(blank, { firstLineIndent: true, paragraphBlankLine: "single" })).toBe("");
    expect(formatDocumentContent(blank, { firstLineIndent: true, paragraphBlankLine: "multiple" })).toBe("");
  });

  it("formats multi-paragraph pasted text without injecting full-width spaces", () => {
    const raw = `第一段\n${FULLWIDTH_INDENT}第二段\n\n\n第三段`;
    expect(
      formatPastedText(raw, { firstLineIndent: true, paragraphBlankLine: "single" }),
    ).toBe(`第一段\n\n${FULLWIDTH_INDENT}第二段\n\n第三段`);
    expect(
      formatPastedText(raw, { firstLineIndent: true, paragraphBlankLine: "none" }),
    ).toBe(raw);
    expect(
      formatPastedText(raw, { firstLineIndent: true, paragraphBlankLine: "multiple" }),
    ).toBe(raw);
  });

  it("leaves single-line paste untouched", () => {
    expect(
      formatPastedText("词语", { firstLineIndent: true, paragraphBlankLine: "single" }),
    ).toBe("词语");
  });
});
