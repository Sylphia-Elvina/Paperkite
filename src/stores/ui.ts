import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import type { PrivacyFocusScope } from "@/editor/privacyMode";
import type { OutlineScope } from "@/types/models";
import {
  DEFAULT_NUMBERING_CONFIG,
  type CatalogNumberingConfig,
} from "@/utils/numbering";

export type { PrivacyFocusScope };

export type DayThemeMode = "light" | "paper";
export type ThemeMode = DayThemeMode | "dark";
export type AppSurface = "lobby" | "book";
export type LobbyTab = "books" | "stats" | "me";
export type MeSubpage =
  | "root"
  | "settings"
  | "settings-appearance"
  | "settings-editor"
  | "settings-numbering"
  | "settings-storage"
  | "about";
export type BookLeftTool = "catalog" | "entities" | "outlines" | "notes" | "search";
export type BookRightTab = "general" | "appearances" | "appearance";
export type BookSortMode = "manual" | "updated";
export type FontPreset = "sans" | "serif" | "kai";
export type QuickToolId =
  | "copy"
  | "snapshots"
  | "pure"
  | "privacy"
  | "plot"
  | "transfer"
  | "focus"
  | "search"
  | "format"
  | "theme"
  | "trash";
export type MobileBottomSheetSubpage = "root" | "privacy";
export type MobileBookTab = "book" | "entities" | "outlines" | "notes";
export type MobileBookPage = "hub" | "chapter" | "detail" | "search";
export type NavTransitionDirection = "forward" | "back" | "none";
export type OutlineGroupTab = "book" | "volume" | "chapter";

export interface BookSidebarViewState {
  outlineGroup: OutlineGroupTab;
  outlineCollapsedVolumeIds: string[];
  entityTagGroup: string;
  entityFilterText: string;
  noteTagGroup: string;
  noteFilterText: string;
}

export type MobileLeftDetail =
  | { kind: "entity"; id: string }
  | { kind: "entity-appearances"; id: string; name: string }
  | { kind: "outline"; scope: OutlineScope; scopeKey: string; title: string }
  | { kind: "note"; id: string };

export interface MobileEntityPreview {
  entityId: string;
  term: string;
}

export const DEFAULT_MOBILE_PUNCTUATIONS: string[] = [
  "“”",
  "，",
  "。",
  "……",
  "——",
  "（）",
  "《》",
  "：",
  "！",
  "？",
  "、",
  "；",
];

const PAIRED_SNIPPETS = new Set(["“”", "‘’", "（）", "《》", "「」", "『』", "【】", '""', "()", "[]"]);

export function punctuationCursorOffset(snippet: string): number {
  if (PAIRED_SNIPPETS.has(snippet) && snippet.length === 2) {
    return 1;
  }
  return 0;
}

export interface TypographySettings {
  fontPreset: FontPreset;
  fontSize: number;
  lineHeight: number;
  paragraphSpacing: number;
  maxWidth: number;
  firstLineIndent: boolean;
  paragraphBlankLine: boolean;
}

export interface PrivacyModeSettings {
  enabled: boolean;
  fadeEnabled: boolean;
  fadeIntensity: number;
  blurEnabled: boolean;
  blurIntensity: number;
  focusScope: PrivacyFocusScope;
}

export const DEFAULT_PRIVACY_SETTINGS: PrivacyModeSettings = {
  enabled: false,
  fadeEnabled: true,
  fadeIntensity: 75,
  blurEnabled: false,
  blurIntensity: 55,
  focusScope: "visual-line",
};

export const DEFAULT_QUICK_TOOL_ORDER: QuickToolId[] = [
  "copy",
  "snapshots",
  "pure",
  "privacy",
  "plot",
  "transfer",
  "focus",
  "search",
  "format",
  "theme",
  "trash",
];

const VALID_QUICK_TOOLS = new Set<QuickToolId>(DEFAULT_QUICK_TOOL_ORDER);

