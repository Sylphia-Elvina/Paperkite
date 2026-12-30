// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from "vitest";
import { handleSafeMarkdownLinkClick, renderSafeMarkdown } from "./markdown";

describe("markdown sanitization in real DOM (jsdom + DOMPurify)", () => {
  afterEach(() => {
    document.body.innerHTML = "";
  });
  it("strips scripts, event handlers, images, svgs, iframes, forms, styles, and data/aria attrs", () => {
    const md = [
      "**安全粗体** 与 `行内代码`",
      "",
      `<script>window.__xss = 1;</script>`,
      `<img src="https://example.com/a.png" onerror="alert(1)" />`,
      `<svg onload="alert(2)"><circle r="5" /></svg>`,
      `<iframe src="https://evil.example/"></iframe>`,
      `<form action="https://evil.example/"><input name="k" /></form>`,
      `<p style="color:red" data-secret="1" aria-label="x">保留文本</p>`,
    ].join("\n");

    const html = renderSafeMarkdown(md);
    const host = document.createElement("div");
    host.innerHTML = html;

    expect(host.querySelector("strong")?.textContent).toBe("安全粗体");
    expect(host.querySelector("code")?.textContent).toBe("行内代码");
    expect(host.textContent).toContain("保留文本");

    for (const forbidden of ["script", "img", "svg", "iframe", "form", "input", "style"]) {
      expect(host.querySelector(forbidden), `must strip <${forbidden}>`).toBeNull();
    }

    const p = Array.from(host.querySelectorAll("p")).find((el) =>
      el.textContent?.includes("保留文本"),
    );
    expect(p).toBeDefined();
    expect(p?.getAttribute("style")).toBeNull();
    expect(p?.getAttribute("data-secret")).toBeNull();
    expect(p?.getAttribute("aria-label")).toBeNull();
  });

  it("enforces afterSanitizeAttributes hook: hardens https links and strips unsafe hrefs", () => {
    const md = [
      "[安全外链](https://example.com/docs?q=1#top)",
      "[明文HTTP](http://example.com/insecure)",
      "[脚本协议](javascript:alert(1))",
      "[带凭证外链](https://user:pass@example.com/secret)",
      `<a href="https://example.com/custom" target="_self" rel="opener">覆写属性</a>`,
      `<span href="https://example.com/non-anchor" target="_blank" rel="noopener">非链接</span>`,
    ].join("\n\n");

    const html = renderSafeMarkdown(md);
    const host = document.createElement("div");
    host.innerHTML = html;

    const anchors = Array.from(host.querySelectorAll("a"));
    const byText = (text: string) => anchors.find((a) => a.textContent === text);

    const safe = byText("安全外链");
    expect(safe?.getAttribute("href")).toBe("https://example.com/docs?q=1#top");
    expect(safe?.getAttribute("rel")).toBe("noopener noreferrer");
    expect(safe?.getAttribute("target")).toBe("_blank");

    const custom = byText("覆写属性");
    expect(custom?.getAttribute("href")).toBe("https://example.com/custom");
    expect(custom?.getAttribute("rel")).toBe("noopener noreferrer");
    expect(custom?.getAttribute("target")).toBe("_blank");

    for (const unsafeLabel of ["明文HTTP", "脚本协议", "带凭证外链"]) {
      const a = byText(unsafeLabel);
      expect(a, `anchor "${unsafeLabel}" should stay as inert element`).toBeDefined();
      expect(a?.getAttribute("href")).toBeNull();
      expect(a?.getAttribute("rel")).toBeNull();
      expect(a?.getAttribute("target")).toBeNull();
    }

    const span = host.querySelector("span");
    expect(span?.textContent).toBe("非链接");
    expect(span?.getAttribute("href")).toBeNull();
    expect(span?.getAttribute("rel")).toBeNull();
    expect(span?.getAttribute("target")).toBeNull();
  });

  it("intercepts clicks on real rendered anchors and only forwards safe https URLs", async () => {
    const html = renderSafeMarkdown(
      "[安全](https://example.com/ok) [危险](http://example.com/bad)",
    );
    const host = document.createElement("div");
    host.innerHTML = html;
    document.body.appendChild(host);

    const openUrl = vi.fn().mockResolvedValue(undefined);
    host.addEventListener("click", (ev) => {
      handleSafeMarkdownLinkClick(ev, { openUrl });
    });

    const [safeAnchor, badAnchor] = Array.from(host.querySelectorAll("a"));
    const safeClick = new MouseEvent("click", { bubbles: true, cancelable: true });
    safeAnchor.dispatchEvent(safeClick);
    expect(safeClick.defaultPrevented).toBe(true);
    expect(openUrl).toHaveBeenCalledTimes(1);
    expect(openUrl).toHaveBeenCalledWith("https://example.com/ok");

    const badClick = new MouseEvent("click", { bubbles: true, cancelable: true });
    badAnchor.dispatchEvent(badClick);
    expect(badClick.defaultPrevented).toBe(true);
    expect(openUrl).toHaveBeenCalledTimes(1);

    host.remove();
  });
});
