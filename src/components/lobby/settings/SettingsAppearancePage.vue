<script setup lang="ts">
import { useUiStore } from "@/stores/ui";

const ui = useUiStore();
</script>

<template>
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

<style scoped src="./settingsShared.css"></style>
<style scoped>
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

@media (hover: hover) and (pointer: fine) {
  .theme-chip:hover {
    border-color: var(--border-strong);
  }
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

@media (max-width: 767px) {
  .theme-picker {
    grid-template-columns: 1fr;
  }
}
</style>
