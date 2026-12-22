//! Everything about the champion you locked, read from the downloaded dataset (D-090).
//!
//! The augment offer lasts seconds and the reroll button is instant, so nothing in game may wait on
//! a network call, and nothing does: every champion's numbers are on disk before the overlay shows
//! anything (`dataset.rs`). A lock reads one file, about 650 KB, with the ranked augment pool for
//! each rarity at each of the four stages and the build archetypes the item sets are made from.
//!
//! In ARAM nothing is locked by hand: the client assigns a champion when champ select opens, and
//! every bench swap changes it. Each change reads that champion's file again.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use aramkit_client::{BuildResponse, Freshness, PoolResponse, StoredDataset};
use mayhem_core::ranking::Rarity;

use super::snapshot::{AugmentPopularity, PopularityTier};
use super::Engine;

/// How often to check whether the locked champion has changed.
const TICK: Duration = Duration::from_millis(500);

/// The rarities an offer can be, lowest first. The cards in an offer share one, except a
/// golden reroll, which is one step further along this list.
pub const RARITIES: [Rarity; 3] = Rarity::ALL;

/// The four offers, at levels 1, 7, 11 and 15.
pub const STAGES: [u8; 4] = [1, 2, 3, 4];

#[derive(Debug, Clone, Default)]
pub struct ChampionData {
    /// Who this data is for. `None` before the first lock-in.
    pub champion_id: Option<i64>,
    /// Ranked pools by `(rarity, stage)`.
    pub pools: HashMap<(Rarity, u8), PoolResponse>,
    /// Champion-specific selection counts across the full Mayhem catalogue, computed once per bundle.
    pub popularity: HashMap<i64, AugmentPopularity>,
    pub build: Option<BuildResponse>,
    pub loading: bool,
    pub error: Option<String>,
    /// `Stale` when this came off an on-disk copy because the service was unreachable. `None` for
    /// the downloaded dataset, which is on disk by design.
    pub freshness: Option<Freshness>,
    /// The dataset folder this was read from. A newer dataset is read again, and until it has been,
    /// this stays in use: an update landing mid-offer must not blank the cards.
    pub dataset_folder: Option<String>,
}

impl ChampionData {
    pub fn pool(&self, champion_id: i64, rarity: Rarity, stage: u8) -> Option<&PoolResponse> {
        if self.champion_id != Some(champion_id) {
            return None;
        }
        self.pools.get(&(rarity, stage))
    }

    pub fn build_for(&self, champion_id: i64) -> Option<&BuildResponse> {
        if self.champion_id != Some(champion_id) {
            return None;
        }
        self.build.as_ref()
    }

    /// Everything arrived. Used by the UI to say whether the next offer will be instant.
    pub fn is_ready(&self, champion_id: i64) -> bool {
        self.champion_id == Some(champion_id)
            && self.build.is_some()
            && self.pools.len() == RARITIES.len() * STAGES.len()
    }
}

pub fn spawn(engine: Arc<Engine>) {
    super::spawn_task(&engine, "the champion data prefetch", run(engine.clone()));
}

async fn run(engine: Arc<Engine>) {
    loop {
        tokio::time::sleep(TICK).await;

        let (champion_id, dataset) = {
            let st = engine.lock();
            let Some(champion_id) = wanted_champion(&st) else { continue };
            // Nothing is shown before the dataset is on disk, so there is nothing to read yet.
            let Some(dataset) = st.dataset.current.clone() else { continue };
            // Held already, from this dataset.
            if st.champion.champion_id == Some(champion_id)
                && st.champion.dataset_folder.as_deref() == Some(dataset.manifest.folder.as_str())
            {
                continue;
            }
            (champion_id, dataset)
        };

        let read = tokio::task::spawn_blocking({
            let dataset = dataset.clone();
            move || dataset.champion(champion_id)
        })
        .await;

        let mut st = engine.lock();
        // The champion or the dataset changed while this read: the next tick reads again.
        let current = st.dataset.current.as_ref().is_some_and(|d| Arc::ptr_eq(d, &dataset));
        if wanted_champion(&st) != Some(champion_id) || !current {
            continue;
        }
        st.champion = match read {
            Ok(Ok(Some(bundle))) => {
                let mut data = from_bundle(champion_id, &bundle);
                data.dataset_folder = Some(dataset.manifest.folder.clone());
                let note = format!(
                    "champion {champion_id} ready: {} pools and the build, from the statistics of {}",
                    data.pools.len(),
                    bundle.data_date
                );
                st.log_event(note);
                data
            }
            Ok(Ok(None)) => {
                let error = format!("no statistics for champion {champion_id} in this dataset");
                st.log_event(error.clone());
                ChampionData {
                    champion_id: Some(champion_id),
                    error: Some(error),
                    dataset_folder: Some(dataset.manifest.folder.clone()),
                    ..Default::default()
                }
            }
            Ok(Err(e)) => failed(&mut st, champion_id, &dataset, e.to_string()),
            Err(e) => failed(&mut st, champion_id, &dataset, e.to_string()),
        };
    }
}

