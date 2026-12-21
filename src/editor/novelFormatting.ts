import { Prec, type Extension } from "@codemirror/state";
import { EditorView, keymap } from "@codemirror/view";

export const FULLWIDTH_INDENT = "\u3000\u3000";

export interface NovelFormatOptions {
  firstLineIndent: boolean;
  paragraphBlankLine: boolean;
}

/**
 * Normalizes a chapter's plain text according to the user's typography settings:
 * - Unifies line endings to LF
 * - Extracts all non-empty paragraphs (trims leading & trailing whitespace)
 * - Applies or strips two full-width spaces (`　　`) per `firstLineIndent`
 * - Joins paragraphs with `\n\n` when `paragraphBlankLine` is true, or `\n` when false
 * - Removes all trailing blank lines at the end of the document
 */
export function formatNovelContent(text: string, options: NovelFormatOptions): string {
  const normalized = text.replace(/\r\n?/g, "\n");
  const paragraphs = normalized
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line.length > 0)
    .map((line) => (options.firstLineIndent ? `${FULLWIDTH_INDENT}${line}` : line));

  const separator = options.paragraphBlankLine ? "\n\n" : "\n";
  return paragraphs.join(separator);
}

/**
 * Formats pasted plain text according to `firstLineIndent` and `paragraphBlankLine`.
 */
export function formatPastedText(
  raw: string,
  options: NovelFormatOptions,
  atEmptyLineStart: boolean,
): string {
  const normalized = raw.replace(/\r\n?/g, "\n");
  if (!options.firstLineIndent && !options.paragraphBlankLine) {
    return normalized;
  }

  const lines = normalized.split("\n");
  if (lines.length === 1) {
    const line = lines[0];
    if (!options.firstLineIndent || !atEmptyLineStart || !line.trim()) return line;
    if (line.startsWith(FULLWIDTH_INDENT)) return line;
    return `${FULLWIDTH_INDENT}${line.trimStart()}`;
  }

  if (options.paragraphBlankLine) {
    const paragraphs = lines
      .map((line, idx) => {
        const trimmedRight = line.trimEnd();
        if (!trimmedRight.trim()) return null;
        if (idx === 0 && !atEmptyLineStart) {
          return trimmedRight;
        }
        if (!options.firstLineIndent) {
          return trimmedRight.trimStart();
        }
        if (trimmedRight.startsWith(FULLWIDTH_INDENT)) {
          return trimmedRight;
        }
        return `${FULLWIDTH_INDENT}${trimmedRight.trimStart()}`;
      })
      .filter((p): p is string => p !== null);

    return paragraphs.join("\n\n");
  }

  return lines
    .map((line, idx) => {
      const trimmedRight = line.trimEnd();
      if (!trimmedRight.trim()) return "";
      if (idx === 0 && !atEmptyLineStart) {
        return trimmedRight;
      }
      if (!options.firstLineIndent) {
        return trimmedRight;
      }
      if (trimmedRight.startsWith(FULLWIDTH_INDENT)) {
        return trimmedRight;
      }
      return `${FULLWIDTH_INDENT}${trimmedRight.trimStart()}`;
    })
    .join("\n");
}

function seedEmptyChapterIndent(view: EditorView) {
  view.dispatch({
    changes: { from: 0, to: 0, insert: FULLWIDTH_INDENT },
    selection: { anchor: FULLWIDTH_INDENT.length, head: FULLWIDTH_INDENT.length },
  });
}

/**
 * CodeMirror 6 smart novel formatting extension:
 * - On Enter: inserts `\n\n` (when `paragraphBlankLine` is on) or `\n`, plus `　　` when `firstLineIndent` is on
 * - On Backspace right after leading `　　`: deletes both full-width spaces in one step
 * - On Backspace at the start of an empty line preceded by an auto blank line: removes the separator smoothly
 * - On Mousedown / Focus into an empty chapter: seeds `　　` and places a collapsed caret at offset 2 without selecting the spaces
 * - On Paste: formats multi-paragraph or empty-line-start pasted text automatically
 */
