import { describe, expect, it } from "vitest";
import { countNovelWords } from "./createEditor";

describe("countNovelWords", () => {
  it("counts visible non-whitespace characters including CJK, digits, and punctuation", () => {
    expect(countNovelWords("")).toBe(0);
    expect(countNovelWords("   \t\r\n\u3000  ")).toBe(0);
    expect(countNovelWords("第一章 测试章节")).toBe(7);
    expect(countNovelWords("“你好，世界！”\n\n\u3000\u3000abc 123")).toBe(14);
  });
});
