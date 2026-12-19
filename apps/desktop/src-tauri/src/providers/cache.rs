//! Local SQLite connection shared by providers and history.
use crate::engine::Engine;
use rusqlite::Connection;
use std::{
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// Shared app database for provider cache and personal match records. A short-lived connection
/// keeps reads off the engine mutex and avoids owning a SQL connection on the UI thread.
pub fn database_path(engine: &Engine) -> PathBuf {
    engine.config_path.with_file_name("reroll.sqlite3")
}
pub fn open_database(path: &Path) -> Result<Connection, String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let db = Connection::open(path).map_err(|e| e.to_string())?;
    db.busy_timeout(Duration::from_secs(3)).map_err(|e| e.to_string())?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS provider_cache(provider TEXT NOT NULL, mode TEXT NOT NULL, patch TEXT NOT NULL, checked_at INTEGER NOT NULL, payload TEXT NOT NULL, PRIMARY KEY(provider,mode,patch));
       CREATE TABLE IF NOT EXISTS matches(id TEXT PRIMARY KEY, champion TEXT NOT NULL, mode TEXT NOT NULL, patch TEXT, duration INTEGER NOT NULL, ended_at INTEGER NOT NULL, result TEXT, kills INTEGER, deaths INTEGER, assists INTEGER);").map_err(|e|e.to_string())?;
    Ok(db)
}
pub fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs()
}
