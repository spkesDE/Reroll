//! The backend engine: a handful of polling loops sharing one state.
//!
//! | Loop | Rate | Owns |
//! |---|---|---|
//! | [`client`] | 1 Hz (4 Hz in queue with auto accept, every 3 s with no client) | LCU discovery, gameflow phase, queue, locale, the champ-select session; triggers static-data loads |
//! | [`game`] | 4 Hz in game, 1 Hz idle | Live Client Data: the game session, clock and augment stage |
//! | [`vision`] | its own thread, 10 Hz | finding and reading the augment and anvil cards |
//! | [`champion`] | 2 Hz check | the locked champion's pools and build, fetched at lock-in |
//! | [`rankings`] | every 6 h | the champion table champ select reads |
//! | [`anvils`] | 1 Hz check | the shard catalogue, the anvil rankings, the enemy damage split |
//! | [`champselect`] | 5 Hz | where the champ-select blocks go |
//! | [`stats`] | 10 Hz | the numbers for the offer on screen, from what was prefetched |
//! | [`itemsets`] | every 600 ms | writing item sets on lock-in |
//!
//! Two more tasks in `lib.rs` publish [`snapshot::AppSnapshot`] to the windows and keep the overlay
//! placed. The state lives behind one `std::sync::Mutex`; nobody holds it across an `.await` or a
//! capture. Every loop is started through [`spawn_task`], so one that dies is reported rather than
//! silently missing.

pub mod anvils;
pub mod champion;
pub mod champselect;
pub mod client;
pub mod dataset;
pub mod game;
pub mod item_build;
pub mod itemsets;
pub mod match_prompt;
pub mod rankings;
pub mod snapshot;
pub mod stats;
pub mod vision;

use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Instant;

use league_api::lcd::AllGameData;
use league_api::lcu::{GameflowPhase, QueueInfo};
use mayhem_core::augments::{AugmentSchedule, OfferTracker};
use mayhem_core::clock::GameClock;
use mayhem_core::queues;
use mayhem_vision::matcher::{AugmentMatcher, AugmentName};
use static_data::StaticData;

use crate::config::{Settings, Tuning, TuningSource};
use snapshot::*;

const EVENT_LOG_LEN: usize = 40;

/// Which window the overlay window is glued to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayTarget {
    None,
    /// The in-game window, for the augment overlay.
    Game,
    /// The League client window, for the champ-select badges.
    Client,
}

pub struct Engine {
    state: Mutex<EngineState>,
    started: Instant,
    pub config_path: PathBuf,
    pub cache_dir: PathBuf,
}

/// Runs one of the engine's loops, and reports it if it ever stops.
///
/// The loops never return, so the task ending means it panicked. Without this the subsystem would
/// simply be gone while the rest of the app carried on and the UI kept showing its last state.
pub fn spawn_task(
    engine: &Arc<Engine>,
    name: &'static str,
    task: impl std::future::Future<Output = ()> + Send + 'static,
) {
    let engine = engine.clone();
    let running = tauri::async_runtime::spawn(task);
    tauri::async_runtime::spawn(async move {
        let why = match running.await {
            Ok(()) => "it returned".to_owned(),
            Err(e) => e.to_string(),
        };
        engine.lock().fault(format!("{name} stopped ({why})"));
    });
}

#[derive(Default)]
pub struct ClientState {
    pub connected: bool,
    /// Kept so the item-set writer can open its own LCU connection without threading a client
    /// through the shared state.
    pub credentials: Option<league_api::lockfile::Credentials>,
    /// The champion the local player has locked in during champ select, if any.
    pub locked_champion: Option<i64>,
    pub match_id: Option<u64>,
    pub phase: Option<GameflowPhase>,
    pub queue: Option<QueueInfo>,
    pub locale: Option<String>,
    pub install_dir: Option<PathBuf>,
    pub error: Option<String>,
}

pub struct GameSession {
    #[cfg_attr(not(windows), allow(dead_code))]
    pub id: u64,
    pub clock: GameClock,
    pub last_game_time: f64,
    pub data: AllGameData,
    pub is_mayhem: bool,
    pub offers: OfferTracker,
}

impl GameSession {
    pub fn stages_unlocked(&self, schedule: &AugmentSchedule) -> u8 {
        if self.is_mayhem {
            schedule.stages_unlocked(self.data.active_player.level)
        } else {
            0
        }
    }
}

