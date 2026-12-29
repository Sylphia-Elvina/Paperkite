import { computed, ref, watch } from "vue";
import {
  normalizeBlankLineMode,
  type DocumentFormatRule,
  type ParagraphBlankLineMode,
} from "@/editor/novelFormatting";
import {
  DEFAULT_PRIVACY_SETTINGS,
  VALID_PRIVACY_SCOPES,
  calcPrivacyFadeMix,
  clampPrivacyBlurIntensity,
  clampPrivacyFadeIntensity,
  migrateLegacyPrivacyFade,
  type PrivacyFocusScope,
  type PrivacyModeSettings,
} from "@/editor/privacyMode";
import { CUSTOM_FONT_FAMILY_NAME, useCustomFont } from "./useCustomFont";
import {
  readStorageBool,
  readStorageJson,
  readStorageString,
  writeStorageJson,
  writeStorageString,
} from "./storage";

export type DayThemeMode = "light" | "paper";
export type ThemeMode = DayThemeMode | "dark";
export type FontPreset = "sans" | "serif" | "kai" | "custom";
export type DocumentFormattingKind = "chapter" | "outline" | "note";
export type DocumentFormattingMap = Record<DocumentFormattingKind, DocumentFormatRule>;

export { CUSTOM_FONT_FAMILY_NAME };

export type { DocumentFormatRule, ParagraphBlankLineMode };

export interface TypographySettings {
  fontPreset: FontPreset;
  fontSize: number;
  lineHeight: number;
  paragraphSpacing: number;
  maxWidth: number;
  docFormatting: DocumentFormattingMap;
}

const STORAGE_THEME_KEY = "paperkite.ui.theme";
const STORAGE_DAY_THEME_KEY = "paperkite.ui.dayTheme";
const STORAGE_TYPOGRAPHY_KEY = "paperkite.ui.typography";
const STORAGE_TYPOGRAPHY_VERSION_KEY = "paperkite.ui.typographyVersion";
const CURRENT_TYPOGRAPHY_VERSION = 3;
const STORAGE_PURE_MODE_KEY = "paperkite.ui.pureMode";
const STORAGE_PRIVACY_KEY = "paperkite.ui.privacyMode";

export const TYPOGRAPHY_BOUNDS = {
  fontSize: { min: 13, max: 24 },
  lineHeight: { min: 1.4, max: 2.4 },
  paragraphSpacing: { min: 0, max: 2.0 },
  maxWidth: { min: 560, max: 960 },
} as const;

let kaiFontLoadPromise: Promise<unknown> | null = null;

function ensureKaiFontLoaded(): void {
  if (typeof document === "undefined" || kaiFontLoadPromise) return;
  kaiFontLoadPromise = import("lxgw-wenkai-screen-webfont/lxgwwenkaiscreen.css").catch(() => {
    kaiFontLoadPromise = null;
  });
}

export function clampTypographyNumber(
  value: unknown,
  min: number,
  max: number,
  fallback: number,
): number {
  if (typeof value !== "number" || !Number.isFinite(value)) {
    return fallback;
  }
  return Math.min(max, Math.max(min, value));
}

export const DEFAULT_DOC_FORMAT_RULE: DocumentFormatRule = {
  firstLineIndent: true,
  paragraphBlankLine: "single",
};

export function createDefaultDocFormatting(): DocumentFormattingMap {
  return {
    chapter: { ...DEFAULT_DOC_FORMAT_RULE },
    outline: { ...DEFAULT_DOC_FORMAT_RULE },
    note: { ...DEFAULT_DOC_FORMAT_RULE },
  };
}

export function formatBlankLineModeLabel(mode: ParagraphBlankLineMode): string {
  switch (mode) {
    case "none":
      return "不空行";
    case "single":
      return "空一行";
    case "multiple":
      return "空多行";
  }
}

function createDefaultTypography(): TypographySettings {
  return {
    fontPreset: "sans",
    fontSize: 16,
    lineHeight: 1.75,
    paragraphSpacing: 0.1,
    maxWidth: 720,
    docFormatting: createDefaultDocFormatting(),
  };
}

function sanitizeDocFormatRule(
  raw: Partial<DocumentFormatRule> | undefined,
  fallback: DocumentFormatRule = DEFAULT_DOC_FORMAT_RULE,
): DocumentFormatRule {
  return {
    firstLineIndent:
      typeof raw?.firstLineIndent === "boolean" ? raw.firstLineIndent : fallback.firstLineIndent,
    paragraphBlankLine: normalizeBlankLineMode(
      raw?.paragraphBlankLine ?? fallback.paragraphBlankLine,
    ),
  };
}

function loadDayTheme(): DayThemeMode {
  const saved = readStorageString(STORAGE_DAY_THEME_KEY);
  if (saved === "light" || saved === "paper") return saved;
  return "light";
}

function loadTheme(fallbackDay: DayThemeMode): ThemeMode {
  const saved = readStorageString(STORAGE_THEME_KEY);
  if (saved === "light" || saved === "paper" || saved === "dark") return saved;
  return fallbackDay;
}

