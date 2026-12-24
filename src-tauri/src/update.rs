//! Updating from the project's GitHub releases.
//!
//! The release file is the program itself, so an update downloads it, checks it against the SHA-256
//! that GitHub publishes for it, and swaps it in. The running program keeps working; the new
//! version starts the next time.

use crate::{data, install, replace, setup};
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::AppHandle;

const LATEST: &str = "https://api.github.com/repos/B1progame/vtol-launcher/releases/latest";
const DOWNLOADS: &str = "https://github.com/B1progame/vtol-launcher/releases/download/";
const ASSET: &str = "VTOL-Launcher-Setup.exe";
const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Debug)]
pub struct Update {
    pub version: String,
    #[serde(skip)]
    url: String,
    #[serde(skip)]
    sha256: String,
}

fn numbers(version: &str) -> Option<Vec<u32>> {
    version.trim().trim_start_matches('v').split('.').map(|part| part.parse().ok()).collect()
}

/// The release in GitHub's answer, if it is newer than `current` and can be verified.
fn newer(release: &Value, current: &str) -> Option<Update> {
    let version = release["tag_name"].as_str()?.trim_start_matches('v').to_string();
    if numbers(&version)? <= numbers(current)? {
        return None;
    }
    let asset = release["assets"].as_array()?.iter().find(|a| a["name"] == ASSET)?;
    let url = asset["browser_download_url"].as_str()?.to_string();
    let sha256 = asset["digest"].as_str()?.strip_prefix("sha256:")?.to_lowercase();
    (url.starts_with(DOWNLOADS) && sha256.len() == 64).then_some(Update { version, url, sha256 })
}

fn curl(args: &[&str]) -> Result<Vec<u8>, String> {
    let out = Command::new("curl.exe")
        .args(["--silent", "--show-error", "--fail", "--location", "--proto", "=https", "--user-agent", "vtol-launcher"])
        .args(args)
        .creation_flags(NO_WINDOW)
        .output()
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(format!("Could not reach GitHub. {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

fn latest() -> Result<Option<Update>, String> {
    let body = curl(&["--max-time", "20", LATEST])?;
    let release: Value = serde_json::from_slice(&body).map_err(|e| format!("GitHub sent an unreadable answer: {e}"))?;
    Ok(newer(&release, env!("CARGO_PKG_VERSION")))
}

fn sha256(file: &Path) -> Result<String, String> {
    let out = Command::new("certutil.exe")
        .arg("-hashfile")
        .arg(file)
        .arg("SHA256")
        .creation_flags(NO_WINDOW)
        .output()
        .map_err(|e| e.to_string())?;
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(|l| l.replace(' ', "").to_lowercase())
        .find(|l| l.len() == 64 && l.chars().all(|c| c.is_ascii_hexdigit()))
        .ok_or_else(|| "The download could not be checked.".into())
}

/// Downloads the release file and keeps it only when its checksum matches.
fn download(update: &Update) -> Result<PathBuf, String> {
    // Not named "setup": this copy must never open the setup window.
    let file = std::env::temp_dir().join(format!("vtol-launcher-update-{}.exe", update.version));
    let path = file.to_string_lossy().into_owned();
    curl(&["--max-time", "300", "--output", &path, &update.url])?;
    if sha256(&file)? != update.sha256 {
        let _ = fs::remove_file(&file);
        return Err("The download does not match the published checksum, so it was not installed.".into());
    }
    Ok(file)
}

/// Swaps the new program in everywhere this launcher lives: where it runs from, the installed copy
/// and, if Steam's Mod Manager is replaced, there too.
fn apply(new: &Path) -> Result<(), String> {
    let running = std::env::current_exe().map_err(|e| e.to_string())?;
    replace::put(new, &running).map_err(|e| format!("Could not replace the program: {e}"))?;
    if let Some(installed) = setup::installed_exe().filter(|p| p.is_file() && *p != running) {
        if let Err(e) = replace::put(new, &installed) {
            data::log("WARN", &format!("The installed copy was not updated: {e}"));
        }
    }
    if let Some(manager) = install::discover().loader.map(|l| l.join("Manager")) {
        if replace::status(&manager) == replace::Status::Replaced {
            if let Err(e) = replace::replace(&manager, new) {
                data::log("WARN", &e);
            }
        }
    }
    Ok(())
}

/// The newer version, or nothing when this one is current.
#[tauri::command]
pub async fn check_update() -> Result<Option<Update>, String> {
    tauri::async_runtime::spawn_blocking(latest).await.map_err(|e| e.to_string())?
}

/// Downloads and installs the newest version and returns its number.
#[tauri::command]
pub async fn install_update() -> Result<String, String> {
    let result = tauri::async_runtime::spawn_blocking(|| {
        let update = latest()?.ok_or("This is already the newest version.")?;
        let file = download(&update)?;
        let applied = apply(&file);
        let _ = fs::remove_file(&file);
        applied?;
        setup::record_version(&update.version);
        Ok::<_, String>(update.version)
    })
    .await
    .map_err(|e| e.to_string())?;
    match &result {
        Ok(v) => data::log("INFO", &format!("Updated to {v}")),
        Err(e) => data::log("WARN", &format!("Update failed: {e}")),
    }
    result
}

#[tauri::command]
pub fn restart(app: AppHandle) {
    app.restart();
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn release(tag: &str, url: &str, digest: &str) -> Value {
        json!({"tag_name": tag, "assets": [{"name": ASSET, "browser_download_url": url, "digest": digest}]})
    }

    #[test]
    fn only_a_newer_verifiable_release_counts() {
        let url = format!("{DOWNLOADS}v0.10.0/{ASSET}");
        let good = format!("sha256:{}", "a".repeat(64));
        assert_eq!(newer(&release("v0.10.0", &url, &good), "0.9.1").unwrap().version, "0.10.0");
        assert!(newer(&release("v0.10.0", &url, &good), "0.10.0").is_none());
        assert!(newer(&release("v0.10.0", &url, &good), "1.0.0").is_none());
        assert!(newer(&release("v0.10.0", "https://example.com/x.exe", &good), "0.1.0").is_none());
        assert!(newer(&release("v0.10.0", &url, ""), "0.1.0").is_none());
        assert!(newer(&json!({"message": "Not Found"}), "0.1.0").is_none());
    }

    /// Needs the network: `cargo test live -- --ignored`.
    #[test]
    #[ignore]
    fn live_latest_release_downloads_and_matches_its_checksum() {
        let body = curl(&["--max-time", "20", LATEST]).unwrap();
        let update = newer(&serde_json::from_slice(&body).unwrap(), "0.0.0").expect("a release with a checksum");
        let file = download(&update).unwrap();
        assert!(fs::metadata(&file).unwrap().len() > 1_000_000);
        fs::remove_file(file).unwrap();
    }
}
