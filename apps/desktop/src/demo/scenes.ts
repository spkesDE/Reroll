// Demo scenes for `pnpm dev` in a plain browser. Development only: imported dynamically behind
// `import.meta.env.DEV`, so none of this is in a release build.
//
// Everything here is made up for layout work. Names and icon paths are CommunityDragon's public
// game data for patch 16.24; the numbers are invented and say nothing about any real champion.
import type {
  AppConfig,
  AugmentCard,
  AugmentReference,
  BuildItem,
  CardAnchor,
  ItemBuildView,
  Snapshot,
} from "../types";

export const SCENES = {
  augments: "Augment offer",
  items: "Item build (dead)",
  opening: "Item build (opening)",
  anvil: "Stat anvil",
  champselect: "Champ select",
} as const;
export type Scene = keyof typeof SCENES;

const CDRAGON =
  "https://raw.communitydragon.org/16.24/plugins/rcp-be-lol-game-data/global/default/";

const ITEMS: Record<number, [string, string]> = {
  1055: ["Doran's Blade", "1055_marksman_t1_doransblade.png"],
  2003: [
    "Health Potion",
    "autoatlas/smallicons/2003_healthpotion_64px.milkshake_items_2026.png",
  ],
  3006: ["Berserker's Greaves", "3006_class_t2_berserkersgreaves.png"],
  3047: ["Plated Steelcaps", "3047_class_t2_ninjatabi.png"],
  3111: ["Mercury's Treads", "3111_class_t2_mercurystreads.png"],
  6672: ["Kraken Slayer", "6672_marksman_t4_behemothslayer.png"],
  3031: ["Infinity Edge", "3031_marksman_t3_infinityedge.png"],
  3036: ["Lord Dominik's Regards", "3036_marksman_t3_dominikregards.png"],
  3094: ["Rapid Firecannon", "3094_marksman_t3_rapidfirehandcannon.png"],
  3072: ["Bloodthirster", "3072_fighter_t3_bloodthirster.png"],
  3153: [
    "Blade of The Ruined King",
    "3153_fighter_t3_bladeoftheruinedking.png",
  ],
  3124: ["Guinsoo's Rageblade", "3124_marksman_t3_guinsoosrageblade.png"],
  3302: ["Terminus", "3302_terminus.png"],
  3091: ["Wit's End", "3091_fighter_t3_witsend.png"],
  3026: ["Guardian Angel", "3026_fighter_t3_guardianangel.png"],
  3156: ["Maw of Malmortius", "3156_fighter_t3_mawofmalmortius.png"],
  3139: ["Mercurial Scimitar", "3139_marksman_t3_mercurialscimitar.png"],
  3075: ["Thornmail", "3075_tank_t3_thornmail.png"],
  3143: ["Randuin's Omen", "3143_tank_t3_randuinsomen.png"],
  6676: ["The Collector", "6676_marksman_t3_thecollector.png"],
  3046: ["Phantom Dancer", "3046_marksman_t3_phantomdancer.png"],
};

export function itemIcons(ids: number[]): Record<string, string> {
  return Object.fromEntries(
    ids
      .filter((id) => ITEMS[id])
      .map((id) => [
        String(id),
        `${CDRAGON}assets/items/icons2d/${ITEMS[id][1]}`,
      ]),
  );
}

const AUGMENT_ICONS: Record<number, string> = {
  1340: "assets/ux/kiwi/augments/icons/upgrademikaelsblessing_small.png",
  1030: "assets/ux/cherry/augments/icons/eureka_small.png",
  1087: "assets/ux/cherry/augments/icons/typhoon_small.png",
};
export function augmentIcons(ids: number[]): Record<string, string> {
  return Object.fromEntries(
    ids
      .filter((id) => AUGMENT_ICONS[id])
      .map((id) => [String(id), CDRAGON + AUGMENT_ICONS[id]]),
  );
}

let OWNED = new Set<number>();
const item = (id: number, note: string | null = null): BuildItem => ({
  id,
  name: ITEMS[id]?.[0] ?? null,
  owned: OWNED.has(id),
  note,
});
const path = (ids: number[]) => ids.map((id) => item(id));
const nextOf = (core: BuildItem[]) => core.find((i) => !i.owned)?.id ?? null;

const ARAMKIT = { source: "ARAMKit · Mayhem", patch: "16.24", stale: false };

