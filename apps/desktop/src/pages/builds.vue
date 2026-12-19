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
/** The engine's recommendation for this match (engine/item_build.rs), when it is this champion's. */
const live = computed(() =>
  inContext.value && s.value?.itemBuild?.championId === champion.value
    ? s.value.itemBuild
    : null,
);
const liveIcons = useItemIcons(live);
function categoryFit(key: string) {
  return (live.value?.options.find((o) => o.key === key)?.fit ?? []).join(
    " · ",
  );
}
/** The engine's order when it has one: already-started paths and confirmed-augment fit first. */
const displayBuilds = computed(() => {
  const rows = build.value?.archetypes ?? [];
  const order = live.value?.options.map((o) => o.key) ?? [];
  const at = (key: string) =>
    order.includes(key) ? order.indexOf(key) : order.length;
  return order.length ? [...rows].sort((a, b) => at(a.key) - at(b.key)) : rows;
});
function defenseFit(id: number) {
  const note = live.value?.options
    .flatMap((o) => [...o.boots, ...o.situational])
    .find((i) => i.id === id && i.note)?.note;
  return note ? `${note} option` : "";
}
function situational(a: NonNullable<BuildView>["archetypes"][number]) {
  return [...a.boots, ...a.situational]
    .sort((a, b) => Number(!!defenseFit(b.id)) - Number(!!defenseFit(a.id)))
    .slice(0, 12);
}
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
  <SectionCard
    v-if="live"
    title="Recommended next items"
    subtitle="Your inventory against this champion's Mayhem build paths. Shown over the game while you are dead."
  >
    <div class="ov-embedded">
      <ItemBuildPanel
        :build="live"
        :icons="liveIcons"
        :game-time="s?.game?.gameTime ?? 0"
      />
    </div>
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
