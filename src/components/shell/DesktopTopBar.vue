<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  BookOpen,
  ChevronLeft,
  ChevronRight,
  Home,
  Moon,
  RefreshCw,
  Search,
  Sun,
  X,
} from "@lucide/vue";
import WindowControls from "@/components/WindowControls.vue";
import { useContextMenuStore } from "@/stores/contextMenu";
import { useSyncStore } from "@/stores/sync";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import { getSyncStatusTooltip } from "@/utils/syncStatusTooltip";

defineProps<{
  platform?: string;
}>();

const emit = defineEmits<{
  (e: "openGlobalSearch"): void;
  (e: "clickSync"): void;
  (e: "dblclickTopbar", event: MouseEvent): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const sync = useSyncStore();
const ctxMenu = useContextMenuStore();

const tabsRef = ref<HTMLElement | null>(null);
const canScrollLeft = ref(false);
const canScrollRight = ref(false);
let resizeObserver: ResizeObserver | null = null;

const authorInitial = computed(() => {
  const n = (ws.authorProfile?.nickname || "作").trim();
  return n.slice(0, 1) || "作";
});

const dayThemeLabel = computed(() =>
  ui.preferredDayTheme === "paper" ? "护眼暖纸" : "极简纯白",
);

const syncTooltip = computed(() =>
  getSyncStatusTooltip({
    uiState: sync.uiState,
    lastError: sync.lastError,
    isConfigured: sync.isConfigured,
    pendingPullCount: sync.pendingPullCount,
    conflictCount: sync.conflictCount,
  }),
);

function updateTabScrollState() {
  const el = tabsRef.value;
  if (!el) {
    canScrollLeft.value = false;
    canScrollRight.value = false;
    return;
  }
  canScrollLeft.value = el.scrollLeft > 2;
  canScrollRight.value = el.scrollLeft + el.clientWidth < el.scrollWidth - 2;
}

function scrollTabsBy(delta: number) {
  tabsRef.value?.scrollBy({ left: delta, behavior: "smooth" });
}

function handleTabsWheel(event: WheelEvent) {
  const el = tabsRef.value;
  if (!el) return;
  if (el.scrollWidth <= el.clientWidth) return;
  const delta = Math.abs(event.deltaY) >= Math.abs(event.deltaX) ? event.deltaY : event.deltaX;
  if (delta !== 0) {
    event.preventDefault();
    el.scrollLeft += delta;
    updateTabScrollState();
  }
}

function handleMiddleDown(event: MouseEvent) {
  if (event.button === 1) {
    event.preventDefault();
  }
}

function handleMiddleClose(event: MouseEvent, bookId: string) {
  if (event.button === 1) {
    event.preventDefault();
    event.stopPropagation();
    void ws.closeBookTab(bookId);
  }
}

function handleBookTabContextMenu(event: MouseEvent, bookId: string) {
  ctxMenu.open(event, [
    {
      id: "bt-close-current",
      label: "关闭当前标签",
      icon: X,
      action: () => ws.closeBookTab(bookId),
    },
    {
      id: "bt-close-others",
      label: "关闭其他标签",
      disabled: ws.openBooks.length <= 1,
      action: () => ws.closeOtherBookTabs(bookId),
    },
    {
      id: "bt-close-all",
      label: "关闭所有标签",
      action: () => ws.closeAllBookTabs(),
    },
  ]);
}

watch(
  () => [ws.openBooks.length, ws.currentBook?.id, ui.surface] as const,
  async () => {
    await nextTick();
    const el = tabsRef.value;
    if (el) {
      const activeEl = el.querySelector(".book-tab.active") as HTMLElement | null;
      activeEl?.scrollIntoView({ behavior: "smooth", inline: "nearest", block: "nearest" });
    }
    updateTabScrollState();
  },
);

onMounted(() => {
  updateTabScrollState();
  if (tabsRef.value && typeof ResizeObserver !== "undefined") {
    resizeObserver = new ResizeObserver(() => updateTabScrollState());
    resizeObserver.observe(tabsRef.value);
  }
});

onBeforeUnmount(() => {
  resizeObserver?.disconnect();
});
</script>

<template>
  <header class="global-topbar" @dblclick="emit('dblclickTopbar', $event)">
    <!-- Top-Left: Home button + Scrollable Open Book Tabs -->
    <div class="topbar-left">
      <button
        class="home-btn"
        :class="{ active: ui.surface === 'lobby' }"
        title="返回首页大厅"
        @click="ws.goToLobby()"
      >
        <Home :size="14" />
        <span>首页</span>
      </button>

      <div v-if="ws.openBooks.length > 0" class="book-tabs-wrap">
        <button
          v-if="canScrollLeft"
          class="tab-scroll-btn"
          title="向左滚动书籍标签"
          @click="scrollTabsBy(-180)"
        >
          <ChevronLeft :size="14" />
        </button>

        <div
          ref="tabsRef"
          class="book-tabs"
          role="tablist"
          aria-label="已打开书籍标签页"
          @scroll="updateTabScrollState"
          @wheel="handleTabsWheel"
        >
          <div
            v-for="book in ws.openBooks"
            :key="book.id"
            class="book-tab"
            :class="{ active: ui.surface === 'book' && ws.currentBook?.id === book.id }"
            role="tab"
            @click="ws.openBookInTab(book.id)"
            @mousedown="handleMiddleDown"
            @auxclick="handleMiddleClose($event, book.id)"
            @contextmenu="handleBookTabContextMenu($event, book.id)"
          >
            <BookOpen :size="13" class="bt-icon" />
            <span class="bt-title">{{ book.title }}</span>
            <button
              class="bt-close"
              title="关闭书籍标签"
              @click.stop="ws.closeBookTab(book.id)"
            >
              <X :size="12" />
            </button>
          </div>
        </div>

        <button
          v-if="canScrollRight"
          class="tab-scroll-btn"
          title="向右滚动书籍标签"
          @click="scrollTabsBy(180)"
        >
          <ChevronRight :size="14" />
        </button>
      </div>
    </div>

    <!-- Draggable Window Spacer -->
    <div class="drag-spacer" data-tauri-drag-region />

    <!-- Top-Right Persistent Bar -->
    <div class="topbar-right">
      <button
        class="top-icon-btn"
        title="全局搜索（跨全书库，Ctrl+Shift+F）"
        @click="emit('openGlobalSearch')"
      >
        <Search :size="15" />
      </button>

      <button
        class="top-icon-btn sync-top-btn"
        :class="`state-${sync.uiState}`"
        :title="syncTooltip"
        aria-label="同步"
        @click="emit('clickSync')"
      >
        <RefreshCw :size="15" :class="{ spin: sync.uiState === 'syncing' }" />
        <span
          v-if="sync.uiState === 'conflict' || sync.uiState === 'pending_pull'"
          class="sync-badge-dot"
          :class="{ pending: sync.uiState === 'pending_pull' }"
        />
      </button>

      <button
        class="top-icon-btn"
        :title="ui.isDark ? `切换至白天模式（${dayThemeLabel}）` : '切换至深灰暗黑模式'"
        @click="ui.toggleTheme()"
      >
        <Sun v-if="ui.isDark" :size="15" />
        <Moon v-else :size="15" />
      </button>

      <button
        class="avatar-btn"
        :title="`${ws.authorProfile?.nickname ?? '我的'} · 点击进入个人与设置`"
        @click="ws.goToLobby('me')"
      >
        <img
          v-if="ws.authorProfile?.avatarDataUrl"
          :src="ws.authorProfile.avatarDataUrl"
          alt="头像"
        />
        <span v-else>{{ authorInitial }}</span>
      </button>

      <WindowControls :platform="platform" />
    </div>
  </header>
</template>

<style scoped>
.global-topbar {
  height: var(--topbar-height);
  flex-shrink: 0;
  display: flex;
  align-items: center;
  padding: 0 6px 0 10px;
  gap: 8px;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border-subtle);
  user-select: none;
}

