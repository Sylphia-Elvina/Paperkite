<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import { computeTooltipPosition } from "@/utils/tooltipPosition";

const TOOLTIP_DATA_ATTR = "data-pk-tooltip";
const SHOW_DELAY_MS = 280;
const WARM_DELAY_MS = 60;
const WARM_WINDOW_MS = 500;
const UPDATE_RESHOW_DELAY_MS = 160;

const tooltipRef = ref<HTMLElement | null>(null);
const visible = ref(false);
const text = ref("");
const posLeft = ref(0);
const posTop = ref(0);
const placement = ref<"bottom" | "top">("bottom");

let activeEl: HTMLElement | null = null;
let showTimer: number | null = null;
let titleObserver: MutationObserver | null = null;
let lastHideAt = 0;
let suppressedUntilLeave = false;
let pendingMoveRaf: number | null = null;
let pendingMovePoint: { x: number; y: number } | null = null;

function isHoverPointerSupported(): boolean {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  return window.matchMedia("(hover: hover) and (pointer: fine)").matches;
}

function clearShowTimer() {
  if (showTimer !== null) {
    window.clearTimeout(showTimer);
    showTimer = null;
  }
}

function readTooltipText(el: HTMLElement): string {
  const stored = el.getAttribute(TOOLTIP_DATA_ATTR);
  if (stored !== null) return stored.trim();
  const nativeTitle = el.getAttribute("title");
  return nativeTitle ? nativeTitle.trim() : "";
}

function findTooltipAncestor(start: Element | null): HTMLElement | null {
  let cur: Element | null = start;
  while (cur && cur !== document.documentElement && cur !== document.body) {
    if (cur instanceof HTMLElement) {
      if (cur.hasAttribute("title") || cur.hasAttribute(TOOLTIP_DATA_ATTR)) {
        const content = readTooltipText(cur);
        if (content) return cur;
      }
    }
    cur = cur.parentElement;
  }
  return null;
}

function cancelPendingMoveProbe() {
  if (pendingMoveRaf !== null) {
    window.cancelAnimationFrame(pendingMoveRaf);
    pendingMoveRaf = null;
  }
  pendingMovePoint = null;
}

function resolveDirectTarget(event: PointerEvent): HTMLElement | null {
  const rawTarget =
    event.target instanceof Element
      ? event.target
      : ((event.target as Node | null)?.parentElement ?? null);
  return findTooltipAncestor(rawTarget);
}

function resolvePointTarget(x: number, y: number): HTMLElement | null {
  if (typeof document.elementsFromPoint !== "function") return null;
  const stack = document.elementsFromPoint(x, y);
  const topmost = stack[0] ?? null;
  return topmost ? findTooltipAncestor(topmost) : null;
}

function resolveTooltipTarget(event: PointerEvent): HTMLElement | null {
  const direct = resolveDirectTarget(event);
  if (direct) return direct;

  // Disabled buttons suppress pointer events on themselves in Chromium/WebView2,
  // so check the topmost element under the cursor to support disabled icon tooltips.
  return resolvePointTarget(event.clientX, event.clientY);
}

function claimNativeTitle(el: HTMLElement) {
  if (el.hasAttribute("title")) {
    const nativeTitle = el.getAttribute("title") ?? "";
    el.setAttribute(TOOLTIP_DATA_ATTR, nativeTitle);
    el.removeAttribute("title");
  }
}

function releaseNativeTitle(el: HTMLElement) {
  const saved = el.getAttribute(TOOLTIP_DATA_ATTR);
  el.removeAttribute(TOOLTIP_DATA_ATTR);
  if (saved !== null && !el.hasAttribute("title")) {
    el.setAttribute("title", saved);
  }
}

function disconnectObserver() {
  if (titleObserver) {
    titleObserver.disconnect();
    titleObserver = null;
  }
}

