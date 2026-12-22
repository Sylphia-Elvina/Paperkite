import { EditorView } from "@codemirror/view";
import type { Extension } from "@codemirror/state";

/**
 * Pure-text novel typography theme driven by CSS variables so user changes
 * apply immediately without rebuilding the editor state.
 */
export const novelLayoutTheme: Extension = EditorView.theme({
  "&": {
    flex: "1 0 auto",
    minHeight: "0",
    height: "auto",
    width: "100%",
    backgroundColor: "transparent",
    color: "var(--text-primary)",
    fontFamily: "var(--editor-font-family)",
    fontSize: "var(--editor-font-size)",
  },
  "&.cm-focused": {
    outline: "none",
  },
  ".cm-scroller": {
    overflow: "visible",
    cursor: "text",
    fontFamily: "var(--editor-font-family)",
    lineHeight: "var(--editor-line-height)",
    padding: "22px 24px 120px",
  },
  ".cm-content": {
    width: "100%",
    maxWidth: "min(100%, var(--editor-max-width))",
    minHeight: "48vh",
    margin: "0 auto",
    padding: "0 0 80px",
    caretColor: "var(--accent)",
  },
  ".cm-line": {
    padding: "0",
    marginBottom: "var(--editor-paragraph-spacing)",
    textIndent: "0",
    wordBreak: "break-word",
  },
  ".cm-selectionBackground, &.cm-focused .cm-selectionBackground": {
    backgroundColor: "var(--accent-soft)",
  },
  ".cm-cursor, .cm-dropCursor": {
    borderLeftColor: "var(--accent)",
    borderLeftWidth: "2px",
  },
  ".cm-placeholder": {
    color: "var(--text-muted)",
    textIndent: "0",
  },
});

/**
 * Compact plain-text theme for the collapsible "Chapter Plot" card directly under the chapter title.
 * Shares entity highlighting & hover card hooks without novel first-line indents or large margins.
 */
export const compactPlotLayoutTheme: Extension = EditorView.theme({
  "&": {
    width: "100%",
    backgroundColor: "transparent",
    color: "var(--text-secondary)",
    fontFamily: "var(--font-sans)",
    fontSize: "13.5px",
  },
  "&.cm-focused": {
    outline: "none",
  },
  ".cm-scroller": {
    overflow: "auto",
    cursor: "text",
    fontFamily: "var(--font-sans)",
    lineHeight: "1.65",
    minHeight: "68px",
    maxHeight: "200px",
    padding: "4px 2px 8px",
  },
  ".cm-content": {
    width: "100%",
    minHeight: "60px",
    padding: "0",
    caretColor: "var(--accent)",
  },
  ".cm-line": {
    padding: "0",
    marginBottom: "3px",
    textIndent: "0",
    wordBreak: "break-word",
  },
  ".cm-selectionBackground, &.cm-focused .cm-selectionBackground": {
    backgroundColor: "var(--accent-soft)",
  },
  ".cm-cursor, .cm-dropCursor": {
    borderLeftColor: "var(--accent)",
    borderLeftWidth: "2px",
  },
  ".cm-placeholder": {
    color: "var(--text-muted)",
    textIndent: "0",
  },
});

/**
 * Clean full-height theme for standalone Book/Volume/Chapter outline editors
 * with entity highlighting and hover cards enabled.
 */
export const outlineLayoutTheme: Extension = EditorView.theme({
  "&": {
    flex: "1",
    minHeight: "0",
    height: "100%",
    backgroundColor: "transparent",
    color: "var(--text-primary)",
    fontFamily: "var(--editor-font-family)",
    fontSize: "var(--editor-font-size)",
  },
  "&.cm-focused": {
    outline: "none",
  },
  ".cm-scroller": {
    overflow: "auto",
    cursor: "text",
    fontFamily: "var(--editor-font-family)",
    lineHeight: "var(--editor-line-height)",
    padding: "6px 0 60px",
  },
  ".cm-content": {
    width: "100%",
    minHeight: "100%",
    padding: "0",
    caretColor: "var(--accent)",
  },
  ".cm-line": {
    padding: "0",
    marginBottom: "var(--editor-paragraph-spacing)",
    textIndent: "0",
    wordBreak: "break-word",
  },
  ".cm-selectionBackground, &.cm-focused .cm-selectionBackground": {
    backgroundColor: "var(--accent-soft)",
  },
  ".cm-cursor, .cm-dropCursor": {
    borderLeftColor: "var(--accent)",
    borderLeftWidth: "2px",
  },
  ".cm-placeholder": {
    color: "var(--text-muted)",
    textIndent: "0",
  },
});