function itemBuild(dead: boolean): ItemBuildView {
  OWNED = new Set(dead ? [6672, 3006] : []);
  const crit = path([6672, 3031, 3036, 3094]);
  const onHit = path([3153, 3124, 3302, 3091]);
  const lethality = path([6676, 3031, 3036]);
  const opgg = path([6672, 3046, 3031]);
  return {
    championId: 222,
    selected: "crit",
    chosen: false,
    showInOverlay: true,
    isDead: dead,
    respawnTimer: dead ? 14 : 0,
    options: [
      {
        key: "crit",
        label: "Crit",
        ...ARAMKIT,
        pickRate: 0.612,
        sampleCount: 18432,
        fit: ["Damage"],
        starters: path([1055, 2003]),
        boots: path([3006, 3047]),
        core: crit,
        next: nextOf(crit),
        ownedCore: crit.filter((i) => i.owned).length,
        situational: [
          item(3026),
          item(3156, "Magic resist"),
          item(3139, "Magic resist"),
          item(3072),
          item(3046),
          item(3143),
        ],
      },
      {
        key: "on_hit",
        label: "On-Hit",
        ...ARAMKIT,
        pickRate: 0.241,
        sampleCount: 7261,
        fit: ["Damage"],
        starters: path([1055, 2003]),
        boots: path([3006, 3111]),
        core: onHit,
        next: nextOf(onHit),
        ownedCore: 0,
        situational: [item(3091, "Magic resist"), item(3026)],
      },
      {
        key: "lethality",
        label: "Lethality",
        ...ARAMKIT,
        pickRate: 0.094,
        sampleCount: 2804,
        fit: [],
        starters: path([1055]),
        boots: path([3006]),
        core: lethality,
        next: nextOf(lethality),
        ownedCore: 0,
        situational: [item(3026)],
      },
      {
        key: "opgg_1",
        label: "OP.GG 1",
        ...ARAMKIT,
        source: "OP.GG · Mayhem",
        pickRate: null,
        sampleCount: null,
        fit: [],
        starters: [],
        boots: [],
        core: opgg,
        next: nextOf(opgg),
        ownedCore: opgg.filter((i) => i.owned).length,
        situational: [],
      },
    ],
  };
}

const anchors = (count: number): CardAnchor[] =>
  Array.from({ length: count }, (_, i) => {
    const centerX = 0.5 + (i - (count - 1) / 2) * 0.205;
    return {
      centerX,
      cardTopY: 0.29,
      panelBottomY: 0.28,
      anvilBottomY: 0.72,
      width: 0.19,
      cardWidth: 0.185,
    };
  });

const card = (id: number, name: string, tags: string[]): AugmentCard => ({
  id,
  name,
  rarity: "kPrismatic",
  tags,
});
const OFFER = [
  card(1340, "Upgrade Mikael's Blessing", ["kUtility", "kAlly"]),
  card(1030, "Eureka", ["kDamage"]),
  card(1087, "Typhoon", ["kDamage"]),
];
const POPULARITY: AugmentReference[] = [
  {
    id: 1340,
    popularity: {
      rank: 14,
      total: 186,
      ranked: 186,
      tier: "A",
      sampleCount: 2140,
      pickShare: 0.021,
      lowSample: false,
    },
  },
  {
    id: 1030,
    popularity: {
      rank: 2,
      total: 186,
      ranked: 186,
      tier: "S",
      sampleCount: 6880,
      pickShare: 0.067,
      lowSample: false,
    },
  },
  {
    id: 1087,
    popularity: {
      rank: 31,
      total: 186,
      ranked: 171,
      tier: "A",
      sampleCount: 140,
      pickShare: 0.013,
      lowSample: true,
    },
  },
];

/** A few real champion IDs for the picker; the app lists the whole roster from static data. */
export const DEMO_CHAMPIONS = [
  { id: 266, name: "Aatrox" },
  { id: 103, name: "Ahri" },
  { id: 1, name: "Annie" },
  { id: 81, name: "Ezreal" },
  { id: 86, name: "Garen" },
  { id: 222, name: "Jinx" },
  { id: 99, name: "Lux" },
  { id: 17, name: "Teemo" },
  { id: 157, name: "Yasuo" },
  { id: 143, name: "Zyra" },
];

export const DEMO_CONFIG: AppConfig = {
  leagueDir: null,
  manageItemSets: false,
  overlayEnabled: true,
  simpleMode: false,
  itemBuildOverlay: true,
  itemBuildAlways: false,
  itemBuildCompact: false,
  itemBuildPosition: null,
  autoAccept: false,
  keepInTray: false,
  startMinimized: false,
  checkUpdatesOnStartup: false,
  autoUpdateStatistics: false,
  overlayOpacity: 0.95,
  overlayScale: 1,
  overlayOffsetY: 0,
  overlayOffsetX: 0,
  statsProvider: "auto",
  augmentSource: "auto",
  buildSource: "auto",
};