const STORAGE_THEME_KEY = "paperkite.ui.theme";
const STORAGE_DAY_THEME_KEY = "paperkite.ui.dayTheme";
const STORAGE_TYPOGRAPHY_KEY = "paperkite.ui.typography";
const STORAGE_TYPOGRAPHY_VERSION_KEY = "paperkite.ui.typographyVersion";
const CURRENT_TYPOGRAPHY_VERSION = 2;
const STORAGE_PLOT_COLLAPSED_KEY = "paperkite.ui.plotCardCollapsed";
const STORAGE_PLOT_HIDDEN_KEY = "paperkite.ui.plotCardHidden";
const STORAGE_PLOT_PINNED_KEY = "paperkite.ui.plotCardPinned";
const STORAGE_BOOK_SORT_KEY = "paperkite.ui.bookSortMode";
const STORAGE_NUMBERING_KEY = "paperkite.ui.numbering";
const STORAGE_PUNCTUATIONS_KEY = "paperkite.ui.mobilePunctuations";
const STORAGE_QUICK_TOOLS_ORDER_KEY = "paperkite.ui.quickToolsOrder";
const STORAGE_QUICK_TOOLS_HIDDEN_KEY = "paperkite.ui.quickToolsHidden";
const STORAGE_PURE_MODE_KEY = "paperkite.ui.pureMode";
const STORAGE_PRIVACY_KEY = "paperkite.ui.privacyMode";

const DEFAULT_TYPOGRAPHY: TypographySettings = {
  fontPreset: "sans",
  fontSize: 16,
  lineHeight: 1.75,
  paragraphSpacing: 0.1,
  maxWidth: 720,
  firstLineIndent: true,
  paragraphBlankLine: true,
};

function loadDayTheme(): DayThemeMode {
  try {
    const saved = localStorage.getItem(STORAGE_DAY_THEME_KEY);
    if (saved === "light" || saved === "paper") return saved;
  } catch {
    // Ignore storage access failures
  }
  return "light";
}

function loadTheme(fallbackDay: DayThemeMode): ThemeMode {
  try {
    const saved = localStorage.getItem(STORAGE_THEME_KEY);
    if (saved === "light" || saved === "paper" || saved === "dark") return saved;
  } catch {
    // Ignore storage access failures
  }
  return fallbackDay;
}

function loadTypography(): TypographySettings {
  try {
    const raw = localStorage.getItem(STORAGE_TYPOGRAPHY_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<TypographySettings>;
      const merged: TypographySettings = { ...DEFAULT_TYPOGRAPHY, ...parsed };
      const savedVersion = Number(localStorage.getItem(STORAGE_TYPOGRAPHY_VERSION_KEY) ?? "0");
      if (savedVersion < CURRENT_TYPOGRAPHY_VERSION) {
        // Smoothly migrate legacy defaults when introducing blank-line paragraph separation
        if (parsed.paragraphBlankLine === undefined) {
          if (parsed.lineHeight === 1.9) {
            merged.lineHeight = DEFAULT_TYPOGRAPHY.lineHeight;
          }
          if (parsed.paragraphSpacing === 0.9) {
            merged.paragraphSpacing = DEFAULT_TYPOGRAPHY.paragraphSpacing;
          }
        }
        if (parsed.paragraphSpacing === 0.2) {
          merged.paragraphSpacing = DEFAULT_TYPOGRAPHY.paragraphSpacing;
        }
        try {
          localStorage.setItem(STORAGE_TYPOGRAPHY_VERSION_KEY, String(CURRENT_TYPOGRAPHY_VERSION));
        } catch {
          // Ignore storage failures
        }
      }
      return merged;
    }
    localStorage.setItem(STORAGE_TYPOGRAPHY_VERSION_KEY, String(CURRENT_TYPOGRAPHY_VERSION));
  } catch {
    // Ignore malformed saved settings
  }
  return { ...DEFAULT_TYPOGRAPHY };
}

function loadQuickToolOrder(): QuickToolId[] {
  try {
    const raw = localStorage.getItem(STORAGE_QUICK_TOOLS_ORDER_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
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
    }
  } catch {
    // Ignore
  }
  return [...DEFAULT_QUICK_TOOL_ORDER];
}

function loadHiddenQuickTools(): QuickToolId[] {
  try {
    const raw = localStorage.getItem(STORAGE_QUICK_TOOLS_HIDDEN_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed)) {
        return Array.from(
          new Set(parsed.filter((item): item is QuickToolId => VALID_QUICK_TOOLS.has(item as QuickToolId))),
        );
      }
    }
  } catch {
    // Ignore
  }
  return [];
}

