<script setup lang="ts">
import { AlertTriangle } from "@lucide/vue";
</script>

<template>
  <div class="diff-degraded-banner" role="status">
    <AlertTriangle :size="14" class="banner-icon" />
    <span>文本差异过大，已切换为快速逐行比对，局部可能存在错位，请核对后再继续操作。</span>
  </div>
</template>

<style scoped>
.diff-degraded-banner {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 7px 14px;
  background: rgba(217, 119, 6, 0.1);
  border-bottom: 1px solid var(--border-subtle);
  color: var(--status-warn);
  font-size: 12px;
  line-height: 1.5;
  flex-shrink: 0;
}

.banner-icon {
  flex-shrink: 0;
}
</style>
