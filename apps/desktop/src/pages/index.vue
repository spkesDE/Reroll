<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { readiness, progress } from "../readiness";
const { snapshot: s, config: cfg, save, error } = useEngine();
const ready = computed(() =>
  s.value
    ? readiness(s.value)
    : { level: "waiting" as const, text: "Starting…" },
);
const sessionTitle = computed(
  () =>
    (s.value?.game?.isMayhem ? s.value.game.champion : null) ??
    (s.value?.champSelect.active ? "Champion selection" : "Waiting for League"),
);
const clock = computed(() => {
  const t = Math.floor(s.value?.game?.gameTime ?? 0);
  return `${Math.floor(t / 60)}:${String(t % 60).padStart(2, "0")}`;
});
async function toggleAugment(id: number) {
  const ids = s.value?.augments.selectedIds ?? [];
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
  <header class="page-heading">
    <div>
      <h1>Overview</h1>
      <p class="muted">Your Mayhem session at a glance.</p>
    </div>
    <StatusChip
      :text="s?.client.connected ? 'Connected' : 'Idle'"
      :tone="s?.client.connected ? 'ok' : 'waiting'"
    />
  </header>
  <div class="session-card">
    <div>
      <div class="mode-label">
        <span
          class="status-dot"
          :class="s?.game ? 'status-ok' : 'status-waiting'"
        />
        ARAM MAYHEM
      </div>
      <h2>{{ sessionTitle }}</h2>
      <p>
        {{
          s?.game?.isMayhem
            ? `Level ${s.game.level} · ${clock}`
            : (s?.client.phase ?? "No active session")
        }}
      </p>
    </div>
  </div>
  <div class="metrics">
    <div>
      <span>Game patch</span>
      <strong>{{ s?.staticData.patch ?? "—" }}</strong>
      <small>CommunityDragon</small>
    </div>
    <div>
      <span>Statistics patch</span>
      <strong>{{ s?.dataset.patch ?? "—" }}</strong>
      <small>ARAMKit · Mayhem</small>
    </div>
    <div>
      <span>Screen reader</span>
      <strong>{{ s?.vision.available ? "Ready" : "Starting" }}</strong>
      <small>{{ s?.vision.ocrEngine ?? "OCR" }}</small>
    </div>
  </div>
  <div class="columns">
    <SectionCard title="Overlay">
      <template #action>
        <StatusChip
          :text="s?.overlay.visible ? 'Visible' : 'Standby'"
          :tone="s?.overlay.visible ? 'ok' : 'waiting'"
        />
      </template>
      <div v-if="cfg">
        <SettingToggle
          label="Enable overlay"
          :model-value="cfg.overlayEnabled"
          @update:model-value="save({ overlayEnabled: $event })"
        />
        <SettingToggle
          label="Compact mode"
          :model-value="cfg.simpleMode"
          @update:model-value="
            save({
              simpleMode: $event,
            })
          "
        />
      </div>
      <p v-else class="muted">Loading preferences…</p>
      <RouterLink class="text-link" to="/settings">
        Overlay settings →
      </RouterLink>
    </SectionCard>
    <SectionCard title="Data & connection">
      <dl class="details">
        <dt>League client</dt>
        <dd>{{ s?.client.connected ? "Detected" : "Waiting for client" }}</dd>
        <dt>OP.GG</dt>
        <dd>{{ s?.providers.opgg ?? "Unavailable" }}</dd>
        <dt>Mayhem data</dt>
        <dd>
          {{
            s?.dataset.loaded
              ? s.dataset.error
                ? "Cached"
                : "Loaded"
              : s?.dataset.downloading
                ? progress(s.dataset.downloading)
                : "Unavailable"
          }}
        </dd>
        <dt>Game data</dt>
        <dd>
          {{
            s?.staticData.loaded
              ? s.staticData.offline
                ? "Cached"
                : "Loaded"
              : "Unavailable"
          }}
        </dd>
        <dt>Overlay target</dt>
        <dd>{{ s?.overlay.target ?? "none" }}</dd>
      </dl>
      <p v-if="ready.level === 'error'" class="error">{{ ready.text }}</p>
      <RouterLink class="text-link" to="/diagnostics">
        View diagnostics →
      </RouterLink>
    </SectionCard>
  </div>
  <SectionCard title="Current offer" subtitle="Recognized augment cards">
    <div v-if="s?.augments.offer" class="offer-list">
      <div v-for="(card, i) in s.augments.offer.cards" :key="i">
        <span class="rarity-dot" :data-rarity="card?.rarity" />
        <strong>{{ card?.name ?? "Unread card" }}</strong>
      </div>
    </div>
    <p v-else class="empty">
      Augments will appear here when an offer is detected in Mayhem.
    </p>
  </SectionCard>
  <SectionCard
    v-if="s?.game?.isMayhem"
    title="Augment notebook"
    subtitle="Confirm your choices from recognized cards. Shared categories appear on later offers."
  >
    <div v-if="s.augments.seenCards.length" class="offer-list">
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
  </SectionCard>
</template>
