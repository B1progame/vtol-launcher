//! Public VTOL VR lobbies: Steam's matchmaking, with Workshop titles and previews added.

use crate::install::Install;
use crate::steam::{self, RawLobby};
use crate::workshop;
use serde::Serialize;
use sysinfo::System;

fn as_str<S: serde::Serializer>(v: &u64, s: S) -> Result<S::Ok, S::Error> {
    s.serialize_str(&v.to_string())
}

#[derive(Serialize, Clone, Default)]
pub struct Req {
    pub workshop_id: String,
    pub title: String,
    pub thumb: String,
}

#[derive(Serialize, Clone, Default)]
pub struct Lobby {
    #[serde(serialize_with = "as_str")]
    pub lobby_id: u64,
    pub name: String,
    pub creator_name: String,
    pub creator_steam_id: String,
    pub state: String,
    pub game_version: String,
    pub join_code: String,
    pub scenario_name: String,
    pub scenario_source: String,
    pub scenario_workshop_id: String,
    pub current_players: u32,
    pub max_players: u32,
    pub is_password_protected: bool,
    pub is_dedicated: bool,
    pub is_modded: bool,
    pub requirements: Vec<Req>,
    pub required_dlc_ids: Vec<String>,
    pub thumb: String,
}

#[derive(Serialize)]
pub struct Servers {
    pub steam_running: bool,
    pub status: String,
    pub servers: Vec<Lobby>,
}

fn fail(steam: bool, msg: impl Into<String>) -> Servers {
    Servers { steam_running: steam, status: msg.into(), servers: vec![] }
}

fn steam_running() -> bool {
    let mut sys = System::new();
    sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);
    sys.processes().values().any(|p| p.name().to_string_lossy().eq_ignore_ascii_case("steam.exe"))
}

/// Turns what Steam reports into a row of the server list, using the game's lobby keys.
fn lobby(raw: RawLobby) -> Lobby {
    let get = |key: &str, fallback: &str| raw.data.get(key).map(String::as_str).filter(|v| !v.trim().is_empty()).unwrap_or(fallback).to_string();
    let scenario = get("scID", "");
    // Workshop scenarios read "w,<name>,<id>", built-in ones "b,<name>".
    let (scenario_source, scenario_workshop_id) = if scenario.starts_with("w,") {
        ("Workshop", scenario.splitn(3, ',').nth(2).unwrap_or_default().to_string())
    } else if scenario.starts_with("b,") {
        ("Built-in", String::new())
    } else {
        ("Unknown", String::new())
    };
    let requirements = requirements(&get("serverItems", ""));
    let game_version = get("ver", "unknown");
    let mut dlc: Vec<String> = Vec::new();
    for part in get("dlcReq", "").split(';').map(str::trim).filter(|p| !p.is_empty()) {
        if !dlc.iter().any(|d| d == part) {
            dlc.push(part.to_string());
        }
    }
    Lobby {
        lobby_id: raw.id,
        name: get("lName", "Unnamed Server"),
        creator_name: get("oName", "Unknown"),
        creator_steam_id: get("oId", ""),
        state: get("gState", "Unknown"),
        join_code: get("plc", ""),
        scenario_name: get("scn", "Unknown Scenario"),
        scenario_source: scenario_source.into(),
        scenario_workshop_id,
        current_players: raw.members,
        max_players: raw.limit,
        is_password_protected: get("pwh", "0") == "1",
        is_dedicated: get("hs", "0") == "1" || raw.data.contains_key("HCAutoJoinKey"),
        is_modded: !requirements.is_empty() || game_version.to_ascii_lowercase().contains('m'),
        game_version,
        requirements,
        required_dlc_ids: dlc,
        thumb: String::new(),
    }
}

/// The mods a lobby asks for: a JSON list of `{ "SteamId": ..., "Title": ... }`.
fn requirements(json: &str) -> Vec<Req> {
    let Ok(serde_json::Value::Array(items)) = serde_json::from_str(json) else { return Vec::new() };
    items
        .iter()
        .filter_map(|item| {
            let id = match &item["SteamId"] {
                serde_json::Value::String(s) => s.trim().to_string(),
                serde_json::Value::Number(n) => n.to_string(),
                _ => String::new(),
            };
            if id.is_empty() {
                return None;
            }
            let title = item["Title"].as_str().map(String::from).unwrap_or_else(|| format!("Workshop Item {id}"));
            Some(Req { workshop_id: id, title, thumb: String::new() })
        })
        .collect()
}

pub fn load(inst: &Install) -> Servers {
    if !steam_running() {
        return fail(false, "Start Steam to view servers.");
    }
    let Some(dll) = steam::library(inst) else { return fail(true, "The Mod Loader's Steam library was not found.") };
    let mut servers: Vec<Lobby> = match steam::lobbies(&dll) {
        Ok(found) => found.into_iter().map(lobby).collect(),
        Err(e) => return fail(true, format!("Server refresh failed: {e}")),
    };
    servers.sort_by(|a, b| {
        (b.is_modded, b.current_players).cmp(&(a.is_modded, a.current_players)).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let status = match servers.len() {
        0 => "No public joinable servers were found right now.".to_string(),
        n => format!("Found {n} public joinable server(s)."),
    };

    let mut ids: Vec<String> = servers.iter().flat_map(|s| s.requirements.iter().map(|r| r.workshop_id.clone())).collect();
    ids.extend(servers.iter().map(|s| s.scenario_workshop_id.clone()).filter(|i| !i.is_empty()));
    ids.sort();
    ids.dedup();
    let info = workshop::details(&ids);
    for s in &mut servers {
        for r in &mut s.requirements {
            if let Some(d) = info.get(&r.workshop_id) {
                if r.title.is_empty() || r.title.starts_with("Workshop Item") {
                    r.title = d.title.clone();
                }
                r.thumb = d.preview_url.clone();
            }
        }
        if let Some(d) = info.get(&s.scenario_workshop_id) {
            s.thumb = d.preview_url.clone();
            if s.scenario_name.is_empty() || s.scenario_name == "Unknown Scenario" {
                s.scenario_name = d.title.clone();
            }
        }
        if s.thumb.is_empty() {
            s.thumb = s.requirements.iter().map(|r| r.thumb.clone()).find(|t| !t.is_empty()).unwrap_or_default();
        }
    }
    Servers { steam_running: true, status, servers }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_games_lobby_keys() {
        let data = [
            ("lName", "Night ops"),
            ("scID", "w,Coastal strike,123456"),
            ("serverItems", r#"[{"SteamId":111,"Title":"F-16"},{"SteamId":"222"},{}]"#),
            ("dlcReq", "a; b ;a;"),
            ("pwh", "1"),
        ];
        let raw = RawLobby { id: 7, members: 2, limit: 8, data: data.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect() };
        let l = lobby(raw);
        assert_eq!((l.name.as_str(), l.scenario_source.as_str(), l.scenario_workshop_id.as_str()), ("Night ops", "Workshop", "123456"));
        assert_eq!(l.requirements.iter().map(|r| (r.workshop_id.as_str(), r.title.as_str())).collect::<Vec<_>>(), [("111", "F-16"), ("222", "Workshop Item 222")]);
        assert_eq!(l.required_dlc_ids, ["a", "b"]);
        assert!(l.is_password_protected && l.is_modded && !l.is_dedicated);
        assert_eq!(l.creator_name, "Unknown");
    }
}
