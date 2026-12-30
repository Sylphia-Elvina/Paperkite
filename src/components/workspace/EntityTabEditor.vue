<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { ChevronRight, Eye, History, Pencil, Search, Trash2, Upload } from "@lucide/vue";
import AppStateNotice from "@/components/common/AppStateNotice.vue";
import EntityAppearancesView from "@/components/workspace/EntityAppearancesView.vue";
import EntityArchivePreview from "@/components/workspace/entity/EntityArchivePreview.vue";
import EntityEditForm from "@/components/workspace/entity/EntityEditForm.vue";
import { useAutoSaveController } from "@/composables/useAutoSaveController";
import { useContextMenuStore, type ContextMenuEntry } from "@/stores/contextMenu";
import { useDialogStore } from "@/stores/dialog";
import { useModalLauncherStore } from "@/stores/modalLauncher";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import type { EntityCard, SnapshotModalRequest, SummaryField } from "@/types/models";
import { entityCardToSnapshotJson } from "@/utils/entitySnapshot";
import { formatErrorMessage } from "@/utils/error";
import { computeOrderedTags } from "@/utils/tags";

const props = withDefaults(
  defineProps<{
    entityId: string;
    readonly?: boolean;
  }>(),
  {
    readonly: false,
  },
);

const emit = defineEmits<{
  (e: "saved", id: string): void;
  (e: "deleted"): void;
  (e: "open-appearances", payload: { id: string; name: string }): void;
  (e: "open-snapshots", request: SnapshotModalRequest): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();
const dialog = useDialogStore();
const ctxMenu = useContextMenuStore();
const launcher = useModalLauncherStore();

const activeEntityId = ref<string | null>(null);
const isEditing = ref(false);
const notFound = ref(false);

const name = ref("");
const icon = ref("sparkles");
const aliases = ref<string[]>([]);
const tags = ref<string[]>([]);
const highlightEnabled = ref(true);
const colorToken = ref("character");
const summaryFields = ref<SummaryField[]>([{ label: "", value: "" }]);
const detailMarkdown = ref("");

const showInlineAppearances = ref(false);
const editFormRef = ref<InstanceType<typeof EntityEditForm> | null>(null);

let lastHydratedUpdatedAt = "";
let hasHydratedCurrent = false;
let isDeleted = false;
let loadedWasWritable = !props.readonly;
let loadedExtensions: Record<string, unknown> = {};
let switchSeq = 0;
let suppressEmitSavedDepth = 0;
let unregisterFlusher: (() => void) | null = null;

const availableBookTags = computed(() =>
  computeOrderedTags(ws.entities, ws.currentBook?.entityTagOrder ?? []).map((t) => t.name),
);

function hasSubstantialContent(): boolean {
  if (name.value.trim()) return true;
  if (aliases.value.some((a) => a.trim().length > 0)) return true;
  if (tags.value.some((t) => t.trim().length > 0)) return true;
  if (summaryFields.value.some((f) => f.label.trim().length > 0 || f.value.trim().length > 0)) {
    return true;
  }
  if (detailMarkdown.value.trim().length > 0) return true;
  return false;
}

const saver = useAutoSaveController({
  delayMs: () => ui.autoSaveDelayMs,
  canSave: () => Boolean(loadedWasWritable && !notFound.value && ws.currentBook && !isDeleted && name.value.trim()),
  capture: () => ({
    wasNew: activeEntityId.value === null,
    payload: {
      id: activeEntityId.value,
      name: name.value.trim(),
      icon: icon.value || "sparkles",
      aliases: [...aliases.value],
      highlightEnabled: highlightEnabled.value,
      colorToken: colorToken.value,
      summaryFields: summaryFields.value
        .map((f) => ({ label: f.label.trim(), value: f.value.trim() }))
        .filter((f) => f.label || f.value),
      detailMarkdown: detailMarkdown.value,
      tags: [...tags.value],
      extensions: { ...loadedExtensions },
    },
  }),
  persist: async (snap) => {
    const saved = await ws.saveEntity(snap.payload, { silent: true });
    if (isDeleted) return;
    if (saved) {
      activeEntityId.value = saved.id;
      lastHydratedUpdatedAt = saved.updatedAt;
      hasHydratedCurrent = true;
      if (suppressEmitSavedDepth === 0 && (snap.wasNew || props.entityId === "new")) {
        emit("saved", saved.id);
      }
    }
  },
  onError: (err) => {
    ws.errorMessage = formatErrorMessage(err);
  },
});

function applyCardToForm(card: EntityCard) {
  name.value = card.name;
  icon.value = card.icon || "sparkles";
  aliases.value = [...card.aliases];
  tags.value = [...card.tags];
  highlightEnabled.value = card.highlightEnabled;
  colorToken.value = card.colorToken || "character";
  summaryFields.value =
    card.summaryFields.length > 0
      ? card.summaryFields.map((f) => ({ ...f }))
      : [{ label: "", value: "" }];
  detailMarkdown.value = card.detailMarkdown;
  loadedExtensions = card.extensions ? { ...card.extensions } : {};
  lastHydratedUpdatedAt = card.updatedAt;
  hasHydratedCurrent = true;
}

function hydrateForTargetId(targetId: string) {
  editFormRef.value?.closeIconPicker();
  showInlineAppearances.value = false;
  isDeleted = false;
  saver.reset("saved");
  hasHydratedCurrent = false;
  lastHydratedUpdatedAt = "";
  loadedExtensions = {};

  if (targetId === "new") {
    notFound.value = false;
    activeEntityId.value = null;
    isEditing.value = !props.readonly;
    name.value = "";
    icon.value = "sparkles";
    aliases.value = [];
    tags.value = [];
    highlightEnabled.value = true;
    colorToken.value = "character";
    summaryFields.value = [{ label: "", value: "" }];
    detailMarkdown.value = "";
    hasHydratedCurrent = true;
  } else {
    const card = ws.entityById.get(targetId);
    if (card) {
      notFound.value = false;
      activeEntityId.value = card.id;
      isEditing.value = !props.readonly && ui.consumePendingEditEntity(targetId);
      applyCardToForm(card);
    } else {
      notFound.value = true;
      activeEntityId.value = null;
      isEditing.value = false;
      name.value = "";
      icon.value = "sparkles";
      aliases.value = [];
      tags.value = [];
      highlightEnabled.value = true;
      colorToken.value = "character";
      summaryFields.value = [{ label: "", value: "" }];
      detailMarkdown.value = "";
      hasHydratedCurrent = true;
    }
  }

  if (isEditing.value) {
    void nextTick(() => editFormRef.value?.autoResizeDetailTextarea());
  }
}

async function saveNow(options?: {
  suppressEmitSaved?: boolean;
  notifyEmptyName?: boolean;
}): Promise<boolean> {
  if (!loadedWasWritable || notFound.value || !ws.currentBook || isDeleted) return true;
  if (!saver.hasPending()) return true;

  if (!name.value.trim()) {
    if (activeEntityId.value === null && !hasSubstantialContent()) {
      saver.reset("saved");
      return true;
    }
    if (options?.notifyEmptyName !== false) {
      ws.showToast("设定名称不能为空");
      editFormRef.value?.focusNameInput();
    }
    return false;
  }

  if (options?.suppressEmitSaved) suppressEmitSavedDepth += 1;
  try {
    return await saver.flush();
  } finally {
    if (options?.suppressEmitSaved) suppressEmitSavedDepth -= 1;
  }
}

function scheduleSave() {
  if (props.readonly || notFound.value || isDeleted) return;
  saver.markDirty();
}

watch(
  () => props.entityId,
  async (newId, oldId) => {
    if (oldId === undefined) {
      hydrateForTargetId(newId);
      return;
    }

    if (newId === activeEntityId.value) {
      return;
    }

    const seq = ++switchSeq;
    if (!isDeleted && saver.hasPending()) {
      const ok = await saveNow({ suppressEmitSaved: true });
      if (seq !== switchSeq) return;
      if (newId === activeEntityId.value) return;
      if (!ok) return;
    } else {
      saver.cancel();
    }

    hydrateForTargetId(newId);
  },
  { immediate: true },
);

watch(
  () =>
    notFound.value && props.entityId !== "new"
      ? (ws.entityById.get(props.entityId) ?? null)
      : null,
  (recovered) => {
    if (recovered && notFound.value) {
      hydrateForTargetId(props.entityId);
    }
  },
);

watch(
  () => launcher.entityRestoredVersion,
  () => {
    if (!activeEntityId.value) return;
    const isTargeted = launcher.lastRestoredEntityId === activeEntityId.value;
    const isBroadcast = launcher.lastRestoredEntityId === "*";
    if (!isTargeted && !isBroadcast) return;
    if (isBroadcast && (saver.saveState.value !== "saved" || saver.hasPending())) return;
    const card = ws.entityById.get(activeEntityId.value);
    if (!card) return;
    saver.reset("saved");
    applyCardToForm(card);
  },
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
    if (saver.saveState.value !== "saved" || saver.hasPending()) return;
    if (hasHydratedCurrent && updatedAt === lastHydratedUpdatedAt) return;
    const card = ws.entityById.get(activeEntityId.value);
    if (card) {
      applyCardToForm(card);
    }
  },
);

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
  if (props.readonly || notFound.value) return;
  editFormRef.value?.closeIconPicker();
  isEditing.value = true;
  await nextTick();
  editFormRef.value?.autoResizeDetailTextarea();
}

