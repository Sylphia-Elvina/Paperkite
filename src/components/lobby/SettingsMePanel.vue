<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import {
  AlertTriangle,
  ArrowLeft,
  ChevronRight,
  Cloud,
  HardDrive,
  Hash,
  Info,
  Palette,
  Pencil,
  RefreshCw,
  Settings,
  Trash2,
  Type,
} from "@lucide/vue";
import type { AppInfo } from "@/api/tauri";
import AppDialogPortal from "@/components/common/AppDialogPortal.vue";
import AuthorProfileModal from "@/components/lobby/AuthorProfileModal.vue";
import SettingsAboutPage from "@/components/lobby/settings/SettingsAboutPage.vue";
import SettingsAppearancePage from "@/components/lobby/settings/SettingsAppearancePage.vue";
import SettingsEditorPage from "@/components/lobby/settings/SettingsEditorPage.vue";
import SettingsNumberingPage from "@/components/lobby/settings/SettingsNumberingPage.vue";
import SettingsStoragePage from "@/components/lobby/settings/SettingsStoragePage.vue";
import SettingsSyncMaintenancePage from "@/components/lobby/settings/SettingsSyncMaintenancePage.vue";
import SettingsSyncPage from "@/components/lobby/settings/SettingsSyncPage.vue";
import SettingsSyncPolicyPage from "@/components/lobby/settings/SettingsSyncPolicyPage.vue";
import SettingsSyncServerPage from "@/components/lobby/settings/SettingsSyncServerPage.vue";
import SettingsTrashPage from "@/components/lobby/settings/SettingsTrashPage.vue";
import { formatShortDateTime } from "@/utils/dateFormat";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { formatBlankLineModeLabel, useUiStore, type FontPreset, type MeSubpage } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import { formatNumberingPreview } from "@/utils/numbering";

const props = defineProps<{
  appInfo: AppInfo | null;
}>();

