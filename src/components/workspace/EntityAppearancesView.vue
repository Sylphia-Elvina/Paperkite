<script setup lang="ts">
import { onMounted, ref, watch } from "vue";
import { ArrowLeft, ArrowUpRight, RefreshCw } from "@lucide/vue";
import { api } from "@/api/tauri";
import { formatErrorMessage } from "@/utils/error";
import { useWorkspaceStore } from "@/stores/workspace";
import type { EntityAppearance } from "@/types/models";

const props = withDefaults(
  defineProps<{
    entityId: string;
    entityName: string;
    showHeader?: boolean;
  }>(),
  {
    showHeader: true,
  },
);

const emit = defineEmits<{
  (e: "back"): void;
  (e: "open-chapter", chapterId: string): void;
}>();

const ws = useWorkspaceStore();

const loading = ref(false);
const appearances = ref<EntityAppearance[]>([]);
const errorText = ref<string | null>(null);
let querySeq = 0;

async function runQuery() {
  if (!ws.currentBook || !props.entityId || props.entityId === "new") {
    querySeq += 1;
    appearances.value = [];
    loading.value = false;
    return;
  }
  const seq = ++querySeq;
  const bookId = ws.currentBook.id;
  const entityId = props.entityId;
  loading.value = true;
  errorText.value = null;
  try {
    const flushed = await ws.flushPendingSaves();
    if (seq !== querySeq || ws.currentBook?.id !== bookId) return;
    if (!flushed) {
      errorText.value = "当前修改尚未保存成功，请先保存后再刷新出场章节";
      return;
    }
    const res = await api.findEntityAppearances(bookId, entityId);
    if (seq !== querySeq || ws.currentBook?.id !== bookId) return;
    appearances.value = res;
  } catch (err) {
    if (seq === querySeq) {
      errorText.value = formatErrorMessage(err);
      appearances.value = [];
    }
  } finally {
    if (seq === querySeq) {
      loading.value = false;
    }
  }
}

watch(
  () => [ws.currentBook?.id, props.entityId] as const,
  () => {
    void runQuery();
  },
);

onMounted(() => {
  void runQuery();
});
</script>

<template>
  <div class="appearances-page">
    <div v-if="showHeader" class="ap-head">
      <button class="ap-back-btn" @click="emit('back')">
        <ArrowLeft :size="16" />
        <span>返回「{{ entityName }}」</span>
      </button>
      <button class="ap-refresh-btn" :disabled="loading" title="重新扫描" @click="runQuery">
        <RefreshCw :size="14" :class="{ spin: loading }" />
        <span>刷新</span>
      </button>
    </div>

    <div class="ap-scroll">
      <div class="ap-inner">
        <div class="ap-summary-bar">
          <strong>{{ entityName }}</strong>
          <span class="ap-count">
            {{ loading ? "正在扫描全书章节…" : `共在 ${appearances.length} 个章节中出场` }}
          </span>
          <button
            v-if="!showHeader"
            class="ap-refresh-btn"
            :disabled="loading"
            title="重新扫描"
            @click="runQuery"
          >
            <RefreshCw :size="13" :class="{ spin: loading }" />
          </button>
        </div>

        <div v-if="errorText" class="ap-empty error">{{ errorText }}</div>
        <div v-else-if="loading" class="ap-empty">正在扫描正文与别名命中，请稍候…</div>
        <div v-else-if="appearances.length === 0" class="ap-empty">
          该设定暂未在本书正文中提及。
        </div>

        <div v-else class="ap-list">
          <button
            v-for="ap in appearances"
            :key="ap.chapterId"
            class="ap-row"
            @click="emit('open-chapter', ap.chapterId)"
          >
            <div class="ap-row-top">
              <strong>{{ ap.chapterTitle }}</strong>
              <span class="ap-cnt">提及 {{ ap.count }} 次</span>
              <ArrowUpRight :size="14" class="ap-arrow" />
            </div>
            <div v-if="ap.firstExcerpt" class="ap-excerpt">{{ ap.firstExcerpt }}</div>
          </button>
        </div>
      </div>
    </div>
  </div>
</template>

<style scoped>
.appearances-page {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  background: var(--bg-canvas);
}

.ap-head {
  height: 46px;
  padding: 0 20px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 10px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.ap-back-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 5px 8px;
  margin-left: -8px;
  border-radius: var(--radius-sm);
  font-size: 13.5px;
  font-weight: 600;
  color: var(--text-primary);
}

@media (hover: hover) and (pointer: fine) {
  .ap-back-btn:hover {
    background: var(--bg-hover);
  }
}

.ap-refresh-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 5px 10px;
  border-radius: var(--radius-sm);
  font-size: 12px;
  color: var(--text-secondary);
}

@media (hover: hover) and (pointer: fine) {
  .ap-refresh-btn:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.ap-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 20px 28px 48px;
}

.ap-inner {
  max-width: 740px;
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.ap-summary-bar {
  display: flex;
  align-items: center;
  gap: 10px;
  padding-bottom: 10px;
  border-bottom: 1px solid var(--border-subtle);
  font-size: 14px;
  color: var(--text-primary);
}

.ap-count {
  margin-left: auto;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.ap-empty {
  padding: 36px 12px;
  text-align: center;
  font-size: 13px;
  color: var(--text-muted);
}

.ap-empty.error {
  color: var(--status-danger);
}

.ap-list {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.ap-row {
  text-align: left;
  padding: 12px 14px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-subtle);
  background: var(--bg-elevated);
  transition: border-color var(--transition-fast), background var(--transition-fast);
}

@media (hover: hover) and (pointer: fine) {
  .ap-row:hover {
    border-color: var(--accent);
    background: var(--bg-hover);
  }
}

.ap-row-top {
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 13.5px;
  color: var(--text-primary);
}

.ap-cnt {
  margin-left: auto;
  font-size: 12px;
  color: var(--accent);
  font-weight: 500;
}

.ap-arrow {
  color: var(--text-muted);
  flex-shrink: 0;
}

.ap-excerpt {
  margin-top: 6px;
  font-size: 12.5px;
  color: var(--text-secondary);
  line-height: 1.55;
}

.spin {
  animation: pk-spin 1s linear infinite;
}

@media (max-width: 767px) {
  .ap-head {
    padding: 0 12px;
  }

  .ap-scroll {
    padding: 14px 14px 32px;
  }
}
</style>
