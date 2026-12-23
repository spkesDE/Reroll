//! The running match as text for the clipboard, worded as a question to an AI assistant.
//!
//! Built locally and only when the player clicks *Copy*. The text is meant to be pasted into other
//! services, so it holds no player names, and for everyone but the local player only the champion.

use league_api::lcd::Player;
use mayhem_core::augments::{AugmentId, AugmentTrigger, Offer};
use mayhem_core::ranking::Rarity;

use super::item_build::{BuildItem, BuildOption};
use super::{champion, EngineState, GameSession};
use crate::providers::{AugmentProvider, GameMode};

/// How long after its cards went away an offer may still be waiting for a choice: the in-game button
/// that hides the cards looks the same as a pick.
const MAYBE_OPEN_SECONDS: f64 = 60.0;
/// How many popular augments to name per rarity.
const LIKELY_PER_RARITY: usize = 6;
const MAX_SITUATIONAL: usize = 6;

pub fn build(st: &EngineState) -> Result<String, String> {
    let game = st.game.as_ref().filter(|g| g.is_mayhem).ok_or("No active Mayhem game")?;
    let me = game.data.me().ok_or("Your player is not in the live game data")?;

    let mode = match crate::providers::selected_mode(st) {
        GameMode::MayhemClassic => "ARAM: Mayhem (Classic augments)",
        _ => "ARAM: Mayhem",
    };
    let patch = st.static_data.as_ref().map(|d| format!(", patch {}", d.patch)).unwrap_or_default();

    // The champion chosen by hand wins, as it does everywhere else in the app.
    let my_champion = champion::wanted_champion(st)
        .and_then(|id| st.static_data.as_ref()?.champion_names.get(&id).cloned())
        .unwrap_or_else(|| me.champion_name.clone());

    let active = &game.data.active_player;
    let mut status = vec![format!("level {}", active.level), format!("{:.0} gold to spend", active.current_gold)];
    if let Some((k, d, a)) = me.scores.as_ref().and_then(|s| Some((s.kills?, s.deaths?, s.assists?))) {
        status.push(format!("{k}/{d}/{a} K/D/A"));
    }

    let items: Vec<String> = me
        .items
        .iter()
        .map(|item| match item.display_name.trim() {
            "" => st.item_names.get(&item.item_id).cloned().unwrap_or_else(|| format!("#{}", item.item_id)),
            name => name.to_owned(),
        })
        .collect();

    let (pending, past) = offers(st, game);
    let augments: Vec<String> = st.selected_augment_ids.iter().map(|id| augment(st, *id)).collect();
    let mut my_augments = format!("My augments: {}", list(&augments, "none confirmed"));
    // Seeing a card does not mean it was taken, and the game does not report the choice: only what
    // the player confirmed is listed as theirs, and a gap is stated.
    for offer in &past {
        let cards: Vec<String> = offer.slots.iter().flatten().map(|id| augment(st, *id)).collect();
        my_augments += &format!(
            "\nFrom the offer at {} I probably took one of these (not confirmed): {}",
            clock(offer.shown_at),
            cards.join(", ")
        );
    }
    let schedule = &st.tuning.augment_schedule;
    let unlocked = usize::from(game.stages_unlocked(schedule));
    let due = unlocked.saturating_sub(usize::from(pending.is_some()));
    if augments.len() < due {
        my_augments += &format!("\n(I may have more: {} of up to {due} augments confirmed.)", augments.len());
    }

    let (allies, enemies): (Vec<&Player>, Vec<&Player>) =
        game.data.all_players.iter().filter(|p| !std::ptr::eq(*p, me)).partition(|p| p.team == me.team);
    let champions = |players: &[&Player]| {
        let names: Vec<String> = players.iter().map(|p| p.champion_name.clone()).collect();
        list(&names, "unknown")
    };

    let mut sections = vec![
        format!("I am playing League of Legends, {mode}{patch}. Game time: {}.", clock(game.last_game_time)),
        format!(
            "My champion: {my_champion} ({})\nMy items: {}\n{my_augments}",
            status.join(", "),
            list(&items, "none")
        ),
        format!("My teammates: {}\nEnemies: {}", champions(&allies), champions(&enemies)),
    ];
    let mut questions = Vec::new();
    if let Some(pending) = &pending {
        sections.push(pending.describe(st));
        questions.push("Which of the offered augments should I take, or which cards should I reroll first?");
    }

    let next_level = schedule.triggers.iter().find_map(|t| match t {
        AugmentTrigger::Level { level } if *level > active.level => Some(*level),
        _ => None,
    });
    if pending.is_some() || next_level.is_some() {
        let mut lines: Vec<String> = Vec::new();
        lines.extend(next_level.map(|level| format!("My next augment offer comes at level {level}.")));
        lines.extend(likely_augments(st, game));
        if !lines.is_empty() {
            sections.push(lines.join("\n"));
        }
        questions.push("Which augments should I hope for next, by rarity, and which would change my build?");
    }

    let builds = common_builds(st);
    questions.push(if builds.is_some() {
        "How should I continue my build? Start from the common builds above and give a reason wherever you \
         leave them. List my next items in order."
    } else {
        "How should I continue my build? List my next items in order."
    });
    sections.extend(builds);

    let questions: Vec<String> = questions.iter().enumerate().map(|(i, q)| format!("{}. {q}", i + 1)).collect();
    sections.push(format!(
        "This is ARAM, not Summoner's Rift: one lane, constant team fights, and I can only shop when I die. \
         Recommend what works in ARAM.\n{}\n\
         Explain briefly, considering my augments, my team and the enemies.",
        questions.join("\n")
    ));
    Ok(sections.join("\n\n"))
}

