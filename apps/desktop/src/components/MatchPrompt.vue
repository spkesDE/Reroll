<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
/** Copies the running match as a question for an AI assistant (engine/match_prompt.rs). */
const copied = ref(false);
const error = ref("");
let timer: ReturnType<typeof setTimeout> | undefined;
async function copy() {
  clearTimeout(timer);
  copied.value = false;
  error.value = "";
  try {
    await navigator.clipboard.writeText(
      await invoke<string>("get_match_prompt"),
    );
    copied.value = true;
    timer = setTimeout(() => (copied.value = false), 2500);
  } catch (e) {
    error.value = String(e);
  }
}
onScopeDispose(() => clearTimeout(timer));
</script>
<template>
  <section class="card compact-section">
    <h2 class="section-label">Current match</h2>
    <div class="setting-row static">
      <span>
        <strong>Copy match for AI</strong>
        <small>
          Your items and augments, the offer with its rerolls, both teams and
          common Mayhem builds, asking what to take and build next. No player
          names.
        </small>
      </span>
      <button type="button" class="small-button" @click="copy">
        <span aria-live="polite">{{ copied ? "Copied" : "Copy" }}</span>
      </button>
    </div>
    <p v-if="error" class="error" role="alert">{{ error }}</p>
    <p class="muted">Tick the augments you took to include them:</p>
    <AugmentNotebook />
  </section>
</template>
