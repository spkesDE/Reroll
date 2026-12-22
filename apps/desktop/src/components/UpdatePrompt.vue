<script setup lang="ts">
import { listen } from "@tauri-apps/api/event";
/**
 * Offers a found update in a dialog: one click downloads, verifies and installs it, and the app
 * restarts. Held back during a game, which the restart would leave without its overlay, unless the
 * player asked with *Check for updates* in the tray or context menu: that shows every outcome.
 */
const { snapshot: s } = useEngine();
const { status, mode, busy, line, check, install, openReleases } = useUpdates();
const dialog = useTemplateRef<HTMLDialogElement>("dialog");
/** The version put off with *Later*, until the app starts again. */
const dismissed = ref("");
/** Asked for by the player, so the progress and any outcome are shown here too. */
const started = ref(false);
const unlisten = listen("check-updates", () => {
  started.value = true;
  if (!busy.value) void check();
});
onScopeDispose(() => void unlisten.then((stop) => stop()));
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
  // After a failure, start over: the check itself may be what failed.
  void (status.value.state === "failed" ? check() : install());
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
    <template v-else-if="status.state === 'upToDate'">
      <h2 id="update-title">No update</h2>
      <p role="status">{{ line }}</p>
    </template>
    <template v-else>
      <h2 id="update-title">
        {{
          status.state === "downloading" || status.state === "installing"
            ? "Updating Reroll"
            : "Checking for updates"
        }}
      </h2>
      <p role="status">{{ line }}</p>
      <progress :value="percent" max="100" aria-label="Update progress" />
    </template>
    <div v-if="!busy" class="update-actions">
      <button type="button" @click="later">
        {{ status.state === "available" ? "Later" : "Close" }}
      </button>
      <button
        v-if="status.state === 'failed' && mode?.portable"
        type="button"
        @click="openReleases"
      >
        Open release page
      </button>
      <button
        v-if="status.state === 'available' || status.state === 'failed'"
        type="button"
        class="primary"
        autofocus
        @click="update"
      >
        {{ status.state === "failed" ? "Try again" : "Update" }}
      </button>
    </div>
  </dialog>
</template>