#[derive(Default)]
pub struct EngineState {
    /// What the user chose, persisted in `config.json`.
    pub settings: Settings,
    pub settings_dirty: bool,
    /// Fitted and measured constants: the code's defaults, unless `tuning.json` overrides them.
    pub tuning: Tuning,
    /// How `tuning.json` was taken, for the settings screen. `None` when there is none.
    pub tuning_note: Option<String>,
    pub client: ClientState,
    pub game: Option<GameSession>,
    pub next_session_id: u64,
    pub observed_match_id: Option<String>,
    pub selected_augment_ids: Vec<i64>,
    /// A champion chosen by hand over the detected one, until the game ends.
    pub champion_override: Option<i64>,
    /// The build path chosen by hand, `(champion, option key)`, until the game ends.
    pub chosen_build: Option<(i64, String)>,
    /// Alt + Caps Lock is held over the game: the item build panel is shown and can be dragged.
    /// Set by the overlay placement loop.
    pub item_build_moving: bool,
    pub static_data: Option<Arc<StaticData>>,
    pub static_loading: bool,
    pub static_error: Option<String>,
    /// The CommunityDragon locale a cache-only load during a game found nothing for. Not tried
    /// again in that game; the next load outside a game may download it.
    pub static_cache_miss: Option<String>,
    pub matcher: Option<Arc<AugmentMatcher>>,
    pub vision: VisionView,
    /// Augment statistics for the offer on screen, from our caching service.
    pub stats: stats::StatsState,
    /// Item sets written to the League client.
    /// Everything about the locked champion, read from the dataset at lock-in so nothing in game
    /// waits on the network.
    pub champion: champion::ChampionData,
    /// Every champion's rank, tier and rates — one table, from the dataset, that champ select reads
    /// for every block on the screen.
    pub rankings: rankings::Rankings,
    pub opgg_rankings: rankings::Rankings,
    pub opgg_update_requested: bool,
    /// OP.GG's core paths and augment pick shares for the current champion.
    pub opgg_champion: crate::providers::opgg_champion::OpggChampion,
    pub item_names: std::collections::HashMap<i64, String>,
    pub item_categories: std::collections::HashMap<i64, Vec<String>>,
    /// Patch-pinned CommunityDragon icon URLs by item ID, for the idle-time icon cache.
    pub item_icon_urls: std::collections::HashMap<i64, String>,
    /// Stat anvil shards and the hand-authored rankings.
    pub anvils: anvils::AnvilData,
    /// Every champion's statistics, downloaded at once and kept on disk.
    pub dataset: dataset::DatasetState,
    /// Where the champion icons are on the champ-select screen, so the overlay can label them.
    pub champ_select: champselect::ChampSelectState,
    pub events: VecDeque<String>,
    /// Why the overlay window is, or is not, on screen. Written by the placement loop.
    pub overlay_status: crate::overlay::OverlayStatus,
    /// Parts of the engine that have stopped. See [`EngineState::fault`].
    pub faults: Vec<String>,
    /// Where the log file is, if one could be opened.
    pub log_file: Option<PathBuf>,
}

impl EngineState {
    pub fn log_event(&mut self, text: String) {
        log::info!("{text}");
        if self.events.len() >= EVENT_LOG_LEN {
            self.events.pop_front();
        }
        self.events.push_back(text);
    }

    /// Records that a part of the engine has stopped for good. Shown in the companion window, since
    /// nothing else would give it away: the rest of the app keeps running on the last state.
    pub fn fault(&mut self, what: String) {
        log::error!("{what}");
        if self.events.len() >= EVENT_LOG_LEN {
            self.events.pop_front();
        }
        self.events.push_back(what.clone());
        self.faults.push(what);
    }

    /// Is the running (or upcoming) game Mayhem? In game, the LCU queue is authoritative when
    /// known; the Live Client `gameMode` is the fallback (research check B6).
    pub fn is_mayhem(&self, data: &AllGameData) -> bool {
        let by_queue = self.client.queue.as_ref().is_some_and(|q| queues::is_mayhem_queue(q.id, Some(&q.description)));
        by_queue || queues::is_mayhem_game_mode(&data.game_data.game_mode)
    }

    /// Should the overlay be on screen?
    ///
    /// Not simply "a live session exists": port 2999 only starts answering around the end of the
    /// loading screen, so keying on that left the overlay dark for the whole load. When there is no
    /// session yet, fall back to what the client last told us - the queue is known from champ
    /// select onward, long before the game process is up.
    pub fn overlay_wanted(&self) -> bool {
        if let Some(game) = &self.game {
            return game.is_mayhem;
        }
        let loading = matches!(
            self.client.phase,
            Some(GameflowPhase::GameStart) | Some(GameflowPhase::InProgress) | Some(GameflowPhase::Reconnect)
        );
        loading && self.client.queue.as_ref().is_some_and(|q| queues::is_mayhem_queue(q.id, Some(&q.description)))
    }

    /// Which window the overlay should sit on, if any.
    ///
    /// The game takes precedence: if a Mayhem game is up, that is where the overlay belongs even
    /// during the brief overlap where champ select has not been torn down yet.
    pub fn overlay_target(&self) -> OverlayTarget {
        if !self.settings.overlay_enabled {
            OverlayTarget::None
        } else if self.overlay_wanted() {
            OverlayTarget::Game
        } else if self.champ_select.active() {
            OverlayTarget::Client
        } else {
            OverlayTarget::None
        }
    }

