<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import {
  CheckCircle2,
  Cloud,
  KeyRound,
  RefreshCw,
  RotateCcw,
  ShieldCheck,
  Trash2,
  Wifi,
  X,
  AlertCircle,
} from "@lucide/vue";
import { useDialogStore } from "@/stores/dialog";
import AppModalShell from "@/components/common/AppModalShell.vue";
import { useSyncStore } from "@/stores/sync";
import { formatShortDateTime } from "@/utils/dateFormat";
import { formatErrorMessage } from "@/utils/error";
import { useWorkspaceStore } from "@/stores/workspace";

const emit = defineEmits<{
  (e: "close"): void;
  (e: "openConflicts"): void;
}>();

const sync = useSyncStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();

const enabled = ref(false);
const endpoint = ref("https://dav.jianguoyun.com/dav/");
const remoteBasePath = ref("Paperkite");
const username = ref("");
const password = ref("");
const clearPassword = ref(false);
const autoSync = ref(true);
const syncOnTyping = ref(true);
const confirmBeforePull = ref(true);
const debounceSecs = ref(15);
const minIntervalSecs = ref(60);

const saving = ref(false);
const testing = ref(false);
const syncingNow = ref(false);
const resettingBaseline = ref(false);
const pruningBlobs = ref(false);
const clearingRemote = ref(false);
const testResult = ref<{ ok: boolean; message: string } | null>(null);
const actionError = ref<string | null>(null);
const showGuide = ref(false);

const isBusy = computed(
  () =>
    saving.value ||
    testing.value ||
    syncingNow.value ||
    resettingBaseline.value ||
    pruningBlobs.value ||
    clearingRemote.value,
);

const savedRemoteBasePath = computed(() => sync.config?.remoteBasePath?.trim() || "");

function handleClose() {
  if (isBusy.value) return;
  emit("close");
}

defineExpose({
  isBusy: () => isBusy.value,
});

function hydrateFromStore() {
  const cfg = sync.config;
  if (!cfg) return;
  enabled.value = cfg.enabled;
  endpoint.value = cfg.endpoint || "https://dav.jianguoyun.com/dav/";
  remoteBasePath.value = cfg.remoteBasePath || "Paperkite";
  username.value = cfg.username;
  autoSync.value = cfg.autoSync;
  syncOnTyping.value = cfg.syncOnTyping;
  confirmBeforePull.value = cfg.confirmBeforePull;
  debounceSecs.value = cfg.debounceSecs;
  minIntervalSecs.value = cfg.minIntervalSecs;
  password.value = "";
  clearPassword.value = false;
}

function applyPreset(preset: "jianguoyun" | "nextcloud") {
  testResult.value = null;
  actionError.value = null;
  if (preset === "jianguoyun") {
    endpoint.value = "https://dav.jianguoyun.com/dav/";
    if (!remoteBasePath.value.trim()) remoteBasePath.value = "Paperkite";
    showGuide.value = true;
  } else {
    endpoint.value = "https://your-server.example.com/remote.php/dav/files/username/";
    if (!remoteBasePath.value.trim()) remoteBasePath.value = "Paperkite";
  }
}

function validateRemoteBasePathInput(): string | null {
  const segments = remoteBasePath.value
    .trim()
    .replace(/\\/g, "/")
    .split("/")
    .map((seg) => seg.trim())
    .filter(Boolean);
  if (segments.length === 0) {
    return "云端同步目录不能为空，请填写专属同步目录名";
  }
  if (segments.some((seg) => seg === "." || seg === "..")) {
    return "云端同步目录不允许包含 . 或 ..";
  }
  return null;
}

async function handleTest() {
  const pathErr = validateRemoteBasePathInput();
  if (pathErr) {
    testResult.value = { ok: false, message: pathErr };
    return;
  }
  testing.value = true;
  testResult.value = null;
  actionError.value = null;
  try {
    testResult.value = await sync.testConnection({
      endpoint: endpoint.value,
      remoteBasePath: remoteBasePath.value,
      username: username.value,
      password: password.value || undefined,
    });
  } catch (err) {
    testResult.value = {
      ok: false,
      message: extractErr(err),
    };
  } finally {
    testing.value = false;
  }
}

