<script setup lang="ts">
import { ArrowLeft, RotateCcw, Shield, ShieldCheck } from "@lucide/vue";
import { useUiStore, type PrivacyFocusScope } from "@/stores/ui";

withDefaults(
  defineProps<{
    compact?: boolean;
  }>(),
  {
    compact: false,
  },
);

const emit = defineEmits<{
  (e: "back"): void;
}>();

const ui = useUiStore();

const focusScopeOptions: Array<{ value: PrivacyFocusScope; label: string }> = [
  { value: "visual-line", label: "当前行" },
  { value: "visual-line-prev", label: "当前+上行" },
  { value: "sentence", label: "当前句" },
  { value: "paragraph", label: "当前段" },
];
</script>

<template>
  <div class="privacy-panel" :class="{ compact }">
    <div class="pp-head">
      <button type="button" class="pp-back-btn" @click="emit('back')">
        <ArrowLeft :size="15" />
        <span>返回</span>
      </button>
      <span class="pp-title">隐私模式</span>
      <button type="button" class="pp-reset-btn" title="恢复默认参数" @click="ui.resetPrivacySettings()">
        <RotateCcw :size="12" />
        <span>重置</span>
      </button>
    </div>

    <div class="pp-body">
      <!-- Master toggle -->
      <div
        class="pp-card pp-master-card"
        :class="{ active: ui.isPrivacyActive }"
        role="button"
        tabindex="0"
        @click="ui.setPrivacyEnabled(!ui.privacy.enabled)"
        @keydown.enter.prevent="ui.setPrivacyEnabled(!ui.privacy.enabled)"
        @keydown.space.prevent="ui.setPrivacyEnabled(!ui.privacy.enabled)"
      >
        <div class="pp-master-info">
          <div class="pp-master-icon">
            <ShieldCheck v-if="ui.isPrivacyActive" :size="17" />
            <Shield v-else :size="17" />
          </div>
          <div class="pp-master-text">
            <div class="pp-card-title">开启隐私模式</div>
            <div class="pp-card-sub">
              {{ ui.isPrivacyActive ? "已对正文画布生效" : "防旁人窥视正文内容" }}
            </div>
          </div>
        </div>
        <button
          type="button"
          class="pp-switch"
          role="switch"
          :aria-checked="ui.privacy.enabled"
          :class="{ on: ui.privacy.enabled }"
          @click.stop="ui.setPrivacyEnabled(!ui.privacy.enabled)"
        >
          <span class="pp-switch-thumb" />
        </button>
      </div>

      <!-- Mode 1: Low-contrast fade -->
      <div class="pp-card">
        <div class="pp-row">
          <div class="pp-row-text">
            <div class="pp-card-title">淡色隐身</div>
            <div class="pp-card-sub">降低文字与背景对比度，焦点区更清晰</div>
          </div>
          <button
            type="button"
            class="pp-switch"
            role="switch"
            :aria-checked="ui.privacy.fadeEnabled"
            :class="{ on: ui.privacy.fadeEnabled }"
            @click="ui.setPrivacyFadeEnabled(!ui.privacy.fadeEnabled)"
          >
            <span class="pp-switch-thumb" />
          </button>
        </div>

        <Transition name="pk-collapse">
          <div v-if="ui.privacy.fadeEnabled" class="pp-slider-stack">
            <label class="pp-slider-group">
              <div class="pp-slider-head">
                <span>聚焦区变淡强度</span>
                <strong>{{ ui.privacy.focusFadeIntensity }}%</strong>
              </div>
              <input
                v-model.number="ui.privacy.focusFadeIntensity"
                type="range"
                min="0"
                max="100"
                step="1"
              />
            </label>
            <label class="pp-slider-group">
              <div class="pp-slider-head">
                <span>非聚焦区变淡强度</span>
                <strong>{{ ui.privacy.dimFadeIntensity }}%</strong>
              </div>
              <input
                v-model.number="ui.privacy.dimFadeIntensity"
                type="range"
                min="0"
                max="100"
                step="1"
              />
            </label>
          </div>
        </Transition>
      </div>

      <!-- Mode 2: Depth blur -->
      <div class="pp-card">
        <div class="pp-row">
          <div class="pp-row-text">
            <div class="pp-card-title">景深模糊</div>
            <div class="pp-card-sub">对非焦点正文施加模糊，仅焦点区清晰</div>
          </div>
          <button
            type="button"
            class="pp-switch"
            role="switch"
            :aria-checked="ui.privacy.blurEnabled"
            :class="{ on: ui.privacy.blurEnabled }"
            @click="ui.setPrivacyBlurEnabled(!ui.privacy.blurEnabled)"
          >
            <span class="pp-switch-thumb" />
          </button>
        </div>

        <Transition name="pk-collapse">
          <label v-if="ui.privacy.blurEnabled" class="pp-slider-group">
            <div class="pp-slider-head">
              <span>模糊强度</span>
              <strong>{{ ui.privacy.blurIntensity }}%</strong>
            </div>
            <input
              v-model.number="ui.privacy.blurIntensity"
              type="range"
              min="1"
              max="100"
              step="1"
            />
          </label>
        </Transition>
      </div>

      <!-- Focus scope selector -->
      <div class="pp-card">
        <div class="pp-card-title">焦点可见范围</div>
        <div class="pp-scope-grid" role="radiogroup" aria-label="焦点可见范围">
          <button
            v-for="opt in focusScopeOptions"
            :key="opt.value"
            type="button"
            class="pp-scope-btn"
            role="radio"
            :aria-checked="ui.privacy.focusScope === opt.value"
            :class="{ active: ui.privacy.focusScope === opt.value }"
            @click="ui.privacy.focusScope = opt.value"
          >
            {{ opt.label }}
          </button>
        </div>
      </div>

      <p class="pp-note">淡色隐身与景深模糊可单独开启或同时叠加，仅在正文页面生效。</p>
    </div>
  </div>