async function syncPosition() {
  if (!visible.value || !activeEl || !activeEl.isConnected) {
    hideTooltip(false);
    return;
  }
  await nextTick();
  const tipEl = tooltipRef.value;
  if (!tipEl || !activeEl || !activeEl.isConnected) return;

  const anchor = activeEl.getBoundingClientRect();
  if (anchor.width === 0 && anchor.height === 0) {
    hideTooltip(false);
    return;
  }

  const tipRect = tipEl.getBoundingClientRect();
  const next = computeTooltipPosition({
    anchor,
    tooltipWidth: tipRect.width,
    tooltipHeight: tipRect.height,
    viewportWidth: window.innerWidth,
    viewportHeight: window.innerHeight,
  });
  posLeft.value = next.left;
  posTop.value = next.top;
  placement.value = next.placement;
}

function showTooltipNow() {
  if (!activeEl || !activeEl.isConnected) {
    deactivate();
    return;
  }
  const content = readTooltipText(activeEl);
  if (!content) {
    hideTooltip(false);
    return;
  }
  text.value = content;
  visible.value = true;
  void syncPosition();
}

function scheduleShow(delay: number) {
  clearShowTimer();
  showTimer = window.setTimeout(() => {
    showTimer = null;
    showTooltipNow();
  }, delay);
}

function hideTooltip(recordWarmTimestamp = true) {
  clearShowTimer();
  if (visible.value) {
    visible.value = false;
    if (recordWarmTimestamp) {
      lastHideAt = Date.now();
    }
  }
}

function deactivate(recordWarmTimestamp = true) {
  cancelPendingMoveProbe();
  hideTooltip(recordWarmTimestamp);
  disconnectObserver();
  if (activeEl) {
    releaseNativeTitle(activeEl);
    activeEl = null;
  }
  suppressedUntilLeave = false;
}

function activate(el: HTMLElement) {
  if (activeEl === el) return;

  const wasVisible = visible.value;
  deactivate(wasVisible);

  activeEl = el;
  suppressedUntilLeave = false;
  claimNativeTitle(el);

  const initialText = readTooltipText(el);
  if (!initialText) {
    deactivate(false);
    return;
  }

  // Watch dynamic :title updates (e.g. toggling pin/theme/collapse while hovered)
  if (typeof MutationObserver !== "undefined") {
    titleObserver = new MutationObserver(() => {
      if (!activeEl || activeEl !== el) return;
      if (!el.hasAttribute("title")) return;

      const updated = el.getAttribute("title") ?? "";
      el.setAttribute(TOOLTIP_DATA_ATTR, updated);
      el.removeAttribute("title");

      const trimmed = updated.trim();
      if (!trimmed) {
        hideTooltip(false);
        return;
      }

      text.value = trimmed;
      if (visible.value) {
        void syncPosition();
      } else if (suppressedUntilLeave) {
        // After an in-place toggle click updates :title while still hovered, show the new label
        suppressedUntilLeave = false;
        scheduleShow(UPDATE_RESHOW_DELAY_MS);
      }
    });
    titleObserver.observe(el, { attributes: true, attributeFilter: ["title"] });
  }

  const warm = wasVisible || Date.now() - lastHideAt <= WARM_WINDOW_MS;
  scheduleShow(warm ? WARM_DELAY_MS : SHOW_DELAY_MS);
}

function handlePointerOver(event: PointerEvent) {
  if (event.pointerType === "touch" || !isHoverPointerSupported()) return;
  if (event.buttons !== 0) {
    deactivate(false);
    return;
  }

  const target = resolveTooltipTarget(event);
  if (target) {
    activate(target);
  } else if (activeEl) {
    deactivate();
  }
}

function handlePointerMove(event: PointerEvent) {
  if (event.pointerType === "touch" || !isHoverPointerSupported()) return;
  if (event.buttons !== 0) {
    if (activeEl) deactivate(false);
    return;
  }

  if (activeEl && !activeEl.isConnected) {
    deactivate(false);
    return;
  }

  const direct = resolveDirectTarget(event);
  if (direct) {
    cancelPendingMoveProbe();
    if (direct !== activeEl) {
      activate(direct);
    }
    return;
  }

  // Throttle elementsFromPoint probes via rAF to avoid forced reflows during pointer movement
  // while still detecting hover over disabled buttons.
  pendingMovePoint = { x: event.clientX, y: event.clientY };
  if (pendingMoveRaf === null) {
    pendingMoveRaf = window.requestAnimationFrame(() => {
      pendingMoveRaf = null;
      const pt = pendingMovePoint;
      pendingMovePoint = null;
      if (!pt) return;
      const target = resolvePointTarget(pt.x, pt.y);
      if (target) {
        if (target !== activeEl) {
          activate(target);
        }
      } else if (activeEl) {
        deactivate();
      }
    });
  }
}

