import { computed, ref } from "vue";
import type { PrivacyEditorConfig } from "@/editor/privacyMode";
import { useUiStore } from "@/stores/ui";

export type PrivacyFocusTarget = "body" | "title";

/**
 * Coordinates privacy-mode focus state between chapter body and title input
 * on both desktop and mobile editors.
 */
export function usePrivacyFocusArbitration(onTitleCommit: () => void | Promise<void>) {
  const ui = useUiStore();
  const privacyFocusTarget = ref<PrivacyFocusTarget>("body");

  const bodyPrivacyConfig = computed<PrivacyEditorConfig>(() => ({
    active: ui.isPrivacyActive,
    fadeEnabled: ui.privacy.fadeEnabled,
    blurEnabled: ui.privacy.blurEnabled,
    focusScope: ui.privacy.focusScope,
    dimWhenUnfocused: false,
    forceDimAll: privacyFocusTarget.value !== "body",
  }));

  function handleChapterTitleBlur() {
    if (privacyFocusTarget.value === "title") {
      privacyFocusTarget.value = "body";
    }
    void onTitleCommit();
  }

  return {
    privacyFocusTarget,
    bodyPrivacyConfig,
    handleChapterTitleBlur,
  };
}
