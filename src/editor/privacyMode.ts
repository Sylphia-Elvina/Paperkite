import {
  EditorSelection,
  RangeSetBuilder,
  StateEffect,
  StateField,
  type Extension,
} from "@codemirror/state";
import {
  Decoration,
  EditorView,
  ViewPlugin,
  type DecorationSet,
  type ViewUpdate,
} from "@codemirror/view";

export type PrivacyFocusScope =
  | "visual-line"
  | "visual-line-prev"
  | "sentence"
  | "paragraph";

export interface PrivacyModeSettings {
  enabled: boolean;
  fadeEnabled: boolean;
  focusFadeIntensity: number;
  dimFadeIntensity: number;
  blurEnabled: boolean;
  blurIntensity: number;
  focusScope: PrivacyFocusScope;
}

export const DEFAULT_PRIVACY_SETTINGS: PrivacyModeSettings = {
  enabled: false,
  fadeEnabled: true,
  focusFadeIntensity: 35,
  dimFadeIntensity: 82,
  blurEnabled: false,
  blurIntensity: 55,
  focusScope: "visual-line",
};

export const VALID_PRIVACY_SCOPES = new Set<PrivacyFocusScope>([
  "visual-line",
  "visual-line-prev",
  "sentence",
  "paragraph",
]);

export function clampPrivacyFadeIntensity(value: unknown, fallback: number): number {
  const num = Number(value);
  if (!Number.isFinite(num)) return fallback;
  return Math.max(0, Math.min(100, Math.round(num)));
}

export function clampPrivacyBlurIntensity(value: unknown, fallback: number): number {
  const num = Number(value);
  if (!Number.isFinite(num)) return fallback;
  return Math.max(1, Math.min(100, Math.round(num)));
}

export function calcPrivacyFadeMix(intensity: number): number {
  const clamped = clampPrivacyFadeIntensity(intensity, 0);
  return Math.round((100 - clamped * 0.99) * 10) / 10;
}

export function migrateLegacyPrivacyFade(legacyFadeIntensity: unknown): {
  focusFadeIntensity: number;
  dimFadeIntensity: number;
} {
  const num = Number(legacyFadeIntensity);
  if (!Number.isFinite(num)) {
    return {
      focusFadeIntensity: DEFAULT_PRIVACY_SETTINGS.focusFadeIntensity,
      dimFadeIntensity: DEFAULT_PRIVACY_SETTINGS.dimFadeIntensity,
    };
  }
  const fadeT = Math.max(1, Math.min(100, Math.round(num))) / 100;
  const legacyDimMix = 34 - fadeT * 29;
  const legacyFocusMix = 78 - fadeT * 48;
  return {
    focusFadeIntensity: clampPrivacyFadeIntensity(
      (100 - legacyFocusMix) / 0.99,
      DEFAULT_PRIVACY_SETTINGS.focusFadeIntensity,
    ),
    dimFadeIntensity: clampPrivacyFadeIntensity(
      (100 - legacyDimMix) / 0.99,
      DEFAULT_PRIVACY_SETTINGS.dimFadeIntensity,
    ),
  };
}

export interface PrivacyEditorConfig {
  active: boolean;
  fadeEnabled: boolean;
  blurEnabled: boolean;
  focusScope: PrivacyFocusScope;
  /** When true, dim the entire editor when it does not hold DOM focus (e.g. inline chapter plot). */
  dimWhenUnfocused?: boolean;
  /** When true, force the entire editor into dim state regardless of cursor position. */
  forceDimAll?: boolean;
}

export const DEFAULT_PRIVACY_EDITOR_CONFIG: PrivacyEditorConfig = {
  active: false,
  fadeEnabled: true,
  blurEnabled: false,
  focusScope: "visual-line",
  dimWhenUnfocused: false,
  forceDimAll: false,
};

export const setPrivacyConfigEffect = StateEffect.define<PrivacyEditorConfig>();

const VIEWPORT_BUFFER_CHARS = 600;
const MAX_PREV_NON_EMPTY_LINE_LOOKBACK = 4;

const SENTENCE_END_RE = /[。！？!?;；…]/;
const TRAILING_CLOSER_RE = /[”’」』）》)"'\]】]/;

