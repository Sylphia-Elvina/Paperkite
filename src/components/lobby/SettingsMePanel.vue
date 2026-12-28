<script setup lang="ts">
import { computed, ref } from "vue";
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
import AuthorProfileModal from "@/components/lobby/AuthorProfileModal.vue";
import SettingsAboutPage from "@/components/lobby/settings/SettingsAboutPage.vue";
import SettingsAppearancePage from "@/components/lobby/settings/SettingsAppearancePage.vue";
import SettingsEditorPage from "@/components/lobby/settings/SettingsEditorPage.vue";
import SettingsNumberingPage from "@/components/lobby/settings/SettingsNumberingPage.vue";
import SettingsStoragePage from "@/components/lobby/settings/SettingsStoragePage.vue";
import { useSyncStore } from "@/stores/sync";
import { formatBlankLineModeLabel, useUiStore, type FontPreset } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import { formatErrorMessage } from "@/utils/error";
import { formatNumberingPreview } from "@/utils/numbering";

const props = defineProps<{
  appInfo: AppInfo | null;
}>();

const emit = defineEmits<{
  (e: "open-sync-modal"): void;
  (e: "open-conflicts"): void;
  (e: "open-trash"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const sync = useSyncStore();

const showProfileModal = ref(false);
const FALLBACK_APP_VERSION = __APP_VERSION__;

const displayName = computed(() => ws.authorProfile?.nickname?.trim() || "作者");
const displayBio = computed(() => ws.authorProfile?.bio?.trim() || "");
const avatarInitial = computed(() => displayName.value.slice(0, 1) || "作");

const fontOptions: Array<{ value: FontPreset; label: string }> = [
  { value: "sans", label: "系统黑体" },
  { value: "serif", label: "思源宋体" },
  { value: "kai", label: "霞鹜文楷" },
];

const currentThemeLabel = computed(() => {
  if (ui.theme === "paper") return "护眼暖纸";
  if (ui.theme === "dark") return "深灰暗黑";
  return "极简纯白";
});

const currentFontLabel = computed(
  () => fontOptions.find((f) => f.value === ui.typography.fontPreset)?.label ?? "系统黑体",
);

const syncStatusSummary = computed(() => {
  if (!sync.isConfigured) return "尚未配置";
  if (sync.uiState === "syncing") return "正在同步…";
  if (sync.uiState === "pending_pull") return `有 ${sync.pendingPullCount} 项云端更新待确认`;
  if (sync.uiState === "conflict") return `发现 ${sync.conflictCount} 处冲突`;
  if (sync.lastError) return "同步异常";
  if (sync.lastSyncedAt) {
    const t = new Date(sync.lastSyncedAt).toLocaleString("zh-CN", {
      month: "2-digit",
      day: "2-digit",
      hour: "2-digit",
      minute: "2-digit",
      hour12: false,
    });
    return `已同步 · ${t}`;
  }
  return "等待首次同步";
});

const subpageTitle = computed(() => {
  switch (ui.meSubpage) {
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

async function handleManualSync() {
  if (sync.hasPendingPull) {
    sync.openPendingPreview();
    return;
  }
  try {
    const report = await sync.triggerSync(true, "manual");
    if (report) ws.showToast(report.message);
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}
</script>

<template>
  <div class="me-panel">
    <!-- Header with Back Navigation for Subpages -->
    <div class="panel-head">
      <button
        v-if="ui.meSubpage !== 'root'"
        class="back-btn"
        title="返回上一级"
        @click="ui.goBackMeSubpage()"
      >
        <ArrowLeft :size="17" />
      </button>
      <h2>{{ subpageTitle }}</h2>
    </div>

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
          <button class="btn-outline" @click="showProfileModal = true">
            <Pencil :size="13" />
            <span>编辑资料</span>
          </button>
        </section>

        <!-- High-Frequency Entry List -->
        <section class="menu-card">
          <div class="entry-row clickable" @click="emit('open-sync-modal')">
            <div class="entry-icon tint-blue">
              <Cloud :size="17" />
            </div>
            <div class="entry-main">
              <div class="entry-title">WebDAV 云同步</div>
              <div
                class="entry-sub"
                :class="{
                  danger: sync.uiState === 'conflict',
                  accent: sync.uiState === 'pending_pull',
                }"
              >
                {{ syncStatusSummary }}
              </div>
            </div>
            <div class="entry-extra" @click.stop>
              <button
                v-if="sync.hasPendingPull"
                class="pill-accent"
                @click="sync.openPendingPreview()"
              >
                <span>待确认 ({{ sync.pendingPullCount }})</span>
              </button>
              <button
                v-if="sync.conflictCount > 0"
                class="pill-danger"
                @click="emit('open-conflicts')"
              >
                <AlertTriangle :size="12" />
                <span>冲突 ({{ sync.conflictCount }})</span>
              </button>
              <button
                v-if="sync.isConfigured"
                class="mini-icon-btn"
                :disabled="sync.syncing || sync.manualCooldownActive"
                title="立即同步"
                @click="handleManualSync"
              >
                <RefreshCw :size="14" :class="{ spin: sync.syncing }" />
              </button>
            </div>
            <ChevronRight :size="16" class="entry-arrow" />
          </div>

          <div class="row-divider" />

          <button class="entry-row" @click="emit('open-trash')">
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
          <button class="entry-row" @click="ui.meSubpage = 'settings'">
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

          <button class="entry-row" @click="ui.meSubpage = 'about'">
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
          <button class="entry-row" @click="ui.meSubpage = 'settings-appearance'">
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

          <button class="entry-row" @click="ui.meSubpage = 'settings-editor'">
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

          <button class="entry-row" @click="ui.meSubpage = 'settings-numbering'">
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

          <button class="entry-row" @click="ui.meSubpage = 'settings-storage'">
            <div class="entry-icon tint-slate">
              <HardDrive :size="17" />
            </div>
            <div class="entry-main">
              <div class="entry-title">本地存储</div>
              <div class="entry-sub">查看本地工作区目录</div>
            </div>
            <ChevronRight :size="16" class="entry-arrow" />
          </button>
        </section>
      </template>

      <!-- Level 3A: Appearance & Theme -->
      <SettingsAppearancePage v-else-if="ui.meSubpage === 'settings-appearance'" />

      <!-- Level 3B: Editor & Typography -->
      <SettingsEditorPage v-else-if="ui.meSubpage === 'settings-editor'" />

      <!-- Level 3C: Catalog Auto-Numbering -->
      <SettingsNumberingPage v-else-if="ui.meSubpage === 'settings-numbering'" />

      <!-- Level 3D: Local Storage -->
      <SettingsStoragePage v-else-if="ui.meSubpage === 'settings-storage'" :app-info="props.appInfo" />

      <!-- Level 2B: About -->
      <SettingsAboutPage v-else-if="ui.meSubpage === 'about'" :app-info="props.appInfo" />
    </div>

    <AuthorProfileModal v-if="showProfileModal" @close="showProfileModal = false" />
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
  gap: 8px;
  flex-shrink: 0;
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

.back-btn:hover {
  background: var(--bg-hover);
}

.panel-head h2 {
  margin: 0;
  font-size: 16px;
  font-weight: 600;
  color: var(--text-primary);
}

.me-scroll {
  flex: 1;
  overflow-y: auto;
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

.entry-row {
  width: 100%;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 11px 12px;
  border-radius: var(--radius-sm);
  text-align: left;
  transition: background var(--transition-fast);
}

.entry-row.clickable {
  cursor: pointer;
}

.entry-row:hover {
  background: var(--bg-hover);
}

.entry-icon {
  width: 34px;
  height: 34px;
  border-radius: 8px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
}

.entry-icon.tint-indigo {
  background: var(--accent-soft);
  color: var(--accent);
}

.entry-icon.tint-blue {
  background: rgba(59, 130, 246, 0.12);
  color: #3b82f6;
}

.entry-icon.tint-amber {
  background: rgba(245, 158, 11, 0.14);
  color: var(--status-warn);
}

.entry-icon.tint-slate {
  background: var(--bg-subtle);
  color: var(--text-secondary);
}

.entry-main {
  flex: 1;
  min-width: 0;
}

.entry-title {
  font-size: 14px;
  font-weight: 500;
  color: var(--text-primary);
}

.entry-sub {
  margin-top: 2px;
  font-size: 12px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.entry-sub.danger {
  color: var(--status-danger);
}

.entry-sub.accent {
  color: var(--accent);
  font-weight: 500;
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

.entry-arrow {
  color: var(--text-muted);
  flex-shrink: 0;
}

.row-divider {
  height: 1px;
  background: var(--border-subtle);
  margin: 0 12px;
}

.pill-danger {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 3px 8px;
  border-radius: 999px;
  background: rgba(220, 38, 38, 0.12);
  color: var(--status-danger);
  font-size: 11.5px;
  font-weight: 600;
}

.pill-accent {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 3px 8px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 11.5px;
  font-weight: 600;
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

.mini-icon-btn:hover:not(:disabled) {
  background: var(--bg-active);
  color: var(--accent);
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
