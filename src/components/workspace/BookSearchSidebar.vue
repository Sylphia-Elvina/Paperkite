<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
  ArrowLeftRight,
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
import { api } from "@/api/tauri";
import AppStateNotice from "@/components/common/AppStateNotice.vue";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useOperationLockStore } from "@/stores/operationLock";
import { useSyncStore } from "@/stores/sync";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { OutlineScope, SearchMatch, SearchScope } from "@/types/models";
import { registerTopPopover } from "@/utils/dialogStack";
import { resolveOutlineTarget as resolveOutlineTargetUtil } from "@/utils/outlineScope";

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const launcher = useModalLauncherStore();
const operationLock = useOperationLockStore();
const sync = useSyncStore();
let searchSeq = 0;

const query = ref("");
const replacement = ref("");
const activeScope = ref<SearchScope>("all");
const replaceMode = ref(false);
const caseSensitive = ref(false);
const showFilterPopover = ref(false);
const filterWrapRef = ref<HTMLElement | null>(null);
let unregisterFilterPopover: (() => void) | null = null;

const searching = ref(false);
const replacing = ref(false);
const searched = ref(false);
const lastSearchedQuery = ref("");
const lastCaseSensitive = ref(caseSensitive.value);
const allMatches = ref<SearchMatch[]>([]);
const collapsedKeys = ref<Set<string>>(new Set());
const selectedTargetIds = ref<Set<string>>(new Set());

const SCOPE_TABS: Array<{ key: SearchScope; label: string }> = [
  { key: "all", label: "全部" },
  { key: "chapters", label: "正文" },
  { key: "outlines", label: "大纲" },
  { key: "entities", label: "设定" },
  { key: "notes", label: "笔记" },
];

function docKey(m: SearchMatch): string {
  return `${m.scope}:${m.targetId}`;
}

function matchesForScope(scope: SearchScope): SearchMatch[] {
  if (scope === "all") return allMatches.value;
  return allMatches.value.filter((m) => m.scope === scope);
}

const filteredMatches = computed(() => matchesForScope(activeScope.value));

function occurrenceCountForScope(scope: SearchScope): number {
  return matchesForScope(scope).reduce((sum, m) => sum + m.matchCount, 0);
}

const totalOccurrenceCount = computed(() =>
  filteredMatches.value.reduce((sum, m) => sum + m.matchCount, 0),
);

function scopeCheckState(scope: SearchScope): "all" | "some" | "none" {
  const list = matchesForScope(scope);
  if (list.length === 0) return "none";
  let checked = 0;
  for (const m of list) {
    if (selectedTargetIds.value.has(m.targetId)) checked += 1;
  }
  if (checked === 0) return "none";
  if (checked === list.length) return "all";
  return "some";
}

function toggleScopeSelection(scope: SearchScope) {
  const list = matchesForScope(scope);
  if (list.length === 0) return;
  const state = scopeCheckState(scope);
  const next = new Set(selectedTargetIds.value);
  if (state === "all") {
    for (const m of list) next.delete(m.targetId);
  } else {
    for (const m of list) next.add(m.targetId);
  }
  selectedTargetIds.value = next;
}

function toggleDocSelection(targetId: string) {
  const next = new Set(selectedTargetIds.value);
  if (next.has(targetId)) {
    next.delete(targetId);
  } else {
    next.add(targetId);
  }
  selectedTargetIds.value = next;
}

const activeScopeCheckState = computed(() => scopeCheckState(activeScope.value));

const selectedVisibleTargets = computed(() =>
  filteredMatches.value
    .filter((m) => selectedTargetIds.value.has(m.targetId))
    .map((m) => m.targetId),
);

const totalSelectedTargets = computed(() =>
  allMatches.value
    .filter((m) => selectedTargetIds.value.has(m.targetId))
    .map((m) => m.targetId),
);

function toggleCollapse(m: SearchMatch) {
  const key = docKey(m);
  const next = new Set(collapsedKeys.value);
  if (next.has(key)) {
    next.delete(key);
  } else {
    next.add(key);
  }
  collapsedKeys.value = next;
}

function collapseAll() {
  collapsedKeys.value = new Set(filteredMatches.value.map((m) => docKey(m)));
}

function expandAll() {
  collapsedKeys.value = new Set();
}

