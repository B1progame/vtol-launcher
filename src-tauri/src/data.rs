//! Profiles, backups (Load on Start snapshots) and the launcher's own log.

use crate::install::Install;
use crate::mods::{self, app_data_dir};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
fn millis() -> u128 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0)
}

// ---------- launcher log ----------
static LOG_FILE: OnceLock<PathBuf> = OnceLock::new();

pub fn log(level: &str, msg: &str) {
    let path = LOG_FILE.get_or_init(|| {
        let dir = app_data_dir().join("logs");
        let _ = fs::create_dir_all(&dir);
        dir.join(format!("app-{}.log", chrono::Local::now().format("%Y%m%d_%H%M%S")))
    });
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{}] [{}] {}", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), level, msg);
    }
}

// ---------- profiles ----------
#[derive(Serialize, Deserialize, Clone)]
pub struct Profile {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub created: u64,
    #[serde(default)]
    pub last_used: u64,
    #[serde(default)]
    pub workshop: Vec<String>,
    #[serde(default)]
    pub local: Vec<String>,
    /// Mods kept in the profile but switched off for it.
    #[serde(default)]
    pub inactive: Vec<String>,
}

fn profiles_path() -> PathBuf {
    app_data_dir().join("profiles.json")
}

fn load_profiles() -> Vec<Profile> {
    fs::read_to_string(profiles_path())
        .ok()
        .and_then(|t| serde_json::from_str(t.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

fn save_profiles(list: &[Profile]) -> Result<(), String> {
    let dir = app_data_dir();
    fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = serde_json::to_string_pretty(list).map_err(|e| e.to_string())?;
    let tmp = profiles_path().with_extension("tmp");
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, profiles_path()).map_err(|e| e.to_string())
}

pub fn list_profiles() -> Vec<Profile> {
    let mut p = load_profiles();
    p.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    p
}

pub fn create_profile(inst: &Install, name: &str, notes: &str, icon: &str, all: bool) -> Result<Profile, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the profile a name".into());
    }
    let mut list = load_profiles();
    if list.iter().any(|p| p.name.eq_ignore_ascii_case(name)) {
        return Err("A profile with that name already exists".into());
    }
    let mods = mods::list(inst);
    let pick = |source: &str| -> Vec<String> {
        mods.iter().filter(|m| m.source == source && (all || m.enabled)).map(|m| m.id.clone()).collect()
    };
    let p = Profile {
        id: format!("p{}", millis()),
        name: name.into(),
        notes: notes.trim().into(),
        icon: icon.into(),
        created: now(),
        last_used: 0,
        workshop: pick("workshop"),
        local: pick("local"),
        inactive: vec![],
    };
    list.push(p.clone());
    save_profiles(&list)?;
    log("INFO", &format!("Created profile \"{}\" ({} mods)", p.name, p.workshop.len() + p.local.len()));
    Ok(p)
}

pub fn create_profile_ids(name: &str, notes: &str, icon: &str, workshop: Vec<String>) -> Result<Profile, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the profile a name".into());
    }
    let mut list = load_profiles();
    let mut final_name = name.to_string();
    let mut n = 2;
    while list.iter().any(|p| p.name.eq_ignore_ascii_case(&final_name)) {
        final_name = format!("{name} ({n})");
        n += 1;
    }
    let p = Profile { id: format!("p{}", millis()), name: final_name, notes: notes.trim().into(), icon: icon.into(), created: now(), last_used: 0, workshop, local: vec![], inactive: vec![] };
    list.push(p.clone());
    save_profiles(&list)?;
    log("INFO", &format!("Created profile \"{}\" ({} mods)", p.name, p.workshop.len()));
    Ok(p)
}

pub fn delete_profiles(ids: &[String]) -> Result<usize, String> {
    let mut list = load_profiles();
    let before = list.len();
    list.retain(|p| !ids.contains(&p.id));
    save_profiles(&list)?;
    log("INFO", &format!("Deleted {} profile(s)", before - list.len()));
    Ok(before - list.len())
}

pub fn apply_profile(inst: &Install, id: &str) -> Result<String, String> {
    let mut list = load_profiles();
    let p = list.iter_mut().find(|p| p.id == id).ok_or("Profile not found")?;
    let on = |v: &Vec<String>| v.iter().filter(|i| !p.inactive.contains(i)).cloned().collect::<Vec<_>>();
    let (w, l) = (on(&p.workshop), on(&p.local));
    mods::apply_set(inst, &w, &l)?;
    p.last_used = now();
    let msg = format!("Profile \"{}\" applied: {} mods will load on start.", p.name, w.len() + l.len());
    save_profiles(&list)?;
    log("INFO", &msg);
    Ok(msg)
}

pub fn update_profile(id: &str, name: &str, notes: &str, icon: &str, workshop: Vec<String>, local: Vec<String>, inactive: Vec<String>) -> Result<Profile, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give the profile a name".into());
    }
    let mut list = load_profiles();
    if list.iter().any(|p| p.id != id && p.name.eq_ignore_ascii_case(name)) {
        return Err("Another profile already uses that name".into());
    }
    let p = list.iter_mut().find(|p| p.id == id).ok_or("Profile not found")?;
    p.name = name.into();
    p.notes = notes.trim().into();
    p.icon = icon.into();
    p.workshop = workshop;
    p.local = local;
    p.inactive = inactive;
    let out = p.clone();
    save_profiles(&list)?;
    log("INFO", &format!("Edited profile \"{}\" ({} mods)", out.name, out.workshop.len() + out.local.len()));
    Ok(out)
}

