//! Stat anvils: the shard catalogue the vision worker matches card names against, and the
//! rankings authored in the service's `/admin` editor.
//!
//! Three documents, with three different rhythms:
//!
//! - **The catalogue** is fixed for a patch and a language, so it is fetched once for the game's
//!   locale and kept. It is what builds the shard matcher.
//! - **The rankings** are edited by hand in the service's `/admin` editor. They come whole with the
//!   downloaded dataset (`super::dataset`, D-090), so an edit reaches the app at its next update:
//!   within 24 hours, or at once with *Update now*.
//! - **The enemy team's damage split** can only be asked for in game, because an ARAM champ select
//!   never shows the other team. It is fetched once, when the Live Client first lists them, and it
//!   breaks a tie between Armor and Magic Resist.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use aramkit_client::{AnvilCatalogue, AnvilRankings, AramkitClient, ChampionDamage, DamageSplit, Freshness};
use mayhem_core::anvils::{AnvilTier, ShardInfo};
use mayhem_vision::anvil::ShardMatcher;

use super::{Engine, EngineState};

const TICK: Duration = Duration::from_secs(1);
/// The catalogue only changes with a patch; the service itself polls every six hours.
const CATALOGUE_REFRESH: Duration = Duration::from_secs(6 * 60 * 60);
/// How soon to try again after a failure, while we have nothing.
const RETRY: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Default)]
pub struct AnvilData {
    /// The service locale the catalogue is in (`en_us`, `fr_fr`).
    pub locale: Option<String>,
    pub patch: String,
    pub catalogue: Arc<Vec<ShardInfo>>,
    /// Where the catalogue came from: the caching service, or CommunityDragon read directly when
    /// the service had none.
    pub catalogue_source: Option<&'static str>,
    pub matcher: Option<Arc<ShardMatcher>>,
    /// Written by the dataset (`dataset.rs`), which holds them whole.
    pub rankings: Option<AnvilRankings>,
    pub freshness: Option<Freshness>,
    /// Why the catalogue is missing or old. Kept apart from the rankings' error: they are fetched
    /// on different rhythms, and one succeeding says nothing about the other.
    pub catalogue_error: Option<String>,
    pub rankings_error: Option<String>,
    /// How the enemy team deals its damage. `None` outside a game and until the answer arrives,
    /// and then an Armor / Magic Resist tie is simply left as a tie.
    pub enemy_damage: Option<EnemyDamage>,
}

