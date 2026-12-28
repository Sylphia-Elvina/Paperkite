<script setup lang="ts">
import { computed, ref } from "vue";
import {
  ArrowLeft,
  ArrowRight,
  ArrowUpDown,
  Download,
  ImagePlus,
  MoreHorizontal,
  Pencil,
  Plus,
  RotateCcw,
  Trash2,
  Upload,
  X,
} from "@lucide/vue";
import { api } from "@/api/tauri";
import AppModalShell from "@/components/common/AppModalShell.vue";
import { useContextMenuStore, type ContextMenuEntry } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { BookSummary } from "@/types/models";
import { safeDateTimestamp } from "@/utils/dateFormat";
import { compressImageFileToDataUrl } from "@/utils/imageCompress";

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();
const launcher = useModalLauncherStore();

const coverInputRef = ref<HTMLInputElement | null>(null);
const coverTargetBookId = ref<string | null>(null);

// Create book modal
const showCreateModal = ref(false);
const newTitle = ref("");
const newSummary = ref("");
const creating = ref(false);

// Edit book modal
const editingBook = ref<BookSummary | null>(null);
const editTitle = ref("");
const editSummary = ref("");

const displayedBooks = computed<BookSummary[]>(() => {
  const list = [...(ws.workspace?.books ?? [])];
  if (ui.bookSortMode === "updated") {
    list.sort((a, b) => safeDateTimestamp(b.updatedAt) - safeDateTimestamp(a.updatedAt));
  } else {
    list.sort((a, b) => a.order - b.order);
  }
  return list;
});

function toggleSortMode() {
  ui.bookSortMode = ui.bookSortMode === "manual" ? "updated" : "manual";
}

function openCreateModal() {
  newTitle.value = "";
  newSummary.value = "";
  showCreateModal.value = true;
}

const savingEdit = ref(false);

async function handleCreateBook() {
  const t = newTitle.value.trim();
  if (!t || creating.value) return;
  creating.value = true;
  try {
    await ws.createBook(t, newSummary.value.trim(), false);
    showCreateModal.value = false;
  } catch (err) {
    ws.setError(err);
  } finally {
    creating.value = false;
  }
}

let editLoadSeq = 0;

function handleOpenBook(bookId: string) {
  void ws.openBookInTab(bookId).catch((err) => ws.setError(err));
}

async function openEditBook(book: BookSummary) {
  const seq = ++editLoadSeq;
  editingBook.value = book;
  editTitle.value = book.title;
  editSummary.value = "";
  try {
    const full = await api.getBookTree(book.id);
    if (seq !== editLoadSeq || editingBook.value?.id !== book.id) return;
    editSummary.value = full.summary;
  } catch {
    if (seq === editLoadSeq && editingBook.value?.id === book.id) {
      editSummary.value = "";
    }
  }
}

async function handleSaveBookEdit() {
  if (!editingBook.value || savingEdit.value) return;
  const t = editTitle.value.trim();
  if (!t) return;
  savingEdit.value = true;
  try {
    await ws.updateBookMeta({
      bookId: editingBook.value.id,
      title: t,
      summary: editSummary.value,
    });
    editingBook.value = null;
  } catch (err) {
    ws.setError(err);
  } finally {
    savingEdit.value = false;
  }
}

function triggerCoverPicker(bookId: string) {
  coverTargetBookId.value = bookId;
  coverInputRef.value?.click();
}

async function handleCoverFileChange(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = "";
  if (!file || !coverTargetBookId.value) return;
  try {
    const dataUrl = await compressImageFileToDataUrl(file, 480, 640, 0.85);
    await ws.setBookCover(coverTargetBookId.value, dataUrl, false);
  } catch (err) {
    ws.setError(err);
  } finally {
    coverTargetBookId.value = null;
  }
}

async function handleClearCover(bookId: string) {
  try {
    await ws.setBookCover(bookId, null, true);
  } catch (err) {
    ws.setError(err);
  }
}

function handleExportBook(book: BookSummary) {
  launcher.openTransfer({ mode: "export-book", book });
}

async function moveBookManual(bookId: string, delta: -1 | 1) {
  const list = [...(ws.workspace?.books ?? [])].sort((a, b) => a.order - b.order);
  const idx = list.findIndex((b) => b.id === bookId);
  const targetIdx = idx + delta;
  if (idx === -1 || targetIdx < 0 || targetIdx >= list.length) return;
  [list[idx], list[targetIdx]] = [list[targetIdx], list[idx]];
  ui.bookSortMode = "manual";
  try {
    await ws.reorderBooks(list.map((b) => b.id));
  } catch (err) {
    ws.setError(err);
  }
}