</template>

<style scoped>
.privacy-panel {
  display: flex;
  flex-direction: column;
  height: 100%;
  min-height: 0;
}

.pp-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  padding: 10px 14px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.privacy-panel.compact .pp-head {
  padding: 10px 12px;
}

.pp-back-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12.5px;
  color: var(--text-secondary);
  padding: 3px 6px 3px 2px;
  border-radius: var(--radius-sm);
}

.pp-back-btn:hover {
  color: var(--text-primary);
  background: var(--bg-hover);
}

.pp-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.pp-reset-btn {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-size: 11.5px;
  color: var(--accent);
  padding: 3px 4px;
  border-radius: var(--radius-sm);
}

.pp-reset-btn:hover {
  background: var(--accent-soft);
}

.pp-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 12px 14px 18px;
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.privacy-panel.compact .pp-body {
  padding: 12px 12px 16px;
}

.pp-card {
  display: flex;
  flex-direction: column;
  gap: 10px;
  padding: 11px 12px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
}

.pp-master-card {
  flex-direction: row;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  cursor: pointer;
  transition:
    background var(--transition-fast),
    border-color var(--transition-fast);
}

.pp-master-card.active {
  background: var(--accent-soft);
  border-color: var(--accent);
}

.pp-master-info {
  display: flex;
  align-items: center;
  gap: 9px;
  min-width: 0;
}

.pp-master-icon {
  width: 30px;
  height: 30px;
  border-radius: 8px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: var(--bg-elevated);
  color: var(--text-secondary);
  flex-shrink: 0;
}

.pp-master-card.active .pp-master-icon {
  color: var(--accent);
}

.pp-master-text,
.pp-row-text {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.pp-row {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
}

.pp-card-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
  line-height: 1.3;
}

.pp-card-sub {
  font-size: 11.5px;
  color: var(--text-muted);
  line-height: 1.35;
}

.pp-switch {
  position: relative;
  width: 38px;
  height: 22px;
  border-radius: 999px;
  background: var(--border-strong);
  flex-shrink: 0;
  transition: background 160ms ease;
}

.pp-switch.on {
  background: var(--accent);
}

.pp-switch-thumb {
  position: absolute;
  top: 2px;
  left: 2px;
  width: 18px;
  height: 18px;
  border-radius: 50%;
  background: #ffffff;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.2);
  transition: transform 180ms cubic-bezier(0.22, 1, 0.36, 1);
}

.pp-switch.on .pp-switch-thumb {
  transform: translateX(16px);
}

.pp-slider-stack {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.pp-slider-group {
  display: flex;
  flex-direction: column;
  gap: 6px;
  padding-top: 8px;
  border-top: 1px solid var(--border-subtle);
}

.pp-slider-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12px;
  color: var(--text-secondary);
}

.pp-slider-head strong {
  color: var(--text-primary);
  font-weight: 600;
  font-variant-numeric: tabular-nums;
}

.pp-slider-group input[type="range"] {
  width: 100%;
  accent-color: var(--accent);
  cursor: pointer;
}

.pp-scope-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 6px;
}

.pp-scope-btn {
  padding: 7px 6px;
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  font-size: 12px;
  color: var(--text-secondary);
  text-align: center;
  transition:
    background var(--transition-fast),
    color var(--transition-fast),
    border-color var(--transition-fast);
}

.pp-scope-btn.active {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
  font-weight: 600;
}

.pp-note {
  margin: 0;
  font-size: 11.5px;
  line-height: 1.5;
  color: var(--text-muted);
  text-align: center;
  padding: 2px 4px 0;
}
</style>
