<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { progress } from "../readiness";
import type { InstallMode, UpdateStatus } from "../types";
const { snapshot: s, config: cfg, save } = useEngine();
const status = ref<UpdateStatus>({ state: "idle" });
const mode = ref<InstallMode | null>(null);
const error = ref("");
const busy = computed(() =>
  ["checking", "downloading", "installing"].includes(status.value.state),
);
const refresh = () =>
  invoke<UpdateStatus>("get_update_status")
    .then((value) => (status.value = value))
    .catch((e) => (error.value = String(e)));
let timer: ReturnType<typeof setInterval> | undefined;
onMounted(() => {
  void refresh();
  void invoke<InstallMode>("get_install_mode")
    .then((v) => (mode.value = v))
    .catch((e) => (error.value = String(e)));
  timer = setInterval(() => {
    if (busy.value) void refresh();
  }, 500);
});
onUnmounted(() => clearInterval(timer));
async function command(name: string) {
  error.value = "";
  try {
    if (name === "check_for_updates") {
      status.value = { state: "checking" };
      status.value = await invoke<UpdateStatus>(name);
    } else {
      await invoke(name);
      void refresh();
    }
  } catch (e) {
    error.value = String(e);
    void refresh();
  }
}
const line = computed(() => {
  const v = status.value;
  switch (v.state) {
    case "idle":
      return "Check for a newer signed release.";
    case "checking":
      return "Checking…";
    case "upToDate":
      return `Up to date · ${v.current}`;
    case "available":
      return `Version ${v.version} available`;
    case "downloading":
      return `Downloading ${v.version} · ${v.total ? Math.round((100 * v.downloaded) / v.total) + "%" : "…"}`;
    case "installing":
      return `Installing ${v.version}…`;
    case "failed":
      return v.message;
  }
});
</script>
<template>
  <SectionCard title="Updates">
    <template v-if="cfg">
      <SettingToggle
        label="Check app updates on startup"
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
      <button
        @click="command('update_statistics')"
        :disabled="!!s?.dataset.downloading"
      >
        Refresh statistics
      </button>
      <button @click="command('check_for_updates')" :disabled="busy">
        Check for updates
      </button>
      <button
        v-if="status.state === 'available'"
        class="primary"
        @click="
          command(mode?.portable ? 'open_releases_page' : 'install_update')
        "
      >
        {{ mode?.portable ? "Open release page" : "Install update" }}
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