/// The champion's data as the stats engine and the item-set writer read it.
fn from_bundle(champion_id: i64, bundle: &aramkit_client::ChampionBundle) -> ChampionData {
    let pools: HashMap<(Rarity, u8), PoolResponse> =
        bundle.pool_responses().filter_map(|p| Some(((Rarity::parse(&p.rarity)?, p.stage?), p))).collect();
    let expected = RARITIES.len() * STAGES.len();
    let error = (pools.len() < expected).then(|| format!("the dataset holds {} of {expected} pools", pools.len()));
    let popularity = if pools.len() == expected { overall_popularity(&pools) } else { HashMap::new() };
    ChampionData {
        champion_id: Some(champion_id),
        pools,
        popularity,
        build: Some(bundle.build()),
        loading: false,
        error,
        freshness: None,
        dataset_folder: None,
    }
}

/// The service repeats the full catalogue and champion-specific stage samples in every pool.
/// Keep each sample once, preferring its pooled champion count when that row is available.
/// Global fallback counts are from a different population and cannot enter this ranking.
fn overall_popularity(pools: &HashMap<(Rarity, u8), PoolResponse>) -> HashMap<i64, AugmentPopularity> {
    #[derive(Default)]
    struct Counts {
        all: i64,
        stages: [i64; STAGES.len()],
    }

    let mut counts = HashMap::<i64, Counts>::new();
    for pool in pools.values() {
        for row in &pool.augments {
            let count = counts.entry(row.id).or_default();
            if row.source == "champion" {
                count.all = count.all.max(row.sample_count);
            }
            // Legacy bundles may only carry the current stage count.
            if row.source == "stage" {
                if let Some(stage) = pool.stage.and_then(|s| STAGES.iter().position(|&n| n == s)) {
                    count.stages[stage] = count.stages[stage].max(row.sample_count);
                }
            }
            for row in &row.by_stage {
                if let Some(stage) = STAGES.iter().position(|&n| n == row.stage) {
                    count.stages[stage] = count.stages[stage].max(row.sample_count);
                }
            }
        }
    }

    let total = counts.len();
    let observed: Vec<_> = counts
        .into_iter()
        .map(|(id, count)| {
            let samples = if count.all > 0 { count.all } else { count.stages.iter().sum() };
            (id, samples as f64, Some(samples))
        })
        .filter(|&(_, samples, _)| samples > 0.0)
        .collect();
    rank_popularity(total, observed)
}

/// Ranks and tiers from how often each augment was picked: `(id, picks or share, sample count)`, the
/// last only where the provider publishes it. `total` is the size of the provider's catalogue.
pub fn rank_popularity(total: usize, mut observed: Vec<(i64, f64, Option<i64>)>) -> HashMap<i64, AugmentPopularity> {
    observed.sort_unstable_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let ranked = observed.len();
    let selections: f64 = observed.iter().map(|&(_, picks, _)| picks).sum();
    let mut rank = 0;
    let mut previous = None;
    observed
        .into_iter()
        .enumerate()
        .map(|(index, (id, picks, sample_count))| {
            if previous != Some(picks) {
                rank = index + 1;
                previous = Some(picks);
            }
            let percentile = (rank - 1) as f64 / ranked as f64;
            let tier = match percentile {
                p if p < 0.1 => PopularityTier::S,
                p if p < 0.3 => PopularityTier::A,
                p if p < 0.6 => PopularityTier::B,
                p if p < 0.8 => PopularityTier::C,
                _ => PopularityTier::D,
            };
            (
                id,
                AugmentPopularity {
                    rank,
                    total,
                    ranked,
                    tier,
                    sample_count,
                    pick_share: picks / selections,
                    low_sample: sample_count.is_some_and(|n| n < 200),
                },
            )
        })
        .collect()
}

