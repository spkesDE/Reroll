<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
const { snapshot: s, error } = useEngine();

interface Champion {
  id: number;
  name: string;
}
/** Every champion of the patch, from the locally loaded CommunityDragon data. */
const champions = shallowRef<Champion[]>([]);
const icons = shallowRef<Record<string, string>>({});
watch(
  () => s.value?.staticData.patch,
  async () => {
    try {
      champions.value = await invoke<Champion[]>("get_champions");
      icons.value = await invoke<Record<string, string>>("get_champion_icons", {
        ids: champions.value.map((c) => c.id).slice(0, 256),
      });
    } catch (e) {
      console.debug("Champion list unavailable", e);
    }
  },
  { immediate: true },
);

const nameOf = (id: number | null | undefined) =>
  id == null
    ? null
    : (champions.value.find((c) => c.id === id)?.name ?? `Champion #${id}`);
const overrideId = computed(() => s.value?.champion.overrideId ?? null);
const detectedId = computed(() => s.value?.champion.detectedId ?? null);
const currentId = computed(() => overrideId.value ?? detectedId.value);
const current = computed(() => nameOf(currentId.value));

const query = ref("");
const open = ref(false);
const active = ref(0);
const root = ref<HTMLElement | null>(null);
const list = ref<HTMLElement | null>(null);
/** Name matches, those starting with the query first. */
const results = computed(() => {
  const q = query.value.trim().toLowerCase();
  if (!q) return champions.value;
  return champions.value
    .filter((c) => c.name.toLowerCase().includes(q))
    .sort(
      (a, b) =>
        Number(!a.name.toLowerCase().startsWith(q)) -
        Number(!b.name.toLowerCase().startsWith(q)),
    );
});
watch(query, (q) => {
  active.value = 0;
  // Typing opens the list; clearing it after a pick must not reopen it.
  if (q) open.value = true;
});

async function choose(id: number | null) {
  open.value = false;
  query.value = "";
  try {
    await invoke("set_champion_override", {
      // Picking the detected champion is the same as no override.
      championId: id === detectedId.value ? null : id,
    });
  } catch (e) {
    error.value = String(e);
  }
}
function move(step: number) {
  if (!results.value.length) return;
  open.value = true;
  active.value =
    (active.value + step + results.value.length) % results.value.length;
  void nextTick(() =>
    list.value
      ?.querySelector<HTMLElement>(`[data-index="${active.value}"]`)
      ?.scrollIntoView({ block: "nearest" }),
  );
}
function onKey(e: KeyboardEvent) {
  if (e.key === "ArrowDown") move(1);
  else if (e.key === "ArrowUp") move(-1);
  else if (e.key === "Enter" && open.value && results.value[active.value])
    void choose(results.value[active.value].id);
  else if (e.key === "Escape") open.value = false;
  else return;
  e.preventDefault();
}
function onFocusOut(e: FocusEvent) {
  if (!root.value?.contains(e.relatedTarget as Node | null)) open.value = false;
}
</script>
<template>
  <div class="champ-pick">
    <div class="champ-current">
      <span class="champ-avatar large">
        <img
          v-if="currentId && icons[currentId]"
          :src="icons[currentId]"
          alt=""
        />
        <span v-else>{{ current?.[0] ?? "?" }}</span>
      </span>
      <div class="champ-current-text">
        <strong>{{ current ?? "No champion yet" }}</strong>
        <small :class="{ manual: overrideId != null }">
          {{
            overrideId != null
              ? "Chosen by hand · until the game ends"
              : detectedId != null
                ? "Detected automatically"
                : "Waiting for champion select or a game"
          }}
        </small>
      </div>
      <button
        v-if="overrideId != null"
        class="champ-reset"
        type="button"
        @click="choose(null)"
      >
        Use detected
      </button>
    </div>
    <div ref="root" class="champ-combo" @focusout="onFocusOut">
      <label for="champion-search">Wrong champion? Search all champions</label>
      <div class="champ-input">
        <svg
          width="16"
          height="16"
          viewBox="0 0 24 24"
          fill="none"
          stroke="currentColor"
          stroke-width="2"
          stroke-linecap="round"
          aria-hidden="true"
        >
          <circle cx="11" cy="11" r="7" />
          <path d="m20 20-3.5-3.5" />
        </svg>
        <input
          id="champion-search"
          v-model="query"
          type="text"
          role="combobox"
          autocomplete="off"
          placeholder="Type a name…"
          aria-controls="champion-list"
          :aria-expanded="open"
          :aria-activedescendant="
            open && results[active] ? `champ-${results[active].id}` : undefined
          "
          @focus="open = true"
          @keydown="onKey"
        />
        <small>
          {{
            query.trim()
              ? `${results.length} found`
              : `${champions.length} champions`
          }}
        </small>
      </div>
      <div
        v-if="open"
        id="champion-list"
        ref="list"
        class="champ-list"
        role="listbox"
      >
        <button
          v-for="(c, i) in results"
          :id="`champ-${c.id}`"
          :key="c.id"
          type="button"
          role="option"
          tabindex="-1"
          :data-index="i"
          :aria-selected="c.id === currentId"
          :class="{ active: i === active, current: c.id === currentId }"
          @mousedown.prevent
          @mousemove="active = i"
          @click="choose(c.id)"
        >
          <span class="champ-avatar">
            <img v-if="icons[c.id]" :src="icons[c.id]" alt="" loading="lazy" />
            <span v-else>{{ c.name[0] }}</span>
          </span>
          <span>{{ c.name }}</span>
          <small v-if="c.id === detectedId">detected</small>
        </button>
        <p v-if="!results.length" class="champ-empty">
          No champion matches “{{ query }}”.
        </p>
      </div>
    </div>
  </div>
</template>
