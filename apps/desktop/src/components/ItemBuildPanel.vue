<script setup lang="ts">
import type { BuildItem, BuildOption, ItemBuildView } from "../types";
const props = defineProps<{
  build: ItemBuildView;
  icons: Record<string, string>;
  /** Game time, to show starters only in the opening seconds. */
  gameTime: number;
  /** Icons only: no names, labels or rates. */
  compact?: boolean;
  /** The dragged place: top-left corner as fractions of the window. Null is the default place. */
  position?: [number, number] | null;
  /** Alt + Caps Lock is held: the panel can be dragged. */
  movable?: boolean;
  /** The build selector takes clicks: Alt + Caps Lock is held, or this is the companion window. */
  selectable?: boolean;
}>();
const emit = defineEmits<{
  moved: [position: [number, number]];
  /** A build path by its key, or null for the automatic order. */
  choose: [key: string | null];
}>();

const root = ref<HTMLElement | null>(null);
/** Where it is while being dragged, before the drop is saved. */
const dragged = ref<[number, number] | null>(null);
let grab: { dx: number; dy: number } | null = null;
const place = computed(() => dragged.value ?? props.position ?? null);
const placed = computed(() =>
  place.value
    ? {
        left: `${place.value[0] * 100}vw`,
        top: `${place.value[1] * 100}vh`,
        right: "auto",
      }
    : undefined,
);
/** The top-left corner for a pointer at (x, y), kept fully inside the window. */
function at(x: number, y: number): [number, number] {
  const box = root.value?.getBoundingClientRect();
  const w = innerWidth || 1;
  const h = innerHeight || 1;
  const maxX = Math.max(0, 1 - (box?.width ?? 0) / w);
  const maxY = Math.max(0, 1 - (box?.height ?? 0) / h);
  const clamp = (v: number, max: number) => Math.min(Math.max(v, 0), max);
  return [
    clamp((x - (grab?.dx ?? 0)) / w, maxX),
    clamp((y - (grab?.dy ?? 0)) / h, maxY),
  ];
}
function startDrag(e: PointerEvent) {
  if (!props.movable || !root.value || e.button !== 0) return;
  const box = root.value.getBoundingClientRect();
  grab = { dx: e.clientX - box.left, dy: e.clientY - box.top };
  root.value.setPointerCapture(e.pointerId);
  dragged.value = at(e.clientX, e.clientY);
  e.preventDefault();
}
function drag(e: PointerEvent) {
  if (grab) dragged.value = at(e.clientX, e.clientY);
}
function drop() {
  if (!grab) return;
  grab = null;
  if (dragged.value) emit("moved", dragged.value);
}
// Letting go of the keys mid-drag ends it where it is.
watch(
  () => props.movable,
  (on) => {
    if (!on) drop();
  },
);
// The saved place arrived: stop showing the local one.
watch(
  () => props.position,
  () => {
    if (!grab) dragged.value = null;
  },
);
const primary = computed(
  () =>
    props.build.options.find((o) => o.key === props.build.selected) ??
    props.build.options[0],
);
/** The panel shows two other paths, two boots and six situational items; the builds page all. */
const alternatives = computed(() =>
  props.build.options.filter((o) => o !== primary.value).slice(0, 2),
);
/** The list keeps one order whatever is bought or chosen, so no row moves under the pointer. */
const paths = computed(() =>
  [...props.build.options].sort(
    (a, b) =>
      a.source.localeCompare(b.source) ||
      (b.pickRate ?? 0) - (a.pickRate ?? 0) ||
      a.key.localeCompare(b.key),
  ),
);
const boots = computed(() => primary.value?.boots.slice(0, 2) ?? []);
const situational = computed(
  () => primary.value?.situational.slice(0, 6) ?? [],
);
const nextItem = (o: BuildOption) =>
  o.core.find((i) => i.id === o.next) ?? null;
const icon = (i: BuildItem) => props.icons[String(i.id)];
const name = (i: BuildItem) => i.name ?? `Item #${i.id}`;
/** Short labels for the defensive hints, so they fit under a tile. */
const NOTE: Record<string, string> = {
  Armor: "Armor",
  "Magic resist": "MR",
  Health: "HP",
};
const note = (n: string) => NOTE[n] ?? n;
const percent = (v: number) => `${(v * 100).toFixed(1)}%`;
const games = (v: number) =>
  new Intl.NumberFormat(undefined, {
    notation: "compact",
    maximumFractionDigits: 1,
  }).format(v);
