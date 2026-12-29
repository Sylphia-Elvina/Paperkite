<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { ImagePlus } from "@lucide/vue";
import AppDialogFrame from "@/components/common/AppDialogFrame.vue";
import { useUiStore } from "@/stores/ui";
import { useWorkspaceStore } from "@/stores/workspace";
import { compressImageFileToDataUrl } from "@/utils/imageCompress";

const emit = defineEmits<{
  (e: "close"): void;
}>();

const ui = useUiStore();
const ws = useWorkspaceStore();

const nicknameDraft = ref("");
const bioDraft = ref("");
const saving = ref(false);
const avatarInputRef = ref<HTMLInputElement | null>(null);

watch(
  () => ws.authorProfile,
  (p) => {
    nicknameDraft.value = p?.nickname ?? "作者";
    bioDraft.value = p?.bio ?? "";
  },
  { immediate: true },
);

const avatarInitial = computed(() => {
  const name = (nicknameDraft.value || ws.authorProfile?.nickname || "作").trim();
  return name.slice(0, 1) || "作";
});

async function handleAvatarPicked(event: Event) {
  const input = event.target as HTMLInputElement;
  const file = input.files?.[0];
  input.value = "";
  if (!file || saving.value) return;
  saving.value = true;
  try {
    const dataUrl = await compressImageFileToDataUrl(file, 256, 256, 0.88);
    await ws.saveAuthorProfile({
      nickname: nicknameDraft.value.trim() || ws.authorProfile?.nickname || "作者",
      bio: bioDraft.value.trim(),
      avatarDataUrl: dataUrl,
      clearAvatar: false,
    });
  } catch (err) {
    ws.setError(err);
  } finally {
    saving.value = false;
  }
}

async function handleClearAvatar() {
  if (saving.value) return;
  saving.value = true;
  try {
    await ws.saveAuthorProfile({
      nickname: nicknameDraft.value.trim() || ws.authorProfile?.nickname || "作者",
      bio: bioDraft.value.trim(),
      clearAvatar: true,
    });
  } catch (err) {
    ws.setError(err);
  } finally {
    saving.value = false;
  }
}

function handleInputKeydown(event: KeyboardEvent) {
  if (event.isComposing || event.keyCode === 229) return;
  void handleSave();
}

async function handleSave() {
  if (saving.value) return;
  saving.value = true;
  try {
    await ws.saveAuthorProfile({
      nickname: nicknameDraft.value.trim() || "作者",
      bio: bioDraft.value.trim(),
    });
    emit("close");
  } catch (err) {
    ws.setError(err);
  } finally {
    saving.value = false;
  }
}
</script>

<template>
  <AppDialogFrame
    title="编辑个人资料"
    size="md"
    :close-disabled="saving"
    @close="emit('close')"
  >
    <input
      ref="avatarInputRef"
      type="file"
      accept="image/png,image/jpeg,image/webp"
      class="hidden-input"
      :disabled="saving"
      @change="handleAvatarPicked"
    />

    <div class="avatar-editor">
      <div class="avatar-circle">
        <img
          v-if="ws.authorProfile?.avatarDataUrl"
          :src="ws.authorProfile.avatarDataUrl"
          alt="作者头像"
        />
        <span v-else>{{ avatarInitial }}</span>
      </div>
      <div class="avatar-btns">
        <button
          type="button"
          class="btn-outline small"
          :disabled="saving"
          @click="avatarInputRef?.click()"
        >
          <ImagePlus :size="13" />
          <span>更换头像</span>
        </button>
        <button
          v-if="ws.authorProfile?.avatarDataUrl"
          type="button"
          class="btn-ghost small"
          :disabled="saving"
          @click="handleClearAvatar"
        >
          清除头像
        </button>
      </div>
    </div>

    <label class="field">
      <span>笔名 / 用户名</span>
      <input
        v-model="nicknameDraft"
        type="text"
        maxlength="32"
        placeholder="输入笔名或用户名"
        :data-autofocus="!ui.isMobileViewport ? '' : undefined"
        @keydown.enter="handleInputKeydown"
      />
    </label>

    <label class="field">
      <span>个人签名（可选）</span>
      <input
        v-model="bioDraft"
        type="text"
        maxlength="100"
        placeholder="写点给自己看的话……"
        @keydown.enter="handleInputKeydown"
      />
    </label>

    <template #footer>
      <button type="button" class="btn-ghost" :disabled="saving" @click="emit('close')">取消</button>
      <button type="button" class="btn-primary" :disabled="saving" @click="handleSave">
        {{ saving ? "保存中…" : "保存资料" }}
      </button>
    </template>
  </AppDialogFrame>
</template>

<style scoped>
.hidden-input {
  display: none;
}

.avatar-editor {
  display: flex;
  align-items: center;
  gap: 14px;
}

.avatar-circle {
  width: 64px;
  height: 64px;
  border-radius: 50%;
  overflow: hidden;
  border: 2px solid var(--border-subtle);
  background: var(--accent-soft);
  color: var(--accent);
  display: flex;
  align-items: center;
  justify-content: center;
  font-size: 24px;
  font-weight: 700;
  flex-shrink: 0;
}

.avatar-circle img {
  width: 100%;
  height: 100%;
  object-fit: cover;
}

.avatar-btns {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-wrap: wrap;
}

.field {
  display: flex;
  flex-direction: column;
  gap: 5px;
  font-size: 12.5px;
  color: var(--text-secondary);
}

.field input {
  padding: 8px 10px;
  border-radius: var(--radius-sm);
  border: 1px solid var(--border-strong);
  background: var(--bg-canvas);
  color: var(--text-primary);
  font-size: 13.5px;
}

.btn-primary,
.btn-outline,
.btn-ghost {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  padding: 7px 14px;
  border-radius: var(--radius-sm);
  font-size: 13px;
  font-weight: 500;
}

.btn-primary {
  background: var(--accent);
  color: #ffffff;
}

.btn-outline {
  border: 1px solid var(--border-strong);
  background: var(--bg-subtle);
  color: var(--text-primary);
}

.btn-ghost {
  color: var(--text-secondary);
}

.btn-primary:active:not(:disabled) {
  background: var(--accent-hover);
}

.btn-outline:active:not(:disabled),
.btn-ghost:active:not(:disabled) {
  background: var(--bg-hover);
}

.btn-primary:disabled,
.btn-outline:disabled,
.btn-ghost:disabled {
  opacity: 0.5;
  cursor: not-allowed;
}

.small {
  padding: 5px 10px;
  font-size: 12px;
}

@media (hover: hover) and (pointer: fine) {
  .btn-primary:hover:not(:disabled) {
    background: var(--accent-hover);
  }

  .btn-outline:hover:not(:disabled),
  .btn-ghost:hover:not(:disabled) {
    background: var(--bg-hover);
  }
}
</style>