    /// The item build choices for the champion in this Mayhem game, against the local player's own
    /// inventory. `None` outside a Mayhem game, when Mayhem data is not allowed, or before the
    /// champion's build has been read from the dataset.
    pub fn item_build_view(&self) -> Option<item_build::ItemBuildView> {
        let game = self.game.as_ref().filter(|g| g.is_mayhem)?;
        if !crate::providers::in_mayhem(self) {
            return None;
        }
        let champion_id = champion::wanted_champion(self)?;
        let (aramkit, opgg) = (self.aramkit_build(champion_id), self.opgg_cores(champion_id));
        let origin = |source: &str, patch: &str| item_build::Origin {
            source: format!("{source} · Mayhem"),
            patch: patch.to_owned(),
            stale: self.static_data.as_ref().is_some_and(|d| d.patch != patch),
        };
        let me = game.data.me();
        let owned: Vec<i64> = me.map(|p| p.items.iter().map(|i| i.item_id).collect()).unwrap_or_default();
        let tags: std::collections::HashSet<String> = self
            .selected_augment_ids
            .iter()
            .filter_map(|id| {
                self.static_data
                    .as_ref()?
                    .kiwi
                    .iter()
                    .chain(&self.static_data.as_ref()?.kiwi_jade)
                    .find(|a| a.id == *id)
            })
            .flat_map(|a| a.tags.iter().cloned())
            .collect();
        let mut options = Vec::new();
        if let Some(build) = aramkit {
            options = item_build::recommend(&item_build::Inputs {
                archetypes: &build.archetypes,
                origin: origin("ARAMKit", &build.patch),
                owned: &owned,
                augment_tags: &tags,
                enemy_damage: self.anvils.enemy_damage.as_ref().map(|d| d.split),
                names: &self.item_names,
                categories: &self.item_categories,
            });
        }
        if let Some(cores) = opgg {
            let origin = origin("OP.GG", &self.opgg_champion.patch);
            item_build::add_published(&mut options, cores, &origin, "OP.GG", &owned, &self.item_names);
        }
        item_build::order(&mut options);
        let chosen = self
            .chosen_build
            .as_ref()
            .filter(|(id, key)| *id == champion_id && options.iter().any(|o| o.key == *key))
            .map(|(_, key)| key.clone());
        let selected = chosen.clone().or_else(|| options.first().map(|o| o.key.clone()))?;
        let is_dead = me.is_some_and(|p| p.is_dead);
        let shopping = is_dead || game.last_game_time < item_build::OPENING_SHOP_SECONDS;
        Some(item_build::ItemBuildView {
            champion_id,
            show_in_overlay: self.settings.item_build_overlay
                && (shopping || self.settings.item_build_always || self.item_build_moving),
            is_dead,
            respawn_timer: me.map_or(0.0, |p| p.respawn_timer),
            options,
            selected,
            chosen: chosen.is_some(),
        })
    }

    /// ARAMKit's paths for this champion, when the build source includes it and it has any.
    fn aramkit_build(&self, champion_id: i64) -> Option<&aramkit_client::BuildResponse> {
        self.champion
            .build_for(champion_id)
            .filter(|b| self.settings.build_source.allows_mayhem() && !b.archetypes.is_empty())
    }

    /// OP.GG's core paths for this champion, when the build source includes it and they are cached.
    pub fn opgg_cores(&self, champion_id: i64) -> Option<&[Vec<i64>]> {
        self.opgg_champion.cores_for(champion_id).filter(|_| self.settings.build_source.allows_opgg())
    }

