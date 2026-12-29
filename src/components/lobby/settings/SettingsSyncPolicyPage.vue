<script setup lang="ts">
import { computed, onMounted, ref, watch } from "vue";
import { AlertCircle } from "@lucide/vue";
import AppSelect, { type AppSelectOption } from "@/components/common/AppSelect.vue";
import { useSyncStore } from "@/stores/sync";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import { formatErrorMessage } from "@/utils/error";

const emit = defineEmits<{
  (e: "busy-change", busy: boolean): void;
}>();

const sync = useSyncStore();
const ws = useWorkspaceStore();
const ui = useUiStore();

const enabled = ref(false);
const confirmBeforePull = ref(true);
const autoSync = ref(true);
const syncOnTyping = ref(true);
const debounceSecs = ref<number | string>(15);
const minIntervalSecs = ref<number | string>(60);

const saving = ref(false);
const hasUserEdited = ref(false);
const actionError = ref<string | null>(null);

const syncModeOptions: AppSelectOption[] = [
  { value: "auto", label: "自动同步", hint: "启动拉取，停笔/切页/退出自动推送" },
  { value: "manual", label: "手动同步", hint: "仅在点击同步按钮时执行" },
];

const syncModeValue = computed({
  get: () => (autoSync.value ? "auto" : "manual"),
  set: (val: string) => {
    hasUserEdited.value = true;
    autoSync.value = val === "auto";
  },
});

const hasServerConfigured = computed(() =>
  Boolean(
    sync.config?.endpoint?.trim() &&
      sync.config?.remoteBasePath?.trim() &&
      sync.config?.username?.trim() &&
      sync.config?.hasPassword,
  ),
);

function parseNumberInput(raw: number | string): number | null {
  if (typeof raw === "number") {
    return Number.isFinite(raw) ? raw : null;
  }
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const parsed = Number(trimmed);
  return Number.isFinite(parsed) ? parsed : null;
}

function clampDebounce(raw: number | string): number | null {
  const num = parseNumberInput(raw);
  return num === null ? null : Math.min(120, Math.max(5, Math.round(num)));
}

function clampMinInterval(raw: number | string): number | null {
  const num = parseNumberInput(raw);
  return num === null ? null : Math.min(600, Math.max(15, Math.round(num)));
}

const isDirty = computed(() => {
  const cfg = sync.config;
  if (!cfg) return false;
  const nextDebounce = clampDebounce(debounceSecs.value);
  const nextMinInterval = clampMinInterval(minIntervalSecs.value);
  return (
    enabled.value !== cfg.enabled ||
    confirmBeforePull.value !== cfg.confirmBeforePull ||
    autoSync.value !== cfg.autoSync ||
    syncOnTyping.value !== cfg.syncOnTyping ||
    nextDebounce === null ||
    nextDebounce !== cfg.debounceSecs ||
    nextMinInterval === null ||
    nextMinInterval !== cfg.minIntervalSecs
  );
});

watch(saving, (busy) => {
  emit("busy-change", busy);
});

