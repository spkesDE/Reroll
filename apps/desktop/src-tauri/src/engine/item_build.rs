//! The in-game item build recommender.
//!
//! Pure: it reads the locked champion's cached Mayhem build paths (from the dataset, loaded at
//! lock-in), the **local player's own** inventory from the Live Client Data API, the tags of the
//! augments the player confirmed, and the cached enemy damage split. Nothing here makes a request.
//!
//! It never picks one build for the player. Every archetype the data has is offered as a choice,
//! ordered by how far the player already is along it and how well it fits the confirmed augments;
//! within a choice the next unowned core item is marked. Nothing is cut here: the overlay panel
//! shows the first few, the builds page all of them. Rates shown are
//! the provider's published pick rates and game counts, never item or augment win rates.

use std::collections::{HashMap, HashSet};

use aramkit_client::{ArchetypeBuild, DamageSplit};
use serde::Serialize;

/// ARAM's opening shopping window: the first seconds in the fountain. After it, the panel shows only
/// while the player is dead, the other time items can be bought.
pub const OPENING_SHOP_SECONDS: f64 = 60.0;
/// How much more of one damage type the enemy team must deal before its resist is pointed out.
const DAMAGE_LEAD: f64 = 0.15;
/// The share of true damage above which health is pointed out.
const TRUE_DAMAGE_SHARE: f64 = 0.25;

/// Everything the recommender reads. All of it is already in memory during play.
pub struct Inputs<'a> {
    pub archetypes: &'a [ArchetypeBuild],
    /// Where the archetypes are from.
    pub origin: Origin,
    /// Item IDs in the local player's inventory, as the Live Client Data API reports them.
    pub owned: &'a [i64],
    /// Display tags (`kDamage`, `kResilience`...) of the augments the player confirmed.
    pub augment_tags: &'a HashSet<String>,
    pub enemy_damage: Option<DamageSplit>,
    pub names: &'a HashMap<i64, String>,
    pub categories: &'a HashMap<i64, Vec<String>>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemBuildView {
    pub champion_id: i64,
    /// The overlay should show the panel now: the player is in a shopping window (dead, or the
    /// opening seconds in the fountain) and the setting is on.
    pub show_in_overlay: bool,
    /// The player is dead, so the respawn timer is meaningful.
    pub is_dead: bool,
    pub respawn_timer: f64,
    pub options: Vec<BuildOption>,
    /// The key of the option shown as the main one.
    pub selected: String,
    /// The player chose it; otherwise it is the first of the automatic order.
    pub chosen: bool,
}

