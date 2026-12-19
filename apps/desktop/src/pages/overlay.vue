<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import type { CardAnchor, AugmentCard, AugmentReference } from "../types";
const { snapshot: s } = useEngine();
const statsById = computed(() => {
  const map = new Map<number, AugmentReference>();
  for (const pool of [
    s.value?.stats.pool,
    s.value?.stats.upgradedPool,
    s.value?.stats.offer,
  ])
    for (const row of pool?.augments ?? []) map.set(row.id, row);
  return map;
});
const pickRanks = computed(() => {
  const positions = new Map<number, { rank: number; size: number }>();
  for (const pool of [s.value?.stats.pool, s.value?.stats.upgradedPool]) {
    const rows = (pool?.augments ?? [])
      .filter(
        (a) =>
          a.block === "champion" &&
          a.pickRate !== null &&
          (!a.availableStages.length ||
            a.availableStages.includes(s.value?.augments.offer?.stage ?? 0)),
      )
      .sort((a, b) => (b.pickRate ?? 0) - (a.pickRate ?? 0));
    let rank = 0;
    rows.forEach((a, i) => {
      if (i === 0 || rows[i - 1].pickRate !== a.pickRate) rank = i + 1;
      positions.set(a.id, { rank, size: rows.length });
    });
  }
  return positions;
});
const style = (a: CardAnchor) => {
  const width = a.cardWidth * 100;
  const offset = s.value?.options.overlayOffsetX ?? 0;
  const scale = s.value?.options.overlayScale ?? 1;
  const minimum = (s.value?.options.simpleMode ? 5 : 12) * scale;
  return {
    left: `${Math.max(width / 2, Math.min(100 - width / 2, a.centerX * 100 + offset))}%`,
    top: `${Math.min(a.cardTopY * 100 - 0.7, Math.max(minimum, a.cardTopY * 100 - 0.7 + Math.min(0, s.value?.options.overlayOffsetY ?? 0)))}%`,
    width: `${width}%`,
  };
};
const selectedTags = computed(
  () =>
    new Set(
      (s.value?.augments.seenCards ?? [])
        .filter((card) => s.value?.augments.selectedIds.includes(card.id))
        .flatMap((card) => card.tags)
        .filter((tag) =>
          [
            "kDamage",
            "kResilience",
            "kUtility",
            "kSpeed",
            "kEconomy",
            "kAlly",
          ].includes(tag),
        ),
    ),
);
function shared(card: AugmentCard | null) {
  return (
    card?.tags
      .filter((tag) => selectedTags.value.has(tag))
      .map((tag) => tag.replace(/^k/, ""))
      .join(" / ") ?? ""
  );
}
const icons = shallowRef<Record<string, string>>({});
const offerKey = computed(
  () =>
    `${s.value?.staticData.patch ?? ""}:${(s.value?.augments.offer?.cards ?? []).map((c) => c?.id ?? 0).join(",")}`,
);
let iconRequest = 0;
watch(
  offerKey,
  async () => {
    const request = ++iconRequest;
    const ids = (s.value?.augments.offer?.cards ?? []).flatMap((card) =>
      card ? [card.id] : [],
    );
    icons.value = {};
    if (!ids.length) return;
    try {
      const result = await invoke<Record<string, string>>("get_augment_icons", {
        ids,
      });
      if (request === iconRequest) icons.value = result;
    } catch (e) {
      console.debug("Cached augment icons unavailable", e);
    }
  },
  { immediate: true },
);
</script>
<template>
  <div
    v-if="s"
    class="overlay-root"
    :style="{
      opacity: s.options.overlayOpacity ?? 1,
      '--ov-scale': s.options.overlayScale ?? 1,
    }"
  >
    <template v-if="s.overlay.target === 'client'">
      <div
        v-for="slot in s.champSelect.slots.filter((v) => v.stats)"
        :key="`${slot.surface}-${slot.index}`"
        class="ov-champion"
        :class="slot.surface"
        :style="{
          left: `${slot.x * 100}%`,
          top: `${slot.y * 100}%`,
          width: `${slot.width * 100}%`,
          height: `${slot.height * 100}%`,
        }"
      >
        <span class="ov-tier" :data-tier="slot.stats?.tier">
          {{ slot.stats?.tier ?? "—" }}
        </span>
        <span v-if="!s.options.simpleMode" class="ov-champ-data">
          <strong>
            {{
              slot.stats?.winRate != null
                ? slot.stats.winRate.toFixed(1) + "% WR"
                : `#${slot.stats?.rank}`
            }}
          </strong>
          <small>
            <template v-if="slot.stats?.winRate != null">
              #{{ slot.stats.rank }}
              <template v-if="slot.stats.pickRate != null">
                · {{ slot.stats.pickRate.toFixed(1) }}% PR
              </template>
              ·
            </template>
            {{ s.champSelect.source
            }}{{ s.champSelect.freshness === "stale" ? " · cached" : "" }}
          </small>
        </span>
      </div>
    </template>
    <template v-if="s.overlay.target === 'game' && s.vision.available">
      <template v-if="s.anvil.onScreen">
        <template v-for="(card, i) in s.anvil.cards" :key="i">
          <div
            v-if="card && s.augments.cardAnchors?.[i]"
            class="ov-anvil"
            :class="{ 'ov-best': card.best }"
            :style="style(s.augments.cardAnchors[i])"
          >
            <span>◈</span>
            <strong>{{ card.name }}</strong>
            <span v-if="card.rank !== null" class="ov-detail-badge">
              <strong>#{{ card.rank }}</strong>
              <small>/ {{ s.anvil.rankOf }}</small>
            </span>
          </div>
        </template>
      </template>
      <template v-else-if="s.augments.offer">
        <template v-for="(card, i) in s.augments.offer.cards" :key="i">
          <div
            v-if="s.augments.cardAnchors?.[i]"
            class="ov-card-position"
            :style="style(s.augments.cardAnchors[i])"
          >
            <AugmentOverlayCard
              :card="card"
              :icon="card ? icons[String(card.id)] : undefined"
              :stats="card ? statsById.get(card.id) : undefined"
              :rank="card ? pickRanks.get(card.id) : undefined"
              :stage="s.augments.offer.stage"
              :simple="s.options.simpleMode"
              :category-fit="shared(card)"
            />
          </div>
        </template>
      </template>
      <div
        v-else-if="s.vision.cardsOnScreen && !s.anvil.onScreen"
        class="ov-due"
      >
        Reading augment cards…
      </div>
    </template>
  </div>
</template>
