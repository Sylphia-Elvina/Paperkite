<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref } from "vue";
import { Check, ChevronDown } from "@lucide/vue";

export interface AppSelectOption {
  value: string;
  label: string;
  hint?: string;
}

const props = withDefaults(
  defineProps<{
    modelValue: string;
    options: AppSelectOption[];
    placeholder?: string;
    disabled?: boolean;
  }>(),
  {
    placeholder: "请选择",
    disabled: false,
  },
);

const emit = defineEmits<{
  (e: "update:modelValue", value: string): void;
}>();

const open = ref(false);
const triggerRef = ref<HTMLButtonElement | null>(null);
const menuRef = ref<HTMLElement | null>(null);
const menuStyle = ref<Record<string, string>>({});

const selectedOption = computed(() =>
  props.options.find((opt) => opt.value === props.modelValue) ?? null,
);

function updatePosition() {
  const el = triggerRef.value;
  if (!el) return;
  const rect = el.getBoundingClientRect();
  const margin = 8;
  const gap = 4;
  const spaceBelow = window.innerHeight - rect.bottom - margin;
  const spaceAbove = rect.top - margin;
  const maxAllowed = 260;
  const openUpward = spaceBelow < 160 && spaceAbove > spaceBelow;
  const available = Math.max(120, Math.min(maxAllowed, (openUpward ? spaceAbove : spaceBelow) - gap));

  const style: Record<string, string> = {
    left: `${Math.max(margin, Math.min(rect.left, window.innerWidth - rect.width - margin))}px`,
    width: `${rect.width}px`,
    maxHeight: `${available}px`,
  };
  if (openUpward) {
    style.bottom = `${window.innerHeight - rect.top + gap}px`;
  } else {
    style.top = `${rect.bottom + gap}px`;
  }
  menuStyle.value = style;
}

async function openMenu() {
  if (props.disabled) return;
  open.value = true;
  updatePosition();
  await nextTick();
  const activeEl = menuRef.value?.querySelector<HTMLElement>(".app-select-opt.active");
  activeEl?.scrollIntoView({ block: "nearest" });
  window.addEventListener("pointerdown", onOutsidePointerDown, true);
  window.addEventListener("keydown", onKeydown, true);
  window.addEventListener("resize", closeMenu);
  window.addEventListener("scroll", updatePosition, true);
}

function closeMenu() {
  if (!open.value) return;
  open.value = false;
  window.removeEventListener("pointerdown", onOutsidePointerDown, true);
  window.removeEventListener("keydown", onKeydown, true);
  window.removeEventListener("resize", closeMenu);
  window.removeEventListener("scroll", updatePosition, true);
}

function toggleMenu() {
  if (open.value) {
    closeMenu();
  } else {
    void openMenu();
  }
}

function selectValue(val: string) {
  emit("update:modelValue", val);
  closeMenu();
}

function onOutsidePointerDown(event: PointerEvent) {
  const target = event.target as Node | null;
  if (!target) return;
  if (triggerRef.value?.contains(target) || menuRef.value?.contains(target)) {
    return;
  }
  closeMenu();
}

function onKeydown(event: KeyboardEvent) {
  if (event.key === "Escape") {
    event.stopPropagation();
    closeMenu();
    triggerRef.value?.focus();
  }
}

onBeforeUnmount(() => {
  closeMenu();
});
</script>

<template>
  <button
    ref="triggerRef"
    type="button"
    class="app-select-trigger"
    :class="{ open, disabled }"
    :disabled="disabled"
    :aria-expanded="open"
    aria-haspopup="listbox"
    @click="toggleMenu"
  >
    <span class="trigger-text" :class="{ placeholder: !selectedOption }">
      {{ selectedOption?.label ?? placeholder }}
    </span>
    <ChevronDown :size="15" class="trigger-chevron" />
  </button>

  <Teleport to="body">
    <div
      v-if="open"
      ref="menuRef"
      class="app-select-dropdown"
      role="listbox"
      :style="menuStyle"
      @click.stop
    >
      <button
        v-for="opt in options"
        :key="opt.value"
        type="button"
        role="option"
        class="app-select-opt"
        :class="{ active: opt.value === modelValue }"
        :aria-selected="opt.value === modelValue"
        @click="selectValue(opt.value)"
      >
        <span class="opt-label">{{ opt.label }}</span>
        <span v-if="opt.hint" class="opt-hint">{{ opt.hint }}</span>
        <Check v-if="opt.value === modelValue" :size="14" class="opt-check" />
      </button>
    </div>
  </Teleport>
</template>

<style scoped>
.app-select-trigger {
  width: 100%;
  height: 36px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13.5px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  text-align: left;
  transition: border-color var(--transition-fast), background var(--transition-fast);
}

.app-select-trigger:hover:not(:disabled) {
  border-color: var(--text-muted);
}

.app-select-trigger.open,
.app-select-trigger:focus-visible {
  outline: none;
  border-color: var(--accent);
}

.app-select-trigger.disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.trigger-text {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.trigger-text.placeholder {
  color: var(--text-muted);
}

.trigger-chevron {
  flex-shrink: 0;
  color: var(--text-muted);
  transition: transform 120ms ease;
}

.app-select-trigger.open .trigger-chevron {
  transform: rotate(180deg);
  color: var(--accent);
}
</style>

<style>
.app-select-dropdown {
  position: fixed;
  z-index: 320;
  overflow-y: auto;
  padding: 4px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.app-select-opt {
  width: 100%;
  min-height: 34px;
  padding: 6px 10px;
  border-radius: var(--radius-sm);
  display: flex;
  align-items: center;
  gap: 8px;
  text-align: left;
  font-size: 13px;
  color: var(--text-primary);
  background: transparent;
  transition: background var(--transition-fast), color var(--transition-fast);
}

.app-select-opt:hover {
  background: var(--bg-hover);
}

.app-select-opt.active {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 500;
}

.app-select-opt .opt-label {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.app-select-opt .opt-hint {
  font-size: 11px;
  color: var(--text-muted);
  flex-shrink: 0;
}

.app-select-opt .opt-check {
  flex-shrink: 0;
  color: var(--accent);
}
</style>