async function handleDeleteBook(book: BookSummary) {
  const ok = await dialog.confirm({
    title: "移入回收站",
    message: `确定将《${book.title}》移入回收站吗？可随时在回收站还原。`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  try {
    await ws.deleteBook(book.id);
  } catch (err) {
    ws.setError(err);
  }
}

function buildBookMenuItems(book: BookSummary, idx: number): ContextMenuEntry[] {
  const items: ContextMenuEntry[] = [
    {
      id: "book-edit",
      label: "编辑书名与简介",
      icon: Pencil,
      action: () => openEditBook(book),
    },
    {
      id: "book-cover",
      label: "更换封面",
      icon: ImagePlus,
      action: () => triggerCoverPicker(book.id),
    },
  ];
  if (book.coverPath) {
    items.push({
      id: "book-clear-cover",
      label: "恢复默认封面",
      icon: RotateCcw,
      action: () => handleClearCover(book.id),
    });
  }
  items.push({
    id: "book-export",
    label: "导出书籍",
    icon: Upload,
    action: () => handleExportBook(book),
  });
  if (displayedBooks.value.length > 1) {
    items.push(
      { type: "divider" },
      {
        id: "book-move-prev",
        label: "前移一位",
        icon: ArrowLeft,
        disabled: idx === 0,
        action: () => moveBookManual(book.id, -1),
      },
      {
        id: "book-move-next",
        label: "后移一位",
        icon: ArrowRight,
        disabled: idx === displayedBooks.value.length - 1,
        action: () => moveBookManual(book.id, 1),
      },
    );
  }
  items.push(
    { type: "divider" },
    {
      id: "book-delete",
      label: "移入回收站",
      icon: Trash2,
      danger: true,
      action: () => handleDeleteBook(book),
    },
  );
  return items;
}

function handleBookContextMenu(event: MouseEvent, book: BookSummary, idx: number) {
  if (ui.isMobileViewport) {
    event.preventDefault();
    return;
  }
  ctxMenu.open(event, buildBookMenuItems(book, idx));
}

function handleBookMoreClick(event: MouseEvent, book: BookSummary, idx: number) {
  event.stopPropagation();
  const btn = event.currentTarget as HTMLElement | null;
  ctxMenu.toggleNearElement(btn, buildBookMenuItems(book, idx), {
    align: "right",
    menuWidth: 184,
  });
}

function openImportModal() {
  launcher.openTransfer({ mode: "import-book" });
}
</script>

<template>
  <div class="bookshelf-panel">
    <input
      ref="coverInputRef"
      type="file"
      accept="image/png,image/jpeg,image/webp"
      class="hidden-input"
      @change="handleCoverFileChange"
    />

    <!-- Minimalist Toolbar: strictly New Book, Import Book, Sort (no search bar, no grouping) -->
    <div class="shelf-toolbar">
      <div class="toolbar-left">
        <button class="tool-btn primary" @click="openCreateModal">
          <Plus :size="15" />
          <span>新建书籍</span>
        </button>
        <button class="tool-btn" @click="openImportModal">
          <Download :size="15" />
          <span>导入书籍</span>
        </button>
      </div>

      <div class="toolbar-right">
        <button
          class="tool-btn sort-btn"
          :title="ui.bookSortMode === 'manual' ? '当前：手动排序（点击切换按更新时间）' : '当前：按更新时间（点击切换手动排序）'"
          @click="toggleSortMode"
        >
          <ArrowUpDown :size="14" />
          <span>{{ ui.bookSortMode === "manual" ? "手动排序" : "最近更新" }}</span>
        </button>
      </div>
    </div>

    <!-- Books Grid -->
    <div class="shelf-scroll">
      <div v-if="displayedBooks.length === 0" class="empty-shelf">
        <p>书架还是空的，点击上方「新建书籍」或「导入书籍」开始你的下一部长篇吧。</p>
      </div>

      <div v-else class="book-grid">
        <div
          v-for="(book, idx) in displayedBooks"
          :key="book.id"
          class="book-card"
          @contextmenu="handleBookContextMenu($event, book, idx)"
        >
          <div class="cover-box" @click="handleOpenBook(book.id)">
            <img
              v-if="ws.bookCoverUrls[book.id]"
              :src="ws.bookCoverUrls[book.id]"
              :alt="book.title"
              class="cover-img"
            />
            <div v-else class="default-cover">
              <div class="default-cover-title">{{ book.title }}</div>
              <svg class="default-cover-art" viewBox="0 0 160 110" aria-hidden="true">
                <circle cx="52" cy="40" r="10" class="art-sun" />
                <path d="M0 95 L48 52 L88 84 L118 60 L160 95 L160 110 L0 110 Z" class="art-hill-back" />
                <path d="M0 105 L66 64 L115 96 L142 78 L160 95 L160 110 L0 110 Z" class="art-hill-front" />
              </svg>
            </div>

            <button
              class="cover-more-btn"
              title="书籍操作"
              @click.stop="handleBookMoreClick($event, book, idx)"
            >
              <MoreHorizontal :size="15" />
            </button>
          </div>

          <div class="book-meta" @click="handleOpenBook(book.id)">
            <div class="book-title" :title="book.title">{{ book.title }}</div>
            <div class="book-words">{{ (book.totalWords ?? 0).toLocaleString() }}字</div>
          </div>
        </div>
      </div>
    </div>

    <!-- Create Book Modal -->
    <Transition name="pk-modal">
      <AppModalShell
        v-if="showCreateModal"
        class="dialog-mask"
        aria-label="新建作品"
        :close-disabled="creating"
        @close="showCreateModal = false"
      >
        <div class="dialog-card">
          <div class="dialog-head">
            <h3>新建书籍</h3>
            <button class="icon-close" title="关闭" @click="showCreateModal = false"><X :size="15" /></button>
          </div>
          <div class="dialog-body">
            <label class="field">
              <span>书名</span>
              <input
                v-model="newTitle"
                type="text"
                placeholder="输入书名"
                autofocus
                @keyup.enter="handleCreateBook"
              />
            </label>
            <label class="field">
              <span>简介（可选）</span>
              <textarea v-model="newSummary" rows="3" placeholder="输入作品简介……" />
            </label>
          </div>
          <div class="dialog-foot">
            <button class="btn-ghost" @click="showCreateModal = false">取消</button>
            <button
              class="btn-primary"
              :disabled="!newTitle.trim() || creating"
              @click="handleCreateBook"
            >
              {{ creating ? "创建中…" : "确认创建" }}
            </button>
          </div>
        </div>
      </AppModalShell>
    </Transition>

    <!-- Edit Book Modal -->
    <Transition name="pk-modal">
      <AppModalShell
        v-if="editingBook"
        class="dialog-mask"
        aria-label="编辑作品信息"
        :close-disabled="savingEdit"
        @close="editingBook = null"
      >
        <div class="dialog-card">
          <div class="dialog-head">
            <h3>编辑书籍信息</h3>
            <button class="icon-close" title="关闭" @click="editingBook = null"><X :size="15" /></button>
          </div>
          <div class="dialog-body">
            <label class="field">
              <span>书名</span>
              <input v-model="editTitle" type="text" placeholder="输入书名" @keyup.enter="handleSaveBookEdit" />
            </label>
            <label class="field">
              <span>简介</span>
              <textarea v-model="editSummary" rows="4" placeholder="输入作品简介……" />
            </label>
          </div>
          <div class="dialog-foot">
            <button class="btn-ghost" @click="editingBook = null">取消</button>
            <button class="btn-primary" :disabled="savingEdit || !editTitle.trim()" @click="handleSaveBookEdit">
              {{ savingEdit ? "保存中…" : "保存修改" }}
            </button>
          </div>
        </div>
      </AppModalShell>
    </Transition>
  </div>
</template>

<style scoped>
.bookshelf-panel {
  display: flex;
  flex-direction: column;
  width: 100%;
  min-width: 0;
  height: 100%;
  min-height: 0;
}

.hidden-input {
  display: none;
}

.shelf-toolbar {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 18px 28px 14px;
  gap: 12px;
  flex-shrink: 0;
}

.toolbar-left,
.toolbar-right {
  display: flex;
  align-items: center;
  gap: 10px;
}

.tool-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  padding: 6px 12px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--text-primary);
  transition: background var(--transition-fast), color var(--transition-fast);
}