function loadBool(key: string, fallback: boolean): boolean {
  try {
    const raw = localStorage.getItem(key);
    if (raw === "true") return true;
    if (raw === "false") return false;
  } catch {
    // Ignore
  }
  return fallback;
}

function loadBookSort(): BookSortMode {
  try {
    const raw = localStorage.getItem(STORAGE_BOOK_SORT_KEY);
    if (raw === "manual" || raw === "updated") return raw;
  } catch {
    // Ignore
  }
  return "manual";
}

function loadNumbering(): CatalogNumberingConfig {
  try {
    const raw = localStorage.getItem(STORAGE_NUMBERING_KEY);
    if (raw) {
      return { ...DEFAULT_NUMBERING_CONFIG, ...JSON.parse(raw) };
    }
  } catch {
    // Ignore malformed settings
  }
  return { ...DEFAULT_NUMBERING_CONFIG };
}

function loadPunctuations(): string[] {
  try {
    const raw = localStorage.getItem(STORAGE_PUNCTUATIONS_KEY);
    if (raw) {
      const parsed = JSON.parse(raw);
      if (Array.isArray(parsed) && parsed.length > 0) {
        const clean = parsed
          .map((item) => String(item).trim())
          .filter((item) => item.length > 0 && item.length <= 6);
        if (clean.length > 0) return clean;
      }
    }
  } catch {
    // Ignore malformed saved settings
  }
  return [...DEFAULT_MOBILE_PUNCTUATIONS];
}

function clampPrivacyIntensity(value: unknown, fallback: number): number {
  const num = Number(value);
  if (!Number.isFinite(num)) return fallback;
  return Math.max(1, Math.min(100, Math.round(num)));
}

const VALID_PRIVACY_SCOPES = new Set<PrivacyFocusScope>([
  "visual-line",
  "visual-line-prev",
  "sentence",
  "paragraph",
]);

function loadPrivacySettings(): PrivacyModeSettings {
  try {
    const raw = localStorage.getItem(STORAGE_PRIVACY_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as Partial<PrivacyModeSettings>;
      const fadeEnabled =
        typeof parsed.fadeEnabled === "boolean"
          ? parsed.fadeEnabled
          : DEFAULT_PRIVACY_SETTINGS.fadeEnabled;
      const blurEnabled =
        typeof parsed.blurEnabled === "boolean"
          ? parsed.blurEnabled
          : DEFAULT_PRIVACY_SETTINGS.blurEnabled;
      const enabled = Boolean(parsed.enabled) && (fadeEnabled || blurEnabled);
      const focusScope = VALID_PRIVACY_SCOPES.has(parsed.focusScope as PrivacyFocusScope)
        ? (parsed.focusScope as PrivacyFocusScope)
        : DEFAULT_PRIVACY_SETTINGS.focusScope;
      return {
        enabled,
        fadeEnabled,
        fadeIntensity: clampPrivacyIntensity(
          parsed.fadeIntensity,
          DEFAULT_PRIVACY_SETTINGS.fadeIntensity,
        ),
        blurEnabled,
        blurIntensity: clampPrivacyIntensity(
          parsed.blurIntensity,
          DEFAULT_PRIVACY_SETTINGS.blurIntensity,
        ),
        focusScope,
      };
    }
  } catch {
    // Ignore malformed saved settings
  }
  return { ...DEFAULT_PRIVACY_SETTINGS };
}

