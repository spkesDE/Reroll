//! The stat anvil catalogue, read straight from CommunityDragon.
//!
//! The same reading the caching service does (`service/src/domain/anvils.ts`), for when it has no
//! catalogue: Mayhem's shards are `AnvilData` objects in a game bin, each pointing at a spell whose
//! `DataValues` are the shard's fixed stats, and their names are keys into the per-locale string
//! table. Riot has moved the bin twice, so every known place is tried, newest first.
//!
//! The string table is large (about 32 MB), so only the few shard names are kept: the built
//! catalogue is what is cached, once per patch and locale.

use std::collections::{HashMap, HashSet};
use std::fmt;

use serde::de::{DeserializeSeed, IgnoredAny, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

/// Where the shards have been found, newest first. Up to 16.21 the ARAM map bin; on 16.22 a bin
/// of their own under its path hash; from 16.23 the same bin under its name.
pub const ANVIL_BINS: [&str; 3] = [
    "game/maps/modespecificdata/statanvils.bin.json",
    "game/unknown/507cdd64276919f5.bin.json",
    "game/data/maps/shipping/map12/map12.bin.json",
];

/// In the bin but never offered in Mayhem.
const EXCLUDED: [&str; 3] = ["ARAM_StatAnvil_Random", "ARAM_GoldStatAnvil_Random", "ARAM_StatAnvil_Pristine"];

/// Silver, gold, prismatic: the order everywhere.
pub const TIERS: [&str; 3] = ["silver", "gold", "prismatic"];

/// `AnvilTypes` codes as the bin uses them.
fn tier_of(code: i64) -> Option<&'static str> {
    match code {
        0 => Some("silver"),
        8 => Some("gold"),
        9 => Some("prismatic"),
        _ => None,
    }
}

/// One shard in one tier, as the service hands it out.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnvilShard {
    /// `AugmentNameId`, e.g. `ARAM_GoldStatAnvil_MR`.
    pub id: String,
    pub tier: String,
    /// The stats it grants, `DataValues` names joined with `+`. The same across tiers.
    pub kind: String,
    pub name: String,
    /// The numbers the card prints; fractions as the percentages the card shows.
    pub values: Vec<f64>,
    pub icon_url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AnvilCatalogue {
    pub patch: String,
    /// The string table locale, `en_us`, `fr_fr`.
    pub locale: String,
    /// Silver, then gold, then prismatic; within a tier, by id.
    pub shards: Vec<AnvilShard>,
}

/// A shard as read from the bin, before its name is looked up.
#[derive(Debug, Clone, PartialEq)]
pub struct RawShard {
    pub id: String,
    pub name_key: String,
    pub tiers: Vec<&'static str>,
    pub kind: String,
    pub values: Vec<f64>,
    pub icon_path: String,
}

/// Every Mayhem shard in one parsed bin, by id. A bin with none gives an empty list.
pub fn shards_from_bin(doc: &Value) -> Result<Vec<RawShard>, String> {
    let objects = doc.as_object().ok_or("parsing the anvil bin: not an object")?;
    let mut out = Vec::new();
    for object in objects.values() {
        if object.get("__type").and_then(Value::as_str) != Some("AnvilData") {
            continue;
        }
        let field = |name: &str| object.get(name).and_then(Value::as_str).unwrap_or_default().to_owned();
        let id = field("AugmentNameId");
        if id.is_empty() || EXCLUDED.contains(&id.as_str()) {
            continue;
        }
        let codes: Vec<i64> = object
            .get("AnvilTypes")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_i64)
            .collect();
        let tiers: Vec<&'static str> =
            TIERS.into_iter().filter(|t| codes.iter().any(|&c| tier_of(c) == Some(*t))).collect();
        if tiers.is_empty() {
            return Err(format!("shard {id} has no known AnvilTypes"));
        }
        let spell = objects
            .get(&field("RootSpell"))
            .ok_or_else(|| format!("shard {id} points at a RootSpell the bin does not have"))?;
        let mut names = Vec::new();
        let mut values = Vec::new();
        let data_values = spell.pointer("/mSpell/DataValues").and_then(Value::as_array);
        for dv in data_values.into_iter().flatten() {
            let (Some(name), Some(first)) =
                (dv.get("name").and_then(Value::as_str), dv.pointer("/values/0").and_then(Value::as_f64))
            else {
                continue;
            };
            names.push(name.to_owned());
            values.push(display_value(first));
        }
        if names.is_empty() {
            return Err(format!("shard {id} has no DataValues"));
        }
        out.push(RawShard {
            id,
            name_key: field("NameTra").to_lowercase(),
            tiers,
            kind: names.join("+"),
            values,
            icon_path: field("AugmentSmallIconPath"),
        });
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(out)
}