.tool-btn:hover {
  background: var(--bg-hover);
}

.tool-btn.primary {
  font-weight: 500;
}

.sort-btn {
  color: var(--text-secondary);
}

.shelf-scroll {
  flex: 1;
  overflow-y: auto;
  padding: 8px 28px 36px;
}

.empty-shelf {
  margin-top: 80px;
  text-align: center;
  color: var(--text-muted);
  font-size: 13.5px;
}

.book-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(146px, 162px));
  gap: 24px 20px;
}

.book-card {
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.cover-box {
  position: relative;
  width: 100%;
  aspect-ratio: 3 / 4;
  border-radius: 8px;
  overflow: visible;
  cursor: pointer;
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-card);
  transition: transform 160ms ease, box-shadow 160ms ease, border-color 160ms ease;
}

.cover-box:hover {
  transform: translateY(-2px);
  border-color: var(--border-strong);
}

.cover-box:active {
  transform: scale(0.97);
}

.cover-img {
  width: 100%;
  height: 100%;
  object-fit: cover;
  border-radius: 7px;
  display: block;
}

.default-cover {
  position: relative;
  width: 100%;
  height: 100%;
  border-radius: 7px;
  overflow: hidden;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  padding: 20px 14px 0;
  background: linear-gradient(180deg, var(--bg-elevated) 0%, var(--bg-subtle) 100%);
}

