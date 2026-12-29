<script setup lang="ts">
import { nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useContextMenuStore, type ContextMenuEntry } from "@/stores/contextMenu";
import { restoreFocusSafely } from "@/utils/dialogStack";

const ctx = useContextMenuStore();
const menuRef = ref<HTMLElement | null>(null);
let previousFocus: HTMLElement | null = null;

function getEnabledMenuButtons(): HTMLButtonElement[] {
  if (!menuRef.value) return [];
  return Array.from(
    menuRef.value.querySelectorAll<HTMLButtonElement>("button.pk-ctx-item:not(:disabled)"),
  );
}

function closeMenu(restoreFocus = false) {
  const target = previousFocus;
  previousFocus = null;
  ctx.close();
  if (restoreFocus) {
    restoreFocusSafely(target);
  }
}

watch(
  () => ctx.menu,
  async (menu, prevMenu) => {
    if (menu && !prevMenu) {
      previousFocus = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      await nextTick();
      const buttons = getEnabledMenuButtons();
      if (buttons.length > 0) {
        buttons[0].focus();
      } else {
        menuRef.value?.focus();
      }
    } else if (!menu && prevMenu) {
      previousFocus = null;
    }
  },
);

async function handleSelect(entry: ContextMenuEntry) {
  if (entry.type === "divider" || entry.disabled) return;
  const action = entry.action;
  closeMenu(false);
  await action();
}

function handleGlobalPointerDown(event: PointerEvent) {
  if (!ctx.menu) return;
  const target = event.target as HTMLElement | null;
  if (target?.closest(".pk-global-ctx-menu")) return;
  if (ctx.anchorEl && target && ctx.anchorEl.contains(target)) return;
  closeMenu(false);
}

function handleGlobalKeydown(event: KeyboardEvent) {
  if (!ctx.menu) return;
  if (event.key === "Escape") {
    event.preventDefault();
    event.stopImmediatePropagation();
    closeMenu(true);
    return;
  }

  const buttons = getEnabledMenuButtons();
  if (buttons.length === 0) return;

  const activeIdx = buttons.findIndex((btn) => btn === document.activeElement);
  if (event.key === "ArrowDown") {
    event.preventDefault();
    event.stopImmediatePropagation();
    const nextIdx = activeIdx >= 0 ? (activeIdx + 1) % buttons.length : 0;
    buttons[nextIdx].focus();
  } else if (event.key === "ArrowUp") {
    event.preventDefault();
    event.stopImmediatePropagation();
    const prevIdx = activeIdx >= 0 ? (activeIdx - 1 + buttons.length) % buttons.length : buttons.length - 1;
    buttons[prevIdx].focus();
  } else if (event.key === "Home") {
    event.preventDefault();
    event.stopImmediatePropagation();
    buttons[0].focus();
  } else if (event.key === "End") {
    event.preventDefault();
    event.stopImmediatePropagation();
    buttons[buttons.length - 1].focus();
  } else if (event.key === "Tab") {
    closeMenu(false);
  }
}

onMounted(() => {
  window.addEventListener("pointerdown", handleGlobalPointerDown, true);
  window.addEventListener("keydown", handleGlobalKeydown, true);
  window.addEventListener("blur", ctx.close);
});

onBeforeUnmount(() => {
  window.removeEventListener("pointerdown", handleGlobalPointerDown, true);
  window.removeEventListener("keydown", handleGlobalKeydown, true);
  window.removeEventListener("blur", ctx.close);
});
</script>

<template>
  <Teleport to="body">
    <div
      v-if="ctx.menu"
      ref="menuRef"
      class="pk-global-ctx-menu"
      :style="{ left: `${ctx.menu.x}px`, top: `${ctx.menu.y}px` }"
      role="menu"
      tabindex="-1"
      @contextmenu.prevent.stop
    >
      <template v-for="(entry, idx) in ctx.menu.items" :key="entry.id ?? idx">
        <div v-if="entry.type === 'divider'" class="pk-ctx-divider" />
        <button
          v-else
          class="pk-ctx-item"
          :class="{ danger: entry.danger }"
          :disabled="entry.disabled"
          role="menuitem"
          @click.stop="handleSelect(entry)"
        >
          <component :is="entry.icon" v-if="entry.icon" :size="14" class="pk-ctx-icon" />
          <span>{{ entry.label }}</span>
        </button>
      </template>
    </div>
  </Teleport>
</template>

<style scoped>
.pk-global-ctx-menu {
  position: fixed;
  z-index: 300;
  min-width: 164px;
  max-width: 240px;
  padding: 5px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  gap: 2px;
  user-select: none;
}

.pk-ctx-item {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  color: var(--text-primary);
  text-align: left;
  transition: background var(--transition-fast);
}

.pk-ctx-item:focus-visible:not(:disabled) {
  outline: none;
  background: var(--bg-hover);
}

@media (hover: hover) and (pointer: fine) {
  .pk-ctx-item:hover:not(:disabled) {
    outline: none;
    background: var(--bg-hover);
  }
}

.pk-ctx-item:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.pk-ctx-item.danger {
  color: var(--status-danger);
}

.pk-ctx-icon {
  flex-shrink: 0;
  opacity: 0.85;
}

.pk-ctx-divider {
  height: 1px;
  background: var(--border-subtle);
  margin: 3px 6px;
}
</style>
