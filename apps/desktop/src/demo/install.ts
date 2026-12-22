// Browser demo mode for `pnpm dev`: the Vue windows without Tauri, League or a game.
//
//   http://localhost:16050/?scene=items            the overlay, item build panel
//   http://localhost:16050/?scene=augments&simple  the overlay, compact augment panels
//   http://localhost:16050/?window=main&scene=items  the companion window
//
// Development only (see main.ts): it replaces Tauri's IPC with canned snapshots from scenes.ts.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import {
  DEMO_CHAMPIONS,
  DEMO_CONFIG,
  SCENES,
  augmentIcons,
  itemIcons,
  snapshot,
  type Scene,
} from "./scenes";
import type { UpdateStatus } from "../types";
import "./demo.css";

export function installDemo() {
  const params = new URLSearchParams(location.search);
  const scene = (
    params.get("scene") && params.get("scene")! in SCENES
      ? params.get("scene")
      : "augments"
  ) as Scene;
  const simple = params.has("simple");
  const label = params.get("window") === "main" ? "main" : "overlay";
  let tick = 0;
  let overrideId: number | null = null;
  // `&move` stands in for holding Alt + Caps Lock: the panel can be dragged.
  const moving = params.has("move");
  let itemBuildPosition: [number, number] | null = null;
  let selectedIds: number[] | null = null;
  let chosenBuild: string | null = null;
  // `&update` finds an app update; installing it runs to the end, then fails.
  let update: UpdateStatus = params.has("update")
    ? { state: "available", current: "2.0.3", version: "2.1.0", notes: null }
    : { state: "idle" };
  const current = () => {
    const snap = snapshot(scene, { simple, tick });
    snap.options.itemBuildMoving = moving;
    snap.options.itemBuildPosition = itemBuildPosition;
    if (snap.itemBuild && chosenBuild)
      Object.assign(snap.itemBuild, { selected: chosenBuild, chosen: true });
    if (selectedIds) snap.augments.selectedIds = selectedIds;
    snap.champion.overrideId = overrideId;
    snap.champion.championId = overrideId ?? snap.champion.detectedId;
    return snap;
  };

  mockWindows(label);
  mockIPC(
    (cmd, payload) => {
      const args = (payload ?? {}) as Record<string, unknown>;
      switch (cmd) {
        case "get_snapshot":
          return current();
        case "get_config":
          return DEMO_CONFIG;
        case "get_item_icons":
          return itemIcons((args.ids as number[]) ?? []);
        case "get_augment_icons":
          return augmentIcons((args.ids as number[]) ?? []);
        case "get_champion_table":
          return {
            source: "ARAMKit",
            patch: "16.24",
            stale: false,
            error: null,
            champions: [
              {
                id: 222,
                name: "Jinx",
                rank: 12,
                tier: "A",
                winRate: null,
                pickRate: null,
                sampleCount: null,
              },
            ],
          };
        case "get_champions":
          return DEMO_CHAMPIONS;
        case "get_champion_icons":
          return Object.fromEntries(
            ((args.ids as number[]) ?? []).map((id) => [
              String(id),
              `https://raw.communitydragon.org/16.24/plugins/rcp-be-lol-game-data/global/default/v1/champion-icons/${id}.png`,
            ]),
          );
        case "get_update_status":
          return update;
        case "get_install_mode":
          return { portable: true, dataDir: "C:\\Reroll\\data" };
        case "check_for_updates":
          return (update = params.has("update")
            ? {
                state: "available",
                current: "2.0.3",
                version: "2.1.0",
                notes: null,
              }
            : { state: "upToDate", current: "2.1.0" });
        case "install_update":
          return (async () => {
            for (let mb = 0; mb <= 20; mb += 2) {
              update = {
                state: "downloading",
                version: "2.1.0",
                downloaded: mb,
                total: 20,
              };
              await new Promise((resolve) => setTimeout(resolve, 250));
            }
            update = { state: "failed", message: "Demo: nothing to install." };
            throw new Error(update.message);
          })();
        case "get_match_prompt":
          return "Demo match prompt";
        case "set_selected_augments":
          selectedIds = args.ids as number[];
          void emit("snapshot", current());
          return null;
        case "set_item_build_position":
          itemBuildPosition =
            (args.position as [number, number] | null) ?? null;
          void emit("snapshot", current());
          return null;
        case "choose_item_build":
          chosenBuild = (args.key as string | null) ?? null;
          void emit("snapshot", current());
          return null;
        case "save_settings":
          Object.assign(DEMO_CONFIG, args.settings);
          return null;
        case "set_champion_override":
          overrideId = (args.championId as number | null) ?? null;
          void emit("snapshot", current());
          return null;
        case "report_frontend_error":
          return null;
        default:
          console.debug("[demo] unmocked command", cmd, args);
          return null;
      }
    },
    { shouldMockEvents: true },
  );
  setInterval(() => {
    tick += 1;
    void emit("snapshot", current());
  }, 1000);

  document.documentElement.dataset.demo = scene;
  addEventListener("DOMContentLoaded", () => toolbar(scene, simple, label));
  if (document.readyState !== "loading") toolbar(scene, simple, label);
}

/** Scene links, and in the overlay a stand-in for the game behind it. */
function toolbar(scene: Scene, simple: boolean, label: string) {
  if (document.getElementById("demo-toolbar")) return;
  const bar = document.createElement("nav");
  bar.id = "demo-toolbar";
  const link = (text: string, query: Record<string, string | null>) => {
    const params = new URLSearchParams(location.search);
    for (const [k, v] of Object.entries(query))
      if (v === null) params.delete(k);
      else params.set(k, v);
    const a = document.createElement("a");
    a.href = `?${params}`;
    a.textContent = text;
    return a;
  };
  const tag = document.createElement("strong");
  tag.textContent = "Demo";
  bar.append(tag);
  for (const [key, name] of Object.entries(SCENES)) {
    const a = link(name, { scene: key });
    if (key === scene) a.className = "active";
    bar.append(a);
  }
  bar.append(
    link(simple ? "Detailed" : "Compact", { simple: simple ? null : "" }),
    link(label === "main" ? "Overlay" : "Companion", {
      window: label === "main" ? null : "main",
    }),
  );
  // `&shot` leaves the scene links out, for README screenshots.
  if (!new URLSearchParams(location.search).has("shot"))
    document.body.append(bar);

  if (label === "overlay" && (scene === "augments" || scene === "anvil")) {
    for (let i = 0; i < 3; i++) {
      const frame = document.createElement("div");
      frame.className = "demo-card-frame";
      frame.style.left = `${50 + (i - 1) * 20.5}%`;
      document.body.append(frame);
    }
  }
}
