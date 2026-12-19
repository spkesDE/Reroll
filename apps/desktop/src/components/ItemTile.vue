<script setup lang="ts">
import type { BuildItem } from "../types";
const props = defineProps<{
  item: BuildItem;
  icon?: string;
  next?: boolean;
  size?: "sm" | "md" | "lg";
}>();
const label = computed(() => props.item.name ?? `Item #${props.item.id}`);
/** Initials for an item whose icon is not cached: `Infinity Edge` → `IE`. */
const initials = computed(() =>
  props.item.name
    ? props.item.name
        .split(/[\s'-]+/)
        .filter(Boolean)
        .slice(0, 2)
        .map((w) => w[0])
        .join("")
        .toUpperCase()
    : `#${props.item.id}`,
);
</script>
<template>
  <span
    class="item-tile"
    :class="[size ?? 'md', { owned: item.owned, next, noted: !!item.note }]"
    :aria-label="`${label}${item.owned ? ', owned' : ''}${next ? ', next' : ''}`"
  >
    <img v-if="icon" :src="icon" alt="" />
    <span v-else class="item-tile-fallback">{{ initials }}</span>
    <span v-if="item.owned" class="item-tile-check" aria-hidden="true">
      &#x2713;
    </span>
  </span>
</template>