function clearSearch(options?: { force?: boolean }) {
  if (replacing.value && !options?.force) return;
  searchSeq += 1;
  searching.value = false;
  query.value = "";
  lastSearchedQuery.value = "";
  lastCaseSensitive.value = caseSensitive.value;
  allMatches.value = [];
  searched.value = false;
  collapsedKeys.value = new Set();
  selectedTargetIds.value = new Set();
}

function handleSearchKeydown(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229 || replacing.value) return;
  void runSearch();
}

function handleReplaceKeydown(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229) return;
  void runReplaceSelected();
}

function toggleReplaceMode() {
  replaceMode.value = !replaceMode.value;
  if (replaceMode.value && allMatches.value.length > 0 && selectedTargetIds.value.size === 0) {
    selectedTargetIds.value = new Set(allMatches.value.map((m) => m.targetId));
  }
}

async function runSearch(options?: { allowDuringReplace?: boolean }): Promise<boolean> {
  if (replacing.value && !options?.allowDuringReplace) return false;
  if (!ws.currentBook || !query.value.trim()) {
    searchSeq += 1;
    searching.value = false;
    allMatches.value = [];
    searched.value = false;
    lastSearchedQuery.value = "";
    lastCaseSensitive.value = caseSensitive.value;
    selectedTargetIds.value = new Set();
    return false;
  }
  const seq = ++searchSeq;
  const bookId = ws.currentBook.id;
  const q = query.value;
  const cs = caseSensitive.value;
  searching.value = true;
  try {
    const flushed = await ws.flushPendingSaves();
    if (seq !== searchSeq || ws.currentBook?.id !== bookId) return false;
    if (!flushed) {
      ws.setError("当前修改尚未保存成功，请先保存后再搜索");
      return false;
    }
    const res = await api.searchBook({
      bookId,
      query: q,
      scope: "all",
      caseSensitive: cs,
    });
    if (seq !== searchSeq || ws.currentBook?.id !== bookId) return false;
    allMatches.value = res;
    lastSearchedQuery.value = q;
    lastCaseSensitive.value = cs;
    searched.value = true;
    collapsedKeys.value = new Set();
    selectedTargetIds.value = new Set(res.map((m) => m.targetId));
    return true;
  } catch (err) {
    if (seq === searchSeq) {
      ws.setError(err);
    }
    return false;
  } finally {
    if (seq === searchSeq) {
      searching.value = false;
    }
  }
}

