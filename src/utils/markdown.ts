import DOMPurify from "dompurify";
import { marked } from "marked";

marked.setOptions({
  breaks: true,
  gfm: true,
});

/**
 * Renders Markdown to sanitized HTML for entity detail cards and previews.
 */
export function renderSafeMarkdown(markdown: string): string {
  const source = markdown ?? "";
  if (!source.trim()) return "";
  const rawHtml = marked.parse(source, { async: false }) as string;
  return DOMPurify.sanitize(rawHtml, {
    USE_PROFILES: { html: true },
  });
}
