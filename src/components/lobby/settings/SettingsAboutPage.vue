<script setup lang="ts">
import { computed, onBeforeUnmount, ref } from "vue";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import {
  AlertTriangle,
  CheckCircle2,
  Copy,
  Download,
  ExternalLink,
  RefreshCw,
} from "@lucide/vue";
import appIconUrl from "@/assets/app-icon.png";
import { api, isTauriRuntime, type AppInfo } from "@/api/tauri";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import type { UpdateCheckResult, UpdateDownloadProgress } from "@/types/models";
import { copyTextToClipboard } from "@/utils/clipboard";
import { formatDateYmd } from "@/utils/dateFormat";
import { formatErrorMessage } from "@/utils/error";
import {
  handleSafeMarkdownLinkClick,
  renderSafeMarkdown,
  sanitizeHttpsHref,
} from "@/utils/markdown";

const props = defineProps<{
  appInfo: AppInfo | null;
}>();

const emit = defineEmits<{
  (e: "busy-change", busy: boolean): void;
}>();

const ws = useWorkspaceStore();
const sync = useSyncStore();
const operationLock = useOperationLockStore();

const checkingUpdate = ref(false);
const updateResult = ref<UpdateCheckResult | null>(null);
const updateError = ref<string | null>(null);
const installingUpdate = ref(false);
const downloadProgress = ref<UpdateDownloadProgress | null>(null);
let unlistenDownloadProgress: UnlistenFn | null = null;
const FALLBACK_APP_VERSION = __APP_VERSION__;
const FALLBACK_RELEASES_URL = "https://github.com/Sylphia-Elvina/Paperkite/releases";

const isWindowsPlatform = computed(() => props.appInfo?.platform === "windows");

const canAutoUpdateWindows = computed(() => {
  if (!isTauriRuntime() || !isWindowsPlatform.value || !updateResult.value?.downloadUrl) {
    return false;
  }
  const target = (updateResult.value.assetName || updateResult.value.downloadUrl).toLowerCase();
  return target.endsWith(".exe");
});

const renderedReleaseNotes = computed(() =>
  renderSafeMarkdown(updateResult.value?.releaseNotes ?? ""),
);

function handleReleaseNotesClick(event: MouseEvent) {
  handleSafeMarkdownLinkClick(event, {
    openUrl: openExternalLink,
  });
}

function formatBytesMb(bytes: number): string {
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
}

function formatPublishedDate(iso: string | null): string {
  return formatDateYmd(iso);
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
  const safeUrl = sanitizeHttpsHref(url);
  if (!safeUrl) {
    ws.showToast("链接地址无效或非安全 HTTPS 链接");
    return;
  }
  if (isTauriRuntime()) {
    try {
      await api.openExternalUrl(safeUrl);
      return;
    } catch {
      // Fall back to clipboard copy instead of window.open
    }
  }
  await handleCopyLink(safeUrl);
}

async function handleCopyLink(url: string) {
  const ok = await copyTextToClipboard(url);
  if (ok) {
    ws.showToast("已复制链接到剪贴板");
  } else {
    ws.showToast("复制失败，请手动前往 GitHub 发布页");
  }
}

function formatUpdateProgressDetail(progress: UpdateDownloadProgress): string {
  if (progress.stage === "launching") {
    return "下载完成，正在拉起覆盖安装并重启…";
  }
  const downloaded = formatBytesMb(progress.downloadedBytes);
  const total = progress.totalBytes ? ` / ${formatBytesMb(progress.totalBytes)}` : "";
  const pct = progress.percent !== null ? `（${progress.percent}%）` : "";
  return `正在下载更新包：${downloaded}${total}${pct}`;
}

async function handleWindowsAutoUpdate() {
  if (installingUpdate.value || operationLock.isLocked || !updateResult.value?.downloadUrl) {
    return;
  }
  if (sync.syncing) {
    updateError.value = "当前正在执行云端同步，请等待同步完成后再更新";
    return;
  }
  installingUpdate.value = true;
  emit("busy-change", true);
  updateError.value = null;
  downloadProgress.value = {
    downloadedBytes: 0,
    totalBytes: null,
    percent: 0,
    stage: "downloading",
  };
  const lockToken = operationLock.beginLock({
    title: "正在下载并准备安装更新",
    detail: "正在连接更新服务器…",
    delayMs: 0,
  });
  sync.pauseAutoSync();
  let launchSucceeded = false;

  try {
    if (unlistenDownloadProgress) {
      unlistenDownloadProgress();
      unlistenDownloadProgress = null;
    }
    unlistenDownloadProgress = await listen<UpdateDownloadProgress>(
      "update-download-progress",
      (event) => {
        downloadProgress.value = event.payload;
        operationLock.updateDetail(lockToken, formatUpdateProgressDetail(event.payload));
      },
    );

    operationLock.updateDetail(lockToken, "正在保存未落盘内容…");
    const savedOk = await ws.flushPendingSaves();
    if (!savedOk) {
      throw new Error("存在未保存成功的内容，已中止更新以防丢稿，请先检查并保存后再试。");
    }
    if (sync.isConfigured) {
      operationLock.updateDetail(lockToken, "正在同步最新改动到云端…");
      await sync.syncBeforeLeave(5000, { ignoreAutoSyncPause: true }).catch(() => {});
    }

    operationLock.updateDetail(lockToken, "正在连接更新服务器…");
    await api.downloadAndInstallUpdate(
      updateResult.value.downloadUrl,
      updateResult.value.assetName,
    );
    launchSucceeded = true;
    operationLock.updateDetail(
      lockToken,
      "安装包已拉起，应用即将自动重启完成更新（若取消安装请重启应用）…",
    );
    ws.showToast("安装包已就绪，正在自动覆盖更新并重启…");
  } catch (err) {
    updateError.value = formatErrorMessage(err);
  } finally {
    if (unlistenDownloadProgress) {
      unlistenDownloadProgress();
      unlistenDownloadProgress = null;
    }
    if (!launchSucceeded) {
      sync.resumeAutoSync();
      operationLock.endLock(lockToken);
      installingUpdate.value = false;
      downloadProgress.value = null;
      emit("busy-change", false);
    }
  }
}

