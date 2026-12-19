<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import type { ChampionTable, GameMode } from "../types";
const { snapshot: s, config: cfg } = useEngine();
const mode = ref<GameMode>("mayhem");
const query = ref("");
const table = shallowRef<ChampionTable | null>(null);
let request = 0;
const error = ref("");
async function load() {
  const id = ++request;
  error.value = "";
  table.value = null;
  try {
    const result = await invoke<ChampionTable>("get_champion_table", {
      mode: mode.value,
    });
    if (id === request) table.value = result;
  } catch (e) {
    if (id === request) error.value = String(e);
  }
}
watch(
  [
    mode,
    () => s.value?.dataset.patch,
    () => s.value?.dataset.checkedAt,
    () => s.value?.providers.opgg,
    () => s.value?.providers.mayhem,
    () => cfg.value?.statsProvider,
  ],
  load,
  { immediate: true, deep: true },
);
const rows = computed(
  () =>
    table.value?.champions
      .filter((row) =>
        row.name.toLowerCase().includes(query.value.toLowerCase()),
      )
      .sort((a, b) => a.rank - b.rank) ?? [],
);
</script>
<template>
  <header class="page-heading">
    <div>
      <h1>Champions</h1>
      <p class="muted">Explore patch-specific champion statistics.</p>
    </div>
  </header>
  <SectionCard title="Champion rankings">
    <template #action>
      <span v-if="table?.source" class="source-label">
        {{ table.source }} · {{ table.patch }}
      </span>
    </template>
    <div class="toolbar">
      <input
        v-model="query"
        placeholder="Search champions"
        aria-label="Search champions"
      />
    </div>
    <p v-if="error" class="error">{{ error }}</p>
    <div v-if="!rows.length" class="empty">
      {{
        table?.error ??
        (query
          ? "No champions match your search."
          : "Rankings are unavailable for this mode.")
      }}
    </div>
    <template v-else>
      <p v-if="table?.stale" class="notice">
        Cached data · verify the patch before using these figures.
      </p>
      <table>
        <thead>
          <tr>
            <th>Rank</th>
            <th>Champion</th>
            <th>Tier</th>
            <th>Win rate</th>
            <th>Pick rate</th>
          </tr>
        </thead>
        <tbody>
          <tr v-for="row in rows" :key="row.id">
            <td class="mono">{{ row.rank }}</td>
            <td>
              <strong>{{ row.name }}</strong>
            </td>
            <td>
              <span class="tier-tag" :data-tier="row.tier">
                {{ row.tier ?? "—" }}
              </span>
            </td>
            <td>
              {{
                row.winRate === null
                  ? "—"
                  : (row.winRate * 100).toFixed(2) + "%"
              }}
            </td>
            <td>
              {{
                row.pickRate === null
                  ? "—"
                  : (row.pickRate * 100).toFixed(2) + "%"
              }}
            </td>
          </tr>
        </tbody>
      </table>
    </template>
  </SectionCard>
</template>
