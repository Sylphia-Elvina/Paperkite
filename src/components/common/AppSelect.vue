<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, useId, watch } from "vue";
import { Check, ChevronDown } from "@lucide/vue";
import { registerTopPopover } from "@/utils/dialogStack";
import { computeSelectMenuStyle } from "./appSelectPosition";

export interface AppSelectOption {
  value: string;
  label: string;
  hint?: string;
  description?: string;
}

const props = withDefaults(
  defineProps<{
    modelValue: string;
    options: AppSelectOption[];
    placeholder?: string;
    disabled?: boolean;
    ariaLabel?: string;
    ariaLabelledby?: string;
  }>(),
  {
    placeholder: "请选择",
    disabled: false,
    ariaLabel: undefined,
    ariaLabelledby: undefined,
  },
);

const emit = defineEmits<{
  (e: "update:modelValue", value: string): void;
}>();

const open = ref(false);
const highlightedIndex = ref(-1);
const listboxId = `app-select-listbox-${useId()}`;
const triggerRef = ref<HTMLButtonElement | null>(null);
const menuRef = ref<HTMLElement | null>(null);
const menuStyle = ref<Record<string, string>>({});

const selectedOption = computed(() =>
  props.options.find((opt) => opt.value === props.modelValue) ?? null,
);

const activeDescendantId = computed(() =>
  open.value && highlightedIndex.value >= 0 && highlightedIndex.value < props.options.length
    ? `${listboxId}-opt-${highlightedIndex.value}`
    : undefined,
);

function scrollHighlightedIntoView() {
  const idx = highlightedIndex.value;
  if (idx < 0 || !menuRef.value) return;
  const optEl = menuRef.value.querySelectorAll<HTMLElement>(".app-select-opt")[idx];
  optEl?.scrollIntoView({ block: "nearest" });
}

const hasDescriptions = computed(() =>
  props.options.some((opt) => Boolean(opt.description || opt.hint)),
);

function updatePosition() {
  const el = triggerRef.value;
  if (!el) return;
  const rect = el.getBoundingClientRect();
  if (open.value && (rect.bottom <= 0 || rect.top >= window.innerHeight)) {
    closeMenu();
    return;
  }
  menuStyle.value = computeSelectMenuStyle({
    rect,
    viewportWidth: window.innerWidth,
    viewportHeight: window.innerHeight,
    hasDescription: hasDescriptions.value,
  });
}

let listenersAttached = false;
let unregisterPopover: (() => void) | null = null;

function attachWindowListeners() {
  if (listenersAttached) return;
  listenersAttached = true;
  window.addEventListener("pointerdown", onOutsidePointerDown, true);
  window.addEventListener("keydown", onKeydown, true);
  window.addEventListener("resize", closeMenu);
  window.addEventListener("scroll", updatePosition, true);
}

function detachWindowListeners() {
  if (!listenersAttached) return;
  listenersAttached = false;
  window.removeEventListener("pointerdown", onOutsidePointerDown, true);
  window.removeEventListener("keydown", onKeydown, true);
  window.removeEventListener("resize", closeMenu);
  window.removeEventListener("scroll", updatePosition, true);
}

async function openMenu() {
  if (props.disabled) return;
  open.value = true;
  const selectedIdx = props.options.findIndex((opt) => opt.value === props.modelValue);
  highlightedIndex.value = selectedIdx >= 0 ? selectedIdx : props.options.length > 0 ? 0 : -1;
  updatePosition();
  if (!open.value) return;
  attachWindowListeners();
  unregisterPopover?.();
  unregisterPopover = registerTopPopover(closeMenu);
  await nextTick();
  if (!open.value) return;
  scrollHighlightedIntoView();
}

function closeMenu() {
  detachWindowListeners();
  unregisterPopover?.();
  unregisterPopover = null;
  if (!open.value) return;
  open.value = false;
  highlightedIndex.value = -1;
}

watch(
  () => props.disabled,
  (disabled) => {
    if (disabled) {
      closeMenu();
    }
  },
);

watch(
  () => props.options,
  (nextOptions) => {
    if (!open.value) return;
    if (nextOptions.length === 0) {
      highlightedIndex.value = -1;
    } else if (highlightedIndex.value >= nextOptions.length) {
      highlightedIndex.value = nextOptions.length - 1;
    }
    updatePosition();
  },
);