fn failed(st: &mut super::EngineState, champion_id: i64, dataset: &StoredDataset, error: String) -> ChampionData {
    st.log_event(format!(
        "champion {champion_id}: the statistics in {} could not be read: {error}",
        dataset.dir.display()
    ));
    ChampionData {
        champion_id: Some(champion_id),
        error: Some(error),
        dataset_folder: Some(dataset.manifest.folder.clone()),
        ..Default::default()
    }
}

/// The champion we should be holding data for.
///
/// Champ select is the point of this, but a game already in progress is used as a fallback so the
/// app still works when it was started mid-game and never saw a lock-in.
pub(crate) fn wanted_champion(st: &super::EngineState) -> Option<i64> {
    // Chosen by hand because detection was wrong: wins over both the client and the game.
    st.champion_override.or_else(|| detected_champion(st))
}

/// The champion the client locked, else the one the game reports for the local player.
pub(crate) fn detected_champion(st: &super::EngineState) -> Option<i64> {
    if let Some(id) = st.client.locked_champion {
        return Some(id);
    }
    let game = st.game.as_ref().filter(|g| g.is_mayhem)?;
    let key = game.data.me()?.champion_key();
    st.static_data.as_ref()?.champion_id(key)
}

#[cfg(test)]
mod popularity_tests {
    use super::*;
    use aramkit_client::{AugmentInfo, StageInfo};

    #[test]
    fn full_catalogue_ranking_uses_champion_picks_once_across_rarities() {
        let staged = AugmentInfo {
            id: 1,
            source: "stage".into(),
            sample_count: 600,
            by_stage: vec![
                StageInfo { stage: 1, sample_count: 600, ..Default::default() },
                StageInfo { stage: 2, sample_count: 400, ..Default::default() },
            ],
            ..Default::default()
        };
        let pooled = AugmentInfo { id: 2, source: "champion".into(), sample_count: 700, ..Default::default() };
        let tied = AugmentInfo { id: 3, source: "champion".into(), sample_count: 700, ..Default::default() };
        let small = AugmentInfo { id: 4, source: "champion".into(), sample_count: 20, ..Default::default() };
        let global = AugmentInfo { id: 5, source: "global".into(), sample_count: 1_000_000, ..Default::default() };
        let missing = AugmentInfo { id: 6, ..Default::default() };
        let pools = [
            (
                (Rarity::Silver, 1),
                PoolResponse { stage: Some(1), augments: vec![staged.clone(), missing], ..Default::default() },
            ),
            (
                (Rarity::Silver, 2),
                PoolResponse {
                    stage: Some(2),
                    augments: vec![AugmentInfo { sample_count: 400, ..staged }],
                    ..Default::default()
                },
            ),
            (
                (Rarity::Gold, 1),
                PoolResponse { stage: Some(1), augments: vec![pooled.clone(), global], ..Default::default() },
            ),
            ((Rarity::Gold, 2), PoolResponse { stage: Some(2), augments: vec![pooled], ..Default::default() }),
            (
                (Rarity::Prismatic, 1),
                PoolResponse { stage: Some(1), augments: vec![tied, small], ..Default::default() },
            ),
        ]
        .into();
        let result = overall_popularity(&pools);
        assert_eq!(result.len(), 4);
        let best = result[&1];
        assert_eq!((best.rank, best.total, best.ranked), (1, 6, 4));
        assert_eq!(best.sample_count, Some(1000));
        assert_eq!(best.tier, PopularityTier::S);
        assert!((best.pick_share - 1000.0 / 2420.0).abs() < 1e-10);
        assert_eq!(result[&2].sample_count, Some(700));
        assert_eq!(result[&2].rank, 2);
        assert_eq!(result[&3].rank, 2);
        assert_eq!(result[&4].rank, 4);
        assert!(result[&4].low_sample);
        assert!(!result.contains_key(&5));
        assert!(!result.contains_key(&6));
    }
}
