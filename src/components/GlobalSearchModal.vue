<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { BookOpen, Search, X } from "@lucide/vue";
import { api, isTauriRuntime } from "@/api/tauri";
import AppModalShell from "@/components/common/AppModalShell.vue";
import { useWorkspaceStore } from "@/stores/workspace";
import type { SearchScope, WorkspaceSearchMatch } from "@/types/models";

const emit = defineEmits<{
  (e: "close"): void;
  (e: "navigate", match: WorkspaceSearchMatch): void;
}>();

const ws = useWorkspaceStore();
const inputRef = ref<HTMLInputElement | null>(null);
const query = ref("");
const scope = ref<SearchScope>("all");
const caseSensitive = ref(false);
const searching = ref(false);
const searched = ref(false);
const matches = ref<WorkspaceSearchMatch[]>([]);
let searchSeq = 0;

const SCOPE_LABELS: Record<SearchScope, string> = {
  all: "全部",
  chapters: "正文",
  outlines: "大纲",
  entities: "设定",
  notes: "笔记",
};

const groupedMatches = computed(() => {
  const groups = new Map<
    string,
    { bookId: string; bookTitle: string; items: WorkspaceSearchMatch[] }
  >();
  for (const m of matches.value) {
    let g = groups.get(m.bookId);
    if (!g) {
      g = { bookId: m.bookId, bookTitle: m.bookTitle, items: [] };
      groups.set(m.bookId, g);
    }
    g.items.push(m);
  }
  return Array.from(groups.values());
});

async function runSearch() {
  const q = query.value.trim();
  if (!q || !isTauriRuntime()) {
    searchSeq += 1;
    matches.value = [];
    searched.value = false;
    return;
  }
  const seq = ++searchSeq;
  searching.value = true;
  try {
    const flushed = await ws.flushPendingSaves();
    if (seq !== searchSeq) return;
    if (!flushed) {
      ws.setError("当前修改尚未保存成功，请先保存后再执行全局搜索");
      return;
    }
    const res = await api.searchWorkspace({
      query: q,
      scope: scope.value,
      caseSensitive: caseSensitive.value,
    });
    if (seq !== searchSeq) return;
    matches.value = res;
    searched.value = true;
  } catch (err) {
    if (seq === searchSeq) {
      ws.setError(err);
    }
  } finally {
    if (seq === searchSeq) {
      searching.value = false;
    }
  }
}

onMounted(() => {
  inputRef.value?.focus();
});
</script>

<template>
  <AppModalShell
    class="modal-mask"
    aria-label="全局检索与替换"
    @close="emit('close')"
  >
    <div class="modal-card">
      <header class="modal-head">
        <div class="search-input-wrap">
          <Search :size="16" class="search-icon" />
          <input
            ref="inputRef"
            v-model="query"
            class="search-input"
            type="text"
            placeholder="跨全书库搜索章节正文、大纲、设定卡或笔记……"
            @keyup.enter="runSearch"
          />
          <button class="search-go-btn" :disabled="searching || !query.trim()" @click="runSearch">
            {{ searching ? "搜索中…" : "搜索" }}
          </button>
        </div>
        <button class="icon-close" title="关闭 (Esc)" @click="emit('close')">
          <X :size="16" />
        </button>
      </header>

      <div class="filter-bar">
        <div class="scope-pills">
          <button
            v-for="(label, key) in SCOPE_LABELS"
            :key="key"
            class="scope-pill"
            :class="{ active: scope === key }"
            @click="
              scope = key as SearchScope;
              if (query.trim()) runSearch();
            "
          >
            {{ label }}
          </button>
        </div>
        <label class="case-toggle">
          <input
            v-model="caseSensitive"
            type="checkbox"
            @change="if (query.trim()) runSearch();"
          />
          <span>区分大小写</span>
        </label>
      </div>

      <div class="results-body">
        <div v-if="!searched" class="empty-tip">
          输入关键词并回车，检索全部书籍的正文、大纲、设定与笔记。
        </div>
        <div v-else-if="matches.length === 0" class="empty-tip">
          未在任何作品中找到与「{{ query }}」匹配的内容。
        </div>
        <div v-else class="group-list">
          <div v-for="group in groupedMatches" :key="group.bookId" class="book-group">
            <div class="group-title">
              <BookOpen :size="13" />
              <span>{{ group.bookTitle }}</span>
              <span class="group-count">{{ group.items.length }} 处文档</span>
            </div>
            <button
              v-for="item in group.items"
              :key="`${item.bookId}-${item.scope}-${item.targetId}`"
              class="result-row"
              @click="emit('navigate', item)"
            >
              <div class="row-top">
                <span class="row-badge">{{ SCOPE_LABELS[item.scope] ?? item.scope }}</span>
                <span class="row-title">{{ item.title }}</span>
                <span class="row-meta">第 {{ item.line }} 行 · {{ item.matchCount }} 处</span>
              </div>
              <div class="row-snippet">{{ item.snippet }}</div>
            </button>
          </div>
        </div>
      </div>
    </div>
  </AppModalShell>
