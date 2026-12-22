<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { formatErrorMessage } from "@/utils/error";
import {
  AlertTriangle,
  ArrowLeft,
  CheckCircle2,
  ChevronRight,
  Cloud,
  Copy,
  Download,
  ExternalLink,
  FolderOpen,
  HardDrive,
  Hash,
  Info,
  Palette,
  Pencil,
  RefreshCw,
  RotateCcw,
  Settings,
  Trash2,
  Type,
} from "@lucide/vue";
import appIconUrl from "@/assets/app-icon.svg";
import { api, isTauriRuntime, type AppInfo } from "@/api/tauri";
import AuthorProfileModal from "@/components/lobby/AuthorProfileModal.vue";
import { useSyncStore } from "@/stores/sync";
import { useUiStore, type FontPreset } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { LogInfo, UpdateCheckResult, UpdateDownloadProgress } from "@/types/models";
import {
  CHAPTER_STYLE_OPTIONS,
  COUNT_MODE_OPTIONS,
  VOLUME_STYLE_OPTIONS,
  formatNumberingPreview,
} from "@/utils/numbering";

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
const checkingUpdate = ref(false);
const updateResult = ref<UpdateCheckResult | null>(null);
const updateError = ref<string | null>(null);
const installingUpdate = ref(false);
const downloadProgress = ref<UpdateDownloadProgress | null>(null);
const logInfo = ref<LogInfo | null>(null);
const clearingLogs = ref(false);
let unlistenDownloadProgress: UnlistenFn | null = null;
const FALLBACK_APP_VERSION = __APP_VERSION__;
const FALLBACK_RELEASES_URL = "https://github.com/Sylphia-Elvina/Paperkite/releases";

const displayName = computed(() => ws.authorProfile?.nickname?.trim() || "作者");
const displayBio = computed(() => ws.authorProfile?.bio?.trim() || "");
const avatarInitial = computed(() => displayName.value.slice(0, 1) || "作");

const isMobilePlatform = computed(
  () => props.appInfo?.platform === "android" || props.appInfo?.platform === "ios",
);

const isWindowsPlatform = computed(() => props.appInfo?.platform === "windows");

const canAutoUpdateWindows = computed(() => {
  if (!isTauriRuntime() || !isWindowsPlatform.value || !updateResult.value?.downloadUrl) {
    return false;
  }
  const target = (updateResult.value.assetName || updateResult.value.downloadUrl).toLowerCase();
  return target.endsWith(".exe");
});

