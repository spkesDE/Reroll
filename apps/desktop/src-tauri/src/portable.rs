//! The portable copy: the same executable as the installed one, run from a folder the user unzipped.
//!
//! A file named [`MARKER`] next to the executable turns it on; the release zip ships one, the
//! installer does not. A portable copy keeps its settings, its cache and its logs in a `data` folder
//! beside the executable, so the folder can be moved or carried and only WebView2's browser data
//! is left in `%LOCALAPPDATA%`. If that folder cannot be written (a zip opened in place, or a folder
//! under Program Files), the copy falls back to the installed copy's folder rather than lose every
//! setting change.
//!
//! The NSIS updater cannot update a portable copy: it would install a second copy beside it. A
//! portable copy downloads the release's portable zip instead (`updates`, which verifies it) and
//! [`replace_exe`] swaps the executable. Windows does not let a running executable be overwritten,
//! but it can be renamed, so the old one steps aside and is deleted at the next start.

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The marker file's name, next to the executable.
pub const MARKER: &str = "portable";
/// Where a portable copy sends the user for a newer version.
pub const RELEASES_URL: &str = "https://github.com/spkesDE/Reroll/releases/latest";

/// The portable zip's entry in the update feed (`latest.json`), written by the release workflow.
pub const UPDATE_TARGET: &str = "windows-x86_64-portable";
/// The executable inside the zip, whatever the user has renamed theirs to.
const ZIP_EXE: &str = "reroll.exe";

/// How this copy was started, decided once at launch.
#[derive(Debug, Clone, PartialEq)]
pub enum Mode {
    Installed,
    /// Portable, with everything under `data`.
    Portable {
        data: PathBuf,
    },
    /// Portable, but `data` could not be written, so the installed copy's folders are used.
    PortableReadOnly,
}

impl Mode {
    pub fn detect() -> Self {
        match std::env::current_exe() {
            Ok(exe) => match exe.parent() {
                Some(dir) => Self::in_dir(dir),
                None => Self::Installed,
            },
            Err(_) => Self::Installed,
        }
    }

    fn in_dir(dir: &Path) -> Self {
        if !dir.join(MARKER).is_file() {
            return Self::Installed;
        }
        let data = dir.join("data");
        if writable(&data) {
            Self::Portable { data }
        } else {
            Self::PortableReadOnly
        }
    }

    pub fn is_portable(&self) -> bool {
        !matches!(self, Self::Installed)
    }

    /// The folder for `config.json` and `tuning.json`, the cache and the logs, when it is not the
    /// installed copy's.
    pub fn data_dir(&self) -> Option<&Path> {
        match self {
            Self::Portable { data } => Some(data),
            _ => None,
        }
    }
}

/// Creates the folder if needed and proves a file can be written in it.
fn writable(dir: &Path) -> bool {
    let probe = dir.join(".write-test");
    let ok = std::fs::create_dir_all(dir).is_ok() && std::fs::write(&probe, b"").is_ok();
    let _ = std::fs::remove_file(probe);
    ok
}

/// Opens the release page in the default browser. The address is fixed here, never taken from the
/// webview.
pub fn open_releases_page() -> Result<(), String> {
    // explorer.exe hands a URL to the default browser. Its exit code is 1 even when it works, so
    // only a failure to start it counts.
    std::process::Command::new("explorer").arg(RELEASES_URL).spawn().map(|_| ()).map_err(|e| e.to_string())
}

