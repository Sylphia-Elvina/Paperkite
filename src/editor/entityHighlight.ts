import { RangeSetBuilder, StateEffect, StateField, type Extension } from "@codemirror/state";
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from "@codemirror/view";
import { EntityMatcher } from "./entityMatcher";

export interface EntityHoverPayload {
  entityId: string;
  term: string;
  rect: { left: number; top: number; right: number; bottom: number };
}

export interface EntityCursorPayload {
  entityId: string;
  term: string;
}

export interface EntityHighlightCallbacks {
  onHover?: (payload: EntityHoverPayload | null) => void;
  onCursorHit?: (payload: EntityCursorPayload | null) => void;
}

export const setEntityMatcherEffect = StateEffect.define<EntityMatcher>();
export const setPureModeEffect = StateEffect.define<boolean>();

interface HighlightConfig {
  matcher: EntityMatcher;
  pureMode: boolean;
}

const VIEWPORT_BUFFER_CHARS = 500;

function buildViewportDecorations(view: EditorView, config: HighlightConfig): DecorationSet {
  if (config.pureMode || config.matcher.isEmpty) {
    return Decoration.none;
  }

  const builder = new RangeSetBuilder<Decoration>();
  const docLen = view.state.doc.length;
  if (docLen === 0) return Decoration.none;

  // Merge buffered visible ranges so spans are always added in ascending order.
  const merged: Array<{ from: number; to: number }> = [];
  for (const r of view.visibleRanges) {
    const from = Math.max(0, r.from - VIEWPORT_BUFFER_CHARS);
    const to = Math.min(docLen, r.to + VIEWPORT_BUFFER_CHARS);
    const prev = merged[merged.length - 1];
    if (prev && from <= prev.to) {
      prev.to = Math.max(prev.to, to);
    } else {
      merged.push({ from, to });
    }
  }

  for (const range of merged) {
    const slice = view.state.doc.sliceString(range.from, range.to);
    const matches = config.matcher.findMatches(slice, range.from);
    for (const mat of matches) {
      builder.add(
        mat.from,
        mat.to,
        Decoration.mark({
          class: `pk-entity-mark pk-entity-${mat.colorToken}`,
          attributes: {
            "data-entity-id": mat.entityId,
            "data-entity-term": mat.term,
          },
        }),
      );
    }
  }

  return builder.finish();
}