/// The offer the player is choosing from, as far as the screen tells.
struct Pending<'a> {
    offer: &'a Offer,
    rerolled: &'a [Vec<AugmentId>],
    /// Its cards are on screen now; otherwise they were moments ago.
    on_screen: bool,
}

impl Pending<'_> {
    fn describe(&self, st: &EngineState) -> String {
        let mut text = if self.on_screen {
            "I am choosing an augment right now. Offered:".to_owned()
        } else {
            "My latest augment offer (I may still have to choose):".to_owned()
        };
        for (i, slot) in self.offer.slots.iter().enumerate() {
            let card = slot.map_or_else(|| "a card that could not be read".to_owned(), |id| augment(st, id));
            let before: Vec<String> = self.rerolled.get(i).into_iter().flatten().map(|id| augment(st, *id)).collect();
            text += &if before.is_empty() {
                format!("\n- {card}: no reroll seen")
            } else {
                format!("\n- {card}: already rerolled, was {}", before.join(", then "))
            };
        }
        text + "\nEach card can be rerolled once."
    }
}

/// The offer still to be decided, if any, and the earlier ones no augment was confirmed from.
fn offers<'a>(st: &EngineState, game: &'a GameSession) -> (Option<Pending<'a>>, Vec<&'a Offer>) {
    let undecided = |offer: &Offer| !offer.slots.iter().flatten().any(|id| st.selected_augment_ids.contains(id));
    let mut closed: Vec<_> = game.offers.closed().iter().collect();
    let pending = match game.offers.current() {
        Some(offer) => Some(Pending { offer, rerolled: game.offers.rerolled(), on_screen: true }),
        None => closed.pop_if(|c| game.last_game_time - c.closed_at < MAYBE_OPEN_SECONDS).map(|c| Pending {
            offer: &c.offer,
            rerolled: &c.rerolled,
            on_screen: false,
        }),
    };
    (
        pending.filter(|p| undecided(p.offer)),
        closed.into_iter().map(|c| &c.offer).filter(|offer| undecided(offer)).collect(),
    )
}

