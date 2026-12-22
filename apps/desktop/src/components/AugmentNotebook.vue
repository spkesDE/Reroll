<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
/** The augments recognized this game, to tick the ones taken: the game does not report the choice. */
const { snapshot: s } = useEngine();
const error = ref("");
async function toggleAugment(id: number) {
  const ids = s.value?.augments.selectedIds ?? [];
  error.value = "";
  try {
    await invoke("set_selected_augments", {
      ids: ids.includes(id) ? ids.filter((v) => v !== id) : [...ids, id],
    });
  } catch (e) {
    error.value = String(e);
  }
}
</script>
<template>
  <div v-if="s?.augments.seenCards.length" class="offer-list">
    <label
      v-for="card in s.augments.seenCards"
      :key="card.id"
      class="setting-row"
    >
      <span>
        <strong>{{ card.name }}</strong>
        <small>
          {{ card.tags.map((tag) => tag.replace(/^k/, "")).join(" · ") }}
        </small>
      </span>
      <input
        type="checkbox"
        :checked="s.augments.selectedIds.includes(card.id)"
        @change="toggleAugment(card.id)"
      />
    </label>
  </div>
  <p v-else class="empty">Read an augment offer to begin.</p>
  <p v-if="error" class="error" role="alert">{{ error }}</p>
</template>
