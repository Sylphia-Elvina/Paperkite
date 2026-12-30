<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { AlertCircle, CheckCircle2, KeyRound, ShieldCheck, Wifi } from "@lucide/vue";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useWorkspaceStore } from "@/stores/workspace";
import { formatErrorMessage } from "@/utils/error";

const emit = defineEmits<{
  (e: "busy-change", busy: boolean): void;
}>();

const sync = useSyncStore();
const ws = useWorkspaceStore();
const operationLock = useOperationLockStore();

const endpoint = ref("https://dav.jianguoyun.com/dav/");
const remoteBasePath = ref("Paperkite");
const username = ref("");
const password = ref("");
const clearPassword = ref(false);
const showGuide = ref(false);

const testing = ref(false);
const saving = ref(false);
const hasUserEdited = ref(false);
const testResult = ref<{ ok: boolean; message: string } | null>(null);
const actionError = ref<string | null>(null);

const isBusy = computed(() => testing.value || saving.value || sync.syncing || operationLock.isLocked);
const canSave = computed(() => Boolean(sync.config) && !isBusy.value);

watch(
  isBusy,
  (busy) => {
    emit("busy-change", busy);
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  emit("busy-change", false);
});

watch(password, (val) => {
  if (val.length > 0 && clearPassword.value) {
    clearPassword.value = false;
  }
});

watch(
  () => sync.config,
  (next) => {
    if (next && !hasUserEdited.value) {
      hydrateFromStore();
    }
  },
);

function hydrateFromStore() {
  const cfg = sync.config;
  if (!cfg) return;
  endpoint.value = cfg.endpoint || "https://dav.jianguoyun.com/dav/";
  remoteBasePath.value = cfg.remoteBasePath || "Paperkite";
  username.value = cfg.username;
  password.value = "";
  clearPassword.value = false;
  hasUserEdited.value = false;
}

function markEdited() {
  hasUserEdited.value = true;
}

function toggleClearPassword() {
  if (isBusy.value) return;
  hasUserEdited.value = true;
  clearPassword.value = !clearPassword.value;
  if (clearPassword.value) {
    password.value = "";
  }
}

function applyPreset(preset: "jianguoyun" | "nextcloud") {
  if (isBusy.value) return;
  hasUserEdited.value = true;
  testResult.value = null;
  actionError.value = null;
  if (preset === "jianguoyun") {
    endpoint.value = "https://dav.jianguoyun.com/dav/";
    if (!remoteBasePath.value.trim()) remoteBasePath.value = "Paperkite";
    showGuide.value = true;
  } else {
    endpoint.value = "";
    if (!remoteBasePath.value.trim()) remoteBasePath.value = "Paperkite";
    showGuide.value = false;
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
  if (isBusy.value) return;
  const pathErr = validateRemoteBasePathInput();
  if (pathErr) {
    testResult.value = { ok: false, message: pathErr };
    return;
  }
  testing.value = true;
  testResult.value = null;
  actionError.value = null;
  sync.pauseAutoSync();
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
      message: formatErrorMessage(err),
    };
  } finally {
    sync.resumeAutoSync();
    testing.value = false;
  }
}

async function handleSave() {
  if (isBusy.value || !canSave.value) return;
  const cfg = sync.config;
  if (!cfg) {
    actionError.value = "同步配置尚未加载完成，请稍后重试";
    return;
  }
  const pathErr = validateRemoteBasePathInput();
  if (pathErr) {
    actionError.value = pathErr;
    return;
  }
  saving.value = true;
  actionError.value = null;
  sync.pauseAutoSync();
  try {
    const effectivePassword = clearPassword.value ? undefined : password.value || undefined;
    await sync.saveConfig({
      enabled: cfg.enabled,
      endpoint: endpoint.value,
      remoteBasePath: remoteBasePath.value,
      username: username.value,
      password: effectivePassword,
      clearPassword: clearPassword.value && !effectivePassword,
      autoSync: cfg.autoSync,
      syncOnTyping: cfg.syncOnTyping,
      confirmBeforePull: cfg.confirmBeforePull,
      debounceSecs: cfg.debounceSecs,
      minIntervalSecs: cfg.minIntervalSecs,
    });
    hydrateFromStore();
    testResult.value = null;
    ws.showToast("服务器与账号配置已保存");
  } catch (err) {
    actionError.value = formatErrorMessage(err);
  } finally {
    sync.resumeAutoSync();
    saving.value = false;
  }
}

