//! Mode-aware provider selection. OP.GG uses only the public Mayhem web page and fails closed if
//! its embedded table schema changes. The existing ARAMKit dataset and CommunityDragon adapter
//! remain responsible for their respective capabilities.
use crate::engine::{self, rankings::Rankings, Engine, EngineState};
use aramkit_client::{ArchetypeBuild, ChampionRanking, Freshness};
use league_api::lcu::GameflowPhase;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::Arc};

mod cache;
pub mod opgg;
pub mod opgg_champion;
pub use cache::{database_path, open_database, unix_now};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderSelection {
    #[default]
    Auto,
    Aramkit,
    Opgg,
    Communitydragon,
}
impl ProviderSelection {
    pub fn allows_opgg(self) -> bool {
        matches!(self, Self::Auto | Self::Opgg)
    }
    pub fn allows_mayhem(self) -> bool {
        matches!(self, Self::Auto | Self::Aramkit)
    }
}
/// The provider whose augment numbers are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AugmentProvider {
    Aramkit,
    Opgg,
}
impl AugmentProvider {
    pub fn label(self) -> &'static str {
        match self {
            Self::Aramkit => "ARAMKit",
            Self::Opgg => "OP.GG",
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GameMode {
    Unsupported,
    Mayhem,
    MayhemClassic,
}

pub fn selected_mode(st: &EngineState) -> GameMode {
    if let Some(game) = &st.game {
        if game.data.game_data.game_mode.eq_ignore_ascii_case("KIWI_JADE") {
            return GameMode::MayhemClassic;
        }
        if game.data.game_data.game_mode.eq_ignore_ascii_case("KIWI") {
            return GameMode::Mayhem;
        }
    }
    match st.client.queue.as_ref().and_then(|q| mayhem_core::queues::augment_pool_for_queue(q.id, Some(&q.description)))
    {
        Some("KIWI") => GameMode::Mayhem,
        Some("KIWI_JADE") => GameMode::MayhemClassic,
        _ => GameMode::Unsupported,
    }
}
pub fn busy(st: &EngineState) -> bool {
    st.game.is_some()
        || matches!(
            st.client.phase,
            Some(GameflowPhase::GameStart | GameflowPhase::InProgress | GameflowPhase::Reconnect)
        )
}
pub fn rankings_for(st: &EngineState, mode: GameMode) -> Option<&Rankings> {
    if mode != GameMode::Mayhem {
        return None;
    }
    match st.settings.stats_provider {
        ProviderSelection::Aramkit => Some(&st.rankings),
        ProviderSelection::Opgg => Some(&st.opgg_rankings),
        ProviderSelection::Communitydragon => None,
        ProviderSelection::Auto => {
            let aramkit = &st.rankings;
            let opgg = &st.opgg_rankings;
            if !aramkit.by_id.is_empty() && st.static_data.as_ref().is_none_or(|d| d.patch == aramkit.patch) {
                Some(aramkit)
            } else if !opgg.by_id.is_empty() && st.static_data.as_ref().is_none_or(|d| d.patch == opgg.patch) {
                Some(opgg)
            } else if !aramkit.by_id.is_empty() || (opgg.by_id.is_empty() && aramkit.error.is_some()) {
                Some(aramkit)
            } else {
                Some(opgg)
            }
        }
    }
}
/// Is this the mode the providers' Mayhem numbers are about? Not the Classic-ish variant.
pub fn in_mayhem(st: &EngineState) -> bool {
    selected_mode(st) == GameMode::Mayhem
}
#[derive(Debug, Clone, Default, Serialize)]
pub struct ProviderStatus {
    pub opgg: String,
    pub aramkit: String,
    pub mayhem: String,
    /// Where the augment numbers of the current champion come from.
    pub augments: String,
    /// Where its item build paths come from.
    pub builds: String,
    pub metadata: String,
}
pub fn status(st: &EngineState) -> ProviderStatus {
    let summary = |r: &Rankings| {
        if r.by_id.is_empty() {
            r.error.clone().unwrap_or_else(|| "Unavailable".into())
        } else {
            format!(
                "{} · {}{}",
                r.source.as_deref().unwrap_or("Unknown"),
                r.patch,
                if stale(st, r) { " · cached" } else { "" }
            )
        }
    };
    ProviderStatus {
        opgg: if st.settings.uses_opgg() { summary(&st.opgg_rankings) } else { "Disabled".into() },
        aramkit: if st.settings.uses_aramkit() { summary(&st.rankings) } else { "Disabled".into() },
        mayhem: rankings_for(st, GameMode::Mayhem).map(summary).unwrap_or_else(|| "Disabled".into()),
        augments: match st.augment_source() {
            _ if st.settings.augment_source == ProviderSelection::Communitydragon => "Disabled".into(),
            Some(source) => source.label().into(),
            None => "No champion data yet".into(),
        },
        builds: match st.build_sources() {
            _ if st.settings.build_source == ProviderSelection::Communitydragon => "Disabled".into(),
            sources if sources.is_empty() => "No champion data yet".into(),
            sources => sources.join(" + "),
        },
        metadata: st
            .static_data
            .as_ref()
            .map(|d| format!("CommunityDragon · {}", d.patch))
            .unwrap_or_else(|| "Unavailable".into()),
    }
}
fn stale(st: &EngineState, r: &Rankings) -> bool {
    r.freshness == Some(Freshness::Stale) || st.static_data.as_ref().is_some_and(|d| d.patch != r.patch)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampionRow {
    #[serde(flatten)]
    stats: ChampionRanking,
    name: String,
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChampionTable {
    source: Option<String>,
    patch: Option<String>,
    stale: bool,
    error: Option<String>,
    champions: Vec<ChampionRow>,
}
#[tauri::command]
pub fn get_champion_table(engine: tauri::State<'_, Arc<Engine>>, mode: GameMode) -> ChampionTable {
    let st = engine.lock();
    let Some(r) = rankings_for(&st, mode) else {
        return ChampionTable {
            source: None,
            patch: None,
            stale: false,
            error: Some("No selected provider supports this mode".into()),
            champions: vec![],
        };
    };
    ChampionTable {
        source: r.source.clone(),
        patch: (!r.patch.is_empty()).then(|| r.patch.clone()),
        stale: stale(&st, r),
        error: r.error.clone(),
        champions: r
            .by_id
            .values()
            .map(|c| ChampionRow {
                stats: c.clone(),
                name: st
                    .static_data
                    .as_ref()
                    .and_then(|d| d.champion_names.get(&c.id).cloned())
                    .unwrap_or_else(|| format!("Champion #{}", c.id)),
            })
            .collect(),
    }
}
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BuildView {
    source: String,
    patch: String,
    stale: bool,
    items: HashMap<i64, String>,
    categories: HashMap<i64, Vec<String>>,
    archetypes: Vec<ArchetypeBuild>,
}
#[tauri::command]
pub async fn get_build(engine: tauri::State<'_, Arc<Engine>>, champion_id: i64) -> Result<Option<BuildView>, String> {
    let (dataset, items, categories, stale) = {
        let st = engine.lock();
        if !st.settings.build_source.allows_mayhem() {
            return Ok(None);
        }
        let Some(dataset) = st.dataset.current.clone() else { return Ok(None) };
        let stale = st.static_data.as_ref().is_some_and(|d| d.patch != dataset.manifest.patch);
        if let Some(build) = st.champion.build_for(champion_id).filter(|b| b.patch == dataset.manifest.patch) {
            return Ok(Some(BuildView {
                source: "ARAMKit · Mayhem".into(),
                patch: build.patch.clone(),
                stale,
                items: st.item_names.clone(),
                categories: st.item_categories.clone(),
                archetypes: build.archetypes.clone(),
            }));
        }
        (dataset, st.item_names.clone(), st.item_categories.clone(), stale)
    };
    let bundle = tokio::task::spawn_blocking(move || dataset.champion(champion_id))
        .await
        .map_err(|e| e.to_string())?
        .map_err(|e| e.to_string())?;
    Ok(bundle.map(|b| {
        let build = b.build();
        BuildView {
            source: "ARAMKit · Mayhem".into(),
            patch: build.patch,
            stale,
            items,
            categories,
            archetypes: build.archetypes,
        }
    }))
}
/// Export per-archetype files for manual import. No League installation files are touched.
#[tauri::command]
pub async fn export_build(engine: tauri::State<'_, Arc<Engine>>, champion_id: i64) -> Result<String, String> {
    let (dataset, champion, locale, dir) = {
        let st = engine.lock();
        if !st.settings.build_source.allows_mayhem() {
            return Err("ARAMKit is disabled".into());
        }
        let dataset = st.dataset.current.clone().ok_or("Mayhem dataset unavailable")?;
        let champion = st
            .static_data
            .as_ref()
            .and_then(|d| d.champion_names.get(&champion_id).cloned())
            .unwrap_or_else(|| champion_id.to_string());
        let dir =
            engine.config_path.with_file_name("exports").join(&dataset.manifest.folder).join(champion_id.to_string());
        (dataset, champion, st.client.locale.clone(), dir)
    };
    tokio::task::spawn_blocking(move || {
        let bundle = dataset.champion(champion_id).map_err(|e| e.to_string())?.ok_or("Champion build unavailable")?;
        let build = bundle.build();
        let sets = engine::itemsets::build(champion_id, &champion, locale.as_deref(), &build.archetypes, &build.patch);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        for (index, set) in sets.as_array().into_iter().flatten().enumerate() {
            std::fs::write(
                dir.join(format!("build-{}.json", index + 1)),
                serde_json::to_vec_pretty(set).map_err(|e| e.to_string())?,
            )
            .map_err(|e| e.to_string())?;
        }
        Ok(dir.display().to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_same_mode_tables_are_allowed() {
        let mut st = EngineState::default();
        assert!(rankings_for(&st, GameMode::Unsupported).is_none());
        assert!(rankings_for(&st, GameMode::MayhemClassic).is_none());
        st.settings.stats_provider = ProviderSelection::Opgg;
        assert!(rankings_for(&st, GameMode::Mayhem).is_some());
    }
    #[test]
    fn auto_falls_back_to_the_mayhem_opgg_table() {
        let mut st = EngineState::default();
        let table = aramkit_client::ChampionsResponse {
            patch: "16.24".into(),
            champions: vec![ChampionRanking { id: 78, rank: 3, ..Default::default() }],
            pool_size: 1,
            ..Default::default()
        };
        st.opgg_rankings = Rankings::from_table(&table);
        st.opgg_rankings.source = Some("OP.GG".into());
        assert_eq!(rankings_for(&st, GameMode::Mayhem).unwrap().source.as_deref(), Some("OP.GG"));
        st.rankings = Rankings::from_table(&table);
        assert_eq!(rankings_for(&st, GameMode::Mayhem).unwrap().source.as_deref(), Some("ARAMKit"));
    }
}
