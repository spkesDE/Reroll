<script setup lang="ts">
import { rarity } from "../format";
import type { AugmentCard, AugmentReference } from "../types";
const props = defineProps<{
  card: AugmentCard | null;
  stats?: AugmentReference;
  icon?: string;
  simple: boolean;
  categoryFit: string;
  /** The offer's most-picked card for this champion. Popularity only, never performance. */
  mostPicked?: boolean;
  /** The provider the numbers are from. */
  source?: string | null;
}>();
const popularity = computed(() => props.stats?.popularity);
/** What the pick tier means, in popularity terms only (docs/providers.md). */
const TIER_TEXT = {
  S: "Top pick",
  A: "Frequently picked",
  B: "Common pick",
  C: "Occasional pick",
  D: "Rarely picked",
} as const;
const frequency = (value: number | null | undefined) =>
  value == null ? "\u2014" : `${(value * 100).toFixed(1)}%`;
const sample = (value: number | null | undefined) =>
  value == null
    ? "\u2014"
    : new Intl.NumberFormat(undefined, {
        notation: "compact",
        maximumFractionDigits: 1,
      }).format(value);
const subtitle = computed(() => {
  const parts: string[] = [];
  if (!props.card) parts.push("Waiting for OCR");
  else if (popularity.value) parts.push(TIER_TEXT[popularity.value.tier]);
  else
    parts.push(
      props.stats ? "No champion data" : rarity(props.card.rarity).label,
    );
  const p = popularity.value;
  // The rank and its population first, so the ellipsis can only hide the fit and the source.
  if (props.simple && p)
    parts.push(
      `#${p.rank}/${p.total}${p.ranked < p.total ? ` (${p.ranked} ranked)` : ""}`,
    );
  if (props.categoryFit) parts.push(`${props.categoryFit} fit`);
  if (props.simple && p && props.source) parts.push(props.source);
  return parts.join(" \u00b7 ");
});
</script>
<template>
  <div
    class="ov-aug"
    :class="{ 'is-top': mostPicked }"
    :data-pick-tier="popularity?.tier"
    :style="{ '--rarity': card ? rarity(card.rarity).color : '#718079' }"
  >
    <div class="ov-aug-head">
      <div class="ov-aug-icon">
        <img v-if="icon" :src="icon" alt="" />
        <span v-else aria-hidden="true">&#x2726;</span>
      </div>
      <div class="ov-aug-title">
        <div class="ov-aug-name">
          <strong>{{ card?.name ?? "Reading augment\u2026" }}</strong>
          <span v-if="mostPicked" class="ov-pill">Most picked</span>
        </div>
        <small>{{ subtitle }}</small>
      </div>
      <span
        v-if="popularity"
        class="ov-tier-square"
        :aria-label="`Pick tier ${popularity.tier}`"
      >
        {{ popularity.tier }}
      </span>
    </div>
    <div v-if="!simple && card && popularity" class="ov-aug-metrics">
      <span>
        <small>Pick rank</small>
        <strong>{{ popularity.rank }}/{{ popularity.total }}</strong>
        <em v-if="popularity.ranked < popularity.total">
          {{ popularity.ranked }} ranked
        </em>
      </span>
      <span>
        <small>Share</small>
        <strong>{{ frequency(popularity.pickShare) }}</strong>
      </span>
      <span v-if="popularity.sampleCount !== null">
        <small>Picks</small>
        <strong>{{ sample(popularity.sampleCount) }}</strong>
        <em v-if="popularity.lowSample" class="warn">low</em>
      </span>
      <span class="ov-aug-source">{{ source }}</span>
    </div>
  </div>
</template>
