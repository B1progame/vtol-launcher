//! Mod listing, Load on Start toggling and log reading.

use crate::install::Install;
use serde::Serialize;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Serialize)]
pub struct ModEntry {
    pub id: String,
    pub name: String,
    /// "workshop" | "local"
    pub source: String,
    pub enabled: bool,
    pub allowed: bool,
    pub dll: String,
    pub description: String,
    pub has_title: bool,
    pub version: String,
    pub author: String,
    pub updated: u64,
    pub deps: Vec<String>,
}

fn read_json(p: &Path) -> Option<Value> {
    let text = fs::read_to_string(p).ok()?;
    serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()
}

fn str_of<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter().find_map(|k| v.get(*k).and_then(Value::as_str))
}

fn entry_from(dir: &Path, id: String, source: &str, los: &Value) -> Option<ModEntry> {
    // Mods ship two item.json layouts: {"Title", "MetaData": {...}} and {"name", "version", "dll_file"}.
    let mut item = read_json(&dir.join("item.json")).unwrap_or(Value::Null);
    if item.is_null() {
        // Asset bundles (vehicles, skins) ship "<bundle>_metadata.json" instead of item.json.
        let found = fs::read_dir(dir).ok().into_iter().flatten().flatten().map(|e| e.path()).find(|p| {
            p.extension().map_or(false, |x| x.eq_ignore_ascii_case("json"))
        });
        if let Some(v) = found.and_then(|p| read_json(&p)) {
            let bn = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").trim().to_string();
            let ver = v.get("bundleVersionNumber").map(|n| format!("{}.{}.{}", n["major"], n["minor"], n["patch"])).unwrap_or_default();
            item = serde_json::json!({
                "name": bn("bundleName"), "author": bn("author"), "description": bn("description"),
                "version": if ver == "0.0.0" { String::new() } else { ver },
                "dependencies": v.get("dependencies").cloned().unwrap_or(Value::Null)
            });
        }
    }
    let section = if source == "workshop" { "WorkshopItems" } else { "LocalItems" };
    let enabled = los.get(section).and_then(|m| m.get(&id)).and_then(Value::as_bool).unwrap_or(false);
    let meta = item.get("MetaData").or_else(|| item.get("metaData"));
    let name = str_of(&item, &["Title", "title", "name", "Name", "displayName"]).unwrap_or("").trim();
    let dll = meta
        .and_then(|m| m.get("DllName")).and_then(Value::as_str)
        .or_else(|| str_of(&item, &["dll_file", "DllName", "dll"]))
        .unwrap_or("");
    let deps = item
        .get("DependenciesIds").or_else(|| item.get("dependencies")).or_else(|| item.get("Dependencies"))
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from).or_else(|| v.as_u64().map(|n| n.to_string()))).collect())
        .unwrap_or_default();
    Some(ModEntry {
        name: if name.is_empty() { id.clone() } else { name.to_string() },
        has_title: !name.is_empty(),
        allowed: meta.and_then(|m| m.get("AllowLoadOnStart")).and_then(Value::as_bool).unwrap_or(true),
        dll: dll.to_string(),
        version: str_of(&item, &["version", "Version"]).unwrap_or("").to_string(),
        author: str_of(&item, &["author", "Author", "creator"]).unwrap_or("").to_string(),
        description: str_of(&item, &["Description", "description"]).unwrap_or("").to_string(),
        updated: fs::metadata(dir.join("item.json")).or_else(|_| fs::metadata(dir)).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0),
        deps,
        id,
        source: source.into(),
        enabled,
    })
}

pub fn list(inst: &Install) -> Vec<ModEntry> {
    let los = inst.load_on_start_path().and_then(|p| read_json(&p)).unwrap_or(json!({}));
    let mut out = Vec::new();

    if let Some(ws) = inst.workshop_dir() {
        for e in fs::read_dir(ws).into_iter().flatten().flatten() {
            if e.path().is_dir() {
                let id = e.file_name().to_string_lossy().into_owned();
                out.extend(entry_from(&e.path(), id, "workshop", &los));
            }
        }
    }
    if let Some(game) = &inst.game {
        for e in fs::read_dir(game.join("@Mod Loader").join("Mods")).into_iter().flatten().flatten() {
            if e.path().is_dir() {
                let id = e.file_name().to_string_lossy().into_owned();
                out.extend(entry_from(&e.path(), id, "local", &los));
            }
        }
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

/// Mods that are switched on in Load on Start but no longer exist on disk.
pub fn missing(inst: &Install) -> Vec<String> {
    let los = inst.load_on_start_path().and_then(|p| read_json(&p)).unwrap_or(json!({}));
    let have: Vec<(String, String)> = list(inst).into_iter().map(|m| (m.source, m.id)).collect();
    let mut out = Vec::new();
    for (section, source) in [("WorkshopItems", "workshop"), ("LocalItems", "local")] {
        for (id, v) in los.get(section).and_then(Value::as_object).into_iter().flatten() {
            if v.as_bool() == Some(true) && !have.iter().any(|(s, i)| s == source && i == id) {
                out.push(id.clone());
            }
        }
    }
    out
}

pub fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("VTOL Launcher")
}

/// Edits the Load on Start file safely: the previous file is backed up first and the new one is
/// swapped in atomically, so a crash can never leave a half-written file.
pub fn update_los(inst: &Install, f: impl FnOnce(&mut Value)) -> Result<(), String> {
    let path = inst.load_on_start_path().ok_or("No Load on Start file was found")?;
    let mut doc = read_json(&path).ok_or("The Load on Start file could not be parsed; nothing was changed")?;
    f(&mut doc);

    let backups = app_data_dir().join("backups");
    fs::create_dir_all(&backups).map_err(|e| e.to_string())?;
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    fs::copy(&path, backups.join(format!("Load on Start.{stamp}.json"))).map_err(|e| format!("Backup failed, nothing was changed: {e}"))?;

    let text = serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("tmp");
    fs::write(&tmp, text).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| e.to_string())?;
    Ok(())
}

