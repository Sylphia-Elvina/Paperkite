<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { api } from "@/api/tauri";
import { formatErrorMessage } from "@/utils/error";
import NovelEditor from "@/components/NovelEditor.vue";
import type { EntityCursorPayload, EntityHoverPayload } from "@/editor/entityHighlight";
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

const content = ref("");
const saveState = ref<"saved" | "saving" | "dirty">("saved");
let saveTimer: number | null = null;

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
  try {
    const doc = await api.readOutline(ws.currentBook.id, props.scope);
    content.value = doc.content;
    saveState.value = "saved";
  } catch (err) {
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function saveNow() {
  if (!ws.currentBook) return;
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
  saveState.value = "saving";
  try {
    await api.saveOutline(ws.currentBook.id, props.scope, content.value);
    saveState.value = "saved";
    if ("chapter" in props.scope) {
      ws.syncChapterOutlineFromTab(props.scope.chapter.chapterId, content.value);
    }
    ws.notifyMutation("typing");
  } catch (err) {
    saveState.value = "dirty";
    ws.errorMessage = formatErrorMessage(err);
  }
}

function handleInput(val: string) {
  content.value = val;
  saveState.value = "dirty";
  if ("chapter" in props.scope) {
    if (ws.currentChapterId === props.scope.chapter.chapterId) {
      ws.chapterOutline = val;
    }
  }
  if (saveTimer !== null) window.clearTimeout(saveTimer);
  saveTimer = window.setTimeout(() => {
    void saveNow();
  }, 1000);
}

watch(
  () => [ws.currentBook?.id, props.scopeKey] as const,
  async () => {
    if (saveTimer !== null) {
      await saveNow();
    }
    await loadDoc();
  },
  { immediate: true },
);

onBeforeUnmount(() => {
  if (saveTimer !== null) {
    void saveNow();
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
        <span class="save-chip">
          {{ saveState === "saving" ? "保存中…" : saveState === "dirty" ? "待保存" : "已自动保存" }}
        </span>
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

.save-chip {
  font-size: 12px;
  color: var(--text-muted);
  flex-shrink: 0;
  padding-top: 3px;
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