/// `reroll.exe` with `suffix` added: `reroll.exe.old`.
fn beside(exe: &Path, suffix: &str) -> PathBuf {
    let mut name = exe.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Puts the executable from a downloaded portable zip in place of `exe`, which may be running. The
/// zip's signature must have been verified already. Nothing else in the folder is touched, and if
/// the swap fails the old executable is put back.
pub fn replace_exe(exe: &Path, zip: &[u8]) -> Result<(), String> {
    let mut archive = zip::ZipArchive::new(Cursor::new(zip)).map_err(|e| format!("unreadable zip: {e}"))?;
    let entry = archive
        .file_names()
        .find(|name| name.rsplit(['/', '\\']).next() == Some(ZIP_EXE))
        .map(str::to_owned)
        .ok_or_else(|| format!("no {ZIP_EXE} in the zip"))?;
    let mut bytes = Vec::new();
    // Read to the end, which also checks the entry's checksum.
    archive
        .by_name(&entry)
        .map_err(|e| e.to_string())?
        .read_to_end(&mut bytes)
        .map_err(|e| format!("damaged zip: {e}"))?;
    if !bytes.starts_with(b"MZ") {
        return Err(format!("{ZIP_EXE} in the zip is not a program"));
    }

    let (new, old) = (beside(exe, ".new"), beside(exe, ".old"));
    let written = std::fs::write(&new, &bytes).and_then(|()| {
        if old.exists() {
            std::fs::remove_file(&old)?;
        }
        std::fs::rename(exe, &old)
    });
    if let Err(e) = written {
        let _ = std::fs::remove_file(&new);
        return Err(format!("cannot write to {}: {e}", exe.parent().unwrap_or(exe).display()));
    }
    if let Err(e) = std::fs::rename(&new, exe) {
        let restored = std::fs::rename(&old, exe);
        let _ = std::fs::remove_file(&new);
        return Err(match restored {
            Ok(()) => format!("cannot replace the program: {e}"),
            Err(back) => format!("cannot replace the program: {e}. Rename {} back by hand: {back}", old.display()),
        });
    }
    Ok(())
}

/// Deletes the executable the last update left behind. In the background, with a few tries: the old
/// process may still be on its way out.
pub fn remove_old_exe() {
    let Ok(exe) = std::env::current_exe() else { return };
    let old = beside(&exe, ".old");
    if !old.exists() {
        return;
    }
    std::thread::spawn(move || {
        for _ in 0..20 {
            if std::fs::remove_file(&old).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(500));
        }
        log::warn!("could not delete {}", old.display());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zip_with(name: &str, content: &[u8]) -> Vec<u8> {
        use std::io::Write;
        let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
        let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        zip.start_file("Reroll/LICENSE.txt", options).unwrap();
        zip.write_all(b"license").unwrap();
        zip.start_file(name, options).unwrap();
        zip.write_all(content).unwrap();
        zip.finish().unwrap().into_inner()
    }

    #[test]
    fn an_update_swaps_only_the_exe() {
        let dir = scratch("update");
        // Renamed by the user, and with a leftover from the update before.
        let exe = dir.join("My Reroll.exe");
        std::fs::write(&exe, b"MZ old").unwrap();
        std::fs::write(dir.join("My Reroll.exe.old"), b"MZ older").unwrap();
        std::fs::create_dir(dir.join("data")).unwrap();
        std::fs::write(dir.join("data/config.json"), b"{}").unwrap();

        // Both separators: Windows PowerShell's Compress-Archive writes backslashes.
        for (name, content) in [("Reroll/reroll.exe", b"MZ new 1"), ("Reroll\\reroll.exe", b"MZ new 2")] {
            replace_exe(&exe, &zip_with(name, content)).unwrap();
            assert_eq!(std::fs::read(&exe).unwrap(), content);
        }
        assert_eq!(std::fs::read(dir.join("My Reroll.exe.old")).unwrap(), b"MZ new 1");
        assert!(!dir.join("My Reroll.exe.new").exists());
        assert_eq!(std::fs::read(dir.join("data/config.json")).unwrap(), b"{}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_bad_package_leaves_the_exe_alone() {
        let dir = scratch("bad-update");
        let exe = dir.join("reroll.exe");
        std::fs::write(&exe, b"MZ old").unwrap();
        for zip in [b"not a zip".to_vec(), zip_with("Reroll/other.exe", b"MZ"), zip_with("Reroll/reroll.exe", b"text")]
        {
            assert!(replace_exe(&exe, &zip).is_err());
        }
        assert_eq!(std::fs::read(&exe).unwrap(), b"MZ old");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1, "nothing is left behind");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("mayhem-portable-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn no_marker_means_installed() {
        let dir = scratch("installed");
        assert_eq!(Mode::in_dir(&dir), Mode::Installed);
        assert!(!dir.join("data").exists(), "an installed copy creates nothing beside itself");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn marker_puts_data_beside_the_exe() {
        let dir = scratch("portable");
        std::fs::write(dir.join(MARKER), b"").unwrap();
        let mode = Mode::in_dir(&dir);
        assert_eq!(mode, Mode::Portable { data: dir.join("data") });
        assert!(dir.join("data").is_dir());
        assert!(!dir.join("data/.write-test").exists(), "the probe is cleaned up");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn unwritable_data_falls_back() {
        let dir = scratch("readonly");
        std::fs::write(dir.join(MARKER), b"").unwrap();
        // A file where the folder should be: it can be neither created nor written into.
        std::fs::write(dir.join("data"), b"").unwrap();
        assert_eq!(Mode::in_dir(&dir), Mode::PortableReadOnly);
        let _ = std::fs::remove_dir_all(dir);
    }
}
