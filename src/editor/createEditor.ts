import {
  defaultKeymap,
  history,
  historyKeymap,
  redo,
  redoDepth,
  undo,
  undoDepth,
} from "@codemirror/commands";
import { Compartment, EditorState, Transaction, type Extension } from "@codemirror/state";
import { EditorView, drawSelection, keymap } from "@codemirror/view";
import {
  createCleanPlaceholderExtension,
  setPlaceholderTextEffect,
} from "./cleanPlaceholder";
import {
  createEntityHighlightExtension,
  setEntityMatcherEffect,
  setPureModeEffect,
  type EntityCursorPayload,
  type EntityHoverPayload,
} from "./entityHighlight";
import { EntityMatcher } from "./entityMatcher";
import { defaultEditorExtensions, type EditorExtensionRegistry } from "./extensions";
import {
  createParagraphFormattingExtension,
  formatDocumentContent,
  normalizeBlankLineMode,
  type DocumentFormatRule,
  type NovelFormatOptions,
  type ParagraphBlankLineMode,
} from "./novelFormatting";
import { compactPlotLayoutTheme, novelLayoutTheme, outlineLayoutTheme } from "./novelLayout";
import {
  createPrivacyModeExtension,
  DEFAULT_PRIVACY_EDITOR_CONFIG,
  setPrivacyConfigEffect,
  type PrivacyEditorConfig,
} from "./privacyMode";
import { countNovelWords } from "@/utils/wordCount";

export { countNovelWords };

export type NovelEditorVariant = "novel" | "compact" | "outline" | "note";

export interface CreateNovelEditorOptions {
  parent: HTMLElement;
  initialDoc: string;
  placeholderText?: string;
  readonly?: boolean;
  pureMode?: boolean;
  privacyConfig?: PrivacyEditorConfig;
  firstLineIndent?: boolean;
  paragraphBlankLine?: ParagraphBlankLineMode | boolean;
  variant?: NovelEditorVariant;
  entityMatcher?: EntityMatcher;
  registry?: EditorExtensionRegistry;
  onChange?: (content: string) => void;
  onHistoryChange?: (state: { canUndo: boolean; canRedo: boolean }) => void;
  onEntityHover?: (payload: EntityHoverPayload | null) => void;
  onEntityCursorHit?: (payload: EntityCursorPayload | null) => void;
}

export interface NovelEditorHandle {
  view: EditorView;
  getContent: () => string;
  setContent: (next: string, opts?: { addToHistory?: boolean }) => void;
  resetDocument: (next: string) => void;
  setPlaceholderText: (text: string) => void;
  setReadonly: (readonly: boolean) => void;
  setPureMode: (pure: boolean) => void;
  setPrivacyConfig: (config: PrivacyEditorConfig) => void;
  setFirstLineIndent: (enabled: boolean) => void;
  setParagraphBlankLine: (mode: ParagraphBlankLineMode | boolean) => void;
  setFormatRule: (rule: DocumentFormatRule) => void;
  formatContent: (options: NovelFormatOptions) => boolean;
  setEntityMatcher: (matcher: EntityMatcher) => void;
  insertText: (snippet: string, cursorOffsetFromEnd?: number) => void;
  flushPendingChange: () => void;
  undo: () => boolean;
  redo: () => boolean;
  canUndo: () => boolean;
  canRedo: () => boolean;
  focus: () => void;
  destroy: () => void;
}

const LAZY_ONCHANGE_LENGTH_THRESHOLD = 16_000;
const LAZY_ONCHANGE_DELAY_MS = 80;
const LAZY_ONCHANGE_MAX_WAIT_MS = 250;
const NON_WS_CHAR_RE = /\S/;

function countNonWhitespaceBefore(text: string, endExclusive: number): number {
  let count = 0;
  const limit = Math.max(0, Math.min(text.length, endExclusive));
  for (let i = 0; i < limit; i += 1) {
    if (NON_WS_CHAR_RE.test(text[i])) count += 1;
  }
  return count;
}

interface ParagraphCursorAnchor {
  paragraphIndex: number;
  nonWsBeforeCursor: number;
}