    /// The providers with build paths for the current champion.
    pub fn build_sources(&self) -> Vec<&'static str> {
        let Some(id) = champion::wanted_champion(self) else { return Vec::new() };
        let aramkit = self.aramkit_build(id).map(|_| "ARAMKit");
        aramkit.into_iter().chain(self.opgg_cores(id).map(|_| "OP.GG")).collect()
    }

    /// The provider whose augment numbers apply to the current champion: only one with data for the
    /// game's patch. Automatic prefers ARAMKit, which publishes sample counts as well.
    pub fn augment_source(&self) -> Option<crate::providers::AugmentProvider> {
        use crate::providers::AugmentProvider;
        let id = champion::wanted_champion(self)?;
        let current = |patch: &str| self.static_data.as_ref().is_some_and(|d| d.patch == patch);
        let source = self.settings.augment_source;
        if source.allows_mayhem()
            && self.champion.champion_id == Some(id)
            && !self.champion.popularity.is_empty()
            && self.dataset.manifest().is_some_and(|m| current(&m.patch))
        {
            Some(AugmentProvider::Aramkit)
        } else if source.allows_opgg()
            && self.opgg_champion.popularity_for(id).is_some()
            && current(&self.opgg_champion.patch)
        {
            Some(AugmentProvider::Opgg)
        } else {
            None
        }
    }

    /// Makes one of the offered paths the main one, or with `None` leaves it to the automatic order.
    pub fn choose_item_build(&mut self, key: Option<String>) -> Result<(), String> {
        let Some(key) = key else {
            self.chosen_build = None;
            return Ok(());
        };
        let view = self.item_build_view().ok_or("No item build for this match")?;
        if !view.options.iter().any(|o| o.key == key) {
            return Err("This build is not offered".into());
        }
        self.chosen_build = Some((view.champion_id, key));
        Ok(())
    }

    /// Has the overlay anything to draw on its host? In game the window is shown only when it has.
    ///
    /// Any visible window over a borderless game, even a fully transparent one, makes Windows compose
    /// the game with the desktop instead of letting it present on its own ("independent flip"), and a
    /// composed game no longer keeps to its vsync: seen running at 500 fps on a 360 Hz display. Hidden
    /// while it is empty, the overlay costs the game its own path only while augment cards or an
    /// anvil are up.
    ///
    /// Mirrors what `overlay.vue` draws for the game: the cards being read, an offer's panels, the
    /// anvil labels, or the item build panel while the player is in a shopping window (dead, or the
    /// opening seconds). The champ-select blocks are always there while the client hosts.
    pub fn overlay_has_content(&self) -> bool {
        match self.overlay_target() {
            OverlayTarget::Game => {
                let offer = self.game.as_ref().is_some_and(|g| g.is_mayhem && g.offers.current().is_some());
                self.vision.cards_on_screen
                    || self.vision.anvil.is_some()
                    || offer
                    || self.item_build_view().is_some_and(|b| b.show_in_overlay)
            }
            OverlayTarget::Client => self.champ_select.slots.iter().any(|slot| slot.stats.is_some()),
            OverlayTarget::None => false,
        }
    }

    /// An ARAM: Mayhem champion select, using the existing ARAM geometry.
    pub fn in_aram_champ_select(&self) -> bool {
        matches!(self.client.phase, Some(GameflowPhase::ChampSelect))
            && self.client.queue.as_ref().is_some_and(|q| queues::is_mayhem_queue(q.id, Some(&q.description)))
    }

    pub fn set_static_data(&mut self, data: StaticData) {
        let mut names: Vec<AugmentName> = Vec::new();
        for a in data.kiwi.iter().chain(&data.kiwi_jade) {
            if !names.iter().any(|n| n.id == a.id) {
                names.push(AugmentName { id: a.id, name: a.name.clone(), rarity: a.rarity.clone() });
            }
        }
        self.matcher = Some(Arc::new(AugmentMatcher::new(self.tuning.matcher, &names)));
        self.log_event(format!(
            "static data {} ({}): {} Mayhem augments{}",
            data.patch,
            data.locale,
            data.kiwi.len(),
            if data.offline { ", offline cache" } else { "" }
        ));
        self.static_data = Some(Arc::new(data));
        self.static_error = None;
    }

    fn champion_popularity_from_opgg(&self) -> Option<&std::collections::HashMap<i64, snapshot::AugmentPopularity>> {
        self.opgg_champion.popularity_for(champion::wanted_champion(self)?)
    }

    fn card(&self, id: i64) -> AugmentCard {
        let found =
            self.static_data.as_ref().and_then(|d| d.kiwi.iter().chain(&d.kiwi_jade).find(|a| a.id == id).cloned());
        match found {
            Some(a) => AugmentCard { id, name: a.name, rarity: a.rarity, tags: a.tags },
            None => AugmentCard { id, name: format!("#{id}"), rarity: String::new(), tags: vec![] },
        }
    }

    pub fn snapshot(&self) -> AppSnapshot {
        let (settings, tuning) = (&self.settings, &self.tuning);
        let client = ClientView {
            connected: self.client.connected,
            phase: self.client.phase.clone().map(String::from),
            queue_id: self.client.queue.as_ref().map(|q| q.id),
            queue_name: self.client.queue.as_ref().map(|q| q.description.clone()),
            is_mayhem_queue: self
                .client
                .queue
                .as_ref()
                .is_some_and(|q| queues::is_mayhem_queue(q.id, Some(&q.description))),
            locale: self.client.locale.clone(),
            // The remembered directory stands in while the client is closed.
            install_dir: self
                .client
                .install_dir
                .as_ref()
                .or(settings.league_dir.as_ref())
                .map(|p| p.display().to_string()),
            error: self.client.error.clone(),
        };

        let game = self.game.as_ref().filter(|g| g.is_mayhem).map(|g| {
            let me = g.data.me();
            GameView {
                game_time: g.last_game_time,
                game_mode: g.data.game_data.game_mode.clone(),
                map_number: g.data.game_data.map_number,
                is_mayhem: g.is_mayhem,
                champion: me.map(|p| p.champion_name.clone()),
                level: g.data.active_player.level,
                is_dead: me.is_some_and(|p| p.is_dead),
                respawn_timer: me.map_or(0.0, |p| p.respawn_timer),
                stages_unlocked: g.stages_unlocked(&tuning.augment_schedule),
            }
        });

        // One anchor per card on screen: the open offer's count, else the anvil's, else whatever row
        // the last scan found (D-095).
        let open_offer = self.game.as_ref().filter(|g| g.is_mayhem).and_then(|g| g.offers.current());
        let card_count = open_offer
            .map(|o| o.slots.len())
            .or(self.vision.anvil.as_ref().map(|a| a.decision.shards.len()))
            .unwrap_or(self.vision.card_count);
        let card_count = if mayhem_core::augments::OFFER_COUNTS.contains(&card_count) { card_count } else { 3 };
        let card_anchors = self.vision.client_size.map(|(w, h)| {
            let client = mayhem_core::geometry::PixelRect::new(0, 0, w, h);
            let layout = &tuning.augment_layout;
            (0..card_count)
                .map(|i| {
                    let card = layout.card(&client, card_count, i);
                    CardAnchor {
                        center_x: (card.x as f32 + card.width as f32 / 2.0) / w.max(1) as f32,
                        card_top_y: card.y as f32 / h.max(1) as f32,
                        panel_bottom_y: layout.panel_bottom_y(&client) / h.max(1) as f32,
                        anvil_bottom_y: layout.anvil_label_bottom_y(&client) / h.max(1) as f32,
                        width: card.width as f32 * layout.panel_width / w.max(1) as f32,
                        card_width: card.width as f32 / w.max(1) as f32,
                    }
                })
                .collect()
        });

        let augments = match &self.game {
            Some(g) if g.is_mayhem => {
                let unlocked = g.stages_unlocked(&tuning.augment_schedule);
                let offer = g.offers.current().map(|o| OfferView {
                    stage: o.stage,
                    cards: o.slots.iter().map(|s| s.map(|id| self.card(id))).collect(),
                });
                let mut seen_cards: Vec<_> = g.offers.seen_augments().iter().map(|id| self.card(*id)).collect();
                seen_cards.sort_by_key(|a| a.id);
                AugmentsView {
                    seen_cards,
                    selected_ids: self.selected_augment_ids.clone(),
                    offer,
                    seen_augment_ids: g.offers.seen_augments().iter().copied().collect(),
                    stages_seen: g.offers.stages_seen(),
                    offer_due: unlocked > g.offers.stages_seen(),
                    ocr_blocker: self.ocr_blocker(),
                    card_anchors,
                }
            }
            _ => AugmentsView { ocr_blocker: self.ocr_blocker(), card_anchors, ..Default::default() },
        };

        let in_mayhem = crate::providers::in_mayhem(self);
        let allowed = in_mayhem
            && self.settings.augment_source.allows_mayhem()
            && self.dataset.manifest().is_some_and(|m| self.static_data.as_ref().is_some_and(|d| d.patch == m.patch));
        let source = self.augment_source().filter(|_| in_mayhem);
        let mut stats = StatsView {
            source: source.map(|s| s.label()),
            offer: self
                .stats
                .offer
                .as_ref()
                .filter(|_| {
                    allowed
                        && self.stats.key.as_ref().is_some_and(|key| self.champion.champion_id == Some(key.champion_id))
                })
                .map(|r| ReferenceRows::from_rows(&r.augments, &self.champion)),
            freshness: self.champion.freshness,
            loading: self.stats.loading,
            error: self.stats.error.clone(),
            champion_unknown: self.stats.champion_unknown,
        };
        if source == Some(crate::providers::AugmentProvider::Opgg) {
            let popularity = self.champion_popularity_from_opgg();
            let ids: Vec<i64> = open_offer.map(|o| o.slots.iter().flatten().copied().collect()).unwrap_or_default();
            stats.offer = popularity.filter(|_| !ids.is_empty()).map(|p| ReferenceRows::from_popularity(&ids, p));
            stats.error = None;
        }

        let champ_select = {
            let rankings = crate::providers::rankings_for(self, crate::providers::selected_mode(self));
            let cs = &self.champ_select;
            let slots = match cs.client_rect {
                Some(parent) => cs
                    .slots
                    .iter()
                    // Every slot already has a champion: a block whose occupant is unknown is never
                    // built in the first place, and the reason is reported once in `mismatch` rather
                    // than repeated as a row of blanks across the screen.
                    .map(|s| {
                        // The overlay covers the client area exactly, so normalising against it is
                        // what makes these CSS percentages.
                        let n = mayhem_core::geometry::NormRect::from_pixels(&s.rect, &parent);
                        ChampSelectSlotView {
                            surface: s.surface,
                            index: s.index,
                            champion_id: s.champion_id,
                            stats: rankings.and_then(|_| s.stats.clone()),
                            swappable: s.swappable,
                            armed: false,
                            x: n.x,
                            y: n.y,
                            width: n.width,
                            height: n.height,
                        }
                    })
                    .collect(),
                // Without the client area there is nothing to normalise against, and a badge placed
                // against a guess would be worse than no badge.
                None => Vec::new(),
            };
            ChampSelectView {
                active: cs.active(),
                card_count: cs.offered().len(),
                bench_size: cs.session.as_ref().map_or(0, |s| s.bench.len()),
                subset_size: cs.session.as_ref().map_or(0, |s| s.subset.len()),
                cards_settled: cs.cards_settled(),
                time_left_ms: cs.session.as_ref().map_or(0, |s| s.time_left_ms),
                phase_total_ms: cs.session.as_ref().map_or(0, |s| s.phase_total_ms),
                phase: cs.session.as_ref().map(|s| s.phase.clone()).unwrap_or_default(),
                slots,
                stale: cs.stale,
                last_swap: None,
                data_patch: rankings.map(|r| r.patch.clone()).unwrap_or_default(),
                source: rankings.and_then(|r| r.source.clone()),
                data_date: rankings.map(|r| r.data_date.clone()).unwrap_or_default(),
                freshness: rankings.and_then(|r| {
                    if self.static_data.as_ref().is_some_and(|d| d.patch != r.patch) {
                        Some(aramkit_client::Freshness::Stale)
                    } else {
                        r.freshness
                    }
                }),
                rankings_error: rankings.and_then(|r| r.error.clone()),
                ranked_champions: rankings.map_or(0, |r| r.by_id.len()),
            }
        };

        let champion = ChampionPrepView {
            champion_id: self.champion.champion_id,
            override_id: self.champion_override,
            detected_id: champion::detected_champion(self),
            ready: self.champion.champion_id.is_some_and(|id| self.champion.is_ready(id)),
            loading: self.champion.loading,
            pools_loaded: self.champion.pools.len(),
            pools_expected: champion::RARITIES.len() * champion::STAGES.len(),
            build_loaded: self.champion.build.is_some(),
            error: self.champion.error.clone(),
        };

        let static_data = match &self.static_data {
            Some(d) => StaticDataView {
                loaded: true,
                patch: Some(d.patch.clone()),
                locale: Some(d.locale.clone()),
                pool_size: d.kiwi.len(),
                offline: d.offline,
                error: self.static_error.clone(),
            },
            None => StaticDataView { error: self.static_error.clone(), ..Default::default() },
        };

        let unix = |t: std::time::SystemTime| t.duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let manifest = self.dataset.manifest();
        let dataset = DatasetView {
            loaded: manifest.is_some(),
            patch: manifest.map(|m| m.patch.clone()),
            data_date: manifest.map(|m| m.data_date.clone()),
            champions: manifest.map_or(0, |m| m.champions),
            downloaded_at: manifest.map(|m| m.downloaded_at),
            checked_at: self.dataset.checked_at.map(unix),
            downloading: self.dataset.downloading,
            error: self.dataset.error.clone(),
        };

        let mut anvil = self.anvil_view();
        if !allowed || self.static_data.as_ref().is_some_and(|d| d.patch != self.anvils.patch) {
            for card in anvil.cards.iter_mut().flatten() {
                card.rank = None;
                card.best = false;
            }
            anvil.rank_of = None;
        }
        let mut vision = self.vision.clone();
        vision.recent_events = self.events.iter().rev().take(15).cloned().collect();
        AppSnapshot {
            client,
            game,
            augments,
            overlay_active: self.overlay_wanted(),
            options: OverlayOptions {
                simple_mode: settings.simple_mode,
                item_build_compact: settings.item_build_compact,
                item_build_position: settings.item_build_position,
                item_build_moving: self.item_build_moving,
                overlay_opacity: settings.overlay_opacity,
                overlay_scale: settings.overlay_scale,
                overlay_offset_y: settings.overlay_offset_y,
                overlay_offset_x: settings.overlay_offset_x,
            },
            champion,
            champ_select,
            overlay: self.overlay_status,
            stats,
            vision,
            static_data,
            dataset,
            providers: crate::providers::status(self),
            anvil,
            item_build: self.item_build_view(),
            diagnostics: DiagnosticsView {
                faults: self.faults.clone(),
                log_file: self.log_file.as_ref().map(|p| p.display().to_string()),
                tuning: self.tuning_note.clone(),
            },
        }
    }

    /// The anvil offer on screen with each card's rank for the champion.
    ///
    /// The rank is the shard's dense rank in the whole tier's pool, not among the cards on screen, so
    /// the same shard always shows the same number for the same champion.
    fn anvil_view(&self) -> snapshot::AnvilView {
        let data = &self.anvils;
        // Decided here rather than where the ranks are built, so the settings screen can say which
        // way a tie will go before an anvil is on screen.
        let resist_first =
            data.enemy_damage.as_ref().map(|d| mayhem_core::anvils::Resist::against(d.split.physical, d.split.magic));
        let mut view = snapshot::AnvilView {
            enemy_damage: data.enemy_damage.as_ref().map(|d| d.split),
            resist_first,
            shards_loaded: data.catalogue.len(),
            shards_source: data.catalogue_source,
            rankings_saved_at: data.rankings.as_ref().and_then(|r| r.saved_at),
            error: data.error(),
            ..Default::default()
        };
        let Some(read) = &self.vision.anvil else { return view };
        view.on_screen = true;
        view.tier = read.decision.tier;

        let Some(tier) = read.decision.tier else {
            view.status = read.decision.problem.clone().or(Some("reading the shard values".into()));
            return view;
        };
        let champion = champion::wanted_champion(self);
        let group = champion.and_then(|id| data.rankings.as_ref()?.group_of(id));
        view.group = group.map(|g| g.name.clone());
        let tier_name = match tier {
            mayhem_core::anvils::AnvilTier::Silver => "silver",
            mayhem_core::anvils::AnvilTier::Gold => "gold",
            mayhem_core::anvils::AnvilTier::Prismatic => "prismatic",
        };
        let ranks = group
            .map(|g| {
                let buckets = g.tiers.get(tier_name);
                match resist_first {
                    Some(first) => mayhem_core::anvils::dense_ranks(&mayhem_core::anvils::break_resist_ties(
                        buckets,
                        &data.catalogue,
                        first,
                    )),
                    None => mayhem_core::anvils::dense_ranks(buckets),
                }
            })
            .unwrap_or_default();
        view.rank_of = ranks.values().copied().max();

        let mut cards: Vec<Option<snapshot::AnvilCardView>> = read
            .decision
            .shards
            .iter()
            .map(|id| {
                let id = id.as_ref()?;
                let shard = data.catalogue.iter().find(|s| s.id == *id && s.tier == tier)?;
                Some(snapshot::AnvilCardView {
                    id: id.clone(),
                    name: shard.name.clone(),
                    rank: ranks.get(id).copied(),
                    best: false,
                })
            })
            .collect();
        if let Some(top) = cards.iter().flatten().filter_map(|c| c.rank).min() {
            for card in cards.iter_mut().flatten() {
                card.best = card.rank == Some(top);
            }
        }
        view.cards = cards;

        view.status = match (champion, &data.rankings, group) {
            (_, None, _) => Some("anvil rankings not loaded".into()),
            (None, _, _) => Some("champion unknown".into()),
            (Some(id), _, None) => {
                let name = self.static_data.as_ref().and_then(|d| d.champion_names.get(&id).cloned());
                Some(format!("no anvil ranking for {}", name.unwrap_or_else(|| format!("champion {id}"))))
            }
            _ => None,
        };
        view
    }

    fn ocr_blocker(&self) -> Option<String> {
        if !self.vision.available {
            return self.vision.unavailable_reason.clone().or(Some("screen reading unavailable".into()));
        }
        if self.matcher.is_none() {
            return Some("augment names not loaded (static data)".into());
        }
        // Without shard names a stat anvil offer reads as augment cards nothing matches, and this
        // line is the only thing on screen that can say so.
        if self.anvils.matcher.as_ref().is_none_or(|m| m.is_empty()) {
            return Some("stat anvil names not loaded, so anvil cards cannot be read".into());
        }
        None
    }
}

