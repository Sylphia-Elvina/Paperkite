<script setup lang="ts">
withDefaults(
  defineProps<{
    disabled?: boolean;
    transitionName?: string;
  }>(),
  {
    disabled: false,
    transitionName: "pk-modal",
  },
);
</script>

<template>
  <Teleport to="body" :disabled="disabled">
    <Transition :name="transitionName">
      <slot />
    </Transition>
  </Teleport>
</template>