function formatBytesMb(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatLogSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

async function refreshLogInfo() {
  if (!isTauriRuntime()) return;
  try {
    logInfo.value = await api.getLogInfo();
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function handleOpenLogsFolder() {
  if (!isTauriRuntime()) return;
  try {
    await api.openLogsFolder();
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function handleClearLogs() {
  if (!isTauriRuntime() || clearingLogs.value) return;
  clearingLogs.value = true;
  try {
    logInfo.value = await api.clearLogs();
    ws.showToast("运行日志已清空");
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  } finally {
    clearingLogs.value = false;
  }
}

watch(
  () => ui.meSubpage,
  (sub) => {
    if (sub === "settings-storage") {
      void refreshLogInfo();
    }
  },
  { immediate: true },
);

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
  try {
    const report = await sync.triggerSync(true);
    if (report) ws.showToast(report.message);
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function handleOpenFolder() {
  if (!isTauriRuntime()) return;
  try {
    await api.openWorkspaceFolder();
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

function formatPublishedDate(iso: string | null): string {
  if (!iso) return "";
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return "";
  return date.toLocaleDateString("zh-CN", {
    year: "numeric",
    month: "2-digit",
    day: "2-digit",
  });
}

async function handleCheckUpdate() {
  if (checkingUpdate.value) return;
  checkingUpdate.value = true;
  updateError.value = null;
  try {
    if (!isTauriRuntime()) {
      updateResult.value = {
        currentVersion: props.appInfo?.version ?? FALLBACK_APP_VERSION,
        latestVersion: null,
        hasUpdate: false,
        status: "no_release",
        releaseUrl: FALLBACK_RELEASES_URL,
        downloadUrl: null,
        assetName: null,
        publishedAt: null,
        releaseNotes: null,
      };
      return;
    }
    updateResult.value = await api.checkAppUpdate();
  } catch (err) {
    updateResult.value = null;
    updateError.value = formatErrorMessage(err);
  } finally {
    checkingUpdate.value = false;
  }
}

async function openExternalLink(url: string) {
  if (isTauriRuntime() && !isMobilePlatform.value) {
    try {
      await api.openExternalUrl(url);
      return;
    } catch {
      // Fall back to window.open below
    }
  }
  const opened = window.open(url, "_blank", "noopener,noreferrer");
  if (!opened) {
    await handleCopyLink(url);
  }
}

async function handleCopyLink(url: string) {
  try {
    await navigator.clipboard.writeText(url);
    ws.showToast("已复制链接到剪贴板");
  } catch {
    ws.showToast("复制失败，请手动前往 GitHub 发布页");
  }
}

async function handleWindowsAutoUpdate() {
  if (installingUpdate.value || !updateResult.value?.downloadUrl) return;
  installingUpdate.value = true;
  updateError.value = null;
  downloadProgress.value = {
    downloadedBytes: 0,
    totalBytes: null,
    percent: 0,
    stage: "downloading",
  };

  try {
    if (unlistenDownloadProgress) {
      unlistenDownloadProgress();
      unlistenDownloadProgress = null;
    }
    unlistenDownloadProgress = await listen<UpdateDownloadProgress>(
      "update-download-progress",
      (event) => {
        downloadProgress.value = event.payload;
      },
    );

    await ws.flushPendingSaves();
    if (sync.isConfigured) {
      await sync.syncBeforeLeave().catch(() => {});
    }

    await api.downloadAndInstallUpdate(
      updateResult.value.downloadUrl,
      updateResult.value.assetName,
    );
    ws.showToast("安装包已就绪，正在自动覆盖更新并重启…");
  } catch (err) {
    updateError.value = formatErrorMessage(err);
    installingUpdate.value = false;
    downloadProgress.value = null;
    if (unlistenDownloadProgress) {
      unlistenDownloadProgress();
      unlistenDownloadProgress = null;
    }
  }
}

onBeforeUnmount(() => {
  if (unlistenDownloadProgress) {
    unlistenDownloadProgress();
    unlistenDownloadProgress = null;
  }
});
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

    <div class="me-scroll">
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
              <div class="entry-sub" :class="{ danger: sync.uiState === 'conflict' }">
                {{ syncStatusSummary }}
              </div>
            </div>
            <div class="entry-extra" @click.stop>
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
                {{ ui.typography.firstLineIndent ? "首行缩进" : "无缩进" }} ·
                {{ ui.typography.paragraphBlankLine ? "段间空行" : "紧凑段落" }}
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
      <template v-else-if="ui.meSubpage === 'settings-appearance'">
        <section class="card">
          <div class="card-title">主题选择</div>
          <div class="theme-picker">
            <button
              class="theme-chip"
              :class="{ active: ui.theme === 'light' }"
              @click="ui.setTheme('light')"
            >
              <span class="swatch swatch-light" />
              <div class="chip-text">
                <strong>极简纯白</strong>
                <span>清爽通透</span>
              </div>
            </button>

            <button
              class="theme-chip"
              :class="{ active: ui.theme === 'paper' }"
              @click="ui.setTheme('paper')"
            >
              <span class="swatch swatch-paper" />
              <div class="chip-text">
                <strong>护眼暖纸</strong>
                <span>柔和纸感</span>
              </div>
            </button>

            <button
              class="theme-chip"
              :class="{ active: ui.theme === 'dark' }"
              @click="ui.setTheme('dark')"
            >
              <span class="swatch swatch-dark" />
              <div class="chip-text">
                <strong>深灰暗黑</strong>
                <span>低眩夜间</span>
              </div>
            </button>
          </div>
        </section>
      </template>

      <!-- Level 3B: Editor & Typography -->
      <template v-else-if="ui.meSubpage === 'settings-editor'">
        <section class="card">
          <div class="card-head-row">
            <div class="card-title">正文排版</div>
            <button class="btn-ghost small" @click="ui.resetTypography()">
              <RotateCcw :size="13" />
              <span>恢复默认排版</span>
            </button>
          </div>

          <div class="typo-grid">
            <div class="typo-item full-span">
              <span class="typo-label">正文字体</span>
              <div class="seg-group">
                <button
                  v-for="opt in fontOptions"
                  :key="opt.value"
                  class="seg-btn"
                  :class="{ active: ui.typography.fontPreset === opt.value }"
                  @click="ui.typography.fontPreset = opt.value"
                >
                  {{ opt.label }}
                </button>
              </div>
            </div>

            <label class="typo-item">
              <div class="typo-label-row">
                <span>字号</span>
                <strong>{{ ui.typography.fontSize }}px</strong>
              </div>
              <input v-model.number="ui.typography.fontSize" type="range" min="13" max="24" step="1" />
            </label>

            <label class="typo-item">
              <div class="typo-label-row">
                <span>行距</span>
                <strong>{{ ui.typography.lineHeight.toFixed(2) }}</strong>
              </div>
              <input v-model.number="ui.typography.lineHeight" type="range" min="1.4" max="2.4" step="0.05" />
            </label>

            <label class="typo-item">
              <div class="typo-label-row">
                <span>段距</span>
                <strong>{{ ui.typography.paragraphSpacing.toFixed(1) }}em</strong>
              </div>
              <input
                v-model.number="ui.typography.paragraphSpacing"
                type="range"
                min="0"
                max="2.0"
                step="0.1"
              />
            </label>

            <label class="typo-item">
              <div class="typo-label-row">
                <span>版心宽度</span>
                <strong>{{ ui.typography.maxWidth }}px</strong>
              </div>
              <input v-model.number="ui.typography.maxWidth" type="range" min="560" max="960" step="20" />
            </label>

            <label class="typo-item checkbox-item">
              <input v-model="ui.typography.firstLineIndent" type="checkbox" />
              <span>首行缩进</span>
            </label>

            <label class="typo-item checkbox-item">
              <input v-model="ui.typography.paragraphBlankLine" type="checkbox" />
              <span>段间空行</span>
            </label>
          </div>
        </section>
      </template>

      <!-- Level 3C: Catalog Auto-Numbering -->
      <template v-else-if="ui.meSubpage === 'settings-numbering'">
        <section class="card">
          <div>
            <div class="card-title">全局默认编号规则</div>
            <div class="card-sub">
              新建分卷或章节时自动预填序号前缀，可在各书目录栏右上角单独覆盖
            </div>
          </div>

          <div class="numbering-grid">
            <label class="field">
              <span>分卷编号格式（预览：{{ formatNumberingPreview("volume", ui.numbering.volumeStyle) }}）</span>
              <select v-model="ui.numbering.volumeStyle" class="select-input">
                <option v-for="opt in VOLUME_STYLE_OPTIONS" :key="opt.value" :value="opt.value">
                  {{ opt.label }}（{{ opt.sample }}）
                </option>
              </select>
            </label>

            <label class="field">
              <span>章节编号格式（预览：{{ formatNumberingPreview("chapter", ui.numbering.chapterStyle) }}）</span>
              <select v-model="ui.numbering.chapterStyle" class="select-input">
                <option v-for="opt in CHAPTER_STYLE_OPTIONS" :key="opt.value" :value="opt.value">
                  {{ opt.label }}（{{ opt.sample }}）
                </option>
              </select>
            </label>
          </div>

          <div class="count-mode-row">
            <button
              v-for="mode in COUNT_MODE_OPTIONS"
              :key="mode.value"
              class="mode-card"
              :class="{ active: ui.numbering.chapterCountMode === mode.value }"
              @click="ui.numbering.chapterCountMode = mode.value"
            >
              <strong>{{ mode.label }}</strong>
              <span>{{ mode.desc }}</span>
            </button>
          </div>
        </section>
      </template>

      <!-- Level 3D: Local Storage -->
      <template v-else-if="ui.meSubpage === 'settings-storage'">
        <section class="card">
          <div class="card-title">本地工作区目录</div>
          <div class="card-sub">所有稿件、设定、大纲、笔记与本地快照均以开放文件形式保存在本机目录。</div>
          <div class="path-row">
            <code class="path-box">{{ props.appInfo?.workspacePath || "本地工作区目录" }}</code>
            <button v-if="!isMobilePlatform" class="btn-outline" @click="handleOpenFolder">
              <FolderOpen :size="14" />
              <span>打开文件夹</span>
            </button>
          </div>
        </section>

        <section class="card">
          <div class="card-head-row">
            <div>
              <div class="card-title">运行日志</div>
              <div class="card-sub">
                自动记录运行报错与异常，单文件上限 1 MB、最多轮转保留 4 份（总上限 4 MB），高频重复报错会自动合并，防止占用过大空间。
              </div>
            </div>
          </div>
          <div class="path-row">
            <code class="path-box">{{ logInfo?.dirPath || "本地日志目录" }}</code>
            <button v-if="!isMobilePlatform" class="btn-outline" @click="handleOpenLogsFolder">
              <FolderOpen :size="14" />
              <span>打开日志目录</span>
            </button>
          </div>
          <div class="log-meta-row">
            <span class="log-size-text">
              当前占用：{{ formatLogSize(logInfo?.totalBytes ?? 0) }} / 上限
              {{ formatLogSize(logInfo?.maxTotalBytes ?? 4 * 1024 * 1024) }}
              （{{ logInfo?.fileCount ?? 0 }} 个文件）
            </span>
            <button
              class="btn-ghost small"
              :disabled="clearingLogs || (logInfo?.totalBytes ?? 0) === 0"
              @click="handleClearLogs"
            >
              <Trash2 :size="13" />
              <span>{{ clearingLogs ? "清空中…" : "清空日志" }}</span>
            </button>
          </div>
        </section>
      </template>

      <!-- Level 2B: About -->
      <template v-else-if="ui.meSubpage === 'about'">
        <section class="card about-hero-card">
          <img :src="appIconUrl" alt="纸鸢图标" class="about-icon" />
          <div class="about-name">纸鸢 · Paperkite</div>
          <div class="about-ver">
            v{{ props.appInfo?.version ?? FALLBACK_APP_VERSION }} · Schema v{{ props.appInfo?.schemaVersion ?? 1 }}
          </div>
          <p class="about-desc">
            面向长篇小说创作的离线优先跨端工作台。坚持正文纯文本无侵入、原子存盘防丢稿、以及自带存储（BYOS）WebDAV 增量同步。
          </p>
        </section>

        <section class="card update-card">
          <div class="update-head">
            <div class="update-title-group">
              <div class="card-title">版本更新</div>
              <div class="card-sub">手动连接 GitHub Releases 检查最新双端版本。</div>
            </div>
            <button class="btn-outline" :disabled="checkingUpdate" @click="handleCheckUpdate">
              <RefreshCw :size="14" :class="{ spin: checkingUpdate }" />
              <span>{{ checkingUpdate ? "检查中…" : "检查更新" }}</span>
            </button>
          </div>

          <div v-if="updateError" class="update-status is-error">
            <AlertTriangle :size="15" class="status-ico" />
            <div class="status-body">
              <div class="status-text">{{ updateError }}</div>
              <div class="update-actions">
                <button class="btn-ghost small" @click="openExternalLink(FALLBACK_RELEASES_URL)">
                  <ExternalLink :size="13" />
                  <span>前往发布页</span>
                </button>
              </div>
            </div>
          </div>

          <div
            v-else-if="updateResult && updateResult.hasUpdate"
            class="update-status is-available"
          >
            <div class="available-head">
              <strong>发现新版本 v{{ updateResult.latestVersion }}</strong>
              <span v-if="formatPublishedDate(updateResult.publishedAt)" class="release-date">
                {{ formatPublishedDate(updateResult.publishedAt) }}
              </span>
            </div>
            <pre v-if="updateResult.releaseNotes" class="release-notes">{{
              updateResult.releaseNotes
            }}</pre>
            <div v-if="installingUpdate && downloadProgress" class="update-progress">
              <div class="progress-head">
                <span>
                  {{
                    downloadProgress.stage === "launching"
                      ? "下载完成，正在拉起覆盖安装并重启…"
                      : "正在下载更新包…"
                  }}
                </span>
                <span class="progress-nums">
                  {{ formatBytesMb(downloadProgress.downloadedBytes) }}
                  <template v-if="downloadProgress.totalBytes">
                    / {{ formatBytesMb(downloadProgress.totalBytes) }}
                  </template>
                  <template v-if="downloadProgress.percent !== null">
                    （{{ downloadProgress.percent }}%）
                  </template>
                </span>
              </div>
              <div class="progress-track">
                <div
                  class="progress-fill"
                  :style="{ width: `${downloadProgress.percent ?? 100}%` }"
                />
              </div>
            </div>
            <div class="update-actions">
              <button
                v-if="canAutoUpdateWindows"
                class="btn-primary small"
                :disabled="installingUpdate"
                :title="updateResult.assetName || '自动下载并覆盖更新'"
                @click="handleWindowsAutoUpdate"
              >
                <Download :size="13" />
                <span>{{
                  installingUpdate
                    ? downloadProgress?.stage === "launching"
                      ? "正在启动安装…"
                      : `正在下载 ${downloadProgress?.percent ?? 0}%`
                    : "立即更新（自动覆盖安装）"
                }}</span>
              </button>
              <button
                v-else
                class="btn-primary small"
                :title="updateResult.assetName || '打开下载链接'"
                @click="openExternalLink(updateResult.downloadUrl || updateResult.releaseUrl)"
              >
                <Download :size="13" />
                <span>{{ updateResult.assetName ? "下载安装包" : "前往下载新版本" }}</span>
              </button>
              <button
                class="btn-outline small"
                :disabled="installingUpdate"
                @click="openExternalLink(updateResult.releaseUrl)"
              >
                <ExternalLink :size="13" />
                <span>查看发布页</span>
              </button>
              <button
                class="btn-ghost small"
                :disabled="installingUpdate"
                @click="handleCopyLink(updateResult.downloadUrl || updateResult.releaseUrl)"
              >
                <Copy :size="13" />
                <span>复制链接</span>
              </button>
            </div>
          </div>

          <div v-else-if="updateResult" class="update-status is-latest">
            <CheckCircle2 :size="15" class="status-ico ok" />
            <div class="status-body">
              <div class="status-text">
                <template v-if="updateResult.status === 'no_release'">
                  当前版本 v{{ updateResult.currentVersion }}（暂未检测到已发布的线上版本）
                </template>
                <template v-else>
                  当前已是最新版本（v{{ updateResult.currentVersion }}）
                </template>
              </div>
              <button
                class="btn-ghost small"
                @click="openExternalLink(updateResult.releaseUrl)"
              >
                <ExternalLink :size="13" />
                <span>GitHub 发布页</span>
              </button>
            </div>
          </div>
        </section>
      </template>
    </div>

    <AuthorProfileModal v-if="showProfileModal" @close="showProfileModal = false" />
  </div>
</template>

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

.card,
.menu-card {
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
}

.card {
  padding: 18px 20px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.menu-card {
  padding: 6px;
  display: flex;
  flex-direction: column;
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

.card-head-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.card-title {
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
}

.card-sub {
  font-size: 12.5px;
  color: var(--text-secondary);
  margin-top: 2px;
}

.theme-picker {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 10px;
}

.theme-chip {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 12px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
  text-align: left;
  transition: border-color var(--transition-fast), background var(--transition-fast);
}

.theme-chip:hover {
  border-color: var(--border-strong);
}

.theme-chip.active {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.swatch {
  width: 26px;
  height: 26px;
  border-radius: 50%;
  flex-shrink: 0;
  border: 1px solid rgba(128, 128, 128, 0.3);
}

.swatch-light {
  background: #ffffff;
}

.swatch-paper {
  background: #fbf6ec;
}

.swatch-dark {
  background: #18191b;
}

.chip-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.chip-text strong {
  color: var(--text-primary);
  font-size: 13px;
}

.chip-text span {
  color: var(--text-muted);
  font-size: 11.5px;
}

.typo-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 14px 18px;
}

.typo-item {
  display: flex;
  flex-direction: column;
  gap: 6px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.typo-item.full-span {
  grid-column: 1 / -1;
}

.typo-label-row {
  display: flex;
  justify-content: space-between;
}

.typo-label-row strong {
  color: var(--text-primary);
  font-weight: 500;
}

.seg-group {
  display: flex;
  gap: 4px;
  padding: 3px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
}

.seg-btn {
  flex: 1;
  padding: 6px 8px;
  border-radius: 4px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.seg-btn.active {
  background: var(--bg-elevated);
  color: var(--text-primary);
  font-weight: 600;
  box-shadow: 0 1px 2px rgba(0, 0, 0, 0.06);
}

.checkbox-item {
  flex-direction: row;
  align-items: center;
  gap: 8px;
  grid-column: 1 / -1;
  cursor: pointer;
  color: var(--text-primary);
  font-size: 13.5px;
}

.numbering-grid,
.count-mode-row {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px 16px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12px;
  color: var(--text-secondary);
}

.select-input {
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13px;
}

.mode-card {
  display: flex;
  flex-direction: column;
  gap: 3px;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
  text-align: left;
}

.mode-card.active {
  border-color: var(--accent);
  background: var(--accent-soft);
}

.mode-card strong {
  font-size: 12.5px;
  color: var(--text-primary);
}

.mode-card span {
  font-size: 11.5px;
  color: var(--text-secondary);
  line-height: 1.4;
}

.path-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}

.path-box {
  flex: 1;
  min-width: 0;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
  font-family: var(--font-mono);
  font-size: 12px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.about-hero-card {
  align-items: center;
  text-align: center;
  padding: 32px 24px;
  gap: 10px;
}

.about-icon {
  width: 72px;
  height: 72px;
  border-radius: 16px;
}

.about-name {
  font-size: 18px;
  font-weight: 700;
  color: var(--text-primary);
}

.about-ver {
  font-size: 12.5px;
  color: var(--text-muted);
}

.about-desc {
  margin: 6px 0 0;
  max-width: 480px;
  font-size: 13px;
  line-height: 1.7;
  color: var(--text-secondary);
}

.update-card {
  gap: 12px;
}

.update-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  flex-wrap: wrap;
}

.update-title-group {
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.update-status {
  padding: 12px 14px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
  display: flex;
  align-items: flex-start;
  gap: 10px;
  font-size: 12.5px;
}

.update-status.is-error {
  border-color: rgba(217, 119, 6, 0.35);
  background: rgba(217, 119, 6, 0.08);
  color: var(--status-warn);
}

.update-status.is-latest {
  align-items: center;
}

.update-status.is-available {
  flex-direction: column;
  border-color: var(--accent);
  background: var(--accent-soft);
}

.status-ico {
  flex-shrink: 0;
  margin-top: 1px;
}

.status-ico.ok {
  color: var(--status-ok);
}

.status-body {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex-wrap: wrap;
}

.status-text {
  color: var(--text-primary);
  line-height: 1.5;
}

.update-status.is-error .status-text {
  color: var(--status-warn);
}

.available-head {
  width: 100%;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  color: var(--text-primary);
  font-size: 13.5px;
}

.release-date {
  font-size: 11.5px;
  color: var(--text-muted);
}

.release-notes {
  width: 100%;
  margin: 0;
  max-height: 160px;
  overflow-y: auto;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
  color: var(--text-secondary);
  font-family: inherit;
  font-size: 12px;
  line-height: 1.6;
  white-space: pre-wrap;
  word-break: break-word;
}

.update-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.update-progress {
  width: 100%;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.progress-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-size: 12px;
  color: var(--text-primary);
}

.progress-nums {
  font-size: 11.5px;
  color: var(--text-secondary);
  font-variant-numeric: tabular-nums;
}

.progress-track {
  width: 100%;
  height: 6px;
  border-radius: 999px;
  background: var(--bg-canvas);
  overflow: hidden;
}

.progress-fill {
  height: 100%;
  border-radius: 999px;
  background: var(--accent);
  transition: width 160ms ease;
}

.btn-primary:disabled {
  opacity: 0.6;
  cursor: not-allowed;
}

.btn-primary {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 7px 13px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  font-weight: 500;
  background: var(--accent);
  color: #ffffff;
}

.btn-primary:hover {
  background: var(--accent-hover);
}

.btn-outline:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.btn-outline,
.btn-ghost {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 7px 13px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  font-weight: 500;
}

.btn-outline {
  border: 1px solid var(--border-strong);
  background: var(--bg-subtle);
  color: var(--text-primary);
}

.btn-outline:hover {
  background: var(--bg-hover);
}

.btn-ghost {
  color: var(--text-secondary);
}

.btn-ghost:hover {
  background: var(--bg-hover);
}

.small {
  padding: 4px 9px;
  font-size: 12px;
}

.log-meta-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}

.log-size-text {
  font-size: 12px;
  color: var(--text-muted);
  font-variant-numeric: tabular-nums;
}

.btn-ghost:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.spin {
  animation: spin 1s linear infinite;
}

@keyframes spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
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

  .card {
    padding: 14px;
  }

  .theme-picker,
  .typo-grid,
  .numbering-grid,
  .count-mode-row {
    grid-template-columns: 1fr;
  }
}
</style>