const dimLineDeco = Decoration.line({ class: "pk-privacy-dim-line" });
const focusLineDeco = Decoration.line({ class: "pk-privacy-focus-line" });
const dimInlineDeco = Decoration.mark({ class: "pk-privacy-dim-inline" });
const focusInlineDeco = Decoration.mark({ class: "pk-privacy-focus-inline" });

function configsEqual(a: PrivacyEditorConfig, b: PrivacyEditorConfig): boolean {
  return (
    a.active === b.active &&
    a.fadeEnabled === b.fadeEnabled &&
    a.blurEnabled === b.blurEnabled &&
    a.focusScope === b.focusScope &&
    Boolean(a.dimWhenUnfocused) === Boolean(b.dimWhenUnfocused) &&
    Boolean(a.forceDimAll) === Boolean(b.forceDimAll)
  );
}

/**
 * Splits a single paragraph line into sentence spans by Chinese/English sentence-ending
 * punctuation and returns the span covering `offsetInLine`.
 */
export function findSentenceBounds(
  lineText: string,
  offsetInLine: number,
): { from: number; to: number } {
  const len = lineText.length;
  if (len === 0) {
    return { from: 0, to: 0 };
  }

  const clamped = Math.max(0, Math.min(len, offsetInLine));
  const segments: Array<{ from: number; to: number }> = [];

  let segStart = 0;
  let i = 0;
  while (i < len) {
    if (SENTENCE_END_RE.test(lineText[i])) {
      let end = i + 1;
      while (end < len && SENTENCE_END_RE.test(lineText[end])) {
        end += 1;
      }
      while (end < len && TRAILING_CLOSER_RE.test(lineText[end])) {
        end += 1;
      }
      segments.push({ from: segStart, to: end });
      segStart = end;
      i = end;
      continue;
    }
    i += 1;
  }

  if (segStart < len) {
    segments.push({ from: segStart, to: len });
  }

  if (segments.length === 0) {
    return { from: 0, to: len };
  }

  for (const seg of segments) {
    if (clamped >= seg.from && clamped < seg.to) {
      return seg;
    }
  }

  return segments[segments.length - 1];
}

function findVisualLineBounds(
  view: EditorView,
  pos: number,
  assoc = 0,
): { from: number; to: number } {
  const doc = view.state.doc;
  const line = doc.lineAt(pos);
  if (line.length === 0) {
    return { from: line.from, to: line.to };
  }

  try {
    const cursor = EditorSelection.cursor(pos, assoc);
    const startCursor = view.moveToLineBoundary(cursor, false, true);
    const endCursor = view.moveToLineBoundary(cursor, true, true);
    const from = Math.max(line.from, Math.min(startCursor.head, endCursor.head));
    const to = Math.min(line.to, Math.max(startCursor.head, endCursor.head));
    if (from <= to) {
      return { from, to };
    }
  } catch {
    // Fallback to logical paragraph line when DOM layout is unavailable (e.g. headless tests)
  }

  return { from: line.from, to: line.to };
}

/**
 * Computes the document range that should remain clearly visible under privacy mode.
 * Non-empty selections are always unioned into the focus range so editing/copying stays readable.
 */
export function computePrivacyFocusRange(
  view: EditorView,
  scope: PrivacyFocusScope,
): { from: number; to: number } {
  const doc = view.state.doc;
  const sel = view.state.selection.main;
  const head = sel.head;
  const currLine = doc.lineAt(head);

  let from = currLine.from;
  let to = currLine.to;

  if (scope === "paragraph") {
    from = currLine.from;
    to = currLine.to;
  } else if (scope === "sentence") {
    const bounds = findSentenceBounds(currLine.text, head - currLine.from);
    from = currLine.from + bounds.from;
    to = currLine.from + bounds.to;
  } else if (scope === "visual-line") {
    const bounds = findVisualLineBounds(view, head, sel.assoc);
    from = bounds.from;
    to = bounds.to;
  } else if (scope === "visual-line-prev") {
    const currBounds = findVisualLineBounds(view, head, sel.assoc);
    from = currBounds.from;
    to = currBounds.to;

    if (currBounds.from > currLine.from) {
      const prevBounds = findVisualLineBounds(view, currBounds.from - 1, 1);
      from = Math.min(from, prevBounds.from);
    } else if (currLine.number > 1) {
      let targetLineNum = currLine.number - 1;
      let steps = 0;
      while (targetLineNum >= 1 && steps < MAX_PREV_NON_EMPTY_LINE_LOOKBACK) {
        const candidate = doc.line(targetLineNum);
        if (candidate.text.trim().length > 0) {
          const prevBounds = findVisualLineBounds(view, candidate.to, -1);
          from = prevBounds.from;
          break;
        }
        targetLineNum -= 1;
        steps += 1;
      }
    }
  }

  if (!sel.empty) {
    from = Math.min(from, sel.from);
    to = Math.max(to, sel.to);
  }

  return { from, to };
}

