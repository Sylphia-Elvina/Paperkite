import { describe, expect, it } from "vitest";
import { formatDateYmd, formatShortDateTime, formatTimeOnly, safeDateTimestamp } from "./dateFormat";

describe("formatShortDateTime", () => {
  it("returns fallback for nullish, empty, or malformed timestamps", () => {
    expect(formatShortDateTime(null, { emptyFallback: "尚未同步" })).toBe("尚未同步");
    expect(formatShortDateTime(undefined)).toBe("");
    expect(formatShortDateTime("")).toBe("");
    expect(formatShortDateTime("not-a-date", { emptyFallback: "-" })).toBe("-");
    expect(formatShortDateTime("not-a-date")).not.toContain("Invalid Date");
  });

  it("formats valid ISO timestamps with optional seconds", () => {
    const withoutSec = formatShortDateTime("2026-12-23T08:09:10.000Z");
    const withSec = formatShortDateTime("2026-12-23T08:09:10.000Z", { includeSeconds: true });
    expect(withoutSec.length).toBeGreaterThan(0);
    expect(withoutSec).not.toContain("Invalid Date");
    expect(withSec.length).toBeGreaterThanOrEqual(withoutSec.length);
  });
});

describe("formatTimeOnly", () => {
  it("returns fallback for nullish, empty, or malformed timestamps", () => {
    expect(formatTimeOnly(null)).toBe("");
    expect(formatTimeOnly(undefined, "-")).toBe("-");
    expect(formatTimeOnly("", "--:--")).toBe("--:--");
    expect(formatTimeOnly("not-a-date", "无效")).toBe("无效");
    expect(formatTimeOnly("not-a-date")).not.toContain("Invalid Date");
  });

  it("formats valid ISO timestamps as time strings", () => {
    const result = formatTimeOnly("2026-12-23T08:09:10.000Z");
    expect(result.length).toBeGreaterThan(0);
    expect(result).not.toContain("Invalid Date");
    expect(result).toMatch(/\d{2}:\d{2}:\d{2}/);
  });
});

describe("formatDateYmd", () => {
  it("returns fallback for nullish, empty, or malformed timestamps", () => {
    expect(formatDateYmd(null)).toBe("");
    expect(formatDateYmd(undefined, "-")).toBe("-");
    expect(formatDateYmd("", "未知日期")).toBe("未知日期");
    expect(formatDateYmd("not-a-date", "无效")).toBe("无效");
    expect(formatDateYmd("not-a-date")).not.toContain("Invalid Date");
    expect(formatDateYmd("not-a-date")).not.toContain("NaN");
  });

  it("formats valid ISO timestamps as YYYY/MM/DD date strings", () => {
    const result = formatDateYmd("2026-12-23T08:09:10.000Z");
    expect(result.length).toBeGreaterThan(0);
    expect(result).not.toContain("Invalid Date");
    expect(result).not.toContain("NaN");
    expect(result).toMatch(/\d{4}\D\d{2}\D\d{2}/);
  });
});

describe("safeDateTimestamp", () => {
  it("returns 0 for nullish, empty, or malformed timestamps and never NaN", () => {
    for (const input of [null, undefined, "", "not-a-date"]) {
      const value = safeDateTimestamp(input);
      expect(Number.isNaN(value)).toBe(false);
      expect(value).toBe(0);
    }
  });

  it("returns finite millisecond epoch values for valid ISO timestamps", () => {
    const iso = "2026-12-23T08:09:10.000Z";
    expect(safeDateTimestamp(iso)).toBe(Date.parse(iso));
    expect(safeDateTimestamp("2026-12-24T00:00:00.000Z")).toBeGreaterThan(safeDateTimestamp(iso));
  });
});
