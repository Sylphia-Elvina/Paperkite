<script setup lang="ts">
import { computed, ref, watch } from "vue";
import { ImagePlus, X } from "@lucide/vue";
import AppModalShell from "@/components/common/AppModalShell.vue";
import { useWorkspaceStore } from "@/stores/workspace";
import { compressImageFileToDataUrl } from "@/utils/imageCompress";

const emit = defineEmits<{
  (e: "close"): void;
}>();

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
  <Teleport to="body">
    <AppModalShell
      class="dialog-mask"
      aria-label="作者资料"
      :close-disabled="saving"
      @close="emit('close')"
    >
      <div class="dialog-card">
        <input
          ref="avatarInputRef"
          type="file"
          accept="image/png,image/jpeg,image/webp"
          class="hidden-input"
          :disabled="saving"
          @change="handleAvatarPicked"
        />

        <div class="dialog-head">
          <h3>编辑个人资料</h3>
          <button class="icon-close" title="关闭" @click="emit('close')">
            <X :size="16" />
          </button>
        </div>

        <div class="dialog-body">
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
              <button class="btn-outline small" :disabled="saving" @click="avatarInputRef?.click()">
                <ImagePlus :size="13" />
                <span>更换头像</span>
              </button>
              <button
                v-if="ws.authorProfile?.avatarDataUrl"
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
              @keyup.enter="handleSave"
            />
          </label>

          <label class="field">
            <span>个人签名（可选）</span>
            <input
              v-model="bioDraft"
              type="text"
              maxlength="100"
              placeholder="写点给自己看的话……"
              @keyup.enter="handleSave"
            />
          </label>
        </div>

        <div class="dialog-foot">
          <button class="btn-ghost" @click="emit('close')">取消</button>
          <button class="btn-primary" :disabled="saving" @click="handleSave">
            {{ saving ? "保存中…" : "保存资料" }}
          </button>
        </div>
      </div>
    </AppModalShell>
  </Teleport>
</template>

<style scoped>
.hidden-input {
  display: none;
}

.dialog-mask {
  position: fixed;
  inset: 0;
  z-index: 260;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 20px;
  background: rgba(15, 23, 42, 0.42);
  backdrop-filter: blur(2px);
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
  color: var(--text-primary);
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
  color: var(--text-primary);
}

.dialog-body {
  padding: 18px 16px;
  display: flex;
  flex-direction: column;
  gap: 14px;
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

.dialog-foot {
  display: flex;
  justify-content: flex-end;
  gap: 8px;
  padding: 12px 16px;
  border-top: 1px solid var(--border-subtle);
  background: var(--bg-subtle);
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

.btn-primary:hover:not(:disabled) {
  background: var(--accent-hover);
}

.btn-outline {
  border: 1px solid var(--border-strong);
  background: var(--bg-subtle);
  color: var(--text-primary);
}

.btn-outline:hover {
  background: var(--bg-hover);
}

.btn-ghost {
  color: var(--text-secondary);
}

.btn-ghost:hover {
  background: var(--bg-hover);
}

.small {
  padding: 5px 10px;
  font-size: 12px;
}
</style>
