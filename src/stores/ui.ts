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
  useAppearanceSettings,
  type DayThemeMode,
  type FontPreset,
  type ThemeMode,
  type TypographySettings,
} from "./ui/useAppearanceSettings";
import {
  DEFAULT_QUICK_TOOL_ORDER,
  useEditorPreferences,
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
  TypographySettings,
  BookSortMode,
  QuickToolId,
  AppSurface,
  LobbyTab,
  MeSubpage,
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
  clampPrivacyFadeIntensity,
  calcPrivacyFadeMix,
  migrateLegacyPrivacyFade,
  DEFAULT_QUICK_TOOL_ORDER,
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