function isPrivacyEffectivelyEnabled(config: PrivacyEditorConfig): boolean {
  return config.active && (config.fadeEnabled || config.blurEnabled);
}

function buildPrivacyDecorations(view: EditorView, config: PrivacyEditorConfig): DecorationSet {
  if (!isPrivacyEffectivelyEnabled(config)) {
    return Decoration.none;
  }

  const doc = view.state.doc;
  const docLen = doc.length;
  const dimAll =
    Boolean(config.forceDimAll) || (Boolean(config.dimWhenUnfocused) && !view.hasFocus);
  const focusRange = dimAll ? null : computePrivacyFocusRange(view, config.focusScope);

  // Merge buffered visible ranges and walk covered logical lines in strict ascending order.
  if (view.visibleRanges.length === 0) {
    return Decoration.none;
  }
  const merged: Array<{ from: number; to: number }> = [];
  const rawRanges = view.visibleRanges;

  for (const r of rawRanges) {
    const from = Math.max(0, r.from - VIEWPORT_BUFFER_CHARS);
    const to = Math.min(docLen, r.to + VIEWPORT_BUFFER_CHARS);
    const prev = merged[merged.length - 1];
    if (prev && from <= prev.to) {
      prev.to = Math.max(prev.to, to);
    } else {
      merged.push({ from, to });
    }
  }

  const builder = new RangeSetBuilder<Decoration>();
  let lastLineNumber = 0;

  for (const range of merged) {
    const startLine = doc.lineAt(range.from).number;
    const endLine = doc.lineAt(range.to).number;

    for (let lineNum = Math.max(startLine, lastLineNumber + 1); lineNum <= endLine; lineNum += 1) {
      lastLineNumber = lineNum;
      const line = doc.line(lineNum);

      if (!focusRange || focusRange.to < line.from || focusRange.from > line.to) {
        builder.add(line.from, line.from, dimLineDeco);
        continue;
      }

      if (focusRange.from <= line.from && focusRange.to >= line.to) {
        builder.add(line.from, line.from, focusLineDeco);
        continue;
      }

      const segFrom = Math.max(line.from, focusRange.from);
      const segTo = Math.min(line.to, focusRange.to);

      if (line.from < segFrom) {
        builder.add(line.from, segFrom, dimInlineDeco);
      }
      if (segFrom < segTo) {
        builder.add(segFrom, segTo, focusInlineDeco);
      }
      if (segTo < line.to) {
        builder.add(segTo, line.to, dimInlineDeco);
      }
    }
  }

  return builder.finish();
}

