//! Patch-pinned CommunityDragon augment icons. Prefetching is idle-only and bounded; the overlay
//! reads the local files by recognized ID. No live match requests are needed to draw an icon.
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
fn root(engine: &Engine, patch: &str) -> PathBuf {
    engine.cache_dir.join(patch).join("augment-icons")
}
fn icon_path(root: &Path, id: i64) -> PathBuf {
    root.join(format!("{id}.png"))
}
fn valid_png(bytes: &[u8]) -> bool {
    bytes.starts_with(PNG_HEADER) && bytes.len() <= MAX_ICON_BYTES
}
fn known_url(patch: &str, url: &str) -> bool {
    patch.split('.').count() == 2
        && patch.split('.').all(|v| v.parse::<u32>().is_ok())
        && url.starts_with(&format!(
            "https://raw.communitydragon.org/{patch}/plugins/rcp-be-lol-game-data/global/default/assets/"
        ))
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
    let mut pending = VecDeque::new();
    let mut next = Instant::now();
    loop {
        tokio::time::sleep(Duration::from_millis(650)).await;
        let data = {
            let st = engine.lock();
            if crate::providers::busy(&st) {
                continue;
            }
            st.static_data.clone()
        };
        let Some(data) = data else { continue };
        if data.patch != patch {
            patch = data.patch.clone();
            pending.clear();
            let dir = root(&engine, &patch);
            let mut ids = HashSet::new();
            for a in data.kiwi.iter().chain(&data.kiwi_jade) {
                if ids.insert(a.id) && known_url(&patch, &a.icon_url) && !icon_path(&dir, a.id).is_file() {
                    pending.push_back((a.id, a.icon_url.clone()));
                }
            }
        }
        if Instant::now() < next {
            continue;
        }
        let Some((id, url)) = pending.pop_front() else { continue };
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
            let dir = root(&engine, &patch);
            tokio::fs::create_dir_all(&dir).await.map_err(|e| e.to_string())?;
            let path = icon_path(&dir, id);
            let tmp = path.with_extension("part");
            tokio::fs::write(&tmp, &bytes).await.map_err(|e| e.to_string())?;
            tokio::fs::rename(&tmp, path).await.map_err(|e| e.to_string())?;
            Ok::<(), String>(())
        }
        .await;
        if let Err(e) = result {
            log::debug!("augment icon cache: {e}");
            pending.push_front((id, url));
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
    tokio::task::spawn_blocking(move || {
        let mut result = HashMap::new();
        for id in allowed {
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
        assert!(!known_url(
            "16.24",
            "https://raw.communitydragon.org/latest/plugins/rcp-be-lol-game-data/global/default/assets/a.png"
        ));
    }
}
