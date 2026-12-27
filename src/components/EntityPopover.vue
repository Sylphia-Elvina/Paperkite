<script setup lang="ts">
import { computed } from "vue";
import { ArrowUpRight, Pencil } from "@lucide/vue";
import type { EntityCard } from "@/types/models";
import { resolveEntityIcon } from "@/utils/entityIcons";

const props = defineProps<{
  card: EntityCard;
  matchedTerm: string;
  rect: { left: number; top: number; right: number; bottom: number };
}>();

const emit = defineEmits<{
  (e: "edit", entityId: string): void;
  (e: "mouseenter"): void;
  (e: "mouseleave"): void;
}>();

const stylePos = computed(() => {
  const cardWidth = 300;
  const approxHeight = 230;
  const vw = window.innerWidth;
  const vh = window.innerHeight;

  let left = props.rect.left;
  if (left + cardWidth > vw - 16) {
    left = Math.max(12, vw - cardWidth - 16);
  }
  let top = props.rect.bottom + 8;
  if (top + approxHeight > vh - 16) {
    top = Math.max(56, props.rect.top - approxHeight - 8);
  }
  return {
    left: `${left}px`,
    top: `${top}px`,
  };
});

const excerpt = computed(() => {
  const clean = props.card.detailMarkdown.replace(/[#>*`]/g, "").trim();
  return clean.length > 120 ? `${clean.slice(0, 120)}…` : clean;
});
</script>

<template>
  <div
    class="entity-popover"
    :style="stylePos"
    @mouseenter="emit('mouseenter')"
    @mouseleave="emit('mouseleave')"
  >
    <div class="pop-header">
      <div class="pop-title-row">
        <span class="pop-icon-box" :class="`tone-${card.colorToken || 'character'}`">
          <component :is="resolveEntityIcon(card.icon)" :size="13" />
        </span>
        <span class="pop-name">{{ card.name }}</span>
      </div>
      <button class="pop-edit-btn" title="查看或编辑完整设定" @click="emit('edit', card.id)">
        <Pencil :size="13" />
        <span>编辑</span>
      </button>
    </div>

    <div v-if="card.aliases.length > 0" class="pop-aliases">
      <span class="pop-meta-lbl">别名</span>
      <span
        v-for="alias in card.aliases"
        :key="alias"
        class="pop-alias-chip"
        :class="{ 'is-matched': matchedTerm !== card.name && alias === matchedTerm }"
      >
        {{ alias }}
      </span>
    </div>

    <div v-if="card.tags.length > 0" class="pop-tags">
      <span class="pop-meta-lbl">标签</span>
      <span v-for="tag in card.tags" :key="tag" class="pop-tag">{{ tag }}</span>
    </div>

    <div v-if="card.summaryFields.length > 0" class="pop-fields">
      <div v-for="(field, idx) in card.summaryFields.slice(0, 5)" :key="idx" class="pop-field-row">
        <span class="field-key">{{ field.label }}</span>
        <span class="field-val">{{ field.value }}</span>
      </div>
    </div>

    <p v-if="excerpt" class="pop-excerpt">{{ excerpt }}</p>

    <button class="pop-footer-link" @click="emit('edit', card.id)">
      <span>查看完整设定</span>
      <ArrowUpRight :size="13" />
    </button>
  </div>
</template>

<style scoped>
.entity-popover {
  position: fixed;
  width: 300px;
  padding: 14px 15px;
  border-radius: var(--radius-md);
  background: var(--bg-elevated);
  border: 1px solid var(--border-subtle);
  box-shadow: var(--shadow-popover);
  z-index: 90;
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.pop-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
}

.pop-title-row {
  display: flex;
  align-items: center;
  gap: 7px;
  min-width: 0;
}

.pop-icon-box {
  width: 24px;
  height: 24px;
  border-radius: 6px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: var(--accent-soft);
  color: var(--accent);
  flex-shrink: 0;
}

.pop-icon-box.tone-location {
  background: var(--entity-location-bg);
  color: var(--entity-location-fg);
}

.pop-icon-box.tone-faction {
  background: var(--entity-faction-bg);
  color: var(--entity-faction-fg);
}

.pop-icon-box.tone-artifact {
  background: var(--entity-artifact-bg);
  color: var(--entity-artifact-fg);
}

.pop-name {
  font-size: 15px;
  font-weight: 600;
  color: var(--text-primary);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.pop-tags {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 5px;
  font-size: 11.5px;
}

.pop-tag {
  font-size: 11px;
  padding: 1px 7px;
  border-radius: 999px;
  font-weight: 500;
  background: var(--accent-soft);
  color: var(--accent);
  border: 1px solid color-mix(in srgb, var(--accent) 22%, transparent);
}

.pop-edit-btn {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  font-size: 12px;
  color: var(--text-secondary);
  padding: 3px 7px;
  border-radius: var(--radius-sm);
}

.pop-edit-btn:hover {
  background: var(--bg-hover);
  color: var(--text-primary);
}

.pop-aliases {
  font-size: 11.5px;
  color: var(--text-muted);
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 5px;
}

.pop-meta-lbl {
  color: var(--text-muted);
  font-size: 11.5px;
  margin-right: 1px;
}

.pop-alias-chip {
  display: inline-flex;
  align-items: center;
  padding: 1px 7px;
  border-radius: 5px;
  font-size: 11.5px;
  line-height: 1.45;
  background: var(--bg-subtle);
  color: var(--text-secondary);
  border: 1px solid var(--border-subtle);
  word-break: break-word;
}

.pop-alias-chip.is-matched {
  background: var(--accent-soft);
  color: var(--accent);
  border-color: color-mix(in srgb, var(--accent) 35%, transparent);
  font-weight: 600;
}

.pop-fields {
  display: flex;
  flex-direction: column;
  gap: 4px;
  padding-top: 4px;
  border-top: 1px solid var(--border-subtle);
}

.pop-field-row {
  display: grid;
  grid-template-columns: 64px 1fr;
  gap: 8px;
  font-size: 12.5px;
}

.field-key {
  color: var(--text-muted);
}

.field-val {
  color: var(--text-primary);
}

.pop-excerpt {
  margin: 0;
  font-size: 12px;
  line-height: 1.6;
  color: var(--text-secondary);
  padding-top: 4px;
  border-top: 1px solid var(--border-subtle);
}

.pop-footer-link {
  display: inline-flex;
  align-items: center;
  justify-content: space-between;
  font-size: 12px;
  color: var(--accent);
  padding-top: 6px;
  border-top: 1px solid var(--border-subtle);
}

.pop-footer-link:hover {
  color: var(--accent-hover);
}
</style>