onMounted(async () => {
  if (sync.config) {
    hydrateFromStore();
    return;
  }
  await sync.init();
  if (!hasUserEdited.value) {
    hydrateFromStore();
  }
});
</script>

<template>
  <!-- Quick Presets & Jianguoyun Guide -->
  <section class="card">
    <div class="preset-bar">
      <span class="preset-label">快速预设：</span>
      <button type="button" class="btn-outline small" :disabled="isBusy" @click="applyPreset('jianguoyun')">
        坚果云（推荐）
      </button>
      <button type="button" class="btn-outline small" :disabled="isBusy" @click="applyPreset('nextcloud')">
        Nextcloud / NAS
      </button>
      <button type="button" class="link-btn" :disabled="isBusy" @click="showGuide = !showGuide">
        {{ showGuide ? "收起坚果云配置说明" : "如何获取坚果云应用密码？" }}
      </button>
    </div>

    <div v-if="showGuide" class="guide-box">
      <p><strong>坚果云免费版友好配置步骤：</strong></p>
      <ol>
        <li>登录坚果云网页版，点击右上角账号名进入「账户信息」→「安全选项」。</li>
        <li>在「第三方应用管理」中点击「添加应用密码」，名称填 <code>Paperkite</code> 并生成密码。</li>
        <li>
          服务器地址保持 <code>https://dav.jianguoyun.com/dav/</code>，账号填坚果云登录邮箱，密码填刚才生成的<strong>应用密码</strong>（不是登录密码）。
        </li>
      </ol>
      <p class="guide-tip">
        纸鸢采用单次请求 <code>sync-manifest.json</code> 差异比对 + 停笔防抖与 429 自动退避，仅传输变动文件，大幅节省请求配额。
      </p>
    </div>
  </section>

  <!-- Server & Credential Form -->
  <section class="card">
    <fieldset class="form-grid" :disabled="isBusy">
      <div class="field">
        <label for="sync-endpoint">WebDAV 服务器地址</label>
        <input
          id="sync-endpoint"
          v-model="endpoint"
          type="url"
          placeholder="输入 WebDAV 服务器完整地址（含 https://）"
          @input="markEdited"
        />
      </div>

      <div class="field-row">
        <div class="field">
          <label for="sync-remote-dir">云端同步目录（必填）</label>
          <input
            id="sync-remote-dir"
            v-model="remoteBasePath"
            type="text"
            required
            placeholder="输入专属云端同步目录名"
            @input="markEdited"
          />
        </div>
        <div class="field">
          <label for="sync-username">账号 / 邮箱</label>
          <input
            id="sync-username"
            v-model="username"
            type="text"
            placeholder="输入账号或邮箱"
            @input="markEdited"
          />
        </div>
      </div>
      <span class="field-hint">
        同步文件统一存放在该专属子目录内，不允许留空写入网盘根目录。
      </span>

      <div class="field">
        <div class="label-row">
          <label for="sync-password">应用密码</label>
          <span v-if="sync.config?.hasPassword && !clearPassword" class="cred-badge">
            <ShieldCheck :size="12" />
            <span>已存于系统安全凭证存储（留空保持不变）</span>
          </span>
        </div>
        <div class="pw-row">
          <input
            id="sync-password"
            v-model="password"
            type="password"
            autocomplete="new-password"
            :placeholder="
              clearPassword
                ? '已标记清除密码，输入新密码将改为更新密码'
                : sync.config?.hasPassword
                  ? '已安全保存，如需更换请输入新密码'
                  : '请输入 WebDAV 第三方应用密码'
            "
            @input="markEdited"
          />
          <button
            v-if="sync.config?.hasPassword"
            type="button"
            class="ghost-danger-btn"
            @click="toggleClearPassword"
          >
            <KeyRound :size="13" />
            <span>{{ clearPassword ? "取消清除" : "清除已存密码" }}</span>
          </button>
        </div>
        <div v-if="clearPassword" class="result-banner warn">
          <AlertCircle :size="14" class="banner-icon" />
          <span>已标记清除已存密码：点击「保存配置」后将从系统安全存储删除原密码；直接输入新密码可自动取消清除并更新密码。</span>
        </div>
        <span class="field-hint">
          密码仅写入系统级安全凭证存储（Windows 凭证管理器 / Android Keystore），严禁写入工作区目录或上传云端。
        </span>
      </div>
    </fieldset>

    <div v-if="testResult" class="result-banner" :class="testResult.ok ? 'ok' : 'err'">
      <CheckCircle2 v-if="testResult.ok" :size="14" class="banner-icon" />
      <AlertCircle v-else :size="14" class="banner-icon" />
      <span>{{ testResult.message }}</span>
    </div>

    <div v-if="actionError" class="result-banner err">
      <AlertCircle :size="14" class="banner-icon" />
      <span>{{ actionError }}</span>
    </div>

    <div class="footer-actions">
      <button type="button" class="btn-outline" :disabled="isBusy" @click="handleTest">
        <Wifi :size="14" />
        <span>{{ testing ? "正在测试连接…" : "测试连接" }}</span>
      </button>
      <button type="button" class="btn-primary" :disabled="!canSave" @click="handleSave">
        <span>{{ saving ? "正在保存…" : "保存配置" }}</span>
      </button>
    </div>
  </section>
