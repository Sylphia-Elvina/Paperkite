import { useUiStore } from "@/stores/ui";

const EDGE_GUARD_PX = 36;

export function useMobileEdgeSwipe() {
  const ui = useUiStore();
  let stageTouchActive = false;
  let stageStartX = 0;
  let stageStartY = 0;

  function onStageTouchStart(e: TouchEvent) {
    if (e.touches.length !== 1) return;
    if (ui.mobileLeftDrawerOpen || ui.mobileBottomSheetOpen || ui.mobileEntityPreview) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest(".punct-bar-wrap")) return;
    const t = e.touches[0];
    if (t.clientX <= EDGE_GUARD_PX || t.clientX >= window.innerWidth - 20) {
      stageTouchActive = false;
      return;
    }
    stageTouchActive = true;
    stageStartX = t.clientX;
    stageStartY = t.clientY;
  }

  function onStageTouchMove(e: TouchEvent) {
    if (!stageTouchActive || e.touches.length !== 1) return;
    const t = e.touches[0];
    const dx = t.clientX - stageStartX;
    const dy = t.clientY - stageStartY;
    if (Math.abs(dy) > 18 && Math.abs(dy) > Math.abs(dx)) {
      stageTouchActive = false;
      return;
    }
    if (dx > 54 && dx > Math.abs(dy) * 1.55) {
      stageTouchActive = false;
      ui.openMobileLeftDrawer();
    }
  }

  function onStageTouchEnd() {
    stageTouchActive = false;
  }

  return {
    onStageTouchStart,
    onStageTouchMove,
    onStageTouchEnd,
  };
}
