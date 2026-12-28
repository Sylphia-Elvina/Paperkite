import { describe, expect, it, vi } from "vitest";
import {
  MARKDOWN_ALLOWED_ATTR,
  MARKDOWN_ALLOWED_TAGS,
  MARKDOWN_ALLOWED_URI_REGEXP,
  MARKDOWN_SANITIZE_CONFIG,
  enforceSafeAnchorElement,
  handleSafeMarkdownLinkClick,
  renderSafeMarkdown,
  sanitizeHttpsHref,
} from "./markdown";

function createFakeElement(tagName: string, attrs: Record<string, string>) {
  const map = new Map<string, string>(Object.entries(attrs));
  return {
    tagName,
    getAttribute: (name: string) => map.get(name) ?? null,
    setAttribute: (name: string, value: string) => {
      map.set(name, value);
    },
    removeAttribute: (name: string) => {
      map.delete(name);
    },
    snapshot: () => Object.fromEntries(map.entries()),
  };
}

describe("markdown sanitization & external link security", () => {
  it("uses a strict allowlist banning images, scripts, styles, forms, iframes and svgs", () => {
    const tags = new Set<string>(MARKDOWN_ALLOWED_TAGS);
    for (const forbidden of [
      "img",
      "picture",
      "svg",
      "iframe",
      "script",
      "style",
      "form",
      "input",
      "button",
      "object",
      "embed",
      "meta",
      "link",
    ]) {
      expect(tags.has(forbidden)).toBe(false);
    }
    expect(tags.has("a")).toBe(true);
    expect(tags.has("p")).toBe(true);
    expect(tags.has("code")).toBe(true);

    const attrs = new Set<string>(MARKDOWN_ALLOWED_ATTR);
    expect(attrs.has("style")).toBe(false);
    expect(attrs.has("onerror")).toBe(false);
    expect(attrs.has("src")).toBe(false);
    expect(MARKDOWN_SANITIZE_CONFIG.ALLOW_DATA_ATTR).toBe(false);
    expect(MARKDOWN_SANITIZE_CONFIG.ALLOW_ARIA_ATTR).toBe(false);

    expect(MARKDOWN_ALLOWED_URI_REGEXP.test("https://example.com/a")).toBe(true);
    expect(MARKDOWN_ALLOWED_URI_REGEXP.test("http://example.com/a")).toBe(false);
    expect(MARKDOWN_ALLOWED_URI_REGEXP.test("javascript:alert(1)")).toBe(false);
    expect(MARKDOWN_ALLOWED_URI_REGEXP.test("data:text/html,hi")).toBe(false);
  });

  it("validates only clean https URLs without userinfo or control chars", () => {
    expect(sanitizeHttpsHref("https://github.com/Sylphia-Elvina/Paperkite/releases")).toBe(
      "https://github.com/Sylphia-Elvina/Paperkite/releases",
    );
    expect(sanitizeHttpsHref("  https://example.com/path?q=1#top  ")).toBe(
      "https://example.com/path?q=1#top",
    );

    expect(sanitizeHttpsHref("http://example.com")).toBeNull();
    expect(sanitizeHttpsHref("javascript:alert(1)")).toBeNull();
    expect(sanitizeHttpsHref("data:image/png;base64,AAAA")).toBeNull();
    expect(sanitizeHttpsHref("file:///C:/Windows/win.ini")).toBeNull();
    expect(sanitizeHttpsHref("https://user:pass@example.com/")).toBeNull();
    expect(sanitizeHttpsHref("https://example.com/\nfoo")).toBeNull();
    expect(sanitizeHttpsHref("/relative/path")).toBeNull();
    expect(sanitizeHttpsHref("")).toBeNull();
  });

  it("enforces safe anchor attributes and strips unsafe hrefs", () => {
    const validAnchor = createFakeElement("a", {
      href: "https://example.com/docs",
      rel: "opener",
      target: "_self",
    });
    enforceSafeAnchorElement(validAnchor);
    expect(validAnchor.snapshot()).toEqual({
      href: "https://example.com/docs",
      rel: "noopener noreferrer",
      target: "_blank",
    });

    const unsafeAnchor = createFakeElement("A", {
      href: "javascript:alert(1)",
      target: "_blank",
      rel: "noopener",
    });
    enforceSafeAnchorElement(unsafeAnchor);
    expect(unsafeAnchor.snapshot()).toEqual({});

    const httpAnchor = createFakeElement("a", {
      href: "http://example.com/insecure",
    });
    enforceSafeAnchorElement(httpAnchor);
    expect(httpAnchor.snapshot()).toEqual({});

    const nonAnchor = createFakeElement("span", {
      href: "https://example.com",
      target: "_blank",
      rel: "noopener",
      title: "keep",
    });
    enforceSafeAnchorElement(nonAnchor);
    expect(nonAnchor.snapshot()).toEqual({ title: "keep" });
  });

  it("fails closed in non-DOM environments without returning raw unescaped HTML", () => {
    const out = renderSafeMarkdown("<script>alert(1)</script><img src=x onerror=alert(2)>");
    expect(out).not.toContain("<script>");
    expect(out).not.toContain("<img");
    expect(out).toContain("&lt;script&gt;");
  });

  it("intercepts Markdown link clicks and forwards only verified https URLs", async () => {
    const openUrl = vi.fn().mockResolvedValue(undefined);
    const preventDefault = vi.fn();

    const anchor = {
      getAttribute: (name: string) =>
        name === "href" ? "https://example.com/release" : null,
    } as unknown as Element;

    handleSafeMarkdownLinkClick(
      {
        target: { closest: () => anchor } as unknown as EventTarget,
        preventDefault,
      },
      { openUrl },
    );

    expect(preventDefault).toHaveBeenCalledTimes(1);
    expect(openUrl).toHaveBeenCalledWith("https://example.com/release");
  });

  it("blocks default navigation on unsafe links without calling opener", () => {
    const openUrl = vi.fn().mockResolvedValue(undefined);
    const preventDefault = vi.fn();

    for (const badHref of ["http://example.com", "javascript:alert(1)", "https://u:p@example.com"]) {
      const anchor = {
        getAttribute: (name: string) => (name === "href" ? badHref : null),
      } as unknown as Element;

      handleSafeMarkdownLinkClick(
        {
          target: { closest: () => anchor } as unknown as EventTarget,
          preventDefault,
        },
        { openUrl },
      );
    }

    expect(preventDefault).toHaveBeenCalledTimes(3);
    expect(openUrl).not.toHaveBeenCalled();
  });

  it("ignores clicks outside anchors and forwards opener errors to onError", async () => {
    const openUrl = vi.fn().mockRejectedValue(new Error("opener failed"));
    const onError = vi.fn();
    const preventDefault = vi.fn();

    handleSafeMarkdownLinkClick(
      {
        target: { closest: () => null } as unknown as EventTarget,
        preventDefault,
      },
      { openUrl, onError },
    );
    expect(preventDefault).not.toHaveBeenCalled();
    expect(openUrl).not.toHaveBeenCalled();

    const anchor = {
      getAttribute: () => "https://example.com/fail",
    } as unknown as Element;
    handleSafeMarkdownLinkClick(
      {
        target: { closest: () => anchor } as unknown as EventTarget,
        preventDefault,
      },
      { openUrl, onError },
    );
    await Promise.resolve();
    expect(onError).toHaveBeenCalledTimes(1);
    expect(onError.mock.calls[0]?.[1]).toBe("https://example.com/fail");
  });
});
