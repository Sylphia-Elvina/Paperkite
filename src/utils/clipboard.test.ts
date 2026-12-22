import { afterEach, describe, expect, it, vi } from "vitest";
import { copyTextToClipboard } from "./clipboard";

describe("copyTextToClipboard", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
  });

  it("uses navigator.clipboard.writeText when available", async () => {
    const writeText = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", { clipboard: { writeText } });

    await expect(copyTextToClipboard("https://example.com/app.apk")).resolves.toBe(true);
    expect(writeText).toHaveBeenCalledWith("https://example.com/app.apk");
  });

  it("falls back to temporary textarea + document.execCommand('copy') when clipboard API rejects", async () => {
    const writeText = vi.fn().mockRejectedValue(new Error("NotAllowedError"));
    vi.stubGlobal("navigator", { clipboard: { writeText } });

    const appended: unknown[] = [];
    const removed: unknown[] = [];
    const fakeTextarea = {
      value: "",
      style: {} as Record<string, string>,
      setAttribute: vi.fn(),
      focus: vi.fn(),
      select: vi.fn(),
      setSelectionRange: vi.fn(),
    };
    const execCommand = vi.fn().mockReturnValue(true);
    vi.stubGlobal("document", {
      activeElement: null,
      body: {
        appendChild: (node: unknown) => appended.push(node),
        removeChild: (node: unknown) => removed.push(node),
      },
      contains: () => false,
      createElement: vi.fn().mockReturnValue(fakeTextarea),
      execCommand,
    });

    await expect(copyTextToClipboard("fallback-text")).resolves.toBe(true);
    expect(fakeTextarea.value).toBe("fallback-text");
    expect(execCommand).toHaveBeenCalledWith("copy");
    expect(appended).toHaveLength(1);
    expect(removed).toHaveLength(1);
  });

  it("returns false when both clipboard API and DOM fallback are unavailable", async () => {
    vi.stubGlobal("navigator", {});
    vi.stubGlobal("document", undefined);

    await expect(copyTextToClipboard("cannot-copy")).resolves.toBe(false);
  });
});
