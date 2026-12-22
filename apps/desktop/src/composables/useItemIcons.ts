import { invoke } from "@tauri-apps/api/core";
import type { ItemBuildView } from "../types";
import type { Ref } from "vue";

/** At most this many icons per request; mirrors `augment_icons::MAX_ITEM_IDS`. */
const MAX_ITEMS = 128;

/** Every item a build view mentions, once, in its order. */
export function buildItemIds(view: ItemBuildView | null | undefined): number[] {
  const ids = new Set<number>();
  for (const option of view?.options ?? [])
    for (const item of [
      ...option.starters,
      ...option.boots,
      ...option.core,
      ...option.situational,
    ])
      ids.add(item.id);
  return [...ids];
}

/**
 * The cached CommunityDragon icons for the items of a build view, as data URLs by item ID.
 *
 * Read from local disk only (the backend fetches them while idle, before the game). Asks again
 * only when the set of items changes, not on every snapshot; an icon not cached yet is left out
 * and the item tile draws its placeholder.
 */
export function useItemIcons(view: Ref<ItemBuildView | null | undefined>) {
  const icons = shallowRef<Record<string, string>>({});
  const key = computed(() => buildItemIds(view.value).join(","));
  let request = 0;
  watch(
    key,
    async () => {
      const id = ++request;
      const ids = buildItemIds(view.value).slice(0, MAX_ITEMS);
      if (!ids.length) {
        icons.value = {};
        return;
      }
      try {
        const result = await invoke<Record<string, string>>("get_item_icons", {
          ids,
        });
        if (id === request) icons.value = result;
      } catch (e) {
        console.debug("Cached item icons unavailable", e);
      }
    },
    { immediate: true },
  );
  // A champion's icons may land on disk while its panel is already up (a late bench swap): look
  // again a few times while some are missing.
  const retry = setInterval(() => {
    const ids = buildItemIds(view.value);
    if (ids.length && ids.some((i) => !icons.value[String(i)])) {
      const id = ++request;
      invoke<Record<string, string>>("get_item_icons", {
        ids: ids.slice(0, MAX_ITEMS),
      })
        .then((result) => {
          if (id === request) icons.value = result;
        })
        .catch(() => {});
    }
  }, 10_000);
  onScopeDispose(() => clearInterval(retry));
  return icons;
}