export function createEntityHighlightExtension(
  initialMatcher: EntityMatcher,
  initialPureMode: boolean,
  callbacks: EntityHighlightCallbacks,
): Extension {
  const configField = StateField.define<HighlightConfig>({
    create: () => ({ matcher: initialMatcher, pureMode: initialPureMode }),
    update(value, tr) {
      let next = value;
      for (const eff of tr.effects) {
        if (eff.is(setEntityMatcherEffect)) {
          next = { ...next, matcher: eff.value };
        } else if (eff.is(setPureModeEffect)) {
          next = { ...next, pureMode: eff.value };
        }
      }
      return next;
    },
  });

  const highlightTheme = EditorView.baseTheme({
    ".pk-entity-mark": {
      borderRadius: "3px",
      padding: "0 1px",
      cursor: "pointer",
      transition: "background-color 120ms ease",
    },
    ".pk-entity-character": {
      backgroundColor: "var(--entity-character-bg)",
      borderBottom: "1.5px solid var(--entity-character-line)",
    },
    ".pk-entity-location": {
      backgroundColor: "var(--entity-location-bg)",
      borderBottom: "1.5px solid var(--entity-location-line)",
    },
    ".pk-entity-faction": {
      backgroundColor: "var(--entity-faction-bg)",
      borderBottom: "1.5px solid var(--entity-faction-line)",
    },
    ".pk-entity-artifact": {
      backgroundColor: "var(--entity-artifact-bg)",
      borderBottom: "1.5px solid var(--entity-artifact-line)",
    },
  });

  const plugin = ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;
      private isComposing = false;
      private destroyed = false;
      private compEndRafId: number | null = null;
      private hoverTimer: number | null = null;
      private activeHoverKey: string | null = null;
      private readonly dom: HTMLElement;

      constructor(private readonly view: EditorView) {
        this.dom = view.contentDOM;
        this.decorations = buildViewportDecorations(view, view.state.field(configField));

        this.dom.addEventListener("compositionstart", this.handleCompStart);
        this.dom.addEventListener("compositionend", this.handleCompEnd);
        this.dom.addEventListener("mousemove", this.handleMouseMove);
        this.dom.addEventListener("mouseleave", this.handleMouseLeave);
        this.dom.addEventListener("click", this.handleClick);
      }

      update(update: ViewUpdate) {
        const cfgChanged =
          update.startState.field(configField) !== update.state.field(configField);

        if (cfgChanged) {
          this.decorations = buildViewportDecorations(update.view, update.state.field(configField));
        } else if (update.docChanged || update.viewportChanged) {
          if (this.isComposing || update.view.composing) {
            this.decorations = this.decorations.map(update.changes);
          } else {
            this.decorations = buildViewportDecorations(
              update.view,
              update.state.field(configField),
            );
          }
        }

        if (update.selectionSet || update.docChanged || cfgChanged) {
          this.emitCursorEntity(update.view);
        }
      }

      destroy() {
        this.destroyed = true;
        if (this.compEndRafId !== null) {
          window.cancelAnimationFrame(this.compEndRafId);
          this.compEndRafId = null;
        }
        if (this.hoverTimer !== null) {
          window.clearTimeout(this.hoverTimer);
        }
        this.dom.removeEventListener("compositionstart", this.handleCompStart);
        this.dom.removeEventListener("compositionend", this.handleCompEnd);
        this.dom.removeEventListener("mousemove", this.handleMouseMove);
        this.dom.removeEventListener("mouseleave", this.handleMouseLeave);
        this.dom.removeEventListener("click", this.handleClick);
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
          this.decorations = buildViewportDecorations(
            this.view,
            this.view.state.field(configField),
          );
          this.view.update([]);
        });
      };

      private emitCursorEntity(view: EditorView) {
        if (!callbacks.onCursorHit) return;
        const cfg = view.state.field(configField);
        if (cfg.pureMode || cfg.matcher.isEmpty) {
          callbacks.onCursorHit(null);
          return;
        }
        const pos = view.state.selection.main.head;
        const line = view.state.doc.lineAt(pos);
        const matches = cfg.matcher.findMatches(line.text, line.from);
        const hit = matches.find((m) => pos >= m.from && pos <= m.to);
        callbacks.onCursorHit(hit ? { entityId: hit.entityId, term: hit.term } : null);
      }

      private findEntityElement(target: EventTarget | null): HTMLElement | null {
        if (!(target instanceof HTMLElement)) return null;
        return target.closest(".pk-entity-mark");
      }

      private handleMouseMove = (event: MouseEvent) => {
        if (!callbacks.onHover) return;
        const el = this.findEntityElement(event.target);
        if (!el) {
          this.clearHoverTimer();
          if (this.activeHoverKey !== null) {
            this.activeHoverKey = null;
            callbacks.onHover(null);
          }
          return;
        }

        const entityId = el.dataset.entityId;
        const term = el.dataset.entityTerm ?? el.textContent ?? "";
        if (!entityId) return;

        const key = `${entityId}:${term}`;
        if (this.activeHoverKey === key) return;

        this.clearHoverTimer();
        this.hoverTimer = window.setTimeout(() => {
          this.activeHoverKey = key;
          const r = el.getBoundingClientRect();
          callbacks.onHover?.({
            entityId,
            term,
            rect: { left: r.left, top: r.top, right: r.right, bottom: r.bottom },
          });
        }, 230);
      };

      private handleMouseLeave = () => {
        this.clearHoverTimer();
        if (this.activeHoverKey !== null) {
          this.activeHoverKey = null;
          callbacks.onHover?.(null);
        }
      };

      private handleClick = (event: MouseEvent) => {
        const el = this.findEntityElement(event.target);
        if (!el) return;
        const entityId = el.dataset.entityId;
        const term = el.dataset.entityTerm ?? el.textContent ?? "";
        if (!entityId) return;

        callbacks.onCursorHit?.({ entityId, term });

        if (event.ctrlKey || event.metaKey) {
          this.clearHoverTimer();
          const r = el.getBoundingClientRect();
          callbacks.onHover?.({
            entityId,
            term,
            rect: { left: r.left, top: r.top, right: r.right, bottom: r.bottom },
          });
        }
      };

      private clearHoverTimer() {
        if (this.hoverTimer !== null) {
          window.clearTimeout(this.hoverTimer);
          this.hoverTimer = null;
        }
      }
    },
    {
      decorations: (v) => v.decorations,
    },
  );

  return [configField, highlightTheme, plugin];
}
