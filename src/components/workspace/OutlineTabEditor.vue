<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { Eraser, Trash2 } from "@lucide/vue";
import { api } from "@/api/tauri";
import { formatErrorMessage } from "@/utils/error";
import NovelEditor from "@/components/NovelEditor.vue";
import type { EntityCursorPayload, EntityHoverPayload } from "@/editor/entityHighlight";
import { useContextMenuStore } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { OutlineScope } from "@/types/models";

const props = defineProps<{
  scopeKey: string;
  scope: OutlineScope;
  title: string;
}>();

const emit = defineEmits<{
  (e: "entity-hover", payload: EntityHoverPayload | null): void;
  (e: "entity-cursor-hit", payload: EntityCursorPayload | null): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();

const content = ref("");
const saveState = ref<"saved" | "saving" | "dirty">("saved");
let saveTimer: number | null = null;
let loadedBookId: string | null = null;
let loadedScope: OutlineScope | null = null;
let isDeleted = false;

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
  try {
    await api.saveOutline(bookId, scope, content.value);
    saveState.value = "saved";
    if ("chapter" in scope) {
      ws.syncChapterOutlineFromTab(scope.chapter.chapterId, content.value);
    }
    ws.notifyMutation("typing");
  } catch (err) {
    saveState.value = "dirty";
    ws.errorMessage = formatErrorMessage(err);
  }
}

function handleInput(val: string) {
  if (isDeleted) return;
  content.value = val;
  saveState.value = "dirty";
  const scope = loadedScope ?? props.scope;
  if ("chapter" in scope) {
    if (ws.currentChapterId === scope.chapter.chapterId) {
      ws.chapterOutline = val;
    }
  }
  if (saveTimer !== null) window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    void saveNow();
  }, 1000);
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
  if ("chapter" in scope && ws.currentChapterId === scope.chapter.chapterId) {
    ws.chapterOutline = "";
  }
  await saveNow();
}

function openMoreMenu(event: MouseEvent) {
  const el = event.currentTarget as HTMLElement | null;
  const items =
    "book" in props.scope
      ? [
          {
            id: "outline-delete-book",
            label: "删除总纲",
            icon: Trash2,
            danger: true,
            action: () => {
              if ("book" in props.scope) {
                return handleDeleteBookOutline(props.scope.book.outlineId);
              }
            },
          },
        ]
      : [
          {
            id: "outline-clear",
            label: "清空大纲内容",
            icon: Eraser,
            danger: true,
            disabled: !content.value.trim(),
            action: () => handleClearOutline(),
          },
        ];

  ctxMenu.toggleNearElement(el, items, { align: "right", menuWidth: 168 });
}

defineExpose({
  openMoreMenu,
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
          <h2>{{ title }}</h2>
          <p class="outline-desc">{{ scopeSubtitle }}</p>
        </div>
        <div class="head-actions">
          <span class="save-chip">
            {{ saveState === "saving" ? "保存中…" : saveState === "dirty" ? "待保存" : "已自动保存" }}
          </span>
        </div>
      </div>

      <NovelEditor
        :model-value="content"
        variant="outline"
        :placeholder="scopePlaceholder"
        :pure-mode="ui.pureMode"
        :entity-matcher="ws.entityMatcher"
        @update:model-value="handleInput"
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

.head-actions {
  display: flex;
  align-items: center;
  gap: 6px;
  flex-shrink: 0;
}

.save-chip {
  font-size: 12px;
  color: var(--text-muted);
  white-space: nowrap;
}

.more-menu-btn {
  width: 28px;
  height: 28px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
}

.more-menu-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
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
