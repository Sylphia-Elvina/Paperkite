<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  BookOpen,
  ChevronsDownUp,
  ChevronsUpDown,
  FileText,
  Filter,
  MinusSquare,
  PlusSquare,
  Search,
  Sparkles,
  StickyNote,
  X,
} from "@lucide/vue";
import { api, isTauriRuntime } from "@/api/tauri";
import AppStateNotice from "@/components/common/AppStateNotice.vue";
import AppWorkflowShell from "@/components/common/AppWorkflowShell.vue";
import { useGlobalSearch } from "@/composables/useGlobalSearch";
import { useWorkspaceStore } from "@/stores/workspace";
import type { SearchScope, WorkspaceSearchMatch } from "@/types/models";
import { splitHighlightSegments } from "@/utils/searchHighlight";
import { registerTopPopover } from "@/utils/dialogStack";

const emit = defineEmits<{
  (e: "close"): void;
  (e: "navigate", match: WorkspaceSearchMatch): void;
}>();

const ws = useWorkspaceStore();
const inputRef = ref<HTMLInputElement | null>(null);
const filterWrapRef = ref<HTMLElement | null>(null);
const showFilterPopover = ref(false);
const navigatingAway = ref(false);
let unregisterFilterPopover: (() => void) | null = null;

const {
  query,
  activeScope,
  caseSensitive,
  searching,
  searched,
  lastSearchedQuery,
  lastCaseSensitive,
  filteredMatches,
  groupedMatches,
  collapsedBookIds,
  totalOccurrenceCount,
  occurrenceCountForScope,
  toggleBookCollapse,
  collapseAll,
  expandAll,
  clearSearch: clearSearchState,
  cancelPending,
  runSearch,
} = useGlobalSearch({
  isRuntimeReady: () => isTauriRuntime(),
  flushPendingSaves: () => ws.flushPendingSaves(),
  searchWorkspace: (params) => api.searchWorkspace(params),
  onError: (err) => ws.setError(err),
});

const SCOPE_TABS: Array<{ key: SearchScope; label: string }> = [
  { key: "all", label: "全部" },
  { key: "chapters", label: "正文" },
  { key: "outlines", label: "大纲" },
  { key: "entities", label: "设定" },
  { key: "notes", label: "笔记" },
];

const SCOPE_LABELS: Record<SearchScope, string> = {
  all: "全部",
  chapters: "正文",
  outlines: "大纲",
  entities: "设定",
  notes: "笔记",
};

function clearSearch() {
  clearSearchState();
  inputRef.value?.focus();
}

function handleSearchKeydown(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229) return;
  void runSearch();
}

watch(caseSensitive, () => {
  if (searched.value && query.value.trim()) {
    void runSearch();
  }
});

watch(showFilterPopover, (open) => {
  if (open) {
    if (!unregisterFilterPopover) {
      unregisterFilterPopover = registerTopPopover(() => {
        showFilterPopover.value = false;
      });
    }
  } else if (unregisterFilterPopover) {
    unregisterFilterPopover();
    unregisterFilterPopover = null;
  }
});

function handleNavigate(item: WorkspaceSearchMatch) {
  navigatingAway.value = true;
  showFilterPopover.value = false;
  emit("navigate", item);
}

function handleOutsideClick(event: PointerEvent) {
  if (!showFilterPopover.value) return;
  const target = event.target as Node | null;
  if (filterWrapRef.value && target && !filterWrapRef.value.contains(target)) {
    showFilterPopover.value = false;
  }
}

onMounted(() => {
  document.addEventListener("pointerdown", handleOutsideClick);
  inputRef.value?.focus();
});

onBeforeUnmount(() => {
  cancelPending();
  unregisterFilterPopover?.();
  unregisterFilterPopover = null;
  document.removeEventListener("pointerdown", handleOutsideClick);
});
</script>