async function runReplaceSelected() {
  if (!ws.currentBook || !query.value.trim() || replacing.value || searching.value) return;
  const bookId = ws.currentBook.id;

  // Ensure search results reflect current query and case sensitivity before selective replacement
  const needsRefresh =
    !searched.value ||
    lastSearchedQuery.value !== query.value ||
    lastCaseSensitive.value !== caseSensitive.value;
  if (needsRefresh) {
    const okSearch = await runSearch();
    if (!okSearch || !ws.currentBook || ws.currentBook.id !== bookId) return;
    if (allMatches.value.length === 0) return;
    ws.showToast("已按新条件刷新结果，请核对后再次点击替换");
    return;
  }

  const targetIds =
    activeScope.value === "all" ? totalSelectedTargets.value : selectedVisibleTargets.value;

  if (targetIds.length === 0) {
    ws.showToast("请先勾选要替换的文档");
    return;
  }

  const q = query.value;
  const repl = replacement.value;
  const cs = lastCaseSensitive.value;
  const ids = [...targetIds];

  const targetSet = new Set(ids);
  const selectedOccurrences = allMatches.value
    .filter((m) => targetSet.has(m.targetId))
    .reduce((sum, m) => sum + m.matchCount, 0);

  const ok = await dialog.confirm({
    title: "确认批量替换",
    message: `确定将已勾选的 ${ids.length} 份文档（共 ${selectedOccurrences} 处）中的「${q}」替换为「${repl}」吗？\n替换前会自动创建历史快照留档。`,
    confirmText: "确认替换",
    danger: false,
  });
  if (!ok || ws.currentBook?.id !== bookId) return;
  if (sync.syncing) {
    ws.showToast("正在同步云端数据，请等待完成后再批量替换");
    return;
  }

  replacing.value = true;
  showFilterPopover.value = false;
  sync.pauseAutoSync();
  try {
    await operationLock.runLocked(
      {
        title: "正在批量替换…",
        detail: "替换期间暂禁编辑与切换，完成后将自动刷新文档。",
        delayMs: 180,
      },
      async () => {
        if (sync.syncing) {
          throw new Error("正在同步云端数据，请等待完成后再批量替换");
        }
        const flushed = await ws.flushPendingSaves();
        if (!flushed) {
          throw new Error("当前文档保存失败，已中止批量替换以防覆盖最新修改");
        }
        let replaceInvoked = false;
        let rep: { filesUpdated: number; totalReplacements: number } | null = null;
        try {
          replaceInvoked = true;
          rep = await api.replaceInBook({
            bookId,
            query: q,
            replacement: repl,
            scope: "all",
            caseSensitive: cs,
            targetIds: ids,
          });
        } finally {
          if (replaceInvoked) {
            if (ws.currentBook?.id === bookId) {
              try {
                await ws.refreshCurrentBookTree();
              } catch {
                // Preserve original replace error and continue syncing remaining assets
              }
              if (ws.currentBook?.id === bookId && ws.currentChapterId) {
                try {
                  await ws.selectChapter(ws.currentChapterId);
                } catch {
                  // Continue syncing entities/notes/outlines even if chapter reload fails
                }
              }
              if (ws.currentBook?.id === bookId) {
                try {
                  await ws.refreshEntities();
                } catch {
                  // Continue syncing notes and notifications
                }
              }
              if (ws.currentBook?.id === bookId) {
                try {
                  await ws.refreshBookNotes();
                } catch {
                  // Continue updating tab titles and notifications
                }
              }
              if (ws.currentBook?.id === bookId) {
                for (const bo of ws.currentBook.bookOutlines ?? []) {
                  ws.updateTabTitle(`outline:book:${bo.id}`, `总纲 · ${bo.title}`);
                }
                for (const ch of ws.currentBook.chapters) {
                  ws.updateTabTitle(`chapter:${ch.id}`, ch.title);
                  ws.updateTabTitle(`outline:chap:${ch.id}`, `章纲 · ${ch.title}`);
                }
                for (const ent of ws.entities) {
                  ws.updateTabTitle(`entity:${ent.id}`, ent.name);
                }
                for (const note of ws.bookNotes) {
                  ws.updateTabTitle(`note:${note.id}`, note.title || "无标题笔记");
                }
                launcher.notifyAllChaptersUpdated();
                launcher.notifyAllOutlinesUpdated();
                launcher.notifyAllNotesUpdated();
                launcher.notifyEntityRestored("*");
              }
            }
            ws.notifyMutation();
          }
        }
        if (rep) {
          ws.showToast(`已更新 ${rep.filesUpdated} 份文档，共替换 ${rep.totalReplacements} 处`);
          await runSearch({ allowDuringReplace: true });
        }
      },
    );
  } catch (err) {
    ws.setError(err);
  } finally {
    sync.resumeAutoSync();
    replacing.value = false;
  }
}

function resolveOutlineTarget(targetId: string) {
  return resolveOutlineTargetUtil(targetId, ws.currentBook);
}

async function openMatch(m: SearchMatch) {
  if (!ws.currentBook) return;
  try {
    if (ui.isMobileViewport) {
      const inDrawer = ui.mobileLeftDrawerOpen;
      const openDetail = (
        detail:
          | { kind: "entity"; id: string }
          | { kind: "note"; id: string }
          | { kind: "outline"; scope: OutlineScope; scopeKey: string; title: string },
      ) => {
        if (inDrawer) {
          ui.openMobileLeftDetail(detail);
        } else {
          ui.openMobileDetailPage(detail);
        }
      };

      if (m.scope === "chapters") {
        if (inDrawer) {
          ui.openMobileLeftDetail({ kind: "chapter", chapterId: m.targetId });
        } else {
          await ws.openMobileChapter(m.targetId);
        }
      } else if (m.scope === "entities") {
        openDetail({ kind: "entity", id: m.targetId });
      } else if (m.scope === "notes") {
        openDetail({ kind: "note", id: m.targetId });
      } else if (m.scope === "outlines") {
        const resolved = resolveOutlineTarget(m.targetId);
        if (resolved) {
          openDetail({ kind: "outline", ...resolved });
        }
      }
      return;
    }

    if (m.scope === "chapters") {
      await ws.openChapterTab(m.targetId);
    } else if (m.scope === "entities") {
      await ws.openEntityTab(m.targetId);
    } else if (m.scope === "notes") {
      await ws.openNoteTab(m.targetId);
    } else if (m.scope === "outlines") {
      const resolved = resolveOutlineTarget(m.targetId);
      if (resolved) {
        await ws.openOutlineTab(resolved.scope, resolved.title);
      }
    }
  } catch (err) {
    ws.setError(err);
  }
}

