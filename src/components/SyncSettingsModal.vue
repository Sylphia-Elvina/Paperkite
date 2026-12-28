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
const debounceSecs = ref(15);
const minIntervalSecs = ref(60);

const saving = ref(false);
const testing = ref(false);
const syncingNow = ref(false);
const resettingBaseline = ref(false);
const pruningBlobs = ref(false);
const testResult = ref<{ ok: boolean; message: string } | null>(null);
const actionError = ref<string | null>(null);
const showGuide = ref(false);

const isBusy = computed(
  () =>
    saving.value ||
    testing.value ||
    syncingNow.value ||
    resettingBaseline.value ||
    pruningBlobs.value,
);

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

async function handleTest() {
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
  saving.value = true;
  actionError.value = null;
  try {
    await sync.saveConfig({
      enabled: enabled.value,
      endpoint: endpoint.value,
      remoteBasePath: remoteBasePath.value,
      username: username.value,
      password: password.value || undefined,
      clearPassword: clearPassword.value,
      autoSync: autoSync.value,
      syncOnTyping: syncOnTyping.value,
      debounceSecs: Number(debounceSecs.value) || 15,
      minIntervalSecs: Number(minIntervalSecs.value) || 60,
    });
    password.value = "";
    clearPassword.value = false;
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
    const report = await sync.triggerSync(true);
    if (report) {
      ws.showToast(report.message);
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
      "将清空本机同步基线记录（不会删除任何本地作品或稿件）。下次同步会按首次建链方式安全比对并保留合并两端内容，适用于远端同步清单丢失后的恢复。确认继续吗？",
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
      "仅清理云端超过 24 小时且未被当前同步清单引用的冗余历史对象，以释放网盘空间。正在使用的稿件与 24 小时内的新对象不会被删除。确认开始清理吗？",
    confirmText: "开始清理",
  });
  if (!ok) return;
  pruningBlobs.value = true;
  actionError.value = null;
  testResult.value = null;
  try {
    const report = await sync.pruneRemoteBlobs(24);
    if (report.deleted > 0) {
      const sizeText = report.freedBytes > 0 ? `，释放约 ${formatByteSize(report.freedBytes)}` : "";
      const failText = report.failed > 0 ? `（${report.failed} 个删除失败）` : "";
      ws.showToast(`已清理 ${report.deleted} 个云端历史对象${sizeText}${failText}`);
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
  <div class="modal-mask" v-backdrop-close="handleClose">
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
                v-if="sync.conflictCount > 0"
                class="conflict-pill"
                @click="
                  emit('close');
                  emit('openConflicts');
                "
              >
                {{ sync.conflictCount }} 处冲突待合并
              </button>
              <button
                class="secondary-btn"
                title="仅清理超过 24 小时且当前同步清单未引用的云端冗余历史对象"
                :disabled="isBusy || sync.syncing || !sync.isConfigured"
                @click="handlePruneRemoteBlobs"
              >
                <Trash2 :size="13" />
                <span>{{ pruningBlobs ? "清理中…" : "清理历史对象" }}</span>
              </button>
              <button
                class="secondary-btn"
                title="清空本机同步基线记录，保留所有本地书库文件"
                :disabled="isBusy || sync.syncing"
                @click="handleResetBaseline"
              >
                <RotateCcw :size="13" />
                <span>{{ resettingBaseline ? "重置中…" : "重置同步基线" }}</span>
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
          <button class="preset-btn" @click="applyPreset('jianguoyun')">坚果云（推荐）</button>
          <button class="preset-btn" @click="applyPreset('nextcloud')">Nextcloud / NAS</button>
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
        <div class="form-grid">
          <label class="switch-row">
            <input v-model="enabled" type="checkbox" />
            <span>启用 WebDAV 云同步</span>
          </label>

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
            <label class="switch-row">
              <input v-model="syncOnTyping" type="checkbox" />
              <span>打字停笔时自动同步（关闭后仅在切换章节/书籍与退出软件时推送，更省配额）</span>
            </label>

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
              <label>云端同步目录</label>
              <input v-model="remoteBasePath" type="text" placeholder="输入云端目录名" />
            </div>
            <div class="field">
              <label>账号 / 邮箱</label>
              <input v-model="username" type="text" placeholder="输入账号或邮箱" />
            </div>
          </div>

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
  </div>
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
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.switch-row {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  cursor: pointer;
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
}
</style>
