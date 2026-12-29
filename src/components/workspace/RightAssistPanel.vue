<script setup lang="ts">
import { computed, ref, watch } from "vue";
import {
  LayoutGrid,
  Maximize2,
  Palette,
  Search,
  SlidersHorizontal,
  Sparkles,
} from "@lucide/vue";
import AppDialogPortal from "@/components/common/AppDialogPortal.vue";
import AssistAppearanceSection from "@/components/workspace/AssistAppearanceSection.vue";
import PrivacyModePanel from "@/components/workspace/PrivacyModePanel.vue";
import QuickToolsConfigModal from "@/components/workspace/QuickToolsConfigModal.vue";
import { useAssistPanelModel } from "@/composables/useAssistPanelModel";
import { useUiStore, type BookRightTab } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";

const props = withDefaults(
  defineProps<{
    activeDocKind?: "chapter" | "outline" | "note" | "entity" | null;
    activeDocWordCount?: number;
    activeDocContent?: string;
    canOpenSnapshots?: boolean;
    canFormatDoc?: boolean;
    canCopyDoc?: boolean;
  }>(),
  {
    activeDocKind: null,
    activeDocWordCount: 0,
    activeDocContent: "",
    canOpenSnapshots: false,
    canFormatDoc: false,
    canCopyDoc: false,
  },
);

