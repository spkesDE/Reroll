<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { progress } from "../readiness";
const { snapshot: s, config: cfg, save } = useEngine();
const { status, mode, error, busy, line, check, install, openReleases } =
  useUpdates();
async function refreshStatistics() {
  error.value = "";
  try {
    await invoke("update_statistics");
  } catch (e) {
    error.value = String(e);
  }
}
</script>
<template>
  <SectionCard title="Updates">
    <template v-if="cfg">
      <SettingToggle
        label="Check for app updates automatically"
        description="At start and every hour, not during a match."
        :model-value="cfg.checkUpdatesOnStartup"
        @update:model-value="save({ checkUpdatesOnStartup: $event })"
      />
      <SettingToggle
        label="Refresh data automatically"
        description="Daily, during idle periods."
        :model-value="cfg.autoUpdateStatistics"
        @update:model-value="save({ autoUpdateStatistics: $event })"
      />
    </template>
    <div class="row">
      <button @click="refreshStatistics" :disabled="!!s?.dataset.downloading">
        Refresh statistics
      </button>
      <button @click="check" :disabled="busy">Check for updates</button>
      <button
        v-if="status.state === 'available'"
        class="primary"
        @click="install"
      >
        Install update
      </button>
      <button
        v-if="mode?.portable && status.state === 'failed'"
        @click="openReleases"
      >
        Open release page
      </button>
    </div>
    <p class="muted">{{ line }}</p>
    <p v-if="s?.dataset.downloading" class="muted">
      Statistics · {{ progress(s.dataset.downloading) }}
    </p>
    <p v-else-if="s?.dataset.error" class="muted">{{ s.dataset.error }}</p>
    <p v-if="error" class="error">{{ error }}</p>
    <p v-if="mode?.portable" class="muted">
      Portable installation · {{ mode.dataDir ?? "using AppData" }}
    </p>
  </SectionCard>
</template>
