import { ChangeSet, EditorSelection, EditorState } from "@codemirror/state";
import type { EditorView, ViewUpdate } from "@codemirror/view";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { createEntityHighlightExtension } from "./entityHighlight";
import { EntityMatcher } from "./entityMatcher";
import {
  computePrivacyFocusRange,
  createPrivacyModeExtension,
  findSentenceBounds,
} from "./privacyMode";

function createMockView(
  docText: string,
  selection: { anchor: number; head?: number },
  wrapWidth = 10,
): EditorView {
  const state = EditorState.create({
    doc: docText,
    selection: EditorSelection.single(selection.anchor, selection.head ?? selection.anchor),
  });

  // Deterministic fake visual line wrapping (wrapWidth chars per visual line inside each paragraph)
  const moveToLineBoundary = (
    start: ReturnType<typeof EditorSelection.cursor>,
    forward: boolean,
    includeWrap?: boolean,
  ) => {
    const line = state.doc.lineAt(start.head);
    if (!includeWrap || wrapWidth <= 0) {
      return EditorSelection.cursor(forward ? line.to : line.from);
    }
    const rel = start.head - line.from;
    const maxChunk = Math.max(0, Math.floor((Math.max(line.length, 1) - 1) / wrapWidth));
    let chunk = Math.min(maxChunk, Math.floor(rel / wrapWidth));
    if (rel > 0 && rel % wrapWidth === 0 && start.assoc < 0) {
      chunk = Math.max(0, chunk - 1);
    }
    const chunkStart = line.from + chunk * wrapWidth;
    const chunkEnd = Math.min(line.to, chunkStart + wrapWidth);
    return EditorSelection.cursor(forward ? chunkEnd : chunkStart);
  };

  return {
    state,
    moveToLineBoundary,
  } as unknown as EditorView;
}

describe("findSentenceBounds", () => {
  it("handles empty lines and lines without sentence punctuation", () => {
    expect(findSentenceBounds("", 0)).toEqual({ from: 0, to: 0 });
    expect(findSentenceBounds("测试正文段落内容", 3)).toEqual({ from: 0, to: 8 });
  });

  it("splits Chinese sentences including trailing quotes and stacked punctuation", () => {
    const line = "“第一句话！”第二句话……第三句。";
    expect(findSentenceBounds(line, 2)).toEqual({ from: 0, to: 7 });
    expect(findSentenceBounds(line, 7)).toEqual({ from: 7, to: 13 });
    expect(findSentenceBounds(line, 13)).toEqual({ from: 13, to: 17 });
    expect(findSentenceBounds(line, line.length)).toEqual({ from: 13, to: 17 });
  });

  it("handles English punctuation and mixed clauses", () => {
    const line = "Hello world! Next sentence? End.";
    expect(findSentenceBounds(line, 5)).toEqual({ from: 0, to: 12 });
    expect(findSentenceBounds(line, 14)).toEqual({ from: 12, to: 27 });
    expect(findSentenceBounds(line, 28)).toEqual({ from: 27, to: 32 });
  });
});

