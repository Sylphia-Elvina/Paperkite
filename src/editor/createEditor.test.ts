import { describe, expect, it, vi } from "vitest";
import type { EditorState, Transaction, TransactionSpec } from "@codemirror/state";

vi.mock("@codemirror/view", async () => {
  const actual = await vi.importActual<typeof import("@codemirror/view")>("@codemirror/view");
  const RealEditorView = actual.EditorView;

  class HeadlessEditorView {
    state: EditorState;
    composing = false;
    hasFocus = false;
    visibleRanges: Array<{ from: number; to: number }> = [];
    contentDOM: HTMLElement;
    scrollDOM: HTMLElement;
    throwNextDispatch = false;

    constructor(config: { state: EditorState; parent?: HTMLElement }) {
      this.state = config.state;
      this.visibleRanges = [{ from: 0, to: this.state.doc.length }];
      const listeners = new Map<string, Set<() => void>>();
      const domEl = {
        addEventListener: (type: string, cb: () => void) => {
          let set = listeners.get(type);
          if (!set) {
            set = new Set();
            listeners.set(type, set);
          }
          set.add(cb);
        },
        removeEventListener: (type: string, cb: () => void) => {
          listeners.get(type)?.delete(cb);
        },
        dispatchEvent: (event: { type: string }) => {
          for (const cb of listeners.get(event.type) ?? []) {
            cb();
          }
          return true;
        },
        appendChild: () => {},
        querySelector: () => null,
        style: {},
        offsetTop: 0,
        offsetLeft: 0,
        clientWidth: 600,
      } as unknown as HTMLElement;
      this.contentDOM = domEl;
      this.scrollDOM = domEl;
    }

    dispatch(...specs: Array<TransactionSpec | Transaction>) {
      if (this.throwNextDispatch) {
        this.throwNextDispatch = false;
        throw new Error("simulated dispatch failure");
      }
      const prevState = this.state;
      const tr =
        specs.length === 1 && typeof (specs[0] as Transaction).startState !== "undefined"
          ? (specs[0] as Transaction)
          : this.state.update(...(specs as TransactionSpec[]));
      this.state = tr.state;
      this.visibleRanges = [{ from: 0, to: this.state.doc.length }];
      const listeners = this.state.facet(RealEditorView.updateListener);
      const fakeUpdate = {
        state: this.state,
        startState: prevState,
        docChanged: tr.docChanged,
        selectionSet: Boolean(tr.selection),
        transactions: [tr],
        changes: tr.changes,
        view: this,
      };
      for (const listener of listeners) {
        listener(fakeUpdate as never);
      }
    }

    setState(nextState: EditorState) {
      this.state = nextState;
      this.visibleRanges = [{ from: 0, to: this.state.doc.length }];
    }

    focus() {
      this.hasFocus = true;
    }

    destroy() {}
  }

  Object.setPrototypeOf(HeadlessEditorView, RealEditorView);
  for (const key of Object.getOwnPropertyNames(RealEditorView)) {
    if (key === "prototype" || key === "length" || key === "name") continue;
    const desc = Object.getOwnPropertyDescriptor(RealEditorView, key);
    if (desc) {
      Object.defineProperty(HeadlessEditorView, key, desc);
    }
  }

  return {
    ...actual,
    EditorView: HeadlessEditorView,
  };
});

import { countNovelWords, createNovelEditor } from "./createEditor";

describe("countNovelWords", () => {
  it("counts visible non-whitespace characters including CJK, digits, and punctuation", () => {
    expect(countNovelWords("")).toBe(0);
    expect(countNovelWords("   \t\r\n\u3000  ")).toBe(0);
    expect(countNovelWords("第一章 测试章节")).toBe(7);
    expect(countNovelWords("“你好，世界！”\n\n\u3000\u3000abc 123")).toBe(14);
  });
});