/// The augments picked most often on this champion that can still be offered, by rarity. Pick
/// frequency only: outcome rates and rankings derived from them are never passed on.
fn likely_augments(st: &EngineState, game: &GameSession) -> Option<String> {
    if !crate::providers::in_mayhem(st) {
        return None;
    }
    let source = st.augment_source()?;
    let popularity = match source {
        AugmentProvider::Aramkit => &st.champion.popularity,
        AugmentProvider::Opgg => st.champion_popularity_from_opgg()?,
    };
    let mut candidates: Vec<_> = st
        .static_data
        .as_ref()?
        .kiwi
        .iter()
        // What has been on screen is out of the pool for the rest of the game.
        .filter(|a| !game.offers.seen_augments().contains(&a.id))
        .filter_map(|a| Some((Rarity::parse(&a.rarity)?, popularity.get(&a.id)?, a)))
        .filter(|(_, p, _)| !p.low_sample && p.pick_share > 0.0)
        .collect();
    candidates.sort_by_key(|(_, p, a)| (p.rank, a.id));
    let mut text = format!(
        "Augments I have not been offered yet that players pick most on this champion ({}; how often, not how well \
         they do):",
        source.label()
    );
    let mut any = false;
    for rarity in Rarity::ALL {
        let names: Vec<&str> = candidates
            .iter()
            .filter(|(r, ..)| *r == rarity)
            .take(LIKELY_PER_RARITY)
            .map(|(_, _, a)| a.name.as_str())
            .collect();
        if !names.is_empty() {
            any = true;
            text += &format!("\n- {}: {}", rarity.as_str(), names.join(", "));
        }
    }
    any.then_some(text)
}

/// The Mayhem build paths the app offers, the main one first.
fn common_builds(st: &EngineState) -> Option<String> {
    let view = st.item_build_view()?;
    let mut options: Vec<&BuildOption> = view.options.iter().filter(|o| !o.core.is_empty()).collect();
    options.sort_by_key(|o| o.key != view.selected);
    if options.is_empty() {
        return None;
    }
    let mut text = "Common ARAM: Mayhem builds for my champion, core items in order:".to_owned();
    for option in options {
        let mut about = vec![format!("{}, patch {}", option.origin.source, option.origin.patch)];
        if option.origin.stale {
            about.push("older patch".into());
        }
        if let Some(rate) = option.pick_rate {
            about.push(format!("{:.0}% of games", rate * 100.0));
        }
        if view.chosen && option.key == view.selected {
            about.push("the one I chose".into());
        }
        text += &format!("\n- {} ({}): {}", option.label, about.join(", "), item_names(&option.core, " > "));
        if !option.boots.is_empty() {
            text += &format!("; boots: {}", item_names(&option.boots, " or "));
        }
        if !option.situational.is_empty() {
            let some = &option.situational[..option.situational.len().min(MAX_SITUATIONAL)];
            text += &format!("; situational: {}", item_names(some, ", "));
        }
    }
    Some(text)
}

fn item_names(items: &[BuildItem], separator: &str) -> String {
    let names: Vec<String> = items
        .iter()
        .map(|item| {
            let name = item.name.clone().unwrap_or_else(|| format!("#{}", item.id));
            if item.owned {
                name + " (owned)"
            } else {
                name
            }
        })
        .collect();
    names.join(separator)
}

/// An augment by name and rarity.
fn augment(st: &EngineState, id: AugmentId) -> String {
    let card = st.card(id);
    match card.rarity.trim_start_matches('k') {
        "" => card.name,
        rarity => format!("{} ({rarity})", card.name),
    }
}

fn clock(seconds: f64) -> String {
    let seconds = seconds.max(0.0) as u64;
    format!("{}:{:02}", seconds / 60, seconds % 60)
}

