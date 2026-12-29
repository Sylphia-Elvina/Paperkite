<script setup lang="ts">
import { nextTick, ref, watch } from "vue";
import { X } from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";
import { useDialogStore } from "@/stores/dialog";
import { closeAllPopovers } from "@/utils/dialogStack";

const dialog = useDialogStore();
const inputRef = ref<HTMLInputElement | null>(null);

watch(
  () => dialog.active,
  (active) => {
    if (active) {
      closeAllPopovers();
    }
  },
  { immediate: true },
);

watch(
  () => dialog.active?.prompt,
  async (promptCfg) => {
    if (!promptCfg) return;
    await nextTick();
    inputRef.value?.focus();
    inputRef.value?.select();
  },
  { immediate: true },
);

function submitPrompt(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229) return;
  const confirmId = dialog.active?.prompt?.confirmId;
  if (confirmId) {
    dialog.resolveCurrent(confirmId);
  }
}
</script>

<template>
  <Teleport to="body">
    <Transition name="pk-modal">
      <AppModalShell
        v-if="dialog.active"
        class="pk-confirm-mask"
        :aria-label="dialog.active.title || '确认操作'"
        @close="dialog.cancel()"
      >
        <div class="pk-confirm-card">
          <div class="pk-confirm-head">
            <h3>{{ dialog.active.title }}</h3>
            <button
              type="button"
              class="pk-confirm-close"
              title="关闭"
              aria-label="关闭"
              @click="dialog.cancel()"
            >
              <X :size="15" />
            </button>
          </div>

          <div class="pk-confirm-body">
            <p v-if="dialog.active.message" class="pk-confirm-msg">{{ dialog.active.message }}</p>
            <input
              v-if="dialog.active.prompt"
              ref="inputRef"
              v-model="dialog.promptInput"
              class="pk-confirm-input"
              type="text"
              data-autofocus
              :placeholder="dialog.active.prompt.placeholder"
              :maxlength="dialog.active.prompt.maxLength"
              @keydown.enter="submitPrompt"
            />
          </div>

          <div
            class="pk-confirm-foot"
            :class="{ stacked: dialog.active.actions.length >= 3 }"
          >
            <button
              v-for="act in dialog.active.actions"
              :key="act.id"
              type="button"
              class="pk-btn"
              :class="`variant-${act.variant ?? 'outline'}`"
              @click="dialog.resolveCurrent(act.id)"
            >
              {{ act.label }}
            </button>
          </div>
        </div>
      </AppModalShell>
    </Transition>
  </Teleport>
</template>

<style scoped>
.pk-confirm-mask {
  position: fixed;
  inset: 0;
  z-index: var(--z-confirm);
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
  background: rgba(15, 23, 42, 0.42);
  backdrop-filter: blur(2px);
}

.pk-confirm-card {
  width: min(410px, 100%);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  overflow: hidden;
  display: flex;
  flex-direction: column;
}

.pk-confirm-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 13px 16px;
  border-bottom: 1px solid var(--border-subtle);
}

.pk-confirm-head h3 {
  margin: 0;
  font-size: 14.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.pk-confirm-close {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.pk-confirm-close:active {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.pk-confirm-body {
  padding: 16px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.pk-confirm-input {
  width: 100%;
  padding: 9px 11px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13.5px;
}

.pk-confirm-input:focus {
  outline: none;
  border-color: var(--accent);
}

.pk-confirm-msg {
  margin: 0;
  font-size: 13.5px;
  line-height: 1.65;
  color: var(--text-secondary);
  white-space: pre-line;
  word-break: break-word;
}

.pk-confirm-foot {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 8px;
  padding: 12px 16px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
}

.pk-confirm-foot.stacked {
  flex-direction: column;
  align-items: stretch;
}

.pk-btn {
  padding: 7px 14px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  font-weight: 500;
  text-align: center;
  transition: background var(--transition-fast), opacity var(--transition-fast);
}

.pk-btn.variant-primary {
  background: var(--accent);
  color: #ffffff;
}

.pk-btn.variant-danger {
  background: var(--status-danger);
  color: #ffffff;
}

.pk-btn.variant-outline {
  border: 1px solid var(--border-strong);
  background: var(--bg-elevated);
  color: var(--text-primary);
}

.pk-btn.variant-ghost {
  color: var(--text-secondary);
}

@media (hover: hover) and (pointer: fine) {
  .pk-confirm-close:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .pk-btn.variant-primary:hover {
    background: var(--accent-hover);
  }

  .pk-btn.variant-danger:hover {
    opacity: 0.92;
  }

  .pk-btn.variant-outline:hover {
    background: var(--bg-hover);
  }

  .pk-btn.variant-ghost:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}
</style>
