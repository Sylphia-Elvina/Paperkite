<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from "vue";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { Copy, Minus, Square, X } from "@lucide/vue";
import { isTauriRuntime } from "@/api/tauri";

const props = defineProps<{
  platform?: string;
}>();

const isMaximized = ref(false);
let unlistenResize: (() => void) | null = null;

function isDesktopTauri(): boolean {
  if (!isTauriRuntime()) return false;
  return props.platform !== "android" && props.platform !== "ios";
}

async function syncMaximizedState() {
  if (!isDesktopTauri()) return;
  try {
    isMaximized.value = await getCurrentWindow().isMaximized();
  } catch {
    // Ignore when window handle is unavailable
  }
}

async function minimizeWindow() {
  if (!isDesktopTauri()) return;
  await getCurrentWindow().minimize();
}

async function toggleMaximizeWindow() {
  if (!isDesktopTauri()) return;
  await getCurrentWindow().toggleMaximize();
  await syncMaximizedState();
}

async function closeWindow() {
  if (!isDesktopTauri()) return;
  await getCurrentWindow().close();
}

onMounted(async () => {
  if (!isDesktopTauri()) return;
  await syncMaximizedState();
  try {
    unlistenResize = await getCurrentWindow().onResized(() => {
      void syncMaximizedState();
    });
  } catch {
    // Ignore listener registration errors
  }
});

onBeforeUnmount(() => {
  unlistenResize?.();
  unlistenResize = null;
});
</script>

<template>
  <div v-if="isDesktopTauri()" class="window-controls" aria-label="窗口控制">
    <button class="win-btn" title="最小化" @click="minimizeWindow">
      <Minus :size="14" />
    </button>
    <button
      class="win-btn"
      :title="isMaximized ? '还原窗口' : '最大化'"
      @click="toggleMaximizeWindow"
    >
      <Copy v-if="isMaximized" :size="12" />
      <Square v-else :size="12" />
    </button>
    <button class="win-btn win-close" title="关闭" @click="closeWindow">
      <X :size="15" />
    </button>
  </div>
</template>

<style scoped>
.window-controls {
  display: inline-flex;
  align-items: center;
  height: var(--topbar-height);
  margin-left: 6px;
  padding-left: 6px;
  border-left: 1px solid var(--border-subtle);
  margin-right: -12px;
}

.win-btn {
  width: 42px;
  height: 100%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  transition: background var(--transition-fast), color var(--transition-fast);
}

@media (hover: hover) and (pointer: fine) {
  .win-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

@media (hover: hover) and (pointer: fine) {
  .win-close:hover {
    background: #e11d48;
    color: #ffffff;
  }
}
</style>