</template>

<style scoped src="./settingsShared.css"></style>
<style scoped>
.preset-bar {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 8px;
}

.preset-label {
  font-size: 12.5px;
  color: var(--text-secondary);
}

.link-btn {
  margin-left: auto;
  font-size: 12px;
  color: var(--accent);
}

.link-btn:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

@media (hover: hover) and (pointer: fine) {
  .link-btn:hover:not(:disabled) {
    text-decoration: underline;
  }
}

.guide-box {
  padding: 12px 14px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
  font-size: 12.5px;
  line-height: 1.6;
  color: var(--text-secondary);
}

.guide-box p {
  margin: 0 0 6px;
}

.guide-box ol {
  margin: 0 0 8px;
  padding-left: 18px;
}

.guide-box code {
  padding: 1px 5px;
  border-radius: 4px;
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  font-family: var(--font-mono);
  font-size: 11.5px;
  color: var(--text-primary);
}

.guide-box .guide-tip {
  margin: 0;
  font-size: 12px;
  color: var(--text-muted);
}

.form-grid {
  margin: 0;
  padding: 0;
  border: none;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.field-row {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 6px;
  min-width: 0;
}

.field label {
  font-size: 12.5px;
  font-weight: 500;
  color: var(--text-primary);
}

.field input {
  width: 100%;
  height: 36px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13px;
}

.field input:focus {
  border-color: var(--accent);
}

.label-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex-wrap: wrap;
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
  align-items: center;
  gap: 8px;
}

.pw-row input {
  flex: 1;
  min-width: 0;
}

.ghost-danger-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 36px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  border: 1px solid rgba(220, 38, 38, 0.35);
  color: var(--status-danger);
  font-size: 12px;
  white-space: nowrap;
  flex-shrink: 0;
}

.ghost-danger-btn:active {
  background: rgba(220, 38, 38, 0.08);
}

.ghost-danger-btn:disabled {
  opacity: 0.55;
  cursor: not-allowed;
}

@media (hover: hover) and (pointer: fine) {
  .ghost-danger-btn:hover {
    background: rgba(220, 38, 38, 0.08);
  }
}

.field-hint {
  font-size: 12px;
  line-height: 1.5;
  color: var(--text-muted);
}

.footer-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 10px;
  padding-top: 4px;
  flex-wrap: wrap;
}

@media (max-width: 640px) {
  .field-row {
    grid-template-columns: minmax(0, 1fr);
  }

  .pw-row {
    flex-direction: column;
    align-items: stretch;
  }

  .link-btn {
    margin-left: 0;
  }
}
</style>
