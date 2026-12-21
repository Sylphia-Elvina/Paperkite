<script setup lang="ts">
import { computed, nextTick, ref, watch } from "vue";
import {
  ChevronRight,
  Eye,
  Pencil,
  Plus,
  Save,
  Search,
  Trash2,
  X,
} from "@lucide/vue";
import EntityAppearancesView from "@/components/workspace/EntityAppearancesView.vue";
import { useDialogStore } from "@/stores/dialog";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { SummaryField } from "@/types/models";
import {
  ENTITY_ICON_OPTIONS,
  HIGHLIGHT_COLOR_OPTIONS,
  resolveEntityIcon,
} from "@/utils/entityIcons";
import { renderSafeMarkdown } from "@/utils/markdown";
import { computeOrderedTags, joinDunhaoList, parseDunhaoList } from "@/utils/tags";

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

const name = ref("");
const icon = ref("sparkles");
const aliasesText = ref("");
const tagsText = ref("");
const highlightEnabled = ref(true);
const colorToken = ref("character");
const summaryFields = ref<SummaryField[]>([{ label: "", value: "" }]);
const detailMarkdown = ref("");
const saving = ref(false);

const showIconPicker = ref(false);
const isEditingMarkdown = ref(false);
const showInlineAppearances = ref(false);
const detailTextareaRef = ref<HTMLTextAreaElement | null>(null);

const availableBookTags = computed(() =>
  computeOrderedTags(ws.entities, ws.currentBook?.entityTagOrder ?? []).map((t) => t.name),
);

const parsedCurrentTags = computed(() => new Set(parseDunhaoList(tagsText.value)));

const renderedDetailHtml = computed(() => renderSafeMarkdown(detailMarkdown.value));

function autoResizeDetailTextarea() {
  const el = detailTextareaRef.value;
  if (!el) return;
  el.style.height = "auto";
  el.style.height = `${Math.max(120, el.scrollHeight)}px`;
}

async function enterMarkdownEdit() {
  isEditingMarkdown.value = true;
  await nextTick();
  autoResizeDetailTextarea();
  detailTextareaRef.value?.focus();
}

function hydrate() {
  showIconPicker.value = false;
  showInlineAppearances.value = false;

  if (props.entityId === "new") {
    name.value = "";
    icon.value = "sparkles";
    aliasesText.value = "";
    tagsText.value = "";
    highlightEnabled.value = true;
    colorToken.value = "character";
    summaryFields.value = [{ label: "", value: "" }];
    detailMarkdown.value = "";
    isEditingMarkdown.value = true;
    void nextTick(() => autoResizeDetailTextarea());
    return;
  }

  const card = ws.entityById.get(props.entityId);
  if (!card) return;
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
  isEditingMarkdown.value = false;
}

watch(
  () => [props.entityId, ws.entities.length] as const,
  () => hydrate(),
  { immediate: true },
);

watch(detailMarkdown, () => {
  if (isEditingMarkdown.value) {
    void nextTick(() => autoResizeDetailTextarea());
  }
});

function toggleQuickTag(tag: string) {
  const list = parseDunhaoList(tagsText.value);
  const idx = list.indexOf(tag);
  if (idx >= 0) {
    list.splice(idx, 1);
  } else {
    list.push(tag);
  }
  tagsText.value = joinDunhaoList(list);
}

function addSummaryField() {
  summaryFields.value.push({ label: "", value: "" });
}

function removeSummaryField(idx: number) {
  summaryFields.value.splice(idx, 1);
  if (summaryFields.value.length === 0) {
    summaryFields.value.push({ label: "", value: "" });
  }
}

