import DOMPurify, { type Config as DOMPurifyConfig } from "dompurify";
import { marked } from "marked";
import { api, isTauriRuntime } from "@/api/tauri";

marked.setOptions({
  breaks: true,
  gfm: true,
});

export const MARKDOWN_ALLOWED_TAGS = [
  "p",
  "br",
  "hr",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "strong",
  "b",
  "em",
  "i",
  "del",
  "s",
  "code",
  "pre",
  "blockquote",
  "ul",
  "ol",
  "li",
  "table",
  "thead",
  "tbody",
  "tr",
  "th",
  "td",
  "a",
  "span",
] as const;

export const MARKDOWN_ALLOWED_ATTR = ["href", "title", "align", "rel", "target"] as const;

export const MARKDOWN_ALLOWED_URI_REGEXP = /^https:\/\//i;

export const MARKDOWN_SANITIZE_CONFIG: DOMPurifyConfig = {
  ALLOWED_TAGS: [...MARKDOWN_ALLOWED_TAGS],
  ALLOWED_ATTR: [...MARKDOWN_ALLOWED_ATTR],
  ALLOW_DATA_ATTR: false,
  ALLOW_ARIA_ATTR: false,
  ALLOWED_URI_REGEXP: MARKDOWN_ALLOWED_URI_REGEXP,
};

interface SanitizeElementLike {
  tagName?: string;
  getAttribute(name: string): string | null;
  setAttribute(name: string, value: string): void;
  removeAttribute(name: string): void;
}

export function sanitizeHttpsHref(raw: string | null | undefined): string | null {
  const trimmed = (raw ?? "").trim();
  if (!trimmed || /[\u0000-\u001F\u007F]/.test(trimmed)) {
    return null;
  }
  try {
    const parsed = new URL(trimmed);
    if (parsed.protocol !== "https:") return null;
    if (!parsed.hostname) return null;
    if (parsed.username || parsed.password) return null;
    return parsed.href;
  } catch {
    return null;
  }
}

export function enforceSafeAnchorElement(node: SanitizeElementLike): void {
  const tag = (node.tagName ?? "").toUpperCase();
  if (tag === "A") {
    const safeHref = sanitizeHttpsHref(node.getAttribute("href"));
    if (safeHref) {
      node.setAttribute("href", safeHref);
      node.setAttribute("rel", "noopener noreferrer");
      node.setAttribute("target", "_blank");
    } else {
      node.removeAttribute("href");
      node.removeAttribute("rel");
      node.removeAttribute("target");
    }
    return;
  }
  node.removeAttribute("href");
  node.removeAttribute("rel");
  node.removeAttribute("target");
}

let purifyHookInstalled = false;

function ensurePurifyHook(): void {
  if (purifyHookInstalled || !DOMPurify.isSupported) return;
  DOMPurify.addHook("afterSanitizeAttributes", (node) => {
    enforceSafeAnchorElement(node);
  });
  purifyHookInstalled = true;
}

function escapeHtmlPlaintext(raw: string): string {
  return raw
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&#39;");
}

/**
 * Renders Markdown to strictly sanitized HTML for entity detail cards and release notes.
 * Disallows images, forms, scripts, styles, and any non-HTTPS links.
 */
export function renderSafeMarkdown(markdown: string): string {
  const source = markdown ?? "";
  if (!source.trim()) return "";
  if (!DOMPurify.isSupported) {
    // Fail closed if executed outside a DOM environment.
    return escapeHtmlPlaintext(source);
  }
  ensurePurifyHook();
  const rawHtml = marked.parse(source, { async: false }) as string;
  return DOMPurify.sanitize(rawHtml, MARKDOWN_SANITIZE_CONFIG);
}

export interface SafeMarkdownLinkClickOptions {
  openUrl?: (url: string) => Promise<void>;
  onError?: (err: unknown, url: string) => void;
}

/**
 * Intercepts clicks on rendered Markdown links so WebView never navigates directly.
 * Only verified HTTPS links are forwarded to the system browser via backend opener.
 */
export function handleSafeMarkdownLinkClick(
  event: Pick<MouseEvent, "target" | "preventDefault">,
  options?: SafeMarkdownLinkClickOptions,
): void {
  const target = event.target as { closest?: (selector: string) => Element | null } | null;
  const anchor = target?.closest?.("a") ?? null;
  if (!anchor) return;
  event.preventDefault();
  const safeHref = sanitizeHttpsHref(anchor.getAttribute("href"));
  if (!safeHref) return;

  const opener = options?.openUrl ?? (isTauriRuntime() ? (url: string) => api.openExternalUrl(url) : null);
  if (!opener) return;

  void opener(safeHref).catch((err) => {
    options?.onError?.(err, safeHref);
  });
}