impl Engine {
    pub fn new(config_path: PathBuf, cache_dir: PathBuf) -> Self {
        let settings = Settings::load(&config_path);
        let tuning_path = Tuning::path_beside(&config_path);
        let (tuning, source) = Tuning::load(&tuning_path);
        let mut state = EngineState { settings, tuning, ..Default::default() };
        // Said out loud either way: an override changes how the app behaves, and one that was
        // ignored is a file somebody expected to matter.
        match source {
            TuningSource::Defaults => {}
            TuningSource::Overridden => {
                state.tuning_note = Some("applied".into());
                state.log_event(format!("tuning overridden by {}", tuning_path.display()));
            }
            TuningSource::Invalid(why) => {
                state.tuning_note = Some(format!("ignored: {why}"));
                log::warn!("{} is invalid and was ignored: {why}", tuning_path.display());
                state.log_event(format!("tuning.json ignored: {why}"));
            }
        }
        Self { state: Mutex::new(state), started: Instant::now(), config_path, cache_dir }
    }

    /// Monotonic seconds since start; the "local" side of [`GameClock`].
    pub fn now(&self) -> f64 {
        self.started.elapsed().as_secs_f64()
    }

    pub fn lock(&self) -> MutexGuard<'_, EngineState> {
        // A panic while holding the lock leaves plain data behind; keep serving it.
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn save_settings_if_dirty(&self) {
        let settings = {
            let mut st = self.lock();
            if !st.settings_dirty {
                return;
            }
            st.settings_dirty = false;
            st.settings.clone()
        };
        if let Err(e) = settings.save(&self.config_path) {
            log::warn!("could not save the settings: {e}");
            self.lock().settings_dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn queue(id: i64, description: &str) -> QueueInfo {
        QueueInfo { id, description: description.into(), game_mode: String::new(), map_id: 12 }
    }

    /// The overlay used to wait for a live session, which meant waiting for port 2999 - it only
    /// answers near the end of the loading screen, so the overlay was dark for the whole load.
    #[test]
    fn the_overlay_comes_up_during_the_loading_screen() {
        let mut st = EngineState::default();
        assert!(!st.overlay_wanted(), "nothing is running");

        // Champ select: the queue is known, but we are not in a game yet.
        st.client.queue = Some(queue(0, "ARAM Mayhem"));
        st.client.phase = Some(GameflowPhase::ChampSelect);
        assert!(!st.overlay_wanted());

        // Loading screen: no session yet, and the overlay must already be up.
        st.client.phase = Some(GameflowPhase::GameStart);
        assert!(st.overlay_wanted());
        st.client.phase = Some(GameflowPhase::InProgress);
        assert!(st.overlay_wanted());

        // A non-Mayhem game never gets an overlay.
        st.client.queue = Some(queue(420, "Ranked Solo"));
        assert!(!st.overlay_wanted());

        // And it goes away once the game is over.
        st.client.queue = Some(queue(0, "ARAM Mayhem"));
        st.client.phase = Some(GameflowPhase::WaitingForStats);
        assert!(!st.overlay_wanted());
    }

    /// The saved rankings tie Armor with Magic Resist. The enemy team's damage decides which goes
    /// first, and with no split known the tie stands.
    #[test]
    fn the_enemy_team_breaks_an_armor_and_magic_resist_tie() {
        use aramkit_client::{AnvilGroup, AnvilRankings, AnvilTiers, DamageSplit};
        use mayhem_core::anvils::{AnvilDecision, AnvilTier, Resist, ShardInfo};

        let shard = |id: &str, kind: &str| ShardInfo {
            id: id.into(),
            tier: AnvilTier::Gold,
            kind: kind.into(),
            name: id.into(),
            values: vec![45.0],
        };
        let mut st = EngineState::default();
        st.client.locked_champion = Some(99);
        st.anvils.catalogue = Arc::new(vec![shard("G_HP", "MinHP"), shard("G_AR", "MinAR"), shard("G_MR", "MinMR")]);
        st.anvils.rankings = Some(AnvilRankings {
            groups: vec![AnvilGroup {
                name: "Mages".into(),
                champions: vec![99],
                tiers: AnvilTiers {
                    gold: vec![vec!["G_HP".into()], vec!["G_AR".into(), "G_MR".into()]],
                    ..Default::default()
                },
            }],
            ..Default::default()
        });
        st.vision.anvil = Some(mayhem_vision::anvil::AnvilRead {
            title_texts: Default::default(),
            value_texts: Default::default(),
            matches: Default::default(),
            decision: AnvilDecision {
                tier: Some(AnvilTier::Gold),
                shards: vec![Some("G_HP".into()), Some("G_AR".into()), Some("G_MR".into())],
                problem: None,
            },
        });
        let ranks = |st: &EngineState| -> Vec<Option<u32>> {
            st.anvil_view().cards.iter().map(|c| c.as_ref().and_then(|c| c.rank)).collect()
        };
        let facing = |physical: f64, magic: f64| {
            Some(anvils::EnemyDamage { champions: vec![1], split: DamageSplit { physical, magic, true_damage: 0.05 } })
        };

        assert_eq!(ranks(&st), [Some(1), Some(2), Some(2)], "no split known: the tie stands");
        assert_eq!(st.anvil_view().resist_first, None);

        st.anvils.enemy_damage = facing(0.4489, 0.5015);
        assert_eq!(ranks(&st), [Some(1), Some(3), Some(2)], "more magic: Magic Resist first");
        assert_eq!(st.anvil_view().resist_first, Some(Resist::MagicResist));

        st.anvils.enemy_damage = facing(0.475, 0.475);
        assert_eq!(ranks(&st), [Some(1), Some(2), Some(3)], "an exact tie goes to Armor");

        st.anvils.enemy_damage = facing(0.70, 0.25);
        assert_eq!(ranks(&st), [Some(1), Some(2), Some(3)], "more physical: Armor first");
    }

    /// The Enabled checkbox: off means no host at all, whatever is running.
    #[test]
    fn a_disabled_overlay_has_no_host() {
        let mut st = EngineState::default();
        st.client.queue = Some(queue(0, "ARAM Mayhem"));
        st.client.phase = Some(GameflowPhase::InProgress);
        assert_eq!(st.overlay_target(), OverlayTarget::Game);
        st.settings.overlay_enabled = false;
        assert_eq!(st.overlay_target(), OverlayTarget::None);
    }

    /// In game the overlay is only on screen while it draws something: an empty window over the game
    /// is enough to take the game off its own path to the display and out of its vsync.
    #[test]
    fn an_empty_overlay_stays_off_the_game() {
        let mut st = EngineState::default();
        assert!(!st.overlay_has_content(), "no host, nothing to show");

        st.client.queue = Some(queue(2400, "ARAM: Mayhem"));
        st.client.phase = Some(GameflowPhase::InProgress);
        assert_eq!(st.overlay_target(), OverlayTarget::Game);
        assert!(!st.overlay_has_content(), "in game with no cards up");

        st.vision.cards_on_screen = true;
        assert!(st.overlay_has_content(), "cards up: at least the reading line is drawn");
        st.vision.cards_on_screen = false;
        assert!(!st.overlay_has_content(), "and hidden again once they go");

        // Champ select keeps its blocks up for the whole screen, as before.
        st.client.queue = Some(queue(2400, "ARAM: Mayhem"));
        st.client.phase = Some(GameflowPhase::ChampSelect);
        st.champ_select.session =
            Some(league_api::lcu::ChampSelect { team: vec![Some(22)], phase: "BAN_PICK".into(), ..Default::default() });
        assert_eq!(st.overlay_target(), OverlayTarget::Client);
        assert!(!st.overlay_has_content(), "no ranking blocks to draw");
    }

    /// One overlay window, two possible hosts. Which one it is glued to is decided here, and getting
    /// it wrong means the window is owned by the wrong process: placed over the client during a game,
    /// or over the game during champ select.
    #[test]
    fn the_overlay_follows_champ_select_to_the_client_and_the_game_to_the_game() {
        let mut st = EngineState::default();
        assert_eq!(st.overlay_target(), OverlayTarget::None, "nothing is running");

        // ARAM champ select: the badges belong on the client window.
        st.client.queue = Some(queue(2400, "ARAM: Mayhem"));
        st.client.phase = Some(GameflowPhase::ChampSelect);
        st.champ_select.session = Some(league_api::lcu::ChampSelect {
            local_champion: Some(22),
            team: vec![Some(22), Some(64)],
            bench: vec![84],
            phase: "BAN_PICK".into(),
            ..Default::default()
        });
        assert!(st.in_aram_champ_select());
        assert_eq!(st.overlay_target(), OverlayTarget::Client);

        // A draft queue has no bench and no screen we know how to read.
        st.client.queue = Some(queue(420, "Ranked Solo"));
        assert!(!st.in_aram_champ_select());

        // The loading screen starts: the overlay moves to the game, even though the champ-select
        // session has not been cleared yet, because the game always wins.
        st.client.queue = Some(queue(2400, "ARAM: Mayhem"));
        st.client.phase = Some(GameflowPhase::GameStart);
        assert_eq!(st.overlay_target(), OverlayTarget::Game);

        // Champ select over and no game: nowhere to be.
        st.champ_select.clear();
        st.client.phase = Some(GameflowPhase::WaitingForStats);
        assert_eq!(st.overlay_target(), OverlayTarget::None);
    }
}
