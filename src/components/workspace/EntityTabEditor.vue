<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from "vue";
import {
  ChevronRight,
  Eye,
  Pencil,
  Plus,
  Search,
  Sparkles,
  Trash2,
  X,
} from "@lucide/vue";
import EntityAppearancesView from "@/components/workspace/EntityAppearancesView.vue";
import { useContextMenuStore } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { EntityCard, SummaryField } from "@/types/models";
import {
  ENTITY_ICON_OPTIONS,
  HIGHLIGHT_COLOR_OPTIONS,
  resolveEntityIcon,
} from "@/utils/entityIcons";
import { formatErrorMessage } from "@/utils/error";
import { renderSafeMarkdown } from "@/utils/markdown";
import { computeOrderedTags, joinDunhaoList, parseDunhaoList } from "@/utils/tags";

type SaveState = "saved" | "saving" | "dirty" | "need-name";

const props = defineProps<{
  entityId: string;
}>();

const emit = defineEmits<{
  (e: "saved", id: string): void;
  (e: "deleted"): void;
  (e: "open-appearances", payload: { id: string; name: string }): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();

const activeEntityId = ref<string | null>(null);
const isEditing = ref(false);
const saveState = ref<SaveState>("saved");
const dirty = ref(false);

const name = ref("");
const icon = ref("sparkles");
const aliasesText = ref("");
const tagsText = ref("");
const highlightEnabled = ref(true);
const colorToken = ref("character");
const summaryFields = ref<SummaryField[]>([{ label: "", value: "" }]);
const detailMarkdown = ref("");

const showIconPicker = ref(false);
const showInlineAppearances = ref(false);
const detailTextareaRef = ref<HTMLTextAreaElement | null>(null);

let saveTimer: number | null = null;
let inFlightSave: Promise<void> | null = null;
let queuedSave = false;
let savingNewCount = 0;
let lastHydratedUpdatedAt = "";
let hasHydratedCurrent = false;
let isDeleted = false;
let switchSeq = 0;

const availableBookTags = computed(() =>
  computeOrderedTags(ws.entities, ws.currentBook?.entityTagOrder ?? []).map((t) => t.name),
);

const displayAliases = computed(() => parseDunhaoList(aliasesText.value));
const displayTags = computed(() => parseDunhaoList(tagsText.value));
const parsedCurrentTags = computed(() => new Set(displayTags.value));

const displaySummaryFields = computed(() =>
  summaryFields.value
    .map((f) => ({ label: f.label.trim(), value: f.value.trim() }))
    .filter((f) => f.label || f.value),
);

const renderedDetailHtml = computed(() => renderSafeMarkdown(detailMarkdown.value));

const saveChipText = computed(() => {
  if (saveState.value === "saving") return "保存中…";
  if (saveState.value === "need-name") return "填写名称后保存";
  if (saveState.value === "dirty") return "待保存";
  return "已自动保存";
});

const canPreview = computed(() => Boolean(name.value.trim()));

function clearSaveTimer() {
  if (saveTimer !== null) {
    window.clearTimeout(saveTimer);
    saveTimer = null;
  }
}

function autoResizeDetailTextarea() {
  const el = detailTextareaRef.value;
  if (!el) return;
  el.style.height = "auto";
  el.style.height = `${Math.max(140, el.scrollHeight)}px`;
}

function applyCardToForm(card: EntityCard) {
  name.value = card.name;
  icon.value = card.icon || "sparkles";
  aliasesText.value = joinDunhaoList(card.aliases);
  tagsText.value = joinDunhaoList(card.tags);
  highlightEnabled.value = card.highlightEnabled;
  colorToken.value = card.colorToken || "character";
  summaryFields.value =
    card.summaryFields.length > 0
      ? card.summaryFields.map((f) => ({ ...f }))
      : [{ label: "", value: "" }];
  detailMarkdown.value = card.detailMarkdown;
  lastHydratedUpdatedAt = card.updatedAt;
  hasHydratedCurrent = true;
}

function resetNewForm() {
  activeEntityId.value = null;
  name.value = "";
  icon.value = "sparkles";
  aliasesText.value = "";
  tagsText.value = "";
  highlightEnabled.value = true;
  colorToken.value = "character";
  summaryFields.value = [{ label: "", value: "" }];
  detailMarkdown.value = "";
  dirty.value = false;
  saveState.value = "need-name";
  isEditing.value = true;
  lastHydratedUpdatedAt = "";
  hasHydratedCurrent = true;
  void nextTick(() => autoResizeDetailTextarea());
}

function hydrateForTargetId(targetId: string) {
  showIconPicker.value = false;
  showInlineAppearances.value = false;
  isDeleted = false;

  if (targetId === "new") {
    resetNewForm();
    return;
  }

  activeEntityId.value = targetId;
  isEditing.value = false;
  dirty.value = false;
  saveState.value = "saved";
  hasHydratedCurrent = false;
  lastHydratedUpdatedAt = "";

  const card = ws.entityById.get(targetId);
  if (card) {
    applyCardToForm(card);
  }
}

async function saveNow(options?: { suppressEmitSaved?: boolean }): Promise<boolean> {
  clearSaveTimer();
  if (isDeleted) return false;

  if (inFlightSave) {
    if (dirty.value) {
      queuedSave = true;
    }
    await inFlightSave;
    return !dirty.value;
  }

  if (!dirty.value) {
    return true;
  }

  if (!name.value.trim()) {
    saveState.value = "need-name";
    return false;
  }

  const run = async () => {
    do {
      queuedSave = false;
      if (isDeleted) return;

      const trimmedName = name.value.trim();
      if (!trimmedName) {
        saveState.value = "need-name";
        return;
      }

      const targetId = activeEntityId.value;
      const wasNew = targetId === null;
      const payload = {
        id: targetId,
        name: trimmedName,
        icon: icon.value || "sparkles",
        aliases: parseDunhaoList(aliasesText.value),
        highlightEnabled: highlightEnabled.value,
        colorToken: colorToken.value,
        summaryFields: summaryFields.value
          .map((f) => ({ label: f.label.trim(), value: f.value.trim() }))
          .filter((f) => f.label || f.value),
        detailMarkdown: detailMarkdown.value,
        tags: parseDunhaoList(tagsText.value),
      };

      dirty.value = false;
      saveState.value = "saving";
      if (wasNew) {
        savingNewCount += 1;
      }

      try {
        const saved = await ws.saveEntity(payload, { silent: true });
        if (saved) {
          activeEntityId.value = saved.id;
          lastHydratedUpdatedAt = saved.updatedAt;
          hasHydratedCurrent = true;
          if (!options?.suppressEmitSaved && (wasNew || props.entityId === "new")) {
            emit("saved", saved.id);
          }
        }
        if (!dirty.value && !queuedSave) {
          saveState.value = "saved";
        }
      } catch (err) {
        dirty.value = true;
        saveState.value = name.value.trim() ? "dirty" : "need-name";
        ws.errorMessage = formatErrorMessage(err);
        return;
      } finally {
        if (wasNew) {
          savingNewCount = Math.max(0, savingNewCount - 1);
        }
      }
    } while (queuedSave);
  };

  inFlightSave = run();
  try {
    await inFlightSave;
  } finally {
    inFlightSave = null;
  }

  return !dirty.value;
}

function scheduleSave() {
  if (isDeleted) return;
  dirty.value = true;
  clearSaveTimer();

  if (!name.value.trim()) {
    saveState.value = "need-name";
    return;
  }

  saveState.value = "dirty";
  saveTimer = window.setTimeout(() => {
    void saveNow();
  }, 1000);
}

watch(
  () => props.entityId,
  async (newId, oldId) => {
    // Initial mount
    if (oldId === undefined) {
      hydrateForTargetId(newId);
      return;
    }

    // Ignore prop sync triggered by auto-saving the currently edited entity
    if (newId === activeEntityId.value) {
      return;
    }

    // Ignore tab-key replacement ("new" -> saved.id) while creating a new entity
    if (savingNewCount > 0 && oldId === "new" && newId !== "new") {
      activeEntityId.value = newId;
      return;
    }

    const seq = ++switchSeq;
    if (dirty.value || saveTimer !== null || inFlightSave) {
      await saveNow({ suppressEmitSaved: true });
      if (seq !== switchSeq) return;
    }

    hydrateForTargetId(newId);
  },
  { immediate: true },
);

watch(
  () => {
    if (!activeEntityId.value) return null;
    const card = ws.entityById.get(activeEntityId.value);
    return card ? card.updatedAt : null;
  },
  (updatedAt) => {
    if (!updatedAt || !activeEntityId.value) return;
    if (activeEntityId.value !== props.entityId) return;
    if (isEditing.value || dirty.value || inFlightSave || saveTimer !== null) return;
    if (hasHydratedCurrent && updatedAt === lastHydratedUpdatedAt) return;
    const card = ws.entityById.get(activeEntityId.value);
    if (card) {
      applyCardToForm(card);
    }
  },
);

watch(detailMarkdown, () => {
  if (isEditing.value) {
    void nextTick(() => autoResizeDetailTextarea());
  }
});

function selectIcon(nextIcon: string) {
  if (icon.value === nextIcon) return;
  icon.value = nextIcon;
  scheduleSave();
}

function selectColor(nextColor: string) {
  if (colorToken.value === nextColor) return;
  colorToken.value = nextColor;
  scheduleSave();
}

function toggleQuickTag(tag: string) {
  const list = parseDunhaoList(tagsText.value);
  const idx = list.indexOf(tag);
  if (idx >= 0) {
    list.splice(idx, 1);
  } else {
    list.push(tag);
  }
  tagsText.value = joinDunhaoList(list);
  scheduleSave();
}

function addSummaryField() {
  summaryFields.value.push({ label: "", value: "" });
}

function removeSummaryField(idx: number) {
  const removed = summaryFields.value[idx];
  const hadContent = Boolean(removed?.label.trim() || removed?.value.trim());
  summaryFields.value.splice(idx, 1);
  if (summaryFields.value.length === 0) {
    summaryFields.value.push({ label: "", value: "" });
  }
  if (hadContent) {
    scheduleSave();
  }
}

async function enterEditMode() {
  showIconPicker.value = false;
  isEditing.value = true;
  if (!name.value.trim()) {
    saveState.value = "need-name";
  } else if (saveState.value === "need-name") {
    saveState.value = dirty.value ? "dirty" : "saved";
  }
  await nextTick();
  autoResizeDetailTextarea();
}

async function enterPreviewMode() {
  showIconPicker.value = false;
  if (!name.value.trim()) {
    saveState.value = "need-name";
    return;
  }
  if (dirty.value || saveTimer !== null || inFlightSave) {
    const ok = await saveNow();
    if (!ok) return;
  }
  isEditing.value = false;
}

function openMoreMenu(event: MouseEvent) {
  showIconPicker.value = false;
  const targetId = activeEntityId.value;
  if (!targetId) return;
  const el = event.currentTarget as HTMLElement | null;
  ctxMenu.toggleNearElement(
    el,
    [
      {
        id: "entity-delete",
        label: "删除设定",
        icon: Trash2,
        danger: true,
        action: () => handleDelete(),
      },
    ],
    { align: "right", menuWidth: 168 },
  );
}

defineExpose({
  openMoreMenu,
});

async function handleDelete() {
  const targetId = activeEntityId.value;
  if (!targetId) return;
  const ok = await dialog.confirm({
    title: "移入回收站",
    message: `确定将设定「${name.value.trim() || "未命名设定"}」移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  clearSaveTimer();
  isDeleted = true;
  dirty.value = false;
  try {
    await ws.deleteEntity(targetId);
    emit("deleted");
  } catch (err) {
    isDeleted = false;
    ws.errorMessage = formatErrorMessage(err);
  }
}

function openAppearancesEntry() {
  const targetId = activeEntityId.value;
  if (!targetId) return;
  const title = name.value.trim() || "未命名设定";
  if (ui.isMobileViewport) {
    emit("open-appearances", { id: targetId, name: title });
  } else {
    showInlineAppearances.value = true;
  }
}

async function handleOpenAppearanceChapter(chapterId: string) {
  await ws.openChapterTab(chapterId);
}

onBeforeUnmount(() => {
  if (!isDeleted && (dirty.value || saveTimer !== null) && name.value.trim()) {
    void saveNow({ suppressEmitSaved: true });
  } else {
    clearSaveTimer();
  }
});
</script>

<template>
  <!-- Desktop Embedded Full-Book Appearances Subview -->
  <EntityAppearancesView
    v-if="showInlineAppearances && activeEntityId"
    :entity-id="activeEntityId"
    :entity-name="name || '设定'"
    @back="showInlineAppearances = false"
    @open-chapter="handleOpenAppearanceChapter"
  />

  <div v-else class="tab-editor-scroll" @click="showIconPicker = false">
    <div class="tab-editor-inner">
      <!-- Top Action Bar -->
      <div class="editor-head">
        <div class="head-title-block">
          <template v-if="isEditing">
            <div class="head-icon-badge" :class="`tone-${colorToken || 'character'}`">
              <component :is="resolveEntityIcon(icon)" :size="17" />
            </div>
            <h2>{{ activeEntityId ? name.trim() || "编辑设定" : "新建设定" }}</h2>
          </template>
          <span v-else class="preview-head-label">设定档案</span>
        </div>

        <div class="head-actions">
          <span v-if="isEditing" class="save-chip" :class="{ warn: saveState === 'need-name' }">
            {{ saveChipText }}
          </span>

          <button
            v-if="isEditing"
            type="button"
            class="btn-mode-toggle is-preview-btn"
            :disabled="!canPreview"
            :title="canPreview ? '保存并切换到预览' : '填写名称后可预览'"
            @click="enterPreviewMode"
          >
            <Eye :size="14" />
            <span>预览</span>
          </button>
          <button
            v-else
            type="button"
            class="btn-mode-toggle is-edit-btn"
            title="进入编辑模式"
            @click="enterEditMode"
          >
            <Pencil :size="14" />
            <span>编辑</span>
          </button>
        </div>
      </div>

      <!-- Read-Only Archive Preview Mode -->
      <template v-if="!isEditing">
        <section class="archive-hero">
          <div class="archive-icon-badge" :class="`tone-${colorToken || 'character'}`">
            <component :is="resolveEntityIcon(icon)" :size="24" />
          </div>

          <div class="archive-hero-body">
            <h1 class="archive-title">{{ name.trim() || "未命名设定" }}</h1>

            <p v-if="displayAliases.length > 0" class="archive-aliases">
              <span class="alias-label">别名</span>
              <span>{{ displayAliases.join(" · ") }}</span>
            </p>

            <div class="archive-meta-row">
              <span
                v-for="tag in displayTags"
                :key="tag"
                class="archive-tag-chip"
              >
                {{ tag }}
              </span>

              <span
                v-if="highlightEnabled"
                class="highlight-badge is-on"
                :class="`tone-${colorToken || 'character'}`"
              >
                <Sparkles :size="12" />
                <span>正文与大纲高亮已开启</span>
              </span>
              <span v-else class="highlight-badge is-off">
                <span>未开启高亮</span>
              </span>
            </div>
          </div>
        </section>

        <section v-if="displaySummaryFields.length > 0" class="archive-summary-card">
          <div
            v-for="(field, idx) in displaySummaryFields"
            :key="`${field.label}-${idx}`"
            class="summary-cell"
          >
            <span class="summary-label">{{ field.label || "字段" }}</span>
            <span class="summary-value">{{ field.value || "—" }}</span>
          </div>
        </section>

        <section class="archive-detail-section">
          <div class="archive-detail-head">详细设定</div>
          <div
            v-if="detailMarkdown.trim()"
            class="pk-markdown archive-markdown"
            v-html="renderedDetailHtml"
          />
          <p v-else class="archive-empty-hint">暂无详细设定</p>
        </section>
      </template>

      <!-- Edit Mode -->
      <template v-else>
        <!-- Clean Basic Information Card -->
        <section class="section-box">
          <div class="section-head">
            <span>基本信息</span>
          </div>

          <div class="name-icon-row">
            <div class="icon-picker-wrap" @click.stop>
              <span class="field-lbl">图标</span>
              <button
                type="button"
                class="icon-trigger-btn"
                :class="`tone-${colorToken || 'character'}`"
                title="选择设定图标与配色"
                @click="showIconPicker = !showIconPicker"
              >
                <component :is="resolveEntityIcon(icon)" :size="18" />
              </button>

              <div v-if="showIconPicker" class="icon-popover">
                <div class="pop-sub-title">选择图标</div>
                <div class="icon-grid">
                  <button
                    v-for="opt in ENTITY_ICON_OPTIONS"
                    :key="opt.id"
                    type="button"
                    class="icon-opt"
                    :class="{ active: icon === opt.id }"
                    :title="opt.label"
                    @click="selectIcon(opt.id)"
                  >
                    <component :is="opt.component" :size="16" />
                  </button>
                </div>
                <div class="pop-sub-title color-title">高亮色调</div>
                <div class="color-row">
                  <button
                    v-for="c in HIGHLIGHT_COLOR_OPTIONS"
                    :key="c.token"
                    type="button"
                    class="color-dot-btn"
                    :class="{ active: colorToken === c.token }"
                    :title="c.label"
                    @click="selectColor(c.token)"
                  >
                    <span class="c-dot" :style="{ background: c.swatch }" />
                    <span>{{ c.label }}</span>
                  </button>
                </div>
              </div>
            </div>

            <label class="field flex-1">
              <span>主设定名</span>
              <input
                v-model="name"
                type="text"
                placeholder="输入主设定名称"
                @input="scheduleSave"
              />
            </label>
          </div>

          <div class="meta-grid">
            <label class="field">
              <span>别名（多个用中文顿号「、」分隔）</span>
              <input
                v-model="aliasesText"
                type="text"
                placeholder="输入其他称呼或简称，多个用中文顿号「、」分隔"
                @input="scheduleSave"
              />
            </label>

            <label class="field">
              <span>标签（多个用中文顿号「、」分隔）</span>
              <input
                v-model="tagsText"
                type="text"
                placeholder="输入分组标签，多个用中文顿号「、」分隔"
                @input="scheduleSave"
              />
            </label>
          </div>

          <!-- Existing Book Tags Quick Selector -->
          <div v-if="availableBookTags.length > 0" class="quick-tags-row">
            <span class="qt-label">已有标签：</span>
            <button
              v-for="t in availableBookTags"
              :key="t"
              type="button"
              class="qt-chip"
              :class="{ active: parsedCurrentTags.has(t) }"
              @click="toggleQuickTag(t)"
            >
              {{ t }}
            </button>
          </div>

          <label class="check-field">
            <input v-model="highlightEnabled" type="checkbox" @change="scheduleSave" />
            <span>在正文和大纲中高亮</span>
          </label>
        </section>

        <!-- Hover Card Summary Fields -->
        <section class="section-box">
          <div class="section-head">
            <span>悬浮卡摘要字段</span>
            <button type="button" class="btn-text" @click="addSummaryField">
              <Plus :size="13" />
              <span>添加字段</span>
            </button>
          </div>
          <div class="kv-list">
            <div v-for="(field, idx) in summaryFields" :key="idx" class="kv-row">
              <input
                v-model="field.label"
                class="kv-k"
                type="text"
                placeholder="字段名"
                @input="scheduleSave"
              />
              <input
                v-model="field.value"
                class="kv-v"
                type="text"
                placeholder="内容摘要"
                @input="scheduleSave"
              />
              <button type="button" class="kv-del" title="移除字段" @click="removeSummaryField(idx)">
                <X :size="13" />
              </button>
            </div>
          </div>
        </section>

        <!-- Detail Markdown Editor -->
        <section class="section-box">
          <div class="section-head">
            <span>详细设定（支持 Markdown）</span>
          </div>

          <textarea
            ref="detailTextareaRef"
            v-model="detailMarkdown"
            class="detail-area"
            placeholder="使用 Markdown 撰写详细设定内容……"
            @input="
              autoResizeDetailTextarea();
              scheduleSave();
            "
          />
        </section>
      </template>

      <!-- Lazy Entry for Full-Book Appearances -->
      <button
        v-if="activeEntityId"
        type="button"
        class="entry-card-btn"
        @click="openAppearancesEntry"
      >
        <div class="entry-left">
          <Search :size="15" class="entry-icon" />
          <div class="entry-texts">
            <strong>全书出场章节</strong>
            <span>查看该设定在全书正文中的所有出场记录</span>
          </div>
        </div>
        <ChevronRight :size="16" class="entry-arrow" />
      </button>
    </div>
  </div>
</template>

<style scoped>
.tab-editor-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  padding: 22px 32px 64px;
}

.tab-editor-inner {
  max-width: 780px;
  margin: 0 auto;
  display: flex;
  flex-direction: column;
  gap: 16px;
}

.editor-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding-bottom: 12px;
  border-bottom: 1px solid var(--border-subtle);
}

.head-title-block {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.preview-head-label {
  font-size: 13px;
  font-weight: 600;
  color: var(--text-muted);
  letter-spacing: 0.02em;
}

.head-icon-badge {
  width: 32px;
  height: 32px;
  border-radius: 8px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: var(--entity-character-bg);
  color: var(--accent);
  flex-shrink: 0;
}

.editor-head h2 {
  margin: 0;
  font-size: 18px;
  font-weight: 700;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.head-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}

.save-chip {
  font-size: 12px;
  color: var(--text-muted);
  white-space: nowrap;
}

.save-chip.warn {
  color: var(--status-warn);
}

.btn-mode-toggle {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 30px;
  padding: 0 12px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  font-weight: 500;
  transition: background var(--transition-fast), border-color var(--transition-fast), color var(--transition-fast);
}

.btn-mode-toggle.is-edit-btn {
  background: var(--accent);
  color: #fff;
}

.btn-mode-toggle.is-edit-btn:hover {
  background: var(--accent-hover);
}

.btn-mode-toggle.is-preview-btn {
  background: var(--bg-elevated);
  border: 1px solid var(--border-strong);
  color: var(--text-primary);
}

.btn-mode-toggle.is-preview-btn:hover:not(:disabled) {
  background: var(--bg-hover);
  border-color: var(--accent);
  color: var(--accent);
}

.btn-mode-toggle:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.more-menu-btn {
  width: 30px;
  height: 30px;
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

/* Color tone helpers adapted to light / paper / dark themes */
.tone-character {
  background: var(--entity-character-bg);
  color: var(--accent);
}

.tone-location {
  background: var(--entity-location-bg);
  color: #0284c7;
}

.tone-faction {
  background: var(--entity-faction-bg);
  color: #059669;
}

.tone-artifact {
  background: var(--entity-artifact-bg);
  color: #d97706;
}

:global([data-theme="dark"]) .tone-location {
  color: #38bdf8;
}

:global([data-theme="dark"]) .tone-faction {
  color: #34d399;
}

:global([data-theme="dark"]) .tone-artifact {
  color: #fbbf24;
}

/* Read-Only Archive Preview */
.archive-hero {
  display: flex;
  align-items: flex-start;
  gap: 16px;
  padding: 6px 2px 4px;
}

.archive-icon-badge {
  width: 48px;
  height: 48px;
  border-radius: 13px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  border: 1px solid var(--border-subtle);
}

.archive-icon-badge.tone-character {
  border-color: var(--entity-character-line);
}

.archive-icon-badge.tone-location {
  border-color: var(--entity-location-line);
}

.archive-icon-badge.tone-faction {
  border-color: var(--entity-faction-line);
}

.archive-icon-badge.tone-artifact {
  border-color: var(--entity-artifact-line);
}

.archive-hero-body {
  flex: 1;
  min-width: 0;
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.archive-title {
  margin: 0;
  font-size: 23px;
  font-weight: 700;
  line-height: 1.25;
  color: var(--text-primary);
  word-break: break-word;
}

.archive-aliases {
  margin: 0;
  font-size: 13.5px;
  line-height: 1.5;
  color: var(--text-secondary);
  word-break: break-word;
}

.alias-label {
  color: var(--text-muted);
  margin-right: 8px;
  font-size: 12.5px;
}

.archive-meta-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 7px;
  margin-top: 2px;
}

.archive-tag-chip {
  display: inline-flex;
  align-items: center;
  padding: 2px 10px;
  border-radius: 999px;
  font-size: 12px;
  color: var(--text-secondary);
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
}

.highlight-badge {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 2px 9px;
  border-radius: 999px;
  font-size: 11.5px;
  font-weight: 500;
}

.highlight-badge.is-on {
  border: 1px solid transparent;
}

.highlight-badge.is-off {
  background: var(--bg-subtle);
  color: var(--text-muted);
}

.archive-summary-card {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px 24px;
  padding: 15px 18px;
  border-radius: var(--radius-md);
  background: var(--bg-subtle);
  border: 1px solid var(--border-subtle);
}

.summary-cell {
  display: flex;
  flex-direction: column;
  gap: 3px;
  min-width: 0;
}

.summary-label {
  font-size: 12px;
  color: var(--text-muted);
}

.summary-value {
  font-size: 14px;
  font-weight: 500;
  line-height: 1.5;
  color: var(--text-primary);
  word-break: break-word;
}

.archive-detail-section {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding-top: 16px;
  border-top: 1px solid var(--border-subtle);
}

.archive-detail-head {
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-muted);
  letter-spacing: 0.02em;
}

.archive-markdown {
  font-family: var(--editor-font-family);
  font-size: 15px;
  line-height: 1.85;
  color: var(--text-primary);
}

.archive-empty-hint {
  margin: 0;
  padding: 10px 0 6px;
  font-size: 13.5px;
  color: var(--text-muted);
}

/* Edit Mode Cards */
.section-box {
  display: flex;
  flex-direction: column;
  gap: 12px;
  padding: 15px 16px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-subtle);
  background: var(--bg-elevated);
}

.section-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12.5px;
  font-weight: 600;
  color: var(--text-secondary);
}

.name-icon-row {
  display: flex;
  align-items: flex-end;
  gap: 12px;
}

.icon-picker-wrap {
  position: relative;
  display: flex;
  flex-direction: column;
  gap: 5px;
  flex-shrink: 0;
}

.field-lbl {
  font-size: 12px;
  color: var(--text-secondary);
}

.icon-trigger-btn {
  width: 38px;
  height: 36px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

.icon-trigger-btn:hover {
  border-color: var(--accent);
}

.icon-popover {
  position: absolute;
  top: 66px;
  left: 0;
  z-index: 60;
  width: 268px;
  padding: 12px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-popover);
}

.pop-sub-title {
  font-size: 11.5px;
  font-weight: 600;
  color: var(--text-muted);
  margin-bottom: 8px;
}

.color-title {
  margin-top: 10px;
}

.icon-grid {
  display: grid;
  grid-template-columns: repeat(6, minmax(0, 1fr));
  gap: 5px;
}

.icon-opt {
  height: 34px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-secondary);
  border: 1px solid transparent;
}

.icon-opt:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.icon-opt.active {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
}

.color-row {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
}

.color-dot-btn {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 4px 8px;
  border-radius: 999px;
  font-size: 11.5px;
  color: var(--text-secondary);
  border: 1px solid var(--border-subtle);
  background: var(--bg-canvas);
}

.color-dot-btn.active {
  border-color: var(--accent);
  background: var(--accent-soft);
  color: var(--text-primary);
  font-weight: 500;
}

.c-dot {
  width: 9px;
  height: 9px;
  border-radius: 50%;
}

.flex-1 {
  flex: 1;
  min-width: 0;
}

.meta-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 12px 14px;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12px;
  color: var(--text-secondary);
}

.field input[type="text"] {
  height: 36px;
  padding: 0 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13.5px;
}

.field input[type="text"]:focus {
  outline: none;
  border-color: var(--accent);
}

.quick-tags-row {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 6px;
}

.qt-label {
  font-size: 11.5px;
  color: var(--text-muted);
}

.qt-chip {
  padding: 2px 8px;
  border-radius: 999px;
  font-size: 11.5px;
  background: var(--bg-subtle);
  color: var(--text-secondary);
  border: 1px solid transparent;
}

.qt-chip:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.qt-chip.active {
  background: var(--accent-soft);
  border-color: var(--accent);
  color: var(--accent);
  font-weight: 600;
}

.check-field {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  font-size: 13px;
  color: var(--text-primary);
  cursor: pointer;
  width: fit-content;
}

.btn-text {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
  color: var(--accent);
  padding: 3px 6px;
  border-radius: var(--radius-sm);
}

.btn-text:hover {
  background: var(--accent-soft);
}

.kv-list {
  display: flex;
  flex-direction: column;
  gap: 7px;
}

.kv-row {
  display: flex;
  gap: 8px;
  align-items: center;
}

.kv-k {
  width: 130px;
  padding: 7px 9px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  font-size: 12.5px;
  color: var(--text-primary);
}

.kv-v {
  flex: 1;
  min-width: 0;
  padding: 7px 9px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  font-size: 12.5px;
  color: var(--text-primary);
}

.kv-del {
  width: 26px;
  height: 26px;
  border-radius: var(--radius-sm);
  display: inline-flex;
  align-items: center;
  justify-content: center;
  color: var(--text-muted);
}

.kv-del:hover {
  background: var(--bg-hover);
  color: var(--status-danger);
}

.detail-area {
  width: 100%;
  min-height: 140px;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 14px;
  line-height: 1.75;
  resize: none;
  overflow: hidden;
}

.detail-area:focus {
  outline: none;
  border-color: var(--accent);
}

/* Safe Markdown Rendering */
.pk-markdown {
  font-size: 14px;
  line-height: 1.75;
  color: var(--text-primary);
  word-break: break-word;
}

.pk-markdown :deep(h1),
.pk-markdown :deep(h2),
.pk-markdown :deep(h3),
.pk-markdown :deep(h4) {
  margin: 0.9em 0 0.45em;
  font-weight: 700;
  line-height: 1.35;
  color: var(--text-primary);
}

.pk-markdown :deep(h1:first-child),
.pk-markdown :deep(h2:first-child),
.pk-markdown :deep(h3:first-child),
.pk-markdown :deep(p:first-child) {
  margin-top: 0;
}

.pk-markdown :deep(h1) {
  font-size: 1.35em;
  border-bottom: 1px solid var(--border-subtle);
  padding-bottom: 4px;
}

.pk-markdown :deep(h2) {
  font-size: 1.18em;
}

.pk-markdown :deep(h3) {
  font-size: 1.05em;
}

.pk-markdown :deep(p) {
  margin: 0.55em 0;
}

.pk-markdown :deep(ul),
.pk-markdown :deep(ol) {
  margin: 0.55em 0;
  padding-left: 1.5em;
}

.pk-markdown :deep(blockquote) {
  margin: 0.65em 0;
  padding: 6px 12px;
  border-left: 3px solid var(--accent);
  background: var(--bg-subtle);
  color: var(--text-secondary);
  border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
}

.pk-markdown :deep(code) {
  font-family: var(--font-mono);
  font-size: 0.9em;
  padding: 1px 5px;
  border-radius: 4px;
  background: var(--bg-subtle);
}

.pk-markdown :deep(pre) {
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  background: var(--bg-subtle);
  overflow-x: auto;
}

.pk-markdown :deep(pre code) {
  padding: 0;
  background: transparent;
}

.pk-markdown :deep(hr) {
  border: none;
  border-top: 1px solid var(--border-subtle);
  margin: 14px 0;
}

.pk-markdown :deep(table) {
  width: 100%;
  border-collapse: collapse;
  margin: 8px 0;
  font-size: 13px;
}

.pk-markdown :deep(th),
.pk-markdown :deep(td) {
  border: 1px solid var(--border-subtle);
  padding: 6px 9px;
  text-align: left;
}

.pk-markdown :deep(th) {
  background: var(--bg-subtle);
  font-weight: 600;
}

/* Appearances Entry Card */
.entry-card-btn {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin-top: 4px;
  padding: 13px 16px;
  border-radius: var(--radius-md);
  border: 1px solid var(--border-subtle);
  background: var(--bg-elevated);
  text-align: left;
  transition: border-color var(--transition-fast), background var(--transition-fast);
}

.entry-card-btn:hover {
  border-color: var(--accent);
  background: var(--bg-hover);
}

.entry-left {
  display: flex;
  align-items: center;
  gap: 10px;
  min-width: 0;
}

.entry-icon {
  color: var(--accent);
  flex-shrink: 0;
}

.entry-texts {
  display: flex;
  flex-direction: column;
  gap: 2px;
  min-width: 0;
}

.entry-texts strong {
  font-size: 13.5px;
  color: var(--text-primary);
}

.entry-texts span {
  font-size: 12px;
  color: var(--text-muted);
}

.entry-arrow {
  color: var(--text-muted);
  flex-shrink: 0;
}

@media (max-width: 767px) {
  .tab-editor-scroll {
    padding: 14px 16px 36px;
  }

  .archive-hero {
    gap: 12px;
  }

  .archive-icon-badge {
    width: 44px;
    height: 44px;
    border-radius: 12px;
  }

  .archive-title {
    font-size: 20px;
  }

  .archive-summary-card {
    grid-template-columns: 1fr;
    gap: 10px;
    padding: 13px 14px;
  }

  .summary-cell {
    display: grid;
    grid-template-columns: minmax(68px, 30%) minmax(0, 1fr);
    align-items: baseline;
    gap: 10px;
  }

  .meta-grid {
    grid-template-columns: 1fr;
  }

  .kv-k {
    width: 96px;
    min-width: 0;
  }
}
</style>
