import type { Extension } from "@codemirror/state";

export interface EditorExtensionFactoryContext {
  pureMode: boolean;
}

export type EditorExtensionFactory = (ctx: EditorExtensionFactoryContext) => Extension;

/**
 * Plugin registry for optional CodeMirror 6 extensions
 * (e.g. entity highlight decorations, annotations, typewriter scrolling).
 */
export class EditorExtensionRegistry {
  private readonly factories = new Map<string, EditorExtensionFactory>();

  register(id: string, factory: EditorExtensionFactory): void {
    this.factories.set(id, factory);
  }

  unregister(id: string): void {
    this.factories.delete(id);
  }

  resolve(ctx: EditorExtensionFactoryContext): Extension[] {
    return Array.from(this.factories.values()).map((factory) => factory(ctx));
  }
}

export const defaultEditorExtensions = new EditorExtensionRegistry();
