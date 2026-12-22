<script setup lang="ts">
/**
 * Offers a found update in a dialog: one click downloads, verifies and installs it, and the app
 * restarts. Held back during a game, which the restart would leave without its overlay.
 */
const { snapshot: s } = useEngine();
const { status, mode, busy, line, install, openReleases } = useUpdates();
const dialog = useTemplateRef<HTMLDialogElement>("dialog");
/** The version put off with *Later*, until the app starts again. */
const dismissed = ref("");
/** *Update* was clicked here, so the progress and any failure are shown here too. */
const started = ref(false);
const open = computed(
  () =>
    started.value ||
    (status.value.state === "available" &&
      status.value.version !== dismissed.value &&
      !!s.value &&
      !s.value.game),
);
watch(
  open,
  (show) => {
    if (show) dialog.value?.showModal();
    else dialog.value?.close();
  },
  { flush: "post" },
);
const percent = computed(() =>
  status.value.state === "downloading" && status.value.total
    ? Math.min(100, (100 * status.value.downloaded) / status.value.total)
    : undefined,
);
function update() {
  started.value = true;
  void install();
}
function later() {
  if (busy.value) return;
  if (status.value.state === "available")
    dismissed.value = status.value.version;
  started.value = false;
}
</script>
<template>
  <dialog
    ref="dialog"
    class="update-dialog"
    aria-labelledby="update-title"
    @cancel.prevent="later"
  >
    <template v-if="status.state === 'available'">
      <h2 id="update-title">Update available</h2>
      <p>
        Reroll
        <strong>{{ status.version }}</strong>
        is ready. You have {{ status.current }}.
      </p>
      <p class="muted">
        Reroll downloads and installs it, then restarts. Your settings are kept.
      </p>
    </template>
    <template v-else-if="status.state === 'failed'">
      <h2 id="update-title">Update failed</h2>
      <p class="error" role="alert">{{ status.message }}</p>
    </template>
    <template v-else>
      <h2 id="update-title">Updating Reroll</h2>
      <p role="status">{{ line }}</p>
      <progress :value="percent" max="100" aria-label="Update progress" />
    </template>
    <div v-if="!busy" class="update-actions">
      <button type="button" @click="later">
        {{ status.state === "failed" ? "Close" : "Later" }}
      </button>
      <button
        v-if="status.state === 'failed' && mode?.portable"
        type="button"
        @click="openReleases"
      >
        Open release page
      </button>
      <button type="button" class="primary" autofocus @click="update">
        {{ status.state === "failed" ? "Try again" : "Update" }}
      </button>
    </div>
  </dialog>
</template>
