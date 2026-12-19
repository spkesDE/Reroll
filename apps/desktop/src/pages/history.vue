<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import type { MatchRecord } from "../types";
const matches = ref<MatchRecord[]>([]);
const error = ref("");
const filter = ref("all");
const { snapshot: s } = useEngine();
async function load() {
  try {
    matches.value = (await invoke<MatchRecord[]>("get_history")).filter(
      (m) => m.mode === "mayhem" || m.mode === "mayhem-classic",
    );
    error.value = "";
  } catch (e) {
    error.value = String(e);
  }
}
watch(() => s.value?.game === null, load, { immediate: true });
const visible = computed(() =>
  matches.value.filter(
    (m) => filter.value === "all" || m.mode === filter.value,
  ),
);
const completed = computed(() =>
  visible.value.filter((m) => m.result === "Win" || m.result === "Lose"),
);
const wins = computed(
  () => completed.value.filter((m) => m.result === "Win").length,
);
const mean = computed(() =>
  completed.value.length
    ? (
        completed.value.reduce((sum, m) => sum + m.duration, 0) /
        completed.value.length /
        60
      ).toFixed(1) + "m"
    : "—",
);
const kda = computed(() => {
  const recorded = completed.value.filter(
    (m) => m.kills !== null && m.deaths !== null && m.assists !== null,
  );
  return recorded.length
    ? (
        recorded.reduce(
          (sum, m) => sum + (m.kills ?? 0) + (m.assists ?? 0),
          0,
        ) /
        Math.max(
          1,
          recorded.reduce((sum, m) => sum + (m.deaths ?? 0), 0),
        )
      ).toFixed(2)
    : "—";
});
function date(t: number) {
  return new Date(t * 1000).toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });
}
</script>
<template>
  <header class="page-heading">
    <div>
      <h1>Match history</h1>
      <p class="muted">Your observed matches, saved on this computer.</p>
    </div>
    <button @click="load">Refresh</button>
  </header>
  <div class="toolbar">
    <div class="segmented">
      <button
        v-for="f in ['all', 'mayhem', 'mayhem-classic']"
        :key="f"
        :class="{ selected: filter === f }"
        @click="filter = f"
      >
        {{
          f === "all" ? "All modes" : f === "mayhem" ? "Mayhem" : "Classic-ish"
        }}
      </button>
    </div>
  </div>
  <div class="metrics history-metrics">
    <div>
      <span>Matches</span>
      <strong>{{ visible.length }}</strong>
      <small>Recorded locally</small>
    </div>
    <div>
      <span>Win rate</span>
      <strong>
        {{
          completed.length
            ? Math.round((100 * wins) / completed.length) + "%"
            : "—"
        }}
      </strong>
      <small>{{ wins }} / {{ completed.length }} known results</small>
    </div>
    <div>
      <span>KDA</span>
      <strong>{{ kda }}</strong>
      <small>Known results</small>
    </div>
    <div>
      <span>Average duration</span>
      <strong>{{ mean }}</strong>
      <small>Completed games</small>
    </div>
  </div>
  <SectionCard title="Recent matches">
    <p v-if="error" class="error">{{ error }}</p>
    <p v-if="!visible.length" class="empty">
      Play a Mayhem match with Reroll running to start your history.
    </p>
    <table v-else>
      <thead>
        <tr>
          <th>Champion</th>
          <th>Mode</th>
          <th>Result</th>
          <th>K / D / A</th>
          <th>Played</th>
        </tr>
      </thead>
      <tbody>
        <tr v-for="m in visible" :key="m.id">
          <td>
            <strong>{{ m.champion }}</strong>
            <small class="table-secondary">
              {{ m.patch ?? "Patch unknown" }}
            </small>
          </td>
          <td>{{ m.mode === "mayhem" ? "Mayhem" : "Classic-ish" }}</td>
          <td>
            <span
              :class="
                m.result === 'Win'
                  ? 'success'
                  : m.result === 'Lose'
                    ? 'error'
                    : 'muted'
              "
            >
              {{ m.result ?? "Unknown" }}
            </span>
          </td>
          <td>
            {{ m.kills ?? "—" }} / {{ m.deaths ?? "—" }} /
            {{ m.assists ?? "—" }}
          </td>
          <td>{{ date(m.endedAt) }}</td>
        </tr>
      </tbody>
    </table>
  </SectionCard>
</template>