async function handleSave() {
  const trimmedName = name.value.trim();
  if (!trimmedName || saving.value) return;
  saving.value = true;
  try {
    const aliases = parseDunhaoList(aliasesText.value);
    const tags = parseDunhaoList(tagsText.value);
    const cleanFields = summaryFields.value
      .map((f) => ({ label: f.label.trim(), value: f.value.trim() }))
      .filter((f) => f.label || f.value);

    const saved = await ws.saveEntity({
      id: props.entityId === "new" ? null : props.entityId,
      name: trimmedName,
      icon: icon.value || "sparkles",
      aliases,
      highlightEnabled: highlightEnabled.value,
      colorToken: colorToken.value,
      summaryFields: cleanFields,
      detailMarkdown: detailMarkdown.value,
      tags,
    });
    if (saved) {
      isEditingMarkdown.value = false;
      emit("saved", saved.id);
    }
  } finally {
    saving.value = false;
  }
}

async function handleDelete() {
  if (props.entityId === "new") return;
  const ok = await dialog.confirm({
    title: "移入回收站",
    message: `确定将设定「${name.value}」移入回收站吗？`,
    confirmText: "移入回收站",
    danger: true,
  });
  if (!ok) return;
  await ws.deleteEntity(props.entityId);
  emit("deleted");
}

function openAppearancesEntry() {
  if (props.entityId === "new") return;
  const title = name.value.trim() || "未命名设定";
  if (ui.isMobileViewport) {
    emit("open-appearances", { id: props.entityId, name: title });
  } else {
    showInlineAppearances.value = true;
  }
}

async function handleOpenAppearanceChapter(chapterId: string) {
  await ws.openChapterTab(chapterId);
}
</script>

