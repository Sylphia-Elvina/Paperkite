<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import type { AppSelectOption } from "@/components/common/AppSelect.vue";
import AppStateNotice from "@/components/common/AppStateNotice.vue";
import SettingsSelectRow from "@/components/lobby/settings/SettingsSelectRow.vue";
import SettingsSwitchRow from "@/components/lobby/settings/SettingsSwitchRow.vue";
import { useOperationLockStore } from "@/stores/operationLock";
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
const operationLock = useOperationLockStore();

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
  {
    value: "auto",
    label: "自动同步",
    description: "启动拉取，停笔、切页与退出时自动推送",
  },
  {
    value: "manual",
    label: "手动同步",
    description: "不产生后台自动请求，仅在点击同步按钮时执行",
  },
];

const syncModeDescription = computed(() =>
  autoSync.value
    ? "启动拉取、切换/关闭章节或书籍且有改动时推送，并在离开应用前兜底同步。"
    : "不产生任何后台自动请求，仅在手动点击同步按钮时执行同步。",
);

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

const isBusy = computed(() => saving.value || sync.syncing || operationLock.isLocked);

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
  if (isBusy.value || !isDirty.value) return;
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
  sync.pauseAutoSync();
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
  <section class="card">
    <fieldset class="form-grid" :disabled="isBusy">
      <SettingsSwitchRow
        label="启用 WebDAV 云同步"
        description="开启后通过您自己的 WebDAV 网盘跨设备增量同步作品"
        :model-value="enabled"
        :disabled="isBusy"
        @update:model-value="
          markEdited();
          enabled = $event;
        "
      />

      <AppStateNotice
        v-if="enabled && !hasServerConfigured"
        variant="warn"
        compact
        message="尚未完成服务器与账号配置，请先前往配置并保存。"
      >
        <template #action>
          <button
            type="button"
            class="link-btn"
            :disabled="isBusy"
            @click="ui.navigateMeSubpage('sync-server')"
          >
            前往配置
          </button>
        </template>
      </AppStateNotice>

      <div class="row-divider" />

      <SettingsSwitchRow
        label="云端变更落盘前弹窗预览确认"
        description="检测到云端有修改、新增或删除将写入本机时，先展示差异列表确认后再落盘；仅本地上传静默完成，写作中途后台检测仅在状态栏提醒。"
        :model-value="confirmBeforePull"
        :disabled="isBusy"
        @update:model-value="
          markEdited();
          confirmBeforePull = $event;
        "
      />

      <div class="row-divider" />

      <SettingsSelectRow
        v-model="syncModeValue"
        label="同步模式"
        :description="syncModeDescription"
        :options="syncModeOptions"
        :disabled="isBusy"
      />

      <div v-if="autoSync" class="auto-subbox">
        <SettingsSwitchRow
          label="打字停笔时自动同步"
          description="关闭后仅在切换章节/书籍与退出软件时推送，更省请求配额"
          :model-value="syncOnTyping"
          :disabled="isBusy"
          @update:model-value="
            markEdited();
            syncOnTyping = $event;
          "
        />

        <div class="field-row" :class="{ single: !syncOnTyping }">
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

    <AppStateNotice v-if="actionError" variant="error" compact :message="actionError" />

    <div class="footer-actions">
      <button
        type="button"
        class="btn-primary"
        :disabled="!isDirty || isBusy"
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

.link-btn {
  font-size: 12px;
  font-weight: 600;
  color: var(--accent);
  white-space: nowrap;
}

@media (hover: hover) and (pointer: fine) {
  .link-btn:hover {
    text-decoration: underline;
  }
}

.row-divider {
  height: 1px;
  background: var(--border-subtle);
  margin: 0;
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

.field-row.single {
  grid-template-columns: minmax(0, 1fr);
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
