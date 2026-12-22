<script setup lang="ts">
import type { BuildOption } from "../types";
const props = defineProps<{
  options: BuildOption[];
  /** The key of the path on show. */
  selected: string;
  /** It was chosen by hand; otherwise the automatic order picked it. */
  chosen: boolean;
  icons: Record<string, string>;
  /** Takes clicks. */
  selectable?: boolean;
  /** Small, under the icon strip: rows of icons only. */
  compact?: boolean;
}>();
const emit = defineEmits<{ choose: [key: string | null] }>();

const root = ref<HTMLElement | null>(null);
const list = ref<HTMLElement | null>(null);
const open = ref(false);
/** The list opens centred below; at an edge of the window it moves in, or opens upwards. */
const shift = ref(0);
const up = ref(false);
const current = computed(() =>
  props.options.find((o) => o.key === props.selected),
);
/** Under the icon strip there is room for about six letters, and the number tells the paths apart. */
const name = computed(() =>
  props.compact
    ? current.value?.label.replace("OP.GG", "GG")
    : current.value?.label,
);
/** The path on show is already in the panel, so the list holds the others. */
const others = computed(() =>
  props.options.filter((o) => o.key !== props.selected),
);
async function toggle() {
  shift.value = 0;
  up.value = false;
  open.value = !open.value;
  await nextTick();
  const box = list.value?.getBoundingClientRect();
  const button = root.value?.getBoundingClientRect();
  if (!box || !button) return;
  const edge = 6;
  if (box.right > innerWidth - edge)
    shift.value = innerWidth - edge - box.right;
  else if (box.left < edge) shift.value = edge - box.left;
  up.value = box.bottom > innerHeight - edge && button.top > box.height;
}
function choose(key: string | null) {
  open.value = false;
  emit("choose", key);
}
// Letting go of the keys closes it: the list could no longer be clicked.
watch(
  () => props.selectable,
  (on) => {
    if (!on) open.value = false;
  },
);
</script>
<template>
  <!-- A press in here must not start dragging the panel. -->
  <div
    ref="root"
    class="ov-select"
    :class="{ compact, up }"
    @pointerdown.stop
    @keydown.esc="open = false"
  >
    <button
      type="button"
      class="ov-select-button"
      :disabled="!selectable"
      :aria-expanded="open"
      :aria-label="`Build path: ${current?.label ?? 'none'}`"
      @click="toggle"
    >
      <span>
        {{ name }}
        <small v-if="!chosen && !compact">Auto</small>
      </span>
      <span class="ov-select-arrow" aria-hidden="true">▾</span>
    </button>
    <div
      v-if="open"
      ref="list"
      class="ov-select-list"
      role="group"
      aria-label="Builds"
      :style="{ '--shift': `${shift}px` }"
    >
      <button v-if="chosen" type="button" @click="choose(null)">
        <small>Auto</small>
      </button>
      <button
        v-for="o in others"
        :key="o.key"
        type="button"
        :aria-label="`${o.label}, ${o.source} ${o.patch}`"
        :title="`${o.label} · ${o.source}`"
        @click="choose(o.key)"
      >
        <small v-if="!compact">{{ o.label }}</small>
        <span class="ov-build-items">
          <ItemTile
            v-for="i in o.core"
            :key="i.id"
            :item="i"
            :icon="icons[String(i.id)]"
            :size="compact ? undefined : 'sm'"
          />
        </span>
      </button>
    </div>
  </div>
</template>
