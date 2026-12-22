<script setup lang="ts">
import { ref } from "vue";
import type { EntityCursorPayload, EntityHoverPayload } from "@/editor/entityHighlight";
import { useUiStore } from "@/stores/ui";
import type { SnapshotModalRequest } from "@/types/models";
import DesktopBookWorkspace from "@/views/desktop/DesktopBookWorkspace.vue";
import MobileBookWorkspace from "@/views/mobile/MobileBookWorkspace.vue";

const emit = defineEmits<{
  (e: "open-snapshots", request?: SnapshotModalRequest): void;
  (e: "open-transfer"): void;
  (e: "open-trash"): void;
  (e: "open-conflict", chapterId: string): void;
  (e: "trigger-sync"): void;
  (e: "entity-hover", payload: EntityHoverPayload | null): void;
  (e: "entity-cursor-hit", payload: EntityCursorPayload | null): void;
}>();

const ui = useUiStore();
const mobileRef = ref<InstanceType<typeof MobileBookWorkspace> | null>(null);

function handleMobileBackPress(): boolean {
  return mobileRef.value?.handleBackPress() ?? false;
}

defineExpose({
  handleMobileBackPress,
});
</script>

<template>
  <MobileBookWorkspace
    v-if="ui.isMobileViewport"
    ref="mobileRef"
    @open-snapshots="(req) => emit('open-snapshots', req)"
    @open-transfer="emit('open-transfer')"
    @open-trash="emit('open-trash')"
    @open-conflict="(chId) => emit('open-conflict', chId)"
    @trigger-sync="emit('trigger-sync')"
    @entity-cursor-hit="(p) => emit('entity-cursor-hit', p)"
  />
  <DesktopBookWorkspace
    v-else
    @open-snapshots="(req) => emit('open-snapshots', req)"
    @open-transfer="emit('open-transfer')"
    @open-trash="emit('open-trash')"
    @open-conflict="(chId) => emit('open-conflict', chId)"
    @entity-hover="(p) => emit('entity-hover', p)"
    @entity-cursor-hit="(p) => emit('entity-cursor-hit', p)"
  />
</template>