export function createPrivacyModeExtension(
  initialConfig: PrivacyEditorConfig = DEFAULT_PRIVACY_EDITOR_CONFIG,
): Extension {
  const configField = StateField.define<PrivacyEditorConfig>({
    create: () => ({ ...DEFAULT_PRIVACY_EDITOR_CONFIG, ...initialConfig }),
    update(value, tr) {
      let next = value;
      for (const eff of tr.effects) {
        if (eff.is(setPrivacyConfigEffect)) {
          const merged = { ...DEFAULT_PRIVACY_EDITOR_CONFIG, ...eff.value };
          if (!configsEqual(next, merged)) {
            next = merged;
          }
        }
      }
      return next;
    },
  });

  const editorAttrs = EditorView.editorAttributes.of((view) => {
    const cfg = view.state.field(configField);
    if (!isPrivacyEffectivelyEnabled(cfg)) {
      return null;
    }
    const classes = ["pk-privacy-active"];
    if (cfg.fadeEnabled) classes.push("pk-privacy-fade");
    if (cfg.blurEnabled) classes.push("pk-privacy-blur");
    return { class: classes.join(" ") };
  });

  const privacyTheme = EditorView.baseTheme({
    "&.pk-privacy-active.pk-privacy-fade .cm-content": {
      caretColor: "var(--privacy-caret-color)",
    },
    "&.pk-privacy-active.pk-privacy-fade .cm-cursor, &.pk-privacy-active.pk-privacy-fade .cm-dropCursor":
      {
        borderLeftColor: "var(--privacy-caret-color)",
      },
    "&.pk-privacy-active .pk-cm-placeholder": {
      color: "var(--privacy-dim-color)",
      filter: "blur(var(--privacy-dim-blur))",
      opacity: "var(--privacy-dim-opacity)",
    },
    "&.pk-privacy-active .cm-selectionBackground, &.pk-privacy-active.cm-focused .cm-selectionBackground":
      {
        backgroundColor: "var(--privacy-selection-bg)",
      },
    "&.pk-privacy-active .pk-privacy-dim-line": {
      color: "var(--privacy-dim-color)",
      filter: "blur(var(--privacy-dim-blur))",
      opacity: "var(--privacy-dim-opacity)",
      transition: "color 140ms ease, filter 160ms ease, opacity 140ms ease",
    },
    "&.pk-privacy-active .pk-privacy-dim-inline": {
      color: "var(--privacy-dim-color)",
      filter: "blur(var(--privacy-dim-blur))",
      opacity: "var(--privacy-dim-opacity)",
      transition: "color 140ms ease, filter 160ms ease, opacity 140ms ease",
    },
    "&.pk-privacy-active .pk-privacy-focus-line, &.pk-privacy-active .pk-privacy-focus-inline": {
      color: "var(--privacy-focus-color)",
      filter: "none",
      opacity: "1",
      transition: "color 120ms ease, filter 140ms ease, opacity 120ms ease",
    },
  });

  const plugin = ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      private isComposing = false;
      private destroyed = false;
      private compEndRafId: number | null = null;
      private readonly dom: HTMLElement;

      constructor(private readonly view: EditorView) {
        this.dom = view.contentDOM;
        this.decorations = buildPrivacyDecorations(view, view.state.field(configField));
        this.dom.addEventListener("compositionstart", this.handleCompStart);
        this.dom.addEventListener("compositionend", this.handleCompEnd);
      }

      update(update: ViewUpdate) {
        const cfg = update.state.field(configField);
        const cfgChanged = update.startState.field(configField) !== cfg;

        if (!isPrivacyEffectivelyEnabled(cfg)) {
          if (cfgChanged) {
            this.decorations = Decoration.none;
          }
          return;
        }

        if (
          cfgChanged ||
          update.selectionSet ||
          update.viewportChanged ||
          update.geometryChanged ||
          update.focusChanged ||
          update.docChanged
        ) {
          if ((this.isComposing || update.view.composing) && !cfgChanged) {
            this.decorations = this.decorations.map(update.changes);
          } else {
            this.decorations = buildPrivacyDecorations(update.view, cfg);
          }
        }
      }

      destroy() {
        this.destroyed = true;
        if (this.compEndRafId !== null) {
          window.cancelAnimationFrame(this.compEndRafId);
          this.compEndRafId = null;
        }
        this.dom.removeEventListener("compositionstart", this.handleCompStart);
        this.dom.removeEventListener("compositionend", this.handleCompEnd);
      }

      private handleCompStart = () => {
        this.isComposing = true;
        if (this.compEndRafId !== null) {
          window.cancelAnimationFrame(this.compEndRafId);
          this.compEndRafId = null;
        }
      };

      private handleCompEnd = () => {
        this.isComposing = false;
        if (this.compEndRafId !== null) {
          window.cancelAnimationFrame(this.compEndRafId);
        }
        this.compEndRafId = window.requestAnimationFrame(() => {
          this.compEndRafId = null;
          if (this.destroyed || this.isComposing || this.view.composing) return;
          this.decorations = buildPrivacyDecorations(
            this.view,
            this.view.state.field(configField),
          );
          this.view.update([]);
        });
      };
    },
    {
      decorations: (v) => v.decorations,
    },
  );

  return [configField, editorAttrs, privacyTheme, plugin];
}