/// The number the card prints: fractions are percentages (0.15 → 15, -0.1 → -10), to one decimal.
fn display_value(value: f64) -> f64 {
    let shown = if value.abs() < 1.0 { value * 100.0 } else { value };
    // 0.175 * 100 is 17.499999999999996; `round` rounds half away from zero, as the service does.
    (shown * 10.0).round() / 10.0
}

/// Only the `wanted` keys of a string table's `entries`, read as the document streams past: the
/// table has hundreds of thousands of entries and we need a few dozen.
pub fn names_from_table(bytes: &[u8], wanted: &HashSet<String>) -> Result<HashMap<String, String>, String> {
    struct Table<'w>(&'w HashSet<String>);
    struct Entries<'w>(&'w HashSet<String>);

    impl<'de> DeserializeSeed<'de> for Entries<'_> {
        type Value = HashMap<String, String>;
        fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
            d.deserialize_map(self)
        }
    }
    impl<'de> Visitor<'de> for Entries<'_> {
        type Value = HashMap<String, String>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("the string table's entries")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut found = HashMap::new();
            while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
                if self.0.contains(key.as_ref()) {
                    // Strings in every table seen; anything else is skipped, not fatal.
                    if let Value::String(s) = map.next_value::<Value>()? {
                        found.insert(key.into_owned(), s);
                    }
                } else {
                    map.next_value::<IgnoredAny>()?;
                }
            }
            Ok(found)
        }
    }
    impl<'de> Visitor<'de> for Table<'_> {
        type Value = HashMap<String, String>;
        fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
            f.write_str("a string table")
        }
        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut found = HashMap::new();
            while let Some(key) = map.next_key::<std::borrow::Cow<'de, str>>()? {
                if key == "entries" {
                    found = map.next_value_seed(Entries(self.0))?;
                } else {
                    map.next_value::<IgnoredAny>()?;
                }
            }
            Ok(found)
        }
    }

    let mut de = serde_json::Deserializer::from_slice(bytes);
    let found = de.deserialize_map(Table(wanted)).map_err(|e| format!("parsing the string table: {e}"))?;
    de.end().map_err(|e| format!("parsing the string table: {e}"))?;
    Ok(found)
}

/// Shards and names joined into the catalogue the service would have sent.
pub fn catalogue(
    patch: &str,
    locale: &str,
    base: &str,
    raw: &[RawShard],
    names: &HashMap<String, String>,
) -> AnvilCatalogue {
    let mut shards: Vec<AnvilShard> = raw
        .iter()
        .flat_map(|r| {
            r.tiers.iter().map(move |tier| {
                let name = clean_name(names.get(&r.name_key).map(String::as_str).unwrap_or_default());
                AnvilShard {
                    id: r.id.clone(),
                    tier: (*tier).to_owned(),
                    kind: r.kind.clone(),
                    name: if name.is_empty() { r.id.clone() } else { name },
                    values: r.values.clone(),
                    icon_url: icon_url(base, patch, &r.icon_path),
                }
            })
        })
        .collect();
    let rank = |t: &str| TIERS.iter().position(|x| *x == t).unwrap_or(TIERS.len());
    shards.sort_by(|a, b| rank(&a.tier).cmp(&rank(&b.tier)).then_with(|| a.id.cmp(&b.id)));
    AnvilCatalogue { patch: patch.to_owned(), locale: locale.to_owned(), shards }
}

/// Names carry markup now and then: `Armor Penetration Shard<br>`.
fn clean_name(raw: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in raw.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.trim().to_owned()
}

