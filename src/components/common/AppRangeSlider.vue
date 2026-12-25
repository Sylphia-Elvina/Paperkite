<script setup lang="ts">
const props = withDefaults(
  defineProps<{
    modelValue: number;
    label: string;
    valueText: string;
    min: number;
    max: number;
    step: number;
    dividerTop?: boolean;
    compact?: boolean;
  }>(),
  {
    dividerTop: false,
    compact: false,
  },
);

const emit = defineEmits<{
  (e: "update:modelValue", value: number): void;
}>();

function onInput(event: Event) {
  const raw = Number((event.target as HTMLInputElement).value);
  if (!Number.isNaN(raw)) {
    emit("update:modelValue", raw);
  }
}
</script>

<template>
  <label class="pk-slider-group" :class="{ 'divider-top': dividerTop, compact }">
    <div class="pk-slider-head">
      <span>{{ label }}</span>
      <strong>{{ valueText }}</strong>
    </div>
    <input
      class="pk-slider-input"
      type="range"
      :value="props.modelValue"
      :min="props.min"
      :max="props.max"
      :step="props.step"
      @input="onInput"
    />
  </label>
</template>

<style scoped>
.pk-slider-group {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.pk-slider-group.compact {
  gap: 5px;
}

.pk-slider-group.divider-top {
  padding-top: 8px;
  border-top: 1px solid var(--border-subtle);
}

.pk-slider-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12px;
  color: var(--text-secondary);
}

.pk-slider-head strong {
  color: var(--text-primary);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.pk-slider-input {
  width: 100%;
  accent-color: var(--accent);
  cursor: pointer;
  touch-action: pan-y;
}
</style>
