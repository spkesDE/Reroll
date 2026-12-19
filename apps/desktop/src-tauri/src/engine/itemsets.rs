//! Pure item-set generation for manual export.

use aramkit_client::ArchetypeBuild;
use serde_json::{json, Value};

/// The ARAM map. Mayhem runs on the Howling Abyss, so the sets are tagged for it and stay out of
/// the way on Summoner's Rift.
const ARAM_MAP: i64 = 12;

/// The mode's name as the client shows it, in the client's language.
fn mode_name(locale: Option<&str>) -> &'static str {
    match locale {
        Some(l) if l.to_ascii_lowercase().starts_with("fr") => "ARAM du chaos",
        _ => "ARAM Mayhem",
    }
}

/// The archetype's name, in the client's language. These are every key aramkit used across all 173
/// champions on 16.19; one it adds later falls back to its key, `snake_case` turned into words.
fn build_type(key: &str, locale: Option<&str>) -> String {
    let fr = locale.is_some_and(|l| l.to_ascii_lowercase().starts_with("fr"));
    let known = match (key, fr) {
        ("ap", _) => "AP",
        ("ad", _) => "AD",
        ("tank", _) => "Tank",
        ("bruiser", false) => "Bruiser",
        ("bruiser", true) => "Combattant",
        ("crit", false) => "Crit",
        ("crit", true) => "Critique",
        ("lethality", false) => "Lethality",
        ("lethality", true) => "Létalité",
        ("on_hit", false) => "On-Hit",
        ("on_hit", true) => "À l'impact",
        ("utility", false) => "Utility",
        ("utility", true) => "Support",
        ("hybrid", false) => "Hybrid",
        ("hybrid", true) => "Hybride",
        _ => "",
    };
    if !known.is_empty() {
        return known.to_owned();
    }
    key.split('_')
        .filter(|w| !w.is_empty())
        .map(|w| {
            let mut c = w.chars();
            c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// `Crit Ezreal - 60.1% - ARAM Mayhem`.
fn title(key: &str, champion: &str, locale: Option<&str>, win_rate: f64) -> String {
    format!("{} {champion} - {:.1}% - {}", build_type(key, locale), win_rate * 100.0, mode_name(locale))
}

/// Turns the archetypes into the `itemSets` array the LCU stores.
///
/// Block order is the order they appear in game: what you open with, boots, the core in the order
/// it is actually bought, then situational.
pub fn build(
    champion_id: i64,
    champion_name: &str,
    locale: Option<&str>,
    archetypes: &[ArchetypeBuild],
    patch: &str,
) -> Value {
    let sets: Vec<Value> = archetypes
        .iter()
        .enumerate()
        .map(|(i, a)| {
            let mut blocks = Vec::new();

            // Each starter option is a set of items bought together, so they share one block.
            let starters: Vec<i64> = a.starters.iter().flat_map(|s| s.items.iter().copied()).collect();
            if !starters.is_empty() {
                blocks.push(block("Starters", &dedupe(&starters)));
            }
            let boots: Vec<i64> = a.boots.iter().map(|b| b.id).collect();
            if !boots.is_empty() {
                blocks.push(block("Boots", &boots));
            }
            if !a.core.is_empty() {
                blocks.push(block("Core (in order)", &a.core));
            }
            let situational: Vec<i64> = a.situational.iter().map(|s| s.id).collect();
            if !situational.is_empty() {
                blocks.push(block("Situational", &situational));
            }

            json!({
                "title": title(&a.key, champion_name, locale, a.win_rate),
                "type": "custom",
                "map": "any",
                "mode": "any",
                "priority": false,
                "sortrank": i as i64 + 1,
                "startedFrom": "blank",
                "associatedChampions": [champion_id],
                "associatedMaps": [ARAM_MAP],
                "uid": format!("mayhem-{champion_id}-{}-{patch}", a.key),
                "blocks": blocks,
            })
        })
        .collect();

    Value::Array(sets)
}

fn block(name: &str, items: &[i64]) -> Value {
    json!({
        "type": name,
        "showIfSummonerSpell": "",
        "hideIfSummonerSpell": "",
        // The LCU wants item ids as strings here, not numbers.
        "items": items.iter().map(|id| json!({ "id": id.to_string(), "count": 1 })).collect::<Vec<_>>(),
    })
}

/// Keeps the first occurrence of each id. Starter options overlap (boots turn up in several), and a
/// repeated item in one block just wastes a slot.
fn dedupe(ids: &[i64]) -> Vec<i64> {
    let mut seen = std::collections::HashSet::new();
    ids.iter().copied().filter(|id| seen.insert(*id)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use aramkit_client::{ItemStat, StarterSet};

    fn item(id: i64) -> ItemStat {
        ItemStat { id, win_rate: 0.6, pick_rate: 0.3, sample_count: 1000 }
    }

    fn archetype(key: &str) -> ArchetypeBuild {
        ArchetypeBuild {
            key: key.into(),
            rank: 1,
            win_rate: 0.6012,
            pick_rate: 0.6,
            sample_count: 1000,
            starters: vec![
                StarterSet { items: vec![1038], win_rate: 0.66, pick_rate: 0.5, sample_count: 100 },
                // 3006 also appears under boots; within the starters block it must not repeat.
                StarterSet { items: vec![1042, 3006], win_rate: 0.66, pick_rate: 0.18, sample_count: 90 },
            ],
            boots: vec![item(3006), item(3111)],
            core: vec![3032, 123_430, 6333],
            situational: vec![item(3065), item(3072)],
        }
    }

    fn blocks(set: &Value) -> Vec<(String, Vec<String>)> {
        set["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| {
                (
                    b["type"].as_str().unwrap().to_owned(),
                    b["items"].as_array().unwrap().iter().map(|i| i["id"].as_str().unwrap().to_owned()).collect(),
                )
            })
            .collect()
    }

    #[test]
    fn one_set_per_archetype_in_order() {
        let sets = build(157, "Twitch", None, &[archetype("crit"), archetype("on_hit")], "16.19");
        let sets = sets.as_array().unwrap();

        assert_eq!(sets.len(), 2);
        assert_eq!(sets[0]["title"], "Crit Twitch - 60.1% - ARAM Mayhem");
        assert_eq!(sets[1]["title"], "On-Hit Twitch - 60.1% - ARAM Mayhem");
        assert_eq!(sets[0]["sortrank"], 1);
        assert_eq!(sets[1]["sortrank"], 2);
        assert_eq!(sets[0]["associatedChampions"], json!([157]));
        assert_eq!(sets[0]["associatedMaps"], json!([ARAM_MAP]));
    }

    #[test]
    fn the_title_follows_the_client_language() {
        assert_eq!(title("on_hit", "Twitch", Some("fr_FR"), 0.6012), "À l'impact Twitch - 60.1% - ARAM du chaos");
        assert_eq!(title("on_hit", "Twitch", Some("en_US"), 0.6012), "On-Hit Twitch - 60.1% - ARAM Mayhem");
        assert_eq!(title("crit", "Twitch", None, 0.5), "Crit Twitch - 50.0% - ARAM Mayhem");
    }

    #[test]
    fn an_unknown_build_type_falls_back_to_its_key_in_words() {
        assert_eq!(build_type("attack_speed", Some("fr_FR")), "Attack Speed");
        assert_eq!(build_type("ap", Some("fr_FR")), "AP");
    }

    #[test]
    fn blocks_are_in_buy_order_and_ids_are_strings() {
        let sets = build(157, "Twitch", None, &[archetype("crit")], "16.19");
        let b = blocks(&sets[0]);

        assert_eq!(
            b.iter().map(|(name, _)| name.as_str()).collect::<Vec<_>>(),
            ["Starters", "Boots", "Core (in order)", "Situational"]
        );
        // The LCU rejects numeric ids here.
        assert_eq!(b[2].1, ["3032", "123430", "6333"], "core keeps the purchase order");
        assert_eq!(b[1].1, ["3006", "3111"]);
        assert_eq!(b[3].1, ["3065", "3072"]);
    }

    #[test]
    fn a_repeated_starter_appears_once() {
        let sets = build(157, "Twitch", None, &[archetype("crit")], "16.19");
        let starters = &blocks(&sets[0])[0].1;
        assert_eq!(starters, &["1038", "1042", "3006"], "3006 is listed once despite two options");
    }

    #[test]
    fn an_archetype_with_nothing_in_a_block_omits_it() {
        let mut a = archetype("crit");
        a.boots.clear();
        a.situational.clear();
        let sets = build(157, "Twitch", None, &[a], "16.19");

        assert_eq!(
            blocks(&sets[0]).iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(),
            ["Starters", "Core (in order)"],
            "an empty block would render as a gap in game"
        );
    }
}
