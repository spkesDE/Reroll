//! Updates: asking GitHub Releases for a newer version, and installing it when asked.
//!
//! The update feed is `latest.json` on the newest GitHub release (`plugins.updater` in
//! `tauri.conf.json`). An update is only installed after its signature checks out against the public
//! key built into the app, and only one signed for the version the feed announces, so neither a
//! tampered installer nor an older genuine one can be slipped in.
//!
//! Nothing is installed without a click. The companion window asks for a check (or the app does at
//! start and every so often, if the setting is on), shows what came back, and offers a download only when there is
//! something newer. Installing runs the NSIS installer in passive mode, which closes the app, so it
//! is never started on its own: it would end whatever the user was doing, a game included.
//!
//! A portable copy follows the same feed under its own target, the signed portable zip, since the
//! installer would put a second copy beside it. It swaps its executable and restarts (`portable`).

use std::sync::Mutex;

use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_updater::{Error, Update, UpdaterExt};

/// Where the update check stands, for the companion window.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum UpdateStatus {
    /// Nothing asked yet.
    Idle,
    Checking,
    UpToDate {
        current: String,
    },
    Available {
        current: String,
        version: String,
        notes: Option<String>,
    },
    /// `total` is `None` when the server does not say how large the download is.
    Downloading {
        version: String,
        downloaded: u64,
        total: Option<u64>,
    },
    /// The installer is starting; the app is about to close.
    Installing {
        version: String,
    },
    Failed {
        message: String,
    },
}

/// The status, and the update found by the last check, kept so a download installs exactly what
/// the user was shown.
pub struct Updates {
    status: Mutex<UpdateStatus>,
    found: tokio::sync::Mutex<Option<Update>>,
    portable: bool,
}

impl Updates {
    pub fn new(portable: bool) -> Self {
        Self { status: Mutex::new(UpdateStatus::Idle), found: tokio::sync::Mutex::new(None), portable }
    }

    pub fn status(&self) -> UpdateStatus {
        self.status.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn set(&self, status: UpdateStatus) {
        *self.status.lock().unwrap_or_else(|e| e.into_inner()) = status;
    }

    /// Asks the feed for a newer version. A check while a download is running is refused, so it
    /// cannot replace the update being installed.
    pub async fn check(&self, app: &AppHandle) -> UpdateStatus {
        let mut found = self.found.lock().await;
        if matches!(self.status(), UpdateStatus::Downloading { .. } | UpdateStatus::Installing { .. }) {
            return self.status();
        }
        self.set(UpdateStatus::Checking);
        let current = app.package_info().version.to_string();
        let status = match self.ask(app).await {
            Ok(Some(update)) => {
                let status = UpdateStatus::Available {
                    current,
                    version: update.version.clone(),
                    notes: update.body.clone().filter(|b| !b.trim().is_empty()),
                };
                log::info!("update available: {}", update.version);
                *found = Some(update);
                status
            }
            Ok(None) => {
                *found = None;
                UpdateStatus::UpToDate { current }
            }
            Err(e) => {
                log::warn!("update check failed: {e}");
                *found = None;
                let message = match e {
                    Error::TargetNotFound(_) if self.portable => {
                        "The latest release has no portable update. Download it from the release page.".to_owned()
                    }
                    e => format!("Could not check for updates: {e}"),
                };
                UpdateStatus::Failed { message }
            }
        };
        self.set(status.clone());
        status
    }

    /// The check nobody asked for. Only a found update changes anything: "up to date" or a dropped
    /// connection must not replace what the companion window is showing. True for a version that was
    /// not known before.
    pub async fn check_quietly(&self, app: &AppHandle) -> bool {
        let mut found = self.found.lock().await;
        if matches!(self.status(), UpdateStatus::Downloading { .. } | UpdateStatus::Installing { .. }) {
            return false;
        }
        match self.ask(app).await {
            Ok(Some(update)) => {
                let new = found.as_ref().is_none_or(|known| known.version != update.version);
                if new {
                    log::info!("update available: {}", update.version);
                }
                self.set(UpdateStatus::Available {
                    current: app.package_info().version.to_string(),
                    version: update.version.clone(),
                    notes: update.body.clone().filter(|b| !b.trim().is_empty()),
                });
                *found = Some(update);
                new
            }
            Ok(None) => false,
            Err(e) => {
                log::info!("background update check failed: {e}");
                false
            }
        }
    }

    /// Asks the feed, under this copy's target.
    async fn ask(&self, app: &AppHandle) -> Result<Option<Update>, Error> {
        let updater = if self.portable {
            app.updater_builder().target(crate::portable::UPDATE_TARGET).build()?
        } else {
            app.updater()?
        };
        updater.check().await
    }

    /// Downloads the update the last check found, verifies it and installs it, which closes the app:
    /// the installer does, or a portable copy restarts as the new version.
    pub async fn install(&self, app: &AppHandle) -> Result<(), String> {
        let mut found = self.found.lock().await;
        let Some(update) = found.take() else {
            return Err("no update to install: check for updates first".into());
        };
        let version = update.version.clone();
        self.set(UpdateStatus::Downloading { version: version.clone(), downloaded: 0, total: None });
        log::info!("downloading update {version}");

        let mut downloaded = 0u64;
        // `download` returns only bytes whose signature was made for this version.
        let result = update
            .download(
                |chunk, total| {
                    downloaded += chunk as u64;
                    self.set(UpdateStatus::Downloading { version: version.clone(), downloaded, total });
                },
                || {
                    log::info!("update {version} downloaded");
                    self.set(UpdateStatus::Installing { version: version.clone() });
                },
            )
            .await;
        let result = match result {
            Ok(package) if self.portable => replace_portable(package).await,
            Ok(package) => update.install(package).map_err(|e| e.to_string()),
            Err(e) => Err(e.to_string()),
        };
        match result {
            Ok(()) => {
                if self.portable {
                    log::info!("portable copy updated to {version}; restarting");
                    app.request_restart();
                }
                Ok(())
            }
            Err(e) => {
                let message = format!("The update could not be installed: {e}");
                log::warn!("{message}");
                // Kept, so the button can try the same update again.
                *found = Some(update);
                self.set(UpdateStatus::Failed { message: message.clone() });
                Err(message)
            }
        }
    }
}

async fn replace_portable(package: Vec<u8>) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    tauri::async_runtime::spawn_blocking(move || crate::portable::replace_exe(&exe, &package))
        .await
        .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The shape `src/types.ts` reads.
    #[test]
    fn statuses_serialise_as_tagged_camel_case() {
        let json = |s: UpdateStatus| serde_json::to_value(s).unwrap();
        assert_eq!(json(UpdateStatus::Idle), serde_json::json!({ "state": "idle" }));
        assert_eq!(
            json(UpdateStatus::UpToDate { current: "1.0.0".into() }),
            serde_json::json!({ "state": "upToDate", "current": "1.0.0" })
        );
        assert_eq!(
            json(UpdateStatus::Available { current: "1.0.0".into(), version: "1.0.1".into(), notes: None }),
            serde_json::json!({ "state": "available", "current": "1.0.0", "version": "1.0.1", "notes": null })
        );
        assert_eq!(
            json(UpdateStatus::Downloading { version: "1.0.1".into(), downloaded: 10, total: Some(20) }),
            serde_json::json!({ "state": "downloading", "version": "1.0.1", "downloaded": 10, "total": 20 })
        );
    }
}