function applyPrivacyToDom(settings: PrivacyModeSettings) {
  if (typeof document === "undefined") return;
  const root = document.documentElement.style;
  const fadeT = clampPrivacyIntensity(settings.fadeIntensity, 75) / 100;
  const blurT = clampPrivacyIntensity(settings.blurIntensity, 55) / 100;

  const dimMix = Math.round((34 - fadeT * 29) * 10) / 10;
  const focusMix = Math.round((78 - fadeT * 48) * 10) / 10;
  const caretMix = Math.max(18, Math.round(focusMix * 0.85));

  root.setProperty("--privacy-dim-mix", `${dimMix}%`);
  root.setProperty("--privacy-focus-mix", `${focusMix}%`);
  root.setProperty(
    "--privacy-dim-color",
    settings.fadeEnabled
      ? `color-mix(in srgb, var(--text-primary) ${dimMix}%, var(--bg-canvas))`
      : "var(--text-primary)",
  );
  root.setProperty(
    "--privacy-focus-color",
    settings.fadeEnabled
      ? `color-mix(in srgb, var(--text-primary) ${focusMix}%, var(--bg-canvas))`
      : "var(--text-primary)",
  );
  root.setProperty(
    "--privacy-caret-color",
    settings.fadeEnabled
      ? `color-mix(in srgb, var(--accent) ${caretMix}%, var(--bg-canvas))`
      : "var(--accent)",
  );
  root.setProperty(
    "--privacy-selection-bg",
    settings.fadeEnabled
      ? "color-mix(in srgb, var(--accent) 12%, var(--bg-canvas))"
      : "var(--accent-soft)",
  );
  root.setProperty(
    "--privacy-dim-blur",
    settings.blurEnabled ? `${(1.2 + blurT * 5.3).toFixed(2)}px` : "0px",
  );
  root.setProperty(
    "--privacy-dim-opacity",
    settings.blurEnabled && !settings.fadeEnabled ? (0.82 - blurT * 0.26).toFixed(2) : "1",
  );
  root.setProperty(
    "--privacy-dim-fallback-opacity",
    settings.fadeEnabled ? (dimMix / 100).toFixed(2) : "1",
  );
}

function applyThemeToDom(mode: ThemeMode) {
  document.documentElement.dataset.theme = mode;
}

function applyTypographyToDom(settings: TypographySettings) {
  const root = document.documentElement.style;
  const fontMap: Record<FontPreset, string> = {
    sans: "var(--font-sans)",
    serif: "var(--font-serif)",
    kai: "var(--font-kai)",
  };
  root.setProperty("--editor-font-family", fontMap[settings.fontPreset]);
  root.setProperty("--editor-font-size", `${settings.fontSize}px`);
  root.setProperty("--editor-line-height", String(settings.lineHeight));
  root.setProperty("--editor-paragraph-spacing", `${settings.paragraphSpacing}em`);
  root.setProperty("--editor-max-width", `${settings.maxWidth}px`);
}

