<script setup lang="ts">
import { computed } from "vue";
import { BarChart3, BookOpen, Moon, RefreshCw, Search, Sun, User } from "@lucide/vue";
import type { AppInfo } from "@/api/tauri";
import BookshelfPanel from "@/components/lobby/BookshelfPanel.vue";
import SettingsMePanel from "@/components/lobby/SettingsMePanel.vue";
import StatsOverviewPanel from "@/components/lobby/StatsOverviewPanel.vue";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useUiStore, type LobbyTab } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import { getSyncStatusTooltip } from "@/utils/syncStatusTooltip";

defineProps<{
  appInfo: AppInfo | null;
}>();

const emit = defineEmits<{
  (e: "open-conflicts"): void;
  (e: "open-global-search"): void;
  (e: "trigger-sync"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const sync = useSyncStore();
const operationLock = useOperationLockStore();

const navLocked = computed(() => ui.meSubpageBackLocked || operationLock.isLocked);
const syncTooltip = computed(() =>
  getSyncStatusTooltip({
    uiState: sync.uiState,
    lastError: sync.lastError,
    isConfigured: sync.isConfigured,
    pendingPullCount: sync.pendingPullCount,
    conflictCount: sync.conflictCount,
  }),
);

const navItems: Array<{ id: LobbyTab; label: string; icon: typeof BookOpen }> = [
  { id: "books", label: "书籍", icon: BookOpen },
  { id: "stats", label: "数据", icon: BarChart3 },
  { id: "me", label: "我的", icon: User },
];

const displayName = computed(() => ws.authorProfile?.nickname || "作者");
const avatarInitial = computed(() => displayName.value.trim().slice(0, 1) || "作");
const activeTabTitle = computed(
  () => navItems.find((item) => item.id === ui.lobbyTab)?.label ?? "书籍",
);

function selectLobbyTab(tab: LobbyTab) {
  if (navLocked.value) return;
  ui.lobbyTab = tab;
  if (tab === "stats") {
    void ws.refreshWorkspaceStats();
  }
}

function handleOpenGlobalSearch() {
  if (navLocked.value) return;
  emit("open-global-search");
}

function handleTriggerSync() {
  if (navLocked.value) return;
  emit("trigger-sync");
}
</script>

<template>
  <div class="lobby-layout" :class="{ 'is-mobile': ui.isMobileViewport }">
    <!-- Mobile Top Bar -->
    <header v-if="ui.isMobileViewport" class="mobile-lobby-topbar">
      <div class="ml-title-wrap">
        <span class="ml-page-title">{{ activeTabTitle }}</span>
      </div>
      <div class="ml-actions">
        <button
          class="ml-icon-btn"
          title="全局搜索"
          :disabled="navLocked"
          @click="handleOpenGlobalSearch"
        >
          <Search :size="18" />
        </button>
        <button
          class="ml-icon-btn"
          :title="ui.isDark ? '切换白天模式' : '切换夜间模式'"
          @click="ui.toggleTheme()"
        >
          <Sun v-if="ui.isDark" :size="18" />
          <Moon v-else :size="18" />
        </button>
        <button
          class="ml-icon-btn sync-btn"
          :class="`state-${sync.uiState}`"
          :title="syncTooltip"
          :disabled="navLocked"
          @click="handleTriggerSync"
        >
          <RefreshCw :size="18" :class="{ spin: sync.uiState === 'syncing' }" />
          <span
            v-if="sync.uiState === 'conflict' || sync.uiState === 'pending_pull'"
            class="sync-badge-dot"
            :class="{ pending: sync.uiState === 'pending_pull' }"
          />
        </button>
      </div>
    </header>

    <!-- Desktop Left Navigation: strictly 4 items top-to-bottom (Profile, Books, Stats, Me) -->
    <aside v-if="!ui.isMobileViewport" class="lobby-nav">
      <button
        class="profile-card"
        title="查看或编辑作者资料"
        :disabled="navLocked"
        @click="selectLobbyTab('me')"
      >
        <div class="profile-avatar">
          <img
            v-if="ws.authorProfile?.avatarDataUrl"
            :src="ws.authorProfile.avatarDataUrl"
            :alt="displayName"
          />
          <span v-else>{{ avatarInitial }}</span>
        </div>
        <div class="profile-name">{{ displayName }}</div>
      </button>

      <nav class="nav-list" aria-label="主界面导航">
        <button
          v-for="item in navItems"
          :key="item.id"
          class="nav-item"
          :class="{ active: ui.lobbyTab === item.id }"
          :disabled="navLocked && ui.lobbyTab !== item.id"
          @click="selectLobbyTab(item.id)"
        >
          <component :is="item.icon" :size="16" />
          <span>{{ item.label }}</span>
        </button>
      </nav>
    </aside>

    <!-- Right / Main Subview -->
    <main class="lobby-main">
      <Transition :name="ui.isMobileViewport ? 'pk-tab-fade' : ''" mode="out-in">
        <BookshelfPanel
          v-if="ui.lobbyTab === 'books'"
          key="books"
        />
        <StatsOverviewPanel v-else-if="ui.lobbyTab === 'stats'" key="stats" />
        <SettingsMePanel
          v-else
          key="me"
          :app-info="appInfo"
          @open-conflicts="emit('open-conflicts')"
        />
      </Transition>
    </main>

    <!-- Mobile Bottom 3-Tab Bar -->
    <nav
      v-if="ui.isMobileViewport"
      class="mobile-bottom-nav pk-ime-hide-bar"
      aria-label="移动端主导航"
    >
      <button
        v-for="item in navItems"
        :key="item.id"
        class="mb-nav-btn"
        :class="{ active: ui.lobbyTab === item.id }"
        :disabled="navLocked && ui.lobbyTab !== item.id"
        @click="selectLobbyTab(item.id)"
      >
        <component :is="item.icon" :size="20" />
        <span>{{ item.label }}</span>
      </button>
    </nav>
  </div>
</template>

<style scoped>
.lobby-layout {
  display: flex;
  flex: 1;
  width: 100%;
  max-width: 100%;
  min-width: 0;
  min-height: 0;
  background: var(--bg-canvas);
  overflow: hidden;
}

.lobby-layout.is-mobile {
  flex-direction: column;
}

.mobile-lobby-topbar {
  height: 48px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 12px 0 16px;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border-subtle);
  user-select: none;
}

.ml-title-wrap {
  display: flex;
  align-items: center;
  gap: 6px;
}

.ml-page-title {
  font-size: 16.5px;
  font-weight: 700;
  color: var(--text-primary);
}

.ml-actions {
  display: flex;
  align-items: center;
  gap: 4px;
}

.ml-icon-btn {
  position: relative;
  width: 38px;
  height: 38px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.ml-icon-btn:active {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.ml-icon-btn.sync-btn.state-synced {
  color: var(--status-ok);
}

.ml-icon-btn.sync-btn.state-syncing {
  color: var(--accent);
}

.ml-icon-btn.sync-btn.state-conflict,
.ml-icon-btn.sync-btn.state-error {
  color: var(--status-danger);
}

.ml-icon-btn.sync-btn.state-backoff,
.ml-icon-btn.sync-btn.state-offline {
  color: var(--status-warn);
}

.ml-icon-btn.sync-btn.state-pending_pull {
  color: var(--accent);
}

.sync-badge-dot {
  position: absolute;
  top: 7px;
  right: 7px;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--status-danger);
}

.sync-badge-dot.pending {
  background: var(--accent);
}

.mobile-bottom-nav {
  flex-shrink: 0;
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  background: var(--bg-chrome);
  border-top: 1px solid var(--border-subtle);
  padding: 6px 8px calc(6px + env(safe-area-inset-bottom));
  user-select: none;
}

.mb-nav-btn {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 3px;
  padding: 5px 0;
  border-radius: var(--radius-sm);
  font-size: 11px;
  color: var(--text-secondary);
  transition: color 90ms ease, transform 90ms ease;
}

.mb-nav-btn:active {
  transform: scale(0.93);
}

.mb-nav-btn.active {
  color: var(--accent);
  font-weight: 600;
}

.spin {
  animation: pk-spin 1s linear infinite;
}

.lobby-nav {
  width: var(--lobby-nav-width);
  flex-shrink: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 26px 14px 20px;
  background: var(--bg-sidebar);
  border-right: 1px solid var(--border-subtle);
}

.profile-card {
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 10px;
  padding: 8px 12px 18px;
  width: 100%;
  border-radius: var(--radius-md);
  transition: background var(--transition-fast);
}

.profile-card:active:not(:disabled) {
  background: var(--bg-hover);
}

.profile-avatar {
  width: 66px;
  height: 66px;
  border-radius: 50%;
  overflow: hidden;
  border: 2px solid var(--border-subtle);
  background: var(--accent-soft);
  color: var(--accent);
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 24px;
  font-weight: 700;
  box-shadow: var(--shadow-card);
}

.profile-avatar img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.profile-name {
  font-size: 14px;
  font-weight: 600;
  color: var(--accent);
  max-width: 100%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.nav-list {
  width: 100%;
  margin-top: 8px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.nav-item {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 11px;
  padding: 10px 16px;
  border-radius: var(--radius-md);
  font-size: 13.5px;
  color: var(--text-secondary);
  transition: background var(--transition-fast), color var(--transition-fast);
}

.nav-item:active:not(:disabled) {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.nav-item.active {
  background: var(--bg-active);
  color: var(--text-primary);
  font-weight: 600;
}

.lobby-main {
  flex: 1;
  min-width: 0;
  min-height: 0;
  background: var(--bg-canvas);
}

@media (hover: hover) and (pointer: fine) {
  .profile-card:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .nav-item:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}
</style>
