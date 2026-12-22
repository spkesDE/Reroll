//! Commands invoked from the frontends. Errors are returned as strings for display.

use std::sync::Arc;

use league_api::lcu::{ChatStatus, LcuClient};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::config::Settings;
use crate::engine::snapshot::AppSnapshot;
use crate::engine::Engine;
use crate::portable::Mode;
use crate::updates::{UpdateStatus, Updates};

type Shared<'a> = State<'a, Arc<Engine>>;

#[tauri::command]
pub fn get_snapshot(engine: Shared<'_>) -> AppSnapshot {
    engine.lock().snapshot()
}

/// The settings the companion window edits. Named for the file they are kept in.
#[tauri::command]
pub fn get_config(engine: Shared<'_>) -> Settings {
    engine.lock().settings.clone()
}

/// A change to the settings. Every field is optional and an absent one is left as it is, so a
/// checkbox can save itself without knowing the rest.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsPatch {
    /// An empty string clears it, which hands the choice back to discovery.
    league_dir: Option<String>,
    overlay_enabled: Option<bool>,
    simple_mode: Option<bool>,
    item_build_overlay: Option<bool>,
    item_build_always: Option<bool>,
    item_build_compact: Option<bool>,
    manage_item_sets: Option<bool>,
    auto_accept: Option<bool>,
    keep_in_tray: Option<bool>,
    start_minimized: Option<bool>,
    check_updates_on_startup: Option<bool>,
    auto_update_statistics: Option<bool>,
    overlay_opacity: Option<f32>,
    overlay_scale: Option<f32>,
    overlay_offset_y: Option<i32>,
    overlay_offset_x: Option<i32>,
    stats_provider: Option<crate::providers::ProviderSelection>,
    augment_source: Option<crate::providers::ProviderSelection>,
    build_source: Option<crate::providers::ProviderSelection>,
}

#[tauri::command]
pub fn save_settings(app: AppHandle, engine: Shared<'_>, settings: SettingsPatch) -> Result<(), String> {
    let (keep_in_tray, start_minimized) = {
        let mut st = engine.lock();
        let cfg = &mut st.settings;
        if let Some(dir) = settings.league_dir {
            let dir = dir.trim();
            cfg.league_dir = (!dir.is_empty()).then(|| dir.into());
        }
        if let Some(on) = settings.overlay_enabled {
            cfg.overlay_enabled = on;
        }
        if let Some(on) = settings.simple_mode {
            cfg.simple_mode = on;
        }
        if let Some(on) = settings.item_build_overlay {
            cfg.item_build_overlay = on;
        }
        if let Some(on) = settings.item_build_always {
            cfg.item_build_always = on;
        }
        if let Some(on) = settings.item_build_compact {
            cfg.item_build_compact = on;
        }
        if let Some(on) = settings.manage_item_sets {
            cfg.manage_item_sets = false;
            let _ = on;
        }
        if let Some(on) = settings.auto_accept {
            cfg.auto_accept = false;
            let _ = on;
        }
        if let Some(on) = settings.keep_in_tray {
            cfg.keep_in_tray = on;
        }
        if let Some(on) = settings.start_minimized {
            cfg.start_minimized = on;
        }
        if let Some(on) = settings.check_updates_on_startup {
            cfg.check_updates_on_startup = on;
        }
        if let Some(on) = settings.auto_update_statistics {
            cfg.auto_update_statistics = on;
        }
        if let Some(value) = settings.overlay_opacity {
            cfg.overlay_opacity = value.clamp(0.35, 1.0);
        }
        if let Some(value) = settings.overlay_scale {
            cfg.overlay_scale = value.clamp(0.75, 1.25);
        }
        if let Some(value) = settings.overlay_offset_x {
            cfg.overlay_offset_x = value.clamp(-8, 8);
        }
        if let Some(value) = settings.overlay_offset_y {
            cfg.overlay_offset_y = value.clamp(-12, 0);
        }
        if let Some(provider) = settings.stats_provider {
            cfg.stats_provider = provider;
        }
        if let Some(provider) = settings.augment_source {
            cfg.augment_source = provider;
        }
        if let Some(provider) = settings.build_source {
            cfg.build_source = provider;
        }
        let shell = (cfg.keep_in_tray, cfg.start_minimized);
        st.settings_dirty = true;
        shell
    };
    engine.save_settings_if_dirty();
    crate::shell::set_tray_visible(&app, keep_in_tray);
    crate::shell::sync_autostart(&app, start_minimized)
}

