<script setup lang="ts">
import { rarity } from "../format";
import type { AugmentCard, AugmentReference } from "../types";
const props = defineProps<{
  card: AugmentCard | null;
  stats?: AugmentReference;
  icon?: string;
  rank?: { rank: number; size: number };
  stage: number;
  simple: boolean;
  categoryFit: string;
}>();
const frequency = (value: number | null | undefined) =>
  value == null ? "—" : `${(value * 100).toFixed(1)}%`;
const sample = (value: number | null | undefined) =>
  value == null
    ? "—"
    : new Intl.NumberFormat(undefined, {
        notation: "compact",
        maximumFractionDigits: 1,
      }).format(value);
const source = computed(() =>
  props.stats?.source === "stage"
    ? "ARAMKit · current stage"
    : props.stats?.source === "champion"
      ? "ARAMKit · champion"
      : props.stats?.source === "global"
        ? "ARAMKit · all champions"
        : props.card
          ? rarity(props.card.rarity).label
          : "Waiting for OCR",
);
const stages = computed(() =>
  [1, 2, 3, 4].map((stage) => ({
    stage,
    info: props.stats?.byStage.find((row) => row.stage === stage),
    level: [1, 7, 11, 15][stage - 1],
  })),
);
</script>
<template>
  <div
    class="ov-detail-card"
    :class="{ 'ov-detail-compact': simple }"
    :style="{ '--rarity': card ? rarity(card.rarity).color : '#718079' }"
  >
    <div class="ov-detail-header">
      <div class="ov-detail-icon">
        <img v-if="icon" :src="icon" alt="" />
        <span v-else aria-hidden="true">✦</span>
      </div>
      <div class="ov-detail-title">
        <strong>{{ card?.name ?? "Reading augment…" }}</strong>
        <small>
          {{ source }}
          <span v-if="categoryFit">· {{ categoryFit }} fit</span>
        </small>
      </div>
      <div
        v-if="rank"
        class="ov-detail-badge"
        :class="{ 'ov-detail-top': rank.rank === 1 }"
      >
        <strong>#{{ rank.rank }}/{{ rank.size }}</strong>
        <small>Pick rank</small>
      </div>
    </div>
    <template v-if="!simple && card">
      <div class="ov-detail-metrics">
        <div>
          <small>Pick rate</small>
          <strong>{{ frequency(stats?.pickRate) }}</strong>
        </div>
        <div>
          <small>Sample</small>
          <strong>
            {{ sample(stats?.sampleCount) }}
            <span v-if="stats?.lowSample" class="ov-detail-warning">low</span>
          </strong>
        </div>
        <div>
          <small>Stage</small>
          <strong>{{ stage }} / 4</strong>
        </div>
      </div>
      <div v-if="stats?.byStage.length" class="ov-stage-grid">
        <div
          v-for="entry in stages"
          :key="entry.stage"
          :class="{
            'ov-stage-current': entry.stage === stage,
            'ov-stage-low': entry.info?.lowSample,
          }"
        >
          <small>
            {{
              entry.stage === 1
                ? "Start"
                : `Lv ${entry.info?.level ?? entry.level}`
            }}
          </small>
          <strong>{{ frequency(entry.info?.pickRate) }}</strong>
        </div>
      </div>
    </template>
  </div>
</template>