</template>

<style scoped>
.modal-mask {
  position: fixed;
  inset: 0;
  z-index: 90;
  display: flex;
  align-items: flex-start;
  justify-content: center;
  padding: 68px 20px 24px;
  background: rgba(15, 23, 42, 0.36);
  backdrop-filter: blur(2px);
}

.modal-card {
  width: min(680px, 100%);
  max-height: calc(100vh - 110px);
  display: flex;
  flex-direction: column;
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  overflow: hidden;
}

.modal-head {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 12px 14px;
  border-bottom: 1px solid var(--border-subtle);
}

.search-input-wrap {
  flex: 1;
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 6px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
}

.search-icon {
  color: var(--text-muted);
  flex-shrink: 0;
}

.search-input {
  flex: 1;
  min-width: 0;
  border: none;
  background: transparent;
  font-size: 14px;
  color: var(--text-primary);
}

.search-input:focus {
  outline: none;
}

.search-go-btn {
  padding: 4px 12px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #fff;
  font-size: 12.5px;
  font-weight: 500;
}

.search-go-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.icon-close {
  width: 30px;
  height: 30px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.icon-close:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.filter-bar {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  justify-content: space-between;
  gap: 8px 10px;
  padding: 8px 14px;
  border-bottom: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
}

.scope-pills {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 4px;
}

.scope-pill {
  padding: 3px 10px;
  border-radius: 999px;
  font-size: 12px;
  color: var(--text-secondary);
}

.scope-pill:hover {
  background: var(--bg-hover);
}

.scope-pill.active {
  background: var(--accent-soft);
  color: var(--accent);
  font-weight: 600;
}

.case-toggle {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  font-size: 12px;
  color: var(--text-secondary);
  cursor: pointer;
}

.results-body {
  flex: 1;
  overflow-y: auto;
  padding: 12px 14px;
}

.empty-tip {
  padding: 36px 12px;
  text-align: center;
  color: var(--text-muted);
  font-size: 13px;
}

.group-list {
  display: flex;
  flex-direction: column;
  gap: 14px;
}

.book-group {
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.group-title {
  display: flex;
  align-items: center;
  gap: 6px;
  font-size: 12px;
  font-weight: 600;
  color: var(--text-secondary);
  padding: 0 4px;
}

.group-count {
  margin-left: auto;
  font-weight: 400;
  color: var(--text-muted);
}

.result-row {
  text-align: left;
  padding: 9px 11px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
  transition: border-color var(--transition-fast), background var(--transition-fast);
}

.result-row:hover {
  border-color: var(--accent);
  background: var(--bg-hover);
}

.row-top {
  display: flex;
  align-items: center;
  gap: 8px;
  margin-bottom: 4px;
}

.row-badge {
  font-size: 11px;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--accent-soft);
  color: var(--accent);
  flex-shrink: 0;
}

.row-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-meta {
  margin-left: auto;
  font-size: 11.5px;
  color: var(--text-muted);
  flex-shrink: 0;
}

.row-snippet {
  font-size: 12.5px;
  color: var(--text-secondary);
  line-height: 1.5;
  overflow: hidden;
  text-overflow: ellipsis;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
}

@media (max-width: 767px) {
  .modal-mask {
    padding: 0;
    align-items: stretch;
  }

  .modal-card {
    width: 100%;
    height: 100%;
    max-height: 100%;
    border-radius: 0;
    border: none;
  }

  .filter-bar {
    flex-wrap: wrap;
    gap: 8px;
  }
}
</style>