<template>
  <AppWorkflowShell
    title="全库查找"
    aria-label="全库查找"
    size="md"
    height="tall"
    :auto-focus="false"
    :skip-focus-restore="navigatingAway"
    @close="emit('close')"
  >
    <template #icon>
      <Search :size="16" />
    </template>

    <template #header-actions>
      <div ref="filterWrapRef" class="pk-search-filter-wrap">
        <button
          type="button"
          class="pk-search-filter-btn"
          :class="{ active: showFilterPopover || caseSensitive }"
          title="查找选项"
          aria-label="查找选项"
          @click="showFilterPopover = !showFilterPopover"
        >
          <Filter :size="15" />
          <span v-if="caseSensitive" class="pk-search-opt-dot" />
        </button>

        <div v-if="showFilterPopover" class="pk-search-filter-popover">
          <div class="pk-search-pop-title">查找选项</div>
          <label class="pk-search-pop-check">
            <input v-model="caseSensitive" type="checkbox" />
            <span>区分大小写</span>
          </label>
        </div>
      </div>
    </template>

    <div class="pk-search-form global-search-form">
      <div class="search-row">
        <div class="pk-search-pill">
          <Search :size="14" class="pk-search-pill-icon" />
          <input
            ref="inputRef"
            v-model="query"
            data-autofocus
            type="text"
            placeholder="输入关键词并回车，检索全书库内容"
            @keydown.enter="handleSearchKeydown"
          />
          <button
            v-if="query"
            type="button"
            class="pk-search-clear-btn"
            title="清空输入"
            aria-label="清空输入"
            @click="clearSearch"
          >
            <X :size="12" />
          </button>
        </div>
        <button
          type="button"
          class="search-go-btn"
          :disabled="searching || !query.trim()"
          @click="runSearch"
        >
          {{ searching ? "查找中…" : "查找" }}
        </button>
      </div>

      <div class="pk-scope-tabs" role="tablist" aria-label="查找范围">
        <button
          v-for="tab in SCOPE_TABS"
          :key="tab.key"
          type="button"
          role="tab"
          class="pk-scope-chip"
          :class="{ active: activeScope === tab.key }"
          :aria-selected="activeScope === tab.key"
          @click="activeScope = tab.key"
        >
          <span>{{ tab.label }}</span>
          <span v-if="searched" class="pk-scope-cnt">{{ occurrenceCountForScope(tab.key) }}</span>
        </button>
      </div>
    </div>

    <div class="results-body">
      <AppStateNotice
        v-if="searching"
        variant="loading"
        message="正在检索全库内容…"
      />
      <AppStateNotice
        v-else-if="!searched"
        variant="empty"
        message="输入关键词并回车，跨全部作品检索正文、大纲、设定与笔记。"
      />
      <AppStateNotice
        v-else-if="filteredMatches.length === 0"
        variant="empty"
        :message="`当前分类下未找到与「${lastSearchedQuery}」匹配的内容。`"
      />

      <div v-else class="group-list">
        <div v-for="group in groupedMatches" :key="group.bookId" class="pk-search-card">
          <div class="pk-search-card-head">
            <button
              type="button"
              class="pk-search-fold-btn"
              :title="collapsedBookIds.has(group.bookId) ? '展开本书结果' : '折叠本书结果'"
              :aria-label="collapsedBookIds.has(group.bookId) ? '展开本书结果' : '收起本书结果'"
              @click="toggleBookCollapse(group.bookId)"
            >
              <PlusSquare v-if="collapsedBookIds.has(group.bookId)" :size="13" />
              <MinusSquare v-else :size="13" />
            </button>

            <button
              type="button"
              class="book-head-main"
              @click="toggleBookCollapse(group.bookId)"
            >
              <BookOpen :size="13" class="book-icon" />
              <span class="book-title">{{ group.bookTitle }}</span>
              <span class="book-count">{{ group.items.length }} 项 · {{ group.totalMatches }} 处</span>
            </button>
          </div>

          <div v-if="!collapsedBookIds.has(group.bookId)" class="doc-list">
            <button
              v-for="item in group.items"
              :key="`${item.bookId}-${item.scope}-${item.targetId}`"
              type="button"
              class="result-row"
              @click="handleNavigate(item)"
            >
              <div class="row-top">
                <FileText v-if="item.scope === 'chapters'" :size="13" class="scope-icon" />
                <BookOpen v-else-if="item.scope === 'outlines'" :size="13" class="scope-icon" />
                <Sparkles v-else-if="item.scope === 'entities'" :size="13" class="scope-icon" />
                <StickyNote v-else :size="13" class="scope-icon" />

                <span class="row-badge">{{ SCOPE_LABELS[item.scope] ?? item.scope }}</span>
                <span class="row-title">{{ item.title }}</span>
                <span class="row-meta">第 {{ item.line }} 行 · {{ item.matchCount }} 处</span>
              </div>
              <div class="row-snippet">
                <template
                  v-for="(seg, idx) in splitHighlightSegments(
                    item.snippet,
                    lastSearchedQuery,
                    lastCaseSensitive,
                  )"
                  :key="idx"
                >
                  <mark v-if="seg.highlight" class="pk-search-hl">{{ seg.text }}</mark>
                  <span v-else>{{ seg.text }}</span>
                </template>
              </div>
            </button>
          </div>
        </div>
      </div>
    </div>

    <template #footer>
      <div v-if="searched && filteredMatches.length > 0" class="global-search-foot">
        <div class="pk-search-foot-actions">
          <button
            type="button"
            class="pk-search-foot-btn"
            title="全部收起"
            aria-label="全部收起"
            @click="collapseAll"
          >
            <ChevronsDownUp :size="14" />
          </button>
          <button
            type="button"
            class="pk-search-foot-btn"
            title="全部展开"
            aria-label="全部展开"
            @click="expandAll"
          >
            <ChevronsUpDown :size="14" />
          </button>
        </div>
        <span class="pk-search-foot-summary">
          共 {{ groupedMatches.length }} 部作品 · {{ totalOccurrenceCount }} 处结果
        </span>
      </div>
    </template>
  </AppWorkflowShell>
