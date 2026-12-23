import { describe, expect, it } from "vitest";
import { formatShortDateTime } from "./dateFormat";

describe("formatShortDateTime", () => {
  it("returns fallback for nullish or invalid timestamps", () => {
    expect(formatShortDateTime(null, { emptyFallback: "尚未同步" })).toBe("尚未同步");
    expect(formatShortDateTime(undefined)).toBe("");
    expect(formatShortDateTime("not-a-date", { emptyFallback: "-" })).toBe("-");
  });

  it("formats valid ISO timestamps with optional seconds", () => {
    const withoutSec = formatShortDateTime("2026-12-23T08:09:10.000Z");
    const withSec = formatShortDateTime("2026-12-23T08:09:10.000Z", { includeSeconds: true });
    expect(withoutSec.length).toBeGreaterThan(0);
    expect(withSec.length).toBeGreaterThanOrEqual(withoutSec.length);
  });
});