.topbar-left {
  display: flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  max-width: 72%;
}

.home-btn {
  height: 30px;
  min-width: 72px;
  padding: 0 12px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text-secondary);
  flex-shrink: 0;
  transition: background var(--transition-fast), color var(--transition-fast);
}

@media (hover: hover) and (pointer: fine) {
  .home-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.home-btn.active {
  background: var(--bg-elevated);
  color: var(--accent);
  font-weight: 600;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.06);
}

.book-tabs-wrap {
  display: flex;
  align-items: center;
  gap: 2px;
  min-width: 0;
  flex: 1;
}

.tab-scroll-btn {
  width: 22px;
  height: 26px;
  border-radius: 5px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  flex-shrink: 0;
}

@media (hover: hover) and (pointer: fine) {
  .tab-scroll-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.book-tabs {
  display: flex;
  align-items: center;
  gap: 4px;
  overflow-x: auto;
  scrollbar-width: none;
  min-width: 0;
  flex: 1;
}

.book-tabs::-webkit-scrollbar {
  display: none;
}

.book-tab {
  height: 30px;
  max-width: 170px;
  min-width: 78px;
  padding: 0 6px 0 10px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  gap: 6px;
  font-size: 12.5px;
  color: var(--text-secondary);
  cursor: pointer;
  flex-shrink: 0;
  transition: background var(--transition-fast), color var(--transition-fast);
}

@media (hover: hover) and (pointer: fine) {
  .book-tab:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.book-tab.active {
  background: var(--bg-elevated);
  color: var(--text-primary);
  font-weight: 600;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.06);
}

.bt-icon {
  flex-shrink: 0;
  opacity: 0.7;
}

.bt-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.bt-close {
  width: 18px;
  height: 18px;
  border-radius: 4px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
  opacity: 0.6;
  flex-shrink: 0;
}

@media (hover: hover) and (pointer: fine) {
  .bt-close:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
    opacity: 1;
  }
}

.drag-spacer {
  flex: 1;
  height: 100%;
  min-width: 24px;
}

.topbar-right {
  display: flex;
  align-items: center;
  gap: 4px;
  flex-shrink: 0;
}

.top-icon-btn {
  position: relative;
  width: 30px;
  height: 30px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  transition: background var(--transition-fast), color var(--transition-fast);
}

@media (hover: hover) and (pointer: fine) {
  .top-icon-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.top-icon-btn.sync-top-btn.state-synced {
  color: var(--status-ok);
}

.top-icon-btn.sync-top-btn.state-syncing,
.top-icon-btn.sync-top-btn.state-pending_pull {
  color: var(--accent);
}

.top-icon-btn.sync-top-btn.state-conflict,
.top-icon-btn.sync-top-btn.state-error {
  color: var(--status-danger);
}

.top-icon-btn.sync-top-btn.state-backoff,
.top-icon-btn.sync-top-btn.state-offline {
  color: var(--status-warn);
}

.sync-badge-dot {
  position: absolute;
  top: 5px;
  right: 5px;
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--status-danger);
}

.sync-badge-dot.pending {
  background: var(--accent);
}

.spin {
  animation: pk-spin 1s linear infinite;
}

.avatar-btn {
  width: 26px;
  height: 26px;
  margin: 0 4px;
  border-radius: 50%;
  overflow: hidden;
  border: 1px solid var(--border-strong);
  background: var(--accent-soft);
  color: var(--accent);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  font-size: 11.5px;
  font-weight: 700;
}

.avatar-btn img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}
</style>
