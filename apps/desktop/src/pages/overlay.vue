<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import type { CardAnchor, AugmentCard, AugmentReference } from "../types";
const { snapshot: s } = useEngine();
const statsById = computed(() => {
  const map = new Map<number, AugmentReference>();
  for (const row of s.value?.stats.offer?.augments ?? []) map.set(row.id, row);
  return map;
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
        :data-tier="slot.stats?.tier"
        :data-stale="s.champSelect.freshness === 'stale'"
        :title="`${s.champSelect.source ?? 'Champion statistics'} ${s.champSelect.dataPatch}${s.champSelect.freshness === 'stale' ? ' (cached)' : ''}`"
        :style="{
          left: `${(slot.x + slot.width / 2) * 100}%`,
          top: `${(slot.y + (slot.surface === 'strip' ? 0 : slot.height / 2)) * 100}%`,
          '--champion-slot-width': `${slot.width * 100}vw`,
        }"
      >
        <span class="ov-tier">{{ slot.stats?.tier ?? "\u2014" }}</span>
        <strong class="ov-champ-winrate" aria-label="Win rate">
          {{
            slot.stats?.winRate == null
              ? "\u2014"
              : `${slot.stats.winRate.toFixed(1)}%`
          }}
        </strong>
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