/// Looks for newer statistics now, whatever the automatic update says. The download runs in the
/// background; the snapshot follows it.
#[tauri::command]
pub fn update_statistics(engine: Shared<'_>) {
    let mut st = engine.lock();
    crate::engine::dataset::request_update(&mut st);
    st.opgg_update_requested = true;
}

/// The player may confirm which of the recognized offers they actually chose. Seeing a card does
/// not imply selection, and no action is sent to League.
/// One champion for the override picker.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct ChampionName {
    pub id: i64,
    pub name: String,
}

/// Every champion of the patch's static data, by name, each name once (the catalogue also lists
/// variants under other IDs with the same name; the lowest ID is the champion itself). Local data
/// only: CommunityDragon's `champion-summary.json`, already loaded with the patch.
pub fn champion_list(names: &std::collections::HashMap<i64, String>) -> Vec<ChampionName> {
    let mut by_name: std::collections::BTreeMap<String, i64> = Default::default();
    for (&id, name) in names {
        if id <= 0 || name.trim().is_empty() {
            continue;
        }
        let entry = by_name.entry(name.clone()).or_insert(id);
        *entry = (*entry).min(id);
    }
    let mut list: Vec<ChampionName> = by_name.into_iter().map(|(name, id)| ChampionName { id, name }).collect();
    list.sort_by_key(|c| c.name.to_lowercase());
    list
}

#[tauri::command]
pub fn get_champions(engine: Shared<'_>) -> Vec<ChampionName> {
    engine.lock().static_data.as_ref().map(|d| champion_list(&d.champion_names)).unwrap_or_default()
}

/// Use this champion instead of the detected one, for when detection is wrong. `None` hands the
/// choice back to detection. Kept until the game ends; never persisted.
#[tauri::command]
pub fn set_champion_override(engine: Shared<'_>, champion_id: Option<i64>) -> Result<(), String> {
    let mut st = engine.lock();
    if let Some(id) = champion_id {
        let known = st.static_data.as_ref().is_some_and(|d| d.champion_names.contains_key(&id));
        if !known {
            return Err(format!("Unknown champion {id}"));
        }
    }
    if st.champion_override != champion_id {
        st.champion_override = champion_id;
        st.log_event(match champion_id {
            Some(id) => format!("champion override: {id}"),
            None => "champion override cleared".into(),
        });
    }
    Ok(())
}

/// Where the player dropped the item build panel, `[x, y]` as fractions of the game window, or
/// `None` for its default place.
#[tauri::command]
pub fn set_item_build_position(engine: Shared<'_>, position: Option<[f32; 2]>) -> Result<(), String> {
    let position = match position {
        Some([x, y]) if x.is_finite() && y.is_finite() => Some([x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)]),
        Some(_) => return Err("Invalid position".into()),
        None => None,
    };
    {
        let mut st = engine.lock();
        if st.settings.item_build_position == position {
            return Ok(());
        }
        st.settings.item_build_position = position;
        st.settings_dirty = true;
    }
    engine.save_settings_if_dirty();
    Ok(())
}

/// Show this build path as the main one, by its key, or `None` to go back to the automatic order.
/// Kept until the game ends; never persisted.
#[tauri::command]
pub fn choose_item_build(engine: Shared<'_>, key: Option<String>) -> Result<(), String> {
    engine.lock().choose_item_build(key)
}

#[tauri::command]
pub fn set_selected_augments(engine: Shared<'_>, mut ids: Vec<i64>) -> Result<(), String> {
    let mut st = engine.lock();
    let game = st.game.as_ref().filter(|g| g.is_mayhem).ok_or("No active Mayhem game")?;
    ids.sort_unstable();
    ids.dedup();
    if ids.len() > usize::from(game.stages_unlocked(&st.tuning.augment_schedule))
        || ids.iter().any(|id| !game.offers.seen_augments().contains(id))
    {
        return Err("Choose only recognized augments and unlocked stages".into());
    }
    st.selected_augment_ids = ids;
    Ok(())
}

/// The running match as a question for an AI assistant, for the companion window to copy.
#[tauri::command]
pub fn get_match_prompt(engine: Shared<'_>) -> Result<String, String> {
    crate::engine::match_prompt::build(&engine.lock())
}

