<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import type { ChatStatus } from "../types";
const { snapshot: s, config: cfg, save } = useEngine();
/** What each kind of data can be read from, and what Automatic does for it. */
const SOURCES = [
  {
    key: "statsProvider",
    status: "mayhem",
    label: "Champion tiers",
    auto: "ARAMKit, else OP.GG",
  },
  {
    key: "augmentSource",
    status: "augments",
    label: "Augments",
    auto: "ARAMKit, else OP.GG",
  },
  {
    key: "buildSource",
    status: "builds",
    label: "Item builds",
    auto: "both",
  },
] as const;
const directory = ref("");
const chat = ref<ChatStatus | null>(null);
const chatError = ref("");
watch(
  () => cfg.value?.leagueDir,
  (v) => {
    directory.value = v ?? "";
  },
  { immediate: true },
);
watch(
  () => s.value?.client.connected,
  async (connected) => {
    chat.value = connected
      ? await invoke<ChatStatus | null>("get_chat_status").catch(() => null)
      : null;
  },
  { immediate: true },
);
async function setChat(value: ChatStatus) {
  try {
    await invoke("set_chat_status", { status: value });
    chat.value = value;
    chatError.value = "";
  } catch (e) {
    chatError.value = String(e);
  }
}
</script>
<template>
  <header class="page-heading">
    <div>
      <h1>Settings</h1>
      <p class="muted">Make Reroll fit your setup.</p>
    </div>
  </header>
  <template v-if="cfg">
    <div class="columns">
      <SectionCard title="Overlay appearance">
        <SettingToggle
          label="Show overlay"
          :model-value="cfg.overlayEnabled"
          @update:model-value="save({ overlayEnabled: $event })"
        />
        <SettingToggle
          label="Compact augment overlay"
          :model-value="cfg.simpleMode"
          @update:model-value="
            save({
              simpleMode: $event,
            })
          "
        />
        <SettingToggle
          label="Item build panel while shopping (dead, first 60 s)"
          :model-value="cfg.itemBuildOverlay"
          @update:model-value="
            save({
              itemBuildOverlay: $event,
            })
          "
        />
        <SettingToggle
          label="Keep item build panel up all match"
          description="Any visible overlay makes Windows compose the game, which can cost it its vsync."
          :disabled="!cfg.itemBuildOverlay"
          :model-value="cfg.itemBuildAlways"
          @update:model-value="
            save({
              itemBuildAlways: $event,
            })
          "
        />
        <SettingToggle
          label="Compact item build (icons only)"
          :model-value="cfg.itemBuildCompact"
          @update:model-value="
            save({
              itemBuildCompact: $event,
            })
          "
        />
        <label class="range-row">
          Opacity
          <strong>{{ Math.round(cfg.overlayOpacity * 100) }}%</strong>
          <input
            type="range"
            min="0.35"
            max="1"
            step="0.05"
            :value="cfg.overlayOpacity"
            @change="
              save({
                overlayOpacity: Number(
                  ($event.target as HTMLInputElement).value,
                ),
              })
            "
          />
        </label>
        <label class="range-row">
          Scale
          <strong>{{ Math.round(cfg.overlayScale * 100) }}%</strong>
          <input
            type="range"
            min="0.75"
            max="1.25"
            step="0.05"
            :value="cfg.overlayScale"
            @change="
              save({
                overlayScale: Number(($event.target as HTMLInputElement).value),
              })
            "
          />
        </label>
        <label class="range-row">
          Horizontal offset
          <strong>{{ cfg.overlayOffsetX }}%</strong>
          <input
            type="range"
            min="-8"
            max="8"
            step="1"
            :value="cfg.overlayOffsetX"
            @change="
              save({
                overlayOffsetX: Number(
                  ($event.target as HTMLInputElement).value,
                ),
              })
            "
          />
        </label>
        <label class="range-row">
          Vertical offset (above cards)
          <strong>{{ Math.min(0, cfg.overlayOffsetY) }}%</strong>
          <input
            type="range"
            min="-12"
            max="0"
            step="1"
            :value="Math.min(0, cfg.overlayOffsetY)"
            @change="
              save({
                overlayOffsetY: Number(
                  ($event.target as HTMLInputElement).value,
                ),
              })
            "
          />
        </label>
      </SectionCard>
      <SectionCard title="Application">
        <SettingToggle
          label="Keep running in tray"
          :model-value="cfg.keepInTray"
          @update:model-value="save({ keepInTray: $event })"
        />
        <SettingToggle
          label="Start with Windows"
          description="Launch minimized in the background."
          :model-value="cfg.startMinimized"
          @update:model-value="save({ startMinimized: $event })"
        />
        <h3>League installation</h3>
        <div class="row field">
          <input
            v-model="directory"
            placeholder="Auto-detect"
            aria-label="League installation directory"
          />
          <button @click="save({ leagueDir: directory || null })">Save</button>
        </div>
        <h3>Chat status</h3>
        <div class="row">
          <button
            v-for="value in ['online', 'away', 'offline'] as const"
            :key="value"
            :disabled="!s?.client.connected"
            :class="{ primary: chat === value }"
            @click="setChat(value)"
          >
            {{ value }}
          </button>
        </div>
        <p v-if="chatError" class="error">{{ chatError }}</p>
      </SectionCard>
    </div>
    <SectionCard
      title="Data providers"
      subtitle="Choose which statistics sources Reroll will query."
    >
      <label
        v-for="source in SOURCES"
        :key="source.key"
        class="field source-field"
      >
        {{ source.label }}
        <select
          :value="cfg[source.key]"
          @change="
            save({
              [source.key]: ($event.target as HTMLSelectElement).value,
            })
          "
        >
          <option value="auto">Automatic · {{ source.auto }}</option>
          <option value="aramkit">ARAMKit</option>
          <option value="opgg">OP.GG</option>
          <option value="communitydragon">Off</option>
        </select>
        <small class="muted">In use: {{ s?.providers[source.status] }}</small>
      </label>
      <p class="muted">
        All numbers are for ARAM: Mayhem. OP.GG publishes augment pick shares
        without sample counts, and item paths without rates. Its pages for your
        champion load in champion select. Names and icons always come from
        CommunityDragon.
      </p>
    </SectionCard>
    <UpdatePanel />
  </template>
  <p v-else class="empty">Loading preferences…</p>
  <SectionCard title="About Reroll">
    <p class="muted">
      Free and open source · MIT license · Based on Sygnano's ARAM Mayhem
      Tracker.
    </p>
    <p class="legal">
      Reroll is not endorsed by Riot Games and does not reflect the views or
      opinions of Riot Games or anyone officially involved in producing or
      managing Riot Games properties. Riot Games and all associated properties
      are trademarks or registered trademarks of Riot Games, Inc.
    </p>
  </SectionCard>
</template>