const opening = computed(
  () => props.gameTime < 90 && (primary.value?.ownedCore ?? 0) === 0,
);
</script>
<template>
  <aside
    v-if="primary && compact"
    ref="root"
    class="ov-build compact"
    :class="{ movable }"
    :style="placed"
    @pointerdown="startDrag"
    @pointermove="drag"
    @pointerup="drop"
    @pointercancel="drop"
    :aria-label="`Core items, ${primary.label}, ${primary.source} ${primary.patch}`"
  >
    <!-- One vertical strip of the main path's core items: no order, no next marker, no labels. Owned
         items stay dimmed with their check. No text but the path's name below, at the user's request: the source and
         patch are in the aria-label, the full panel and the companion window.
         -->
    <div class="ov-build-items">
      <ItemTile
        v-for="i in primary.core"
        :key="i.id"
        :item="i"
        :icon="icon(i)"
      />
    </div>
    <BuildSelect
      v-if="paths.length > 1"
      :options="paths"
      :selected="primary.key"
      :chosen="build.chosen"
      :icons="icons"
      :selectable="selectable"
      compact
      @choose="emit('choose', $event)"
    />
  </aside>
  <aside
    v-else-if="primary"
    ref="root"
    class="ov-build"
    :class="{ movable }"
    :style="placed"
    aria-label="Item build"
    @pointerdown="startDrag"
    @pointermove="drag"
    @pointerup="drop"
    @pointercancel="drop"
  >
    <header class="ov-build-head">
      <div>
        <strong>Item build</strong>
        <small>
          {{ primary.source }} · {{ primary.patch }}
          <span v-if="primary.stale" class="warn">· earlier patch</span>
        </small>
      </div>
      <span v-if="build.isDead" class="ov-respawn">
        {{ Math.ceil(build.respawnTimer) }}s
      </span>
    </header>

    <template v-if="paths.length > 1">
      <BuildSelect
        :options="paths"
        :selected="primary.key"
        :chosen="build.chosen"
        :icons="icons"
        :selectable="selectable"
        @choose="emit('choose', $event)"
      />
      <small v-if="!selectable" class="ov-build-label">
        Hold Alt + Caps Lock and click to switch
      </small>
    </template>

    <section class="ov-build-primary">
      <div class="ov-build-option-head">
        <strong>{{ primary.label }}</strong>
        <span v-for="f in primary.fit" :key="f" class="ov-pill">
          {{ f }} fit
        </span>
        <small v-if="primary.pickRate !== null && primary.sampleCount !== null">
          {{ percent(primary.pickRate) }} picked ·
          {{ games(primary.sampleCount) }} games
        </small>
        <small v-else>Published path</small>
      </div>

      <div v-if="nextItem(primary)" class="ov-next">
        <ItemTile
          :item="nextItem(primary)!"
          :icon="icon(nextItem(primary)!)"
          size="lg"
          next
        />
        <div>
          <small>Next core item</small>
          <strong>{{ name(nextItem(primary)!) }}</strong>
          <em>{{ primary.ownedCore }}/{{ primary.core.length }} core owned</em>
        </div>
      </div>
      <p v-else class="ov-build-done">Core path complete</p>

      <div v-if="opening && primary.starters.length" class="ov-build-row">
        <small>Start</small>
        <div class="ov-build-items">
          <ItemTile
            v-for="i in primary.starters"
            :key="i.id"
            :item="i"
            :icon="icon(i)"
            size="sm"
          />
        </div>
      </div>
      <div class="ov-build-row">
        <small>Core</small>
        <div class="ov-build-items path">
          <ItemTile
            v-for="i in primary.core"
            :key="i.id"
            :item="i"
            :icon="icon(i)"
            :next="i.id === primary.next"
          />
        </div>
      </div>
      <div v-if="boots.length" class="ov-build-row">
        <small>Boots</small>
        <div class="ov-build-items">
          <span v-for="i in boots" :key="i.id" class="ov-situational">
            <ItemTile :item="i" :icon="icon(i)" size="sm" />
            <em v-if="i.note">{{ note(i.note) }}</em>
          </span>
        </div>
      </div>
      <div v-if="situational.length" class="ov-build-row">
        <small>Situational</small>
        <div class="ov-build-items wrap">
          <span v-for="i in situational" :key="i.id" class="ov-situational">
            <ItemTile :item="i" :icon="icon(i)" size="sm" />
            <em v-if="i.note">{{ note(i.note) }}</em>
          </span>
        </div>
      </div>
    </section>

    <section v-if="alternatives.length" class="ov-build-alts">
      <small class="ov-build-label">Other paths</small>
      <div v-for="o in alternatives" :key="o.key" class="ov-build-alt">
        <div class="ov-build-alt-head">
          <strong>{{ o.label }}</strong>
          <small v-if="o.pickRate !== null">{{ percent(o.pickRate) }}</small>
        </div>
        <div class="ov-build-items path">
          <ItemTile
            v-for="i in o.core"
            :key="i.id"
            :item="i"
            :icon="icon(i)"
            :next="i.id === o.next"
            size="sm"
          />
        </div>
      </div>
    </section>
  </aside>
</template>
