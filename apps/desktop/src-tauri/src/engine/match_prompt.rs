//! The running match as text for the clipboard, worded as a question to an AI assistant.
//!
//! Built locally and only when the player clicks *Copy*. The text is meant to be pasted into other
//! services, so it holds no player names, and for everyone but the local player only the champion.

use league_api::lcd::Player;

use super::{champion, EngineState};
use crate::providers::GameMode;

pub fn build(st: &EngineState) -> Result<String, String> {
    let game = st.game.as_ref().filter(|g| g.is_mayhem).ok_or("No active Mayhem game")?;
    let me = game.data.me().ok_or("Your player is not in the live game data")?;

    let mode = match crate::providers::selected_mode(st) {
        GameMode::MayhemClassic => "ARAM: Mayhem (Classic augments)",
        _ => "ARAM: Mayhem",
    };
    let patch = st.static_data.as_ref().map(|d| format!(", patch {}", d.patch)).unwrap_or_default();
    let seconds = game.last_game_time.max(0.0) as u64;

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

    // Seeing a card does not mean it was taken, and the game does not report the choice: only what
    // the player confirmed is listed, and a gap is stated.
    let augments: Vec<String> = st
        .selected_augment_ids
        .iter()
        .map(|id| {
            let card = st.card(*id);
            match card.rarity.trim_start_matches('k') {
                "" => card.name,
                rarity => format!("{} ({rarity})", card.name),
            }
        })
        .collect();
    let unlocked = usize::from(game.stages_unlocked(&st.tuning.augment_schedule));
    let gap = if augments.len() < unlocked {
        format!("\n(I may have more: {} of up to {unlocked} augments confirmed.)", augments.len())
    } else {
        String::new()
    };

    let (allies, enemies): (Vec<&Player>, Vec<&Player>) =
        game.data.all_players.iter().filter(|p| !std::ptr::eq(*p, me)).partition(|p| p.team == me.team);
    let champions = |players: &[&Player]| {
        let names: Vec<String> = players.iter().map(|p| p.champion_name.clone()).collect();
        list(&names, "unknown")
    };

    Ok(format!(
        "I am playing League of Legends, {mode}{patch}. Game time: {}:{:02}.\n\n\
         My champion: {my_champion} ({})\n\
         My items: {}\n\
         My augments: {}{gap}\n\n\
         My teammates: {}\n\
         Enemies: {}\n\n\
         How should I continue my build? Suggest my next items in order and briefly explain why, \
         considering my augments, my team and the enemies.",
        seconds / 60,
        seconds % 60,
        status.join(", "),
        list(&items, "none"),
        list(&augments, "none confirmed"),
        champions(&allies),
        champions(&enemies),
    ))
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
    use crate::engine::GameSession;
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
            kiwi: vec![augment(1, "Taken"), augment(2, "Passed"), augment(3, "Ignored")],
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

    #[test]
    fn describes_my_state_and_both_teams() {
        let mut st = state();
        st.selected_augment_ids = vec![1];
        let text = build(&st).unwrap();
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
        assert!(text.contains("My augments: none confirmed\n(I may have more: 0 of up to 2"), "{text}");
        assert!(!text.contains("Passed"), "{text}");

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