function captureParagraphCursorAnchor(text: string, cursorOffset: number): ParagraphCursorAnchor | null {
  if (text.length === 0) return null;
  const clampedCursor = Math.max(0, Math.min(text.length, cursorOffset));
  const lines = text.split("\n");
  let pos = 0;
  let nonEmptyIdx = -1;
  let lastNonEmptyIdx = -1;

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    const lineStart = pos;
    const lineEnd = pos + line.length;
    const isNonEmpty = line.trim().length > 0;
    if (isNonEmpty) {
      nonEmptyIdx += 1;
      lastNonEmptyIdx = nonEmptyIdx;
    }

    const isLastLine = i === lines.length - 1;
    if (clampedCursor <= lineEnd || isLastLine) {
      if (isNonEmpty) {
        return {
          paragraphIndex: nonEmptyIdx,
          nonWsBeforeCursor: countNonWhitespaceBefore(line, clampedCursor - lineStart),
        };
      }
      if (lastNonEmptyIdx >= 0) {
        return {
          paragraphIndex: lastNonEmptyIdx,
          nonWsBeforeCursor: Number.POSITIVE_INFINITY,
        };
      }
      return {
        paragraphIndex: 0,
        nonWsBeforeCursor: 0,
      };
    }

    pos = lineEnd + 1;
  }

  return null;
}

function restoreParagraphCursorAnchor(
  formatted: string,
  saved: ParagraphCursorAnchor | null,
): number {
  if (!saved || formatted.length === 0) return formatted.length;
  const lines = formatted.split("\n");
  let pos = 0;
  let nonEmptyIdx = -1;
  let lastNonEmptyEnd = formatted.length;

  for (let i = 0; i < lines.length; i += 1) {
    const line = lines[i];
    const lineStart = pos;
    const lineEnd = pos + line.length;
    if (line.trim().length > 0) {
      nonEmptyIdx += 1;
      lastNonEmptyEnd = lineEnd;
      if (nonEmptyIdx === saved.paragraphIndex) {
        if (saved.nonWsBeforeCursor <= 0) return lineStart;
        if (!Number.isFinite(saved.nonWsBeforeCursor)) return lineEnd;
        let seen = 0;
        for (let j = 0; j < line.length; j += 1) {
          if (NON_WS_CHAR_RE.test(line[j])) {
            seen += 1;
            if (seen === saved.nonWsBeforeCursor) {
              return lineStart + j + 1;
            }
          }
        }
        return lineEnd;
      }
    }
    pos = lineEnd + 1;
  }

  return Math.max(0, Math.min(formatted.length, lastNonEmptyEnd));
}

function buildVisualIndentExtension(enabled: boolean): Extension {
  return enabled ? EditorView.editorAttributes.of({ class: "pk-visual-indent" }) : [];
}

function buildReadonlyExtensions(readonly: boolean): Extension {
  return [EditorState.readOnly.of(readonly), EditorView.editable.of(!readonly)];
}