const emit = defineEmits<{
  (e: "open-snapshots"): void;
  (e: "format-doc"): void;
  (e: "copy-doc"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();

const railTabs: Array<{ id: BookRightTab; label: string; icon: typeof LayoutGrid }> = [
  { id: "general", label: "通用", icon: LayoutGrid },
  { id: "appearances", label: "出场", icon: Sparkles },
  { id: "appearance", label: "外观", icon: Palette },
];

const showToolsConfig = ref(false);
const generalSubpage = ref<"root" | "privacy">("root");

const appearanceDocKind = computed<"chapter" | "outline" | "note">(() => {
  const kind = props.activeDocKind ?? ws.activeTab?.kind ?? null;
  if (kind === "outline" || kind === "note") return kind;
  return "chapter";
});

function openBookSearch() {
  ui.bookLeftTool = "search";
  ui.leftSidebarOpen = true;
}

const {
  isChapterDoc,
  isWritableTextDoc,
  docWordLabel,
  docWordCount,
  appearancesTitle,
  mentionedEntities,
  todayMinutes,
  toolMetas,
  visibleTools,
} = useAssistPanelModel({
  docKind: () => props.activeDocKind ?? ws.activeTab?.kind ?? null,
  docWordCount: () => props.activeDocWordCount,
  docContent: () => props.activeDocContent,
  canOpenSnapshots: () => props.canOpenSnapshots,
  canFormatDoc: () => props.canFormatDoc,
  canCopyDoc: () => props.canCopyDoc,
  onCopyDoc: () => emit("copy-doc"),
  onOpenSnapshots: () => emit("open-snapshots"),
  onFormatDoc: () => emit("format-doc"),
  onOpenPrivacy: () => {
    generalSubpage.value = "privacy";
  },
  extraTools: () => ({
    focus: {
      id: "focus",
      label: "专注模式",
      icon: Maximize2,
      title: "沉浸专注写作模式 (Esc 退出)",
      onClick: () => ui.toggleFocusMode(),
    },
    search: {
      id: "search",
      label: "本书查找",
      icon: Search,
      title: "在本书内查找或批量替换",
      onClick: () => openBookSearch(),
    },
  }),
});

watch(
  () => [ui.bookRightTab, ui.rightSidebarOpen, isChapterDoc.value] as const,
  ([tab, open, chapterActive]) => {
    if (!open || tab !== "general" || !chapterActive) {
      generalSubpage.value = "root";
    }
  },
);
</script>

<template>
  <div class="right-dock">
    <!-- Collapsible Content Drawer -->
    <aside v-if="ui.rightSidebarOpen" class="right-panel">
      <!-- Tab 1: General (Minimal 2x2 stats + Quick Tools grid / Privacy Subpanel) -->
      <div v-if="ui.bookRightTab === 'general'" class="panel-sub-wrap">
        <Transition
          :name="generalSubpage === 'privacy' ? 'pk-subslide' : 'pk-subslide-back'"
          mode="out-in"
        >
          <PrivacyModePanel
            v-if="generalSubpage === 'privacy'"
            key="privacy"
            compact
            @back="generalSubpage = 'root'"
          />

          <div v-else key="root" class="panel-scroll">
            <div class="block-head">
              <span>码字数据</span>
              <button
                class="tiny-link"
                title="前往大厅查看完整码字数据"
                @click="ws.goToLobby('stats')"
              >
                详情
              </button>
            </div>

            <div class="stats-2x2">
              <div class="mini-stat">
                <div class="ms-val">
                  {{ ws.todayNetWords >= 0 ? ws.todayNetWords.toLocaleString() : ws.todayNetWords }}
                  <span>字</span>
                </div>
                <div class="ms-lbl">今日字数</div>
              </div>
              <div class="mini-stat">
                <div class="ms-val">
                  {{ docWordCount.toLocaleString() }}
                  <span>字</span>
                </div>
                <div class="ms-lbl">{{ docWordLabel }}</div>
              </div>
              <div class="mini-stat">
                <div class="ms-val">
                  {{ todayMinutes }}
                  <span>分钟</span>
                </div>
                <div class="ms-lbl">今日时长</div>
              </div>
              <div class="mini-stat">
                <div class="ms-val">
                  {{ ws.todaySpeed }}
                  <span>字/分</span>
                </div>
                <div class="ms-lbl">今日速度</div>
              </div>
            </div>

            <div class="block-head tools-head">
              <span>常用功能</span>
              <button
                class="tiny-link"
                title="自定义常用功能的显示隐藏与排序"
                @click="showToolsConfig = true"
              >
                <SlidersHorizontal :size="12" />
                <span>自定义</span>
              </button>
            </div>

            <div v-if="visibleTools.length === 0" class="muted-note">
              已隐藏全部常用功能，点击右上角「自定义」重新开启。
            </div>
            <div v-else class="tools-grid">
              <button
                v-for="tool in visibleTools"
                :key="tool.id"
                class="tool-tile"
                :class="{ active: tool.active }"
                :disabled="tool.disabled"
                :title="tool.title"
                @click="tool.onClick()"
              >
                <component :is="tool.displayIcon ?? tool.icon" :size="16" />
                <span>{{ tool.displayLabel ?? tool.label }}</span>
              </button>
            </div>
          </div>
        </Transition>
      </div>

      <!-- Tab 2: Appearances (Current document mentioned settings) -->
      <div v-else-if="ui.bookRightTab === 'appearances'" class="panel-scroll">
        <div class="block-head">
          <span>{{ appearancesTitle }}</span>
          <span class="badge-num">{{ mentionedEntities.length }}</span>
        </div>

        <div v-if="!isWritableTextDoc" class="muted-note">
          当前未打开章节、大纲或笔记文档。
        </div>
        <div v-else-if="mentionedEntities.length === 0" class="muted-note">
          当前文档中暂未命中已开启高亮的设定词。可在左侧「设定」中添加角色与别名。
        </div>
        <div v-else class="mention-list">
          <button
            v-for="item in mentionedEntities"
            :key="item.card.id"
            class="mention-card"
            @click="ws.openEntityTab(item.card.id)"
          >
            <div class="m-top">
              <span class="m-name">{{ item.card.name }}</span>
              <span class="m-cnt">{{ item.count }} 次</span>
            </div>
            <div v-if="item.card.summaryFields[0]" class="m-sub">
              {{ item.card.summaryFields[0].label }}：{{ item.card.summaryFields[0].value }}
            </div>
          </button>
        </div>
      </div>

      <!-- Tab 3: Appearance (Inline Typography & Daytime Theme preference) -->
      <div v-else class="panel-scroll">
        <AssistAppearanceSection show-max-width compact-labels :doc-kind="appearanceDocKind" />
      </div>
    </aside>

    <!-- Far-Right Vertical Tab Rail -->
    <div class="right-rail" aria-label="右侧辅助栏切换">
      <button
        v-for="tab in railTabs"
        :key="tab.id"
        class="rail-btn"
        :class="{ active: ui.rightSidebarOpen && ui.bookRightTab === tab.id }"
        :title="tab.label"
        @click="ui.selectRightTab(tab.id)"
      >
        <component :is="tab.icon" :size="16" />
        <span>{{ tab.label }}</span>
      </button>
    </div>

    <AppDialogPortal>
      <QuickToolsConfigModal
        v-if="showToolsConfig"
        :tools="toolMetas"
        @close="showToolsConfig = false"
      />
    </AppDialogPortal>
  </div>
</template>

<style scoped>
.right-dock {
  display: flex;
  height: 100%;
  min-height: 0;
  flex-shrink: 0;
  background: var(--bg-sidebar);
  border-left: 1px solid var(--border-subtle);
}

.right-panel {
  width: var(--right-sidebar-width);
  height: 100%;
  min-height: 0;
  display: flex;
  flex-direction: column;
  border-right: 1px solid var(--border-subtle);
  overflow: hidden;
}

.panel-sub-wrap {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.panel-scroll {
  flex: 1;
  overflow-y: auto;
  padding: 14px 12px 18px;
  display: flex;
  flex-direction: column;
  gap: 12px;
}

.block-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-primary);
}

.tools-head {
  margin-top: 6px;
}

.tiny-link {
  display: inline-flex;
  align-items: center;
  gap: 3px;
  font-size: 11.5px;
  color: var(--text-muted);
}

@media (hover: hover) and (pointer: fine) {
  .tiny-link:hover {
    color: var(--accent);
  }
}

.badge-num {
  font-size: 11px;
  padding: 1px 7px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
}

.stats-2x2 {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 8px;
}

.mini-stat {
  padding: 12px 10px;
  border-radius: var(--radius-md);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  text-align: center;
}

.ms-val {
  font-size: 16px;
  font-weight: 700;
  color: var(--text-primary);
  font-variant-numeric: tabular-nums;
}

.ms-val span {
  font-size: 11px;
  font-weight: 400;
  color: var(--text-secondary);
  margin-left: 1px;
}

.ms-lbl {
  margin-top: 4px;
  font-size: 11px;
  color: var(--text-muted);
}

.tools-grid {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 7px;
}

.tool-tile {
  display: flex;
  flex-direction: column;
  align-items: center;
  justify-content: center;
  gap: 5px;
  padding: 10px 4px;
  border-radius: var(--radius-sm);
  background: var(--bg-card);
  border: 1px solid var(--border-subtle);
  color: var(--text-secondary);
  font-size: 11px;
  transition: background var(--transition-fast), color var(--transition-fast), border-color var(--transition-fast);
}

@media (hover: hover) and (pointer: fine) {
  .tool-tile:hover:not(:disabled) {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.tool-tile.active {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
  font-weight: 600;
}

.tool-tile:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.muted-note {
  font-size: 12px;
  color: var(--text-muted);
  line-height: 1.6;
  padding: 6px 2px;
}

.mention-list {
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.mention-card {
  text-align: left;
  padding: 9px 10px;
  border-radius: var(--radius-sm);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
}

@media (hover: hover) and (pointer: fine) {
  .mention-card:hover {
    border-color: var(--accent);
    background: var(--bg-hover);
  }
}

.m-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
}

.m-name {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-primary);
}

.m-cnt {
  font-size: 11px;
  color: var(--accent);
}

.m-sub {
  margin-top: 3px;
  font-size: 11.5px;
  color: var(--text-secondary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.right-rail {
  width: var(--right-rail-width);
  display: flex;
  flex-direction: column;
  align-items: center;
  padding: 10px 4px;
  gap: 8px;
  background: var(--bg-chrome);
}

.rail-btn {
  width: 34px;
  padding: 8px 2px;
  border-radius: var(--radius-sm);
  display: flex;
  flex-direction: column;
  align-items: center;
  gap: 3px;
  font-size: 11px;
  color: var(--text-secondary);
  transition: background var(--transition-fast), color var(--transition-fast);
}

@media (hover: hover) and (pointer: fine) {
  .rail-btn:hover {
    background: var(--bg-hover);
    color: var(--text-primary);
  }
}

.rail-btn.active {
  background: var(--bg-active);
  color: var(--accent);
  font-weight: 600;
}
</style>
