<script setup lang="ts">
import { useId } from "vue";

const descId = `settings-switch-desc-${useId()}`;

withDefaults(
  defineProps<{
    label: string;
    description?: string;
    modelValue: boolean;
    disabled?: boolean;
  }>(),
  {
    description: "",
    disabled: false,
  },
);

const emit = defineEmits<{
  (e: "update:modelValue", value: boolean): void;
}>();
</script>

<template>
  <div class="settings-switch-row">
    <div class="settings-row-copy">
      <span class="settings-row-title">{{ label }}</span>
      <span
        v-if="description || $slots.description"
        :id="descId"
        class="settings-row-sub"
      >
        <slot name="description">{{ description }}</slot>
      </span>
    </div>
    <button
      type="button"
      role="switch"
      class="pk-switch"
      :class="{ on: modelValue }"
      :aria-checked="modelValue"
      :aria-label="label"
      :aria-describedby="description || $slots.description ? descId : undefined"
      :disabled="disabled"
      @click="emit('update:modelValue', !modelValue)"
    >
      <span class="pk-switch-thumb" />
    </button>
  </div>
</template>

<style scoped>
.settings-switch-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
}

.settings-row-copy {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.settings-row-title {
  font-size: 13.5px;
  font-weight: 500;
  color: var(--text-primary);
}

.settings-row-sub {
  font-size: 12px;
  line-height: 1.5;
  color: var(--text-muted);
  word-break: break-word;
}
</style>