watch(enabled, (val) => {
  if (!val) {
    actionError.value = null;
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
  enabled.value = cfg.enabled;
  confirmBeforePull.value = cfg.confirmBeforePull;
  autoSync.value = cfg.autoSync;
  syncOnTyping.value = cfg.syncOnTyping;
  debounceSecs.value = cfg.debounceSecs;
  minIntervalSecs.value = cfg.minIntervalSecs;
  hasUserEdited.value = false;
}

function markEdited() {
  hasUserEdited.value = true;
}

async function handleSave() {
  if (saving.value || !isDirty.value) return;
  const cfg = sync.config;
  if (!cfg) return;
  if (enabled.value && !hasServerConfigured.value) {
    actionError.value = "尚未完成服务器与账号配置，请先在「服务器与账号配置」中填写地址、目录、账号与密码并保存";
    return;
  }
  const nextDebounce = clampDebounce(debounceSecs.value);
  if (nextDebounce === null) {
    actionError.value = "请填写有效的停笔防抖延迟（5–120 秒）";
    return;
  }
  const nextMinInterval = clampMinInterval(minIntervalSecs.value);
  if (nextMinInterval === null) {
    actionError.value = "请填写有效的最小推送间隔（15–600 秒）";
    return;
  }

  saving.value = true;
  actionError.value = null;
  try {
    await sync.saveConfig({
      enabled: enabled.value,
      endpoint: cfg.endpoint,
      remoteBasePath: cfg.remoteBasePath,
      username: cfg.username,
      password: undefined,
      clearPassword: false,
      autoSync: autoSync.value,
      syncOnTyping: syncOnTyping.value,
      confirmBeforePull: confirmBeforePull.value,
      debounceSecs: nextDebounce,
      minIntervalSecs: nextMinInterval,
    });
    hydrateFromStore();
    ws.showToast("同步策略已保存");
  } catch (err) {
    actionError.value = formatErrorMessage(err);
  } finally {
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
  <section class="card">
    <fieldset class="form-grid" :disabled="saving">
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
          @click="
            markEdited();
            enabled = !enabled;
          "
        >
          <span class="pk-switch-thumb" />
        </button>
      </div>

      <div v-if="enabled && !hasServerConfigured" class="inline-notice">
        <span>尚未完成服务器与账号配置，请先前往配置并保存。</span>
        <button type="button" class="link-btn" @click="ui.meSubpage = 'sync-server'">
          前往配置
        </button>
      </div>

      <div class="row-divider" />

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
          @click="
            markEdited();
            confirmBeforePull = !confirmBeforePull;
          "
        >
          <span class="pk-switch-thumb" />
        </button>
      </div>

      <div class="row-divider" />

      <div class="field">
        <label>同步模式</label>
        <AppSelect v-model="syncModeValue" :options="syncModeOptions" :disabled="saving" />
        <span class="field-hint">
          {{
            autoSync
              ? "自动模式：启动拉取、切换/关闭章节或书籍且有改动时推送，并在离开应用前兜底同步（Windows 关闭软件前 / Android 切后台前）。"
              : "手动模式：不产生任何后台自动请求，仅在您点击同步按钮时执行同步。"
          }}
        </span>
      </div>

      <div v-if="autoSync" class="auto-subbox">
        <div class="toggle-row">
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
            @click="
              markEdited();
              syncOnTyping = !syncOnTyping;
            "
          >
            <span class="pk-switch-thumb" />
          </button>
        </div>

        <div class="field-row">
          <div v-if="syncOnTyping" class="field">
            <label for="sync-debounce-secs">停笔防抖延迟（秒，默认 15）</label>
            <input
              id="sync-debounce-secs"
              v-model.number="debounceSecs"
              type="number"
              min="5"
              max="120"
              @input="markEdited"
            />
          </div>
          <div class="field">
            <label for="sync-min-interval-secs">最小推送间隔（秒，默认 60）</label>
            <input
              id="sync-min-interval-secs"
              v-model.number="minIntervalSecs"
              type="number"
              min="15"
              max="600"
              @input="markEdited"
            />
          </div>
        </div>
      </div>
    </fieldset>

    <div v-if="actionError" class="result-banner err">
      <AlertCircle :size="14" class="banner-icon" />
      <span>{{ actionError }}</span>
    </div>

    <div class="footer-actions">
      <button
        type="button"
        class="btn-primary"
        :disabled="!isDirty || saving"
        @click="handleSave"
      >
        <span>{{ saving ? "正在保存…" : "保存配置" }}</span>
      </button>
    </div>
  </section>
</template>

<style scoped src="./settingsShared.css"></style>
<style scoped>
.form-grid {
  margin: 0;
  padding: 0;
  border: none;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.toggle-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 14px;
}

.toggle-copy {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.toggle-title {
  font-size: 13.5px;
  font-weight: 500;
  color: var(--text-primary);
}

.toggle-sub {
  font-size: 12px;
  line-height: 1.5;
  color: var(--text-muted);
}

.inline-notice {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  flex-wrap: wrap;
  padding: 8px 11px;
  border-radius: var(--radius-sm);
  background: rgba(245, 158, 11, 0.12);
  color: var(--status-warn);
  font-size: 12px;
}

.link-btn {
  font-size: 12px;
  font-weight: 600;
  color: var(--accent);
}

.link-btn:hover {
  text-decoration: underline;
}

.row-divider {
  height: 1px;
  background: var(--border-subtle);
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

.field-hint {
  font-size: 12px;
  line-height: 1.5;
  color: var(--text-muted);
}

.auto-subbox {
  padding: 12px 14px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.field-row {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px;
}

.footer-actions {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  padding-top: 2px;
}

@media (max-width: 640px) {
  .field-row {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
