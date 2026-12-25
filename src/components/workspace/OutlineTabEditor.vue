<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { Eraser, History, Pencil, Trash2, Upload } from "@lucide/vue";
import { api } from "@/api/tauri";
import { formatErrorMessage } from "@/utils/error";
import NovelEditor from "@/components/NovelEditor.vue";
import { countNovelWords } from "@/utils/wordCount";
import type { EntityCursorPayload, EntityHoverPayload } from "@/editor/entityHighlight";
import type { NovelFormatOptions } from "@/editor/novelFormatting";
import { useContextMenuStore, type ContextMenuEntry } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useUiStore } from "@/stores/ui";
import { outlineScopeKeyToSnapshotTargetId } from "@/stores/workspace/useWorkspaceTabs";
import { useWorkspaceStore } from "@/stores/workspace";
import type { OutlineScope, SnapshotModalRequest } from "@/types/models";

const props = defineProps<{
  scopeKey: string;
  scope: OutlineScope;
  title: string;
}>();

const emit = defineEmits<{
  (e: "entity-hover", payload: EntityHoverPayload | null): void;
  (e: "entity-cursor-hit", payload: EntityCursorPayload | null): void;
  (e: "open-snapshots", request: SnapshotModalRequest): void;
  (e: "title-changed", title: string): void;
  (
    e: "state-change",
    state: {
      title: string;
      content: string;
      wordCount: number;
      saveState: "saved" | "dirty" | "saving";
      canUndo: boolean;
      canRedo: boolean;
    },
  ): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();
const launcher = useModalLauncherStore();

watch(
  () => launcher.outlineRestoredVersion,
  async () => {
    const bookId = loadedBookId ?? ws.currentBook?.id;
    if (!bookId) return;
    if (
      launcher.lastRestoredOutlineKey === "*" ||
      launcher.lastRestoredOutlineKey === outlineScopeKeyToSnapshotTargetId(props.scopeKey)
    ) {
      const doc = await api.readOutline(bookId, props.scope);
      applyRestoredContent(doc.content);
    }
  },
);

const AUTO_SAVE_DELAY_MS = 2000;

const editorRef = ref<InstanceType<typeof NovelEditor> | null>(null);
const content = ref("");
const saveState = ref<"saved" | "dirty" | "saving">("saved");
const canUndo = ref(false);
const canRedo = ref(false);
let saveTimer: number | null = null;
let loadedBookId: string | null = null;
let loadedScope: OutlineScope | null = null;
let isDeleted = false;

const resolvedTitle = computed(() => {
  if ("book" in props.scope) {
    const id = props.scope.book.outlineId;
    const found = ws.orderedBookOutlines.find((o) => o.id === id);
    if (found) return found.title;
  }
  return props.title;
});

function emitState() {
  emit("state-change", {
    title: resolvedTitle.value,
    content: content.value,
    wordCount: countNovelWords(content.value),
    saveState: saveState.value,
    canUndo: canUndo.value,
    canRedo: canRedo.value,
  });
}

const scopeSubtitle = computed(() => {
  if ("book" in props.scope) {
    return "独立总纲，不与卷章绑定，可自由创建多份总纲规划全书主线";
  }
  if ("volume" in props.scope) {
    return "分卷卷纲，用于梳理本卷核心事件、阶段目标与卷末高潮";
  }
  return "单章章纲，与正文顶部的「章纲」实时双向同步";
});

const scopePlaceholder = computed(() => {
  if ("book" in props.scope) {
    return "在这里规划全书主线、核心冲突、世界观演进与结局走向……";
  }
  if ("volume" in props.scope) {
    return "在这里规划本卷核心事件、阶段目标、伏笔埋设与卷末高潮……";
  }
  return "在这里梳理本章剧情节拍、出场人物、关键对话与场景推进……";
});

async function loadDoc() {
  if (!ws.currentBook) return;
  const bookId = ws.currentBook.id;
  const scope = props.scope;
  isDeleted = false;
  try {
    const doc = await api.readOutline(bookId, scope);
    loadedBookId = bookId;
    loadedScope = scope;
    content.value = doc.content;
    saveState.value = "saved";
    canUndo.value = false;
    canRedo.value = false;
    emitState();
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function saveNow() {
  const bookId = loadedBookId ?? ws.currentBook?.id ?? null;
  const scope = loadedScope ?? props.scope;
  if (!bookId || isDeleted) return;
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
  saveState.value = "saving";
  emitState();
  try {
    await api.saveOutline(bookId, scope, content.value);
    if ("chapter" in scope) {
      ws.syncChapterOutlineFromTab(scope.chapter.chapterId, content.value);
    }
    saveState.value = "saved";
    emitState();
    ws.notifyMutation("typing");
  } catch (err) {
    saveState.value = "dirty";
    emitState();
    ws.errorMessage = formatErrorMessage(err);
  }
}

function handleInput(val: string) {
  if (isDeleted) return;
  content.value = val;
  saveState.value = "dirty";
  const scope = loadedScope ?? props.scope;
  if ("chapter" in scope) {
    ws.setChapterOutlineContent(scope.chapter.chapterId, val);
  }
  emitState();
  if (saveTimer !== null) window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    void saveNow();
  }, AUTO_SAVE_DELAY_MS);
}

function handleHistoryChange(state: { canUndo: boolean; canRedo: boolean }) {
  canUndo.value = state.canUndo;
  canRedo.value = state.canRedo;
  emitState();
}

async function handleRenameBookOutline(outlineId: string) {
  const nextTitle = await dialog.prompt({
    title: "重命名总纲",
    message: "请输入新的总纲名称：",
    defaultValue: resolvedTitle.value,
    placeholder: "总纲标题",
    confirmText: "确认修改",
    maxLength: 80,
  });
  if (nextTitle === null) return;
  const trimmed = nextTitle.trim();
  if (!trimmed || trimmed === resolvedTitle.value) return;
  try {
    await ws.renameBookOutline(outlineId, trimmed);
    emit("title-changed", trimmed);
    emitState();
    ws.showToast("已更新总纲名称");
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

function applyRestoredContent(nextContent: string) {
  content.value = nextContent;
  saveState.value = "saved";
  const scope = loadedScope ?? props.scope;
  if ("chapter" in scope) {
    ws.syncChapterOutlineFromTab(scope.chapter.chapterId, nextContent);
  }
  emitState();
}

async function buildSnapshotRequest(): Promise<SnapshotModalRequest | null> {
  const bookId = loadedBookId ?? ws.currentBook?.id ?? null;
  if (!bookId) return null;
  if (saveTimer !== null || saveState.value === "dirty") {
    await saveNow();
  }
  return {
    targetKind: "outline",
    bookId,
    targetId: outlineScopeKeyToSnapshotTargetId(props.scopeKey),
    title: resolvedTitle.value,
    currentContent: content.value,
    onRestored: (restored) => applyRestoredContent(restored),
  };
}

async function triggerSnapshots(customHandler?: (req: SnapshotModalRequest) => void) {
  const req = await buildSnapshotRequest();
  if (!req) return;
  if (customHandler) {
    customHandler(req);
  } else {
    emit("open-snapshots", req);
  }
}

async function handleDeleteBookOutline(outlineId: string) {
  const ok = await dialog.confirm({
    title: "删除总纲",
    message: `确定删除「${props.title}」吗？此操作无法撤销。`,
    confirmText: "删除总纲",
    danger: true,
  });
  if (!ok) return;
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
  isDeleted = true;
  try {
    await ws.deleteBookOutline(outlineId);
    if (
      ui.mobileBookDetail?.kind === "outline" &&
      "book" in ui.mobileBookDetail.scope &&
      ui.mobileBookDetail.scope.book.outlineId === outlineId
    ) {
      ui.backToMobileBookHub();
    }
    if (
      ui.mobileLeftDetail?.kind === "outline" &&
      "book" in ui.mobileLeftDetail.scope &&
      ui.mobileLeftDetail.scope.book.outlineId === outlineId
    ) {
      ui.mobileLeftDetail = null;
    }
  } catch (err) {
    isDeleted = false;
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function handleClearOutline() {
  if (!content.value.trim()) return;
  const ok = await dialog.confirm({
    title: "清空大纲内容",
    message: "确认清空当前大纲内容？此操作不会删除对应分卷或章节。",
    confirmText: "清空内容",
    danger: true,
  });
  if (!ok) return;
  content.value = "";
  const scope = loadedScope ?? props.scope;
  if ("chapter" in scope) {
    ws.setChapterOutlineContent(scope.chapter.chapterId, "");
  }
  await saveNow();
}

function openMoreMenu(
  event: MouseEvent,
  options?: {
    extraLeadingItems?: ContextMenuEntry[];
    onOpenSnapshots?: (req: SnapshotModalRequest) => void;
  },
) {
  const el = event.currentTarget as HTMLElement | null;
  const items: ContextMenuEntry[] = [];
  if (options?.extraLeadingItems?.length) {
    items.push(...options.extraLeadingItems, { type: "divider" });
  }
  if ("book" in props.scope) {
    const outlineId = props.scope.book.outlineId;
    items.push({
      id: "outline-rename-book",
      label: "重命名总纲",
      icon: Pencil,
      action: () => handleRenameBookOutline(outlineId),
    });
  }
  items.push({
    id: "outline-snapshots",
    label: "历史快照",
    icon: History,
    action: () => triggerSnapshots(options?.onOpenSnapshots),
  });
  items.push({
    id: "outline-export",
    label: "导出大纲",
    icon: Upload,
    action: () => {
      const bookId = loadedBookId ?? ws.currentBook?.id;
      if (!bookId || !ws.currentBook) return;
      launcher.openTransfer({
        mode: "export-outlines",
        bookId,
        bookTitle: ws.currentBook.title,
        scopes: [props.scope],
        scopeLabel: resolvedTitle.value,
      });
    },
  });
  items.push({ type: "divider" });
  if ("book" in props.scope) {
    const outlineId = props.scope.book.outlineId;
    items.push({
      id: "outline-delete-book",
      label: "删除总纲",
      icon: Trash2,
      danger: true,
      action: () => handleDeleteBookOutline(outlineId),
    });
  } else {
    items.push({
      id: "outline-clear",
      label: "清空大纲内容",
      icon: Eraser,
      danger: true,
      disabled: !content.value.trim(),
      action: () => handleClearOutline(),
    });
  }

  ctxMenu.toggleNearElement(el, items, { align: "right", menuWidth: 176 });
}

function undo() {
  return editorRef.value?.undo() ?? false;
}

function redo() {
  return editorRef.value?.redo() ?? false;
}

function insertSnippet(snippet: string, cursorOffsetFromEnd = 0) {
  editorRef.value?.insertSnippet(snippet, cursorOffsetFromEnd);
}

function formatContent(options: NovelFormatOptions) {
  return editorRef.value?.formatContent(options) ?? false;
}

function getCopyPayload() {
  return {
    title: resolvedTitle.value,
    content: content.value,
    wordCount: countNovelWords(content.value),
  };
}

defineExpose({
  openMoreMenu,
  undo,
  redo,
  insertSnippet,
  formatContent,
  getCopyPayload,
  getSnapshotRequest: buildSnapshotRequest,
  applyRestoredContent,
  flushSave: saveNow,
  getContent: () => content.value,
});

watch(
  () => [ws.currentBook?.id, props.scopeKey] as const,
  async () => {
    if (!isDeleted && saveTimer !== null) {
      await saveNow();
    }
    await loadDoc();
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  if (!isDeleted && saveTimer !== null) {
    void saveNow();
  } else if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
});
</script>

<template>
  <div class="outline-stage">
    <div class="outline-inner">
      <div class="outline-head">
        <div class="head-left">
          <h2>{{ resolvedTitle }}</h2>
          <p class="outline-desc">{{ scopeSubtitle }}</p>
        </div>
      </div>

      <NovelEditor
        ref="editorRef"
        :model-value="content"
        variant="outline"
        :placeholder="scopePlaceholder"
        :pure-mode="ui.pureMode"
        :format-rule="ui.typography.docFormatting.outline"
        :entity-matcher="ws.entityMatcher"
        @update:model-value="handleInput"
        @history-change="handleHistoryChange"
        @entity-hover="(p) => emit('entity-hover', p)"
        @entity-cursor-hit="(p) => emit('entity-cursor-hit', p)"
      />
    </div>
  </div>
</template>

<style scoped>
.outline-stage {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  padding: 24px 32px 24px;
  overflow: hidden;
}

.outline-inner {
  flex: 1;
  min-height: 0;
  width: 100%;
  max-width: var(--editor-max-width);
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.outline-head {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 12px;
  padding-bottom: 10px;
  border-bottom: 1px solid var(--border-subtle);
  flex-shrink: 0;
}

.head-left {
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 3px;
}

.outline-head h2 {
  margin: 0;
  font-size: 18px;
  font-weight: 700;
  color: var(--text-primary);
}

.outline-desc {
  margin: 0;
  font-size: 12px;
  color: var(--text-muted);
}

@media (max-width: 767px) {
  .outline-stage {
    padding: 14px 16px 20px;
  }

  .outline-inner {
    max-width: 100%;
  }
}
</style>
