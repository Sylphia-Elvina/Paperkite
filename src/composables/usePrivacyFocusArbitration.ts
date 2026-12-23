import { computed, ref } from "vue";
import type { PrivacyEditorConfig } from "@/editor/privacyMode";
import { useUiStore } from "@/stores/ui";

export type PrivacyFocusTarget = "body" | "title" | "plot";

/**
 * Coordinates privacy-mode focus state across chapter body, title input,
 * and embedded chapter plot outline card on both desktop and mobile editors.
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

  const plotPrivacyConfig = computed<PrivacyEditorConfig>(() => ({
    active: ui.isPrivacyActive,
    fadeEnabled: ui.privacy.fadeEnabled,
    blurEnabled: ui.privacy.blurEnabled,
    focusScope: ui.privacy.focusScope,
    dimWhenUnfocused: true,
    forceDimAll: false,
  }));

  function handleChapterTitleBlur() {
    if (privacyFocusTarget.value === "title") {
      privacyFocusTarget.value = "body";
    }
    void onTitleCommit();
  }

  function handlePlotFocusOut(event: FocusEvent) {
    const host = event.currentTarget as HTMLElement | null;
    const next = event.relatedTarget as Node | null;
    if (!host || !next || !host.contains(next)) {
      if (privacyFocusTarget.value === "plot") {
        privacyFocusTarget.value = "body";
      }
    }
  }

  return {
    privacyFocusTarget,
    bodyPrivacyConfig,
    plotPrivacyConfig,
    handleChapterTitleBlur,
    handlePlotFocusOut,
  };
}
