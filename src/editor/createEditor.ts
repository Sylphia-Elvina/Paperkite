import {
  defaultKeymap,
  history,
  historyKeymap,
  redo,
  redoDepth,
  undo,
  undoDepth,
} from "@codemirror/commands";
import { Compartment, EditorState, type Extension } from "@codemirror/state";
import { EditorView, drawSelection, keymap, placeholder } from "@codemirror/view";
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
  createSmartIndentExtension,
  formatNovelContent,
  type NovelFormatOptions,
} from "./novelFormatting";
import { compactPlotLayoutTheme, novelLayoutTheme, outlineLayoutTheme } from "./novelLayout";
import {
  createPrivacyModeExtension,
  DEFAULT_PRIVACY_EDITOR_CONFIG,
  setPrivacyConfigEffect,
  type PrivacyEditorConfig,
} from "./privacyMode";

export type NovelEditorVariant = "novel" | "compact" | "outline" | "note";

export interface CreateNovelEditorOptions {
  parent: HTMLElement;
  initialDoc: string;
  placeholderText?: string;
  pureMode?: boolean;
  privacyConfig?: PrivacyEditorConfig;
  firstLineIndent?: boolean;
  paragraphBlankLine?: boolean;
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
  setContent: (next: string) => void;
  setPureMode: (pure: boolean) => void;
  setPrivacyConfig: (config: PrivacyEditorConfig) => void;
  setFirstLineIndent: (enabled: boolean) => void;
  setParagraphBlankLine: (enabled: boolean) => void;
  formatContent: (options: NovelFormatOptions) => boolean;
  setEntityMatcher: (matcher: EntityMatcher) => void;
  insertText: (snippet: string, cursorOffsetFromEnd?: number) => void;
  undo: () => boolean;
  redo: () => boolean;
  canUndo: () => boolean;
  canRedo: () => boolean;
  focus: () => void;
  destroy: () => void;
}

/**
 * Counts visible non-whitespace characters for Chinese novel writing conventions.
 */
export function countNovelWords(text: string): number {
  let count = 0;
  for (const ch of text) {
    if (!/\s/.test(ch)) {
      count += 1;
    }
  }
  return count;
}

export function createNovelEditor(options: CreateNovelEditorOptions): NovelEditorHandle {
  const registry = options.registry ?? defaultEditorExtensions;
  const pluginCompartment = new Compartment();
  let currentPureMode = options.pureMode ?? false;
  let currentFirstLineIndent =
    (options.variant ?? "novel") === "novel" ? Boolean(options.firstLineIndent) : false;
  let currentParagraphBlankLine =
    (options.variant ?? "novel") === "novel" ? Boolean(options.paragraphBlankLine) : false;
  const initialMatcher = options.entityMatcher ?? new EntityMatcher([]);
  let isExternalUpdate = false;

  let lastCanUndo = false;
  let lastCanRedo = false;

  const updateListener = EditorView.updateListener.of((update) => {
    if (update.docChanged && !isExternalUpdate && options.onChange) {
      options.onChange(update.state.doc.toString());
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

  const extensions: Extension[] = [
    history(),
    drawSelection(),
    EditorView.lineWrapping,
    keymap.of([...defaultKeymap, ...historyKeymap]),
    ...((options.variant ?? "novel") === "novel"
      ? [
          createSmartIndentExtension(() => ({
            firstLineIndent: currentFirstLineIndent,
            paragraphBlankLine: currentParagraphBlankLine,
          })),
        ]
      : []),
    layoutTheme,
    placeholder(options.placeholderText ?? "在这里开始书写你的故事……"),
    createEntityHighlightExtension(
      initialMatcher,
      disableEntityHighlight ? true : currentPureMode,
      disableEntityHighlight
        ? {}
        : {
            onHover: options.onEntityHover,
            onCursorHit: options.onEntityCursorHit,
          },
    ),
    createPrivacyModeExtension(options.privacyConfig ?? DEFAULT_PRIVACY_EDITOR_CONFIG),
    updateListener,
    pluginCompartment.of(
      registry.resolve({ pureMode: disableEntityHighlight ? true : currentPureMode }),
    ),
  ];

  const state = EditorState.create({
    doc: options.initialDoc,
    extensions,
  });

  const view = new EditorView({
    state,
    parent: options.parent,
  });

  return {
    view,
    getContent: () => view.state.doc.toString(),
    setContent: (next: string) => {
      const current = view.state.doc.toString();
      if (current === next) return;
      isExternalUpdate = true;
      view.dispatch({
        changes: { from: 0, to: current.length, insert: next },
      });
      isExternalUpdate = false;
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
      view.dispatch({
        effects: setPrivacyConfigEffect.of(config),
      });
    },
    setFirstLineIndent: (enabled: boolean) => {
      if ((options.variant ?? "novel") !== "novel") return;
      currentFirstLineIndent = enabled;
    },
    setParagraphBlankLine: (enabled: boolean) => {
      if ((options.variant ?? "novel") !== "novel") return;
      currentParagraphBlankLine = enabled;
    },
    formatContent: (formatOpts: NovelFormatOptions) => {
      const current = view.state.doc.toString();
      const formatted = formatNovelContent(current, formatOpts);
      if (formatted === current) return false;
      view.dispatch({
        changes: { from: 0, to: current.length, insert: formatted },
        selection: { anchor: formatted.length },
      });
      view.focus();
      return true;
    },
    setEntityMatcher: (matcher: EntityMatcher) => {
      view.dispatch({
        effects: setEntityMatcherEffect.of(matcher),
      });
    },
    insertText: (snippet: string, cursorOffsetFromEnd = 0) => {
      const { from, to } = view.state.selection.main;
      const anchor = from + snippet.length - cursorOffsetFromEnd;
      view.dispatch({
        changes: { from, to, insert: snippet },
        selection: { anchor },
      });
      view.focus();
    },
    undo: () => {
      const ok = undo(view);
      view.focus();
      return ok;
    },
    redo: () => {
      const ok = redo(view);
      view.focus();
      return ok;
    },
    canUndo: () => undoDepth(view.state) > 0,
    canRedo: () => redoDepth(view.state) > 0,
    focus: () => view.focus(),
    destroy: () => view.destroy(),
  };
}