const emit = defineEmits<{
  (e: "open-conflicts"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const sync = useSyncStore();
const operationLock = useOperationLockStore();

const showProfileModal = ref(false);
const syncSubpageBusy = ref(false);
const stageRef = ref<HTMLElement | null>(null);
const trashPageRef = ref<InstanceType<typeof SettingsTrashPage> | null>(null);
const paneScrollMap = new Map<MeSubpage, number>();
const FALLBACK_APP_VERSION = __APP_VERSION__;

function setSubpageBusy(source: MeSubpage, busy: boolean) {
  if (ui.meSubpage !== source) return;
  syncSubpageBusy.value = busy;
}

watch(
  () => ui.meSubpage,
  async (next, prev) => {
    syncSubpageBusy.value = false;
    if (prev && stageRef.value) {
      const prevPane = stageRef.value.querySelector<HTMLElement>(`.me-pane[data-subpage="${prev}"]`);
      if (prevPane) {
        paneScrollMap.set(prev, prevPane.scrollTop);
      }
    }
    const direction = ui.meSubpageDirection;
    if (direction === "back") {
      const savedTop = paneScrollMap.get(next) ?? 0;
      if (next === "root") {
        paneScrollMap.clear();
      } else if (prev) {
        paneScrollMap.delete(prev);
      }
      await nextTick();
      if (ui.meSubpage !== next || !stageRef.value) return;
      const nextPane = stageRef.value.querySelector<HTMLElement>(`.me-pane[data-subpage="${next}"]`);
      if (nextPane) {
        nextPane.scrollTop = savedTop;
      }
    } else {
      paneScrollMap.delete(next);
    }
  },
);

watch(syncSubpageBusy, (busy) => {
  ui.meSubpageBackLocked = busy;
});

onBeforeUnmount(() => {
  paneScrollMap.clear();
  ui.meSubpageBackLocked = false;
});

const displayName = computed(() => ws.authorProfile?.nickname?.trim() || "作者");
const displayBio = computed(() => ws.authorProfile?.bio?.trim() || "");
const avatarInitial = computed(() => displayName.value.slice(0, 1) || "作");

const fontOptions: Array<{ value: FontPreset; label: string }> = [
  { value: "sans", label: "系统黑体" },
  { value: "serif", label: "思源宋体" },
  { value: "kai", label: "霞鹜文楷" },
  { value: "custom", label: "自定义字体" },
];

const currentThemeLabel = computed(() => {
  if (ui.theme === "paper") return "护眼暖纸";
  if (ui.theme === "dark") return "深灰暗黑";
  return "极简纯白";
});

const currentFontLabel = computed(() => {
  if (ui.typography.fontPreset === "custom") {
    return ui.customFontInfo?.displayName || "自定义字体";
  }
  return fontOptions.find((f) => f.value === ui.typography.fontPreset)?.label ?? "系统黑体";
});

const syncStatusSummary = computed(() => {
  if (!sync.isConfigured) return "尚未配置";
  if (sync.uiState === "syncing") return "正在同步…";
  if (sync.uiState === "pending_pull") return `有 ${sync.pendingPullCount} 项云端更新待确认`;
  if (sync.conflictCount > 0 || sync.uiState === "conflict") {
    return `发现 ${sync.conflictCount} 处冲突（同步已暂停）`;
  }
  if (sync.lastError) return "同步异常";
  if (sync.lastSyncedAt) {
    const t = formatShortDateTime(sync.lastSyncedAt);
    return t ? `已同步 · ${t}` : "已同步";
  }
  return "等待首次同步";
});

const subpageTitle = computed(() => {
  switch (ui.meSubpage) {
    case "sync":
      return "WebDAV 云同步";
    case "sync-server":
      return "服务器与账号配置";
    case "sync-policy":
      return "同步策略设置";
    case "sync-maintenance":
      return "同步维护与数据清理";
    case "trash":
      return "回收站";
    case "settings":
      return "设置";
    case "settings-appearance":
      return "外观与主题";
    case "settings-editor":
      return "编辑器与排版";
    case "settings-numbering":
      return "目录自动编号";
    case "settings-storage":
      return "本地存储";
    case "about":
      return "关于";
    default:
      return "我的";
  }
});

const meTransitionName = computed(() => {
  if (!ui.isMobileViewport) return "pk-tab-fade";
  return ui.meSubpageDirection === "back" ? "pk-page-back" : "pk-page-forward";
});

const isNavBlocked = computed(() => operationLock.isLocked || sync.syncing);
let manualSyncBusy = false;

function navigateSubpage(target: MeSubpage) {
  if (isNavBlocked.value) return;
  ui.navigateMeSubpage(target);
}

function handleOpenPendingPreview() {
  if (isNavBlocked.value) return;
  sync.openPendingPreview();
}

function handleOpenConflicts() {
  if (isNavBlocked.value) return;
  emit("open-conflicts");
}

function handleBackClick() {
  if (syncSubpageBusy.value || operationLock.isLocked) return;
  ui.goBackMeSubpage();
}

async function handleManualSync() {
  if (sync.conflictCount > 0) {
    if (isNavBlocked.value) return;
    emit("open-conflicts");
    return;
  }
  if (sync.hasPendingPull) {
    if (isNavBlocked.value) return;
    sync.openPendingPreview();
    return;
  }
  if (manualSyncBusy || isNavBlocked.value || sync.manualCooldownActive) {
    return;
  }
  manualSyncBusy = true;
  try {
    const flushed = await ws.flushPendingSaves();
    if (!flushed) {
      ws.setError("当前存在未保存成功的修改，请先重试保存后再同步");
      return;
    }
    if (sync.conflictCount > 0) {
      if (!isNavBlocked.value) emit("open-conflicts");
      return;
    }
    if (isNavBlocked.value || sync.manualCooldownActive) {
      return;
    }
    if (sync.hasPendingPull) {
      sync.openPendingPreview();
      return;
    }
    const report = await operationLock.runLocked(
      {
        title: "正在同步云端数据",
        detail: "请稍候，同步完成后即可继续操作",
        delayMs: 0,
      },
      () => sync.triggerSync(true, "manual"),
    );
    if (report) ws.showToast(report.message);
  } catch (err) {
    ws.setError(err);
  } finally {
    manualSyncBusy = false;
  }
}
</script>

<template>
  <div class="me-panel">
    <!-- Header with Back Navigation for Subpages -->
    <div class="panel-head">
      <div class="panel-head-left">
        <button
          v-if="ui.meSubpage !== 'root'"
          class="back-btn"
          title="返回上一级"
          :disabled="syncSubpageBusy || operationLock.isLocked"
          @click="handleBackClick"
        >
          <ArrowLeft :size="17" />
        </button>
        <h2>{{ subpageTitle }}</h2>
      </div>
      <button
        v-if="ui.meSubpage === 'trash' && ws.trashItems.length > 0"
        type="button"
        class="head-danger-btn"
        :disabled="syncSubpageBusy || operationLock.isLocked || Boolean(trashPageRef?.isInteractionDisabled?.())"
        @click="trashPageRef?.handleEmpty()"
      >
        清空回收站
      </button>
    </div>

    <div ref="stageRef" class="me-stage">
      <Transition :name="meTransitionName">
        <div :key="ui.meSubpage" :data-subpage="ui.meSubpage" class="me-pane">
          <div class="me-scroll" :class="{ 'wide-scroll': ui.meSubpage === 'settings-editor' }">
            <!-- Level 1: Root "Me" View -->
            <template v-if="ui.meSubpage === 'root'">
        <!-- Author Display Card -->
        <section class="card profile-display-card">
          <div class="profile-display-left">
            <div class="avatar-preview">
              <img
                v-if="ws.authorProfile?.avatarDataUrl"
                :src="ws.authorProfile.avatarDataUrl"
                alt="作者头像"
              />
              <span v-else>{{ avatarInitial }}</span>
            </div>
            <div class="profile-meta">
              <div class="profile-name">{{ displayName }}</div>
              <div v-if="displayBio" class="profile-bio">{{ displayBio }}</div>
              <div v-else class="profile-bio muted">点击右侧按钮可自定义头像、笔名与签名</div>
            </div>
          </div>
          <button class="btn-outline" :disabled="isNavBlocked" @click="showProfileModal = true">
            <Pencil :size="13" />
            <span>编辑资料</span>
          </button>
        </section>

        <!-- High-Frequency Entry List -->
        <section class="menu-card">
          <div
            class="entry-row clickable"
            :class="{ 'is-disabled': isNavBlocked }"
            role="button"
            :tabindex="isNavBlocked ? -1 : 0"
            :aria-disabled="isNavBlocked"
            @click="navigateSubpage('sync')"
            @keydown.enter.prevent="navigateSubpage('sync')"
            @keydown.space.prevent="navigateSubpage('sync')"
          >
            <div class="entry-icon tint-blue">
              <Cloud :size="17" />
            </div>
            <div class="entry-main">
              <div class="entry-title">WebDAV 云同步</div>
              <div
                class="entry-sub"
                :class="{
                  danger: sync.conflictCount > 0 || sync.uiState === 'conflict',
                  accent: sync.conflictCount === 0 && sync.uiState === 'pending_pull',
                }"
              >
                {{ syncStatusSummary }}
              </div>
            </div>
            <div class="entry-extra" @click.stop>
              <button
                v-if="sync.hasPendingPull"
                class="pill-accent"
                :disabled="isNavBlocked"
                @click="handleOpenPendingPreview"
              >
                <span>待确认 ({{ sync.pendingPullCount }})</span>
              </button>
              <button
                v-if="sync.conflictCount > 0"
                class="pill-danger"
                :disabled="isNavBlocked"
                @click="handleOpenConflicts"
              >
                <AlertTriangle :size="12" />
                <span>冲突 ({{ sync.conflictCount }})</span>
              </button>
              <button
                v-if="sync.isConfigured"
                class="mini-icon-btn"
                :disabled="isNavBlocked || sync.manualCooldownActive || sync.conflictCount > 0"
                :title="
                  sync.conflictCount > 0
                    ? '当前存在未解决冲突，同步已暂停，请先点击冲突按钮处理'
                    : '立即同步'
                "
                @click="handleManualSync"
              >
                <RefreshCw :size="14" :class="{ spin: sync.syncing }" />
              </button>
            </div>
            <ChevronRight :size="16" class="entry-arrow" />
          </div>

          <div class="row-divider" />

          <button class="entry-row" :disabled="isNavBlocked" @click="navigateSubpage('trash')">
            <div class="entry-icon tint-amber">
              <Trash2 :size="17" />
            </div>
            <div class="entry-main">
              <div class="entry-title">回收站</div>
              <div class="entry-sub">已软删除的书籍、章节、设定与笔记</div>
            </div>
            <span class="entry-badge">{{ ws.trashItems.length }} 项</span>
            <ChevronRight :size="16" class="entry-arrow" />
          </button>
        </section>

        <!-- Settings & About Main Entries -->
        <section class="menu-card">
          <button class="entry-row" :disabled="isNavBlocked" @click="navigateSubpage('settings')">
            <div class="entry-icon tint-indigo">
              <Settings :size="17" />
            </div>
            <div class="entry-main">
              <div class="entry-title">设置</div>
              <div class="entry-sub">外观主题、编辑器排版、目录编号与本地存储</div>
            </div>
            <ChevronRight :size="16" class="entry-arrow" />
          </button>

          <div class="row-divider" />

          <button class="entry-row" :disabled="isNavBlocked" @click="navigateSubpage('about')">
            <div class="entry-icon tint-slate">
              <Info :size="17" />
            </div>
            <div class="entry-main">
              <div class="entry-title">关于</div>
              <div class="entry-sub">纸鸢 (Paperkite) v{{ props.appInfo?.version ?? FALLBACK_APP_VERSION }}</div>
            </div>
            <ChevronRight :size="16" class="entry-arrow" />
          </button>
        </section>
      </template>

      <!-- Level 2: Settings Category List -->
      <template v-else-if="ui.meSubpage === 'settings'">
        <section class="menu-card">
          <button class="entry-row" :disabled="isNavBlocked" @click="navigateSubpage('settings-appearance')">
            <div class="entry-icon tint-indigo">
              <Palette :size="17" />
            </div>
            <div class="entry-main">
              <div class="entry-title">外观与主题</div>
              <div class="entry-sub">当前主题：{{ currentThemeLabel }}</div>
            </div>
            <ChevronRight :size="16" class="entry-arrow" />
          </button>

          <div class="row-divider" />

          <button class="entry-row" :disabled="isNavBlocked" @click="navigateSubpage('settings-editor')">
            <div class="entry-icon tint-blue">
              <Type :size="17" />
            </div>
            <div class="entry-main">
              <div class="entry-title">编辑器与排版</div>
              <div class="entry-sub">
                {{ currentFontLabel }} · {{ ui.typography.fontSize }}px ·
                {{ ui.typography.docFormatting.chapter.firstLineIndent ? "首行缩进" : "无缩进" }} ·
                {{ formatBlankLineModeLabel(ui.typography.docFormatting.chapter.paragraphBlankLine) }}
              </div>
            </div>
            <ChevronRight :size="16" class="entry-arrow" />
          </button>

          <div class="row-divider" />

          <button class="entry-row" :disabled="isNavBlocked" @click="navigateSubpage('settings-numbering')">
            <div class="entry-icon tint-amber">
              <Hash :size="17" />
            </div>
            <div class="entry-main">
              <div class="entry-title">目录自动编号</div>
              <div class="entry-sub">
                {{ formatNumberingPreview("volume", ui.numbering.volumeStyle) }} /
                {{ formatNumberingPreview("chapter", ui.numbering.chapterStyle) }}
              </div>
            </div>
            <ChevronRight :size="16" class="entry-arrow" />
          </button>

          <div class="row-divider" />

          <button class="entry-row" :disabled="isNavBlocked" @click="navigateSubpage('settings-storage')">
            <div class="entry-icon tint-slate">
              <HardDrive :size="17" />
            </div>
            <div class="entry-main">
              <div class="entry-title">本地存储</div>
              <div class="entry-sub">自动保存、历史快照、工作区目录与运行日志</div>
            </div>
            <ChevronRight :size="16" class="entry-arrow" />
          </button>
        </section>
      </template>

      <!-- Level 3A: Appearance & Theme -->
      <SettingsAppearancePage v-else-if="ui.meSubpage === 'settings-appearance'" />

      <!-- Level 3B: Editor & Typography -->
      <SettingsEditorPage
        v-else-if="ui.meSubpage === 'settings-editor'"
        @busy-change="setSubpageBusy('settings-editor', $event)"
      />

      <!-- Level 3C: Catalog Auto-Numbering -->
      <SettingsNumberingPage v-else-if="ui.meSubpage === 'settings-numbering'" />

      <!-- Level 3D: Local Storage -->
      <SettingsStoragePage
        v-else-if="ui.meSubpage === 'settings-storage'"
        :app-info="props.appInfo"
        @busy-change="setSubpageBusy('settings-storage', $event)"
      />

      <!-- Level 2C: WebDAV Cloud Sync Overview & Subpages -->
      <SettingsSyncPage
        v-else-if="ui.meSubpage === 'sync'"
        @open-conflicts="emit('open-conflicts')"
        @busy-change="setSubpageBusy('sync', $event)"
      />

      <SettingsSyncServerPage
        v-else-if="ui.meSubpage === 'sync-server'"
        @busy-change="setSubpageBusy('sync-server', $event)"
      />

      <SettingsSyncPolicyPage
        v-else-if="ui.meSubpage === 'sync-policy'"
        @busy-change="setSubpageBusy('sync-policy', $event)"
      />

      <SettingsSyncMaintenancePage
        v-else-if="ui.meSubpage === 'sync-maintenance'"
        @busy-change="setSubpageBusy('sync-maintenance', $event)"
      />

      <!-- Level 2D: Trash -->
      <SettingsTrashPage
        v-else-if="ui.meSubpage === 'trash'"
        ref="trashPageRef"
        @busy-change="setSubpageBusy('trash', $event)"
      />

            <!-- Level 2B: About -->
            <SettingsAboutPage
              v-else-if="ui.meSubpage === 'about'"
              :app-info="props.appInfo"
              @busy-change="setSubpageBusy('about', $event)"
            />
          </div>
        </div>
      </Transition>
    </div>

    <AppDialogPortal>
      <AuthorProfileModal v-if="showProfileModal" @close="showProfileModal = false" />
    </AppDialogPortal>
  </div>
</template>

<style scoped src="./settings/settingsShared.css"></style>
<style scoped>
.me-panel {
  display: flex;
  flex-direction: column;
  width: 100%;
  min-width: 0;
  height: 100%;
  min-height: 0;
}

.panel-head {
  padding: 16px 28px 10px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex-shrink: 0;
}

.panel-head-left {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
}

.head-danger-btn {
  padding: 5px 10px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  font-weight: 500;
  color: var(--status-danger);
  flex-shrink: 0;
  white-space: nowrap;
}

.head-danger-btn:active:not(:disabled) {
  background: rgba(220, 38, 38, 0.08);
}

.head-danger-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.back-btn {
  width: 30px;
  height: 30px;
  margin-left: -6px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-primary);
}