.default-cover-title {
  text-align: center;
  font-size: 14px;
  font-weight: 600;
  color: var(--text-primary);
  line-height: 1.4;
  word-break: break-word;
  display: -webkit-box;
  -webkit-line-clamp: 3;
  -webkit-box-orient: vertical;
  overflow: hidden;
}

.default-cover-art {
  width: calc(100% + 28px);
  margin-left: -14px;
  height: 106px;
  display: block;
}

.art-sun {
  fill: var(--accent);
  opacity: 0.28;
}

.art-hill-back {
  fill: var(--border-strong);
  opacity: 0.45;
}

.art-hill-front {
  fill: var(--border-strong);
  opacity: 0.72;
}

.cover-more-btn {
  position: absolute;
  top: 7px;
  right: 7px;
  width: 26px;
  height: 26px;
  border-radius: 6px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: rgba(24, 25, 27, 0.56);
  color: #ffffff;
  opacity: 0;
  transition: opacity var(--transition-fast);
}

.cover-box:hover .cover-more-btn,
.cover-more-btn:focus-visible {
  opacity: 1;
}

@media (max-width: 767px) {
  .shelf-toolbar {
    padding: 12px 14px 10px;
    gap: 8px;
  }

  .toolbar-left {
    gap: 6px;
  }

  .tool-btn {
    padding: 7px 10px;
    font-size: 12.5px;
    background: var(--bg-subtle);
  }

  .shelf-scroll {
    padding: 6px 14px 24px;
  }

  .book-grid {
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 16px 14px;
  }

  .cover-more-btn {
    opacity: 0.92;
    width: 30px;
    height: 30px;
  }

  .import-row {
    flex-direction: column;
    align-items: stretch;
  }
}

.book-meta {
  cursor: pointer;
  padding: 0 2px;
}

.book-title {
  font-size: 13.5px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.book-words {
  font-size: 12px;
  color: var(--text-muted);
  margin-top: 2px;
}

/* Shared lightweight dialog */
.dialog-mask {
  position: fixed;
  inset: 0;
  z-index: 95;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
  background: rgba(15, 23, 42, 0.36);
  backdrop-filter: blur(2px);
}

.dialog-card {
  width: min(440px, 100%);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-lg);
  box-shadow: var(--shadow-popover);
  overflow: hidden;
}

.dialog-card.wide {
  width: min(580px, 100%);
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
  font-size: 14.5px;
  font-weight: 600;
}

.icon-close {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.icon-close:hover {
  background: var(--bg-hover);
}

.dialog-body {
  padding: 16px;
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
  font-size: 13.5px;
  resize: vertical;
}

.import-row {
  display: flex;
  align-items: flex-end;
  gap: 8px;
}

.flex-1 {
  flex: 1;
}

.btn-outline {
  padding: 8px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-subtle);
  font-size: 12.5px;
  color: var(--text-primary);
  white-space: nowrap;
}

.btn-outline:hover {
  background: var(--bg-hover);
}

.preview-box {
  border: 1px solid var(--border-subtle);
  border-radius: var(--radius-sm);
  padding: 10px;
  background: var(--bg-sidebar);
}

.preview-head {
  font-size: 12px;
  font-weight: 600;
  margin-bottom: 6px;
  color: var(--text-secondary);
}

.preview-list {
  display: flex;
  flex-direction: column;
  gap: 4px;
  max-height: 140px;
  overflow-y: auto;
}

.preview-item {
  display: flex;
  justify-content: space-between;
  font-size: 12px;
}

.pv-words,
.preview-more {
  color: var(--text-muted);
  font-size: 11.5px;
}

.dialog-foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding: 12px 16px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-sidebar);
}

.btn-ghost {
  padding: 7px 14px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  color: var(--text-secondary);
}

.btn-ghost:hover {
  background: var(--bg-hover);
}

.btn-primary {
  padding: 7px 16px;
  border-radius: var(--radius-sm);
  background: var(--accent);
  color: #ffffff;
  font-size: 13px;
  font-weight: 500;
}

.btn-primary:hover:not(:disabled) {
  background: var(--accent-hover);
}

.btn-primary:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}
</style>
