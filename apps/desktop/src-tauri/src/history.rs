//! Personal history from the local player's live data. Missing final events or scores remain unknown.
use crate::{
    engine::{Engine, EngineState},
    providers::{database_path, open_database, unix_now, GameMode},
};
use rusqlite::params;
use serde::Serialize;
use std::{path::Path, sync::Arc};

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MatchRecord {
    id: String,
    champion: String,
    mode: String,
    patch: Option<String>,
    duration: u64,
    ended_at: u64,
    result: Option<String>,
    kills: Option<i64>,
    deaths: Option<i64>,
    assists: Option<i64>,
}

pub fn record(st: &EngineState) -> Option<(u64, MatchRecord)> {
    let game = st.game.as_ref()?;
    let me = game.data.me()?;
    if me.is_bot || me.champion_name.is_empty() || game.last_game_time < 10.0 {
        return None;
    }
    let mode = if game.data.game_data.game_mode.eq_ignore_ascii_case("KIWI_JADE") {
        "mayhem-classic"
    } else if game.is_mayhem {
        if crate::providers::selected_mode(st) == GameMode::MayhemClassic {
            "mayhem-classic"
        } else {
            "mayhem"
        }
    } else {
        return None;
    };
    let result = game
        .data
        .events
        .events
        .iter()
        .rev()
        .find(|e| e.name == "GameEnd")
        .and_then(|e| e.result.clone())
        .filter(|r| matches!(r.as_str(), "Win" | "Lose"));
    let scores = me.scores.as_ref();
    let row = MatchRecord {
        id: st.client.match_id.map(|id| format!("lcu-{id}")).or_else(|| st.observed_match_id.clone())?,
        champion: me.champion_name.clone(),
        mode: mode.into(),
        patch: st.static_data.as_ref().map(|d| d.patch.clone()),
        duration: game.last_game_time.max(0.0) as u64,
        ended_at: unix_now(),
        result,
        kills: scores.and_then(|s| s.kills),
        deaths: scores.and_then(|s| s.deaths),
        assists: scores.and_then(|s| s.assists),
    };
    Some((game.id, row))
}
pub fn save(path: &Path, row: &MatchRecord) -> Result<(), String> {
    let db = open_database(path)?;
    db.execute("INSERT INTO matches VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT(id) DO UPDATE SET duration=MAX(matches.duration,excluded.duration),ended_at=MAX(matches.ended_at,excluded.ended_at),result=COALESCE(excluded.result,matches.result),kills=COALESCE(excluded.kills,matches.kills),deaths=COALESCE(excluded.deaths,matches.deaths),assists=COALESCE(excluded.assists,matches.assists) WHERE matches.result IS NULL OR excluded.result IS NOT NULL",params![row.id,row.champion,row.mode,row.patch,row.duration,row.ended_at,row.result,row.kills,row.deaths,row.assists]).map_err(|e|e.to_string())?;
    Ok(())
}
fn read(path: &Path) -> Result<Vec<MatchRecord>, String> {
    let db = open_database(path)?;
    let mut stmt=db.prepare("SELECT id,champion,mode,patch,duration,ended_at,result,kills,deaths,assists FROM matches ORDER BY ended_at DESC").map_err(|e|e.to_string())?;
    let rows = stmt
        .query_map([], |r| {
            Ok(MatchRecord {
                id: r.get(0)?,
                champion: r.get(1)?,
                mode: r.get(2)?,
                patch: r.get(3)?,
                duration: r.get(4)?,
                ended_at: r.get(5)?,
                result: r.get(6)?,
                kills: r.get(7)?,
                deaths: r.get(8)?,
                assists: r.get(9)?,
            })
        })
        .map_err(|e| e.to_string())?;
    rows.collect::<Result<Vec<_>, _>>().map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn get_history(engine: tauri::State<'_, Arc<Engine>>) -> Result<Vec<MatchRecord>, String> {
    let path = database_path(&engine);
    tokio::task::spawn_blocking(move || read(&path)).await.map_err(|e| e.to_string())?
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn result_survives_partial_observation() {
        let path = std::env::temp_dir().join(format!("reroll-history-{}.sqlite3", std::process::id()));
        let mut row = MatchRecord {
            id: "fixture".into(),
            champion: "Lux".into(),
            mode: "mayhem".into(),
            patch: None,
            duration: 100,
            ended_at: 1,
            result: None,
            kills: None,
            deaths: None,
            assists: None,
        };
        save(&path, &row).unwrap();
        row.result = Some("Win".into());
        row.kills = Some(6);
        save(&path, &row).unwrap();
        row.result = None;
        row.kills = None;
        save(&path, &row).unwrap();
        let rows = read(&path).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].result.as_deref(), Some("Win"));
        assert_eq!(rows[0].kills, Some(6));
        let _ = std::fs::remove_file(path);
    }
}
