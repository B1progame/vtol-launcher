//! Steam Workshop details (title, preview, full description, size, update time), fetched through
//! Steam's public web API the same way the old Mod Manager did, and cached on disk.

use crate::mods::app_data_dir;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::process::Command;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

const API: &str = "https://api.steampowered.com/ISteamRemoteStorage/GetPublishedFileDetails/v1/";
const CACHE_SECS: u64 = 6 * 3600;

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct Detail {
    pub id: String,
    pub title: String,
    pub preview_url: String,
    pub description: String,
    pub creator: String,
    pub subscriptions: u64,
    pub updated: u64,
    pub file_size: u64,
    /// Steam reports the item as removed.
    pub missing: bool,
    #[serde(default)]
    pub fetched: u64,
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn cache_path() -> std::path::PathBuf {
    app_data_dir().join("workshop-cache.json")
}

fn quiet(cmd: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    cmd
}

fn num(v: &Value, key: &str) -> u64 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_u64().unwrap_or(0),
        Some(Value::String(s)) => s.parse().unwrap_or(0),
        _ => 0,
    }
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn fetch_batch(ids: &[String]) -> Vec<Detail> {
    let mut cmd = Command::new("curl.exe");
    cmd.args(["-s", "--max-time", "20", "-X", "POST", API, "-d", &format!("itemcount={}", ids.len())]);
    for (i, id) in ids.iter().enumerate() {
        cmd.args(["-d", &format!("publishedfileids[{i}]={id}")]);
    }
    let Ok(out) = quiet(&mut cmd).output() else { return vec![] };
    let Ok(json) = serde_json::from_slice::<Value>(&out.stdout) else { return vec![] };
    let Some(list) = json.pointer("/response/publishedfiledetails").and_then(Value::as_array) else { return vec![] };
    list.iter()
        .map(|d| {
            let id = text(d, "publishedfileid");
            Detail {
                title: text(d, "title"),
                preview_url: text(d, "preview_url"),
                description: text(d, "description"),
                creator: text(d, "creator"),
                subscriptions: num(d, "lifetime_subscriptions").max(num(d, "subscriptions")),
                updated: num(d, "time_updated"),
                file_size: num(d, "file_size"),
                missing: d.get("result").and_then(Value::as_i64) == Some(9),
                fetched: now(),
                id,
            }
        })
        .filter(|d| !d.id.is_empty())
        .collect()
}

static CACHE_LOCK: Mutex<()> = Mutex::new(());

/// Details for the given Workshop ids. Cached entries are returned immediately; the rest are fetched.
pub fn details(ids: &[String]) -> HashMap<String, Detail> {
    let _guard = CACHE_LOCK.lock().ok();
    let mut cache: HashMap<String, Detail> = fs::read_to_string(cache_path())
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();

    let stale: Vec<String> = ids
        .iter()
        .filter(|id| id.chars().all(|c| c.is_ascii_digit()) && !id.is_empty())
        .filter(|id| cache.get(*id).map_or(true, |d| now().saturating_sub(d.fetched) > CACHE_SECS))
        .cloned()
        .collect();

    let mut changed = false;
    for batch in stale.chunks(40) {
        for d in fetch_batch(batch) {
            cache.insert(d.id.clone(), d);
            changed = true;
        }
    }
    if changed {
        let _ = fs::create_dir_all(app_data_dir());
        if let Ok(t) = serde_json::to_string(&cache) {
            let _ = fs::write(cache_path(), t);
        }
    }
    ids.iter().filter_map(|id| cache.get(id).map(|d| (id.clone(), d.clone()))).collect()
}

static USERS: Mutex<Option<HashMap<String, String>>> = Mutex::new(None);

/// Public Steam profile name for a SteamID64, or an empty string when it cannot be read.
pub fn user_name(steam_id: &str) -> String {
    if steam_id.is_empty() || !steam_id.chars().all(|c| c.is_ascii_digit()) {
        return String::new();
    }
    if let Some(n) = USERS.lock().ok().and_then(|g| g.as_ref().and_then(|m| m.get(steam_id).cloned())) {
        return n;
    }
    let url = format!("https://steamcommunity.com/profiles/{steam_id}/?xml=1");
    let mut cmd = Command::new("curl.exe");
    cmd.args(["-s", "--max-time", "8", &url]);
    let body = quiet(&mut cmd).output().map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
    let name = body
        .split("<steamID>")
        .nth(1)
        .and_then(|r| r.split("</steamID>").next())
        .map(|s| s.trim().trim_start_matches("<![CDATA[").trim_end_matches("]]>").to_string())
        .unwrap_or_default();
    if !name.is_empty() {
        if let Ok(mut g) = USERS.lock() {
            g.get_or_insert_with(HashMap::new).insert(steam_id.to_string(), name.clone());
        }
    }
    name
}
