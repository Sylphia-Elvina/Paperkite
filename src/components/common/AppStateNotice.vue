<script setup lang="ts">
import { computed } from "vue";
import { AlertCircle, AlertTriangle, Info, Loader2 } from "@lucide/vue";

export type StateNoticeVariant = "empty" | "loading" | "error" | "warn" | "info";

const props = withDefaults(
  defineProps<{
    variant?: StateNoticeVariant;
    title?: string;
    message?: string;
    compact?: boolean;
    bordered?: boolean;
  }>(),
  {
    variant: "empty",
    title: "",
    message: "",
    compact: false,
    bordered: false,
  },
);

const ariaRole = computed(() => {
  if (props.variant === "error" || props.variant === "warn") return "alert";
  if (props.variant === "loading" || props.variant === "info") return "status";
  return undefined;
});
</script>

<template>
  <div
    class="pk-state-notice"
    :class="[`variant-${variant}`, { compact, bordered }]"
    :role="ariaRole"
  >
    <div v-if="variant !== 'empty' || $slots.icon" class="notice-icon">
      <slot name="icon">
        <Loader2 v-if="variant === 'loading'" :size="15" class="pk-spin" />
        <AlertCircle v-else-if="variant === 'error'" :size="15" />
        <AlertTriangle v-else-if="variant === 'warn'" :size="15" />
        <Info v-else-if="variant === 'info'" :size="15" />
      </slot>
    </div>

    <div class="notice-body">
      <div v-if="title" class="notice-title">{{ title }}</div>
      <div v-if="message || $slots.default" class="notice-msg">
        <slot>{{ message }}</slot>
      </div>
    </div>

    <div v-if="$slots.action" class="notice-action">
      <slot name="action" />
    </div>
  </div>
</template>

<style scoped>
.pk-state-notice {
  display: flex;
  align-items: flex-start;
  flex-wrap: wrap;
  gap: 6px 9px;
  padding: 12px 14px;
  border-radius: var(--radius-md);
  font-size: 12.5px;
  line-height: 1.5;
  color: var(--text-muted);
}

.pk-state-notice.compact {
  padding: 9px 12px;
  border-radius: var(--radius-sm);
}

.pk-state-notice.bordered {
  border: 1px dashed var(--border-strong);
  padding: 16px 18px;
}

.pk-state-notice.variant-empty {
  color: var(--text-muted);
}

.pk-state-notice.variant-loading {
  align-items: center;
  color: var(--text-secondary);
}

.pk-state-notice.variant-error {
  background: rgba(220, 38, 38, 0.1);
  color: var(--status-danger);
}

.pk-state-notice.variant-warn {
  background: rgba(245, 158, 11, 0.12);
  color: var(--status-warn);
}

.pk-state-notice.variant-info {
  background: var(--bg-subtle);
  color: var(--text-secondary);
}

.notice-icon {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  margin-top: 2px;
}

.pk-state-notice.variant-loading .notice-icon {
  margin-top: 0;
}

.notice-body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
  word-break: break-word;
}

.notice-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.pk-state-notice.variant-error .notice-title,
.pk-state-notice.variant-warn .notice-title {
  color: inherit;
}

.notice-action {
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  gap: 6px;
}
</style>
