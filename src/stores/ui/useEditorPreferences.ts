import { computed, ref, watch } from "vue";
import { DEFAULT_MOBILE_PUNCTUATIONS } from "@/utils/mobilePunctuation";
import {
  DEFAULT_NUMBERING_CONFIG,
  sanitizeNumberingConfig,
  type CatalogNumberingConfig,
} from "@/utils/numbering";
import {
  readStorageBool,
  readStorageJson,
  readStorageString,
  writeStorageJson,
  writeStorageString,
} from "./storage";

export type BookSortMode = "manual" | "updated";
export type QuickToolId =
  | "copy"
  | "snapshots"
  | "pure"
  | "privacy"
  | "plot"
  | "focus"
  | "search"
  | "format"
  | "theme";

export const DEFAULT_QUICK_TOOL_ORDER: QuickToolId[] = [
  "copy",
  "snapshots",
  "pure",
  "privacy",
  "plot",
  "focus",
  "search",
  "format",
  "theme",
];

const VALID_QUICK_TOOLS = new Set<QuickToolId>(DEFAULT_QUICK_TOOL_ORDER);

export const DEFAULT_AUTO_SAVE_DELAY_SECS = 2;
export const ALLOWED_AUTO_SAVE_DELAY_SECS = [1, 2, 3, 5] as const;
export type AutoSaveDelaySecs = (typeof ALLOWED_AUTO_SAVE_DELAY_SECS)[number];

const STORAGE_PLOT_COLLAPSED_KEY = "paperkite.ui.plotCardCollapsed";
const STORAGE_PLOT_HIDDEN_KEY = "paperkite.ui.plotCardHidden";
const STORAGE_PLOT_PINNED_KEY = "paperkite.ui.plotCardPinned";
const STORAGE_BOOK_SORT_KEY = "paperkite.ui.bookSortMode";
const STORAGE_NUMBERING_KEY = "paperkite.ui.numbering";
const STORAGE_PUNCTUATIONS_KEY = "paperkite.ui.mobilePunctuations";
const STORAGE_QUICK_TOOLS_ORDER_KEY = "paperkite.ui.quickToolsOrder";
const STORAGE_QUICK_TOOLS_HIDDEN_KEY = "paperkite.ui.quickToolsHidden";
const STORAGE_AUTO_SAVE_DELAY_SECS_KEY = "paperkite.ui.autoSaveDelaySecs";

export function sanitizeAutoSaveDelaySecs(raw: unknown): AutoSaveDelaySecs {
  const num = typeof raw === "number" ? raw : Number(raw);
  if (ALLOWED_AUTO_SAVE_DELAY_SECS.includes(num as AutoSaveDelaySecs)) {
    return num as AutoSaveDelaySecs;
  }
  return DEFAULT_AUTO_SAVE_DELAY_SECS;
}

function loadAutoSaveDelaySecs(): AutoSaveDelaySecs {
  const raw = readStorageString(STORAGE_AUTO_SAVE_DELAY_SECS_KEY);
  if (raw === null) return DEFAULT_AUTO_SAVE_DELAY_SECS;
  return sanitizeAutoSaveDelaySecs(raw);
}

function loadQuickToolOrder(): QuickToolId[] {
  const parsed = readStorageJson<unknown>(STORAGE_QUICK_TOOLS_ORDER_KEY);
  if (Array.isArray(parsed)) {
    const seen = new Set<QuickToolId>();
    const clean: QuickToolId[] = [];
    for (const item of parsed) {
      if (VALID_QUICK_TOOLS.has(item as QuickToolId) && !seen.has(item as QuickToolId)) {
        seen.add(item as QuickToolId);
        clean.push(item as QuickToolId);
      }
    }
    for (const id of DEFAULT_QUICK_TOOL_ORDER) {
      if (!seen.has(id)) clean.push(id);
    }
    return clean;
  }
  return [...DEFAULT_QUICK_TOOL_ORDER];
}

function loadHiddenQuickTools(): QuickToolId[] {
  const parsed = readStorageJson<unknown>(STORAGE_QUICK_TOOLS_HIDDEN_KEY);
  if (Array.isArray(parsed)) {
    return Array.from(
      new Set(
        parsed.filter((item): item is QuickToolId => VALID_QUICK_TOOLS.has(item as QuickToolId)),
      ),
    );
  }
  return [];
}

function loadBookSort(): BookSortMode {
  const raw = readStorageString(STORAGE_BOOK_SORT_KEY);
  if (raw === "manual" || raw === "updated") return raw;
  return "manual";
}

function loadNumbering(): CatalogNumberingConfig {
  const parsed = readStorageJson<unknown>(STORAGE_NUMBERING_KEY);
  return sanitizeNumberingConfig(parsed, DEFAULT_NUMBERING_CONFIG);
}

function loadPunctuations(): string[] {
  const parsed = readStorageJson<unknown>(STORAGE_PUNCTUATIONS_KEY);
  if (Array.isArray(parsed) && parsed.length > 0) {
    const clean = parsed
      .map((item) => String(item).trim())
      .filter((item) => item.length > 0 && item.length <= 6);
    if (clean.length > 0) return clean;
  }
  return [...DEFAULT_MOBILE_PUNCTUATIONS];
}

/**
 * Manages editor preferences, numbering, mobile punctuations, quick tools,
 * plot card display flags, bookshelf sorting, session focus mode, and one-shot entity edit intent.
 */