describe("createNovelEditor history isolation and setContent safety", () => {
  it("isolates cross-document Undo history via resetDocument", () => {
    const onChange = vi.fn();
    const onHistoryChange = vi.fn();
    const handle = createNovelEditor({
      parent: {} as HTMLElement,
      initialDoc: "章节A初始稿",
      onChange,
      onHistoryChange,
    });

    // User edits chapter A -> Undo stack records A edit.
    handle.view.dispatch({
      changes: { from: handle.getContent().length, insert: "追加内容" },
    });
    expect(handle.getContent()).toBe("章节A初始稿追加内容");
    expect(handle.canUndo()).toBe(true);
    expect(onChange).toHaveBeenLastCalledWith("章节A初始稿追加内容");

    // Switch to chapter B via resetDocument -> Undo history MUST be cleared!
    handle.resetDocument("章节B正文");
    expect(handle.getContent()).toBe("章节B正文");
    expect(handle.canUndo()).toBe(false);
    expect(handle.canRedo()).toBe(false);
    expect(onHistoryChange).toHaveBeenLastCalledWith({ canUndo: false, canRedo: false });

    // Pressing Ctrl+Z on chapter B must NOT bring back chapter A text.
    expect(handle.undo()).toBe(false);
    expect(handle.getContent()).toBe("章节B正文");
  });

  it("keeps external setContent out of Undo history and recovers isExternalUpdate on dispatch error", () => {
    const onChange = vi.fn();
    const handle = createNovelEditor({
      parent: {} as HTMLElement,
      initialDoc: "初始文本",
      onChange,
    });

    // External update (e.g. sync/restore) must not add to Undo stack or trigger onChange.
    handle.setContent("远端同步后的文本");
    expect(handle.getContent()).toBe("远端同步后的文本");
    expect(handle.canUndo()).toBe(false);
    expect(onChange).not.toHaveBeenCalled();

    // Even if view.dispatch throws inside setContent, isExternalUpdate must be restored in finally.
    (handle.view as unknown as { throwNextDispatch: boolean }).throwNextDispatch = true;
    expect(() => handle.setContent("触发异常的外部更新")).toThrow("simulated dispatch failure");

    // Subsequent user edit MUST still trigger onChange!
    handle.view.dispatch({
      changes: { from: handle.getContent().length, insert: "新输入" },
    });
    expect(onChange).toHaveBeenCalledWith("远端同步后的文本新输入");
  });

  it("throttles onChange for long documents and flushes on blur, compositionend, formatContent, and destroy", () => {
    vi.useFakeTimers();
    try {
      const base = "甲".repeat(16_100);
      const onChange = vi.fn();
      const handle = createNovelEditor({
        parent: {} as HTMLElement,
        initialDoc: base,
        onChange,
      });

      handle.view.dispatch({ changes: { from: base.length, insert: "一" } });
      handle.view.dispatch({ changes: { from: base.length + 1, insert: "二" } });
      expect(onChange).not.toHaveBeenCalled();
      expect(handle.getContent().length).toBe(base.length + 2);

      vi.advanceTimersByTime(79);
      expect(onChange).not.toHaveBeenCalled();
      vi.advanceTimersByTime(1);
      expect(onChange).toHaveBeenCalledTimes(1);
      expect(onChange.mock.calls[0][0].endsWith("一二")).toBe(true);

      // blur flushes immediately
      handle.view.dispatch({ changes: { from: handle.getContent().length, insert: "三" } });
      expect(onChange).toHaveBeenCalledTimes(1);
      (handle.view.contentDOM as unknown as { dispatchEvent: (e: { type: string }) => void }).dispatchEvent({
        type: "blur",
      });
      expect(onChange).toHaveBeenCalledTimes(2);
      expect(onChange.mock.calls[1][0].endsWith("三")).toBe(true);

      // compositionend flushes immediately
      handle.view.dispatch({ changes: { from: handle.getContent().length, insert: "四" } });
      expect(onChange).toHaveBeenCalledTimes(2);
      (handle.view.contentDOM as unknown as { dispatchEvent: (e: { type: string }) => void }).dispatchEvent({
        type: "compositionend",
      });
      expect(onChange).toHaveBeenCalledTimes(3);
      expect(onChange.mock.calls[2][0].endsWith("四")).toBe(true);

      // Continuous rapid typing still flushes at maxWait (250ms) so word count & auto-save are never starved
      handle.view.dispatch({ changes: { from: handle.getContent().length, insert: "连" } });
      vi.advanceTimersByTime(60);
      handle.view.dispatch({ changes: { from: handle.getContent().length, insert: "续" } });
      vi.advanceTimersByTime(60);
      handle.view.dispatch({ changes: { from: handle.getContent().length, insert: "输" } });
      vi.advanceTimersByTime(60);
      handle.view.dispatch({ changes: { from: handle.getContent().length, insert: "入" } });
      vi.advanceTimersByTime(70);
      expect(onChange).toHaveBeenCalledTimes(4);
      expect(onChange.mock.calls[3][0].endsWith("连续输入")).toBe(true);

      // setContent cancels stale pending timer
      handle.view.dispatch({ changes: { from: handle.getContent().length, insert: "五" } });
      handle.setContent("外部替换文本");
      vi.advanceTimersByTime(300);
      expect(onChange).toHaveBeenCalledTimes(4);

      // destroy flushes pending long-document edit
      const nextBase = "乙".repeat(16_100);
      handle.resetDocument(nextBase);
      handle.view.dispatch({ changes: { from: nextBase.length, insert: "尾" } });
      expect(onChange).toHaveBeenCalledTimes(4);
      handle.destroy();
      expect(onChange).toHaveBeenCalledTimes(5);
      expect(onChange.mock.calls[4][0].endsWith("尾")).toBe(true);
    } finally {
      vi.useRealTimers();
    }
  });

  it("ignores insertText during IME composition and clamps selection range safely", () => {
    const handle = createNovelEditor({
      parent: {} as HTMLElement,
      initialDoc: "测试正文",
    });

    (handle.view as unknown as { composing: boolean }).composing = true;
    handle.insertText("不应插入");
    expect(handle.getContent()).toBe("测试正文");

    (handle.view as unknown as { composing: boolean }).composing = false;
    handle.view.dispatch({ selection: { anchor: 2, head: 2 } });
    handle.insertText("《》", 1);
    expect(handle.getContent()).toBe("测试《》正文");
    expect(handle.view.state.selection.main.anchor).toBe(3);

    // Negative/oversized cursorOffsetFromEnd is safely clamped inside document bounds.
    handle.insertText("!", 999);
    expect(handle.view.state.selection.main.anchor).toBe(0);
  });

  it("preserves paragraph and non-whitespace cursor position across formatContent", () => {
    const initial = "\n\n\u3000\u3000第一段开头。\n   \n\u3000\u3000第二段内容。\n\n";
    const handle = createNovelEditor({
      parent: {} as HTMLElement,
      initialDoc: initial,
    });

    // Place cursor right after "第二" in the second non-empty paragraph.
    const cursorPos = initial.indexOf("段内容");
    handle.view.dispatch({ selection: { anchor: cursorPos } });

    const changed = handle.formatContent({
      firstLineIndent: true,
      paragraphBlankLine: "single",
    });
    expect(changed).toBe(true);
    const formatted = handle.getContent();
    expect(formatted).toBe("第一段开头。\n\n第二段内容。");
    expect(formatted.slice(handle.view.state.selection.main.anchor)).toBe("段内容。");

    // Cursor on a leading blank line clamps to start of first non-empty paragraph.
    handle.setContent("\n\n  \u3000甲乙丙\n\n丁戊");
    handle.view.dispatch({ selection: { anchor: 0 } });
    expect(handle.formatContent({ firstLineIndent: false, paragraphBlankLine: "none" })).toBe(true);
    expect(handle.getContent()).toBe("甲乙丙\n丁戊");
    expect(handle.view.state.selection.main.anchor).toBe(0);

    // Cursor on blank separator line snaps to end of previous non-empty paragraph.
    const sepDoc = "第一段\n   \n第二段";
    handle.setContent(sepDoc);
    handle.view.dispatch({ selection: { anchor: sepDoc.indexOf("   ") + 1 } });
    expect(handle.formatContent({ firstLineIndent: false, paragraphBlankLine: "single" })).toBe(true);
    expect(handle.getContent()).toBe("第一段\n\n第二段");
    expect(handle.view.state.selection.main.anchor).toBe(3);
  });
});
