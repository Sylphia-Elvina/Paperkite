<script setup lang="ts">
import { Comment, Fragment, Text, computed, ref, useId, useSlots, type VNode } from "vue";
import { X } from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";

export type DialogFrameSize = "sm" | "md" | "lg";
export type DialogBodyPadding = "normal" | "compact" | "none";
export type DialogFooterAlign = "end" | "between";

function hasRenderableVNodes(nodes: VNode[] | undefined): boolean {
  if (!nodes || nodes.length === 0) return false;
  return nodes.some((node) => {
    if (node.type === Comment) return false;
    if (node.type === Text) {
      return typeof node.children === "string"
        ? node.children.trim().length > 0
        : Boolean(node.children);
    }
    if (node.type === Fragment) {
      return Array.isArray(node.children) ? hasRenderableVNodes(node.children as VNode[]) : false;
    }
    return true;
  });
}

const props = withDefaults(
  defineProps<{
    title: string;
    subtitle?: string;
    size?: DialogFrameSize;
    ariaLabel?: string;
    closeDisabled?: boolean;
    backdropClose?: boolean;
    autoFocus?: boolean;
    bodyPadding?: DialogBodyPadding;
    footerAlign?: DialogFooterAlign;
    zIndexOffset?: number;
  }>(),
  {
    subtitle: "",
    size: "md",
    ariaLabel: "",
    closeDisabled: false,
    backdropClose: true,
    autoFocus: true,
    bodyPadding: "normal",
    footerAlign: "end",
    zIndexOffset: 0,
  },
);

const emit = defineEmits<{
  (e: "close"): void;
}>();

const slots = useSlots();
const titleId = useId();
const cardRef = ref<HTMLElement | null>(null);

const hasFooter = computed(() => hasRenderableVNodes(slots.footer?.()));
const hasHeaderExtra = computed(() => hasRenderableVNodes(slots["header-extra"]?.()));
const resolvedAriaLabel = computed(() => (props.ariaLabel ? props.ariaLabel : undefined));
const resolvedAriaLabelledby = computed(() => (props.ariaLabel ? undefined : titleId));
const maskStyle = computed(() =>
  props.zIndexOffset
    ? { zIndex: `calc(var(--z-dialog) + ${props.zIndexOffset})` }
    : undefined,
);

function handleClose() {
  if (props.closeDisabled) return;
  emit("close");
}

defineExpose({
  getCardEl: () => cardRef.value,
});
</script>

<template>
  <AppModalShell
    class="pk-dialog-mask"
    :style="maskStyle"
    :aria-label="resolvedAriaLabel"
    :aria-labelledby="resolvedAriaLabelledby"
    :close-disabled="closeDisabled"
    :backdrop-close="backdropClose"
    :auto-focus="autoFocus"
    @close="handleClose"
  >
    <div ref="cardRef" class="pk-dialog-card" :class="`size-${size}`" @click.stop>
      <div class="pk-dialog-head">
        <div class="pk-dialog-head-left">
          <span v-if="hasHeaderExtra" class="pk-dialog-head-extra">
            <slot name="header-extra" />
          </span>
          <div class="pk-dialog-titles">
            <h3 :id="titleId" class="pk-dialog-title">{{ title }}</h3>
            <p v-if="subtitle" class="pk-dialog-subtitle" :title="subtitle">{{ subtitle }}</p>
          </div>
        </div>
        <button
          type="button"
          class="pk-dialog-close"
          title="关闭"
          aria-label="关闭"
          :disabled="closeDisabled"
          @click="handleClose"
        >
          <X :size="15" />
        </button>
      </div>

      <div class="pk-dialog-body" :class="`pad-${bodyPadding}`">
        <slot />
      </div>

      <div v-if="hasFooter" class="pk-dialog-foot" :class="`align-${footerAlign}`">
        <slot name="footer" />
      </div>
    </div>
  </AppModalShell>
</template>

<style scoped>
.pk-dialog-mask {
  position: fixed;
  inset: 0;
  z-index: var(--z-dialog);
  display: flex;
  align-items: center;
  justify-content: center;
  padding:
    max(16px, var(--pk-safe-top))
    max(16px, var(--pk-safe-right))
    max(16px, var(--pk-safe-bottom))
    max(16px, var(--pk-safe-left));
  background: rgba(15, 23, 42, 0.42);
  backdrop-filter: blur(2px);
  touch-action: manipulation;
}

.pk-dialog-card {
  width: min(420px, 100%);
  max-height: min(82vh, 640px);
  max-height: min(82dvh, 640px);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.pk-dialog-card.size-sm {
  width: min(380px, 100%);
}

.pk-dialog-card.size-md {
  width: min(420px, 100%);
}

.pk-dialog-card.size-lg {
  width: min(500px, 100%);
}

.pk-dialog-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 10px;
  padding: 13px 16px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.pk-dialog-head-left {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
  flex: 1;
}

.pk-dialog-head-extra {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--accent);
  flex-shrink: 0;
}

.pk-dialog-titles {
  min-width: 0;
  flex: 1;
}

.pk-dialog-title {
  margin: 0;
  font-size: 14.5px;
  font-weight: 600;
  color: var(--text-primary);
  line-height: 1.35;
}

.pk-dialog-subtitle {
  margin: 3px 0 0;
  font-size: 12px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pk-dialog-close {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  flex-shrink: 0;
  transition: background var(--transition-fast), color var(--transition-fast);
}

.pk-dialog-close:active:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.pk-dialog-close:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.pk-dialog-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.pk-dialog-body.pad-normal {
  padding: 16px;
}

.pk-dialog-body.pad-compact {
  padding: 8px;
  gap: 4px;
}

.pk-dialog-body.pad-none {
  padding: 0;
  gap: 0;
}

.pk-dialog-foot {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  padding: 11px 16px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
  flex-shrink: 0;
}

.pk-dialog-foot.align-between {
  justify-content: space-between;
}

@media (hover: hover) and (pointer: fine) {
  .pk-dialog-close:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}
</style>