async function enterPreviewMode() {
  editFormRef.value?.closeIconPicker();
  if (!name.value.trim()) {
    ws.showToast("设定名称不能为空");
    editFormRef.value?.focusNameInput();
    return;
  }
  if (saver.hasPending()) {
    const ok = await saveNow();
    if (!ok) return;
  }
  isEditing.value = false;
}

function handleBackdropClick() {
  editFormRef.value?.closeIconPicker();
}

async function buildSnapshotRequest(): Promise<SnapshotModalRequest | null> {
  if (!ws.currentBook) return null;
  if (props.readonly) {
    const ok = await ws.flushPendingSaves();
    if (!ok) return null;
  } else if (saver.hasPending() || !activeEntityId.value) {
    const ok = await saveNow();
    if (!ok) return null;
  }
  const targetId = activeEntityId.value;
  if (!targetId) {
    ws.showToast("请先输入设定名称保存后再查看历史快照");
    return null;
  }
  const bookId = ws.currentBook.id;
  const currentCard = ws.entities.find((e) => e.id === targetId);
  if (props.readonly && currentCard) {
    applyCardToForm(currentCard);
  }
  const currentContent = entityCardToSnapshotJson({
    name: name.value.trim(),
    icon: icon.value || "sparkles",
    aliases: [...aliases.value],
    highlightEnabled: highlightEnabled.value,
    colorToken: colorToken.value,
    summaryFields: summaryFields.value
      .map((f) => ({ label: f.label.trim(), value: f.value.trim() }))
      .filter((f) => f.label || f.value),
    detailMarkdown: detailMarkdown.value,
    tags: [...tags.value],
    extensions: currentCard?.extensions ?? {},
  });
  return {
    targetKind: "entity",
    bookId,
    targetId,
    title: name.value.trim() || "未命名设定",
    currentContent,
    onRestored: async () => {
      await ws.refreshEntities();
      const refreshed = ws.entities.find((e) => e.id === targetId);
      if (refreshed) {
        ws.updateTabTitle(`entity:${targetId}`, refreshed.name);
      }
      launcher.notifyEntityRestored(targetId);
      ws.notifyMutation();
    },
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

function openMoreMenu(
  event: MouseEvent,
  options?: {
    extraLeadingItems?: ContextMenuEntry[];
    onOpenSnapshots?: (req: SnapshotModalRequest) => void;
  },
) {
  editFormRef.value?.closeIconPicker();
  const targetId = activeEntityId.value;
  const el = event.currentTarget as HTMLElement | null;
  const items: ContextMenuEntry[] = [];
  if (options?.extraLeadingItems?.length) {
    items.push(...options.extraLeadingItems);
  }
  if (targetId) {
    if (items.length > 0) {
      items.push({ type: "divider" });
    }
    items.push({
      id: "entity-appearances",
      label: "查看出场章节",
      icon: Search,
      action: () => openAppearancesEntry(),
    });
    items.push({
      id: "entity-snapshots",
      label: "历史快照",
      icon: History,
      action: () => triggerSnapshots(options?.onOpenSnapshots),
    });
    items.push({
      id: "entity-export",
      label: "导出设定",
      icon: Upload,
      action: () => {
        if (!ws.currentBook || !targetId) return;
        launcher.openTransfer({
          mode: "export-entities",
          bookId: ws.currentBook.id,
          bookTitle: ws.currentBook.title,
          entityIds: [targetId],
          scopeLabel: `设定：${name.value.trim() || "未命名设定"}`,
        });
      },
    });
    if (!props.readonly) {
      items.push({ type: "divider" });
      items.push({
        id: "entity-delete",
        label: "删除设定",
        icon: Trash2,
        danger: true,
        action: () => handleDelete(),
      });
    }
  }
  if (items.length === 0) return;
  ctxMenu.toggleNearElement(el, items, { align: "right", menuWidth: 176 });
}

defineExpose({
  openMoreMenu,
  flushSave: () => saveNow(),
  getSnapshotRequest: buildSnapshotRequest,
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
  saver.cancel();
  try {
    await ws.deleteEntity(targetId);
    isDeleted = true;
    saver.reset("saved");
    emit("deleted");
  } catch (err) {
    if (!isDeleted) saver.resume();
    ws.errorMessage = formatErrorMessage(err);
  }
}

async function openAppearancesEntry() {
  if (ui.isMobileViewport && !isDeleted && saver.hasPending()) {
    const ok = await saveNow();
    if (!ok) return;
  }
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
  try {
    await ws.openChapterTab(chapterId);
  } catch (err) {
    ws.setError(err);
  }
}

function syncFlusherRegistration() {
  unregisterFlusher?.();
  unregisterFlusher = null;
  loadedWasWritable = !props.readonly;
  if (props.readonly) {
    isEditing.value = false;
    saver.reset("saved");
    return;
  }
  unregisterFlusher = ws.registerAutoSaveController(saver, {
    getDocKey: () => (activeEntityId.value ? `entity:${activeEntityId.value}` : "entity:new"),
    flush: () => saveNow(),
    onAbandon: () => {
      isDeleted = true;
    },
    canResume: () => !isDeleted && loadedWasWritable && !props.readonly && !notFound.value,
  });
}

watch(
  () => props.readonly,
  async (nextReadonly) => {
    const seq = ++switchSeq;
    if (nextReadonly && loadedWasWritable && !isDeleted && saver.hasPending()) {
      const ok = await saveNow({ suppressEmitSaved: true });
      if (seq !== switchSeq) return;
      if (!ok) return;
    }
    if (seq !== switchSeq) return;
    syncFlusherRegistration();
  },
);

onMounted(() => {
  syncFlusherRegistration();
});

onBeforeUnmount(() => {
  unregisterFlusher?.();
  unregisterFlusher = null;
  if (loadedWasWritable && !isDeleted && saver.hasPending() && name.value.trim()) {
    void ws.trackPendingBackgroundSave(
      saveNow({ suppressEmitSaved: true, notifyEmptyName: false }),
    );
  } else {
    saver.cancel();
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

  <div v-else class="tab-editor-scroll" @click="handleBackdropClick">
    <div class="tab-editor-inner">
      <AppStateNotice
        v-if="notFound"
        variant="warn"
        title="设定卡不存在或已被删除"
        message="该设定可能已在其他设备或回收站中删除，无法继续编辑。"
        bordered
      />
      <template v-else>
        <!-- Unified Top Action Bar -->
        <div class="editor-head">
          <div class="head-title-block">
            <span class="preview-head-label">设定档案</span>
            <span v-if="readonly" class="readonly-badge">当前编辑</span>
          </div>

          <div v-if="!readonly" class="head-actions">
            <button
              v-if="isEditing"
              type="button"
              class="btn-mode-toggle is-preview-btn"
              title="保存并切换到预览"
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

        <EntityArchivePreview
          v-if="readonly || !isEditing"
          :name="name"
          :icon="icon"
          :color-token="colorToken"
          :aliases="aliases"
          :tags="tags"
          :highlight-enabled="highlightEnabled"
          :summary-fields="summaryFields"
          :detail-markdown="detailMarkdown"
        />

        <EntityEditForm
          v-else
          ref="editFormRef"
          v-model:name="name"
          v-model:icon="icon"
          v-model:color-token="colorToken"
          v-model:aliases="aliases"
          v-model:tags="tags"
          v-model:highlight-enabled="highlightEnabled"
          v-model:detail-markdown="detailMarkdown"
          :summary-fields="summaryFields"
          :available-book-tags="availableBookTags"
          @add-summary-field="addSummaryField"
          @remove-summary-field="removeSummaryField"
          @change="scheduleSave"
        />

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
      </template>
    </div>
  </div>
</template>

<style scoped>
.tab-editor-scroll {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  scrollbar-gutter: stable;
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
  min-height: 43px;
  padding-bottom: 12px;
  border-bottom: 1px solid var(--border-subtle);
  box-sizing: border-box;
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
  line-height: 1;
}

.readonly-badge {
  padding: 1px 7px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 11px;
  font-weight: 500;
  flex-shrink: 0;
}

.head-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}

.btn-mode-toggle {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  height: 30px;
  padding: 0 12px;
  border-radius: var(--radius-sm);
  border: 1px solid transparent;
  font-size: 12.5px;
  font-weight: 500;
  box-sizing: border-box;
  transition: background var(--transition-fast), border-color var(--transition-fast), color var(--transition-fast);
}

.btn-mode-toggle.is-edit-btn {
  background: var(--accent);
  color: #fff;
}

@media (hover: hover) and (pointer: fine) {
  .btn-mode-toggle.is-edit-btn:hover {
    background: var(--accent-hover);
  }
}

.btn-mode-toggle.is-preview-btn {
  background: var(--bg-elevated);
  border-color: var(--border-strong);
  color: var(--text-primary);
}

@media (hover: hover) and (pointer: fine) {
  .btn-mode-toggle.is-preview-btn:hover {
    background: var(--bg-hover);
    border-color: var(--accent);
    color: var(--accent);
  }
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

@media (hover: hover) and (pointer: fine) {
  .entry-card-btn:hover {
    border-color: var(--accent);
    background: var(--bg-hover);
  }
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
}
</style>