function toggleMenu() {
  if (open.value) {
    closeMenu();
  } else {
    void openMenu();
  }
}

function selectValue(val: string, restoreFocus = false) {
  if (props.disabled) return;
  emit("update:modelValue", val);
  closeMenu();
  if (restoreFocus) {
    triggerRef.value?.focus();
  }
}

function onTriggerKeydown(event: KeyboardEvent) {
  if (props.disabled) return;
  if (!open.value && (event.key === "ArrowDown" || event.key === "ArrowUp")) {
    event.preventDefault();
    void openMenu();
  }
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
    event.preventDefault();
    event.stopPropagation();
    closeMenu();
    triggerRef.value?.focus();
    return;
  }
  if (event.key === "Tab") {
    closeMenu();
    return;
  }
  const len = props.options.length;
  if (len === 0) return;

  if (event.key === "ArrowDown") {
    event.preventDefault();
    event.stopPropagation();
    highlightedIndex.value = (highlightedIndex.value + 1 + len) % len;
    scrollHighlightedIntoView();
  } else if (event.key === "ArrowUp") {
    event.preventDefault();
    event.stopPropagation();
    highlightedIndex.value = (highlightedIndex.value - 1 + len) % len;
    scrollHighlightedIntoView();
  } else if (event.key === "Home") {
    event.preventDefault();
    event.stopPropagation();
    highlightedIndex.value = 0;
    scrollHighlightedIntoView();
  } else if (event.key === "End") {
    event.preventDefault();
    event.stopPropagation();
    highlightedIndex.value = len - 1;
    scrollHighlightedIntoView();
  } else if (event.key === "Enter" || event.key === " ") {
    if (highlightedIndex.value >= 0 && highlightedIndex.value < len) {
      event.preventDefault();
      event.stopPropagation();
      selectValue(props.options[highlightedIndex.value].value, true);
    }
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
    role="combobox"
    class="app-select-trigger"
    :class="{ open, disabled }"
    :disabled="disabled"
    :aria-label="ariaLabel"
    :aria-labelledby="ariaLabelledby"
    :aria-expanded="open"
    :aria-controls="open ? listboxId : undefined"
    :aria-activedescendant="activeDescendantId"
    aria-haspopup="listbox"
    @click="toggleMenu"
    @keydown="onTriggerKeydown"
  >
    <span class="trigger-text" :class="{ placeholder: !selectedOption }">
      {{ selectedOption?.label ?? placeholder }}
    </span>
    <ChevronDown :size="15" class="trigger-chevron" />
  </button>

  <Teleport to="body">
    <div
      v-if="open"
      :id="listboxId"
      ref="menuRef"
      class="app-select-dropdown"
      role="listbox"
      :style="menuStyle"
      @click.stop
    >
      <button
        v-for="(opt, idx) in options"
        :id="`${listboxId}-opt-${idx}`"
        :key="opt.value"
        type="button"
        role="option"
        class="app-select-opt"
        :class="{
          active: opt.value === modelValue,
          highlighted: idx === highlightedIndex,
          'has-desc': Boolean(opt.description),
        }"
        :aria-selected="opt.value === modelValue"
        @mouseenter="highlightedIndex = idx"
        @click="selectValue(opt.value, true)"
      >
        <span class="opt-main">
          <span class="opt-label">{{ opt.label }}</span>
          <span v-if="opt.description" class="opt-desc">{{ opt.description }}</span>
        </span>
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

@media (hover: hover) and (pointer: fine) {
  .app-select-trigger:hover:not(:disabled) {
    border-color: var(--text-muted);
  }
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
  z-index: var(--z-popover-select);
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

.app-select-opt.has-desc {
  padding: 8px 10px;
}

.app-select-opt.highlighted {
  background: var(--bg-hover);
}

@media (hover: hover) and (pointer: fine) {
  .app-select-opt:hover {
    background: var(--bg-hover);
  }
}

.app-select-opt.active {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 500;
}

.app-select-opt .opt-main {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.app-select-opt .opt-label {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.app-select-opt.has-desc .opt-label {
  font-weight: 500;
}

.app-select-opt .opt-desc {
  font-size: 11.5px;
  font-weight: 400;
  line-height: 1.4;
  color: var(--text-muted);
  white-space: normal;
  word-break: break-word;
}

.app-select-opt.active .opt-desc {
  color: var(--text-secondary);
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
