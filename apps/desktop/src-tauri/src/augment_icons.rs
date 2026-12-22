//! Patch-pinned CommunityDragon augment and item icons. Prefetching is idle-only and bounded; the
//! overlay reads the local files by ID. No live match requests are needed to draw an icon.
//!
//! Augment icons are queued for the whole Mayhem pool when the patch changes. Item icons are queued
//! for the locked champion's build only, ahead of the augments, as soon as the champion is known:
//! champ select is idle time, so they are on disk before the game starts. Champion icons, for the
//! champion picker, are queued after the augments.
use crate::engine::{self, Engine};
use base64::Engine as _;
use std::{
    collections::{HashMap, HashSet, VecDeque},
    path::{Path, PathBuf},
    sync::Arc,
    time::{Duration, Instant},
};

const MAX_ICON_BYTES: usize = 256 * 1024;
const PNG_HEADER: &[u8] = b"\x89PNG\r\n\x1a\n";
/// At most this many item icons per request: one panel's worth.
const MAX_ITEM_IDS: usize = 128;
/// At most this many champion icons per request: the whole roster.
const MAX_CHAMPION_IDS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Augment,
    Item,
    Champion,
}

fn root(engine: &Engine, patch: &str) -> PathBuf {
    engine.cache_dir.join(patch).join("augment-icons")
}
fn item_root(engine: &Engine, patch: &str) -> PathBuf {
    engine.cache_dir.join(patch).join("item-icons")
}
fn champion_root(engine: &Engine, patch: &str) -> PathBuf {
    engine.cache_dir.join(patch).join("champion-icons")
}
fn dir_of(engine: &Engine, patch: &str, kind: Kind) -> PathBuf {
    match kind {
        Kind::Augment => root(engine, patch),
        Kind::Item => item_root(engine, patch),
        Kind::Champion => champion_root(engine, patch),
    }
}
/// Every item the champion's cached builds mention, in their order.
fn build_items(st: &engine::EngineState) -> Option<(i64, Vec<i64>)> {
    let id = engine::champion::wanted_champion(st)?;
    let archetypes = st.champion.build_for(id).map(|b| b.archetypes.as_slice()).unwrap_or_default();
    let published = st.opgg_cores(id).unwrap_or_default();
    let mut seen = HashSet::new();
    let items: Vec<i64> = archetypes
        .iter()
        .flat_map(|a| {
            a.core
                .iter()
                .copied()
                .chain(a.boots.iter().map(|b| b.id))
                .chain(a.starters.iter().flat_map(|s| s.items.iter().copied()))
                .chain(a.situational.iter().map(|s| s.id))
        })
        .chain(published.iter().flatten().copied())
        .filter(|id| seen.insert(*id))
        .collect();
    (!items.is_empty()).then_some((id, items))
}
fn icon_path(root: &Path, id: i64) -> PathBuf {
    root.join(format!("{id}.png"))
}
fn valid_png(bytes: &[u8]) -> bool {
    bytes.starts_with(PNG_HEADER) && bytes.len() <= MAX_ICON_BYTES
}
fn known_url(patch: &str, url: &str) -> bool {
    let base = format!("https://raw.communitydragon.org/{patch}/plugins/rcp-be-lol-game-data/global/default/");
    patch.split('.').count() == 2
        && patch.split('.').all(|v| v.parse::<u32>().is_ok())
        && (url.starts_with(&format!("{base}assets/")) || url.starts_with(&format!("{base}v1/champion-icons/")))
        && url.ends_with(".png")
}
pub fn spawn(engine: Arc<Engine>) {
    engine::spawn_task(&engine, "augment icon cache", run(engine.clone()));
}
async fn run(engine: Arc<Engine>) {
    let http = reqwest::Client::builder()
        .user_agent(concat!("Reroll/", env!("CARGO_PKG_VERSION"), " (+https://github.com/spkesDE/Reroll)"))
        .timeout(Duration::from_secs(8))
        .build()
        .expect("HTTP configuration");
    let mut patch = String::new();
    // The champion and how many items its builds had: OP.GG's paths can arrive after ARAMKit's.
    let mut champion: Option<(i64, usize)> = None;
    let mut pending: VecDeque<(Kind, i64, String)> = VecDeque::new();
    let mut next = Instant::now();
    loop {
        tokio::time::sleep(Duration::from_millis(650)).await;
        let (data, build, item_urls) = {
            let st = engine.lock();
            if crate::providers::busy(&st) {
                continue;
            }
            let build = build_items(&st);
            let urls = build.as_ref().filter(|(id, items)| champion != Some((*id, items.len()))).map(|(_, items)| {
                items.iter().filter_map(|i| st.item_icon_urls.get(i).map(|u| (*i, u.clone()))).collect::<Vec<_>>()
            });
            (st.static_data.clone(), build.map(|(id, items)| (id, items.len())), urls)
        };
        let Some(data) = data else { continue };
        if data.patch != patch {
            patch = data.patch.clone();
            champion = None;
            pending.clear();
            let dir = root(&engine, &patch);
            let mut ids = HashSet::new();
            for a in data.kiwi.iter().chain(&data.kiwi_jade) {
                if ids.insert(a.id) && known_url(&patch, &a.icon_url) && !icon_path(&dir, a.id).is_file() {
                    pending.push_back((Kind::Augment, a.id, a.icon_url.clone()));
                }
            }
            let dir = champion_root(&engine, &patch);
            for c in crate::commands::champion_list(&data.champion_names) {
                if let Some(url) = data.champion_icon_urls.get(&c.id) {
                    if known_url(&patch, url) && !icon_path(&dir, c.id).is_file() {
                        pending.push_back((Kind::Champion, c.id, url.clone()));
                    }
                }
            }
            continue;
        }
        if let (Some(id), Some(urls)) = (build, item_urls) {
            champion = Some(id);
            let dir = item_root(&engine, &patch);
            // Ahead of the augments: the panel needs these in the coming game.
            for (item, url) in urls.into_iter().rev() {
                let queued = pending.iter().any(|(k, i, _)| *k == Kind::Item && *i == item);
                if !queued && known_url(&patch, &url) && !icon_path(&dir, item).is_file() {
                    pending.push_front((Kind::Item, item, url));
                }
            }
        }
        if Instant::now() < next {
            continue;
        }
        let Some((kind, id, url)) = pending.pop_front() else { continue };
        let result = async {
            let response = http.get(&url).send().await.map_err(|e| e.to_string())?;
            if response.status() == reqwest::StatusCode::NOT_FOUND {
                return Ok(());
            }
            let mut response = response.error_for_status().map_err(|e| e.to_string())?;
            if !known_url(&patch, response.url().as_str())
                || response.content_length().is_some_and(|n| n > MAX_ICON_BYTES as u64)
            {
                return Ok(());
            }
            let mut bytes = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(|e| e.to_string())? {
                if bytes.len() + chunk.len() > MAX_ICON_BYTES {
                    return Ok(());
                }
                bytes.extend_from_slice(&chunk);
            }
            if !valid_png(&bytes) {
                return Ok(());
            }
            let dir = dir_of(&engine, &patch, kind);
            tokio::fs::create_dir_all(&dir).await.map_err(|e| e.to_string())?;
            let path = icon_path(&dir, id);
            let tmp = path.with_extension("part");
            tokio::fs::write(&tmp, &bytes).await.map_err(|e| e.to_string())?;
            tokio::fs::rename(&tmp, path).await.map_err(|e| e.to_string())?;
            Ok::<(), String>(())
        }
        .await;
        if let Err(e) = result {
            log::debug!("icon cache: {e}");
            pending.push_front((kind, id, url));
            next = Instant::now() + Duration::from_secs(120);
        }
    }
}
#[tauri::command]
pub async fn get_augment_icons(
    engine: tauri::State<'_, Arc<Engine>>,
    ids: Vec<i64>,
) -> Result<HashMap<i64, String>, String> {
    if ids.len() > 8 {
        return Err("Too many icon IDs".into());
    }
    let (dir, allowed) = {
        let st = engine.lock();
        let Some(data) = st.static_data.as_ref() else { return Ok(HashMap::new()) };
        let allowed = ids
            .into_iter()
            .filter(|id| data.kiwi.iter().chain(&data.kiwi_jade).any(|a| a.id == *id))
            .collect::<Vec<_>>();
        (root(&engine, &data.patch), allowed)
    };
    read_icons(dir, allowed).await
}
/// The cached icons of the given items. An item whose icon is not on disk yet is left out; the
/// panel draws its placeholder.
#[tauri::command]
pub async fn get_item_icons(
    engine: tauri::State<'_, Arc<Engine>>,
    ids: Vec<i64>,
) -> Result<HashMap<i64, String>, String> {
    if ids.len() > MAX_ITEM_IDS {
        return Err("Too many icon IDs".into());
    }
    let (dir, allowed) = {
        let st = engine.lock();
        let Some(data) = st.static_data.as_ref() else { return Ok(HashMap::new()) };
        let allowed = ids.into_iter().filter(|id| st.item_icon_urls.contains_key(id)).collect::<Vec<_>>();
        (item_root(&engine, &data.patch), allowed)
    };
    read_icons(dir, allowed).await
}
/// The cached icons of the given champions, for the champion picker. One not cached yet is left
/// out; the picker draws the initial instead.
#[tauri::command]
pub async fn get_champion_icons(
    engine: tauri::State<'_, Arc<Engine>>,
    ids: Vec<i64>,
) -> Result<HashMap<i64, String>, String> {
    if ids.len() > MAX_CHAMPION_IDS {
        return Err("Too many icon IDs".into());
    }
    let (dir, allowed) = {
        let st = engine.lock();
        let Some(data) = st.static_data.as_ref() else { return Ok(HashMap::new()) };
        let allowed = ids.into_iter().filter(|id| data.champion_icon_urls.contains_key(id)).collect::<Vec<_>>();
        (champion_root(&engine, &data.patch), allowed)
    };
    read_icons(dir, allowed).await
}
async fn read_icons(dir: PathBuf, ids: Vec<i64>) -> Result<HashMap<i64, String>, String> {
    tokio::task::spawn_blocking(move || {
        let mut result = HashMap::new();
        for id in ids {
            let path = icon_path(&dir, id);
            if let Ok(bytes) = std::fs::read(path) {
                if valid_png(&bytes) {
                    result.insert(
                        id,
                        format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)),
                    );
                }
            }
        }
        result
    })
    .await
    .map_err(|e| e.to_string())
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_known_patch_png_urls_are_accepted() {
        assert!(known_url("16.24","https://raw.communitydragon.org/16.24/plugins/rcp-be-lol-game-data/global/default/assets/ux/kiwi/augments/icons/a.png"));
        assert!(!known_url("16.24", "https://example.com/a.png"));
        assert!(known_url(
            "16.24",
            "https://raw.communitydragon.org/16.24/plugins/rcp-be-lol-game-data/global/default/v1/champion-icons/222.png"
        ));
        assert!(!known_url(
            "16.24",
            "https://raw.communitydragon.org/16.24/plugins/rcp-be-lol-game-data/global/default/v1/other/222.png"
        ));
        assert!(!known_url(
            "16.24",
            "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/assets/a.png"
        ));
    }
}