describe("computePrivacyFocusRange", () => {
  it("computes paragraph scope across the active logical line", () => {
    const doc = "第一段文字内容。\n\n第二段第一句。第二段第二句。";
    const view = createMockView(doc, { anchor: 14 });
    const range = computePrivacyFocusRange(view, "paragraph");
    expect(doc.slice(range.from, range.to)).toBe("第二段第一句。第二段第二句。");
  });

  it("computes sentence scope inside a multi-sentence paragraph", () => {
    const doc = "第一句内容。第二句内容！第三句内容。";
    const view = createMockView(doc, { anchor: 8 });
    const range = computePrivacyFocusRange(view, "sentence");
    expect(doc.slice(range.from, range.to)).toBe("第二句内容！");
  });

  it("computes single visual wrapped line scope", () => {
    const doc = "一二三四五六七八九十甲乙丙丁戊己庚辛壬癸";
    const view = createMockView(doc, { anchor: 13 }, 10);
    const range = computePrivacyFocusRange(view, "visual-line");
    expect(doc.slice(range.from, range.to)).toBe("甲乙丙丁戊己庚辛壬癸");
  });

  it("computes visual-line-prev within a wrapped paragraph", () => {
    const doc = "一二三四五六七八九十甲乙丙丁戊己庚辛壬癸子丑寅卯";
    const view = createMockView(doc, { anchor: 21 }, 10);
    const range = computePrivacyFocusRange(view, "visual-line-prev");
    expect(doc.slice(range.from, range.to)).toBe("甲乙丙丁戊己庚辛壬癸子丑寅卯");
  });

  it("skips blank paragraph separator lines in visual-line-prev mode", () => {
    const doc = "一二三四五六七八九十甲乙丙丁\n\n子丑寅卯辰巳";
    const caret = doc.indexOf("寅");
    const view = createMockView(doc, { anchor: caret }, 10);
    const range = computePrivacyFocusRange(view, "visual-line-prev");
    expect(doc.slice(range.from, range.to)).toBe("甲乙丙丁\n\n子丑寅卯辰巳");
  });

  it("unions non-empty user selections into the focus range", () => {
    const doc = "第一句。第二句。第三句。";
    const view = createMockView(doc, { anchor: 1, head: 10 });
    const range = computePrivacyFocusRange(view, "sentence");
    expect(range.from).toBeLessThanOrEqual(1);
    expect(range.to).toBeGreaterThanOrEqual(10);
  });
});

function createFakeDomTarget() {
  const listeners = new Map<string, Set<() => void>>();
  return {
    addEventListener(type: string, cb: () => void) {
      let set = listeners.get(type);
      if (!set) {
        set = new Set();
        listeners.set(type, set);
      }
      set.add(cb);
    },
    removeEventListener(type: string, cb: () => void) {
      listeners.get(type)?.delete(cb);
    },
    emit(type: string) {
      for (const cb of listeners.get(type) ?? []) {
        cb();
      }
    },
  };
}

