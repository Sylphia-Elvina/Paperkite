<script setup lang="ts">
import { computed, ref } from "vue";
import { formatErrorMessage } from "@/utils/error";
import {
  AlignLeft,
  ArrowLeft,
  ArrowUpDown,
  BookOpen,
  ChevronDown,
  ChevronUp,
  Download,
  Hash,
  ListChecks,
  ListOrdered,
  MoreHorizontal,
  NotebookPen,
  Pencil,
  RefreshCw,
  ScrollText,
  Search,
  Sparkles,
  Trash2,
  Upload,
  Users,
  X,
} from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";
import CatalogSidebar from "@/components/CatalogSidebar.vue";
import EntityListSidebar from "@/components/workspace/EntityListSidebar.vue";
import NoteListSidebar from "@/components/workspace/NoteListSidebar.vue";
import OutlineListSidebar from "@/components/workspace/OutlineListSidebar.vue";
import { useSyncStore } from "@/stores/sync";
import { useUiStore, type MobileBookTab } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import { compressImageFileToDataUrl } from "@/utils/imageCompress";
import { getSyncStatusTooltip } from "@/utils/syncStatusTooltip";

const emit = defineEmits<{
  (e: "open-trash"): void;
  (e: "open-conflict", chapterId: string): void;
  (e: "trigger-sync"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const sync = useSyncStore();

const syncTooltip = computed(() =>
  getSyncStatusTooltip({
    uiState: sync.uiState,
    lastError: sync.lastError,
    isConfigured: sync.isConfigured,
    pendingPullCount: sync.pendingPullCount,
    conflictCount: sync.conflictCount,
  }),
);

const catalogRef = ref<InstanceType<typeof CatalogSidebar> | null>(null);
const entityRef = ref<InstanceType<typeof EntityListSidebar> | null>(null);
const outlineRef = ref<InstanceType<typeof OutlineListSidebar> | null>(null);
const noteRef = ref<InstanceType<typeof NoteListSidebar> | null>(null);
const coverInputRef = ref<HTMLInputElement | null>(null);
const showMoreMenu = ref(false);
const summaryExpanded = ref(false);

// Edit Book Info Dialog
const showEditDialog = ref(false);
const editTitle = ref("");
const editSummary = ref("");
const savingEdit = ref(false);

const navItems: Array<{ id: MobileBookTab; label: string; icon: typeof BookOpen }> = [
  { id: "book", label: "书籍", icon: BookOpen },
  { id: "entities", label: "设定", icon: Users },
  { id: "outlines", label: "大纲", icon: ScrollText },
  { id: "notes", label: "笔记", icon: NotebookPen },
];

const activeTabLabel = computed(
  () => navItems.find((item) => item.id === ui.mobileBookTab)?.label ?? "书籍",
);

const bookCoverUrl = computed(() =>
  ws.currentBook ? ws.bookCoverUrls[ws.currentBook.id] ?? null : null,
);

const summaryText = computed(() => (ws.currentBook?.summary ?? "").trim());
const canToggleSummary = computed(() => summaryText.value.length > 42 || summaryText.value.includes("\n"));

function openEditBookDialog() {
  showMoreMenu.value = false;
  if (!ws.currentBook) return;
  editTitle.value = ws.currentBook.title;
  editSummary.value = ws.currentBook.summary;
  showEditDialog.value = true;
}

async function handleSaveBookEdit() {
  if (!ws.currentBook || savingEdit.value) return;
  const trimmed = editTitle.value.trim();
  if (!trimmed) return;
  savingEdit.value = true;
  try {
    await ws.updateBookMeta({
      bookId: ws.currentBook.id,
      title: trimmed,
      summary: editSummary.value,
    });
    showEditDialog.value = false;
  } catch (err) {
    ws.setError(err);
  } finally {
    savingEdit.value = false;
  }
}

function triggerCoverPick() {
  showMoreMenu.value = false;
  coverInputRef.value?.click();
}

async function handleCoverChange(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = "";
  if (!file || !ws.currentBook) return;
  try {
    const dataUrl = await compressImageFileToDataUrl(file, 480, 640, 0.85);
    await ws.setBookCover(ws.currentBook.id, dataUrl, false);
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

function handleOpenTrash() {
  showMoreMenu.value = false;
  emit("open-trash");
}

function runMenuAction(fn: () => void) {
  showMoreMenu.value = false;
  fn();
}

function handleCloseInternalOverlay(): boolean {
  if (showEditDialog.value) {
    showEditDialog.value = false;
    return true;
  }
  if (showMoreMenu.value) {
    showMoreMenu.value = false;
    return true;
  }
  if (ui.mobileBookTab === "book" && catalogRef.value?.exitActiveMode()) {
    return true;
  }
  if (ui.mobileBookTab === "entities" && entityRef.value?.exitActiveMode()) {
    return true;
  }
  if (ui.mobileBookTab === "outlines" && outlineRef.value?.exitActiveMode()) {
    return true;
  }
  if (ui.mobileBookTab === "notes" && noteRef.value?.exitActiveMode()) {
    return true;
  }
  return false;
}

defineExpose({
  handleCloseInternalOverlay,
});
</script>

<template>
  <div class="mobile-book-hub" @click="showMoreMenu = false">
    <input
      ref="coverInputRef"
      type="file"
      accept="image/png,image/jpeg,image/webp"
      class="hidden-input"
      @change="handleCoverChange"
    />

    <!-- Top Navigation Bar: Back + Current Tab Name + Book Search / Sync / More -->
    <header class="hub-topbar">
      <div class="hub-top-left">
        <button class="icon-btn" title="返回书架" @click="ws.goToLobby()">
          <ArrowLeft :size="20" />
        </button>
        <span class="hub-title">{{ activeTabLabel }}</span>
      </div>

      <div class="hub-top-right">
        <button class="icon-btn" title="书内查找与替换" @click="ui.openMobileBookSearchPage()">
          <Search :size="18" />
        </button>
        <button
          class="icon-btn sync-btn"
          :class="`state-${sync.uiState}`"
          :title="syncTooltip"
          @click="emit('trigger-sync')"
        >
          <RefreshCw :size="17" :class="{ spin: sync.uiState === 'syncing' }" />
          <span
            v-if="sync.uiState === 'conflict' || sync.uiState === 'pending_pull'"
            class="sync-dot"
            :class="{ pending: sync.uiState === 'pending_pull' }"
          />
        </button>
        <div class="more-wrap" @click.stop>
          <button
            class="icon-btn"
            title="书籍更多操作"
            @click="showMoreMenu = !showMoreMenu"
          >
            <MoreHorizontal :size="19" />
          </button>

          <Transition name="pk-pop-up">
            <div v-if="showMoreMenu" class="more-menu">
              <template v-if="ui.mobileBookTab === 'book'">
                <button class="menu-row" @click="runMenuAction(() => catalogRef?.handleBatchFormatChapters())">
                  <AlignLeft :size="14" />
                  <span>一键排版</span>
                </button>
                <div class="menu-divider" />
                <button class="menu-row" @click="runMenuAction(() => catalogRef?.openImportChapters())">
                  <Download :size="14" />
                  <span>导入章节</span>
                </button>
                <button class="menu-row" @click="runMenuAction(() => catalogRef?.openExportAllChapters())">
                  <Upload :size="14" />
                  <span>导出章节</span>
                </button>
                <div class="menu-divider" />
                <button class="menu-row" @click="runMenuAction(() => catalogRef?.enterSelectionMode())">
                  <ListChecks :size="14" />
                  <span>批量选择</span>
                </button>
                <button class="menu-row" @click="runMenuAction(() => catalogRef?.enterSortMode())">
                  <ArrowUpDown :size="14" />
                  <span>调整顺序</span>
                </button>
                <div class="menu-divider" />
                <button class="menu-row" @click="runMenuAction(() => catalogRef?.handleSortByOrdinal())">
                  <ListOrdered :size="14" />
                  <span>按序号归位</span>
                </button>
                <button class="menu-row" @click="runMenuAction(() => catalogRef?.handleOpenRenumberPreview())">
                  <Sparkles :size="14" />
                  <span>一键重编号</span>
                </button>
                <button class="menu-row" @click="runMenuAction(() => catalogRef?.toggleNumberingPopover())">
                  <Hash :size="14" />
                  <span>自动编号设置</span>
                </button>
              </template>

              <template v-else-if="ui.mobileBookTab === 'entities'">
                <button class="menu-row" @click="runMenuAction(() => entityRef?.openImportEntities())">
                  <Download :size="14" />
                  <span>导入设定</span>
                </button>
                <button class="menu-row" @click="runMenuAction(() => entityRef?.openExportAllEntities())">
                  <Upload :size="14" />
                  <span>导出设定</span>
                </button>
                <div class="menu-divider" />
                <button class="menu-row" @click="runMenuAction(() => entityRef?.enterSelectionMode())">
                  <ListChecks :size="14" />
                  <span>批量选择</span>
                </button>
                <button class="menu-row" @click="runMenuAction(() => entityRef?.enterSortMode())">
                  <ArrowUpDown :size="14" />
                  <span>调整顺序</span>
                </button>
              </template>

              <template v-else-if="ui.mobileBookTab === 'outlines'">
                <button class="menu-row" @click="runMenuAction(() => outlineRef?.handleBatchFormatOutlines())">
                  <AlignLeft :size="14" />
                  <span>一键排版</span>
                </button>
                <div class="menu-divider" />
                <button class="menu-row" @click="runMenuAction(() => outlineRef?.openImportOutlines())">
                  <Download :size="14" />
                  <span>导入大纲</span>
                </button>
                <button class="menu-row" @click="runMenuAction(() => outlineRef?.openExportAllOutlines())">
                  <Upload :size="14" />
                  <span>导出大纲</span>
                </button>
                <div class="menu-divider" />
                <button class="menu-row" @click="runMenuAction(() => outlineRef?.enterSelectionMode())">
                  <ListChecks :size="14" />
                  <span>批量选择</span>
                </button>
                <button class="menu-row" @click="runMenuAction(() => outlineRef?.enterSortMode())">
                  <ArrowUpDown :size="14" />
                  <span>调整顺序</span>
                </button>
              </template>

              <template v-else>
                <button class="menu-row" @click="runMenuAction(() => noteRef?.handleBatchFormatNotes())">
                  <AlignLeft :size="14" />
                  <span>一键排版</span>
                </button>
                <div class="menu-divider" />
                <button class="menu-row" @click="runMenuAction(() => noteRef?.openImportNotes())">
                  <Download :size="14" />
                  <span>导入笔记</span>
                </button>
                <button class="menu-row" @click="runMenuAction(() => noteRef?.openExportAllNotes())">
                  <Upload :size="14" />
                  <span>导出笔记</span>
                </button>
                <div class="menu-divider" />
                <button class="menu-row" @click="runMenuAction(() => noteRef?.enterSelectionMode())">
                  <ListChecks :size="14" />
                  <span>批量选择</span>
                </button>
                <button class="menu-row" @click="runMenuAction(() => noteRef?.enterSortMode())">
                  <ArrowUpDown :size="14" />
                  <span>调整顺序</span>
                </button>
              </template>

              <div class="menu-divider" />
              <button class="menu-row" @click="handleOpenTrash">
                <Trash2 :size="14" />
                <span>回收站</span>
              </button>
            </div>
          </Transition>
        </div>
      </div>
    </header>

    <!-- Main Content Area (4 Bottom Tabs) -->
    <main class="hub-body">
      <Transition name="pk-tab-fade" mode="out-in">
        <!-- Tab 1: Book Info Header + Chapters List (Unified Natural Vertical Scroll) -->
        <div v-if="ui.mobileBookTab === 'book'" key="book" class="book-overview-scroll">
          <section v-if="ws.currentBook" class="book-info-card">
            <button
              class="book-cover-thumb"
              title="点击更换封面"
              @click="triggerCoverPick"
            >
              <img
                v-if="bookCoverUrl"
                :src="bookCoverUrl"
                :alt="ws.currentBook.title"
                class="cover-img"
              />
              <div v-else class="default-cover">
                <span class="default-cover-title">{{ ws.currentBook.title }}</span>
              </div>
            </button>

            <div class="book-info-meta">
              <div class="book-name-row">
                <h1 class="book-name">{{ ws.currentBook.title }}</h1>
                <button
                  class="edit-chip"
                  title="编辑书名与简介"
                  @click="openEditBookDialog"
                >
                  <Pencil :size="12" />
                </button>
              </div>

              <div class="book-stats-row">
                <span class="stat-text">{{ ws.totalBookWords.toLocaleString() }} 字</span>
                <span class="stat-dot">·</span>
                <span class="stat-text">{{ ws.currentBook.chapters.length }} 章</span>
              </div>

              <div
                class="book-summary-wrap"
                :class="{ expanded: summaryExpanded, clickable: canToggleSummary }"
                @click="canToggleSummary && (summaryExpanded = !summaryExpanded)"
              >
                <p v-if="summaryText" class="book-summary">{{ summaryText }}</p>
                <p v-else class="book-summary empty" @click.stop="openEditBookDialog">
                  暂无简介，点击编辑补充作品梗概……
                </p>
                <span v-if="canToggleSummary" class="summary-toggle">
                  <ChevronUp v-if="summaryExpanded" :size="13" />
                  <ChevronDown v-else :size="13" />
                </span>
              </div>
            </div>
          </section>

          <section class="chapter-list-section">
            <CatalogSidebar
              ref="catalogRef"
              :embedded="true"
              @open-conflict="(chId) => emit('open-conflict', chId)"
            />
          </section>
        </div>

        <!-- Tab 2: Entities -->
        <div v-else-if="ui.mobileBookTab === 'entities'" key="entities" class="hub-tab-pane">
          <EntityListSidebar ref="entityRef" />
        </div>

        <!-- Tab 3: Outlines -->
        <div v-else-if="ui.mobileBookTab === 'outlines'" key="outlines" class="hub-tab-pane">
          <OutlineListSidebar ref="outlineRef" />
        </div>

        <!-- Tab 4: Notes -->
        <div v-else key="notes" class="hub-tab-pane">
          <NoteListSidebar ref="noteRef" />
        </div>
      </Transition>
    </main>

    <!-- Bottom 4-Tab Navigation Bar: Book / Entities / Outlines / Notes -->
    <nav class="hub-bottom-nav pk-ime-hide-bar" aria-label="书籍主导航">
      <button
        v-for="item in navItems"
        :key="item.id"
        class="hub-nav-btn"
        :class="{ active: ui.mobileBookTab === item.id }"
        @click="ui.mobileBookTab = item.id"
      >
        <component :is="item.icon" :size="20" class="nav-icon" />
        <span>{{ item.label }}</span>
      </button>
    </nav>

    <!-- Edit Book Info Modal -->
    <Transition name="pk-modal">
      <AppModalShell
        v-if="showEditDialog"
        class="dialog-mask"
        aria-label="编辑作品信息"
        :close-disabled="savingEdit"
        @close="showEditDialog = false"
      >
        <div class="dialog-card">
          <div class="dialog-head">
            <h3>编辑书籍信息</h3>
            <button class="icon-close" title="关闭" @click="showEditDialog = false">
              <X :size="16" />
            </button>
          </div>
          <div class="dialog-body">
            <label class="field">
              <span>书名</span>
              <input
                v-model="editTitle"
                type="text"
                placeholder="输入书名"
                @keyup.enter="handleSaveBookEdit"
              />
            </label>
            <label class="field">
              <span>简介</span>
              <textarea
                v-model="editSummary"
                rows="4"
                placeholder="输入作品简介……"
              />
            </label>
          </div>
          <div class="dialog-foot">
            <button class="btn-ghost" @click="showEditDialog = false">取消</button>
            <button
              class="btn-primary"
              :disabled="!editTitle.trim() || savingEdit"
              @click="handleSaveBookEdit"
            >
              {{ savingEdit ? "保存中…" : "保存修改" }}
            </button>
          </div>
        </div>
      </AppModalShell>
    </Transition>
  </div>
</template>

<style scoped>
.mobile-book-hub {
  display: flex;
  flex-direction: column;
  width: 100%;
  max-width: 100%;
  min-width: 0;
  height: 100%;
  min-height: 0;
  background: var(--bg-canvas);
  overflow: hidden;
}

.hidden-input {
  display: none;
}

.hub-topbar {
  height: 48px;
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 8px 0 6px;
  background: var(--bg-chrome);
  border-bottom: 1px solid var(--border-subtle);
  user-select: none;
}

.hub-top-left {
  display: flex;
  align-items: center;
  gap: 4px;
  min-width: 0;
}

.hub-title {
  font-size: 16px;
  font-weight: 700;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.hub-top-right {
  display: flex;
  align-items: center;
  gap: 2px;
  flex-shrink: 0;
}

.icon-btn {
  position: relative;
  width: 38px;
  height: 38px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-primary);
  transition: background 140ms ease, transform 120ms ease;
}

.icon-btn:active {
  background: var(--bg-hover);
  transform: scale(0.94);
}

.sync-btn.state-synced {
  color: var(--status-ok);
}

.sync-btn.state-syncing {
  color: var(--accent);
}

.sync-btn.state-conflict,
.sync-btn.state-error {
  color: var(--status-danger);
}

.sync-btn.state-backoff,
.sync-btn.state-offline {
  color: var(--status-warn);
}

.sync-btn.state-pending_pull {
  color: var(--accent);
}

.sync-dot {
  position: absolute;
  top: 7px;
  right: 7px;
  width: 7px;
  height: 7px;
  border-radius: 50%;
  background: var(--status-danger);
}

.sync-dot.pending {
  background: var(--accent);
}

.more-wrap {
  position: relative;
}

.more-menu {
  position: absolute;
  top: 42px;
  right: 2px;
  z-index: 60;
  min-width: 164px;
  width: max-content;
  max-width: calc(100vw - 24px);
  padding: 6px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-popover);
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.menu-row {
  display: flex;
  align-items: center;
  gap: 8px;
  padding: 9px 10px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--text-primary);
  text-align: left;
  white-space: nowrap;
  transition: background 140ms ease;
}

.menu-row > :first-child {
  flex-shrink: 0;
}

.menu-row:active {
  background: var(--bg-hover);
}

.menu-divider {
  height: 1px;
  background: var(--border-subtle);
  margin: 3px 4px;
}

.hub-body {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: var(--bg-canvas);
}

.book-overview-scroll {
  flex: 1;
  min-width: 0;
  min-height: 0;
  overflow-y: auto;
  overflow-x: hidden;
  -webkit-overflow-scrolling: touch;
  padding-bottom: 18px;
}

.book-info-card {
  display: flex;
  align-items: flex-start;
  gap: 14px;
  padding: 16px 14px 14px;
  border-bottom: 1px solid var(--border-subtle);
  background: linear-gradient(180deg, var(--bg-chrome) 0%, var(--bg-canvas) 100%);
}

.book-cover-thumb {
  width: 74px;
  height: 98px;
  flex-shrink: 0;
  border-radius: 7px;
  overflow: hidden;
  border: 1px solid var(--border-subtle);
  background: var(--bg-card);
  box-shadow: var(--shadow-card);
  transition: transform 140ms ease;
}

.book-cover-thumb:active {
  transform: scale(0.96);
}

.cover-img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  display: block;
}

.default-cover {
  width: 100%;
  height: 100%;
  padding: 10px 6px;
  display: flex;
  align-items: center;
  justify-content: center;
  text-align: center;
  background: linear-gradient(160deg, var(--accent-soft) 0%, var(--bg-subtle) 100%);
}

.default-cover-title {
  font-size: 12px;
  font-weight: 700;
  color: var(--text-primary);
  line-height: 1.35;
  display: -webkit-box;
  -webkit-line-clamp: 3;
  -webkit-box-orient: vertical;
  overflow: hidden;
  word-break: break-word;
}

.book-info-meta {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.book-name-row {
  display: flex;
  align-items: center;
  gap: 6px;
}

.book-name {
  margin: 0;
  flex: 1;
  min-width: 0;
  font-size: 17px;
  font-weight: 700;
  color: var(--text-primary);
  line-height: 1.3;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.edit-chip {
  width: 26px;
  height: 26px;
  flex-shrink: 0;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
  background: var(--bg-subtle);
}

.edit-chip:active {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.book-stats-row {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 6px;
  font-size: 12px;
  color: var(--text-secondary);
}

.stat-dot {
  color: var(--text-muted);
}

.book-summary-wrap {
  position: relative;
  display: flex;
  align-items: flex-start;
  gap: 4px;
}

.book-summary-wrap.clickable {
  cursor: pointer;
}

.book-summary {
  margin: 0;
  flex: 1;
  min-width: 0;
  font-size: 12.5px;
  line-height: 1.55;
  color: var(--text-secondary);
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  white-space: pre-wrap;
  word-break: break-word;
}

.book-summary-wrap.expanded .book-summary {
  display: block;
  -webkit-line-clamp: unset;
}

.book-summary.empty {
  color: var(--text-muted);
}

.summary-toggle {
  flex-shrink: 0;
  color: var(--text-muted);
  padding-top: 2px;
}

.chapter-list-section {
  width: 100%;
  min-width: 0;
}

.hub-tab-pane {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.hub-bottom-nav {
  flex-shrink: 0;
  display: grid;
  grid-template-columns: repeat(4, minmax(0, 1fr));
  background: var(--bg-chrome);
  border-top: 1px solid var(--border-subtle);
  padding: 6px 6px calc(6px + env(safe-area-inset-bottom));
  user-select: none;
}

.hub-nav-btn {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 3px;
  padding: 5px 0;
  border-radius: var(--radius-sm);
  font-size: 11px;
  color: var(--text-secondary);
  transition: color 90ms ease, transform 90ms ease;
}

.hub-nav-btn:active {
  transform: scale(0.93);
}

.hub-nav-btn.active {
  color: var(--accent);
  font-weight: 600;
}

.hub-nav-btn.active .nav-icon {
  transform: translateY(-1px);
  transition: transform 90ms cubic-bezier(0.22, 1, 0.36, 1);
}

.spin {
  animation: spin 1s linear infinite;
}

@keyframes spin {
  from {
    transform: rotate(0deg);
  }
  to {
    transform: rotate(360deg);
  }
}

/* Edit Book Dialog */
.dialog-mask {
  position: fixed;
  inset: 0;
  z-index: 95;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 18px;
  background: rgba(15, 23, 42, 0.42);
}

.dialog-card {
  width: min(420px, 100%);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  overflow: hidden;
}

.dialog-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 13px 16px;
  border-bottom: 1px solid var(--border-subtle);
}

.dialog-head h3 {
  margin: 0;
  font-size: 15px;
  font-weight: 600;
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

.dialog-body {
  padding: 14px 16px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.field input,
.field textarea {
  width: 100%;
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 14px;
  resize: vertical;
}

.dialog-foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding: 10px 16px 14px;
  border-top: 1px solid var(--border-subtle);
}

.btn-ghost {
  padding: 7px 14px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--text-secondary);
}

.btn-primary {
  padding: 7px 16px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 13px;
  font-weight: 500;
}

.btn-primary:disabled {
  opacity: 0.45;
}
</style>
