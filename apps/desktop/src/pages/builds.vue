<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import type { BuildView, ChampionTable, OpggGuide } from "../types";
const { snapshot: s } = useEngine();
const table = shallowRef<ChampionTable | null>(null);
const build = shallowRef<BuildView | null>(null);
const guide = shallowRef<OpggGuide | null>(null);
const champion = ref<number | null>(null);
const error = ref("");
const exported = ref("");
const loading = ref(false);
let request = 0;
let tableRequest = 0;
async function refresh() {
  const id = ++tableRequest;
  try {
    const result = await invoke<ChampionTable>("get_champion_table", {
      mode: "mayhem",
    });
    if (id !== tableRequest) return;
    table.value = result;
    if (champion.value === null)
      champion.value = s.value?.champion.championId ?? null;
  } catch (e) {
    if (id === tableRequest) error.value = String(e);
  }
}
watch(
  [
    () => s.value?.dataset.patch,
    () => s.value?.providers.opgg,
    () => s.value?.providers.mayhem,
  ],
  refresh,
  { immediate: true },
);
async function loadGuide(refreshData = false) {
  const id = ++request;
  error.value = "";
  exported.value = "";
  if (champion.value === null) {
    build.value = null;
    guide.value = null;
    return;
  }
  loading.value = true;
  try {
    const result = await invoke<BuildView | null>("get_build", {
      championId: champion.value,
    });
    const opgg = await invoke<OpggGuide | null>("get_opgg_guide", {
      championId: champion.value,
      refresh: refreshData,
    }).catch((e) => {
      if (refreshData && id === request) error.value = String(e);
      return null;
    });
    if (id === request) {
      build.value = result;
      guide.value = opgg;
    }
  } catch (e) {
    if (id === request) error.value = String(e);
  } finally {
    if (id === request) loading.value = false;
  }
}
watch(
  [champion, () => s.value?.dataset.patch, () => s.value?.providers.opgg],
  () => {
    build.value = null;
    guide.value = null;
    void loadGuide();
  },
  { immediate: true },
);
async function exportBuild() {
  if (champion.value === null) return;
  try {
    exported.value = await invoke<string>("export_build", {
      championId: champion.value,
    });
  } catch (e) {
    error.value = String(e);
  }
}
const item = (id: number) =>
  (build.value?.items ?? guide.value?.items)?.[String(id)] ?? `Item #${id}`;
