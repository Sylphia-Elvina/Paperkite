<script setup lang="ts">
import { Comment, Fragment, Text, computed, useId, useSlots, type VNode } from "vue";
import { ArrowLeft, X } from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";

export type WorkflowShellSize = "md" | "lg" | "wide";
export type WorkflowShellHeight = "auto" | "tall";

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
    title?: string;
    subtitle?: string;
    ariaLabel?: string;
    size?: WorkflowShellSize;
    height?: WorkflowShellHeight;
    closeDisabled?: boolean;
    backdropClose?: boolean;
    autoFocus?: boolean;
    zIndexOffset?: number;
    showDesktopBack?: boolean;
    customBack?: boolean;
    backTitle?: string;
    closeTitle?: string;
    skipFocusRestore?: boolean;
  }>(),
  {
    title: "",
    subtitle: "",
    ariaLabel: "",
    size: "md",
    height: "tall",
    closeDisabled: false,
    backdropClose: true,
    autoFocus: true,
    zIndexOffset: 0,
    showDesktopBack: false,
    customBack: false,
    backTitle: "返回",
    closeTitle: "关闭",
    skipFocusRestore: false,
  },
);

const emit = defineEmits<{
  (e: "close"): void;
  (e: "back"): void;
}>();

const slots = useSlots();
const titleId = useId();

const hasFooter = computed(() => hasRenderableVNodes(slots.footer?.()));
const resolvedAriaLabel = computed(() => (props.ariaLabel ? props.ariaLabel : undefined));
const resolvedAriaLabelledby = computed(() => (props.ariaLabel ? undefined : titleId));

const maskStyle = computed(() =>
  props.zIndexOffset
    ? { zIndex: `calc(var(--z-workflow) + ${props.zIndexOffset})` }
    : undefined,
);

function handleClose() {
  if (props.closeDisabled) return;
  emit("close");
}

function handleMobileBack() {
  if (props.closeDisabled) return;
  if (props.customBack) {
    emit("back");
  } else {
    emit("close");
  }
}

function handleDesktopBack() {
  if (props.closeDisabled) return;
  emit("back");
}
</script>

<template>
  <AppModalShell
    class="pk-wf-mask"
    :style="maskStyle"
    :aria-label="resolvedAriaLabel"
    :aria-labelledby="resolvedAriaLabelledby"
    :close-disabled="closeDisabled"
    :backdrop-close="backdropClose"
    :auto-focus="autoFocus"
    :escape-as-back="customBack"
    :skip-focus-restore="skipFocusRestore"
    @close="handleClose"
    @back="handleDesktopBack"
  >
    <div
      class="pk-wf-card"
      :class="[`size-${size}`, `height-${height}`, { 'has-footer': hasFooter }]"
    >
      <header class="pk-wf-head">
        <div class="pk-wf-head-left">
          <button
            type="button"
            class="pk-wf-back-btn mobile-only"
            :title="backTitle"
            :aria-label="backTitle"
            :disabled="closeDisabled"
            @click="handleMobileBack"
          >
            <ArrowLeft :size="20" />
          </button>

          <button
            v-if="showDesktopBack"
            type="button"
            class="pk-wf-back-btn desktop-only"
            :title="backTitle"
            :aria-label="backTitle"
            :disabled="closeDisabled"
            @click="handleDesktopBack"
          >
            <ArrowLeft :size="16" />
          </button>
          <span v-else-if="$slots.icon" class="pk-wf-icon desktop-only">
            <slot name="icon" />
          </span>

          <div :id="titleId" class="pk-wf-titles">
            <slot name="title">
              <div class="pk-wf-title-main">{{ title }}</div>
              <div v-if="subtitle" class="pk-wf-title-sub">{{ subtitle }}</div>
            </slot>
          </div>
        </div>

        <div class="pk-wf-head-right">
          <slot name="header-actions" />
          <button
            type="button"
            class="pk-wf-close-btn desktop-only"
            :title="closeTitle"
            :aria-label="closeTitle"
            :disabled="closeDisabled"
            @click="handleClose"
          >
            <X :size="16" />
          </button>
        </div>
      </header>

      <div class="pk-wf-body">
        <slot />
      </div>

      <footer v-if="hasFooter" class="pk-wf-foot">
        <slot name="footer" />
      </footer>
    </div>
  </AppModalShell>
