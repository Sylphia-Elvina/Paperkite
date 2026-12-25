import { StateEffect, StateField, type Extension } from "@codemirror/state";
import { EditorView, ViewPlugin, type ViewUpdate } from "@codemirror/view";

export const setPlaceholderTextEffect = StateEffect.define<string>();

const placeholderTextField = StateField.define<string>({
  create: () => "",
  update(value, tr) {
    for (const effect of tr.effects) {
      if (effect.is(setPlaceholderTextEffect)) {
        return effect.value;
      }
    }
    return value;
  },
});

/**
 * Overlay-based placeholder extension for CodeMirror 6.
 *
 * Unlike `@codemirror/view`'s built-in `placeholder()` which injects an inline
 * `contenteditable="false"` widget and `cm-widgetBuffer` inside `.cm-line`
 * (causing Android WebView's native touch caret handle to split to the end of
 * the placeholder text while CM6 draws its cursor at column 0), this renders
 * the hint as a purely visual overlay inside `.cm-scroller` aligned with
 * `.cm-content`.
 *
 * Visibility rule:
 * - Visible only when `doc.length === 0 && !view.composing`.
 * - Any user input (including manual spaces) immediately hides the overlay.
 */
export function createCleanPlaceholderExtension(initialText: string): Extension {
  const textField = placeholderTextField.init(() => initialText);

  const contentAria = EditorView.contentAttributes.compute(
    [placeholderTextField],
    (state): Record<string, string> => {
      const text = state.field(placeholderTextField);
      return text ? { "aria-placeholder": text } : {};
    },
  );

  const overlayPlugin = ViewPlugin.fromClass(
    class {
      private overlay: HTMLDivElement;
      private resizeObserver: ResizeObserver | null = null;
      private rafId: number | null = null;

      constructor(private readonly view: EditorView) {
        this.overlay = document.createElement("div");
        this.overlay.className = "pk-cm-placeholder";
        this.overlay.setAttribute("aria-hidden", "true");
        this.view.scrollDOM.appendChild(this.overlay);

        if (typeof ResizeObserver !== "undefined") {
          this.resizeObserver = new ResizeObserver(() => {
            this.scheduleSync();
          });
          this.resizeObserver.observe(this.view.contentDOM);
          this.resizeObserver.observe(this.view.scrollDOM);
        }

        this.sync();
      }

      update(update: ViewUpdate) {
        if (
          update.docChanged ||
          update.geometryChanged ||
          update.viewportChanged ||
          update.transactions.some((tr) =>
            tr.effects.some((e) => e.is(setPlaceholderTextEffect)),
          ) ||
          this.isVisible() !== this.shouldShow()
        ) {
          this.sync();
        }
      }

      private shouldShow(): boolean {
        const text = this.view.state.field(placeholderTextField);
        return Boolean(text) && this.view.state.doc.length === 0 && !this.view.composing;
      }

      private isVisible(): boolean {
        return this.overlay.style.display !== "none";
      }

      private scheduleSync() {
        if (this.rafId !== null) return;
        this.rafId = requestAnimationFrame(() => {
          this.rafId = null;
          this.sync();
        });
      }

      private sync() {
        const text = this.view.state.field(placeholderTextField);
        if (this.overlay.textContent !== text) {
          this.overlay.textContent = text;
        }

        if (!this.shouldShow()) {
          this.overlay.style.display = "none";
          return;
        }

        const content = this.view.contentDOM;
        const firstLine = content.firstElementChild as HTMLElement | null;
        const top = firstLine ? content.offsetTop + firstLine.offsetTop : content.offsetTop;
        const left = content.offsetLeft;
        const width = content.clientWidth;

        this.overlay.style.display = "block";
        this.overlay.style.top = `${top}px`;
        this.overlay.style.left = `${left}px`;
        this.overlay.style.width = width > 0 ? `${width}px` : "100%";
      }

      destroy() {
        if (this.rafId !== null) {
          cancelAnimationFrame(this.rafId);
          this.rafId = null;
        }
        this.resizeObserver?.disconnect();
        this.resizeObserver = null;
        this.overlay.remove();
      }
    },
  );

  const compositionListeners = EditorView.domEventHandlers({
    compositionstart(_event, view) {
      const overlay = view.scrollDOM.querySelector(".pk-cm-placeholder") as HTMLElement | null;
      if (overlay) {
        overlay.style.display = "none";
      }
      return false;
    },
    compositionend(_event, view) {
      requestAnimationFrame(() => {
        const overlay = view.scrollDOM.querySelector(".pk-cm-placeholder") as HTMLElement | null;
        if (overlay && view.state.doc.length === 0 && !view.composing) {
          overlay.style.display = "block";
        }
      });
      return false;
    },
  });

  return [textField, contentAria, overlayPlugin, compositionListeners];
}
