import { Prec, type Extension } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";

export const FULLWIDTH_INDENT = "\u3000\u3000";

export type ParagraphBlankLineMode = "none" | "single" | "multiple";

export interface DocumentFormatRule {
  firstLineIndent: boolean;
  paragraphBlankLine: ParagraphBlankLineMode;
}

/**
 * Legacy-compatible alias kept for callers migrating from boolean `paragraphBlankLine`.
 */
export interface NovelFormatOptions {
  firstLineIndent: boolean;
  paragraphBlankLine: ParagraphBlankLineMode | boolean;
}

export function normalizeBlankLineMode(
  mode: ParagraphBlankLineMode | boolean | undefined,
): ParagraphBlankLineMode {
  if (mode === "none" || mode === "single" || mode === "multiple") {
    return mode;
  }
  return mode === false ? "none" : "single";
}

/**
 * Normalizes a document's plain text according to the user's typography rules:
 * - Unifies line endings to LF
 * - Trims leading and trailing blank lines of the entire document
 * - Strips leading/trailing whitespace (including legacy full-width spaces `\u3000`)
 *   from every non-empty paragraph so indentation is handled purely visually
 * - Applies paragraph blank-line mode:
 *   - `"none"`: joins all non-empty paragraphs with `\n`
 *   - `"single"`: joins all non-empty paragraphs with `\n\n`
 *   - `"multiple"`: preserves the exact number of existing blank lines between paragraphs
 *     (0, 1, 2, or more), normalizing whitespace-only separator lines to `""`
 */
export function formatDocumentContent(text: string, options: NovelFormatOptions): string {
  const normalized = text.replace(/\r\n?/g, "\n");
  const mode = normalizeBlankLineMode(options.paragraphBlankLine);
  const rawLines = normalized.split("\n");

  let start = 0;
  while (start < rawLines.length && rawLines[start].trim().length === 0) {
    start += 1;
  }
  let end = rawLines.length - 1;
  while (end >= start && rawLines[end].trim().length === 0) {
    end -= 1;
  }
  if (start > end) {
    return "";
  }

  const trimmedSlice = rawLines.slice(start, end + 1);

  if (mode === "multiple") {
    return trimmedSlice
      .map((line) => {
        const cleaned = line.trim();
        return cleaned.length === 0 ? "" : cleaned;
      })
      .join("\n");
  }

  const paragraphs = trimmedSlice
    .map((line) => line.trim())
    .filter((line) => line.length > 0);

  return paragraphs.join(mode === "single" ? "\n\n" : "\n");
}

/** Backward-compatible alias for `formatDocumentContent`. */
export const formatNovelContent = formatDocumentContent;

/**
 * Formats pasted plain text according to `paragraphBlankLine`.
 * Never injects leading full-width spaces because indentation is purely visual.
 */
export function formatPastedText(raw: string, options: NovelFormatOptions): string {
  const normalized = raw.replace(/\r\n?/g, "\n");
  const mode = normalizeBlankLineMode(options.paragraphBlankLine);
  if (mode !== "single") {
    return normalized;
  }

  const lines = normalized.split("\n");
  if (lines.length <= 1) {
    return normalized;
  }

  const paragraphs = lines
    .map((line) => line.trimEnd())
    .filter((line) => line.trim().length > 0);

  if (paragraphs.length === 0) {
    return normalized;
  }
  return paragraphs.join("\n\n");
}

/**
 * CodeMirror 6 paragraph formatting extension (shared across chapter, outline, note, and compact plot):
 * - When `paragraphBlankLine === "single"`:
 *   - On Enter (and mobile soft-keyboard single `\n` inputHandler): unconditionally inserts `\n\n`
 *     without modifying any existing text or spaces typed by the user.
 *   - On Backspace at the start of a line preceded by a blank paragraph separator: removes the separator smoothly.
 *   - On Paste: collapses multi-paragraph gaps into single blank lines.
 * - When `paragraphBlankLine` is `"none"` or `"multiple"`: uses standard single newline and raw paste.
 * - First-line indentation is purely visual (CSS `text-indent: 2em`), never modifying document text.
 */
export function createParagraphFormattingExtension(
  getRule: () => DocumentFormatRule,
): Extension {
  const paragraphKeymap = Prec.high(
    keymap.of([
      {
        key: "Enter",
        run(view) {
          const rule = getRule();
          if (rule.paragraphBlankLine !== "single" || view.composing) {
            return false;
          }
          const { from, to } = view.state.selection.main;
          view.dispatch({
            changes: { from, to, insert: "\n\n" },
            selection: { anchor: from + 2 },
            scrollIntoView: true,
          });
          return true;
        },
      },
      {
        key: "Backspace",
        run(view) {
          const rule = getRule();
          if (rule.paragraphBlankLine !== "single" || view.composing) {
            return false;
          }
          const { from, to } = view.state.selection.main;
          if (from !== to) return false;
          const line = view.state.doc.lineAt(from);

          if (from === line.from && line.number >= 3) {
            const prevLine = view.state.doc.line(line.number - 1);
            if (prevLine.text.trim().length === 0) {
              const prevPrevLine = view.state.doc.line(line.number - 2);
              view.dispatch({
                changes: { from: prevPrevLine.to, to: line.from, insert: "" },
                selection: { anchor: prevPrevLine.to },
                scrollIntoView: true,
              });
              return true;
            }
          }

          return false;
        },
      },
    ]),
  );

  // Intercept Android soft-keyboard direct `\n` insertion when Enter keydown is bypassed
  const newlineInputHandler = EditorView.inputHandler.of((view, from, to, text) => {
    const rule = getRule();
    if (rule.paragraphBlankLine !== "single" || view.composing) {
      return false;
    }
    if (text === "\n") {
      view.dispatch({
        changes: { from, to, insert: "\n\n" },
        selection: { anchor: from + 2 },
        scrollIntoView: true,
      });
      return true;
    }
    return false;
  });

  const domHandlers = EditorView.domEventHandlers({
    paste(event, view) {
      const rule = getRule();
      if (rule.paragraphBlankLine !== "single") return false;
      const raw = event.clipboardData?.getData("text/plain");
      if (!raw) return false;
      const formatted = formatPastedText(raw, rule);
      if (formatted === raw.replace(/\r\n?/g, "\n")) {
        return false;
      }
      const { from, to } = view.state.selection.main;
      event.preventDefault();
      view.dispatch({
        changes: { from, to, insert: formatted },
        selection: { anchor: from + formatted.length },
        scrollIntoView: true,
      });
      return true;
    },
  });

  return [paragraphKeymap, newlineInputHandler, domHandlers];
}