interface LegacyTypographyStored extends Partial<TypographySettings> {
  firstLineIndent?: boolean;
  paragraphBlankLine?: boolean | ParagraphBlankLineMode;
}

function loadTypography(): TypographySettings {
  try {
    const raw = localStorage.getItem(STORAGE_TYPOGRAPHY_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as LegacyTypographyStored;
      const defaults = createDefaultTypography();
      const savedVersion = Number(localStorage.getItem(STORAGE_TYPOGRAPHY_VERSION_KEY) ?? "0");

      const legacyChapterFallback: DocumentFormatRule = {
        firstLineIndent:
          typeof parsed.firstLineIndent === "boolean"
            ? parsed.firstLineIndent
            : DEFAULT_DOC_FORMAT_RULE.firstLineIndent,
        paragraphBlankLine: normalizeBlankLineMode(
          parsed.paragraphBlankLine ?? DEFAULT_DOC_FORMAT_RULE.paragraphBlankLine,
        ),
      };

      const rawMap = parsed.docFormatting;
      const docFormatting: DocumentFormattingMap = {
        chapter: sanitizeDocFormatRule(rawMap?.chapter, legacyChapterFallback),
        outline: sanitizeDocFormatRule(rawMap?.outline, DEFAULT_DOC_FORMAT_RULE),
        note: sanitizeDocFormatRule(rawMap?.note, DEFAULT_DOC_FORMAT_RULE),
      };

      const merged: TypographySettings = {
        fontPreset:
          parsed.fontPreset === "sans" ||
          parsed.fontPreset === "serif" ||
          parsed.fontPreset === "kai" ||
          parsed.fontPreset === "custom"
            ? parsed.fontPreset
            : defaults.fontPreset,
        fontSize: clampTypographyNumber(
          parsed.fontSize,
          TYPOGRAPHY_BOUNDS.fontSize.min,
          TYPOGRAPHY_BOUNDS.fontSize.max,
          defaults.fontSize,
        ),
        lineHeight: clampTypographyNumber(
          parsed.lineHeight,
          TYPOGRAPHY_BOUNDS.lineHeight.min,
          TYPOGRAPHY_BOUNDS.lineHeight.max,
          defaults.lineHeight,
        ),
        paragraphSpacing: clampTypographyNumber(
          parsed.paragraphSpacing,
          TYPOGRAPHY_BOUNDS.paragraphSpacing.min,
          TYPOGRAPHY_BOUNDS.paragraphSpacing.max,
          defaults.paragraphSpacing,
        ),
        maxWidth: clampTypographyNumber(
          parsed.maxWidth,
          TYPOGRAPHY_BOUNDS.maxWidth.min,
          TYPOGRAPHY_BOUNDS.maxWidth.max,
          defaults.maxWidth,
        ),
        docFormatting,
      };

      if (savedVersion < 2) {
        if (parsed.paragraphBlankLine === undefined) {
          if (parsed.lineHeight === 1.9) {
            merged.lineHeight = defaults.lineHeight;
          }
          if (parsed.paragraphSpacing === 0.9) {
            merged.paragraphSpacing = defaults.paragraphSpacing;
          }
        }
        if (parsed.paragraphSpacing === 0.2) {
          merged.paragraphSpacing = defaults.paragraphSpacing;
        }
      }
      if (savedVersion < CURRENT_TYPOGRAPHY_VERSION) {
        writeStorageString(STORAGE_TYPOGRAPHY_VERSION_KEY, String(CURRENT_TYPOGRAPHY_VERSION));
        writeStorageJson(STORAGE_TYPOGRAPHY_KEY, merged);
      }
      return merged;
    }
    writeStorageString(STORAGE_TYPOGRAPHY_VERSION_KEY, String(CURRENT_TYPOGRAPHY_VERSION));
  } catch {
    // Ignore malformed saved settings
  }
  return createDefaultTypography();
}

function loadPrivacySettings(): PrivacyModeSettings {
  const parsed = readStorageJson<Partial<PrivacyModeSettings> & { fadeIntensity?: unknown }>(
    STORAGE_PRIVACY_KEY,
  );
  if (!parsed) {
    return { ...DEFAULT_PRIVACY_SETTINGS };
  }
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
  const migrated =
    parsed.focusFadeIntensity === undefined || parsed.dimFadeIntensity === undefined
      ? migrateLegacyPrivacyFade(parsed.fadeIntensity)
      : null;
  return {
    enabled,
    fadeEnabled,
    focusFadeIntensity: clampPrivacyFadeIntensity(
      parsed.focusFadeIntensity,
      migrated?.focusFadeIntensity ?? DEFAULT_PRIVACY_SETTINGS.focusFadeIntensity,
    ),
    dimFadeIntensity: clampPrivacyFadeIntensity(
      parsed.dimFadeIntensity,
      migrated?.dimFadeIntensity ?? DEFAULT_PRIVACY_SETTINGS.dimFadeIntensity,
    ),
    blurEnabled,
    blurIntensity: clampPrivacyBlurIntensity(
      parsed.blurIntensity,
      DEFAULT_PRIVACY_SETTINGS.blurIntensity,
    ),
    focusScope,
  };
}