pub fn add_mod_to_profile(id: &str, mod_id: &str, source: &str) -> Result<(), String> {
    let mut list = load_profiles();
    let p = list.iter_mut().find(|p| p.id == id).ok_or("Profile not found")?;
    let set = if source == "workshop" { &mut p.workshop } else { &mut p.local };
    if !set.iter().any(|x| x == mod_id) {
        set.push(mod_id.into());
    }
    save_profiles(&list)
}

fn exports_dir() -> PathBuf {
    app_data_dir().join("exports")
}
pub fn exports_path() -> PathBuf {
    let d = exports_dir();
    let _ = fs::create_dir_all(&d);
    d
}

pub fn export_profiles(ids: &[String]) -> Result<String, String> {
    let list: Vec<Profile> = load_profiles().into_iter().filter(|p| ids.is_empty() || ids.contains(&p.id)).collect();
    if list.is_empty() {
        return Err("There are no profiles to export".into());
    }
    let path = exports_path().join(format!("profiles-{}.json", chrono::Local::now().format("%Y%m%d_%H%M%S")));
    let text = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
    fs::write(&path, text).map_err(|e| e.to_string())?;
    log("INFO", &format!("Exported {} profile(s) to {}", list.len(), path.display()));
    Ok(path.display().to_string())
}

pub fn import_profiles(path: &str) -> Result<usize, String> {
    let text = fs::read_to_string(path.trim().trim_matches('"')).map_err(|e| format!("Could not read that file: {e}"))?;
    let incoming: Vec<Profile> = serde_json::from_str(text.trim_start_matches('\u{feff}')).map_err(|_| "That file is not a profile export".to_string())?;
    let mut list = load_profiles();
    let mut added = 0;
    for mut p in incoming {
        if p.name.trim().is_empty() {
            continue;
        }
        let mut name = p.name.clone();
        let mut n = 2;
        while list.iter().any(|x| x.name.eq_ignore_ascii_case(&name)) {
            name = format!("{} ({n})", p.name);
            n += 1;
        }
        p.name = name;
        p.id = format!("p{}{}", millis(), added);
        list.push(p);
        added += 1;
    }
    save_profiles(&list)?;
    log("INFO", &format!("Imported {added} profile(s)"));
    Ok(added)
}

// ---------- backups ----------
#[derive(Serialize)]
pub struct Backup {
    pub name: String,
    /// "manual" | "auto"
    pub kind: String,
    pub created: u64,
    pub enabled: usize,
    pub size: u64,
}

fn backups_dir() -> PathBuf {
    app_data_dir().join("backups")
}

fn safe_name(name: &str) -> Result<PathBuf, String> {
    if name.contains(['/', '\\']) || name.contains("..") || !name.ends_with(".json") {
        return Err("Invalid backup name".into());
    }
    Ok(backups_dir().join(name))
}

pub fn list_backups() -> Vec<Backup> {
    let mut out = Vec::new();
    for e in fs::read_dir(backups_dir()).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !name.ends_with(".json") {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        let created = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
        let enabled = fs::read_to_string(e.path())
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(t.trim_start_matches('\u{feff}')).ok())
            .map(|v| {
                ["WorkshopItems", "LocalItems"]
                    .iter()
                    .filter_map(|k| v.get(*k).and_then(Value::as_object))
                    .map(|m| m.values().filter(|x| x.as_bool() == Some(true)).count())
                    .sum()
            })
            .unwrap_or(0);
        let kind = if name.starts_with("snapshot-") { "manual" } else { "auto" };
        out.push(Backup { name, kind: kind.into(), created, enabled, size: meta.len() });
    }
    out.sort_by(|a, b| b.created.cmp(&a.created));
    out
}

pub fn create_backup(inst: &Install) -> Result<String, String> {
    let src = inst.load_on_start_path().ok_or("No Load on Start file was found")?;
    fs::create_dir_all(backups_dir()).map_err(|e| e.to_string())?;
    let name = format!("snapshot-{}.json", chrono::Local::now().format("%Y%m%d_%H%M%S"));
    fs::copy(&src, backups_dir().join(&name)).map_err(|e| e.to_string())?;
    log("INFO", &format!("Created backup {name}"));
    Ok(name)
}

pub fn restore_backup(inst: &Install, name: &str) -> Result<String, String> {
    let from = safe_name(name)?;
    let text = fs::read_to_string(&from).map_err(|e| e.to_string())?;
    serde_json::from_str::<Value>(text.trim_start_matches('\u{feff}')).map_err(|_| "That backup is damaged; nothing was changed".to_string())?;
    let dest = inst.load_on_start_path().ok_or("No Load on Start file was found")?;
    if dest.is_file() {
        let keep = backups_dir().join(format!("Load on Start.{}.json", millis()));
        fs::copy(&dest, keep).map_err(|e| format!("Could not back up the current file first: {e}"))?;
    }
    let tmp = dest.with_extension("tmp");
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &dest).map_err(|e| e.to_string())?;
    log("INFO", &format!("Restored backup {name}"));
    Ok(format!("Restored {name}. Your previous settings were saved as a backup first."))
}

pub fn delete_backup(name: &str) -> Result<(), String> {
    fs::remove_file(safe_name(name)?).map_err(|e| e.to_string())?;
    log("INFO", &format!("Deleted backup {name}"));
    Ok(())
}
