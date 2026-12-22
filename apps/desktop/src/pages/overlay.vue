<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import type { CardAnchor, AugmentCard, AugmentReference } from "../types";
const { snapshot: s } = useEngine();
const statsById = computed(() => {
  const map = new Map<number, AugmentReference>();
  for (const row of s.value?.stats.offer?.augments ?? []) map.set(row.id, row);
  return map;
});
/** The offer's most-picked card, by champion pick share. Only when at least two cards have enough
 *  picks to compare; low-sample rows never take it. Popularity only, never performance. */
const mostPickedId = computed(() => {
  const rows = (s.value?.augments.offer?.cards ?? [])
    .map((card) => (card ? statsById.value.get(card.id) : undefined))
    .filter((row) => row?.popularity && !row.popularity.lowSample);
  if (rows.length < 2) return null;
  const best = rows.reduce((a, b) =>
    b!.popularity!.pickShare > a!.popularity!.pickShare ? b : a,
  );
  const ties = rows.filter(
    (r) => r!.popularity!.pickShare === best!.popularity!.pickShare,
  );
  return ties.length === 1 ? best!.id : null;
});
const itemBuild = computed(() =>
  s.value?.itemBuild?.showInOverlay ? s.value.itemBuild : null,
);
const itemIcons = useItemIcons(itemBuild);
async function chooseItemBuild(key: string | null) {
  try {
    await invoke("choose_item_build", { key });
  } catch (e) {
    console.warn("Choosing the item build failed", e);
  }
}
async function saveItemBuildPosition(position: [number, number]) {
  try {
    await invoke("set_item_build_position", { position });
  } catch (e) {
    console.warn("Saving the item build position failed", e);
  }
}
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
            class="ov-card-position"
            :style="style(s.augments.cardAnchors[i])"
          >
            <div class="ov-aug ov-anvil" :class="{ 'is-top': card.best }">
              <div class="ov-aug-head">
                <div class="ov-aug-icon"><span aria-hidden="true">◈</span></div>
                <div class="ov-aug-title">
                  <div class="ov-aug-name">
                    <strong>{{ card.name }}</strong>
                    <span v-if="card.best" class="ov-pill">Top ranked</span>
                  </div>
                  <small>
                    {{ s.anvil.group ?? "Stat anvil" }} · hand-authored ranking
                  </small>
                </div>
                <span v-if="card.rank !== null" class="ov-rank-square">
                  <strong>#{{ card.rank }}</strong>
                  <small>/{{ s.anvil.rankOf }}</small>
                </span>
              </div>
            </div>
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
              :most-picked="!!card && card.id === mostPickedId"
              :source="s.stats.source"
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
    <ItemBuildPanel
      v-if="s.overlay.target === 'game' && itemBuild"
      :build="itemBuild"
      :icons="itemIcons"
      :game-time="s.game?.gameTime ?? 0"
      :compact="s.options.itemBuildCompact"
      :position="s.options.itemBuildPosition"
      :movable="s.options.itemBuildMoving"
      :selectable="s.options.itemBuildMoving"
      @moved="saveItemBuildPosition"
      @choose="chooseItemBuild"
    />
  </div>
</template>
