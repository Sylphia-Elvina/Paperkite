<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { X } from "@lucide/vue";
import AppSelect, { type AppSelectOption } from "@/components/common/AppSelect.vue";
import { registerTopPopover } from "@/utils/dialogStack";
import {
  CHAPTER_STYLE_OPTIONS,
  COUNT_MODE_OPTIONS,
  VOLUME_STYLE_OPTIONS,
  formatNumberingPreview,
  type BookNumberingOverride,
  type CatalogNumberingConfig,
} from "@/utils/numbering";

const props = defineProps<{
  override: BookNumberingOverride;
  globalConfig: CatalogNumberingConfig;
}>();

const emit = defineEmits<{
  (e: "save", next: BookNumberingOverride): void;
  (e: "close"): void;
}>();

const draft = ref<BookNumberingOverride>({
  enabled: props.override.enabled,
  config: { ...props.override.config },
});

watch(
  () => props.override,
  (val) => {
    draft.value = {
      enabled: val.enabled,
      config: { ...val.config },
    };
  },
  { deep: true },
);

const volumeStyleOptions = computed<AppSelectOption[]>(() =>
  VOLUME_STYLE_OPTIONS.map((opt) => ({
    value: opt.value,
    label: opt.label,
    hint: opt.sample,
  })),
);

const chapterStyleOptions = computed<AppSelectOption[]>(() =>
  CHAPTER_STYLE_OPTIONS.map((opt) => ({
    value: opt.value,
    label: opt.label,
    hint: opt.sample,
  })),
);

const countModeOptions = computed<AppSelectOption[]>(() =>
  COUNT_MODE_OPTIONS.map((mode) => ({
    value: mode.value,
    label: mode.label,
  })),
);

function handleSave() {
  emit("save", {
    enabled: draft.value.enabled,
    config: { ...draft.value.config },
  });
}

let unregisterPopover: (() => void) | null = null;

onMounted(() => {
  unregisterPopover = registerTopPopover(() => emit("close"));
});

onBeforeUnmount(() => {
  unregisterPopover?.();
  unregisterPopover = null;
});
</script>

<template>
  <div class="numbering-popover" @click.stop>
    <div class="np-head">
      <span>本书自动编号</span>
      <button class="np-close" title="关闭" @click="emit('close')"><X :size="13" /></button>
    </div>

    <label class="np-toggle">
      <input v-model="draft.enabled" type="checkbox" />
      <span>为本书启用独立编号规则</span>
    </label>

    <div v-if="!draft.enabled" class="np-hint">
      当前跟随全局默认：分卷「{{ formatNumberingPreview("volume", globalConfig.volumeStyle) }}」，
      章节「{{ formatNumberingPreview("chapter", globalConfig.chapterStyle) }}」。
    </div>

    <div v-else class="np-fields">
      <div class="np-field">
        <span>分卷格式</span>
        <AppSelect v-model="draft.config.volumeStyle" :options="volumeStyleOptions" />
      </div>

      <div class="np-field">
        <span>章节格式</span>
        <AppSelect v-model="draft.config.chapterStyle" :options="chapterStyleOptions" />
      </div>

      <div class="np-field">
        <span>章节计数</span>
        <AppSelect v-model="draft.config.chapterCountMode" :options="countModeOptions" />
      </div>
    </div>

    <div class="np-foot">
      <button class="np-save-btn" @click="handleSave">保存设置</button>
    </div>
  </div>
</template>

<style scoped>
.numbering-popover {
  position: absolute;
  top: 42px;
  left: 8px;
  right: 8px;
  z-index: 40;
  padding: 12px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.np-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.np-close {
  width: 22px;
  height: 22px;
  border-radius: 4px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
}

.np-close:active {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.np-toggle {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 12px;
  color: var(--text-primary);
  cursor: pointer;
}

.np-hint {
  font-size: 11.5px;
  color: var(--text-secondary);
  line-height: 1.5;
  padding: 6px 8px;
  border-radius: var(--radius-sm);
  background: var(--bg-sidebar);
}

.np-fields {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.np-field {
  display: flex;
  flex-direction: column;
  gap: 3px;
  font-size: 11.5px;
  color: var(--text-secondary);
}

.np-field select {
  padding: 5px 7px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 12px;
}

.np-foot {
  display: flex;
  justify-content: flex-end;
}

.np-save-btn {
  padding: 5px 12px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 12px;
  font-weight: 500;
}

.np-save-btn:active {
  background: var(--accent-hover);
}

@media (hover: hover) and (pointer: fine) {
  .np-close:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .np-save-btn:hover {
    background: var(--accent-hover);
  }
}
</style>