export function createSmartIndentExtension(getOptions: () => NovelFormatOptions): Extension {
  const indentKeymap = Prec.high(
    keymap.of([
      {
        key: "Enter",
        run(view) {
          const opts = getOptions();
          if ((!opts.firstLineIndent && !opts.paragraphBlankLine) || view.composing) {
            return false;
          }
          const { from, to } = view.state.selection.main;
          const line = view.state.doc.lineAt(from);
          const indent = opts.firstLineIndent ? FULLWIDTH_INDENT : "";
          const sep = opts.paragraphBlankLine ? "\n\n" : "\n";

          // If user hits Enter on a line that only contains auto-inserted indent,
          // clear trailing spaces on that line and step down cleanly without multiplying blank lines.
          if (from === to && opts.firstLineIndent && line.text === FULLWIDTH_INDENT && from === line.to) {
            const insert = `\n${indent}`;
            view.dispatch({
              changes: { from: line.from, to: line.to, insert },
              selection: { anchor: line.from + insert.length },
              scrollIntoView: true,
            });
            return true;
          }

          // If user hits Enter on a completely empty line, only insert a single newline (+ optional indent).
          if (from === to && line.text.trim().length === 0) {
            const insert = `\n${indent}`;
            view.dispatch({
              changes: { from, to, insert },
              selection: { anchor: from + insert.length },
              scrollIntoView: true,
            });
            return true;
          }

          const insert = `${sep}${indent}`;
          view.dispatch({
            changes: { from, to, insert },
            selection: { anchor: from + insert.length },
            scrollIntoView: true,
          });
          return true;
        },
      },
      {
        key: "Backspace",
        run(view) {
          const opts = getOptions();
          if ((!opts.firstLineIndent && !opts.paragraphBlankLine) || view.composing) {
            return false;
          }
          const { from, to } = view.state.selection.main;
          if (from !== to) return false;
          const line = view.state.doc.lineAt(from);

          // 1. Right after leading two full-width spaces -> remove both in one press
          if (
            opts.firstLineIndent &&
            from === line.from + FULLWIDTH_INDENT.length &&
            line.text.startsWith(FULLWIDTH_INDENT)
          ) {
            view.dispatch({
              changes: { from: line.from, to: from, insert: "" },
              selection: { anchor: line.from },
              scrollIntoView: true,
            });
            return true;
          }

          // 2. At start of a line whose previous line is a blank paragraph separator -> merge back in one press
          if (opts.paragraphBlankLine && from === line.from && line.number >= 3) {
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

  const domHandlers = EditorView.domEventHandlers({
    mousedown(event, view) {
      if (event.button !== 0) return false;
      const opts = getOptions();
      if (!opts.firstLineIndent || view.state.doc.length !== 0) return false;
      // Prevent native mouse selection from overriding the caret to 0..2 after focus seeds spaces.
      event.preventDefault();
      seedEmptyChapterIndent(view);
      view.focus();
      return true;
    },
    focus(_event, view) {
      const opts = getOptions();
      if (!opts.firstLineIndent) return false;
      if (view.state.doc.length === 0) {
        seedEmptyChapterIndent(view);
        // Guard against mobile WebView / delayed tap selection resetting caret to 0 or 0..2.
        requestAnimationFrame(() => {
          if (view.state.doc.toString() === FULLWIDTH_INDENT) {
            const sel = view.state.selection.main;
            if (sel.from !== FULLWIDTH_INDENT.length || sel.to !== FULLWIDTH_INDENT.length) {
              view.dispatch({
                selection: { anchor: FULLWIDTH_INDENT.length, head: FULLWIDTH_INDENT.length },
              });
            }
          }
        });
      }
      return false;
    },
    paste(event, view) {
      const opts = getOptions();
      if (!opts.firstLineIndent && !opts.paragraphBlankLine) return false;
      const raw = event.clipboardData?.getData("text/plain");
      if (!raw) return false;
      const { from, to } = view.state.selection.main;
      const line = view.state.doc.lineAt(from);
      const beforeCursor = line.text.slice(0, from - line.from);
      const atEmptyLineStart = beforeCursor.length === 0;
      const formatted = formatPastedText(raw, opts, atEmptyLineStart);
      if (formatted === raw.replace(/\r\n?/g, "\n")) {
        return false;
      }
      event.preventDefault();
      view.dispatch({
        changes: { from, to, insert: formatted },
        selection: { anchor: from + formatted.length },
        scrollIntoView: true,
      });
      return true;
    },
  });

  return [indentKeymap, domHandlers];
}