export function createNovelEditor(options: CreateNovelEditorOptions): NovelEditorHandle {
  const registry = options.registry ?? defaultEditorExtensions;
  const pluginCompartment = new Compartment();
  const visualIndentCompartment = new Compartment();
  const readonlyCompartment = new Compartment();
  let currentPlaceholder = options.placeholderText ?? "在这里开始书写你的故事……";
  let currentReadonly = options.readonly ?? false;
  let currentPureMode = options.pureMode ?? false;
  let currentPrivacyConfig: PrivacyEditorConfig = {
    ...(options.privacyConfig ?? DEFAULT_PRIVACY_EDITOR_CONFIG),
  };
  let currentRule: DocumentFormatRule = {
    firstLineIndent: Boolean(options.firstLineIndent),
    paragraphBlankLine: normalizeBlankLineMode(options.paragraphBlankLine ?? "none"),
  };
  let currentMatcher = options.entityMatcher ?? new EntityMatcher([]);
  let isExternalUpdate = false;

  let lastCanUndo = false;
  let lastCanRedo = false;
  let pendingChangeTimer: ReturnType<typeof setTimeout> | null = null;
  let pendingChangeMaxTimer: ReturnType<typeof setTimeout> | null = null;
  let hasPendingChange = false;
  let destroyed = false;

  function clearPendingChange() {
    if (pendingChangeTimer !== null) {
      globalThis.clearTimeout(pendingChangeTimer);
      pendingChangeTimer = null;
    }
    if (pendingChangeMaxTimer !== null) {
      globalThis.clearTimeout(pendingChangeMaxTimer);
      pendingChangeMaxTimer = null;
    }
    hasPendingChange = false;
  }

  function flushPendingChange() {
    if (!hasPendingChange) return;
    if (pendingChangeTimer !== null) {
      globalThis.clearTimeout(pendingChangeTimer);
      pendingChangeTimer = null;
    }
    if (pendingChangeMaxTimer !== null) {
      globalThis.clearTimeout(pendingChangeMaxTimer);
      pendingChangeMaxTimer = null;
    }
    hasPendingChange = false;
    if (!destroyed && options.onChange) {
      options.onChange(view.state.doc.toString());
    }
  }

  const updateListener = EditorView.updateListener.of((update) => {
    if (update.docChanged && !isExternalUpdate && options.onChange) {
      if (update.state.doc.length <= LAZY_ONCHANGE_LENGTH_THRESHOLD) {
        clearPendingChange();
        options.onChange(update.state.doc.toString());
      } else {
        hasPendingChange = true;
        if (pendingChangeTimer !== null) {
          globalThis.clearTimeout(pendingChangeTimer);
        }
        pendingChangeTimer = globalThis.setTimeout(() => {
          flushPendingChange();
        }, LAZY_ONCHANGE_DELAY_MS);
        if (pendingChangeMaxTimer === null) {
          pendingChangeMaxTimer = globalThis.setTimeout(() => {
            flushPendingChange();
          }, LAZY_ONCHANGE_MAX_WAIT_MS);
        }
      }
    }
    if (options.onHistoryChange) {
      const nextUndo = undoDepth(update.state) > 0;
      const nextRedo = redoDepth(update.state) > 0;
      if (nextUndo !== lastCanUndo || nextRedo !== lastCanRedo) {
        lastCanUndo = nextUndo;
        lastCanRedo = nextRedo;
        options.onHistoryChange({ canUndo: nextUndo, canRedo: nextRedo });
      }
    }
  });

  const layoutTheme =
    options.variant === "compact"
      ? compactPlotLayoutTheme
      : options.variant === "outline" || options.variant === "note"
        ? outlineLayoutTheme
        : novelLayoutTheme;
  const disableEntityHighlight = options.variant === "note";

  function buildExtensions(): Extension[] {
    return [
      history(),
      drawSelection(),
      EditorView.lineWrapping,
      keymap.of([...defaultKeymap, ...historyKeymap]),
      createParagraphFormattingExtension(() => currentRule),
      visualIndentCompartment.of(buildVisualIndentExtension(currentRule.firstLineIndent)),
      readonlyCompartment.of(buildReadonlyExtensions(currentReadonly)),
      layoutTheme,
      createCleanPlaceholderExtension(currentPlaceholder),
      createEntityHighlightExtension(
        currentMatcher,
        disableEntityHighlight ? true : currentPureMode,
        disableEntityHighlight
          ? {}
          : {
              onHover: options.onEntityHover,
              onCursorHit: options.onEntityCursorHit,
            },
      ),
      createPrivacyModeExtension(currentPrivacyConfig),
      updateListener,
      pluginCompartment.of(
        registry.resolve({ pureMode: disableEntityHighlight ? true : currentPureMode }),
      ),
    ];
  }

  const state = EditorState.create({
    doc: options.initialDoc,
    extensions: buildExtensions(),
  });

  const view = new EditorView({
    state,
    parent: options.parent,
  });

  const handleFlushEvent = () => {
    flushPendingChange();
  };
  const handleVisibilityChange = () => {
    if (typeof document !== "undefined" && document.visibilityState === "hidden") {
      flushPendingChange();
    }
  };
  view.contentDOM.addEventListener("compositionend", handleFlushEvent);
  view.contentDOM.addEventListener("blur", handleFlushEvent);
  if (typeof document !== "undefined") {
    document.addEventListener("visibilitychange", handleVisibilityChange);
  }
  if (typeof window !== "undefined") {
    window.addEventListener("pagehide", handleFlushEvent);
  }

  function applyVisualIndent(enabled: boolean) {
    view.dispatch({
      effects: visualIndentCompartment.reconfigure(buildVisualIndentExtension(enabled)),
    });
  }

  return {
    view,
    getContent: () => view.state.doc.toString(),
    setContent: (next: string, setOpts?: { addToHistory?: boolean }) => {
      const current = view.state.doc.toString();
      if (current === next) return;
      clearPendingChange();
      isExternalUpdate = true;
      try {
        view.dispatch({
          changes: { from: 0, to: current.length, insert: next },
          annotations: setOpts?.addToHistory ? [] : [Transaction.addToHistory.of(false)],
        });
      } finally {
        isExternalUpdate = false;
      }
    },
    resetDocument: (next: string) => {
      clearPendingChange();
      isExternalUpdate = true;
      try {
        const nextState = EditorState.create({
          doc: next,
          extensions: buildExtensions(),
        });
        view.setState(nextState);
      } finally {
        isExternalUpdate = false;
      }
      lastCanUndo = false;
      lastCanRedo = false;
      options.onHistoryChange?.({ canUndo: false, canRedo: false });
    },
    setPlaceholderText: (text: string) => {
      currentPlaceholder = text;
      view.dispatch({
        effects: setPlaceholderTextEffect.of(text),
      });
    },
    setReadonly: (readonly: boolean) => {
      if (readonly === currentReadonly) return;
      if (readonly) {
        flushPendingChange();
      }
      currentReadonly = readonly;
      view.dispatch({
        effects: readonlyCompartment.reconfigure(buildReadonlyExtensions(readonly)),
      });
    },
    setPureMode: (pure: boolean) => {
      if (disableEntityHighlight || pure === currentPureMode) return;
      currentPureMode = pure;
      view.dispatch({
        effects: [
          setPureModeEffect.of(pure),
          pluginCompartment.reconfigure(registry.resolve({ pureMode: pure })),
        ],
      });
    },
    setPrivacyConfig: (config: PrivacyEditorConfig) => {
      currentPrivacyConfig = { ...config };
      view.dispatch({
        effects: setPrivacyConfigEffect.of(config),
      });
    },
    setFirstLineIndent: (enabled: boolean) => {
      if (currentRule.firstLineIndent === enabled) return;
      currentRule = { ...currentRule, firstLineIndent: enabled };
      applyVisualIndent(enabled);
    },
    setParagraphBlankLine: (mode: ParagraphBlankLineMode | boolean) => {
      const normalized = normalizeBlankLineMode(mode);
      if (currentRule.paragraphBlankLine === normalized) return;
      currentRule = { ...currentRule, paragraphBlankLine: normalized };
    },
    setFormatRule: (rule: DocumentFormatRule) => {
      const nextIndent = Boolean(rule.firstLineIndent);
      const nextMode = normalizeBlankLineMode(rule.paragraphBlankLine);
      const indentChanged = currentRule.firstLineIndent !== nextIndent;
      currentRule = { firstLineIndent: nextIndent, paragraphBlankLine: nextMode };
      if (indentChanged) {
        applyVisualIndent(nextIndent);
      }
    },
    formatContent: (formatOpts: NovelFormatOptions) => {
      if (currentReadonly) return false;
      const current = view.state.doc.toString();
      const formatted = formatDocumentContent(current, formatOpts);
      if (formatted === current) return false;
      const savedAnchor = captureParagraphCursorAnchor(current, view.state.selection.main.head);
      const nextAnchor = restoreParagraphCursorAnchor(formatted, savedAnchor);
      view.dispatch({
        changes: { from: 0, to: current.length, insert: formatted },
        selection: { anchor: nextAnchor },
        scrollIntoView: true,
      });
      flushPendingChange();
      view.focus();
      return true;
    },
    setEntityMatcher: (matcher: EntityMatcher) => {
      currentMatcher = matcher;
      view.dispatch({
        effects: setEntityMatcherEffect.of(matcher),
      });
    },
    insertText: (snippet: string, cursorOffsetFromEnd = 0) => {
      if (currentReadonly || view.composing) return;
      const docLen = view.state.doc.length;
      const rawSelection = view.state.selection.main;
      const from = Math.max(0, Math.min(docLen, rawSelection.from));
      const to = Math.max(from, Math.min(docLen, rawSelection.to));
      const newDocLen = docLen - (to - from) + snippet.length;
      const anchor = Math.max(0, Math.min(newDocLen, from + snippet.length - cursorOffsetFromEnd));
      view.dispatch({
        changes: { from, to, insert: snippet },
        selection: { anchor },
        scrollIntoView: true,
      });
      view.focus();
    },
    flushPendingChange,
    undo: () => {
      if (currentReadonly) return false;
      const ok = undo(view);
      view.focus();
      return ok;
    },
    redo: () => {
      if (currentReadonly) return false;
      const ok = redo(view);
      view.focus();
      return ok;
    },
    canUndo: () => undoDepth(view.state) > 0,
    canRedo: () => redoDepth(view.state) > 0,
    focus: () => view.focus(),
    destroy: () => {
      flushPendingChange();
      destroyed = true;
      clearPendingChange();
      view.contentDOM.removeEventListener("compositionend", handleFlushEvent);
      view.contentDOM.removeEventListener("blur", handleFlushEvent);
      if (typeof document !== "undefined") {
        document.removeEventListener("visibilitychange", handleVisibilityChange);
      }
      if (typeof window !== "undefined") {
        window.removeEventListener("pagehide", handleFlushEvent);
      }
      view.destroy();
    },
  };
}