/// Where a path was published.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Origin {
    pub source: String,
    pub patch: String,
    /// From an earlier patch than the game's static data.
    pub stale: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildOption {
    /// The provider's archetype key: `crit`, `on_hit`, `tank`...
    pub key: String,
    /// The key in words: `On-Hit`.
    pub label: String,
    #[serde(flatten)]
    pub origin: Origin,
    /// Published pick rate of this archetype for the champion, 0..1. `None` when not published.
    pub pick_rate: Option<f64>,
    pub sample_count: Option<i64>,
    /// Augment categories this archetype fits, from the confirmed augments: `Damage`, `Resilience`...
    pub fit: Vec<String>,
    /// The first starter set, for the opening purchase.
    pub starters: Vec<BuildItem>,
    pub boots: Vec<BuildItem>,
    /// Core items in purchase order.
    pub core: Vec<BuildItem>,
    /// The first core item not yet owned.
    pub next: Option<i64>,
    /// How many core items are owned.
    pub owned_core: usize,
    pub situational: Vec<BuildItem>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildItem {
    pub id: i64,
    /// `None` when the item is not in the patch's catalogue; the UI shows its ID instead.
    pub name: Option<String>,
    pub owned: bool,
    /// Why a situational item is pointed out: `Armor`, `Magic resist`, `Health`.
    pub note: Option<String>,
}

/// The archetype key in words. Mirrors the item-set titles.
pub fn label(key: &str) -> String {
    match key {
        "ap" => "AP".into(),
        "ad" => "AD".into(),
        "on_hit" => "On-Hit".into(),
        _ => key
            .split('_')
            .filter(|w| !w.is_empty())
            .map(|w| {
                let mut c = w.chars();
                c.next().map(|f| f.to_uppercase().chain(c).collect::<String>()).unwrap_or_default()
            })
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// Which confirmed augment categories an archetype fits.
pub fn category_fit(key: &str, tags: &HashSet<String>) -> Vec<String> {
    let mut fit = Vec::new();
    if tags.contains("kResilience") && matches!(key, "tank" | "bruiser") {
        fit.push("Resilience".to_owned());
    }
    if tags.contains("kUtility") && matches!(key, "utility" | "tank") {
        fit.push("Utility".to_owned());
    }
    if tags.contains("kDamage") && matches!(key, "ad" | "ap" | "crit" | "lethality" | "on_hit" | "hybrid") {
        fit.push("Damage".to_owned());
    }
    fit
}

/// Why an item is worth a look against the enemy team's damage, if it is.
pub fn defense_note(categories: &[String], damage: Option<DamageSplit>) -> Option<String> {
    let d = damage?;
    let has = |c: &str| categories.iter().any(|x| x == c);
    if d.physical > d.magic + DAMAGE_LEAD && has("Armor") {
        Some("Armor".into())
    } else if d.magic > d.physical + DAMAGE_LEAD && has("SpellBlock") {
        Some("Magic resist".into())
    } else if d.true_damage > TRUE_DAMAGE_SHARE && has("Health") {
        Some("Health".into())
    } else {
        None
    }
}

/// The archetypes as choices, in the provider's order. See [`order`].
pub fn recommend(input: &Inputs<'_>) -> Vec<BuildOption> {
    let owned: HashSet<i64> = input.owned.iter().copied().collect();
    let item = |id: i64, note: Option<String>| BuildItem {
        id,
        name: input.names.get(&id).cloned(),
        owned: owned.contains(&id),
        note,
    };
    input
        .archetypes
        .iter()
        .map(|a| {
            let core: Vec<BuildItem> = a.core.iter().map(|&id| item(id, None)).collect();
            let mut situational: Vec<BuildItem> = a
                .situational
                .iter()
                .map(|s| {
                    let note = input.categories.get(&s.id).and_then(|c| defense_note(c, input.enemy_damage));
                    item(s.id, note)
                })
                .collect();
            // Stable: within each group the provider's order stays.
            situational.sort_by_key(|i| i.note.is_none());
            let mut boots: Vec<BuildItem> = a
                .boots
                .iter()
                .map(|b| {
                    let note = input.categories.get(&b.id).and_then(|c| defense_note(c, input.enemy_damage));
                    item(b.id, note)
                })
                .collect();
            boots.sort_by_key(|i| i.note.is_none());
            BuildOption {
                key: a.key.clone(),
                label: label(&a.key),
                origin: input.origin.clone(),
                pick_rate: Some(a.pick_rate),
                sample_count: Some(a.sample_count),
                fit: category_fit(&a.key, input.augment_tags),
                starters: a
                    .starters
                    .first()
                    .map(|s| s.items.iter().map(|&id| item(id, None)).collect())
                    .unwrap_or_default(),
                boots,
                next: core.iter().find(|i| !i.owned).map(|i| i.id),
                owned_core: core.iter().filter(|i| i.owned).count(),
                core,
                situational,
            }
        })
        .collect()
}

/// Core paths a provider publishes as bare item lists, as further choices. A path already offered is
/// not repeated. Nothing is filled in: no rates, boots or situational items, and no category fit.
pub fn add_published(
    options: &mut Vec<BuildOption>,
    cores: &[Vec<i64>],
    origin: &Origin,
    name: &str,
    owned: &[i64],
    names: &HashMap<i64, String>,
) {
    let mut number = 0;
    for ids in cores {
        if options.iter().any(|o| o.core.iter().map(|i| i.id).eq(ids.iter().copied())) {
            continue;
        }
        number += 1;
        let core: Vec<BuildItem> = ids
            .iter()
            .map(|&id| BuildItem { id, name: names.get(&id).cloned(), owned: owned.contains(&id), note: None })
            .collect();
        options.push(BuildOption {
            key: format!("{}_{number}", name.to_lowercase().replace('.', "")),
            label: format!("{name} {number}"),
            origin: origin.clone(),
            next: core.iter().find(|i| !i.owned).map(|i| i.id),
            owned_core: core.iter().filter(|i| i.owned).count(),
            core,
            ..Default::default()
        });
    }
}

/// The most relevant choice first. Stable: ties keep the providers' order.
pub fn order(options: &mut [BuildOption]) {
    options.sort_by(|a, b| b.owned_core.cmp(&a.owned_core).then(b.fit.len().cmp(&a.fit.len())));
}

#[cfg(test)]
mod tests {
    use super::*;
    use aramkit_client::{ItemStat, StarterSet};

    fn stat(id: i64) -> ItemStat {
        ItemStat { id, win_rate: 0.5, pick_rate: 0.3, sample_count: 100 }
    }

    fn archetype(key: &str, core: &[i64], situational: &[i64]) -> ArchetypeBuild {
        ArchetypeBuild {
            key: key.into(),
            rank: 1,
            win_rate: 0.5,
            pick_rate: 0.4,
            sample_count: 1000,
            starters: vec![StarterSet { items: vec![1038, 2003], win_rate: 0.5, pick_rate: 0.5, sample_count: 10 }],
            boots: vec![stat(3006), stat(3047), stat(3111)],
            core: core.to_vec(),
            situational: situational.iter().map(|&id| stat(id)).collect(),
        }
    }

    struct Fixture {
        archetypes: Vec<ArchetypeBuild>,
        names: HashMap<i64, String>,
        categories: HashMap<i64, Vec<String>>,
        tags: HashSet<String>,
    }

    impl Fixture {
        fn new(archetypes: Vec<ArchetypeBuild>) -> Self {
            let names =
                [(3031, "Infinity Edge"), (6672, "Kraken Slayer"), (3075, "Thornmail"), (3065, "Spirit Visage")]
                    .into_iter()
                    .map(|(id, n)| (id, n.to_owned()))
                    .collect();
            let categories = [
                (3075, vec!["Armor".to_owned(), "Health".to_owned()]),
                (3065, vec!["SpellBlock".to_owned(), "Health".to_owned()]),
            ]
            .into_iter()
            .collect();
            Self { archetypes, names, categories, tags: HashSet::new() }
        }

        fn run(&self, owned: &[i64], damage: Option<DamageSplit>) -> Vec<BuildOption> {
            let mut options = recommend(&Inputs {
                archetypes: &self.archetypes,
                origin: Origin::default(),
                owned,
                augment_tags: &self.tags,
                enemy_damage: damage,
                names: &self.names,
                categories: &self.categories,
            });
            order(&mut options);
            options
        }
    }

    fn split(physical: f64, magic: f64, true_damage: f64) -> Option<DamageSplit> {
        Some(DamageSplit { physical, magic, true_damage })
    }

    #[test]
    fn the_next_item_is_the_first_unowned_core_item() {
        let f = Fixture::new(vec![archetype("crit", &[6672, 3031, 3036], &[])]);
        let options = f.run(&[6672, 1001], None);
        assert_eq!(options[0].next, Some(3031));
        assert_eq!(options[0].owned_core, 1);
        assert!(options[0].core[0].owned);
        assert!(!options[0].core[1].owned);
    }

    #[test]
    fn published_paths_are_added_once_and_without_made_up_numbers() {
        let f = Fixture::new(vec![archetype("crit", &[6672, 3031], &[])]);
        let mut options = f.run(&[3075], None);
        let origin = Origin { source: "OP.GG · Mayhem".into(), patch: "16.24".into(), stale: false };
        let cores = [vec![6672, 3031], vec![3075, 3065], vec![3031, 3075]];
        add_published(&mut options, &cores, &origin, "OP.GG", &[3075], &f.names);
        order(&mut options);
        assert_eq!(options.iter().map(|o| o.key.as_str()).collect::<Vec<_>>(), ["opgg_1", "opgg_2", "crit"]);
        let first = &options[0];
        assert_eq!((first.label.as_str(), first.next, first.owned_core), ("OP.GG 1", Some(3065), 1));
        assert_eq!((first.pick_rate, first.sample_count), (None, None));
        assert_eq!(first.origin, origin);
    }

    #[test]
    fn a_finished_path_has_no_next_item() {
        let f = Fixture::new(vec![archetype("crit", &[6672, 3031], &[])]);
        assert_eq!(f.run(&[3031, 6672], None)[0].next, None);
    }

    #[test]
    fn every_archetype_is_offered() {
        let f = Fixture::new(vec![
            archetype("crit", &[1], &[]),
            archetype("on_hit", &[2], &[]),
            archetype("lethality", &[3], &[]),
            archetype("tank", &[4], &[]),
        ]);
        let options = f.run(&[], None);
        assert_eq!(
            options.iter().map(|o| o.key.as_str()).collect::<Vec<_>>(),
            ["crit", "on_hit", "lethality", "tank"],
            "with nothing owned and nothing confirmed the provider's order stays"
        );
    }

    #[test]
    fn the_path_already_started_comes_first() {
        let f = Fixture::new(vec![archetype("crit", &[6672, 3031], &[]), archetype("on_hit", &[3153, 3124], &[])]);
        let options = f.run(&[3153], None);
        assert_eq!(options[0].key, "on_hit");
        assert_eq!(options[1].key, "crit", "the other path is still offered as a choice");
    }

    #[test]
    fn confirmed_augments_order_equal_paths() {
        let mut f = Fixture::new(vec![archetype("crit", &[1], &[]), archetype("tank", &[2], &[])]);
        f.tags.insert("kResilience".into());
        let options = f.run(&[], None);
        assert_eq!(options[0].key, "tank");
        assert_eq!(options[0].fit, ["Resilience"]);
        assert!(options[1].fit.is_empty());
    }

    #[test]
    fn defensive_items_matching_the_enemy_damage_come_first() {
        let f = Fixture::new(vec![archetype("tank", &[1], &[3065, 3075, 9999])]);
        let physical = f.run(&[], split(0.7, 0.25, 0.05));
        assert_eq!(physical[0].situational[0].id, 3075);
        assert_eq!(physical[0].situational[0].note.as_deref(), Some("Armor"));
        assert_eq!(physical[0].situational[1].note, None);

        let magic = f.run(&[], split(0.25, 0.7, 0.05));
        assert_eq!(magic[0].situational[0].id, 3065);
        assert_eq!(magic[0].situational[0].note.as_deref(), Some("Magic resist"));

        let even = f.run(&[], split(0.45, 0.45, 0.1));
        assert!(even[0].situational.iter().all(|i| i.note.is_none()));
        assert_eq!(even[0].situational[0].id, 3065, "without a lead the provider's order stays");
    }

    #[test]
    fn boots_matching_the_enemy_damage_come_first() {
        let mut f = Fixture::new(vec![archetype("crit", &[1], &[])]);
        f.categories.insert(3111, vec!["Boots".into(), "SpellBlock".into()]);
        f.categories.insert(3047, vec!["Boots".into(), "Armor".into()]);
        let magic = &f.run(&[], split(0.3, 0.62, 0.08))[0].boots;
        assert_eq!(magic[0].id, 3111, "Mercury's Treads is the third boot and still shown first");
        assert_eq!(magic[0].note.as_deref(), Some("Magic resist"));
        let physical = &f.run(&[], split(0.7, 0.25, 0.05))[0].boots;
        assert_eq!(physical[0].id, 3047);
        assert_eq!(physical[0].note.as_deref(), Some("Armor"));
    }

    #[test]
    fn unknown_items_keep_their_id_without_a_made_up_name() {
        let f = Fixture::new(vec![archetype("crit", &[3031, 424242], &[])]);
        let core = &f.run(&[], None)[0].core;
        assert_eq!(core[0].name.as_deref(), Some("Infinity Edge"));
        assert_eq!(core[1].id, 424242);
        assert_eq!(core[1].name, None);
    }

    #[test]
    fn boots_and_starters_keep_the_provider_order() {
        let f = Fixture::new(vec![archetype("crit", &[1], &[])]);
        let o = &f.run(&[3047], None)[0];
        assert_eq!(o.boots.iter().map(|b| b.id).collect::<Vec<_>>(), [3006, 3047, 3111]);
        assert!(o.boots[1].owned);
        assert_eq!(o.starters.iter().map(|b| b.id).collect::<Vec<_>>(), [1038, 2003]);
    }

    #[test]
    fn labels_read_as_words() {
        assert_eq!(label("on_hit"), "On-Hit");
        assert_eq!(label("ap"), "AP");
        assert_eq!(label("attack_speed"), "Attack Speed");
        assert_eq!(label("bruiser"), "Bruiser");
    }
}
