import { computed, toValue, type Component, type MaybeRefOrGetter } from "vue";
import {
  AlignLeft,
  Copy,
  Eye,
  EyeOff,
  History,
  PanelTopClose,
  PanelTopOpen,
  Shield,
  ShieldCheck,
} from "@lucide/vue";
import { api } from "@/api/tauri";
import { countMentionedEntities, type EntityMatcher } from "@/editor/entityMatcher";
import { useUiStore, type QuickToolId } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { EntityCard } from "@/types/models";
import { copyTextToClipboard } from "@/utils/clipboard";

export type AssistDocKind = "chapter" | "outline" | "note" | "entity" | null;

export interface AssistQuickToolMeta {
  id: QuickToolId;
  label: string;
  icon: Component;
}

export interface AssistQuickToolItem extends AssistQuickToolMeta {
  title?: string;
  disabled?: boolean;
  active?: boolean;
  displayLabel?: string;
  displayIcon?: Component;
  onClick: () => void;
}

export interface MentionedEntityItem {
  card: EntityCard;
  count: number;
}

export interface AssistDocMeta {
  isChapterDoc: boolean;
  isOutlineDoc: boolean;
  isNoteDoc: boolean;
  isWritableTextDoc: boolean;
  docWordLabel: string;
  appearancesTitle: string;
}

/**
 * Classifies the active document kind and returns shared labels for stats and appearances views.
 */
export function resolveAssistDocMeta(
  docKind: AssistDocKind,
  hasCurrentChapter: boolean,
): AssistDocMeta {
  const isChapterDoc = docKind === "chapter" && hasCurrentChapter;
  const isOutlineDoc = docKind === "outline";
  const isNoteDoc = docKind === "note";
  const isWritableTextDoc = isChapterDoc || isOutlineDoc || isNoteDoc;

  const docWordLabel = isOutlineDoc
    ? "大纲字数"
    : isNoteDoc
      ? "笔记字数"
      : "本章字数";

  const appearancesTitle = isOutlineDoc
    ? "大纲出场设定"
    : isNoteDoc
      ? "笔记出场设定"
      : "本章出场设定";

  return {
    isChapterDoc,
    isOutlineDoc,
    isNoteDoc,
    isWritableTextDoc,
    docWordLabel,
    appearancesTitle,
  };
}

/**
 * Counts mentioned entities in raw text and sorts them descending by occurrence count.
 */
export function computeMentionedEntities(
  matcher: EntityMatcher,
  entityById: ReadonlyMap<string, EntityCard>,
  content: string,
): MentionedEntityItem[] {
  const counts = countMentionedEntities(matcher, content);
  const items: MentionedEntityItem[] = [];
  for (const [id, count] of counts.entries()) {
    const card = entityById.get(id);
    if (card) items.push({ card, count });
  }
  items.sort((a, b) => b.count - a.count);
  return items;
}

/**
 * Extracts configuration metadata from a quick-tool registry while preserving defined entries.
 */
export function extractQuickToolMetas<T extends AssistQuickToolMeta>(
  registry: Partial<Record<QuickToolId, T | undefined>>,
): AssistQuickToolMeta[] {
  return Object.values(registry)
    .filter((item): item is T => Boolean(item))
    .map(({ id, label, icon }) => ({ id, label, icon }));
}

/**
 * Filters hidden tools and returns available entries sorted by the user's configured order.
 */
export function filterAndOrderQuickTools<T extends { id: QuickToolId }>(
  registry: Partial<Record<QuickToolId, T | undefined>>,
  order: readonly QuickToolId[],
  hidden: readonly QuickToolId[],
): T[] {
  const hiddenSet = new Set(hidden);
  const items: T[] = [];
  for (const id of order) {
    if (hiddenSet.has(id)) continue;
    const item = registry[id];
    if (item) items.push(item);
  }
  return items;
}

export interface UseAssistPanelModelOptions {
  docKind: MaybeRefOrGetter<AssistDocKind>;
  docWordCount: MaybeRefOrGetter<number>;
  docContent: MaybeRefOrGetter<string>;
  canOpenSnapshots?: MaybeRefOrGetter<boolean>;
  canFormatDoc?: MaybeRefOrGetter<boolean>;
  canCopyDoc?: MaybeRefOrGetter<boolean>;
  fallbackCopyWhenNoChapter?: boolean;
  onCopyDoc?: () => void;
  onOpenSnapshots?: () => void;
  onFormatDoc?: () => void;
  onOpenPrivacy?: () => void;
  onAfterCopy?: () => void;
  extraTools?: () => Partial<Record<QuickToolId, AssistQuickToolItem | undefined>>;
}

/**
 * Shared state, derived metrics, quick-copy handler, and quick-tool registry
 * for both desktop RightAssistPanel and mobile MobileBottomSheet.
 */
