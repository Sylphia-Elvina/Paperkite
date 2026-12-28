<script setup lang="ts">
import { onBeforeUnmount, onMounted } from "vue";
import { useContextMenuStore, type ContextMenuEntry } from "@/stores/contextMenu";

const ctx = useContextMenuStore();

async function handleSelect(entry: ContextMenuEntry) {
  if (entry.type === "divider" || entry.disabled) return;
  const action = entry.action;
  ctx.close();
  await action();
}

function handleGlobalPointerDown(event: PointerEvent) {
  if (!ctx.menu) return;
  const target = event.target as HTMLElement | null;
  if (target?.closest(".pk-global-ctx-menu")) return;
  if (ctx.anchorEl && target && ctx.anchorEl.contains(target)) return;
  ctx.close();
}

function handleGlobalKeydown(event: KeyboardEvent) {
  if (event.key === "Escape" && ctx.menu) {
    event.preventDefault();
    event.stopImmediatePropagation();
    ctx.close();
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
      class="pk-global-ctx-menu"
      :style="{ left: `${ctx.menu.x}px`, top: `${ctx.menu.y}px` }"
      role="menu"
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

.pk-ctx-item:hover:not(:disabled) {
  background: var(--bg-hover);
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