describe("IME composition & RAF lifecycle guards", () => {
  const originalWindow = globalThis.window;
  let rafQueue: Map<number, () => void>;
  let nextRafId: number;

  beforeEach(() => {
    rafQueue = new Map();
    nextRafId = 1;
    Object.defineProperty(globalThis, "window", {
      value: {
        requestAnimationFrame: (cb: () => void) => {
          const id = nextRafId++;
          rafQueue.set(id, cb);
          return id;
        },
        cancelAnimationFrame: (id: number) => {
          rafQueue.delete(id);
        },
        setTimeout: globalThis.setTimeout.bind(globalThis),
        clearTimeout: globalThis.clearTimeout.bind(globalThis),
      },
      configurable: true,
      writable: true,
    });
  });

  afterEach(() => {
    Object.defineProperty(globalThis, "window", {
      value: originalWindow,
      configurable: true,
      writable: true,
    });
  });

  it("does not rebuild privacy decorations during IME selectionSet and cancels RAF on destroy", () => {
    const ext = createPrivacyModeExtension({
      active: true,
      fadeEnabled: true,
      blurEnabled: false,
      focusScope: "sentence",
    }) as unknown[];
    const configField = ext[0];
    const pluginSpec = ext[3] as unknown as {
      create: (
        view: EditorView,
      ) => { decorations: unknown; update: (u: ViewUpdate) => void; destroy: () => void };
    };

    const dom = createFakeDomTarget();
    const state = EditorState.create({
      doc: "第一句。第二句。",
      selection: EditorSelection.cursor(2),
      extensions: [configField as never],
    });
    const updateSpy = vi.fn();
    const fakeView = {
      state,
      contentDOM: dom,
      visibleRanges: [{ from: 0, to: state.doc.length }],
      composing: false,
      hasFocus: true,
      update: updateSpy,
    } as unknown as EditorView;

    const instance = pluginSpec.create(fakeView);
    const initialDeco = instance.decorations;

    // Enter IME composition and trigger selectionSet WITHOUT docChanged.
    dom.emit("compositionstart");
    const nextState = state.update({ selection: EditorSelection.cursor(6) }).state;
    (fakeView as unknown as { state: EditorState }).state = nextState;
    instance.update({
      state: nextState,
      startState: state,
      view: fakeView,
      docChanged: false,
      selectionSet: true,
      viewportChanged: false,
      geometryChanged: false,
      focusChanged: false,
      changes: ChangeSet.empty(state.doc.length),
    } as unknown as ViewUpdate);

    // Decorations must stay untouched (mapped over empty changes) instead of rebuilding DOM mid-IME.
    expect(instance.decorations).toBe(initialDeco);

    // End IME composition, then destroy view BEFORE RAF runs -> RAF must be canceled and never call view.update([]).
    dom.emit("compositionend");
    expect(rafQueue.size).toBe(1);
    const queuedCallbacks = Array.from(rafQueue.values());
    instance.destroy();
    expect(rafQueue.size).toBe(0);

    // Even if a stale callback were somehow invoked manually, destroyed flag must guard it.
    for (const cb of queuedCallbacks) cb();
    expect(updateSpy).not.toHaveBeenCalled();
  });

  it("cancels entityHighlight compositionend RAF on destroy and skips update if recomposing", () => {
    const matcher = new EntityMatcher([
      {
        schemaVersion: 1,
        id: "ent_1",
        name: "角色甲",
        icon: "user",
        aliases: [],
        highlightEnabled: true,
        colorToken: "character",
        summaryFields: [],
        detailMarkdown: "",
        tags: [],
        createdAt: "2026-12-28T00:00:00Z",
        updatedAt: "2026-12-28T00:00:00Z",
        extensions: {},
      },
    ]);
    const ext = createEntityHighlightExtension(matcher, false, {}) as unknown[];
    const configField = ext[0];
    const pluginSpec = ext[2] as unknown as {
      create: (view: EditorView) => { destroy: () => void };
    };

    const dom = createFakeDomTarget();
    const state = EditorState.create({
      doc: "角色甲登场。",
      extensions: [configField as never],
    });
    const updateSpy = vi.fn();
    const fakeView = {
      state,
      contentDOM: dom,
      visibleRanges: [{ from: 0, to: state.doc.length }],
      composing: false,
      update: updateSpy,
    } as unknown as EditorView;

    const instance = pluginSpec.create(fakeView);
    dom.emit("compositionstart");
    dom.emit("compositionend");
    expect(rafQueue.size).toBe(1);

    // Re-entering composition cancels the pending RAF.
    dom.emit("compositionstart");
    expect(rafQueue.size).toBe(0);

    // Ending again then destroying must also cancel and guard against view.update.
    dom.emit("compositionend");
    const cbs = Array.from(rafQueue.values());
    instance.destroy();
    expect(rafQueue.size).toBe(0);
    for (const cb of cbs) cb();
    expect(updateSpy).not.toHaveBeenCalled();
  });

  it("returns empty decorations when visibleRanges is empty instead of scanning the full doc", () => {
    const ext = createPrivacyModeExtension({
      active: true,
      fadeEnabled: true,
      blurEnabled: false,
      focusScope: "paragraph",
    }) as unknown[];
    const configField = ext[0];
    const pluginSpec = ext[3] as unknown as {
      create: (
        view: EditorView,
      ) => { decorations: { size: number }; destroy: () => void };
    };

    const dom = createFakeDomTarget();
    const state = EditorState.create({
      doc: "第一段。\n\n第二段。\n\n第三段。",
      extensions: [configField as never],
    });
    const fakeView = {
      state,
      contentDOM: dom,
      visibleRanges: [],
      composing: false,
      hasFocus: true,
      update: vi.fn(),
    } as unknown as EditorView;

    const instance = pluginSpec.create(fakeView);
    expect(instance.decorations.size).toBe(0);
    instance.destroy();
  });
});
