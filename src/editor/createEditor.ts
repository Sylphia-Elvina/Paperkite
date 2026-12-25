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
  setContent: (next: string) => void;
  setPlaceholderText: (text: string) => void;
  setPureMode: (pure: boolean) => void;
  setPrivacyConfig: (config: PrivacyEditorConfig) => void;
  setFirstLineIndent: (enabled: boolean) => void;
  setParagraphBlankLine: (mode: ParagraphBlankLineMode | boolean) => void;
  setFormatRule: (rule: DocumentFormatRule) => void;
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

function buildVisualIndentExtension(enabled: boolean): Extension {
  return enabled ? EditorView.editorAttributes.of({ class: "pk-visual-indent" }) : [];
}

export function createNovelEditor(options: CreateNovelEditorOptions): NovelEditorHandle {
  const registry = options.registry ?? defaultEditorExtensions;
  const pluginCompartment = new Compartment();
  const visualIndentCompartment = new Compartment();
  let currentPureMode = options.pureMode ?? false;
  let currentRule: DocumentFormatRule = {
    firstLineIndent: Boolean(options.firstLineIndent),
    paragraphBlankLine: normalizeBlankLineMode(options.paragraphBlankLine ?? "none"),
  };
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
    createParagraphFormattingExtension(() => currentRule),
    visualIndentCompartment.of(buildVisualIndentExtension(currentRule.firstLineIndent)),
    layoutTheme,
    createCleanPlaceholderExtension(options.placeholderText ?? "在这里开始书写你的故事……"),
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

  function applyVisualIndent(enabled: boolean) {
    view.dispatch({
      effects: visualIndentCompartment.reconfigure(buildVisualIndentExtension(enabled)),
    });
  }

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
    setPlaceholderText: (text: string) => {
      view.dispatch({
        effects: setPlaceholderTextEffect.of(text),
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
      const current = view.state.doc.toString();
      const formatted = formatDocumentContent(current, formatOpts);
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
        scrollIntoView: true,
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
