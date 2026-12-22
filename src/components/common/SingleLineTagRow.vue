<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { computeSingleLineVisibleCount } from "@/utils/singleLineTags";

const TAG_GAP_PX = 4;

const props = withDefaults(
  defineProps<{
    tags: string[];
    mobilePopover?: boolean;
  }>(),
  {
    mobilePopover: false,
  },
);

const rowRef = ref<HTMLElement | null>(null);
const measureRef = ref<HTMLElement | null>(null);
const overflowBtnRef = ref<HTMLElement | null>(null);
const popoverRef = ref<HTMLElement | null>(null);

const visibleCount = ref(props.tags.length);
const popoverOpen = ref(false);
const popoverStyle = ref<Record<string, string>>({});

let resizeObserver: ResizeObserver | null = null;
let measureRaf: number | null = null;

const visibleTags = computed(() => props.tags.slice(0, visibleCount.value));
const hiddenCount = computed(() => Math.max(0, props.tags.length - visibleCount.value));
const allTagsTooltip = computed(() => props.tags.join("  "));

function measureLayout() {
  const rowEl = rowRef.value;
  const measureEl = measureRef.value;
  if (!rowEl || !measureEl) {
    visibleCount.value = props.tags.length;
    return;
  }

  const containerWidth = rowEl.clientWidth;
  if (containerWidth <= 0) {
    visibleCount.value = props.tags.length;
    return;
  }

  const itemEls = measureEl.querySelectorAll<HTMLElement>("[data-measure-tag]");
  const itemWidths: number[] = [];
  itemEls.forEach((el) => {
    itemWidths.push(el.getBoundingClientRect().width);
  });

  if (itemWidths.length !== props.tags.length) {
    visibleCount.value = props.tags.length;
    return;
  }

  const singleDigitEl = measureEl.querySelector<HTMLElement>("[data-measure-overflow='1']");
  const doubleDigitEl = measureEl.querySelector<HTMLElement>("[data-measure-overflow='2']");
  const w1 = singleDigitEl?.getBoundingClientRect().width ?? 26;
  const w2 = doubleDigitEl?.getBoundingClientRect().width ?? 32;

  visibleCount.value = computeSingleLineVisibleCount(
    containerWidth,
    itemWidths,
    (hidden) => (hidden >= 10 ? w2 : w1),
    TAG_GAP_PX,
  );
}

function scheduleMeasure() {
  if (measureRaf !== null) {
    window.cancelAnimationFrame(measureRaf);
  }
  measureRaf = window.requestAnimationFrame(() => {
    measureRaf = null;
    measureLayout();
  });
}

function updatePopoverPosition() {
  const anchor = overflowBtnRef.value;
  if (!anchor) return;
  const rect = anchor.getBoundingClientRect();
  const margin = 12;
  const maxWidth = Math.min(260, window.innerWidth - margin * 2);
  let left = rect.right - maxWidth;
  if (left < margin) left = margin;
  if (left + maxWidth > window.innerWidth - margin) {
    left = Math.max(margin, window.innerWidth - maxWidth - margin);
  }

  const spaceBelow = window.innerHeight - rect.bottom - margin;
  const openAbove = spaceBelow < 96 && rect.top > spaceBelow;
  if (openAbove) {
    popoverStyle.value = {
      left: `${Math.round(left)}px`,
      bottom: `${Math.round(window.innerHeight - rect.top + 6)}px`,
      maxWidth: `${Math.round(maxWidth)}px`,
    };
  } else {
    popoverStyle.value = {
      left: `${Math.round(left)}px`,
      top: `${Math.round(rect.bottom + 6)}px`,
      maxWidth: `${Math.round(maxWidth)}px`,
    };
  }
}

function closePopover() {
  if (!popoverOpen.value) return;
  popoverOpen.value = false;
  unbindPopoverListeners();
}

function handleOverflowClick(event: MouseEvent) {
  if (!props.mobilePopover) return;
  event.stopPropagation();
  if (popoverOpen.value) {
    closePopover();
    return;
  }
  popoverOpen.value = true;
  updatePopoverPosition();
  bindPopoverListeners();
  void nextTick(() => updatePopoverPosition());
}

function handleDocumentPointerDown(event: PointerEvent) {
  const target = event.target as Node | null;
  if (!target) return;
  if (popoverRef.value?.contains(target)) return;
  if (overflowBtnRef.value?.contains(target)) return;
  closePopover();
}

function handleScrollOrResize() {
  closePopover();
}

function bindPopoverListeners() {
  window.addEventListener("pointerdown", handleDocumentPointerDown, true);
  window.addEventListener("scroll", handleScrollOrResize, true);
  window.addEventListener("resize", handleScrollOrResize);
}

