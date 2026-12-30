<script setup lang="ts">
import { computed, ref, watch } from "vue";
import DiffDegradedBanner from "@/components/common/DiffDegradedBanner.vue";
import type { DiffLine } from "@/utils/diff";
import { buildDisplayDiffRows } from "@/utils/lineDiffRows";

const props = withDefaults(
  defineProps<{
    lines: DiffLine[];
    degraded?: boolean;
    foldUnchanged?: boolean;
    contextRadius?: number;
    resetKey?: string | number;
    legendDelLabel?: string;
    legendAddLabel?: string;
    emptyText?: string;
  }>(),
  {
    degraded: false,
    foldUnchanged: true,
    contextRadius: 1,
    emptyText: "（内容完全一致，无行级差异）",
  },
);

const expandedFoldKeys = ref<Set<string>>(new Set());

watch(
  () => props.resetKey,
  () => {
    if (expandedFoldKeys.value.size > 0) {
      expandedFoldKeys.value = new Set();
    }
  },
);

const hasLegend = computed(() =>
  Boolean(props.legendDelLabel || props.legendAddLabel),
);

const displayRows = computed(() =>
  buildDisplayDiffRows(props.lines, {
    foldUnchanged: props.foldUnchanged,
    contextRadius: props.contextRadius,
    expandedFoldKeys: expandedFoldKeys.value,
  }),
);

function expandFoldRange(foldKey: string) {
  if (!foldKey || expandedFoldKeys.value.has(foldKey)) return;
  const next = new Set(expandedFoldKeys.value);
  next.add(foldKey);
  expandedFoldKeys.value = next;
}
</script>

<template>
  <div class="unified-diff-root">
    <DiffDegradedBanner v-if="degraded" />

    <div v-if="hasLegend" class="diff-legend">
      <span v-if="legendDelLabel" class="legend-item legend-del">
        <span class="legend-sign">-</span>
        <span>{{ legendDelLabel }}</span>
      </span>
      <span v-if="legendAddLabel" class="legend-item legend-add">
        <span class="legend-sign">+</span>
        <span>{{ legendAddLabel }}</span>
      </span>
    </div>

    <div v-if="lines.length === 0" class="diff-empty">
      {{ emptyText }}
    </div>

    <div v-else class="diff-viewer">
      <template
        v-for="(row, idx) in displayRows"
        :key="row.kind === 'fold' ? `fold-${row.foldKey}` : `line-${idx}`"
      >
        <button
          v-if="row.kind === 'fold'"
          type="button"
          class="diff-row diff-fold"
          @click="row.foldKey && expandFoldRange(row.foldKey)"
        >
          <span class="diff-sign">⋯</span>
          <span class="diff-text">已折叠 {{ row.foldedCount }} 行未变动内容（点击展开）</span>
        </button>
        <div
          v-else
          class="diff-row"
          :class="`diff-${row.type}`"
        >
          <span class="diff-sign">
            {{ row.type === "add" ? "+" : row.type === "del" ? "-" : " " }}
          </span>
          <span class="diff-text">{{ row.text || " " }}</span>
        </div>
      </template>
    </div>
  </div>
</template>

<style scoped>
.unified-diff-root {
  display: flex;
  flex-direction: column;
  flex: 1;
  min-height: 0;
  overflow: hidden;
}

.diff-legend {
  display: flex;
  align-items: center;
  gap: 14px;
  padding: 6px 14px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
  color: var(--text-secondary);
  font-family: var(--font-sans);
  font-size: 11.5px;
  line-height: 1.4;
  flex-shrink: 0;
}

.legend-item {
  display: inline-flex;
  align-items: center;
  gap: 5px;
}

.legend-sign {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  width: 14px;
  height: 14px;
  border-radius: 3px;
  font-family: var(--font-mono);
  font-weight: 700;
  font-size: 11px;
}

.legend-del .legend-sign {
  background: rgba(220, 38, 38, 0.14);
  color: var(--status-danger);
}

.legend-add .legend-sign {
  background: rgba(22, 163, 74, 0.14);
  color: var(--status-ok);
}

.diff-empty {
  flex: 1;
  min-height: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 24px 16px;
  color: var(--text-muted);
  font-family: var(--font-sans);
  font-size: 13px;
  text-align: center;
}

.diff-viewer {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 8px 0;
  font-family: var(--font-mono);
  font-size: 12.5px;
  line-height: 1.6;
}

.diff-row {
  display: flex;
  align-items: flex-start;
  padding: 1px 14px;
  white-space: pre-wrap;
  word-break: break-word;
}

.diff-sign {
  width: 18px;
  flex-shrink: 0;
  user-select: none;
  color: var(--text-muted);
}

.diff-text {
  flex: 1;
  min-width: 0;
}

.diff-add {
  background: rgba(22, 163, 74, 0.12);
}

.diff-add .diff-sign {
  color: var(--status-ok);
  font-weight: 700;
}

.diff-del {
  background: rgba(220, 38, 38, 0.12);
}

.diff-del .diff-sign {
  color: var(--status-danger);
  font-weight: 700;
}

.diff-fold {
  width: 100%;
  border: none;
  text-align: left;
  background: var(--bg-subtle);
  color: var(--text-muted);
  font-family: var(--font-sans);
  font-size: 11.5px;
  padding: 5px 14px;
  margin: 4px 0;
  cursor: pointer;
  transition: background var(--transition-fast), color var(--transition-fast), opacity var(--transition-fast);
}

.diff-fold:active {
  opacity: 0.85;
}

@media (hover: hover) and (pointer: fine) {
  .diff-fold:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}
</style>