function handlePointerOut(event: PointerEvent) {
  if (!activeEl) return;
  const related = event.relatedTarget as Node | null;
  if (related && activeEl.contains(related)) return;

  if (!related) {
    deactivate();
  }
}

function handlePointerDown() {
  if (!activeEl) return;
  hideTooltip(false);
  suppressedUntilLeave = true;
}

function handleDismissImmediate() {
  if (!activeEl) return;
  hideTooltip(false);
  suppressedUntilLeave = true;
}

function handleWindowBlur() {
  deactivate(false);
}

onMounted(() => {
  document.addEventListener("pointerover", handlePointerOver, true);
  document.addEventListener("pointermove", handlePointerMove, true);
  document.addEventListener("pointerout", handlePointerOut, true);
  document.addEventListener("pointerdown", handlePointerDown, true);
  document.addEventListener("keydown", handleDismissImmediate, true);
  document.addEventListener("scroll", handleDismissImmediate, true);
  document.addEventListener("wheel", handleDismissImmediate, { passive: true, capture: true });
  document.documentElement.addEventListener("pointerleave", handleWindowBlur);
  window.addEventListener("blur", handleWindowBlur);
  window.addEventListener("resize", handleWindowBlur);
});

onBeforeUnmount(() => {
  deactivate(false);
  document.removeEventListener("pointerover", handlePointerOver, true);
  document.removeEventListener("pointermove", handlePointerMove, true);
  document.removeEventListener("pointerout", handlePointerOut, true);
  document.removeEventListener("pointerdown", handlePointerDown, true);
  document.removeEventListener("keydown", handleDismissImmediate, true);
  document.removeEventListener("scroll", handleDismissImmediate, true);
  document.removeEventListener("wheel", handleDismissImmediate, true);
  document.documentElement.removeEventListener("pointerleave", handleWindowBlur);
  window.removeEventListener("blur", handleWindowBlur);
  window.removeEventListener("resize", handleWindowBlur);
});
</script>

<template>
  <Teleport to="body">
    <Transition name="pk-tooltip-fade">
      <div
        v-if="visible && text"
        ref="tooltipRef"
        class="pk-tooltip"
        :class="`placement-${placement}`"
        role="tooltip"
        :style="{ left: `${posLeft}px`, top: `${posTop}px` }"
      >
        {{ text }}
      </div>
    </Transition>
  </Teleport>
</template>

<style scoped>
.pk-tooltip {
  position: fixed;
  z-index: 9999;
  max-width: 280px;
  padding: 5px 9px;
  border-radius: var(--radius-sm);
  background: var(--tooltip-bg);
  color: var(--tooltip-text);
  border: 1px solid var(--tooltip-border);
  box-shadow: var(--tooltip-shadow);
  font-size: 12px;
  line-height: 1.4;
  font-weight: 400;
  white-space: normal;
  word-break: break-word;
  pointer-events: none;
  user-select: none;
}

.pk-tooltip-fade-enter-active,
.pk-tooltip-fade-leave-active {
  transition: opacity 110ms ease, transform 110ms cubic-bezier(0.22, 1, 0.36, 1);
}

.pk-tooltip-fade-enter-from,
.pk-tooltip-fade-leave-to {
  opacity: 0;
}

.pk-tooltip.placement-bottom.pk-tooltip-fade-enter-from,
.pk-tooltip.placement-bottom.pk-tooltip-fade-leave-to {
  transform: translateY(-2px);
}

.pk-tooltip.placement-top.pk-tooltip-fade-enter-from,
.pk-tooltip.placement-top.pk-tooltip-fade-leave-to {
  transform: translateY(2px);
}

@media (prefers-reduced-motion: reduce) {
  .pk-tooltip-fade-enter-active,
  .pk-tooltip-fade-leave-active {
    transition-duration: 1ms;
  }
}
</style>