impl AnvilData {
    /// Everything currently wrong with the anvil data, for the settings screen.
    pub fn error(&self) -> Option<String> {
        let problems: Vec<&str> =
            [&self.catalogue_error, &self.rankings_error].into_iter().flatten().map(String::as_str).collect();
        (!problems.is_empty()).then(|| problems.join(" · "))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct EnemyDamage {
    /// The enemy champions this was asked about, sorted. A different list means a different game.
    pub champions: Vec<i64>,
    pub split: DamageSplit,
}

/// The enemy team's champion ids in a Mayhem game, sorted. Empty when there is no game, or the
/// Live Client has not said who we are yet.
fn enemy_champions(st: &EngineState) -> Vec<i64> {
    let Some(game) = st.game.as_ref().filter(|g| g.is_mayhem) else { return Vec::new() };
    let (Some(me), Some(data)) = (game.data.me(), st.static_data.as_ref()) else { return Vec::new() };
    let mut ids: Vec<i64> = game
        .data
        .all_players
        .iter()
        .filter(|p| p.team != me.team)
        .filter_map(|p| data.champion_id(p.champion_key()))
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

pub fn spawn(engine: Arc<Engine>) {
    super::spawn_task(&engine, "the anvil data", run(engine.clone()));
}

/// The static data's locale folder, as the service names locales: `default` is English.
fn service_locale(static_locale: &str) -> String {
    match static_locale {
        "" | "default" => "en_us".to_owned(),
        other => other.to_ascii_lowercase(),
    }
}

/// A catalogue read from CommunityDragon, in the service's shape: it is the same reading.
fn from_cdragon(c: static_data::anvils::AnvilCatalogue) -> AnvilCatalogue {
    AnvilCatalogue {
        patch: c.patch,
        locale: c.locale,
        shards: c
            .shards
            .into_iter()
            .map(|s| aramkit_client::AnvilShard {
                id: s.id,
                tier: s.tier,
                kind: s.kind,
                name: s.name,
                values: s.values,
                icon_url: s.icon_url,
            })
            .collect(),
    }
}

/// The service's shards as the vision crate wants them. A tier the app does not know is skipped,
/// so a future service change degrades one shard rather than the whole list.
pub fn shards_from(catalogue: &AnvilCatalogue) -> Vec<ShardInfo> {
    catalogue
        .shards
        .iter()
        .filter_map(|s| {
            let tier = match s.tier.as_str() {
                "silver" => AnvilTier::Silver,
                "gold" => AnvilTier::Gold,
                "prismatic" => AnvilTier::Prismatic,
                _ => return None,
            };
            Some(ShardInfo {
                id: s.id.clone(),
                tier,
                kind: s.kind.clone(),
                name: s.name.clone(),
                values: s.values.clone(),
            })
        })
        .collect()
}

async fn run(engine: Arc<Engine>) {
    let (base, cache_dir) = {
        let st = engine.lock();
        (st.tuning.service_base.clone(), engine.cache_dir.join("aramkit"))
    };
    let client = AramkitClient::new(base, cache_dir);
    // Once per start: earlier builds stored an answer per enemy team and per offer, and never
    // removed one.
    let removed = client.remove_obsolete_copies().await;
    if removed > 0 {
        log::info!("removed {removed} stored responses that are no longer used");
    }
    let mut catalogue_at: Option<Instant> = None;
    let mut damage = DamageCache::default();
    let mut damage_at: Option<Instant> = None;
    let path = crate::providers::database_path(&engine);
    loop {
        tokio::time::sleep(TICK).await;

        let (wanted_locale, have_locale, matcher_cfg, enemies, have_enemies, static_patch, in_game) = {
            let st = engine.lock();
            (
                st.static_data.as_ref().map(|d| service_locale(&d.locale)),
                st.anvils.locale.clone(),
                st.tuning.matcher,
                enemy_champions(&st),
                st.anvils.enemy_damage.as_ref().map(|d| d.champions.clone()),
                st.static_data.as_ref().map(|d| d.patch.clone()),
                st.game.is_some(),
            )
        };

        // The catalogue, once the game's language is known.
        if let Some(locale) = wanted_locale {
            let due = have_locale.as_deref() != Some(locale.as_str())
                || catalogue_at.is_none_or(|t| t.elapsed() >= CATALOGUE_REFRESH);
            let backing_off =
                have_locale.as_deref() != Some(locale.as_str()) && catalogue_at.is_some_and(|t| t.elapsed() < RETRY);
            if due && !backing_off && {
                let st = engine.lock();
                !crate::providers::busy(&st) && st.settings.stats_provider.allows_mayhem()
            } {
                catalogue_at = Some(Instant::now());
                // The service first; when it has no catalogue, the same reading straight from
                // CommunityDragon for the game's patch. During a game only a cached one: the string
                // table it needs is a large download.
                let fetched = match client.anvils(&locale).await {
                    Ok(fetched) => Ok((fetched, "service")),
                    Err(service_error) => match static_patch.as_deref() {
                        Some(patch) => {
                            let cd = static_data::CDragon::new(engine.cache_dir.clone());
                            let cd = if in_game { cd.cache_only() } else { cd };
                            match cd.anvil_catalogue(patch, &locale).await {
                                Ok(c) => {
                                    log::info!(
                                        "anvil shards from CommunityDragon, the service failed: {service_error}"
                                    );
                                    Ok((
                                        aramkit_client::Fetched { value: from_cdragon(c), freshness: Freshness::Live },
                                        "CommunityDragon",
                                    ))
                                }
                                Err(e) => Err(format!("{service_error}; CommunityDragon: {e}")),
                            }
                        }
                        None => Err(service_error.to_string()),
                    },
                };
                match fetched {
                    Ok((fetched, source)) => {
                        let shards = shards_from(&fetched.value);
                        let matcher = ShardMatcher::new(matcher_cfg, &shards);
                        let mut st = engine.lock();
                        st.log_event(format!(
                            "anvil shards ready: {} in {locale} for {}, from {source}",
                            shards.len(),
                            fetched.value.patch
                        ));
                        st.anvils.catalogue_source = Some(source);
                        st.anvils.locale = Some(locale);
                        st.anvils.patch = fetched.value.patch;
                        st.anvils.catalogue = Arc::new(shards);
                        st.anvils.matcher = Some(Arc::new(matcher));
                        st.anvils.freshness = Some(fetched.freshness);
                        st.anvils.catalogue_error = None;
                    }
                    Err(e) => {
                        let mut st = engine.lock();
                        st.anvils.catalogue_error = Some(format!("anvil shards: {e}"));
                        st.log_event(format!("could not fetch anvil shards: {e}"));
                    }
                }
            }
        }

        // Prefetch public per-champion profiles in small batches while idle. The current enemy
        // roster is never sent anywhere. A partial roster leaves the damage split unknown.
        let (patch, ids, allowed) = {
            let st = engine.lock();
            (
                st.dataset.manifest().map(|m| m.patch.clone()),
                st.rankings.by_id.keys().copied().collect::<Vec<_>>(),
                !crate::providers::busy(&st) && st.settings.stats_provider.allows_mayhem(),
            )
        };
        if let Some(patch) = patch {
            if damage.patch != patch {
                damage = load_damage(&path, &patch)
                    .unwrap_or_else(|_| DamageCache { patch: patch.clone(), ..Default::default() });
                if damage.patch != patch {
                    damage = DamageCache { patch: patch.clone(), ..Default::default() };
                }
            }
            if allowed
                && damage_at.is_none_or(|t| Instant::now().saturating_duration_since(t) >= Duration::from_secs(8))
            {
                let batch: Vec<_> = ids.into_iter().filter(|id| !damage.requested.contains(id)).take(10).collect();
                if !batch.is_empty() {
                    damage_at = Some(Instant::now());
                    match client.damage(&batch).await {
                        Ok(response) if response.patch == patch => {
                            damage.requested.extend(batch);
                            for profile in response.champions {
                                if profile.damage_per_game > 0.0 && profile.sample_count > 0 {
                                    damage.profiles.insert(profile.id, profile);
                                }
                            }
                            if let Err(e) = save_damage(&path, &damage) {
                                log::warn!("damage cache: {e}");
                            }
                        }
                        Ok(_) => {
                            log::debug!("damage dataset patch changed");
                            damage_at = Some(Instant::now() + Duration::from_secs(60));
                        }
                        Err(e) => {
                            log::debug!("damage profile refresh: {e}");
                            damage_at = Some(Instant::now() + Duration::from_secs(60));
                        }
                    }
                }
            }
        }
        let mut st = engine.lock();
        if enemies.is_empty()
            || !crate::providers::mayhem_data_allowed(&st)
            || st.static_data.as_ref().is_some_and(|d| d.patch != damage.patch)
        {
            st.anvils.enemy_damage = None;
        } else if have_enemies.as_ref() != Some(&enemies) {
            st.anvils.enemy_damage =
                team_split(&damage.profiles, &enemies).map(|split| EnemyDamage { champions: enemies, split });
        }
    }
}

#[derive(Default, serde::Serialize, serde::Deserialize)]
struct DamageCache {
    patch: String,
    requested: HashSet<i64>,
    profiles: HashMap<i64, ChampionDamage>,
}
fn load_damage(path: &std::path::Path, patch: &str) -> Result<DamageCache, String> {
    let db = crate::providers::open_database(path)?;
    let body: String = db
        .query_row(
            "SELECT payload FROM provider_cache WHERE provider='aramkit-damage' AND mode='mayhem' AND patch=?1",
            [patch],
            |r| r.get(0),
        )
        .map_err(|e| e.to_string())?;
    serde_json::from_str(&body).map_err(|e| e.to_string())
}
fn save_damage(path: &std::path::Path, data: &DamageCache) -> Result<(), String> {
    let mut db = crate::providers::open_database(path)?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT OR REPLACE INTO provider_cache VALUES ('aramkit-damage','mayhem',?1,?2,?3)",
        rusqlite::params![
            data.patch,
            crate::providers::unix_now(),
            serde_json::to_string(data).map_err(|e| e.to_string())?
        ],
    )
    .map_err(|e| e.to_string())?;
    tx.execute(
        "DELETE FROM provider_cache WHERE provider='aramkit-damage' AND mode='mayhem' AND patch!=?1",
        [&data.patch],
    )
    .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}
fn team_split(profiles: &HashMap<i64, ChampionDamage>, enemies: &[i64]) -> Option<DamageSplit> {
    let mut split = DamageSplit::default();
    let mut total = 0.0;
    for id in enemies {
        let p = profiles.get(id)?;
        let weight = p.damage_per_game;
        total += weight;
        split.physical += p.split.physical * weight;
        split.magic += p.split.magic * weight;
        split.true_damage += p.split.true_damage * weight;
    }
    if total <= 0.0 || !total.is_finite() {
        return None;
    }
    Some(DamageSplit {
        physical: split.physical / total,
        magic: split.magic / total,
        true_damage: split.true_damage / total,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use aramkit_client::AnvilShard;

    #[test]
    fn one_fetch_succeeding_does_not_clear_the_others_error() {
        let mut data = AnvilData::default();
        assert_eq!(data.error(), None);
        data.catalogue_error = Some("anvil shards: unreachable".into());
        data.rankings_error = Some("anvil rankings: unreachable".into());
        // The rankings come back; the catalogue is still missing and must still say so.
        data.rankings_error = None;
        assert_eq!(data.error().as_deref(), Some("anvil shards: unreachable"));
        data.rankings_error = Some("anvil rankings: 503".into());
        assert_eq!(data.error().as_deref(), Some("anvil shards: unreachable · anvil rankings: 503"));
    }

    #[test]
    fn english_is_the_default_locale_folder() {
        assert_eq!(service_locale("default"), "en_us");
        assert_eq!(service_locale("fr_fr"), "fr_fr");
    }

    #[test]
    fn unknown_tiers_are_skipped_not_fatal() {
        let shard = |id: &str, tier: &str| AnvilShard {
            id: id.into(),
            tier: tier.into(),
            values: vec![1.0],
            ..Default::default()
        };
        let catalogue = AnvilCatalogue { shards: vec![shard("a", "gold"), shard("b", "mythic")], ..Default::default() };
        let shards = shards_from(&catalogue);
        assert_eq!(shards.len(), 1);
        assert_eq!(shards[0].tier, AnvilTier::Gold);
    }
    #[test]
    fn composition_requires_complete_cached_profiles_and_weights_damage() {
        let profiles = HashMap::from([
            (
                1,
                ChampionDamage {
                    id: 1,
                    split: DamageSplit { physical: 1.0, magic: 0.0, true_damage: 0.0 },
                    damage_per_game: 300.0,
                    sample_count: 100,
                },
            ),
            (
                2,
                ChampionDamage {
                    id: 2,
                    split: DamageSplit { physical: 0.0, magic: 1.0, true_damage: 0.0 },
                    damage_per_game: 100.0,
                    sample_count: 100,
                },
            ),
        ]);
        let split = team_split(&profiles, &[1, 2]).unwrap();
        assert!((split.physical - 0.75).abs() < 1e-8);
        assert!(team_split(&profiles, &[1, 3]).is_none());
    }
}