</template>

<style scoped>
.pk-wf-mask {
  position: fixed;
  inset: 0;
  z-index: var(--z-workflow);
  background: rgba(15, 23, 42, 0.42);
  backdrop-filter: blur(2px);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
}

.pk-wf-card {
  width: min(680px, 100%);
  max-height: 88vh;
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.pk-wf-card.size-md {
  width: min(680px, 100%);
}

.pk-wf-card.size-lg {
  width: min(780px, 100%);
}

.pk-wf-card.size-wide {
  width: min(1040px, 100%);
}

.pk-wf-card.height-tall {
  height: min(680px, 88vh);
}

.pk-wf-card.size-wide.height-tall {
  height: min(720px, 90vh);
}

.pk-wf-head {
  min-height: 50px;
  padding: 8px 16px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-chrome);
  flex-shrink: 0;
  user-select: none;
}

.pk-wf-head-left {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  flex: 1;
}

.pk-wf-icon {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--accent);
  flex-shrink: 0;
}

.pk-wf-titles {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.pk-wf-title-main {
  font-size: 14.5px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  line-height: 1.3;
}

.pk-wf-title-sub {
  font-size: 11.5px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  line-height: 1.3;
}

.pk-wf-head-right {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.pk-wf-back-btn,
.pk-wf-close-btn {
  width: 30px;
  height: 30px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  flex-shrink: 0;
  transition: background var(--transition-fast), color var(--transition-fast);
}

.pk-wf-back-btn:active:not(:disabled),
.pk-wf-close-btn:active:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.pk-wf-back-btn:disabled,
.pk-wf-close-btn:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.pk-wf-body {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.pk-wf-foot {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  padding: 11px 16px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-chrome);
  flex-shrink: 0;
}

.mobile-only {
  display: none;
}

@media (hover: hover) and (pointer: fine) {
  .pk-wf-back-btn:hover:not(:disabled),
  .pk-wf-close-btn:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

@media (max-width: 767px) {
  .pk-wf-mask {
    padding: 0;
    align-items: stretch;
    backdrop-filter: none;
  }

  .pk-wf-card,
  .pk-wf-card.size-md,
  .pk-wf-card.size-lg,
  .pk-wf-card.size-wide,
  .pk-wf-card.height-tall,
  .pk-wf-card.size-wide.height-tall {
    width: 100%;
    max-width: 100%;
    height: 100%;
    max-height: 100%;
    border-radius: 0;
    border: none;
    box-shadow: none;
  }

  .pk-wf-card:not(.has-footer) {
    padding-bottom: var(--pk-safe-bottom);
  }

  .pk-wf-head {
    min-height: calc(48px + var(--pk-safe-top));
    padding: var(--pk-safe-top) calc(8px + var(--pk-safe-right)) 0 calc(6px + var(--pk-safe-left));
    gap: 6px;
  }

  .pk-wf-body {
    padding-left: var(--pk-safe-left);
    padding-right: var(--pk-safe-right);
  }

  .pk-wf-back-btn.mobile-only {
    display: inline-flex;
    width: 34px;
    height: 36px;
    color: var(--text-primary);
  }

  .desktop-only {
    display: none;
  }

  .pk-wf-title-main {
    font-size: 16px;
    font-weight: 700;
  }

  .pk-wf-foot {
    padding: 10px calc(12px + var(--pk-safe-right)) calc(10px + var(--pk-safe-bottom))
      calc(12px + var(--pk-safe-left));
  }
}
</style>