pub fn set_load_on_start(inst: &Install, id: &str, source: &str, enabled: bool) -> Result<(), String> {
    let section = match source {
        "workshop" => "WorkshopItems",
        "local" => "LocalItems",
        _ => return Err("Unknown mod source".into()),
    };
    update_los(inst, |doc| {
        if !doc.get(section).map_or(false, Value::is_object) {
            doc[section] = json!({});
        }
        doc[section][id] = Value::Bool(enabled);
    })
}

/// Makes exactly the given mods load on start; every other known mod is switched off.
pub fn apply_set(inst: &Install, workshop: &[String], local: &[String]) -> Result<(), String> {
    update_los(inst, |doc| {
        for (section, keep) in [("WorkshopItems", workshop), ("LocalItems", local)] {
            if !doc.get(section).map_or(false, Value::is_object) {
                doc[section] = json!({});
            }
            if let Some(map) = doc[section].as_object_mut() {
                for v in map.values_mut() {
                    *v = Value::Bool(false);
                }
                for id in keep {
                    map.insert(id.clone(), Value::Bool(true));
                }
            }
        }
    })
}

pub fn mod_dir(inst: &Install, id: &str, source: &str) -> Result<PathBuf, String> {
    if id.is_empty() || id.contains('/') || id.contains('\\')|| id.contains("..") {
        return Err("Invalid mod id".into());
    }
    let dir = match source {
        "workshop" => inst.workshop_dir().ok_or("Workshop folder not found")?.join(id),
        "local" => inst.game.as_ref().ok_or("Game folder not found")?.join("@Mod Loader").join("Mods").join(id),
        _ => return Err("Unknown mod source".into()),
    };
    if dir.is_dir() { Ok(dir) } else { Err("Mod folder not found".into()) }
}

fn b64(data: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len() * 4 / 3 + 4);
    for c in data.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        out.push(T[(n >> 18) as usize & 63] as char);
        out.push(T[(n >> 12) as usize & 63] as char);
        out.push(if c.len() > 1 { T[(n >> 6) as usize & 63] as char } else { '=' });
        out.push(if c.len() > 2 { T[n as usize & 63] as char } else { '=' });
    }
    out
}

/// A preview image from the mod folder as a data URL, if the mod ships one.
pub fn preview(inst: &Install, id: &str, source: &str) -> Option<String> {
    let dir = mod_dir(inst, id, source).ok()?;
    let mut found: Option<PathBuf> = None;
    for name in ["preview", "Preview", "icon", "Icon", "thumbnail", "image", "logo"] {
        for ext in ["png", "jpg", "jpeg", "webp"] {
            let p = dir.join(format!("{name}.{ext}"));
            if p.is_file() { found = Some(p); break; }
        }
        if found.is_some() { break; }
    }
    let p = found.or_else(|| {
        fs::read_dir(&dir).ok()?.flatten().map(|e| e.path()).find(|p| {
            p.is_file() && p.extension().and_then(|x| x.to_str()).map_or(false, |x| matches!(x.to_lowercase().as_str(), "png" | "jpg" | "jpeg" | "webp"))
        })
    })?;
    if fs::metadata(&p).ok()?.len() > 16_000_000 { return None; }
    let bytes = fs::read(&p).ok()?;
    let mime = match p.extension()?.to_str()?.to_lowercase().as_str() { "png" => "image/png", "webp" => "image/webp", _ => "image/jpeg" };
    Some(format!("data:{mime};base64,{}", b64(&bytes)))
}

pub fn dir_size(dir: &Path) -> u64 {
    let mut total = 0u64;
    let mut stack = vec![dir.to_path_buf()];
    let mut seen = 0usize;
    while let Some(d) = stack.pop() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            seen += 1;
            if seen > 20000 { return total; }
            if let Ok(m) = e.metadata() {
                if m.is_dir() { stack.push(e.path()); } else { total += m.len(); }
            }
        }
    }
    total
}

fn newest(dir: &Path, prefix: &str) -> Option<PathBuf> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(prefix))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

/// Last `lines` lines of the newest mod loader game log, or of Unity's Player.log.
pub fn read_log(inst: &Install, kind: &str, lines: usize) -> Result<String, String> {
    let path = match kind {
        "app" => newest(&app_data_dir().join("logs"), "app-").ok_or("No launcher log exists yet")?,
        "player" => {
            let home = std::env::var_os("USERPROFILE").ok_or("USERPROFILE is not set")?;
            PathBuf::from(home).join("AppData").join("LocalLow").join("Boundless Dynamics, LLC").join("VTOLVR").join("Player.log")
        }
        _ => {
            let loader = inst.loader.as_ref().ok_or("The Mod Loader tool was not found")?;
            newest(&loader.join("Logs"), "GameLog_").ok_or("No game log exists yet. Launch the game with mods once.")?
        }
    };
    let bytes = fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let text = String::from_utf8_lossy(&bytes);
    let all: Vec<&str> = text.lines().collect();
    let start = all.len().saturating_sub(lines);
    let modified = fs::metadata(&path).and_then(|m| m.modified()).ok();
    let age = modified.and_then(|m| SystemTime::now().duration_since(m).ok()).map(|d| d.as_secs()).unwrap_or(0);
    Ok(format!("{}\n(last written {} min ago)\n\n{}", path.display(), age / 60, all[start..].join("\n")))
}