function applyThemeToDom(mode: ThemeMode) {
  if (typeof document === "undefined") return;
  document.documentElement.dataset.theme = mode;
  if (typeof window !== "undefined") {
    const surfaceBridge = (
      window as unknown as {
        __paperkiteAndroidSurface?: { setTheme?: (theme: string) => void };
      }
    ).__paperkiteAndroidSurface;
    surfaceBridge?.setTheme?.(mode);
  }
}

function applyTypographyToDom(settings: TypographySettings) {
  if (settings.fontPreset === "kai") {
    ensureKaiFontLoaded();
  }
  if (typeof document === "undefined") return;
  const root = document.documentElement.style;
  const fontMap: Record<FontPreset, string> = {
    sans: "var(--font-sans)",
    serif: "var(--font-serif)",
    kai: "var(--font-kai)",
    custom: "var(--font-custom)",
  };
  root.setProperty("--editor-font-family", fontMap[settings.fontPreset]);
  root.setProperty("--editor-font-size", `${settings.fontSize}px`);
  root.setProperty("--editor-line-height", String(settings.lineHeight));
  root.setProperty("--editor-paragraph-spacing", `${settings.paragraphSpacing}em`);
  root.setProperty("--editor-max-width", `${settings.maxWidth}px`);
}

function applyPrivacyToDom(settings: PrivacyModeSettings) {
  if (typeof document === "undefined") return;
  const root = document.documentElement.style;
  const blurT = clampPrivacyBlurIntensity(settings.blurIntensity, 55) / 100;

  const dimMix = calcPrivacyFadeMix(settings.dimFadeIntensity);
  const focusMix = calcPrivacyFadeMix(settings.focusFadeIntensity);
  const caretMix = Math.max(15, Math.round(focusMix * 0.85));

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

/**
 * Manages theme, day/night preference, pure mode, privacy mode, and typography
 * along with DOM CSS variable syncing and localStorage persistence.
 */
export function useAppearanceSettings() {
  const preferredDayTheme = ref<DayThemeMode>(loadDayTheme());
  const theme = ref<ThemeMode>(loadTheme(preferredDayTheme.value));
  const isDark = computed(() => theme.value === "dark");

  const pureMode = ref(readStorageBool(STORAGE_PURE_MODE_KEY, false));
  const privacy = ref<PrivacyModeSettings>(loadPrivacySettings());
  const isPrivacyActive = computed(
    () => privacy.value.enabled && (privacy.value.fadeEnabled || privacy.value.blurEnabled),
  );
  const typography = ref<TypographySettings>(loadTypography());
  const customFont = useCustomFont(typography);

  applyThemeToDom(theme.value);
  applyTypographyToDom(typography.value);
  applyPrivacyToDom(privacy.value);

  watch(theme, (next) => {
    applyThemeToDom(next);
    if (next === "light" || next === "paper") {
      preferredDayTheme.value = next;
    }
    writeStorageString(STORAGE_THEME_KEY, next);
  });

  watch(preferredDayTheme, (next) => {
    writeStorageString(STORAGE_DAY_THEME_KEY, next);
  });

  watch(pureMode, (next) => {
    writeStorageString(STORAGE_PURE_MODE_KEY, String(next));
  });

  watch(
    privacy,
    (next) => {
      applyPrivacyToDom(next);
      writeStorageJson(STORAGE_PRIVACY_KEY, next);
    },
    { deep: true },
  );

  watch(
    typography,
    (next) => {
      applyTypographyToDom(next);
      writeStorageJson(STORAGE_TYPOGRAPHY_KEY, next);
      if (
        next.fontPreset === "custom" &&
        customFont.customFontInfo.value &&
        !customFont.customFontLoaded.value &&
        !customFont.customFontLoading.value
      ) {
        void customFont.ensureCustomFontLoaded();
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

  function getDocFormatRule(kind: DocumentFormattingKind): DocumentFormatRule {
    return typography.value.docFormatting[kind] ?? DEFAULT_DOC_FORMAT_RULE;
  }

  function updateDocFormatRule(kind: DocumentFormattingKind, patch: Partial<DocumentFormatRule>) {
    const current = getDocFormatRule(kind);
    typography.value.docFormatting[kind] = {
      firstLineIndent:
        typeof patch.firstLineIndent === "boolean"
          ? patch.firstLineIndent
          : current.firstLineIndent,
      paragraphBlankLine:
        patch.paragraphBlankLine !== undefined
          ? normalizeBlankLineMode(patch.paragraphBlankLine)
          : current.paragraphBlankLine,
    };
  }

  function resetTypography() {
    typography.value = createDefaultTypography();
  }

  return {
    theme,
    preferredDayTheme,
    isDark,
    pureMode,
    privacy,
    isPrivacyActive,
    typography,
    ...customFont,
    toggleTheme,
    setDayTheme,
    setTheme,
    setPrivacyEnabled,
    setPrivacyFadeEnabled,
    setPrivacyBlurEnabled,
    resetPrivacySettings,
    getDocFormatRule,
    updateDocFormatRule,
    resetTypography,
  };
}
