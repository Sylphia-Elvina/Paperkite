<script setup lang="ts">
import { onBeforeUnmount, ref, watch } from "vue";
import { Loader2 } from "@lucide/vue";
import { useOperationLockStore } from "@/stores/operationLock";
import { popDialog, pushDialog } from "@/utils/dialogStack";

const operationLock = useOperationLockStore();
const maskRef = ref<HTMLElement | null>(null);
let lockDialogId: number | null = null;

watch(
  () => operationLock.isLocked,
  (locked) => {
    if (locked && lockDialogId === null) {
      lockDialogId = pushDialog({
        getContainer: () => maskRef.value,
        canClose: () => false,
        onClose: () => {},
      });
    } else if (!locked && lockDialogId !== null) {
      popDialog(lockDialogId);
      lockDialogId = null;
    }
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  if (lockDialogId !== null) {
    popDialog(lockDialogId);
    lockDialogId = null;
  }
});

function handleActionClick() {
  operationLock.activeLock?.actionButton?.onClick();
}
</script>

<template>
  <div
    v-if="operationLock.isLocked"
    ref="maskRef"
    class="op-lock-mask"
    :class="{ 'is-visible': operationLock.cardVisible }"
    role="dialog"
    aria-modal="true"
    aria-live="polite"
    tabindex="-1"
    :aria-label="operationLock.activeLock?.title || '正在处理'"
    @mousedown.stop.prevent
    @click.stop
    @contextmenu.stop.prevent
  >
    <div v-if="operationLock.cardVisible && operationLock.activeLock" class="op-lock-card">
      <div class="op-lock-head">
        <Loader2 :size="18" class="op-lock-spinner" />
        <span class="op-lock-title">{{ operationLock.activeLock.title }}</span>
      </div>
      <p v-if="operationLock.activeLock.detail" class="op-lock-detail">
        {{ operationLock.activeLock.detail }}
      </p>
      <div v-if="operationLock.activeLock.actionButton" class="op-lock-actions">
        <button
          type="button"
          class="op-lock-action-btn"
          @mousedown.stop
          @click.stop="handleActionClick"
        >
          {{ operationLock.activeLock.actionButton.label }}
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.op-lock-mask {
  position: fixed;
  inset: 0;
  z-index: var(--z-operation-lock);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
  background: transparent;
  cursor: wait;
  user-select: none;
  transition: background var(--transition-fast);
}

.op-lock-mask.is-visible {
  background: rgba(15, 23, 42, 0.28);
  backdrop-filter: blur(2px);
}

.op-lock-card {
  width: min(360px, 92vw);
  padding: 18px 20px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-subtle);
  background: var(--bg-elevated);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  gap: 10px;
  cursor: default;
}

.op-lock-head {
  display: flex;
  align-items: center;
  gap: 10px;
}

.op-lock-spinner {
  color: var(--accent);
  flex-shrink: 0;
  animation: op-lock-spin 0.9s linear infinite;
}

.op-lock-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
  line-height: 1.4;
}

.op-lock-detail {
  margin: 0;
  font-size: 12.5px;
  color: var(--text-secondary);
  line-height: 1.5;
}

.op-lock-actions {
  display: flex;
  justify-content: flex-end;
  padding-top: 2px;
}

.op-lock-action-btn {
  padding: 6px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-sidebar);
  color: var(--text-primary);
  font-size: 12.5px;
  font-weight: 500;
  cursor: pointer;
}

@media (hover: hover) and (pointer: fine) {
  .op-lock-action-btn:hover {
    background: var(--bg-hover);
    border-color: var(--accent);
  }
}

@keyframes op-lock-spin {
  to {
    transform: rotate(360deg);
  }
}
</style>