fn list(names: &[String], empty: &str) -> String {
    if names.is_empty() {
        empty.to_owned()
    } else {
        names.join(", ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::snapshot::{AugmentPopularity, PopularityTier};
    use league_api::lcd::{ActivePlayer, AllGameData, GameData, PlayerItem, PlayerScores};
    use mayhem_core::augments::{OfferReading, OfferTracker};

    fn player(name: &str, champion: &str, team: &str) -> Player {
        Player {
            riot_id: format!("{name}#EUW"),
            champion_name: champion.into(),
            team: team.into(),
            ..Default::default()
        }
    }

    fn item(item_id: i64, display_name: &str) -> PlayerItem {
        PlayerItem { item_id, display_name: display_name.into() }
    }

    /// Jinx at level 7 (two augments unlocked), having been offered augments 1, 2 and 3.
    fn state() -> EngineState {
        let mut st = EngineState::default();
        let augment = |id: i64, name: &str| static_data::PoolAugment {
            id,
            name_id: String::new(),
            name: name.into(),
            rarity: "kGold".into(),
            icon_url: String::new(),
            tags: vec![],
        };
        st.set_static_data(static_data::StaticData {
            patch: "16.24".into(),
            locale: "en_us".into(),
            kiwi: vec![
                augment(1, "Taken"),
                augment(2, "Passed"),
                augment(3, "Ignored"),
                augment(4, "Fresh"),
                augment(5, "Popular"),
                augment(6, "Rare"),
            ],
            kiwi_jade: vec![],
            unmatched: vec![],
            champion_ids: Default::default(),
            champion_names: [(1, "Annie".to_owned())].into(),
            champion_icon_urls: Default::default(),
            offline: false,
        });
        st.item_names = [(3031, "Infinity Edge".to_owned())].into();

        let mut me = player("Secret", "Jinx", "ORDER");
        me.items = vec![item(3006, "Berserker's Greaves"), item(3031, ""), item(9999, "")];
        me.scores = Some(PlayerScores { kills: Some(4), deaths: Some(2), assists: Some(9) });
        // The enemy's items must not be passed on.
        let mut enemy = player("Rival", "Zed", "CHAOS");
        enemy.items = vec![item(3142, "Youmuu's Ghostblade")];

        let mut offers = OfferTracker::default();
        for t in 0..3 {
            offers.feed(20.0 + f64::from(t), OfferReading { slots: vec![Some(1), Some(2), Some(3)] }, 1);
        }
        assert_eq!(offers.seen_augments().len(), 3);
        st.game = Some(GameSession {
            id: 1,
            clock: Default::default(),
            last_game_time: 425.0,
            data: AllGameData {
                active_player: ActivePlayer {
                    level: 7,
                    current_gold: 1300.4,
                    riot_id: "Secret#EUW".into(),
                    ..Default::default()
                },
                all_players: vec![enemy, player("Friend", "Lulu", "ORDER"), me],
                game_data: GameData { game_mode: "KIWI".into(), ..Default::default() },
                ..Default::default()
            },
            is_mayhem: true,
            offers,
        });
        st
    }

    fn read(st: &mut EngineState, times: usize, at: f64, slots: &[i64]) {
        let reading = OfferReading { slots: slots.iter().copied().map(Some).collect() };
        for _ in 0..times {
            st.game.as_mut().unwrap().offers.feed(at, reading.clone(), 1);
        }
    }

    /// Statistics for Annie: how often augments are picked, and a tank path with outcome rates.
    fn with_statistics(st: &mut EngineState) {
        st.champion_override = Some(1);
        st.item_names.extend([(3084, "Heartsteel".to_owned()), (3083, "Warmog's Armor".to_owned())]);
        let popular = |rank: usize, low_sample: bool| AugmentPopularity {
            rank,
            total: 6,
            ranked: 5,
            tier: PopularityTier::S,
            sample_count: Some(1000),
            pick_share: 0.1,
            low_sample,
        };
        st.opgg_champion = crate::providers::opgg_champion::OpggChampion {
            champion_id: Some(1),
            patch: "16.24".into(),
            cores: None,
            popularity: Some(
                [(1, popular(1, false)), (5, popular(2, false)), (4, popular(3, false)), (6, popular(4, true))].into(),
            ),
        };
        st.champion.champion_id = Some(1);
        st.champion.build = Some(aramkit_client::BuildResponse {
            patch: "16.24".into(),
            archetypes: vec![aramkit_client::ArchetypeBuild {
                key: "tank".into(),
                win_rate: 0.6789,
                pick_rate: 0.48,
                core: vec![3084, 3031, 3083],
                ..Default::default()
            }],
            ..Default::default()
        });
    }

    #[test]
    fn an_open_offer_is_described_with_its_rerolls() {
        let mut st = state();
        read(&mut st, 2, 30.0, &[1, 4, 3]);
        let text = build(&st).unwrap();
        for line in [
            "I am choosing an augment right now. Offered:",
            "- Taken (Gold): no reroll seen",
            "- Fresh (Gold): already rerolled, was Passed (Gold)",
            "My next augment offer comes at level 11.",
        ] {
            assert!(text.lines().any(|l| l == line), "missing {line:?} in:\n{text}");
        }
        assert!(text.contains("1. Which of the offered augments"), "{text}");
    }

    #[test]
    fn an_offer_that_just_left_the_screen_may_still_be_open_and_an_old_one_was_taken() {
        let mut st = state();
        for _ in 0..3 {
            st.game.as_mut().unwrap().offers.feed(400.0, OfferReading::none(), 1);
        }
        let text = build(&st).unwrap();
        assert!(text.contains("My latest augment offer (I may still have to choose):"), "{text}");

        st.game.as_mut().unwrap().last_game_time = 500.0;
        let text = build(&st).unwrap();
        assert!(!text.contains("latest augment offer"), "{text}");
        assert!(
            text.contains(
                "From the offer at 0:21 I probably took one of these (not confirmed): \
                 Taken (Gold), Passed (Gold), Ignored (Gold)"
            ),
            "{text}"
        );

        st.selected_augment_ids = vec![2];
        assert!(!build(&st).unwrap().contains("probably took"), "one of them is confirmed");
    }

    #[test]
    fn names_mayhem_builds_and_likely_augments_without_outcome_rates() {
        let mut st = state();
        with_statistics(&mut st);
        let text = build(&st).unwrap();
        println!("{text}");
        assert!(
            text.contains(
                "- Tank (ARAMKit · Mayhem, patch 16.24, 48% of games): \
                 Heartsteel > Infinity Edge (owned) > Warmog's Armor"
            ),
            "{text}"
        );
        // Not the one already seen, nor the one with too few samples.
        assert!(text.lines().any(|l| l == "- gold: Popular, Fresh"), "{text}");
        assert!(text.contains("Start from the common builds above"), "{text}");
        for hidden in ["win rate", "67.", "68%", "Rare"] {
            assert!(!text.contains(hidden), "{hidden} in:\n{text}");
        }
    }

    #[test]
    fn describes_my_state_and_both_teams() {
        let mut st = state();
        st.selected_augment_ids = vec![1];
        let text = build(&st).unwrap();
        assert!(!text.contains("choosing an augment"), "a card of the open offer is confirmed");
        for line in [
            "I am playing League of Legends, ARAM: Mayhem, patch 16.24. Game time: 7:05.",
            "My champion: Jinx (level 7, 1300 gold to spend, 4/2/9 K/D/A)",
            "My items: Berserker's Greaves, Infinity Edge, #9999",
            "My augments: Taken (Gold)",
            "(I may have more: 1 of up to 2 augments confirmed.)",
            "My teammates: Lulu",
            "Enemies: Zed",
        ] {
            assert!(text.lines().any(|l| l == line), "missing {line:?} in:\n{text}");
        }
    }

    #[test]
    fn holds_no_player_names_and_no_other_players_items() {
        let text = build(&state()).unwrap();
        for hidden in ["Secret", "Friend", "Rival", "#EUW", "Youmuu"] {
            assert!(!text.contains(hidden), "{hidden} leaked:\n{text}");
        }
    }

    #[test]
    fn augments_only_seen_are_not_claimed_as_taken() {
        let mut st = state();
        let text = build(&st).unwrap();
        // The open offer is not something the player may already have.
        assert!(text.contains("My augments: none confirmed\n(I may have more: 0 of up to 1"), "{text}");

        st.selected_augment_ids = vec![1, 2];
        assert!(!build(&st).unwrap().contains("I may have more"), "nothing is missing");
    }

    #[test]
    fn a_champion_chosen_by_hand_wins() {
        let mut st = state();
        st.champion_override = Some(1);
        assert!(build(&st).unwrap().contains("My champion: Annie ("));
    }

    #[test]
    fn needs_a_mayhem_game_with_the_local_player() {
        assert!(build(&EngineState::default()).is_err());
        let mut st = state();
        st.game.as_mut().unwrap().is_mayhem = false;
        assert!(build(&st).is_err());
        let mut st = state();
        st.game.as_mut().unwrap().data.active_player = Default::default();
        assert!(build(&st).is_err(), "spectating");
    }
}
