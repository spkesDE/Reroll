//! OP.GG adapter for the public Mayhem pages and their patch-scoped local cache.
use super::{busy, database_path, open_database, unix_now};
use crate::engine::{self, rankings::Rankings, Engine};
use aramkit_client::{ChampionRanking, ChampionsResponse, Freshness};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::HashMap,
    path::Path,
    sync::Arc,
    time::{Duration, Instant},
};
const OPGG_URL: &str = "https://op.gg/lol/modes/aram-mayhem";
const UPDATE_EVERY: Duration = Duration::from_secs(24 * 3600);
const RETRY_EVERY: Duration = Duration::from_secs(60 * 60);
fn load_cache(path: &Path) -> Result<Option<(ChampionsResponse, u64)>, String> {
    let db = open_database(path)?;
    let row:Option<(String,u64)>=db.query_row("SELECT payload,checked_at FROM provider_cache WHERE provider='opgg' AND mode='mayhem' ORDER BY checked_at DESC LIMIT 1",[],|r|Ok((r.get(0)?,r.get(1)?))).optional().map_err(|e|e.to_string())?;
    row.map(|(payload, time)| serde_json::from_str(&payload).map(|value| (value, time)).map_err(|e| e.to_string()))
        .transpose()
}
fn save_cache(path: &Path, table: &ChampionsResponse) -> Result<(), String> {
    let mut db = open_database(path)?;
    let tx = db.transaction().map_err(|e| e.to_string())?;
    tx.execute(
        "INSERT OR REPLACE INTO provider_cache VALUES ('opgg','mayhem',?1,?2,?3)",
        params![table.patch, unix_now(), serde_json::to_string(table).map_err(|e| e.to_string())?],
    )
    .map_err(|e| e.to_string())?;
    tx.execute("DELETE FROM provider_cache WHERE provider='opgg' AND patch!=?1", [&table.patch])
        .map_err(|e| e.to_string())?;
    tx.commit().map_err(|e| e.to_string())
}

