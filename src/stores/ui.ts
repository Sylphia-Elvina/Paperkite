import { defineStore } from "pinia";
import {
  DEFAULT_PRIVACY_SETTINGS,
  calcPrivacyFadeMix,
  clampPrivacyFadeIntensity,
  migrateLegacyPrivacyFade,
  type PrivacyFocusScope,
  type PrivacyModeSettings,
} from "@/editor/privacyMode";
import {
  DEFAULT_MOBILE_PUNCTUATIONS,
  punctuationCursorOffset,
} from "@/utils/mobilePunctuation";
import {
  DEFAULT_DOC_FORMAT_RULE,
  formatBlankLineModeLabel,
  useAppearanceSettings,
  type DayThemeMode,
  type DocumentFormatRule,
  type DocumentFormattingKind,
  type DocumentFormattingMap,
  type FontPreset,
  type ParagraphBlankLineMode,
  type ThemeMode,
  type TypographySettings,
} from "./ui/useAppearanceSettings";
import {
  ALLOWED_AUTO_SAVE_DELAY_SECS,
  DEFAULT_AUTO_SAVE_DELAY_SECS,
  DEFAULT_QUICK_TOOL_ORDER,
  sanitizeAutoSaveDelaySecs,
  useEditorPreferences,
  type AutoSaveDelaySecs,
  type BookSortMode,
  type QuickToolId,
} from "./ui/useEditorPreferences";
import {
  useSidebarViewState,
  type AppSurface,
  type BookLeftTool,
  type BookRightTab,
  type BookSidebarViewState,
  type LobbyTab,
  type MeSubpage,
  type MeSubpageDirection,
  type OutlineGroupTab,
} from "./ui/useSidebarViewState";
import {
  useMobileNavigation,
  type MobileBookPage,
  type MobileBookPageFrame,
  type MobileBookTab,
  type MobileBottomSheetSubpage,
  type MobileEntityPreview,
  type MobileLeftDetail,
  type NavTransitionDirection,
} from "./ui/useMobileNavigation";

export type {
  PrivacyFocusScope,
  PrivacyModeSettings,
  DayThemeMode,
  ThemeMode,
  FontPreset,
  DocumentFormattingKind,
  ParagraphBlankLineMode,
  DocumentFormatRule,
  DocumentFormattingMap,
  TypographySettings,
  BookSortMode,
  AutoSaveDelaySecs,
  QuickToolId,
  AppSurface,
  LobbyTab,
  MeSubpage,
  MeSubpageDirection,
  BookLeftTool,
  BookRightTab,
  OutlineGroupTab,
  BookSidebarViewState,
  MobileBottomSheetSubpage,
  MobileBookTab,
  MobileBookPage,
  NavTransitionDirection,
  MobileLeftDetail,
  MobileBookPageFrame,
  MobileEntityPreview,
};

export {
  DEFAULT_MOBILE_PUNCTUATIONS,
  punctuationCursorOffset,
  DEFAULT_PRIVACY_SETTINGS,
  DEFAULT_DOC_FORMAT_RULE,
  formatBlankLineModeLabel,
  clampPrivacyFadeIntensity,
  calcPrivacyFadeMix,
  migrateLegacyPrivacyFade,
  DEFAULT_QUICK_TOOL_ORDER,
  DEFAULT_AUTO_SAVE_DELAY_SECS,
  ALLOWED_AUTO_SAVE_DELAY_SECS,
  sanitizeAutoSaveDelaySecs,
};

export const useUiStore = defineStore("ui", () => {
  const appearance = useAppearanceSettings();
  const editorPrefs = useEditorPreferences();
  const sidebar = useSidebarViewState();
  const mobileNav = useMobileNavigation({
    surface: sidebar.surface,
    bookLeftTool: sidebar.bookLeftTool,
    bookRightTab: sidebar.bookRightTab,
  });

  return {
    ...appearance,
    ...editorPrefs,
    ...sidebar,
    ...mobileNav,
  };
});
