<script setup lang="ts">
import { rarity } from "../format";
import type { AugmentCard, AugmentReference } from "../types";
const props = defineProps<{
  card: AugmentCard | null;
  stats?: AugmentReference;
  icon?: string;
  simple: boolean;
  categoryFit: string;
}>();
const popularity = computed(() => props.stats?.popularity);
const frequency = (value: number | null | undefined) =>
  value == null ? "\u2014" : `${(value * 100).toFixed(1)}%`;
const sample = (value: number | null | undefined) =>
  value == null
    ? "\u2014"
    : new Intl.NumberFormat(undefined, {
        notation: "compact",
        maximumFractionDigits: 1,
      }).format(value);
const source = computed(() =>
  popularity.value
    ? "ARAMKit \u00b7 champion picks"
    : props.card
      ? props.stats
        ? "No champion data"
        : rarity(props.card.rarity).label
      : "Waiting for OCR",
);
</script>
<template>
  <div
    class="ov-detail-card"
    :data-pick-tier="popularity?.tier"
    :style="{ '--rarity': card ? rarity(card.rarity).color : '#718079' }"
  >
    <div class="ov-detail-header">
      <div class="ov-detail-icon">
        <img v-if="icon" :src="icon" alt="" />
        <span v-else aria-hidden="true">&#x2726;</span>
      </div>
      <div class="ov-detail-title">
        <strong>{{ card?.name ?? "Reading augment\u2026" }}</strong>
        <small>
          {{ source }}
          <span v-if="categoryFit">&middot; {{ categoryFit }} fit</span>
        </small>
      </div>
      <div v-if="popularity" class="ov-popularity">
        <div class="ov-popularity-rank">
          <strong>{{ popularity.rank }}/{{ popularity.total }}</strong>
          <small v-if="popularity.ranked < popularity.total">
            {{ popularity.ranked }} ranked
          </small>
          <small v-else>Pick rank</small>
        </div>
        <span class="ov-popularity-tier" aria-label="Pick tier">
          {{ popularity.tier }}
        </span>
      </div>
    </div>
    <div v-if="!simple && card" class="ov-detail-metrics">
      <div>
        <small>Pick share</small>
        <strong>{{ frequency(popularity?.pickShare) }}</strong>
      </div>
      <div>
        <small>Picks</small>
        <strong>
          {{ sample(popularity?.sampleCount) }}
          <span v-if="popularity?.lowSample" class="ov-detail-warning">
            low
          </span>
        </strong>
      </div>
    </div>
  </div>
</template>