const inContext = computed(
  () =>
    champion.value !== null &&
    champion.value === s.value?.champion.championId &&
    s.value?.game?.isMayhem,
);
const tags = computed(
  () =>
    new Set(
      (s.value?.augments.seenCards ?? [])
        .filter((card) => s.value?.augments.selectedIds.includes(card.id))
        .flatMap((card) => card.tags),
    ),
);
function categoryFit(key: string) {
  const reasons: string[] = [];
  if (tags.value.has("kResilience") && ["tank", "bruiser"].includes(key))
    reasons.push("Resilience");
  if (tags.value.has("kUtility") && ["utility", "tank"].includes(key))
    reasons.push("Utility");
  if (
    tags.value.has("kDamage") &&
    ["ad", "ap", "crit", "lethality", "on_hit", "hybrid"].includes(key)
  )
    reasons.push("Damage");
  return reasons.join(" · ");
}
const displayBuilds = computed(() => {
  const rows = build.value?.archetypes ?? [];
  return inContext.value
    ? [...rows].sort(
        (a, b) =>
          categoryFit(b.key).split(" · ").filter(Boolean).length -
          categoryFit(a.key).split(" · ").filter(Boolean).length,
      )
    : rows;
});
function defenseFit(id: number) {
  if (!inContext.value) return "";
  const damage = s.value?.anvil.enemyDamage;
  const c = build.value?.categories[String(id)] ?? [];
  if (!damage) return "";
  if (damage.physical > damage.magic + 0.15 && c.includes("Armor"))
    return "Armor option";
  if (damage.magic > damage.physical + 0.15 && c.includes("SpellBlock"))
    return "Magic resist option";
  if (damage.trueDamage > 0.25 && c.includes("Health")) return "Health option";
  return "";
}
function situational(a: NonNullable<BuildView>["archetypes"][number]) {
  return [...a.boots, ...a.situational]
    .sort((a, b) => Number(!!defenseFit(b.id)) - Number(!!defenseFit(a.id)))
    .slice(0, 12);
}
</script>
<template>
  <header class="page-heading">
    <div>
      <h1>Builds</h1>
      <p class="muted">Explore item options and balance modifiers.</p>
    </div>
  </header>
  <SectionCard title="Champion builds">
    <template #action>
      <span v-if="build || guide" class="source-label">
        {{ (build ?? guide)?.source }} · {{ (build ?? guide)?.patch }}
      </span>
    </template>
    <label class="field">
      Champion
      <select v-model="champion">
        <option :value="null">Select a champion</option>
        <option
          v-for="c in [...(table?.champions ?? [])].sort((a, b) =>
            a.name.localeCompare(b.name),
          )"
          :key="c.id"
          :value="c.id"
        >
          {{ c.name }}
        </option>
      </select>
    </label>
    <p v-if="error" class="error">{{ error }}</p>
    <div
      v-if="
        !guide &&
        champion !== null &&
        !loading &&
        s?.providers.opgg !== 'Disabled'
      "
      class="row"
    >
      <button class="primary" @click="loadGuide(true)" :disabled="!!s?.game">
        Load OP.GG guide
      </button>
      <span class="muted">Cached for this patch. Fetch while idle.</span>
    </div>
    <p v-if="!build && !guide" class="empty">
      {{
        loading
          ? "Loading…"
          : champion === null
            ? "Select a champion to view build options."
            : "Mayhem build data unavailable."
      }}
    </p>
    <p v-if="build?.stale" class="notice">
      Cached build from an earlier patch.
    </p>
    <div v-if="build" class="row">
      <button @click="exportBuild">Export item sets</button>
      <span v-if="exported" class="muted path">Saved to {{ exported }}</span>
    </div>
  </SectionCard>
  <SectionCard
    v-if="inContext"
    title="Current match context"
    subtitle="Category fit is based on your confirmed augment choices."
  >
    <p v-if="tags.size" class="muted">
      {{ [...tags].map((t) => t.replace(/^k/, "")).join(" · ") }}
    </p>
    <p v-else class="muted">
      Confirm your selected augments in the overview to see category matches.
    </p>
    <p v-if="s?.anvil.enemyDamage">
      Enemy composition · {{ Math.round(s.anvil.enemyDamage.physical * 100) }}%
      physical · {{ Math.round(s.anvil.enemyDamage.magic * 100) }}% magic ·
      {{ Math.round(s.anvil.enemyDamage.trueDamage * 100) }}% true damage.
      Compare defensive options accordingly.
    </p>
  </SectionCard>
  <div v-if="build" class="build-grid">
    <SectionCard
      v-for="a in displayBuilds"
      :key="a.key"
      :title="a.key.replaceAll('_', ' ')"
      :subtitle="`${(a.pickRate * 100).toFixed(1)}% pick rate · ${a.sampleCount.toLocaleString()} games`"
    >
      <p v-if="inContext && categoryFit(a.key)" class="success">
        Category fit · {{ categoryFit(a.key) }}
      </p>
      <h3>Core</h3>
      <div class="item-list">
        <div v-for="id in a.core" :key="id" class="item-chip">
          <span>{{ item(id) }}</span>
        </div>
      </div>
      <h3>Starting items</h3>
      <div
        v-for="(starter, i) in a.starters.slice(0, 3)"
        :key="i"
        class="item-list"
      >
        <span v-for="id in starter.items" :key="id" class="item-chip">
          {{ item(id) }}
        </span>
      </div>
      <h3>Boots & situational</h3>
      <div class="item-list">
        <span
          v-for="i in situational(a)"
          :key="i.id"
          class="item-chip"
          :class="{ 'item-fit': defenseFit(i.id) }"
        >
          {{ item(i.id) }}
          <small v-if="defenseFit(i.id)">· {{ defenseFit(i.id) }}</small>
        </span>
      </div>
    </SectionCard>
  </div>
  <template v-if="guide">
    <SectionCard title="Mayhem balance modifiers">
      <dl class="details">
        <template v-for="m in guide.balance" :key="m.label">
          <dt>{{ m.label }}</dt>
          <dd>{{ m.value === "-" ? "—" : m.value }}</dd>
        </template>
      </dl>
      <p v-if="!guide.balance.length" class="empty">
        Balance data unavailable.
      </p>
    </SectionCard>
    <SectionCard title="OP.GG Mayhem core items">
      <div v-for="(b, i) in guide.builds" :key="i" class="setting-row">
        <div class="item-list">
          <span v-for="id in b.core" :key="id" class="item-chip">
            {{ item(id) }}
          </span>
        </div>
        <span class="muted">
          {{
            b.pickRate !== null
              ? (b.pickRate * 100).toFixed(1) + "% picked"
              : "Published item path"
          }}{{
            b.sampleCount !== null
              ? " · " + b.sampleCount.toLocaleString() + " games"
              : ""
          }}
        </span>
      </div>
      <p v-if="!guide.builds.length" class="empty">Core builds unavailable.</p>
    </SectionCard>
  </template>
</template>