.back-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.panel-head h2 {
  margin: 0;
  font-size: 16px;
  font-weight: 600;
  color: var(--text-primary);
}

.me-stage {
  position: relative;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.me-pane {
  position: absolute;
  inset: 0;
  overflow-y: auto;
  background: var(--bg-canvas);
}

.me-scroll {
  padding: 6px 28px 40px;
  display: flex;
  flex-direction: column;
  gap: 14px;
  max-width: 760px;
  width: 100%;
}

.me-scroll.wide-scroll {
  max-width: 1040px;
}

.profile-display-card {
  flex-direction: row;
  align-items: center;
  justify-content: space-between;
  gap: 16px;
  flex-wrap: wrap;
}

.profile-display-left {
  display: flex;
  align-items: center;
  gap: 14px;
  min-width: 0;
  flex: 1;
}

.avatar-preview {
  width: 60px;
  height: 60px;
  border-radius: 50%;
  overflow: hidden;
  border: 2px solid var(--border-subtle);
  background: var(--accent-soft);
  color: var(--accent);
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 22px;
  font-weight: 700;
  flex-shrink: 0;
}

.avatar-preview img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.profile-meta {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.profile-name {
  font-size: 17px;
  font-weight: 700;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.profile-bio {
  font-size: 12.5px;
  color: var(--text-secondary);
  line-height: 1.45;
}

.profile-bio.muted {
  color: var(--text-muted);
}

.entry-extra {
  display: flex;
  align-items: center;
  gap: 6px;
}

.entry-badge {
  font-size: 12px;
  color: var(--text-muted);
  flex-shrink: 0;
}

.mini-icon-btn {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  background: var(--bg-subtle);
}

.mini-icon-btn:active:not(:disabled) {
  background: var(--bg-active);
  color: var(--accent);
}

.entry-row:disabled,
.entry-row.is-disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.entry-row.is-disabled:active {
  background: transparent;
}

.pill-accent:disabled,
.pill-danger:disabled,
.mini-icon-btn:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

@media (hover: hover) and (pointer: fine) {
  .back-btn:hover:not(:disabled) {
    background: var(--bg-hover);
  }

  .head-danger-btn:hover:not(:disabled) {
    background: rgba(220, 38, 38, 0.08);
  }

  .mini-icon-btn:hover:not(:disabled) {
    background: var(--bg-active);
    color: var(--accent);
  }

  .entry-row.is-disabled:hover {
    background: transparent;
  }
}

@media (max-width: 767px) {
  .panel-head {
    padding: 12px 14px 8px;
  }

  .me-scroll {
    padding: 4px 14px 28px;
    gap: 12px;
  }
}
</style>
