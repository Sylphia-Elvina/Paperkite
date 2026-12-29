<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref } from "vue";
import {
  focusInitialElement,
  popDialog,
  pushDialog,
  restoreFocusSafely,
} from "@/utils/dialogStack";

const props = withDefaults(
  defineProps<{
    ariaLabel?: string;
    ariaLabelledby?: string;
    closeDisabled?: boolean;
    backdropClose?: boolean;
    autoFocus?: boolean;
    escapeAsBack?: boolean;
    skipFocusRestore?: boolean;
  }>(),
  {
    closeDisabled: false,
    backdropClose: true,
    autoFocus: true,
    escapeAsBack: false,
    skipFocusRestore: false,
  },
);

const emit = defineEmits<{
  (e: "close"): void;
  (e: "back"): void;
}>();

const rootRef = ref<HTMLElement | null>(null);
let dialogId: number | null = null;
let previousFocus: HTMLElement | null = null;

function isLeavingTransition(): boolean {
  const el = rootRef.value;
  if (!el) return false;
  return (
    el.classList.contains("pk-modal-leave-active") ||
    el.classList.contains("pk-workflow-page-leave-active")
  );
}

function handleBackdropClose() {
  if (!props.backdropClose || props.closeDisabled || isLeavingTransition()) return;
  emit("close");
}

function handleStackClose() {
  if (props.closeDisabled || isLeavingTransition()) return;
  if (props.escapeAsBack) {
    emit("back");
  } else {
    emit("close");
  }
}

onMounted(async () => {
  previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
  dialogId = pushDialog({
    getContainer: () => rootRef.value,
    canClose: () => !props.closeDisabled,
    onClose: handleStackClose,
    isLeaving: isLeavingTransition,
  });
  if (props.autoFocus) {
    await nextTick();
    if (dialogId !== null) {
      focusInitialElement(rootRef.value);
    }
  }
});

onBeforeUnmount(() => {
  const container = rootRef.value;
  const activeInside =
    container && document.activeElement instanceof HTMLElement
      ? container.contains(document.activeElement)
      : false;
  if (dialogId !== null) {
    popDialog(dialogId);
    dialogId = null;
  }
  if (!props.skipFocusRestore && (activeInside || !document.activeElement || document.activeElement === document.body)) {
    restoreFocusSafely(previousFocus);
  }
  previousFocus = null;
});
</script>

<template>
  <div
    ref="rootRef"
    role="dialog"
    aria-modal="true"
    :aria-label="ariaLabel"
    :aria-labelledby="ariaLabelledby"
    tabindex="-1"
    v-backdrop-close="handleBackdropClose"
  >
    <slot />
  </div>
</template>