function unbindPopoverListeners() {
  window.removeEventListener("pointerdown", handleDocumentPointerDown, true);
  window.removeEventListener("scroll", handleScrollOrResize, true);
  window.removeEventListener("resize", handleScrollOrResize);
}

watch(
  () => props.tags,
  () => {
    closePopover();
    visibleCount.value = props.tags.length;
    void nextTick(() => scheduleMeasure());
  },
  { deep: true },
);

onMounted(() => {
  if (typeof ResizeObserver !== "undefined" && rowRef.value) {
    resizeObserver = new ResizeObserver(() => scheduleMeasure());
    resizeObserver.observe(rowRef.value);
  }
  void nextTick(() => measureLayout());
});

onBeforeUnmount(() => {
  if (measureRaf !== null) {
    window.cancelAnimationFrame(measureRaf);
    measureRaf = null;
  }
  resizeObserver?.disconnect();
  resizeObserver = null;
  unbindPopoverListeners();
});
</script>

<template>
  <div ref="rowRef" class="single-line-tags">
    <!-- Hidden measurement clones matching pill metrics -->
    <div ref="measureRef" class="measure-layer" aria-hidden="true">
      <span v-for="(tag, idx) in tags" :key="`m-${idx}-${tag}`" data-measure-tag class="sl-tag-chip">
        {{ tag }}
      </span>
      <span data-measure-overflow="1" class="sl-overflow-chip">+9</span>
      <span data-measure-overflow="2" class="sl-overflow-chip">+99</span>
    </div>

    <span
      v-for="(tag, idx) in visibleTags"
      :key="`${idx}-${tag}`"
      class="sl-tag-chip"
      :class="{ 'can-shrink': visibleTags.length === 1 }"
    >
      {{ tag }}
    </span>

    <button
      v-if="hiddenCount > 0 && mobilePopover"
      ref="overflowBtnRef"
      type="button"
      class="sl-overflow-chip is-interactive"
      :aria-label="`还有 ${hiddenCount} 个标签`"
      @pointerdown.stop
      @click.stop="handleOverflowClick"
    >
      +{{ hiddenCount }}
    </button>
    <span
      v-else-if="hiddenCount > 0"
      class="sl-overflow-chip"
      :title="allTagsTooltip"
    >
      +{{ hiddenCount }}
    </span>

    <Teleport to="body">
      <div
        v-if="popoverOpen"
        ref="popoverRef"
        class="sl-tags-popover"
        :style="popoverStyle"
        @pointerdown.stop
        @click.stop
      >
        <span v-for="(tag, idx) in tags" :key="`p-${idx}-${tag}`" class="sl-popover-chip">
          {{ tag }}
        </span>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.single-line-tags {
  position: relative;
  display: flex;
  align-items: center;
  flex-wrap: nowrap;
  gap: 4px;
  min-width: 0;
  width: 100%;
  overflow: hidden;
}

.measure-layer {
  position: absolute;
  top: 0;
  left: 0;
  visibility: hidden;
  pointer-events: none;
  display: flex;
  flex-wrap: nowrap;
  gap: 4px;
  white-space: nowrap;
  height: 0;
  overflow: hidden;
}

.sl-tag-chip {
  display: inline-flex;
  align-items: center;
  flex-shrink: 0;
  padding: 1px 7px;
  border-radius: 999px;
  font-size: 10.5px;
  line-height: 1.45;
  font-weight: 500;
  white-space: nowrap;
  background: var(--accent-soft);
  color: var(--accent);
  border: 1px solid color-mix(in srgb, var(--accent) 22%, transparent);
}

.sl-tag-chip.can-shrink {
  display: block;
  flex-shrink: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
}

.sl-overflow-chip {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  padding: 1px 6px;
  border-radius: 999px;
  font-size: 10.5px;
  line-height: 1.45;
  font-weight: 500;
  white-space: nowrap;
  background: var(--bg-subtle);
  color: var(--text-muted);
  border: 1px solid var(--border-subtle);
}

.sl-overflow-chip.is-interactive {
  cursor: pointer;
}

.sl-overflow-chip.is-interactive:active {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.sl-tags-popover {
  position: fixed;
  z-index: 240;
  display: flex;
  flex-wrap: wrap;
  gap: 5px;
  padding: 8px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-popover);
}

.sl-popover-chip {
  display: inline-flex;
  align-items: center;
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 11.5px;
  line-height: 1.4;
  font-weight: 500;
  background: var(--accent-soft);
  color: var(--accent);
  border: 1px solid color-mix(in srgb, var(--accent) 22%, transparent);
}
</style>
