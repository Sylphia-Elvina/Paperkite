import type { BookMeta, OutlineScope } from "@/types/models";

export interface ResolvedOutlineTarget {
  scope: OutlineScope;
  scopeKey: string;
  title: string;
}

export function outlineScopeToKey(scope: OutlineScope): string {
  if ("book" in scope) return `book:${scope.book.outlineId}`;
  if ("volume" in scope) return `vol:${scope.volume.volumeId}`;
  return `chap:${scope.chapter.chapterId}`;
}

export function outlineScopeToSnapshotTargetId(scope: OutlineScope): string {
  if ("book" in scope) return `book_${scope.book.outlineId}`;
  if ("volume" in scope) return `vol_${scope.volume.volumeId}`;
  return `chap_${scope.chapter.chapterId}`;
}

export function outlineScopeKeyToSnapshotTargetId(scopeKey: string): string {
  if (scopeKey.startsWith("book:")) return `book_${scopeKey.slice("book:".length)}`;
  if (scopeKey.startsWith("vol:")) return `vol_${scopeKey.slice("vol:".length)}`;
  if (scopeKey.startsWith("chap:")) return `chap_${scopeKey.slice("chap:".length)}`;
  return scopeKey;
}

export function resolveOutlineTarget(
  targetId: string,
  book: BookMeta | null | undefined,
): ResolvedOutlineTarget | null {
  if (targetId.startsWith("book:")) {
    const outlineId = targetId.slice("book:".length);
    const bo = book?.bookOutlines.find((o) => o.id === outlineId);
    return {
      scope: { book: { outlineId } },
      scopeKey: `book:${outlineId}`,
      title: bo?.title ? `总纲 · ${bo.title}` : "总纲",
    };
  }
  if (targetId.startsWith("vol:")) {
    const volumeId = targetId.slice("vol:".length);
    const vol = book?.volumes.find((v) => v.id === volumeId);
    return {
      scope: { volume: { volumeId } },
      scopeKey: `vol:${volumeId}`,
      title: `卷纲 · ${vol?.title ?? "分卷"}`,
    };
  }
  if (targetId.startsWith("chap:")) {
    const chapterId = targetId.slice("chap:".length);
    const ch = book?.chapters.find((c) => c.id === chapterId);
    return {
      scope: { chapter: { chapterId } },
      scopeKey: `chap:${chapterId}`,
      title: `章纲 · ${ch?.title ?? "章节"}`,
    };
  }
  return null;
}
