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
      const noopEl = {
        addEventListener: () => {},
        removeEventListener: () => {},
        appendChild: () => {},
        querySelector: () => null,
        style: {},
        offsetTop: 0,
        offsetLeft: 0,
        clientWidth: 600,
      } as unknown as HTMLElement;
      this.contentDOM = noopEl;
      this.scrollDOM = noopEl;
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
});