async function handleSave() {
  const pathErr = validateRemoteBasePathInput();
  if (pathErr) {
    actionError.value = pathErr;
    return;
  }
  saving.value = true;
  actionError.value = null;
  try {
    const rawDebounce =
      typeof debounceSecs.value === "number"
        ? debounceSecs.value
        : Number.parseFloat(String(debounceSecs.value));
    const rawMinInterval =
      typeof minIntervalSecs.value === "number"
        ? minIntervalSecs.value
        : Number.parseFloat(String(minIntervalSecs.value));
    const clampedDebounce = Number.isFinite(rawDebounce)
      ? Math.min(120, Math.max(5, Math.round(rawDebounce)))
      : 15;
    const clampedMinInterval = Number.isFinite(rawMinInterval)
      ? Math.min(600, Math.max(15, Math.round(rawMinInterval)))
      : 60;
    await sync.saveConfig({
      enabled: enabled.value,
      endpoint: endpoint.value,
      remoteBasePath: remoteBasePath.value,
      username: username.value,
      password: password.value || undefined,
      clearPassword: clearPassword.value,
      autoSync: autoSync.value,
      syncOnTyping: syncOnTyping.value,
      confirmBeforePull: confirmBeforePull.value,
      debounceSecs: clampedDebounce,
      minIntervalSecs: clampedMinInterval,
    });
    password.value = "";
    clearPassword.value = false;
    hydrateFromStore();
    ws.showToast("WebDAV 同步配置已保存");
  } catch (err) {
    actionError.value = extractErr(err);
  } finally {
    saving.value = false;
  }
}

async function handleSyncNow() {
  syncingNow.value = true;
  actionError.value = null;
  try {
    const flushed = await ws.flushPendingSaves();
    if (!flushed) {
      actionError.value = "当前存在未保存成功的修改，请先重试保存后再同步";
      return;
    }
    const report = await sync.triggerSync(true, "manual");
    if (report) {
      ws.showToast(report.message);
    } else if (sync.showPreviewModal) {
      emit("close");
    }
  } catch (err) {
    actionError.value = extractErr(err);
  } finally {
    syncingNow.value = false;
  }
}

async function handleResetBaseline() {
  if (isBusy.value || sync.syncing) return;
  const ok = await dialog.confirm({
    title: "重置本地同步基线",
    message:
      "作用说明：\n• 仅清除本机保存的上次同步对照记录（sync-state.json 与 sync-bases/），绝不删除任何本地稿件，也不改动云端文件。\n• 下次同步会重新比对本机与云端全部文件：仅本机有的会自动补传云端，仅云端有的会拉回本机（开启预览确认时会先弹窗），两边都有且内容不同的章节会保留较新版并生成冲突副本。\n• 适用于云端清单丢失触发防误删保护，或希望安全重新对齐双端数据时使用。\n\n确认重置本地同步基线吗？",
    confirmText: "确认重置",
    danger: true,
  });
  if (!ok) return;
  resettingBaseline.value = true;
  actionError.value = null;
  try {
    await sync.resetSyncBaseline();
    ws.showToast("已重置本地同步基线");
  } catch (err) {
    actionError.value = extractErr(err);
  } finally {
    resettingBaseline.value = false;
  }
}

async function handleClearRemoteSyncData() {
  if (isBusy.value || sync.syncing || !sync.hasSavedTarget) return;
  const targetDir = savedRemoteBasePath.value;
  const savedEndpoint = (sync.config?.endpoint?.trim() || "").replace(/\/+$/, "");
  if (!targetDir) {
    actionError.value = "请先保存非空的云端同步目录后再执行清空";
    return;
  }
  const ok = await dialog.confirm({
    title: "清空云端全部同步数据",
    message:
      `将永久删除云端目录「${targetDir}」（${savedEndpoint}/${targetDir}/）下的全部文件与子目录，同时重置本机同步基线并自动关闭同步开关。本地所有作品与稿件完整保留；其他已连接设备下次同步将触发保护提示，不会误删本地书库。此操作不可撤销，确认继续吗？`,
    confirmText: "确认清空云端",
    danger: true,
  });
  if (!ok) return;
  clearingRemote.value = true;
  actionError.value = null;
  testResult.value = null;
  try {
    const res = await sync.clearRemoteSyncData();
    hydrateFromStore();
    ws.showToast(`已清空云端目录「${res.remotePath}」，并已重置本机基线、关闭云同步`);
  } catch (err) {
    actionError.value = extractErr(err);
  } finally {
    clearingRemote.value = false;
  }
}

function formatByteSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`;
  return `${(bytes / (1024 * 1024)).toFixed(2)} MB`;
}

async function handlePruneRemoteBlobs() {
  if (isBusy.value || sync.syncing || !sync.isConfigured) return;
  const ok = await dialog.confirm({
    title: "清理云端历史对象",
    message:
      "仅清理云端超过 24 小时且未被当前同步清单引用的冗余历史对象，以及超过保留期的过期删除记录，以释放网盘空间。正在使用的稿件与 24 小时内的新对象不会被删除。确认开始清理吗？",
    confirmText: "开始清理",
  });
  if (!ok) return;
  pruningBlobs.value = true;
  actionError.value = null;
  testResult.value = null;
  try {
    const report = await sync.pruneRemoteBlobs(24);
    const tombstoneCount = report.prunedTombstones ?? 0;
    const tombstoneText = tombstoneCount > 0 ? `、${tombstoneCount} 条过期删除记录` : "";
    if (report.deleted > 0) {
      const sizeText = report.freedBytes > 0 ? `，释放约 ${formatByteSize(report.freedBytes)}` : "";
      const failText = report.failed > 0 ? `（${report.failed} 个删除失败）` : "";
      ws.showToast(`已清理 ${report.deleted} 个云端历史对象${tombstoneText}${sizeText}${failText}`);
    } else if (tombstoneCount > 0) {
      const failText = report.failed > 0 ? `（${report.failed} 项删除失败）` : "";
      ws.showToast(`已清理 ${tombstoneCount} 条过期删除记录${failText}`);
    } else if (report.skippedRecent > 0 || report.skippedUnknownTime > 0) {
      ws.showToast("暂无超过安全宽限期的冗余历史对象可清理");
    } else {
      ws.showToast("云端存储干净，暂无未引用的历史对象");
    }
  } catch (err) {
    actionError.value = extractErr(err);
  } finally {
    pruningBlobs.value = false;
  }
}

function formatTime(iso: string | null): string {
  return formatShortDateTime(iso, { includeSeconds: true, emptyFallback: "尚未同步" });
}

function extractErr(err: unknown): string {
  return formatErrorMessage(err);
}

onMounted(async () => {
  if (!sync.config) {
    await sync.init();
  }
  hydrateFromStore();
});
</script>

<template>
  <AppModalShell
    class="modal-mask"
    aria-label="云同步设置"
    :close-disabled="isBusy"
    @close="handleClose"
  >
    <div class="modal-card">
      <div class="modal-head">
        <div class="head-title">
          <Cloud :size="16" />
          <span>WebDAV 全自动增量同步</span>
        </div>
        <button class="close-btn" title="关闭" :disabled="isBusy" @click="handleClose">
          <X :size="16" />
        </button>
      </div>

      <div class="modal-body">
        <!-- Quick status strip -->
        <div class="status-card">
          <div class="status-row">
            <div>
              <div class="status-label">
                当前设备：<strong>{{ sync.config?.device.deviceName ?? "本机" }}</strong>
                <span class="device-id">({{ sync.config?.device.deviceId ?? "-" }})</span>
              </div>
              <div class="status-sub">
                上次同步：{{ formatTime(sync.lastSyncedAt) }} · 云端清单版本 rev {{ sync.status?.lastRev ?? 0 }}
              </div>
            </div>
            <div class="status-actions">
              <button
                v-if="sync.hasPendingPull"
                class="pending-pill"
                :disabled="isBusy"
                @click="
                  emit('close');
                  sync.openPendingPreview();
                "
              >
                {{ sync.pendingPullCount }} 项云端更新待确认
              </button>
              <button
                v-if="sync.conflictCount > 0"
                class="conflict-pill"
                :disabled="isBusy"
                @click="
                  emit('close');
                  emit('openConflicts');
                "
              >
                {{ sync.conflictCount }} 处冲突待合并
              </button>
              <button
                class="secondary-btn"
                :disabled="isBusy || sync.syncing || sync.manualCooldownActive || !sync.isConfigured"
                @click="handleSyncNow"
              >
                <RefreshCw :size="13" :class="{ spin: syncingNow || sync.syncing }" />
                <span>
                  {{
                    syncingNow || sync.syncing
                      ? "同步中…"
                      : sync.manualCooldownActive
                        ? "请稍候…"
                        : "立即同步"
                  }}
                </span>
              </button>
            </div>
          </div>
          <div v-if="sync.lastError" class="status-err">
            <AlertCircle :size="13" />
            <span>{{ sync.lastError }}</span>
          </div>
        </div>

        <!-- Presets & Jianguoyun guide -->
        <div class="preset-bar">
          <span class="preset-label">快速预设：</span>
          <button class="preset-btn" :disabled="isBusy" @click="applyPreset('jianguoyun')">
            坚果云（推荐）
          </button>
          <button class="preset-btn" :disabled="isBusy" @click="applyPreset('nextcloud')">
            Nextcloud / NAS
          </button>
          <button class="link-btn" @click="showGuide = !showGuide">
            {{ showGuide ? "收起坚果云配置说明" : "如何获取坚果云应用密码？" }}
          </button>
        </div>

        <div v-if="showGuide" class="guide-box">
          <p><strong>坚果云免费版友好配置步骤：</strong></p>
          <ol>
            <li>登录坚果云网页版，点击右上角账号名进入「账户信息」→「安全选项」。</li>
            <li>在「第三方应用管理」中点击「添加应用密码」，名称填 <code>Paperkite</code> 并生成密码。</li>
            <li>服务器地址保持 <code>https://dav.jianguoyun.com/dav/</code>，账号填坚果云登录邮箱，密码填刚才生成的<strong>应用密码</strong>（不是登录密码）。</li>
          </ol>
          <p class="guide-tip">
            纸鸢采用单次请求 <code>sync-manifest.json</code> 差异比对 + 停笔防抖与 429 自动退避，仅传输变动文件，大幅节省请求配额。
          </p>
        </div>

        <!-- Form fields -->
        <fieldset class="form-grid" :disabled="isBusy">
          <div class="toggle-row">
            <div class="toggle-copy">
              <span class="toggle-title">启用 WebDAV 云同步</span>
              <span class="toggle-sub">开启后通过您自己的 WebDAV 网盘跨设备增量同步作品</span>
            </div>
            <button
              type="button"
              role="switch"
              :aria-checked="enabled"
              aria-label="启用 WebDAV 云同步"
              class="pk-switch"
              :class="{ on: enabled }"
              @click="enabled = !enabled"
            >
              <span class="pk-switch-thumb" />
            </button>
          </div>

          <div class="toggle-row">
            <div class="toggle-copy">
              <span class="toggle-title">云端变更落盘前弹窗预览确认</span>
              <span class="toggle-sub">
                检测到云端有修改、新增或删除将写入本机时，先展示差异列表确认后再落盘；仅本地上传静默完成，写作中途后台检测仅在状态栏提醒。
              </span>
            </div>
            <button
              type="button"
              role="switch"
              :aria-checked="confirmBeforePull"
              aria-label="云端变更落盘前弹窗预览确认"
              class="pk-switch"
              :class="{ on: confirmBeforePull }"
              @click="confirmBeforePull = !confirmBeforePull"
            >
              <span class="pk-switch-thumb" />
            </button>
          </div>

          <div class="field">
            <label>同步模式</label>
            <div class="mode-switch">
              <button
                type="button"
                class="mode-btn"
                :class="{ active: autoSync }"
                @click="autoSync = true"
              >
                自动同步
              </button>
              <button
                type="button"
                class="mode-btn"
                :class="{ active: !autoSync }"
                @click="autoSync = false"
              >
                仅手动同步
              </button>
            </div>
            <span class="field-hint">
              {{
                autoSync
                  ? "自动模式：启动拉取、切换/关闭章节或书籍且有改动时推送，并在离开应用前兜底同步（Windows 关闭软件前 / Android 切后台前）。"
                  : "手动模式：不产生任何后台自动请求，仅在您点击「立即同步」时执行同步。"
              }}
            </span>
          </div>

          <div v-if="autoSync" class="auto-subbox">
            <div class="toggle-row compact">
              <div class="toggle-copy">
                <span class="toggle-title">打字停笔时自动同步</span>
                <span class="toggle-sub">关闭后仅在切换章节/书籍与退出软件时推送，更省请求配额</span>
              </div>
              <button
                type="button"
                role="switch"
                :aria-checked="syncOnTyping"
                aria-label="打字停笔时自动同步"
                class="pk-switch"
                :class="{ on: syncOnTyping }"
                @click="syncOnTyping = !syncOnTyping"
              >
                <span class="pk-switch-thumb" />
              </button>
            </div>

            <div class="field-row">
              <div v-if="syncOnTyping" class="field">
                <label>停笔防抖延迟（秒，默认 15）</label>
                <input v-model.number="debounceSecs" type="number" min="5" max="120" />
              </div>
              <div class="field">
                <label>最小推送间隔（秒，默认 60）</label>
                <input v-model.number="minIntervalSecs" type="number" min="15" max="600" />
              </div>
            </div>
          </div>

          <div class="field">
            <label>WebDAV 服务器地址</label>
            <input
              v-model="endpoint"
              type="url"
              placeholder="输入 WebDAV 服务器地址"
            />
          </div>

          <div class="field-row">
            <div class="field">
              <label>云端同步目录（必填）</label>
              <input
                v-model="remoteBasePath"
                type="text"
                required
                placeholder="输入专属云端同步目录名"
              />
            </div>
            <div class="field">
              <label>账号 / 邮箱</label>
              <input v-model="username" type="text" placeholder="输入账号或邮箱" />
            </div>
          </div>
          <span class="field-hint">
            同步文件统一存放在该专属子目录内，不允许留空写入网盘根目录。
          </span>

          <div class="field">
            <div class="label-row">
              <label>应用密码</label>
              <span v-if="sync.config?.hasPassword && !clearPassword" class="cred-badge">
                <ShieldCheck :size="12" />
                <span>已存于系统安全凭证库（留空保持不变）</span>
              </span>
            </div>
            <div class="pw-row">
              <input
                v-model="password"
                type="password"
                autocomplete="new-password"
                :placeholder="
                  sync.config?.hasPassword
                    ? '已安全保存，如需更换请输入新密码'
                    : '请输入 WebDAV 第三方应用密码'
                "
              />
              <button
                v-if="sync.config?.hasPassword"
                type="button"
                class="ghost-danger-btn"
                @click="clearPassword = !clearPassword"
              >
                <KeyRound :size="13" />
                <span>{{ clearPassword ? "取消清除" : "清除已存密码" }}</span>
              </button>
            </div>
            <span class="field-hint">
              密码仅写入系统级安全凭证管理器（Windows Credential Manager），严禁写入工作区目录或上传云端。
            </span>
          </div>
        </fieldset>

        <!-- Sync maintenance & cleanup -->
        <div class="maintenance-card">
          <div class="maintenance-title">同步维护与数据清理</div>

          <div class="maintenance-item">
            <div class="maintenance-info">
              <div class="maintenance-name">清理历史对象</div>
              <div class="maintenance-desc">
                仅清理云端超过 24 小时且不再被引用的旧版本历史文件及过期删除记录，不影响当前全部稿件与同步清单，用于释放网盘空间。
              </div>
            </div>
            <button
              type="button"
              class="secondary-btn"
              :disabled="isBusy || sync.syncing || !sync.isConfigured"
              @click="handlePruneRemoteBlobs"
            >
              <Trash2 :size="13" />
              <span>{{ pruningBlobs ? "清理中…" : "清理历史对象" }}</span>
            </button>
          </div>

          <div class="maintenance-item">
            <div class="maintenance-info">
              <div class="maintenance-name">重置同步基线</div>
              <div class="maintenance-desc">
                <div>· 仅清除本机上次同步对照记录（sync-state.json 与 sync-bases/），绝不删除本地稿件，也不改动云端文件。</div>
                <div>· 下次同步会重新比对双端全部文件：补齐各自独有内容，双端均改动的章节会保留较新版并生成冲突副本。</div>
                <div>· 适用于云端清单缺失触发防误删保护，或希望安全重新对齐双端数据时使用。</div>
              </div>
            </div>
            <button
              type="button"
              class="secondary-btn"
              :disabled="isBusy || sync.syncing"
              @click="handleResetBaseline"
            >
              <RotateCcw :size="13" />
              <span>{{ resettingBaseline ? "重置中…" : "重置同步基线" }}</span>
            </button>
          </div>

          <div class="maintenance-item danger">
            <div class="maintenance-info">
              <div class="maintenance-name">清空云端全部同步数据</div>
              <div class="maintenance-desc">
                直接删除云端整个同步目录（当前已保存目录：{{
                  savedRemoteBasePath || "未配置"
                }}），完成后自动重置本机同步基线并关闭云同步开关，本地全部作品与稿件不受影响。
              </div>
            </div>
            <button
              type="button"
              class="danger-btn"
              :disabled="isBusy || sync.syncing || !sync.hasSavedTarget"
              @click="handleClearRemoteSyncData"
            >
              <Trash2 :size="13" />
              <span>{{ clearingRemote ? "清空中…" : "清空云端数据" }}</span>
            </button>
          </div>
        </div>

        <div v-if="testResult" class="result-banner" :class="testResult.ok ? 'ok' : 'fail'">
          <CheckCircle2 v-if="testResult.ok" :size="15" />
          <AlertCircle v-else :size="15" />
          <span>{{ testResult.message }}</span>
        </div>

        <div v-if="actionError" class="result-banner fail">
          <AlertCircle :size="15" />
          <span>{{ actionError }}</span>
        </div>
      </div>

      <div class="modal-foot">
        <button class="secondary-btn" :disabled="isBusy" @click="handleTest">
          <Wifi :size="13" />
          <span>{{ testing ? "测试中…" : "测试连接" }}</span>
        </button>
        <div class="foot-right">
          <button class="secondary-btn" :disabled="isBusy" @click="handleClose">关闭</button>
          <button class="primary-btn" :disabled="isBusy" @click="handleSave">
            {{ saving ? "保存中…" : "保存配置" }}
          </button>
        </div>
      </div>
    </div>
  </AppModalShell>
</template>

<style scoped>
.modal-mask {
  position: fixed;
  inset: 0;
  background: rgba(15, 23, 42, 0.42);
  display: flex;
  align-items: center;
  justify-content: center;
  z-index: 105;
  padding: 20px;
}

.modal-card {
  width: min(640px, 100%);
  max-height: 90vh;
  background: var(--bg-canvas);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.modal-head {
  height: 50px;
  padding: 0 18px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.head-title {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-weight: 600;
  font-size: 14px;
}

.close-btn {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.close-btn:hover {
  background: var(--bg-hover);
}

.modal-body {
  flex: 1;
  overflow-y: auto;
  padding: 16px 18px;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.status-card {
  padding: 12px 14px;
  border-radius: var(--radius-md);
  background: var(--bg-sidebar);
  border: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.status-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
}

.status-label {
  font-size: 13px;
}

.device-id {
  font-size: 11.5px;
  color: var(--text-muted);
  margin-left: 4px;
}

.status-sub {
  font-size: 12px;
  color: var(--text-secondary);
  margin-top: 2px;
}

.status-actions {
  display: flex;
  align-items: center;
  gap: 8px;
}

.conflict-pill {
  padding: 4px 10px;
  border-radius: 999px;
  background: rgba(220, 38, 38, 0.12);
  color: var(--status-danger);
  font-size: 12px;
  font-weight: 500;
}

.pending-pill {
  padding: 4px 10px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 12px;
  font-weight: 500;
}

.status-err {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  color: var(--status-danger);
}

.preset-bar {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
  font-size: 12px;
}

.preset-label {
  color: var(--text-muted);
}

.preset-btn {
  padding: 4px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
  color: var(--text-primary);
  font-size: 12px;
}

.preset-btn:hover {
  border-color: var(--accent);
  color: var(--accent);
}

.link-btn {
  margin-left: auto;
  color: var(--accent);
  font-size: 12px;
}

.guide-box {
  padding: 12px 14px;
  border-radius: var(--radius-md);
  background: var(--accent-soft);
  font-size: 12.5px;
  line-height: 1.7;
  color: var(--text-primary);
}

.guide-box p {
  margin: 0 0 6px;
}

.guide-box ol {
  margin: 0 0 8px;
  padding-left: 18px;
}

.guide-box code {
  font-family: var(--font-mono);
  font-size: 11.5px;
  padding: 1px 4px;
  border-radius: 3px;
  background: var(--bg-canvas);
}

.guide-tip {
  margin: 0 !important;
  color: var(--text-secondary);
}

.form-grid {
  border: 0;
  padding: 0;
  margin: 0;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.form-grid:disabled {
  opacity: 0.72;
}

.toggle-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
  padding: 8px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-sidebar);
  border: 1px solid var(--border-subtle);
}

.toggle-row.compact {
  padding: 2px 0;
  background: transparent;
  border: none;
}

.toggle-copy {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.toggle-title {
  font-size: 13px;
  font-weight: 500;
  color: var(--text-primary);
}

.toggle-sub {
  font-size: 11.5px;
  line-height: 1.5;
  color: var(--text-muted);
}

.mode-switch {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 4px;
  padding: 3px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
}

.mode-btn {
  padding: 6px 10px;
  border-radius: 4px;
  font-size: 12.5px;
  color: var(--text-secondary);
  transition: background var(--transition-fast), color var(--transition-fast);
}

.mode-btn.active {
  background: var(--bg-canvas);
  color: var(--accent);
  font-weight: 600;
  box-shadow: 0 1px 2px rgba(15, 23, 42, 0.06);
}

.auto-subbox {
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-sidebar);
  border: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.field-row {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 12px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
}

.field label {
  font-size: 12px;
  font-weight: 500;
  color: var(--text-secondary);
}

.field input {
  width: 100%;
  padding: 7px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  font-size: 13px;
}

.field input:focus {
  outline: none;
  border-color: var(--accent);
}

.label-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.cred-badge {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 11.5px;
  color: var(--status-ok);
}

.pw-row {
  display: flex;
  gap: 8px;
}

.ghost-danger-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  font-size: 12px;
  color: var(--text-secondary);
  white-space: nowrap;
}

.ghost-danger-btn:hover {
  border-color: var(--status-danger);
  color: var(--status-danger);
}

.field-hint {
  font-size: 11.5px;
  color: var(--text-muted);
}

.result-banner {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 9px 12px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
}

.result-banner.ok {
  background: rgba(22, 163, 74, 0.12);
  color: var(--status-ok);
}

.result-banner.fail {
  background: rgba(220, 38, 38, 0.12);
  color: var(--status-danger);
}

.maintenance-card {
  padding: 12px 14px;
  border-radius: var(--radius-md);
  background: var(--bg-sidebar);
  border: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.maintenance-title {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.maintenance-item {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding-top: 10px;
  border-top: 1px solid var(--border-subtle);
}

.maintenance-info {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.maintenance-name {
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text-primary);
}

.maintenance-item.danger .maintenance-name {
  color: var(--status-danger);
}

.maintenance-desc {
  font-size: 11.5px;
  line-height: 1.55;
  color: var(--text-secondary);
}

.danger-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 6px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid rgba(220, 38, 38, 0.35);
  background: rgba(220, 38, 38, 0.08);
  color: var(--status-danger);
  font-size: 12.5px;
  white-space: nowrap;
  flex-shrink: 0;
}

.danger-btn:hover:not(:disabled) {
  background: rgba(220, 38, 38, 0.15);
  border-color: var(--status-danger);
}

.danger-btn:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.modal-foot {
  padding: 12px 18px;
  border-top: 1px solid var(--border-subtle);
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-shrink: 0;
}

.foot-right {
  display: flex;
  gap: 8px;
}

.secondary-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 6px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
  font-size: 12.5px;
}

.secondary-btn:hover:not(:disabled) {
  background: var(--bg-hover);
}

.secondary-btn:disabled,
.primary-btn:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

.primary-btn {
  padding: 6px 14px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 12.5px;
  font-weight: 500;
}

.primary-btn:hover:not(:disabled) {
  background: var(--accent-hover);
}

.spin {
  animation: spin 1s linear infinite;
}

@keyframes spin {
  to {
    transform: rotate(360deg);
  }
}

@media (max-width: 640px) {
  .field-row {
    grid-template-columns: 1fr;
  }

  .maintenance-item {
    flex-direction: column;
    align-items: flex-start;
  }
}
</style>