</template>

<style scoped src="../styles/searchShared.css"></style>
<style scoped>
.global-search-form {
  padding: 10px 14px 9px;
  background: var(--bg-sidebar);
}

.search-row {
  display: flex;
  align-items: center;
  gap: 8px;
}

.search-go-btn {
  height: 34px;
  padding: 0 14px;
  border-radius: 999px;
  background: var(--accent);
  color: #ffffff;
  font-size: 12.5px;
  font-weight: 500;
  flex-shrink: 0;
  white-space: nowrap;
}

.search-go-btn:active:not(:disabled) {
  background: var(--accent-hover);
}

.search-go-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.results-body {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 10px 14px 18px;
}

.group-list {
  display: flex;
  flex-direction: column;
  gap: 10px;
}

.book-head-main {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  text-align: left;
  padding: 1px 0;
}

.book-icon {
  color: var(--accent);
  flex-shrink: 0;
}

.book-title {
  flex: 1;
  min-width: 0;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.book-count {
  font-size: 11px;
  color: var(--text-muted);
  flex-shrink: 0;
}

.doc-list {
  display: flex;
  flex-direction: column;
}

.result-row {
  text-align: left;
  padding: 9px 11px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
  transition: background var(--transition-fast);
}

.result-row:first-child {
  border-top: none;
}

.result-row:active {
  background: var(--bg-hover);
}

.row-top {
  display: flex;
  align-items: center;
  gap: 6px;
  margin-bottom: 4px;
  min-width: 0;
}

.scope-icon {
  color: var(--text-muted);
  flex-shrink: 0;
}

.row-badge {
  font-size: 10.5px;
  padding: 1px 6px;
  border-radius: 4px;
  background: var(--accent-soft);
  color: var(--accent);
  flex-shrink: 0;
}

.row-title {
  flex: 1;
  min-width: 0;
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-meta {
  font-size: 11px;
  color: var(--text-muted);
  flex-shrink: 0;
}

.row-snippet {
  font-size: 12.5px;
  color: var(--text-secondary);
  line-height: 1.55;
  padding-left: 19px;
  word-break: break-word;
  overflow: hidden;
  text-overflow: ellipsis;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
}

.global-search-foot {
  width: 100%;
  display: flex;
  align-items: center;
  justify-content: space-between;
}

@media (hover: hover) and (pointer: fine) {
  .search-go-btn:hover:not(:disabled) {
    background: var(--accent-hover);
  }

  .book-head-main:hover .book-title {
    color: var(--accent);
  }

  .result-row:hover {
    background: var(--bg-hover);
  }
}

@media (max-width: 767px) {
  .global-search-form {
    padding: 10px 12px 8px;
  }

  .results-body {
    padding: 10px 12px 24px;
  }
}
</style>