/// The public page includes JSON strings containing the displayed Mayhem table. Read those strings
/// as JSON (rather than blindly unescaping the page), and require the ARAM mode + global patch
/// markers associated with the page. No internal service or private API is contacted.
fn page_payloads(html: &str) -> impl Iterator<Item = String> + '_ {
    html.split("self.__next_f.push(").skip(1).filter_map(|chunk| {
        let payload = chunk.split_once(")</script>")?.0;
        let array: Vec<Value> = serde_json::from_str(payload).ok()?;
        array.get(1)?.as_str().map(str::to_owned)
    })
}
#[derive(Deserialize)]
struct OpRow {
    id: i64,
    key: Option<String>,
    rank: Option<i64>,
    tier: Option<i64>,
    win_rate: Option<f64>,
    pick_rate: Option<f64>,
}
fn parse_opgg(html: &str) -> Result<ChampionsResponse, String> {
    let mut patch = None;
    let mut rows = None;
    for payload in page_payloads(html) {
        if let Some((_, tail)) = payload.split_once("\"query\":{\"region\":\"global\",\"tier\":\"all\",\"patch\":\"") {
            if payload.contains("\"isAramMayhem\":true") {
                patch = tail.split('"').next().filter(|v| valid_patch(v)).map(str::to_owned);
            }
        }
        for (_, tail) in payload.match_indices("\"champions\":[").map(|(i, x)| (i, &payload[i + x.len() - 1..])) {
            let mut parser = serde_json::Deserializer::from_str(tail).into_iter::<Vec<OpRow>>();
            if let Some(Ok(parsed)) = parser.next() {
                if tail[parser.byte_offset()..].starts_with(",\"type\":\"aram\",\"region\":\"global\"")
                    && tail[parser.byte_offset()..].starts_with(",\"type\":\"aram\",\"region\":\"global\",\"query\"")
                    && tail[parser.byte_offset()..]
                        .split_once("}]")
                        .is_some_and(|(v, _)| v.contains("\"isAramMayhem\":true"))
                {
                    rows = Some(parsed);
                }
            }
        }
    }
    let patch = patch.ok_or("OP.GG did not identify a global Mayhem patch")?;
    let rows = rows.ok_or("OP.GG Mayhem table format unavailable")?;
    let mut champions = Vec::new();
    let mut ids = std::collections::HashSet::new();
    for row in rows {
        let Some(rank) = row.rank else { continue };
        let win_rate = row.win_rate;
        let pick_rate = row.pick_rate;
        if row.id <= 0
            || rank <= 0
            || win_rate.is_some_and(|v| !(0.0..=1.0).contains(&v))
            || pick_rate.is_some_and(|v| !(0.0..=1.0).contains(&v))
            || !ids.insert(row.id)
        {
            return Err("Invalid OP.GG champion row".into());
        }
        champions.push(ChampionRanking {
            id: row.id,
            provider_key: row.key,
            rank,
            tier: row.tier.map(|v| v.to_string()),
            win_rate,
            pick_rate,
            sample_count: None,
        });
    }
    if champions.len() < 100 {
        return Err("OP.GG champion table incomplete".into());
    }
    champions.sort_by_key(|r| r.rank);
    Ok(ChampionsResponse { patch, data_date: String::new(), pool_size: champions.len() as i64, champions })
}
fn valid_patch(value: &str) -> bool {
    let mut parts = value.split('.');
    parts.next().is_some_and(|v| v.parse::<u32>().is_ok())
        && parts.next().is_some_and(|v| v.parse::<u32>().is_ok())
        && parts.next().is_none()
}
fn opgg_rankings(table: &ChampionsResponse, freshness: Freshness) -> Rankings {
    let mut r = Rankings::from_table(table);
    r.source = Some("OP.GG".into());
    r.freshness = Some(freshness);
    r
}
pub fn spawn(engine: Arc<Engine>) {
    engine::spawn_task(&engine, "Mayhem OP.GG provider", run(engine.clone()));
}
async fn run(engine: Arc<Engine>) {
    let path = database_path(&engine);
    let cached = tokio::task::spawn_blocking({
        let path = path.clone();
        move || load_cache(&path)
    })
    .await;
    let mut checked = 0;
    if let Ok(Ok(Some((table, at)))) = cached {
        checked = at;
        engine.lock().opgg_rankings = opgg_rankings(&table, Freshness::Stale);
    }
    let http = reqwest::Client::builder()
        .user_agent(concat!("Reroll/", env!("CARGO_PKG_VERSION"), " (+https://github.com/spkesDE/Reroll)"))
        .timeout(Duration::from_secs(20))
        .build()
        .expect("HTTP configuration");
    let mut next =
        Instant::now() + UPDATE_EVERY.saturating_sub(Duration::from_secs(unix_now().saturating_sub(checked)));
    let mut last_request = None;
    loop {
        tokio::time::sleep(Duration::from_secs(2)).await;
        let (allowed, automatic, manual, patch_changed) = {
            let st = engine.lock();
            (
                st.settings.stats_provider.allows_opgg() && !busy(&st),
                st.settings.auto_update_statistics,
                st.opgg_update_requested,
                st.static_data
                    .as_ref()
                    .is_some_and(|d| !st.opgg_rankings.patch.is_empty() && d.patch != st.opgg_rankings.patch),
            )
        };
        let due = Instant::now() >= next;
        let rate_limited = last_request.is_some_and(|at: Instant| at.elapsed() < RETRY_EVERY);
        if !allowed || rate_limited || !(manual || patch_changed || due && (automatic || checked == 0)) {
            continue;
        }
        engine.lock().opgg_update_requested = false;
        last_request = Some(Instant::now());
        let result = async {
            let response = http
                .get(OPGG_URL)
                .send()
                .await
                .map_err(|e| e.to_string())?
                .error_for_status()
                .map_err(|e| e.to_string())?;
            if response.url().as_str() != OPGG_URL {
                return Err("Unexpected OP.GG redirect".into());
            }
            let html = response.text().await.map_err(|e| e.to_string())?;
            parse_opgg(&html)
        }
        .await;
        match result {
            Ok(table) => {
                let stored = tokio::task::spawn_blocking({
                    let path = path.clone();
                    let table = table.clone();
                    move || save_cache(&path, &table)
                })
                .await;
                if !matches!(stored, Ok(Ok(()))) {
                    log::warn!("could not cache OP.GG table: {stored:?}");
                }
                checked = unix_now();
                engine.lock().opgg_rankings = opgg_rankings(&table, Freshness::Live);
                next = Instant::now() + UPDATE_EVERY;
            }
            Err(error) => {
                let mut st = engine.lock();
                st.opgg_rankings.error = Some(error);
                st.opgg_rankings.freshness = Some(Freshness::Stale);
                next = Instant::now() + RETRY_EVERY;
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OpggGuide {
    patch: String,
    source: String,
    balance: Vec<BalanceModifier>,
    builds: Vec<OpggBuild>,
    items: HashMap<i64, String>,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
struct BalanceModifier {
    label: String,
    value: String,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct OpggBuild {
    core: Vec<i64>,
    pick_rate: Option<f64>,
    win_rate: Option<f64>,
    sample_count: Option<u64>,
}
fn parse_opgg_guide(html: &str, slug: &str, patch: &str) -> Result<OpggGuide, String> {
    let mode_marker = format!(r#"<link rel="canonical" href="{OPGG_URL}/{slug}/build"/>"#);
    let query_marker = format!(r#""query":{{"region":"global","tier":"all","patch":"{patch}"}}"#);
    if !html.contains(&mode_marker)
        || !page_payloads(html).any(|p| p.contains("\"isAramMayhem\":true") && p.contains(&query_marker))
    {
        return Err("OP.GG guide did not match the requested mode, champion and patch".into());
    }
    let mut balance = Vec::new();
    if let Some((_, section)) = html.split_once(">Balance adjustment</p>") {
        let section = section.get(..section.len().min(6000)).unwrap_or(section);
        for label in [
            "Damage dealt",
            "Damage taken",
            "Attack speed",
            "Cooldown reduction",
            "Healing",
            "Tenacity",
            "Shield amount",
            "Energy regen",
        ] {
            let marker = format!(">{label}</div><div ");
            if let Some((_, tail)) = section.split_once(&marker) {
                if let Some((_, value)) = tail.split_once('>') {
                    if let Some((value, _)) = value.split_once("</div>") {
                        let value = value.replace("<!-- -->", "");
                        if value == "-" || value.trim_end_matches('%').parse::<f64>().is_ok() {
                            balance.push(BalanceModifier { label: label.into(), value });
                        }
                    }
                }
            }
        }
    }
    let mut builds = Vec::new();
    if let Some((_, table)) = html.split_once("<caption>Builds Table</caption>") {
        let table = table.split_once("</table>").map(|(table, _)| table).unwrap_or_default();
        for row in table.split("<tr").skip(1).filter_map(|s| s.split_once("</tr>").map(|(r, _)| r)) {
            let ids: Vec<i64> = row
                .split("/item/")
                .skip(1)
                .filter_map(|s| s.split_once(".png").and_then(|(id, _)| id.parse().ok()))
                .collect();
            let values: Vec<f64> = row
                .split("<strong ")
                .skip(1)
                .filter_map(|s| {
                    s.split_once('>')
                        .and_then(|(_, v)| v.split_once("%</strong>"))
                        .and_then(|(v, _)| v.parse::<f64>().ok())
                        .filter(|v| (0.0..=100.0).contains(v))
                })
                .collect();
            let sample = row
                .split(" games</span>")
                .next()
                .and_then(|s| s.rsplit('>').next())
                .and_then(|s| s.replace(',', "").parse::<u64>().ok());
            if ids.len() >= 2 {
                builds.push(OpggBuild {
                    core: ids,
                    pick_rate: values.first().map(|v| v / 100.0),
                    win_rate: values.get(1).map(|v| v / 100.0),
                    sample_count: sample,
                });
            }
        }
    }
    if balance.len() != 8 && builds.is_empty() {
        return Err("OP.GG guide format unavailable".into());
    }
    Ok(OpggGuide { patch: patch.into(), source: "OP.GG · Mayhem".into(), balance, builds, items: HashMap::new() })
}
#[tauri::command]
pub async fn get_opgg_guide(
    engine: tauri::State<'_, Arc<Engine>>,
    champion_id: i64,
    refresh: bool,
) -> Result<Option<OpggGuide>, String> {
    let (patch, slug, items) = {
        let st = engine.lock();
        if !st.settings.stats_provider.allows_opgg() {
            return Err("OP.GG is disabled".into());
        }
        let row = st.opgg_rankings.get(champion_id).ok_or("Mayhem OP.GG rankings unavailable")?;
        let slug = row
            .provider_key
            .clone()
            .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'))
            .ok_or("OP.GG champion key unavailable; refresh rankings")?;
        (st.opgg_rankings.patch.clone(), slug, st.item_names.clone())
    };
    let path = database_path(&engine);
    let mode_key = format!("mayhem-guide-{champion_id}");
    let cached = {
        let path = path.clone();
        let patch = patch.clone();
        let key = mode_key.clone();
        tokio::task::spawn_blocking(move || -> Result<Option<OpggGuide>, String> {
            let db = open_database(&path)?;
            let value: Option<String> = db
                .query_row(
                    "SELECT payload FROM provider_cache WHERE provider='opgg' AND mode=?1 AND patch=?2",
                    params![key, patch],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|e| e.to_string())?;
            value.map(|v| serde_json::from_str(&v).map_err(|e| e.to_string())).transpose()
        })
        .await
        .map_err(|e| e.to_string())??
    };
    if let Some(mut guide) = cached {
        guide.items = items;
        return Ok(Some(guide));
    }
    if !refresh {
        return Ok(None);
    }
    if busy(&engine.lock()) {
        return Err("Guide is not cached; load it before your next match".into());
    }
    static LAST: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);
    {
        let mut last = LAST.lock().map_err(|e| e.to_string())?;
        if last.is_some_and(|t| t.elapsed() < Duration::from_secs(30)) {
            return Err("OP.GG guide requests are limited to one every 30 seconds".into());
        }
        *last = Some(Instant::now());
    }
    let url = format!("{OPGG_URL}/{slug}/build");
    let http = reqwest::Client::builder()
        .user_agent(concat!("Reroll/", env!("CARGO_PKG_VERSION"), " (+https://github.com/spkesDE/Reroll)"))
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|e| e.to_string())?;
    let response =
        http.get(&url).send().await.map_err(|e| e.to_string())?.error_for_status().map_err(|e| e.to_string())?;
    if response.url().as_str() != url {
        return Err("Unexpected OP.GG guide redirect".into());
    }
    let mut guide = parse_opgg_guide(&response.text().await.map_err(|e| e.to_string())?, &slug, &patch)?;
    let payload = serde_json::to_string(&guide).map_err(|e| e.to_string())?;
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let db = open_database(&path)?;
        db.execute(
            "INSERT OR REPLACE INTO provider_cache VALUES ('opgg',?1,?2,?3,?4)",
            params![mode_key, patch, unix_now(), payload],
        )
        .map_err(|e| e.to_string())?;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())??;
    guide.items = items;
    Ok(Some(guide))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opgg_page_requires_mode_and_patch() {
        let rows: Vec<_> = (1..=100).map(|id| serde_json::json!({"id":id,"rank":id,"tier":1,"key":"test"})).collect();
        let payload = format!(
            r#"{{"champions":{},"type":"aram","region":"global","query":{{"region":"global","tier":"all","patch":"16.24"}},"versions":["16.24"],"isAramMayhem":true}}]"#,
            serde_json::to_string(&rows).unwrap()
        );
        let page = |p: String| format!("<script>self.__next_f.push({})</script>", serde_json::json!([1, p]));
        let table = parse_opgg(&page(payload.clone())).unwrap();
        assert_eq!(table.champions.len(), 100);
        assert_eq!(table.patch, "16.24");
        assert_eq!(table.champions[0].win_rate, None);
        assert!(parse_opgg(&page(payload.replace("isAramMayhem\":true", "isAramMayhem\":false"))).is_err());
        assert!(parse_opgg("<html>").is_err());
    }
    #[test]
    fn guide_keeps_published_item_ids_without_inventing_rates() {
        let payload = r#"{"query":{"region":"global","tier":"all","patch":"16.24"},"isAramMayhem":true}"#;
        let page = format!(
            r#"<link rel="canonical" href="{OPGG_URL}/poppy/build"/><script>self.__next_f.push({})</script><caption>Builds Table</caption><tbody><tr><td><img src="https://opgg-static.example/lol/16.24.1/item/3084.png"/><img src="https://opgg-static.example/lol/16.24.1/item/3121.png"/></td></tr></tbody></table>"#,
            serde_json::json!([1, payload])
        );
        let guide = parse_opgg_guide(&page, "poppy", "16.24").unwrap();
        assert_eq!(guide.builds[0].core, [3084, 3121]);
        assert_eq!(guide.builds[0].pick_rate, None);
        assert_eq!(guide.builds[0].sample_count, None);
        assert!(guide.balance.is_empty());
        assert!(parse_opgg_guide(&page, "lux", "16.24").is_err());
        assert!(parse_opgg_guide(&page, "poppy", "16.23").is_err());
    }
}