/// The chat status the client reports now, for the companion window's radio buttons. `None` when
/// the client is closed, the read fails, or the status is one the buttons do not offer.
#[tauri::command]
pub async fn get_chat_status(engine: Shared<'_>) -> Result<Option<ChatStatus>, String> {
    let Some(credentials) = engine.lock().client.credentials.clone() else {
        return Ok(None);
    };
    Ok(LcuClient::new(&credentials).chat_status().await.ok().flatten())
}

/// Sets the chat status. Sent once, when the user picks a radio button; nothing re-applies
/// it if the client changes the status afterwards.
#[tauri::command]
pub async fn set_chat_status(engine: Shared<'_>, status: ChatStatus) -> Result<(), String> {
    let credentials = engine.lock().client.credentials.clone().ok_or("the League client was not found")?;
    let result = LcuClient::new(&credentials).set_chat_status(status).await;
    let mut st = engine.lock();
    match result {
        Ok(()) => {
            st.log_event(format!("chat status set to {}", status.availability()));
            Ok(())
        }
        Err(e) => {
            let message = format!("chat status not set: {e}");
            st.log_event(message.clone());
            Err(message)
        }
    }
}

/// A render error caught by a window's error boundary, sent here because the webview has no log
/// of its own: without this a broken overlay is simply blank, with nothing anywhere to say why.
#[tauri::command]
pub fn report_frontend_error(engine: Shared<'_>, window: tauri::Window, message: String, stack: Option<String>) {
    // Bounded: this is text from the webview, and it goes to a file.
    let clip = |text: &str, max: usize| text.chars().take(max).collect::<String>();
    log::error!(
        "{} window: {}\n{}",
        window.label(),
        clip(&message, 500),
        clip(stack.as_deref().unwrap_or("no stack"), 4000)
    );
    engine.lock().log_event(format!("the {} window hit an error: {}", window.label(), clip(&message, 200)));
}

/// Where the update check stands: the companion window asks while a check or a download runs.
#[tauri::command]
pub fn get_update_status(updates: State<'_, Arc<Updates>>) -> UpdateStatus {
    updates.status()
}

/// Asks GitHub Releases for a newer version.
#[tauri::command]
pub async fn check_for_updates(app: AppHandle, updates: State<'_, Arc<Updates>>) -> Result<UpdateStatus, String> {
    Ok(updates.check(&app).await)
}

/// Downloads and installs the update the last check found. Installing closes or restarts the app.
#[tauri::command]
pub async fn install_update(app: AppHandle, updates: State<'_, Arc<Updates>>) -> Result<(), String> {
    updates.install(&app).await
}

/// How this copy runs, for the companion window: a portable copy gets the release
/// page as a fallback when an update fails, and a note on where its settings are.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstallMode {
    portable: bool,
    /// The `data` folder beside the executable; `None` when installed, or when that folder could not
    /// be written and the installed copy's folders are used instead.
    data_dir: Option<String>,
}

#[tauri::command]
pub fn get_install_mode(mode: State<'_, Mode>) -> InstallMode {
    InstallMode { portable: mode.is_portable(), data_dir: mode.data_dir().map(|d| d.display().to_string()) }
}

/// Opens the companion window's context menu at the pointer.
#[tauri::command]
pub fn show_context_menu(window: tauri::WebviewWindow) -> Result<(), String> {
    crate::shell::popup_context_menu(&window).map_err(|e| e.to_string())
}

/// Opens the latest release on GitHub, where a portable copy finds its new zip if updating fails.
#[tauri::command]
pub fn open_releases_page() -> Result<(), String> {
    crate::portable::open_releases_page()
}

#[cfg(test)]
mod champion_list_tests {
    use super::*;

    #[test]
    fn each_name_once_with_its_lowest_id_sorted_by_name() {
        let names = [(222, "Jinx"), (60222, "Jinx"), (1, "Annie"), (-1, "None"), (266, "Aatrox"), (7, " ")]
            .into_iter()
            .map(|(id, n)| (id, n.to_owned()))
            .collect();
        let list = champion_list(&names);
        assert_eq!(
            list.iter().map(|c| (c.id, c.name.as_str())).collect::<Vec<_>>(),
            [(266, "Aatrox"), (1, "Annie"), (222, "Jinx")]
        );
    }
}