export const useUiStore = defineStore("ui", () => {
  const preferredDayTheme = ref<DayThemeMode>(loadDayTheme());
  const theme = ref<ThemeMode>(loadTheme(preferredDayTheme.value));

  const surface = ref<AppSurface>("lobby");
  const lobbyTab = ref<LobbyTab>("books");
  const meSubpage = ref<MeSubpage>("root");
  const bookLeftTool = ref<BookLeftTool>("catalog");
  const leftSidebarOpen = ref(true);
  const bookRightTab = ref<BookRightTab>("general");
  const rightSidebarOpen = ref(true);
  const plotCardCollapsed = ref(loadBool(STORAGE_PLOT_COLLAPSED_KEY, false));
  const plotCardHidden = ref(loadBool(STORAGE_PLOT_HIDDEN_KEY, false));
  const plotCardPinned = ref(loadBool(STORAGE_PLOT_PINNED_KEY, false));
  const bookSortMode = ref<BookSortMode>(loadBookSort());

  const focusMode = ref(false);
  const pureMode = ref(loadBool(STORAGE_PURE_MODE_KEY, false));
  const privacy = ref<PrivacyModeSettings>(loadPrivacySettings());
  const isPrivacyActive = computed(
    () => privacy.value.enabled && (privacy.value.fadeEnabled || privacy.value.blurEnabled),
  );
  const typography = ref<TypographySettings>(loadTypography());
  const numbering = ref<CatalogNumberingConfig>(loadNumbering());
  const mobilePunctuations = ref<string[]>(loadPunctuations());
  const quickToolOrder = ref<QuickToolId[]>(loadQuickToolOrder());
  const hiddenQuickTools = ref<QuickToolId[]>(loadHiddenQuickTools());

  // Responsive mobile layout detection (<768px uses phone layout; tablets/landscape keep desktop)
  const isMobileViewport = ref(
    typeof window !== "undefined" ? window.innerWidth < 768 : false,
  );
  if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
    const mq = window.matchMedia("(max-width: 767px)");
    isMobileViewport.value = mq.matches;
    const onChange = (e: MediaQueryListEvent) => {
      isMobileViewport.value = e.matches;
    };
    if (typeof mq.addEventListener === "function") {
      mq.addEventListener("change", onChange);
    } else if (typeof mq.addListener === "function") {
      mq.addListener(onChange);
    }
  }

  // Mobile navigation & book workspace state
  const navDirection = ref<NavTransitionDirection>("none");
  const mobileBookTab = ref<MobileBookTab>("book");
  const mobileBookPage = ref<MobileBookPage>("hub");
  const mobileBookPageDirection = ref<NavTransitionDirection>("none");
  const mobileBookDetail = ref<MobileLeftDetail | null>(null);
  const mobileChapterReturnDetail = ref<MobileLeftDetail | null>(null);

  // Mobile chapter editor drawer & bottom sheet state
  const mobileLeftDrawerOpen = ref(false);
  const mobileLeftDetail = ref<MobileLeftDetail | null>(null);
  const mobileBottomSheetOpen = ref(false);
  const mobileBottomSheetSubpage = ref<MobileBottomSheetSubpage>("root");
  const mobileBottomSheetHeightVh = ref(54);
  const mobileEntityPreview = ref<MobileEntityPreview | null>(null);

  // Persistent per-book sidebar view state (survives mobile page transitions & tab switches)
  const bookSidebarStates = ref<Record<string, BookSidebarViewState>>({});

  function ensureBookSidebarState(bookId: string): BookSidebarViewState {
    let state = bookSidebarStates.value[bookId];
    if (!state) {
      state = {
        outlineGroup: "book",
        outlineCollapsedVolumeIds: [],
        entityTagGroup: "__all__",
        entityFilterText: "",
        noteTagGroup: "__all__",
        noteFilterText: "",
      };
      bookSidebarStates.value[bookId] = state;
    }
    return state;
  }

  function getBookSidebarState(bookId: string | null | undefined): BookSidebarViewState {
    if (!bookId) {
      return {
        outlineGroup: "book",
        outlineCollapsedVolumeIds: [],
        entityTagGroup: "__all__",
        entityFilterText: "",
        noteTagGroup: "__all__",
        noteFilterText: "",
      };
    }
    return ensureBookSidebarState(bookId);
  }

  function setOutlineGroup(bookId: string, tab: OutlineGroupTab) {
    ensureBookSidebarState(bookId).outlineGroup = tab;
  }

  function isOutlineVolumeCollapsed(bookId: string | null | undefined, volumeId: string): boolean {
    if (!bookId) return false;
    return ensureBookSidebarState(bookId).outlineCollapsedVolumeIds.includes(volumeId);
  }

  function toggleOutlineVolumeCollapse(bookId: string, volumeId: string) {
    const list = ensureBookSidebarState(bookId).outlineCollapsedVolumeIds;
    const idx = list.indexOf(volumeId);
    if (idx >= 0) {
      list.splice(idx, 1);
    } else {
      list.push(volumeId);
    }
  }

  function expandOutlineVolume(bookId: string, volumeId: string) {
    const list = ensureBookSidebarState(bookId).outlineCollapsedVolumeIds;
    const idx = list.indexOf(volumeId);
    if (idx >= 0) {
      list.splice(idx, 1);
    }
  }

  function setEntityTagGroup(bookId: string, tag: string) {
    ensureBookSidebarState(bookId).entityTagGroup = tag;
  }

  function setEntityFilterText(bookId: string, text: string) {
    ensureBookSidebarState(bookId).entityFilterText = text;
  }

  function setNoteTagGroup(bookId: string, tag: string) {
    ensureBookSidebarState(bookId).noteTagGroup = tag;
  }

  function setNoteFilterText(bookId: string, text: string) {
    ensureBookSidebarState(bookId).noteFilterText = text;
  }

  const isDark = computed(() => theme.value === "dark");

  applyThemeToDom(theme.value);
  applyTypographyToDom(typography.value);
  applyPrivacyToDom(privacy.value);

  watch(theme, (next) => {
    applyThemeToDom(next);
    if (next === "light" || next === "paper") {
      preferredDayTheme.value = next;
    }
    try {
      localStorage.setItem(STORAGE_THEME_KEY, next);
    } catch {
      // Ignore storage failures
    }
  });

  watch(preferredDayTheme, (next) => {
    try {
      localStorage.setItem(STORAGE_DAY_THEME_KEY, next);
    } catch {
      // Ignore storage failures
    }
  });

  watch(plotCardCollapsed, (next) => {
    try {
      localStorage.setItem(STORAGE_PLOT_COLLAPSED_KEY, String(next));
    } catch {
      // Ignore
    }
  });

  watch(plotCardHidden, (next) => {
    try {
      localStorage.setItem(STORAGE_PLOT_HIDDEN_KEY, String(next));
    } catch {
      // Ignore
    }
  });

  watch(plotCardPinned, (next) => {
    try {
      localStorage.setItem(STORAGE_PLOT_PINNED_KEY, String(next));
    } catch {
      // Ignore
    }
  });

  watch(bookSortMode, (next) => {
    try {
      localStorage.setItem(STORAGE_BOOK_SORT_KEY, next);
    } catch {
      // Ignore
    }
  });

  watch(pureMode, (next) => {
    try {
      localStorage.setItem(STORAGE_PURE_MODE_KEY, String(next));
    } catch {
      // Ignore storage failures
    }
  });

  watch(
    privacy,
    (next) => {
      applyPrivacyToDom(next);
      try {
        localStorage.setItem(STORAGE_PRIVACY_KEY, JSON.stringify(next));
      } catch {
        // Ignore storage failures
      }
    },
    { deep: true },
  );

  watch(
    typography,
    (next) => {
      applyTypographyToDom(next);
      try {
        localStorage.setItem(STORAGE_TYPOGRAPHY_KEY, JSON.stringify(next));
      } catch {
        // Ignore storage failures
      }
    },
    { deep: true },
  );

  watch(
    numbering,
    (next) => {
      try {
        localStorage.setItem(STORAGE_NUMBERING_KEY, JSON.stringify(next));
      } catch {
        // Ignore storage failures
      }
    },
    { deep: true },
  );

  watch(
    mobilePunctuations,
    (next) => {
      try {
        localStorage.setItem(STORAGE_PUNCTUATIONS_KEY, JSON.stringify(next));
      } catch {
        // Ignore storage failures
      }
    },
    { deep: true },
  );

  watch(
    quickToolOrder,
    (next) => {
      try {
        localStorage.setItem(STORAGE_QUICK_TOOLS_ORDER_KEY, JSON.stringify(next));
      } catch {
        // Ignore storage failures
      }
    },
    { deep: true },
  );

  watch(
    hiddenQuickTools,
    (next) => {
      try {
        localStorage.setItem(STORAGE_QUICK_TOOLS_HIDDEN_KEY, JSON.stringify(next));
      } catch {
        // Ignore storage failures
      }
    },
    { deep: true },
  );

  function toggleTheme() {
    if (theme.value === "dark") {
      theme.value = preferredDayTheme.value;
    } else {
      theme.value = "dark";
    }
  }

  function setDayTheme(mode: DayThemeMode) {
    preferredDayTheme.value = mode;
    if (theme.value !== "dark") {
      theme.value = mode;
    }
  }

  function setTheme(mode: ThemeMode) {
    if (mode !== "dark") {
      preferredDayTheme.value = mode;
    }
    theme.value = mode;
  }

  function selectLeftTool(tool: BookLeftTool) {
    if (bookLeftTool.value === tool && leftSidebarOpen.value) {
      leftSidebarOpen.value = false;
    } else {
      bookLeftTool.value = tool;
      leftSidebarOpen.value = true;
    }
  }

  function selectRightTab(tab: BookRightTab) {
    if (bookRightTab.value === tab && rightSidebarOpen.value) {
      rightSidebarOpen.value = false;
    } else {
      bookRightTab.value = tab;
      rightSidebarOpen.value = true;
    }
  }

  watch(lobbyTab, (next) => {
    if (next !== "me") {
      meSubpage.value = "root";
    }
  });

  function goBackMeSubpage(): boolean {
    if (meSubpage.value.startsWith("settings-")) {
      meSubpage.value = "settings";
      return true;
    }
    if (meSubpage.value !== "root") {
      meSubpage.value = "root";
      return true;
    }
    return false;
  }

  function toggleFocusMode() {
    focusMode.value = !focusMode.value;
  }

  function setPrivacyEnabled(enabled: boolean) {
    if (enabled && !privacy.value.fadeEnabled && !privacy.value.blurEnabled) {
      privacy.value.fadeEnabled = true;
    }
    privacy.value.enabled = enabled;
  }

  function setPrivacyFadeEnabled(enabled: boolean) {
    privacy.value.fadeEnabled = enabled;
    if (!enabled && !privacy.value.blurEnabled && privacy.value.enabled) {
      privacy.value.enabled = false;
    }
  }

  function setPrivacyBlurEnabled(enabled: boolean) {
    privacy.value.blurEnabled = enabled;
    if (!enabled && !privacy.value.fadeEnabled && privacy.value.enabled) {
      privacy.value.enabled = false;
    }
  }

  function resetPrivacySettings() {
    const keepEnabled = privacy.value.enabled;
    privacy.value = {
      ...DEFAULT_PRIVACY_SETTINGS,
      enabled: keepEnabled,
    };
  }

  function resetTypography() {
    typography.value = { ...DEFAULT_TYPOGRAPHY };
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

  function enterMobileBookHub() {
    mobileLeftDrawerOpen.value = false;
    mobileLeftDetail.value = null;
    mobileBottomSheetOpen.value = false;
    mobileEntityPreview.value = null;
    mobileBookTab.value = "book";
    mobileBookPage.value = "hub";
    mobileBookPageDirection.value = "none";
    mobileBookDetail.value = null;
    mobileChapterReturnDetail.value = null;
    navDirection.value = "forward";
    surface.value = "book";
  }

  function leaveMobileBookToLobby() {
    mobileLeftDrawerOpen.value = false;
    mobileLeftDetail.value = null;
    mobileBottomSheetOpen.value = false;
    mobileEntityPreview.value = null;
    mobileBookPageDirection.value = "none";
    mobileBookDetail.value = null;
    mobileChapterReturnDetail.value = null;
    navDirection.value = "back";
    surface.value = "lobby";
  }

  function openMobileChapterPage(returnToDetail: MobileLeftDetail | null = null) {
    mobileLeftDrawerOpen.value = false;
    mobileLeftDetail.value = null;
    mobileBottomSheetOpen.value = false;
    mobileEntityPreview.value = null;
    mobileChapterReturnDetail.value = returnToDetail;
    mobileBookPageDirection.value = "forward";
    mobileBookPage.value = "chapter";
  }

  function openMobileDetailPage(detail: MobileLeftDetail) {
    mobileLeftDrawerOpen.value = false;
    mobileLeftDetail.value = null;
    mobileBottomSheetOpen.value = false;
    mobileEntityPreview.value = null;
    mobileBookDetail.value = detail;
    mobileBookPageDirection.value = "forward";
    mobileBookPage.value = "detail";
  }

  function openMobileBookSearchPage() {
    mobileLeftDrawerOpen.value = false;
    mobileLeftDetail.value = null;
    mobileBottomSheetOpen.value = false;
    mobileEntityPreview.value = null;
    mobileBookPageDirection.value = "forward";
    mobileBookPage.value = "search";
  }

  function backToMobileBookHub() {
    mobileLeftDrawerOpen.value = false;
    mobileLeftDetail.value = null;
    mobileBottomSheetOpen.value = false;
    mobileEntityPreview.value = null;
    mobileBookPageDirection.value = "back";
    mobileBookPage.value = "hub";
    mobileBookDetail.value = null;
    mobileChapterReturnDetail.value = null;
  }

  function backFromMobileChapter() {
    const returnDetail = mobileChapterReturnDetail.value;
    mobileLeftDrawerOpen.value = false;
    mobileLeftDetail.value = null;
    mobileBottomSheetOpen.value = false;
    mobileEntityPreview.value = null;
    mobileChapterReturnDetail.value = null;
    mobileBookPageDirection.value = "back";
    if (returnDetail) {
      mobileBookDetail.value = returnDetail;
      mobileBookPage.value = "detail";
    } else {
      mobileBookDetail.value = null;
      mobileBookPage.value = "hub";
    }
  }

  function backFromMobileDetail() {
    if (mobileBookDetail.value?.kind === "entity-appearances") {
      mobileBookPageDirection.value = "back";
      mobileBookDetail.value = { kind: "entity", id: mobileBookDetail.value.id };
      return;
    }
    backToMobileBookHub();
  }

  function openMobileLeftDrawer(tool?: BookLeftTool) {
    if (tool) {
      bookLeftTool.value = tool;
    }
    mobileBottomSheetOpen.value = false;
    mobileEntityPreview.value = null;
    mobileLeftDrawerOpen.value = true;
  }

  function closeMobileLeftDrawer() {
    mobileLeftDrawerOpen.value = false;
    mobileLeftDetail.value = null;
  }

  function openMobileLeftDetail(detail: MobileLeftDetail) {
    mobileBottomSheetOpen.value = false;
    mobileEntityPreview.value = null;
    if (detail.kind === "entity" || detail.kind === "entity-appearances") {
      bookLeftTool.value = "entities";
    } else if (detail.kind === "outline") {
      bookLeftTool.value = "outlines";
    } else if (detail.kind === "note") {
      bookLeftTool.value = "notes";
    }
    mobileLeftDrawerOpen.value = true;
    mobileLeftDetail.value = detail;
  }

  function backFromMobileLeftDetail() {
    if (mobileLeftDetail.value?.kind === "entity-appearances") {
      mobileLeftDetail.value = { kind: "entity", id: mobileLeftDetail.value.id };
      return;
    }
    mobileLeftDetail.value = null;
  }

  function openMobileBottomSheet(tab?: BookRightTab) {
    if (tab) {
      bookRightTab.value = tab;
    }
    mobileBottomSheetSubpage.value = "root";
    mobileLeftDrawerOpen.value = false;
    mobileEntityPreview.value = null;
    mobileBottomSheetOpen.value = true;
  }

  function closeMobileBottomSheet() {
    mobileBottomSheetOpen.value = false;
    mobileBottomSheetSubpage.value = "root";
  }

  function openMobileEntityPreview(payload: MobileEntityPreview) {
    mobileBottomSheetOpen.value = false;
    mobileLeftDrawerOpen.value = false;
    mobileEntityPreview.value = payload;
  }

  function closeMobileEntityPreview() {
    mobileEntityPreview.value = null;
  }

  // One-shot flag so a newly created entity opens directly in edit mode
  const pendingEditEntityId = ref<string | null>(null);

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
    theme,
    preferredDayTheme,
    isDark,
    isMobileViewport,
    surface,
    lobbyTab,
    meSubpage,
    bookLeftTool,
    leftSidebarOpen,
    bookRightTab,
    rightSidebarOpen,
    plotCardCollapsed,
    plotCardHidden,
    plotCardPinned,
    bookSortMode,
    focusMode,
    pureMode,
    privacy,
    isPrivacyActive,
    typography,
    numbering,
    mobilePunctuations,
    quickToolOrder,
    hiddenQuickTools,
    navDirection,
    mobileBookTab,
    mobileBookPage,
    mobileBookPageDirection,
    mobileBookDetail,
    mobileLeftDrawerOpen,
    mobileLeftDetail,
    mobileBottomSheetOpen,
    mobileBottomSheetSubpage,
    mobileBottomSheetHeightVh,
    mobileEntityPreview,
    toggleTheme,
    setDayTheme,
    setTheme,
    selectLeftTool,
    selectRightTab,
    goBackMeSubpage,
    toggleFocusMode,
    setPrivacyEnabled,
    setPrivacyFadeEnabled,
    setPrivacyBlurEnabled,
    resetPrivacySettings,
    resetTypography,
    resetMobilePunctuations,
    toggleQuickToolVisibility,
    moveQuickTool,
    reorderQuickTools,
    resetQuickTools,
    enterMobileBookHub,
    leaveMobileBookToLobby,
    openMobileChapterPage,
    openMobileDetailPage,
    openMobileBookSearchPage,
    backToMobileBookHub,
    backFromMobileChapter,
    backFromMobileDetail,
    openMobileLeftDrawer,
    closeMobileLeftDrawer,
    bookSidebarStates,
    getBookSidebarState,
    setOutlineGroup,
    isOutlineVolumeCollapsed,
    toggleOutlineVolumeCollapse,
    expandOutlineVolume,
    setEntityTagGroup,
    setEntityFilterText,
    setNoteTagGroup,
    setNoteFilterText,
    openMobileLeftDetail,
    backFromMobileLeftDetail,
    openMobileBottomSheet,
    closeMobileBottomSheet,
    openMobileEntityPreview,
    closeMobileEntityPreview,
    markEntityOpenForEdit,
    consumePendingEditEntity,
  };
});
