<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { readiness, progress } from "../readiness";
const { snapshot: s, config: cfg, save, error } = useEngine();

/** The first thing in the way, when it is a fault; waiting is what the chips already say. */
const fault = computed(() => {
  const r = s.value ? readiness(s.value) : null;
  return r?.level === "error" ? r.text : null;
});

type Tone = "ok" | "waiting" | "error";
const clientChip = computed<{ text: string; tone: Tone }>(() =>
  s.value?.client.error
    ? { text: "Client error", tone: "error" }
    : s.value?.client.connected
      ? { text: "Client", tone: "ok" }
      : { text: "Client offline", tone: "waiting" },
);
const gameChip = computed<{ text: string; tone: Tone }>(() => {
  const v = s.value;
  if (v?.game)
    return v.game.isMayhem
      ? { text: "In game · Mayhem", tone: "ok" }
      : { text: `In game · ${v.game.gameMode}`, tone: "waiting" };
  if (v?.champSelect.active)
    return {
      text: v.client.isMayhemQueue
        ? "Champ select · Mayhem"
        : "Champion select",
      tone: v.client.isMayhemQueue ? "ok" : "waiting",
    };
  return { text: v?.client.phase ?? "No game", tone: "waiting" };
});
const dataChip = computed<{ text: string; tone: Tone }>(() => {
  const v = s.value;
  if (!v) return { text: "Data …", tone: "waiting" };
  if (v.dataset.downloading)
    return {
      text: `Data ${progress(v.dataset.downloading)}`,
      tone: "waiting",
    };
  if (!v.dataset.loaded || !v.staticData.loaded)
    return {
      text: "No data",
      tone: v.dataset.error || v.staticData.error ? "error" : "waiting",
    };
  const cached = v.dataset.error || v.staticData.offline;
  return {
    text: `Data ${v.dataset.patch ?? v.staticData.patch}${cached ? " · cached" : ""}`,
    tone: cached ? "waiting" : "ok",
  };
});

async function resetItemBuildPosition() {
  try {
    await invoke("set_item_build_position", { position: null });
  } catch (e) {
    error.value = String(e);
  }
}

function range(key: "overlayOpacity" | "overlayScale", e: Event) {
  void save({ [key]: Number((e.target as HTMLInputElement).value) });
}
</script>
<template>
  <div class="status-row" aria-label="Status">
    <StatusChip v-bind="clientChip" />
    <StatusChip v-bind="gameChip" />
    <StatusChip v-bind="dataChip" />
  </div>
  <p v-if="fault" class="notice error" role="alert">{{ fault }}</p>

  <section class="card champ-card" aria-label="Champion">
    <ChampionOverride />
  </section>

  <MatchPrompt v-if="s?.game?.isMayhem" />

  <template v-if="cfg">
    <section class="card compact-section">
      <h2 class="section-label">Overlay</h2>
      <SettingToggle
        label="Show overlay"
        :model-value="cfg.overlayEnabled"
        @update:model-value="save({ overlayEnabled: $event })"
      />
      <SettingToggle
        label="Compact augment cards"
        :disabled="!cfg.overlayEnabled"
        :model-value="cfg.simpleMode"
        @update:model-value="save({ simpleMode: $event })"
      />
      <SettingToggle
        label="Item build while shopping"
        description="While dead and in the first 60 seconds."
        :disabled="!cfg.overlayEnabled"
        :model-value="cfg.itemBuildOverlay"
        @update:model-value="save({ itemBuildOverlay: $event })"
      />
      <SettingToggle
        label="Item build all match"
        description="Any visible overlay can cost the game its vsync."
        :disabled="!cfg.overlayEnabled || !cfg.itemBuildOverlay"
        :model-value="cfg.itemBuildAlways"
        @update:model-value="save({ itemBuildAlways: $event })"
      />
      <SettingToggle
        label="Compact item build"
        description="Core items as an icon strip."
        :disabled="!cfg.overlayEnabled || !cfg.itemBuildOverlay"
        :model-value="cfg.itemBuildCompact"
        @update:model-value="save({ itemBuildCompact: $event })"
      />
      <div class="setting-row static">
        <span>
          <strong>Item build position</strong>
          <small>
            In game, hold Alt + Caps Lock and drag the panel.
            {{ s?.options.itemBuildPosition ? "Moved." : "Default place." }}
          </small>
        </span>
        <button
          v-if="s?.options.itemBuildPosition"
          type="button"
          class="small-button"
          @click="resetItemBuildPosition"
        >
          Reset
        </button>
      </div>
      <label class="range-row">
        Opacity
        <strong>{{ Math.round(cfg.overlayOpacity * 100) }}%</strong>
        <input
          type="range"
          min="0.35"
          max="1"
          step="0.05"
          :value="cfg.overlayOpacity"
          @change="range('overlayOpacity', $event)"
        />
      </label>
      <label class="range-row">
        Size
        <strong>{{ Math.round(cfg.overlayScale * 100) }}%</strong>
        <input
          type="range"
          min="0.75"
          max="1.25"
          step="0.05"
          :value="cfg.overlayScale"
          @change="range('overlayScale', $event)"
        />
      </label>
    </section>

    <section class="card compact-section">
      <h2 class="section-label">App</h2>
      <SettingToggle
        label="Keep running in the tray"
        :model-value="cfg.keepInTray"
        @update:model-value="save({ keepInTray: $event })"
      />
      <SettingToggle
        label="Start with Windows"
        description="Minimized, in the background."
        :model-value="cfg.startMinimized"
        @update:model-value="save({ startMinimized: $event })"
      />
    </section>
  </template>
  <p v-else class="muted">Loading preferences…</p>

  <nav class="more-links" aria-label="More">
    <RouterLink to="/settings">All settings</RouterLink>
    <RouterLink to="/builds">Builds</RouterLink>
    <RouterLink to="/champions">Champions</RouterLink>
    <RouterLink to="/history">History</RouterLink>
    <RouterLink to="/diagnostics">Diagnostics</RouterLink>
  </nav>
</template>