function handleOutsideClick(event: PointerEvent) {
  if (!showFilterPopover.value) return;
  const target = event.target as Node | null;
  if (filterWrapRef.value && target && !filterWrapRef.value.contains(target)) {
    showFilterPopover.value = false;
  }
}

watch(
  () => ws.currentBook?.id,
  () => {
    clearSearch({ force: true });
  },
);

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

onMounted(() => {
  document.addEventListener("pointerdown", handleOutsideClick);
});

onBeforeUnmount(() => {
  searchSeq += 1;
  unregisterFilterPopover?.();
  unregisterFilterPopover = null;
  document.removeEventListener("pointerdown", handleOutsideClick);
});
</script>

<template>
  <div class="side-panel">
    <div class="panel-head">
      <span class="panel-title">全书查找</span>
      <div ref="filterWrapRef" class="pk-search-filter-wrap">
        <button
          type="button"
          class="pk-search-filter-btn"
          :class="{ active: showFilterPopover || caseSensitive }"
          title="查找选项"
          aria-label="查找选项"
          :disabled="replacing"
          @click="showFilterPopover = !showFilterPopover"
        >
          <Filter :size="14" />
          <span v-if="caseSensitive" class="pk-search-opt-dot" />
        </button>

        <div v-if="showFilterPopover" class="pk-search-filter-popover">
          <div class="pk-search-pop-title">查找选项</div>
          <label class="pk-search-pop-check">
            <input v-model="caseSensitive" type="checkbox" :disabled="replacing" />
            <span>区分大小写</span>
          </label>
        </div>
      </div>
    </div>

    <div class="pk-search-form">
      <!-- Search Row -->
      <div class="search-row">
        <div class="pk-search-pill book-pill">
          <Search :size="13" class="pk-search-pill-icon" />
          <input
            v-model="query"
            type="text"
            placeholder="输入关键词并回车查找"
            :disabled="replacing"
            @keydown.enter="handleSearchKeydown"
          />
          <button
            v-if="query"
            type="button"
            class="pk-search-clear-btn"
            title="清空输入"
            aria-label="清空输入"
            :disabled="replacing"
            @click="clearSearch()"
          >
            <X :size="12" />
          </button>
        </div>
        <button
          type="button"
          class="mode-btn"
          :class="{ active: replaceMode }"
          :title="replaceMode ? '收起替换栏' : '展开替换栏'"
          :aria-label="replaceMode ? '收起替换栏' : '展开替换栏'"
          @click="toggleReplaceMode"
        >
          <ArrowLeftRight :size="14" />
        </button>
      </div>

      <!-- Replace Row (Toggleable) -->
      <div v-if="replaceMode" class="replace-row">
        <div class="pk-search-pill book-pill replace-pill">
          <input
            v-model="replacement"
            type="text"
            placeholder="替换为…"
            :disabled="replacing"
            @keydown.enter="handleReplaceKeydown"
          />
          <button
            type="button"
            class="inline-replace-btn"
            :disabled="!query.trim() || replacing || searching"
            @click="runReplaceSelected"
          >
            {{ replacing ? "替换中" : "替换" }}
          </button>
        </div>
        <label
          class="all-check-wrap"
          :title="activeScopeCheckState === 'all' ? '取消全选当前范围' : '全选当前范围'"
        >
          <input
            type="checkbox"
            :aria-label="activeScopeCheckState === 'all' ? '取消全选当前范围' : '全选当前范围'"
            :checked="activeScopeCheckState === 'all'"
            :indeterminate.prop="activeScopeCheckState === 'some'"
            :disabled="filteredMatches.length === 0"
            @change="toggleScopeSelection(activeScope)"
          />
        </label>
      </div>

      <!-- Wrapping Scope Filter Tabs (vertical expansion, no horizontal scrolling) -->
      <div
        class="pk-scope-tabs"
        :role="replaceMode ? 'group' : 'tablist'"
        aria-label="查找范围"
      >
        <template v-for="tab in SCOPE_TABS" :key="tab.key">
          <div
            v-if="replaceMode && searched && matchesForScope(tab.key).length > 0"
            class="pk-scope-chip pk-scope-chip-wrap"
            :class="{ active: activeScope === tab.key }"
          >
            <input
              type="checkbox"
              class="scope-cb"
              :aria-label="`${scopeCheckState(tab.key) === 'all' ? '取消全选' : '全选'}${tab.label}结果`"
              :checked="scopeCheckState(tab.key) === 'all'"
              :indeterminate.prop="scopeCheckState(tab.key) === 'some'"
              @change="toggleScopeSelection(tab.key)"
            />
            <button
              type="button"
              class="pk-scope-tab-btn"
              :aria-pressed="activeScope === tab.key"
              @click="activeScope = tab.key"
            >
              <span>{{ tab.label }}</span>
              <span class="pk-scope-cnt">{{ occurrenceCountForScope(tab.key) }}</span>
            </button>
          </div>
          <button
            v-else
            type="button"
            :role="replaceMode ? undefined : 'tab'"
            class="pk-scope-chip"
            :class="{ active: activeScope === tab.key }"
            :aria-selected="replaceMode ? undefined : activeScope === tab.key"
            :aria-pressed="replaceMode ? activeScope === tab.key : undefined"
            @click="activeScope = tab.key"
          >
            <span>{{ tab.label }}</span>
            <span v-if="searched" class="pk-scope-cnt">{{ occurrenceCountForScope(tab.key) }}</span>
          </button>
        </template>
      </div>
    </div>

    <!-- Collapsible Result List -->
    <div class="result-list">
      <AppStateNotice v-if="searching" variant="loading" message="正在检索全书内容…" compact />
      <AppStateNotice
        v-else-if="!searched"
        variant="empty"
        message="在当前作品内快速检索正文、大纲、设定与笔记，点击右侧 ⇄ 可切换批量替换。"
        compact
      />
      <AppStateNotice
        v-else-if="filteredMatches.length === 0"
        variant="empty"
        :message="`当前分类下未找到与「${lastSearchedQuery}」匹配的结果。`"
        compact
      />

      <div
        v-for="m in filteredMatches"
        :key="docKey(m)"
        class="pk-search-card"
      >
        <div class="pk-search-card-head">
          <button
            type="button"
            class="pk-search-fold-btn"
            :title="collapsedKeys.has(docKey(m)) ? '展开匹配项' : '折叠匹配项'"
            :aria-label="collapsedKeys.has(docKey(m)) ? '展开匹配项' : '折叠匹配项'"
            @click.stop="toggleCollapse(m)"
          >
            <PlusSquare v-if="collapsedKeys.has(docKey(m))" :size="13" />
            <MinusSquare v-else :size="13" />
          </button>

          <input
            v-if="replaceMode"
            type="checkbox"
            class="doc-cb"
            :aria-label="`选择替换 ${m.title}`"
            :checked="selectedTargetIds.has(m.targetId)"
            @click.stop
            @change="toggleDocSelection(m.targetId)"
          />

          <button type="button" class="doc-head-main" @click="openMatch(m)">
            <FileText v-if="m.scope === 'chapters'" :size="13" class="scope-icon" />
            <BookOpen v-else-if="m.scope === 'outlines'" :size="13" class="scope-icon" />
            <Sparkles v-else-if="m.scope === 'entities'" :size="13" class="scope-icon" />
            <StickyNote v-else :size="13" class="scope-icon" />

            <div class="doc-titles">
              <span class="doc-title">{{ m.title }}</span>
              <span v-if="m.subtitle" class="doc-sub">{{ m.subtitle }}</span>
            </div>
            <span class="doc-cnt">{{ m.matchCount }}处</span>
          </button>
        </div>

        <div v-if="!collapsedKeys.has(docKey(m))" class="occ-list">
          <template v-if="m.occurrences && m.occurrences.length > 0">
            <button
              v-for="(occ, idx) in m.occurrences"
              :key="idx"
              type="button"
              class="occ-row"
              @click="openMatch(m)"
            >
              <span v-if="occ.fieldLabel" class="occ-field">{{ occ.fieldLabel }}</span>
              <span class="occ-text">
                <span>{{ occ.before }}</span>
                <mark class="pk-search-hl">{{ occ.matched }}</mark>
                <span>{{ occ.after }}</span>
              </span>
            </button>
          </template>
          <button v-else type="button" class="occ-row" @click="openMatch(m)">
            <span class="occ-text">{{ m.snippet }}</span>
          </button>
        </div>
      </div>
    </div>

    <!-- Bottom Summary & Fold Controls -->
    <div v-if="searched && filteredMatches.length > 0" class="pk-search-foot">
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
        <template v-if="replaceMode">
          已选 {{ selectedVisibleTargets.length }}/{{ filteredMatches.length }} 项 · 共 {{ totalOccurrenceCount }} 处
        </template>
        <template v-else>
          共 {{ totalOccurrenceCount }} 处结果
        </template>
      </span>
    </div>
  </div>
