<script setup lang="ts">
import { useId } from "vue";
import AppSelect, { type AppSelectOption } from "@/components/common/AppSelect.vue";

const labelId = `settings-select-label-${useId()}`;

withDefaults(
  defineProps<{
    label: string;
    description?: string;
    modelValue: string;
    options: AppSelectOption[];
    placeholder?: string;
    disabled?: boolean;
    selectWidth?: string;
  }>(),
  {
    description: "",
    placeholder: "请选择",
    disabled: false,
    selectWidth: "",
  },
);

const emit = defineEmits<{
  (e: "update:modelValue", value: string): void;
}>();
</script>

<template>
  <div class="settings-select-row-wrap">
    <div class="settings-select-row">
      <div class="settings-row-copy">
        <span :id="labelId" class="settings-row-title">{{ label }}</span>
        <span v-if="description || $slots.description" class="settings-row-sub">
          <slot name="description">{{ description }}</slot>
        </span>
      </div>
      <div
        class="settings-row-control"
        :style="selectWidth ? { width: selectWidth } : undefined"
      >
        <AppSelect
          :model-value="modelValue"
          :options="options"
          :placeholder="placeholder"
          :disabled="disabled"
          :aria-labelledby="labelId"
          @update:model-value="emit('update:modelValue', $event)"
        />
      </div>
    </div>
    <div v-if="$slots.extra" class="settings-row-extra">
      <slot name="extra" />
    </div>
  </div>
</template>

<style scoped>
.settings-select-row-wrap {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.settings-select-row {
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

.settings-row-control {
  flex-shrink: 0;
  width: clamp(144px, 44%, 210px);
}

.settings-row-extra {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

@media (max-width: 420px) {
  .settings-select-row {
    gap: 10px;
  }

  .settings-row-control {
    width: clamp(132px, 46%, 180px);
  }
}
</style>
