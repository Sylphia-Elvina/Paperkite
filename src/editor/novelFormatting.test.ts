import { describe, expect, it } from "vitest";
import {
  FULLWIDTH_INDENT,
  formatNovelContent,
  formatPastedText,
} from "./novelFormatting";

describe("novelFormatting", () => {
  it("normalizes indentation with blank line between paragraphs when both options are enabled", () => {
    const input = "第一段正文。  \n  第二段正文。\r\n\r\n\r\n　　第三段已有缩进。\n   \n\n";
    const out = formatNovelContent(input, {
      firstLineIndent: true,
      paragraphBlankLine: true,
    });
    expect(out).toBe(
      `${FULLWIDTH_INDENT}第一段正文。\n\n${FULLWIDTH_INDENT}第二段正文。\n\n${FULLWIDTH_INDENT}第三段已有缩进。`,
    );
  });

  it("joins paragraphs with single newline when paragraphBlankLine is disabled", () => {
    const input = "第一段正文。  \n\n  第二段正文。\r\n\r\n　　第三段已有缩进。\n   \n";
    const out = formatNovelContent(input, {
      firstLineIndent: true,
      paragraphBlankLine: false,
    });
    expect(out).toBe(
      `${FULLWIDTH_INDENT}第一段正文。\n${FULLWIDTH_INDENT}第二段正文。\n${FULLWIDTH_INDENT}第三段已有缩进。`,
    );
  });

  it("strips leading indentation and honors paragraphBlankLine when indent is disabled", () => {
    const input = `${FULLWIDTH_INDENT}第一段。\n  第二段。   \n\n`;
    expect(
      formatNovelContent(input, { firstLineIndent: false, paragraphBlankLine: true }),
    ).toBe("第一段。\n\n第二段。");
    expect(
      formatNovelContent(input, { firstLineIndent: false, paragraphBlankLine: false }),
    ).toBe("第一段。\n第二段。");
  });

  it("formats multi-paragraph pasted text with indent and blank-line spacing", () => {
    const raw = `第一段\n${FULLWIDTH_INDENT}第二段\n\n\n第三段`;
    expect(
      formatPastedText(raw, { firstLineIndent: true, paragraphBlankLine: true }, true),
    ).toBe(
      `${FULLWIDTH_INDENT}第一段\n\n${FULLWIDTH_INDENT}第二段\n\n${FULLWIDTH_INDENT}第三段`,
    );
    expect(
      formatPastedText(raw, { firstLineIndent: true, paragraphBlankLine: false }, true),
    ).toBe(
      `${FULLWIDTH_INDENT}第一段\n${FULLWIDTH_INDENT}第二段\n\n\n${FULLWIDTH_INDENT}第三段`,
    );
  });

  it("does not prepend indent mid-sentence when pasting single line", () => {
    expect(
      formatPastedText("词语", { firstLineIndent: true, paragraphBlankLine: true }, false),
    ).toBe("词语");
  });
});