<template>
  <!-- Desktop Embedded Full-Book Appearances Subview -->
  <EntityAppearancesView
    v-if="showInlineAppearances && entityId !== 'new'"
    :entity-id="entityId"
    :entity-name="name || '设定'"
    @back="showInlineAppearances = false"
    @open-chapter="handleOpenAppearanceChapter"
  />

  <div v-else class="tab-editor-scroll" @click="showIconPicker = false">
    <div class="tab-editor-inner">
      <!-- Top Action Bar -->
      <div class="editor-head">
        <div class="head-title-block">
          <div class="head-icon-badge" :class="`tone-${colorToken || 'character'}`">
            <component :is="resolveEntityIcon(icon)" :size="17" />
          </div>
          <h2>{{ entityId === "new" ? "新建设定" : name.trim() || "编辑设定" }}</h2>
        </div>

        <div class="head-actions">
          <button
            v-if="entityId !== 'new'"
            class="btn-danger-ghost"
            title="移入回收站"
            @click="handleDelete"
          >
            <Trash2 :size="14" />
            <span>删除</span>
          </button>
          <button class="btn-primary" :disabled="!name.trim() || saving" @click="handleSave">
            <Save :size="14" />
            <span>{{ saving ? "保存中…" : "保存设定" }}</span>
          </button>
        </div>
      </div>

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
                  @click="icon = opt.id"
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
                  @click="colorToken = c.token"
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
            />
          </label>
        </div>

        <div class="meta-grid">
          <label class="field">
            <span>别名（多个用中文顿号「、」分隔）</span>
            <input v-model="aliasesText" type="text" placeholder="输入其他称呼或简称，多个用中文顿号「、」分隔" />
          </label>

          <label class="field">
            <span>标签（多个用中文顿号「、」分隔）</span>
            <input v-model="tagsText" type="text" placeholder="输入分组标签，多个用中文顿号「、」分隔" />
          </label>
        </div>

        <!-- Existing Book Tags Quick Selector (vertical wrap, no horizontal scroll, no #) -->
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
          <input v-model="highlightEnabled" type="checkbox" />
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
            <input v-model="field.label" class="kv-k" type="text" placeholder="字段名" />
            <input v-model="field.value" class="kv-v" type="text" placeholder="内容摘要" />
            <button type="button" class="kv-del" title="移除字段" @click="removeSummaryField(idx)">
              <X :size="13" />
            </button>
          </div>
        </div>
      </section>

      <!-- Detail Markdown (Default Rendered View + Auto-Growing Edit Mode) -->
      <section class="section-box">
        <div class="section-head">
          <span>详细设定（支持 Markdown）</span>
          <button
            v-if="isEditingMarkdown"
            type="button"
            class="btn-text"
            @click="isEditingMarkdown = false"
          >
            <Eye :size="13" />
            <span>预览</span>
          </button>
          <button v-else type="button" class="btn-text" @click="enterMarkdownEdit">
            <Pencil :size="13" />
            <span>编辑</span>
          </button>
        </div>

        <textarea
          v-if="isEditingMarkdown"
          ref="detailTextareaRef"
          v-model="detailMarkdown"
          class="detail-area"
          placeholder="使用 Markdown 撰写详细设定内容……"
          @input="autoResizeDetailTextarea"
        />

        <div
          v-else
          class="detail-preview"
          title="点击进入编辑"
          @click="enterMarkdownEdit"
        >
          <div
            v-if="detailMarkdown.trim()"
            class="pk-markdown"
            v-html="renderedDetailHtml"
          />
          <div v-else class="detail-empty-hint">
            暂无详细设定内容，点击此处开始使用 Markdown 撰写……
          </div>
        </div>
      </section>

      <!-- Lazy Entry for Full-Book Appearances -->
      <button
        v-if="entityId !== 'new'"
        type="button"
        class="entry-card-btn"
        @click="openAppearancesEntry"
      >
        <div class="entry-left">
          <Search :size="15" class="entry-icon" />
          <div class="entry-texts">
            <strong>全书出场章节</strong>
            <span>点击进入并扫描该设定在全书正文中的所有出场记录</span>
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

.head-icon-badge {
  width: 32px;
  height: 32px;
  border-radius: 8px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: var(--accent-soft);
  color: var(--accent);
  flex-shrink: 0;
}

.head-icon-badge.tone-location {
  background: var(--entity-location-bg);
  color: #0284c7;
}

.head-icon-badge.tone-faction {
  background: var(--entity-faction-bg);
  color: #059669;
}

.head-icon-badge.tone-artifact {
  background: var(--entity-artifact-bg);
  color: #d97706;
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

.btn-primary,
.btn-danger-ghost {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 6px 13px;
  border-radius: var(--radius-sm);
  font-size: 12.5px;
  font-weight: 500;
}

.btn-primary {
  background: var(--accent);
  color: #fff;
}

.btn-primary:hover:not(:disabled) {
  background: var(--accent-hover);
}

.btn-primary:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.btn-danger-ghost {
  color: var(--status-danger);
}

.btn-danger-ghost:hover {
  background: rgba(220, 38, 38, 0.1);
}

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
  background: var(--bg-canvas);
  color: var(--accent);
  display: inline-flex;
  align-items: center;
  justify-content: center;
}

.icon-trigger-btn.tone-location {
  color: #0284c7;
}

.icon-trigger-btn.tone-faction {
  color: #059669;
}

.icon-trigger-btn.tone-artifact {
  color: #d97706;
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
  min-height: 120px;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13.5px;
  line-height: 1.75;
  resize: none;
  overflow: hidden;
}

.detail-area:focus {
  outline: none;
  border-color: var(--accent);
}

.detail-preview {
  min-height: 88px;
  padding: 10px 12px;
  border-radius: var(--radius-sm);
  border: 1px dashed transparent;
  background: var(--bg-canvas);
  cursor: text;
  transition: border-color var(--transition-fast);
}

.detail-preview:hover {
  border-color: var(--border-strong);
}

.detail-empty-hint {
  font-size: 13px;
  color: var(--text-muted);
  padding: 12px 0;
}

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
  margin: 0.5em 0;
}

.pk-markdown :deep(ul),
.pk-markdown :deep(ol) {
  margin: 0.5em 0;
  padding-left: 1.5em;
}

.pk-markdown :deep(blockquote) {
  margin: 0.6em 0;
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
  margin: 12px 0;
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

.entry-card-btn {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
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
    padding: 14px 14px 36px;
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
