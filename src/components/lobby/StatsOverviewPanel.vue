<script setup lang="ts">
import { computed, onMounted } from "vue";
import { BookOpen } from "@lucide/vue";
import AppStateNotice from "@/components/common/AppStateNotice.vue";
import { useWorkspaceStore } from "@/stores/workspace";

const ws = useWorkspaceStore();

const overview = computed(() => ws.workspaceStats);

const todayMinutes = computed(() => {
  const secs = overview.value?.todayActiveSeconds ?? 0;
  return Math.floor(secs / 60);
});

const todaySpeed = computed(() => {
  const words = overview.value?.todayNetWords ?? 0;
  const secs = overview.value?.todayActiveSeconds ?? 0;
  if (words <= 0 || secs < 60) return 0;
  return Math.round(words / (secs / 60));
});

function formatDuration(secs: number): string {
  const mins = Math.floor(secs / 60);
  if (mins < 60) return `${mins} 分钟`;
  const h = Math.floor(mins / 60);
  const m = mins % 60;
  return m > 0 ? `${h} 小时 ${m} 分` : `${h} 小时`;
}

onMounted(() => {
  void ws.refreshWorkspaceStats();
});
</script>

<template>
  <div class="stats-panel">
    <div class="panel-head">
      <h2>数据</h2>
    </div>

    <div class="stats-scroll">
      <!-- Minimal MVP 4-card summary -->
      <section class="summary-grid">
        <div class="stat-card">
          <div class="stat-value">
            <template v-if="overview">
              {{ overview.todayNetWords >= 0 ? overview.todayNetWords.toLocaleString() : overview.todayNetWords }}
              <span class="stat-unit">字</span>
            </template>
            <span v-else>—</span>
          </div>
          <div class="stat-label">今日字数</div>
        </div>

        <div class="stat-card">
          <div class="stat-value">
            <template v-if="overview">
              {{ overview.totalWords.toLocaleString() }}
              <span class="stat-unit">字</span>
            </template>
            <span v-else>—</span>
          </div>
          <div class="stat-label">累计总字数</div>
        </div>

        <div class="stat-card">
          <div class="stat-value">
            <template v-if="overview">
              {{ todayMinutes }}
              <span class="stat-unit">分钟</span>
            </template>
            <span v-else>—</span>
          </div>
          <div class="stat-label">今日时长</div>
        </div>

        <div class="stat-card">
          <div class="stat-value">
            <template v-if="overview">
              {{ todaySpeed }}
              <span class="stat-unit">字/分</span>
            </template>
            <span v-else>—</span>
          </div>
          <div class="stat-label">今日速度</div>
        </div>
      </section>

      <!-- Per-book overview -->
      <section class="section-block">
        <h3>各书字数概览</h3>
        <AppStateNotice
          v-if="ws.statsLoading && !overview"
          variant="loading"
          message="正在加载作品字数统计…"
          bordered
        />
        <AppStateNotice
          v-else-if="ws.statsError && !overview"
          variant="error"
          :message="`加载作品字数统计失败：${ws.statsError}`"
          bordered
        >
          <template #action>
            <button
              type="button"
              class="retry-btn"
              :disabled="ws.statsLoading"
              @click="ws.refreshWorkspaceStats()"
            >
              重试
            </button>
          </template>
        </AppStateNotice>
        <AppStateNotice
          v-else-if="!overview || overview.books.length === 0"
          variant="empty"
          message="暂无作品记录。"
          bordered
        />
        <div v-else class="book-stats-list">
          <button
            v-for="b in overview.books"
            :key="b.bookId"
            class="book-stat-row"
            @click="ws.openBookInTab(b.bookId)"
          >
            <BookOpen :size="14" class="row-icon" />
            <span class="bs-title">{{ b.title }}</span>
            <span class="bs-today" :class="{ positive: b.todayNetWords > 0 }">
              今日 {{ b.todayNetWords >= 0 ? `+${b.todayNetWords}` : b.todayNetWords }} 字
            </span>
            <span class="bs-total">全书 {{ b.totalWords.toLocaleString() }} 字</span>
          </button>
        </div>
      </section>

      <!-- Daily log list -->
      <section class="section-block">
        <h3>每日字数记录</h3>
        <AppStateNotice
          v-if="ws.statsLoading && !overview"
          variant="loading"
          message="正在加载每日字数记录…"
          bordered
        />
        <AppStateNotice
          v-else-if="ws.statsError && !overview"
          variant="error"
          :message="`加载每日字数记录失败：${ws.statsError}`"
          bordered
        >
          <template #action>
            <button
              type="button"
              class="retry-btn"
              :disabled="ws.statsLoading"
              @click="ws.refreshWorkspaceStats()"
            >
              重试
            </button>
          </template>
        </AppStateNotice>
        <AppStateNotice
          v-else-if="!overview || overview.dailyEntries.length === 0"
          variant="empty"
          message="还没有每日码字流水，开始写作后将自动按日静默记录。"
          bordered
        />
        <div v-else class="daily-table">
          <div class="daily-head">
            <span>日期</span>
            <span>当日净增</span>
            <span>活跃时长</span>
            <span>累计字数</span>
          </div>
          <div v-for="row in overview.dailyEntries" :key="row.date" class="daily-row">
            <span class="mono">{{ row.date }}</span>
            <span :class="{ positive: row.netWords > 0 }">
              {{ row.netWords >= 0 ? `+${row.netWords.toLocaleString()}` : row.netWords.toLocaleString() }} 字
            </span>
            <span class="muted">{{ formatDuration(row.activeSeconds) }}</span>
            <span class="muted">{{ row.totalWords.toLocaleString() }} 字</span>
          </div>
        </div>
      </section>
    </div>
  </div>