export function useEditorPreferences() {
  const plotCardCollapsed = ref(readStorageBool(STORAGE_PLOT_COLLAPSED_KEY, false));
  const plotCardHidden = ref(readStorageBool(STORAGE_PLOT_HIDDEN_KEY, false));
  const plotCardPinned = ref(readStorageBool(STORAGE_PLOT_PINNED_KEY, false));
  const bookSortMode = ref<BookSortMode>(loadBookSort());

  const focusMode = ref(false);
  const numbering = ref<CatalogNumberingConfig>(loadNumbering());
  const mobilePunctuations = ref<string[]>(loadPunctuations());
  const quickToolOrder = ref<QuickToolId[]>(loadQuickToolOrder());
  const hiddenQuickTools = ref<QuickToolId[]>(loadHiddenQuickTools());
  const autoSaveDelaySecs = ref<AutoSaveDelaySecs>(loadAutoSaveDelaySecs());
  const autoSaveDelayMs = computed(() => autoSaveDelaySecs.value * 1000);

  // One-shot flag so a newly created entity opens directly in edit mode
  const pendingEditEntityId = ref<string | null>(null);

  watch(autoSaveDelaySecs, (next) => {
    const clean = sanitizeAutoSaveDelaySecs(next);
    if (clean !== next) {
      autoSaveDelaySecs.value = clean;
      return;
    }
    writeStorageString(STORAGE_AUTO_SAVE_DELAY_SECS_KEY, String(clean));
  });

  watch(plotCardCollapsed, (next) => {
    writeStorageString(STORAGE_PLOT_COLLAPSED_KEY, String(next));
  });

  watch(plotCardHidden, (next) => {
    writeStorageString(STORAGE_PLOT_HIDDEN_KEY, String(next));
  });

  watch(plotCardPinned, (next) => {
    writeStorageString(STORAGE_PLOT_PINNED_KEY, String(next));
  });

  watch(bookSortMode, (next) => {
    writeStorageString(STORAGE_BOOK_SORT_KEY, next);
  });

  watch(
    numbering,
    (next) => {
      writeStorageJson(STORAGE_NUMBERING_KEY, next);
    },
    { deep: true },
  );

  watch(
    mobilePunctuations,
    (next) => {
      writeStorageJson(STORAGE_PUNCTUATIONS_KEY, next);
    },
    { deep: true },
  );

  watch(
    quickToolOrder,
    (next) => {
      writeStorageJson(STORAGE_QUICK_TOOLS_ORDER_KEY, next);
    },
    { deep: true },
  );

  watch(
    hiddenQuickTools,
    (next) => {
      writeStorageJson(STORAGE_QUICK_TOOLS_HIDDEN_KEY, next);
    },
    { deep: true },
  );

  function toggleFocusMode() {
    focusMode.value = !focusMode.value;
  }

  function resetMobilePunctuations() {
    mobilePunctuations.value = [...DEFAULT_MOBILE_PUNCTUATIONS];
  }

  function toggleQuickToolVisibility(id: QuickToolId) {
    if (hiddenQuickTools.value.includes(id)) {
      hiddenQuickTools.value = hiddenQuickTools.value.filter((item) => item !== id);
    } else {
      hiddenQuickTools.value = [...hiddenQuickTools.value, id];
    }
  }

  function moveQuickTool(id: QuickToolId, delta: -1 | 1, availableIds: QuickToolId[]) {
    const allowed = new Set(availableIds);
    const visibleOrder = quickToolOrder.value.filter((item) => allowed.has(item));
    const idx = visibleOrder.indexOf(id);
    const targetIdx = idx + delta;
    if (idx === -1 || targetIdx < 0 || targetIdx >= visibleOrder.length) return;
    const swapTargetId = visibleOrder[targetIdx];
    const next = [...quickToolOrder.value];
    const posA = next.indexOf(id);
    const posB = next.indexOf(swapTargetId);
    if (posA === -1 || posB === -1) return;
    [next[posA], next[posB]] = [next[posB], next[posA]];
    quickToolOrder.value = next;
  }

  function reorderQuickTools(orderedSubsetIds: QuickToolId[]) {
    const subsetSet = new Set(orderedSubsetIds);
    const queue = [...orderedSubsetIds];
    const next: QuickToolId[] = [];
    for (const id of quickToolOrder.value) {
      if (subsetSet.has(id)) {
        const replacement = queue.shift();
        if (replacement) next.push(replacement);
      } else {
        next.push(id);
      }
    }
    for (const id of queue) {
      if (!next.includes(id)) next.push(id);
    }
    quickToolOrder.value = next;
  }

  function resetQuickTools() {
    quickToolOrder.value = [...DEFAULT_QUICK_TOOL_ORDER];
    hiddenQuickTools.value = [];
  }

  function markEntityOpenForEdit(entityId: string) {
    pendingEditEntityId.value = entityId;
  }

  function consumePendingEditEntity(entityId: string): boolean {
    if (pendingEditEntityId.value === entityId) {
      pendingEditEntityId.value = null;
      return true;
    }
    return false;
  }

  return {
    plotCardCollapsed,
    plotCardHidden,
    plotCardPinned,
    bookSortMode,
    focusMode,
    numbering,
    mobilePunctuations,
    quickToolOrder,
    hiddenQuickTools,
    autoSaveDelaySecs,
    autoSaveDelayMs,
    toggleFocusMode,
    resetMobilePunctuations,
    toggleQuickToolVisibility,
    moveQuickTool,
    reorderQuickTools,
    resetQuickTools,
    markEntityOpenForEdit,
    consumePendingEditEntity,
  };
}