export function snapshot(
  scene: Scene,
  options: { simple: boolean; tick: number },
): Snapshot {
  const inGame = scene !== "champselect";
  const dead = scene === "items";
  const build =
    scene === "items" || scene === "opening" ? itemBuild(dead) : null;
  if (build && dead) build.respawnTimer = Math.max(0, 14 - options.tick);
  const offer = scene === "augments";
  const anvil = scene === "anvil";
  return {
    client: {
      connected: true,
      phase: inGame ? "InProgress" : "ChampSelect",
      queueId: 2400,
      queueName: "ARAM: Mayhem",
      isMayhemQueue: true,
      locale: "en_US",
      installDir: null,
      error: null,
    },
    game: inGame
      ? {
          gameTime: scene === "opening" ? 12 + options.tick : 612,
          gameMode: "KIWI",
          mapNumber: 12,
          isMayhem: true,
          champion: "Jinx",
          level: 11,
          isDead: dead,
          respawnTimer: build?.respawnTimer ?? 0,
          stagesUnlocked: 3,
        }
      : null,
    augments: {
      seenCards: OFFER,
      selectedIds: [1030],
      offer: offer ? { stage: 3, cards: OFFER } : null,
      stagesSeen: 3,
      offerDue: false,
      ocrBlocker: null,
      cardAnchors: offer || anvil ? anchors(3) : null,
      seenAugmentIds: OFFER.map((c) => c.id),
    },
    overlayActive: true,
    options: {
      simpleMode: options.simple,
      itemBuildCompact: options.simple,
      itemBuildPosition: null,
      itemBuildMoving: false,
      overlayOpacity: 1,
      overlayScale: 1,
      overlayOffsetY: 0,
      overlayOffsetX: 0,
    },
    overlay: {
      target: inGame ? "game" : "client",
      hostFound: true,
      hostFocused: true,
      hasContent: true,
      visible: true,
    },
    champSelect: {
      active: !inGame,
      cardCount: 0,
      benchSize: 4,
      subsetSize: 0,
      cardsSettled: true,
      timeLeftMs: 42000,
      phaseTotalMs: 60000,
      phase: "BAN_PICK",
      slots: inGame
        ? []
        : [0, 1, 2, 3].map((i) => ({
            surface: "strip" as const,
            index: i,
            championId: 100 + i,
            stats: {
              tier: ["S", "A", "B", "C"][i],
              rank: 3 + i * 17,
              poolSize: 173,
              winRate: 55.2 - i * 2.1,
              pickRate: 4.2,
              sampleCount: 12000,
            },
            swappable: true,
            armed: false,
            x: 0.31 + i * 0.05,
            y: 0.085,
            width: 0.042,
            height: 0.07,
          })),
      stale: false,
      lastSwap: null,
      dataPatch: "16.24",
      source: "ARAMKit",
      dataDate: "2026-12-18",
      freshness: "live",
      rankingsError: null,
      rankedChampions: 173,
    },
    champion: {
      championId: 222,
      overrideId: null,
      detectedId: 222,
      ready: true,
      loading: false,
      poolsLoaded: 3,
      poolsExpected: 3,
      buildLoaded: true,
      error: null,
    },
    stats: {
      offer: offer ? { augments: POPULARITY } : null,
      source: "ARAMKit",
      freshness: "live",
      loading: false,
      error: null,
      championUnknown: false,
    },
    vision: {
      available: true,
      unavailableReason: null,
      ocrEngine: "demo",
      gameWindowFound: true,
      clientSize: [1920, 1080],
      samplesPerSecond: 10,
      lastError: null,
      rerolls: [],
      button: { score: 0, present: false },
      cards: [],
      cardsOnScreen: offer || anvil,
      cardCount: 3,
      lastOcr: null,
      anvil: null,
      recentEvents: ["demo mode"],
    },
    staticData: {
      loaded: true,
      patch: "16.24",
      locale: "en_US",
      poolSize: 186,
      offline: false,
      error: null,
    },
    providers: {
      opgg: "Available",
      aramkit: "Available",
      mayhem: "ARAMKit",
      augments: "ARAMKit",
      builds: "ARAMKit + OP.GG",
      metadata: "CommunityDragon",
    },
    dataset: {
      loaded: true,
      patch: "16.24",
      dataDate: "2026-12-18",
      champions: 173,
      downloadedAt: null,
      checkedAt: null,
      downloading: null,
      error: null,
    },
    anvil: {
      onScreen: anvil,
      tier: anvil ? "gold" : null,
      group: anvil ? "Marksman" : null,
      cards: anvil
        ? [
            { id: "ad", name: "Attack Damage", rank: 1, best: true },
            { id: "as", name: "Attack Speed", rank: 3, best: false },
            { id: "mr", name: "Magic Resist", rank: 7, best: false },
          ]
        : [],
      rankOf: anvil ? 9 : null,
      status: null,
      shardsLoaded: 24,
      shardsSource: "service",
      rankingsSavedAt: null,
      error: null,
      enemyDamage: { physical: 0.3, magic: 0.62, trueDamage: 0.08 },
      resistFirst: "magicResist",
    },
    itemBuild: build,
    diagnostics: { faults: [], logFile: null, tuning: null },
  };
}
