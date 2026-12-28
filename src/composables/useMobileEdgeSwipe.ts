import { onMounted, onUnmounted } from "vue";
import { useUiStore } from "@/stores/ui";

const EDGE_GUARD_PX = 36;

function hasNonCollapsedSelection(): boolean {
  if (typeof window === "undefined") return false;
  const sel = window.getSelection?.();
  return Boolean(sel && !sel.isCollapsed);
}

function isInsideHorizontalScroller(target: HTMLElement | null): boolean {
  if (typeof window === "undefined" || typeof document === "undefined") return false;
  let el: HTMLElement | null = target;
  while (el && el !== document.body && el !== document.documentElement) {
    if (el.scrollWidth > el.clientWidth + 2) {
      const overflowX = window.getComputedStyle(el).overflowX;
      if ((overflowX === "auto" || overflowX === "scroll") && el.scrollLeft > 0) {
        return true;
      }
    }
    el = el.parentElement;
  }
  return false;
}

export function useMobileEdgeSwipe() {
  const ui = useUiStore();
  let stageTouchActive = false;
  let stageStartX = 0;
  let stageStartY = 0;

  function onStageTouchStart(e: TouchEvent) {
    if (e.touches.length !== 1) {
      stageTouchActive = false;
      return;
    }
    if (ui.mobileLeftDrawerOpen || ui.mobileBottomSheetOpen || ui.mobileEntityPreview) return;
    const target = e.target as HTMLElement | null;
    if (target?.closest(".punct-bar-wrap")) return;
    if (hasNonCollapsedSelection() || isInsideHorizontalScroller(target)) {
      stageTouchActive = false;
      return;
    }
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
    if (e.touches.length !== 1) {
      stageTouchActive = false;
      return;
    }
    if (!stageTouchActive) return;
    const t = e.touches[0];
    const dx = t.clientX - stageStartX;
    const dy = t.clientY - stageStartY;
    if (Math.abs(dy) > 18 && Math.abs(dy) > Math.abs(dx)) {
      stageTouchActive = false;
      return;
    }
    if (dx > 54 && dx > Math.abs(dy) * 1.55) {
      stageTouchActive = false;
      if (hasNonCollapsedSelection() || isInsideHorizontalScroller(e.target as HTMLElement | null)) {
        return;
      }
      ui.openMobileLeftDrawer();
    }
  }

  function onStageTouchEnd() {
    stageTouchActive = false;
  }

  function onStageTouchCancel() {
    stageTouchActive = false;
  }

  onMounted(() => {
    if (typeof window !== "undefined") {
      window.addEventListener("touchcancel", onStageTouchCancel, true);
    }
  });

  onUnmounted(() => {
    stageTouchActive = false;
    if (typeof window !== "undefined") {
      window.removeEventListener("touchcancel", onStageTouchCancel, true);
    }
  });

  return {
    onStageTouchStart,
    onStageTouchMove,
    onStageTouchEnd,
    onStageTouchCancel,
  };
}