</template>

<style scoped>
.stats-panel {
  display: flex;
  flex-direction: column;
  width: 100%;
  min-width: 0;
  height: 100%;
  min-height: 0;
}

.panel-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 18px 28px 12px;
  flex-shrink: 0;
}

.panel-head h2 {
  margin: 0;
  font-size: 16px;
  font-weight: 600;
}

.stats-scroll {
  flex: 1;
  overflow-y: auto;
  padding: 6px 28px 36px;
  display: flex;
  flex-direction: column;
  gap: 24px;
  max-width: 920px;
}

.summary-grid {
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  gap: 14px;
}

.stat-card {
  padding: 16px 18px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
}

.stat-value {
  font-size: 22px;
  font-weight: 700;
  color: var(--text-primary);
  line-height: 1.25;
}

.stat-unit {
  font-size: 12px;
  font-weight: 400;
  color: var(--text-secondary);
  margin-left: 2px;
}

.stat-label {
  margin-top: 6px;
  font-size: 12px;
  color: var(--text-muted);
}

.section-block h3 {
  margin: 0 0 10px;
  font-size: 13.5px;
  font-weight: 600;
  color: var(--text-secondary);
}

.book-stats-list {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.book-stat-row {
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 11px 14px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  text-align: left;
  transition: border-color var(--transition-fast), background var(--transition-fast);
}

.retry-btn {
  padding: 4px 10px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  font-weight: 500;
  color: var(--status-danger);
  border: 1px solid currentColor;
  background: transparent;
  white-space: nowrap;
}

.retry-btn:active:not(:disabled) {
  background: rgba(220, 38, 38, 0.12);
}

.retry-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.book-stat-row:active {
  background: var(--bg-hover);
}

@media (hover: hover) and (pointer: fine) {
  .retry-btn:hover:not(:disabled) {
    background: rgba(220, 38, 38, 0.12);
  }

  .book-stat-row:hover {
    border-color: var(--accent);
    background: var(--bg-hover);
  }
}

.row-icon {
  color: var(--text-muted);
}

.bs-title {
  font-weight: 600;
  color: var(--text-primary);
  flex: 1;
}

.bs-today {
  font-size: 12.5px;
  color: var(--text-secondary);
}

.bs-total {
  font-size: 12.5px;
  color: var(--text-muted);
  min-width: 100px;
  text-align: right;
}

.positive {
  color: var(--status-ok);
  font-weight: 500;
}

.daily-table {
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-md);
  overflow: hidden;
  background: var(--bg-elevated);
}

.daily-head,
.daily-row {
  display: grid;
  grid-template-columns: 1.2fr 1fr 1fr 1fr;
  padding: 9px 14px;
  font-size: 12.5px;
  align-items: center;
}

.daily-head {
  background: var(--bg-sidebar);
  color: var(--text-muted);
  font-weight: 600;
  border-bottom: 1px solid var(--border-subtle);
}

.daily-row + .daily-row {
  border-top: 1px solid var(--border-subtle);
}

.mono {
  font-family: var(--font-mono);
  font-size: 12px;
}

.muted {
  color: var(--text-secondary);
}

@media (max-width: 780px) {
  .panel-head {
    padding: 12px 14px 8px;
  }

  .stats-scroll {
    padding: 4px 14px 24px;
    gap: 18px;
  }

  .summary-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px;
  }

  .stat-card {
    padding: 13px 14px;
  }

  .stat-value {
    font-size: 19px;
  }

  .book-stat-row {
    flex-wrap: wrap;
    gap: 6px 10px;
  }

  .bs-total {
    min-width: auto;
  }

  .daily-head,
  .daily-row {
    grid-template-columns: 1.15fr 0.95fr 0.9fr 1fr;
    padding: 8px 10px;
    font-size: 11.5px;
  }
}
</style>
