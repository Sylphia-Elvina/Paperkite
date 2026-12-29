import { describe, expect, it } from "vitest";
import { splitHighlightSegments } from "@/utils/searchHighlight";

describe("splitHighlightSegments", () => {
  it("highlights multiple case-insensitive occurrences while preserving original casing", () => {
    expect(splitHighlightSegments("Alpha beta ALPHA", "alpha", false)).toEqual([
      { text: "Alpha", highlight: true },
      { text: " beta ", highlight: false },
      { text: "ALPHA", highlight: true },
    ]);
  });

  it("respects caseSensitive flag", () => {
    expect(splitHighlightSegments("Alpha beta ALPHA", "ALPHA", true)).toEqual([
      { text: "Alpha beta ", highlight: false },
      { text: "ALPHA", highlight: true },
    ]);
  });

  it("returns plain segment for empty query or HTML-like input without escaping issues", () => {
    expect(splitHighlightSegments("<script>alert(1)</script>", "", false)).toEqual([
      { text: "<script>alert(1)</script>", highlight: false },
    ]);
    expect(splitHighlightSegments("<script>alert(1)</script>", "alert", false)).toEqual([
      { text: "<script>", highlight: false },
      { text: "alert", highlight: true },
      { text: "(1)</script>", highlight: false },
    ]);
  });
});