onBeforeUnmount(() => {
  if (unlistenDownloadProgress) {
    unlistenDownloadProgress();
    unlistenDownloadProgress = null;
  }
  emit("busy-change", false);
});
</script>

<template>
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
      <button
        class="btn-outline"
        :disabled="checkingUpdate || installingUpdate || operationLock.isLocked"
        @click="handleCheckUpdate"
      >
        <RefreshCw :size="14" :class="{ spin: checkingUpdate }" />
        <span>{{ checkingUpdate ? "检查中…" : "检查更新" }}</span>
      </button>
    </div>

    <div v-if="updateError" class="update-status is-error">
      <AlertTriangle :size="15" class="status-ico" />
      <div class="status-body">
        <div class="status-text">{{ updateError }}</div>
        <div v-if="!updateResult?.hasUpdate" class="update-actions">
          <button
            class="btn-ghost small"
            :disabled="installingUpdate || operationLock.isLocked"
            @click="openExternalLink(updateResult?.releaseUrl || FALLBACK_RELEASES_URL)"
          >
            <ExternalLink :size="13" />
            <span>前往发布页</span>
          </button>
        </div>
      </div>
    </div>

    <div
      v-if="updateResult && updateResult.hasUpdate"
      class="update-status is-available"
    >
      <div class="available-head">
        <strong>发现新版本 v{{ updateResult.latestVersion }}</strong>
        <span v-if="formatPublishedDate(updateResult.publishedAt)" class="release-date">
          {{ formatPublishedDate(updateResult.publishedAt) }}
        </span>
      </div>
      <div
        v-if="renderedReleaseNotes"
        class="release-notes"
        @click="handleReleaseNotesClick"
        v-html="renderedReleaseNotes"
      />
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
          :disabled="installingUpdate || operationLock.isLocked"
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
          :disabled="installingUpdate || operationLock.isLocked"
          @click="openExternalLink(updateResult.releaseUrl)"
        >
          <ExternalLink :size="13" />
          <span>查看发布页</span>
        </button>
        <button
          class="btn-ghost small"
          :disabled="installingUpdate || operationLock.isLocked"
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

<style scoped src="./settingsShared.css"></style>
<style scoped>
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
  max-height: 240px;
  overflow-y: auto;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
  color: var(--text-secondary);
  font-family: inherit;
  font-size: 12.5px;
  line-height: 1.65;
  word-break: break-word;
}

.release-notes :deep(h1),
.release-notes :deep(h2),
.release-notes :deep(h3),
.release-notes :deep(h4) {
  margin: 0.75em 0 0.35em;
  font-weight: 700;
  line-height: 1.4;
  color: var(--text-primary);
}

.release-notes :deep(h1) {
  font-size: 14px;
}

.release-notes :deep(h2) {
  font-size: 13.5px;
}

.release-notes :deep(h3),
.release-notes :deep(h4) {
  font-size: 12.5px;
}

.release-notes :deep(> :first-child) {
  margin-top: 0;
}

.release-notes :deep(> :last-child) {
  margin-bottom: 0;
}

.release-notes :deep(p) {
  margin: 0.45em 0;
}

.release-notes :deep(ul),
.release-notes :deep(ol) {
  margin: 0.4em 0;
  padding-left: 1.4em;
}

.release-notes :deep(li) {
  margin: 0.2em 0;
}

.release-notes :deep(strong) {
  color: var(--text-primary);
  font-weight: 600;
}

.release-notes :deep(a) {
  color: var(--accent);
  text-decoration: underline;
  text-underline-offset: 2px;
}

.release-notes :deep(code) {
  font-family: var(--font-mono);
  font-size: 0.9em;
  padding: 1px 4px;
  border-radius: 4px;
  background: var(--bg-subtle);
  color: var(--text-primary);
}

.release-notes :deep(pre) {
  margin: 0.5em 0;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  overflow-x: auto;
}

.release-notes :deep(pre code) {
  padding: 0;
  background: transparent;
}

.release-notes :deep(blockquote) {
  margin: 0.5em 0;
  padding: 4px 10px;
  border-left: 3px solid var(--accent);
  background: var(--bg-subtle);
  border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
}

.release-notes :deep(hr) {
  border: none;
  border-top: 1px solid var(--border-subtle);
  margin: 10px 0;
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
</style>