/// `assets/ux/cherry/augments/statanvil/gold_mr.tex` → the PNG CommunityDragon converts it to.
fn icon_url(base: &str, patch: &str, path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let tail = path.trim_start_matches('/').to_lowercase();
    let tail = tail.strip_suffix(".tex").or_else(|| tail.strip_suffix(".dds")).unwrap_or(&tail);
    format!("{base}/{patch}/game/{tail}.png")
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP_16_19: &str = include_str!("../../../service/fixtures/anvils/map12.anvils.16.19.json");
    const BIN_16_22: &str = include_str!("../../../service/fixtures/anvils/507cdd64276919f5.anvils.16.22.json");
    const BIN_16_24: &str = include_str!("../../../service/fixtures/anvils/statanvils.anvils.16.24.json");
    const EN: &str = include_str!("../../../service/fixtures/anvils/stringtable.en_us.16.19.json");
    const FR: &str = include_str!("../../../service/fixtures/anvils/stringtable.fr_fr.16.19.json");
    const BASE: &str = "https://raw.communitydragon.org";

    fn raw(bin: &str) -> Vec<RawShard> {
        shards_from_bin(&serde_json::from_str(bin).unwrap()).unwrap()
    }

    fn build(table: &str, locale: &str) -> AnvilCatalogue {
        let raw = raw(MAP_16_19);
        let wanted = raw.iter().map(|r| r.name_key.clone()).collect();
        let names = names_from_table(table.as_bytes(), &wanted).unwrap();
        catalogue("16.19", locale, BASE, &raw, &names)
    }

    fn find<'c>(c: &'c AnvilCatalogue, tier: &str, id: &str) -> &'c AnvilShard {
        c.shards.iter().find(|s| s.tier == tier && s.id == id).unwrap_or_else(|| panic!("{id} missing from {tier}"))
    }

    #[test]
    fn has_pools_of_thirteen_thirteen_and_eight() {
        let c = build(EN, "en_us");
        let count = |t: &str| c.shards.iter().filter(|s| s.tier == t).count();
        assert_eq!([count("silver"), count("gold"), count("prismatic")], [13, 13, 8]);
        assert!(!c.shards.iter().any(|s| s.id.ends_with("_Random") || s.id == "ARAM_StatAnvil_Pristine"));
    }

    /// The service's cases: every value visible on the reference screenshots.
    #[test]
    fn prints_the_values_the_cards_print() {
        let c = build(EN, "en_us");
        for (tier, id, values) in [
            ("silver", "ARAM_StatAnvil_AR", vec![12.0]),
            ("silver", "ARAM_StatAnvil_HP", vec![110.0]),
            ("silver", "ARAM_StatAnvil_AP", vec![15.0]),
            ("gold", "ARAM_GoldStatAnvil_Hybrid2", vec![25.0, 25.0]),
            ("gold", "ARAM_GoldStatAnvil_CritChance", vec![25.0]),
            ("gold", "ARAM_GoldStatAnvil_MPen", vec![18.0]),
            ("gold", "ARAM_GoldStatAnvil_MR", vec![45.0]),
            ("prismatic", "ARAM_StatAnvil_HS", vec![25.0]),
            ("prismatic", "ARAM_StatAnvil_MS", vec![15.0, -10.0]),
            ("prismatic", "ARAM_StatAnvil_Tenacity", vec![30.0]),
            ("prismatic", "ARAM_PrisStatAnvil_MPen", vec![17.5]),
        ] {
            assert_eq!(find(&c, tier, id).values, values, "{id}");
        }
    }

    #[test]
    fn names_shards_in_the_locale_without_markup() {
        let en = build(EN, "en_us");
        assert_eq!(find(&en, "gold", "ARAM_GoldStatAnvil_Hybrid2").name, "Might Shard");
        assert_eq!(find(&en, "prismatic", "ARAM_PrisStatAnvil_Lethality").name, "Armor Penetration Shard");
        let fr = build(FR, "fr_fr");
        assert_eq!(find(&fr, "silver", "ARAM_StatAnvil_AR").name, "Fragment d'armure");
        assert_eq!(find(&fr, "prismatic", "ARAM_PrisStatAnvil_MPen").name, "Fragment de pénétration magique");
    }

    #[test]
    fn keeps_only_the_wanted_strings() {
        let names = names_from_table(EN.as_bytes(), &HashSet::from(["cherry_statanvil_ar_name".to_owned()])).unwrap();
        assert_eq!(names.len(), 1);
        assert_eq!(names["cherry_statanvil_ar_name"], "Armor Shard");
    }

    #[test]
    fn points_icons_at_the_converted_png() {
        assert_eq!(
            find(&build(EN, "en_us"), "gold", "ARAM_GoldStatAnvil_MR").icon_url,
            "https://raw.communitydragon.org/16.19/game/assets/ux/cherry/augments/statanvil/gold_mr.png"
        );
    }

    /// Riot moved the shards on 16.22 and CommunityDragon renamed the bin on 16.23: the same 34.
    #[test]
    fn every_known_bin_holds_the_same_shards() {
        let ids =
            |raw: Vec<RawShard>| raw.into_iter().map(|r| format!("{}:{}", r.id, r.tiers.join(","))).collect::<Vec<_>>();
        let map = ids(raw(MAP_16_19));
        assert_eq!(map.len(), 34);
        assert_eq!(ids(raw(BIN_16_22)), map);
        assert_eq!(ids(raw(BIN_16_24)), map);
        // A map bin without them is simply empty.
        assert!(shards_from_bin(&serde_json::json!({"{0001}": {"__type": "MapContainer"}})).unwrap().is_empty());
    }
}