</template>

<style scoped src="../../styles/searchShared.css"></style>
<style scoped>
.side-panel {
  display: flex;
  flex-direction: column;
  width: 100%;
  min-width: 0;
  height: 100%;
  min-height: 0;
}

.panel-head {
  height: 40px;
  padding: 0 10px 0 12px;
  display: flex;
  align-items: center;
  justify-content: space-between;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.panel-title {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.search-row,
.replace-row {
  display: flex;
  align-items: center;
  gap: 6px;
}

.book-pill {
  height: 32px;
  padding: 0 8px;
}

.book-pill input {
  font-size: 12.5px;
}

.replace-pill {
  padding-right: 3px;
}

.mode-btn {
  width: 30px;
  height: 30px;
  border-radius: 50%;
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  border: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
  transition: all var(--transition-fast);
}

.mode-btn.active {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
}

.inline-replace-btn {
  height: 24px;
  padding: 0 10px;
  border-radius: 999px;
  background: var(--accent);
  color: #ffffff;
  font-size: 11.5px;
  font-weight: 500;
  flex-shrink: 0;
}

.inline-replace-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.all-check-wrap {
  width: 30px;
  height: 30px;
  flex-shrink: 0;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  cursor: pointer;
}

.scope-cb,
.doc-cb {
  width: 13px;
  height: 13px;
  margin: 0;
  cursor: pointer;
  accent-color: var(--accent);
  flex-shrink: 0;
}

.pk-scope-chip-wrap {
  cursor: default;
}

.pk-scope-tab-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 0;
  color: inherit;
  font: inherit;
}

.result-list {
  flex: 1;
  overflow-y: auto;
  padding: 8px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.doc-head-main {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 6px;
  text-align: left;
  padding: 1px 0;
}

.scope-icon {
  color: var(--text-muted);
  flex-shrink: 0;
}

.doc-titles {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 1px;
}

.doc-title {
  font-size: 12px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.doc-sub {
  font-size: 10.5px;
  color: var(--text-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.doc-cnt {
  font-size: 11px;
  color: var(--accent);
  font-weight: 500;
  flex-shrink: 0;
}

.occ-list {
  display: flex;
  flex-direction: column;
}

.occ-row {
  text-align: left;
  padding: 6px 10px 6px 26px;
  font-size: 12px;
  line-height: 1.5;
  color: var(--text-secondary);
  border-top: 1px solid var(--border-subtle);
  display: flex;
  flex-direction: column;
  gap: 2px;
  transition: background var(--transition-fast);
}

.occ-row:first-child {
  border-top: none;
}

.occ-row:active {
  background: var(--bg-hover);
}

.occ-field {
  align-self: flex-start;
  font-size: 10px;
  padding: 0 5px;
  border-radius: 3px;
  background: var(--bg-subtle);
  color: var(--text-muted);
}

.occ-text {
  word-break: break-all;
}

@media (hover: hover) and (pointer: fine) {
  .mode-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }

  .inline-replace-btn:hover:not(:disabled) {
    background: var(--accent-hover);
  }

  .doc-head-main:hover .doc-title {
    color: var(--accent);
  }

  .occ-row:hover {
    background: var(--bg-hover);
  }
}
</style>