export function useAssistPanelModel(options: UseAssistPanelModelOptions) {
  const ui = useUiStore();
  const ws = useWorkspaceStore();

  const docMeta = computed(() =>
    resolveAssistDocMeta(toValue(options.docKind), Boolean(ws.currentChapter)),
  );

  const isChapterDoc = computed(() => docMeta.value.isChapterDoc);
  const isOutlineDoc = computed(() => docMeta.value.isOutlineDoc);
  const isNoteDoc = computed(() => docMeta.value.isNoteDoc);
  const isWritableTextDoc = computed(() => docMeta.value.isWritableTextDoc);
  const docWordLabel = computed(() => docMeta.value.docWordLabel);
  const appearancesTitle = computed(() => docMeta.value.appearancesTitle);

  const todayMinutes = computed(() => Math.floor(ws.todayActiveSeconds / 60));

  const docWordCount = computed(() => {
    if (isChapterDoc.value) return ws.currentChapterWords;
    if (isOutlineDoc.value || isNoteDoc.value) return toValue(options.docWordCount);
    return 0;
  });

  const mentionedEntities = computed<MentionedEntityItem[]>(() => {
    if (isChapterDoc.value) {
      return ws.mentionedEntitiesInCurrentChapter;
    }
    if (!isOutlineDoc.value && !isNoteDoc.value) return [];
    return computeMentionedEntities(ws.entityMatcher, ws.entityById, toValue(options.docContent));
  });

  async function handleQuickCopyChapter() {
    if (!isChapterDoc.value) {
      if (isOutlineDoc.value || isNoteDoc.value || options.fallbackCopyWhenNoChapter) {
        options.onCopyDoc?.();
        options.onAfterCopy?.();
        return;
      }
      ws.showToast("请先打开章节、大纲或笔记再复制");
      return;
    }
    if (!ws.currentBook || !ws.currentChapterId) {
      ws.showToast("请先打开一个章节再复制");
      return;
    }
    const flushed = await ws.flushPendingSaves();
    if (!flushed) {
      ws.setError("当前章节保存失败，已中止复制以防复制到旧内容");
      return;
    }
    try {
      const out = await api.exportBook({
        bookId: ws.currentBook.id,
        scope: { chapter: { chapterId: ws.currentChapterId } },
        format: "txt",
        options: {
          indentParagraphs: ui.typography.docFormatting.chapter.firstLineIndent,
          blankLineBetweenParagraphs:
            ui.typography.docFormatting.chapter.paragraphBlankLine !== "none",
          includeTitles: true,
        },
      });
      const copied = await copyTextToClipboard(out.content);
      if (!copied) {
        throw new Error("写入剪贴板失败，请重试");
      }
      ws.showToast(`已复制本章全文（${out.wordCount.toLocaleString()} 字）`);
      options.onAfterCopy?.();
    } catch (err) {
      ws.setError(err);
    }
  }

  const toolRegistry = computed<Partial<Record<QuickToolId, AssistQuickToolItem | undefined>>>(
    () => {
      const canCopyDoc = Boolean(toValue(options.canCopyDoc));
      const canOpenSnapshots = Boolean(toValue(options.canOpenSnapshots));
      const canFormatDoc = Boolean(toValue(options.canFormatDoc));
      const extra = options.extraTools?.() ?? {};

      return {
        copy: {
          id: "copy",
          label: "一键复制",
          icon: Copy,
          title: isOutlineDoc.value
            ? "一键复制当前大纲内容"
            : isNoteDoc.value
              ? "一键复制当前笔记内容"
              : "一键复制当前章节正文",
          disabled: !(isChapterDoc.value || canCopyDoc),
          onClick: () => void handleQuickCopyChapter(),
        },
        snapshots: {
          id: "snapshots",
          label: "历史快照",
          icon: History,
          title: "查看当前文档历史快照与差异对比",
          disabled: !(isChapterDoc.value || canOpenSnapshots),
          onClick: () => options.onOpenSnapshots?.(),
        },
        pure: {
          id: "pure",
          label: "纯净模式",
          displayLabel: ui.pureMode ? "纯净已开" : "纯净模式",
          icon: Eye,
          displayIcon: ui.pureMode ? EyeOff : Eye,
          active: ui.pureMode && (isChapterDoc.value || isOutlineDoc.value),
          disabled: !(isChapterDoc.value || isOutlineDoc.value),
          title: "纯净模式：一键隐藏或恢复设定词高亮（适用于章节与大纲）",
          onClick: () => {
            ui.pureMode = !ui.pureMode;
          },
        },
        privacy: {
          id: "privacy",
          label: "隐私模式",
          displayLabel: ui.isPrivacyActive ? "隐私已开" : "隐私模式",
          icon: Shield,
          displayIcon: ui.isPrivacyActive ? ShieldCheck : Shield,
          active: ui.isPrivacyActive && isChapterDoc.value,
          disabled: !isChapterDoc.value,
          title: "隐私模式：配置淡色隐身、景深模糊与焦点范围（仅正文页生效）",
          onClick: () => options.onOpenPrivacy?.(),
        },
        plot: {
          id: "plot",
          label: "章纲",
          icon: PanelTopOpen,
          displayIcon: ui.plotCardHidden ? PanelTopClose : PanelTopOpen,
          active: !ui.plotCardHidden && isChapterDoc.value,
          disabled: !isChapterDoc.value,
          title: "章纲：显示或隐藏正文顶部的「章纲」栏（仅正文页生效）",
          onClick: () => {
            ui.plotCardHidden = !ui.plotCardHidden;
          },
        },
        format: {
          id: "format",
          label: "一键排版",
          icon: AlignLeft,
          title: "按当前缩进与段间空行设置规范排版当前文档（支持 Ctrl+Z 撤销）",
          disabled: !(isChapterDoc.value || canFormatDoc),
          onClick: () => options.onFormatDoc?.(),
        },
        ...extra,
      };
    },
  );

  const toolMetas = computed<AssistQuickToolMeta[]>(() =>
    extractQuickToolMetas(toolRegistry.value),
  );

  const visibleTools = computed<AssistQuickToolItem[]>(() =>
    filterAndOrderQuickTools(toolRegistry.value, ui.quickToolOrder, ui.hiddenQuickTools),
  );

  return {
    isChapterDoc,
    isOutlineDoc,
    isNoteDoc,
    isWritableTextDoc,
    docWordLabel,
    docWordCount,
    appearancesTitle,
    mentionedEntities,
    todayMinutes,
    handleQuickCopyChapter,
    toolMetas,
    visibleTools,
  };
}
