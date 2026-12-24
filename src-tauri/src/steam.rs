//! Unsubscribing Workshop items and listing public lobbies through the Steam library that ships
//! with the Mod Loader.
//!
//! Each job runs in a short child process, so Steam only counts the app as running for the few
//! seconds it takes.

use crate::install::Install;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ffi::{c_char, c_void, CStr, CString};
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const CHILD_ARG: &str = "--unsubscribe";
pub const LOBBIES_ARG: &str = "--lobbies";
const LOADER_APP_ID: &str = "3018410";
const GAME_APP_ID: &str = "667970";
/// Everything a VTOL VR lobby publishes that the server list shows.
const LOBBY_KEYS: [&str; 13] = ["lName", "oName", "oId", "gState", "ver", "plc", "scn", "scID", "pwh", "hs", "HCAutoJoinKey", "serverItems", "dlcReq"];
const SUBSCRIBED: u32 = 1;

#[link(name = "kernel32")]
extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *const c_void, flags: u32) -> *const c_void;
    fn GetProcAddress(module: *const c_void, name: *const u8) -> *const c_void;
}

/// The Steam library of an installed Mod Loader.
pub fn library(inst: &Install) -> Option<PathBuf> {
    let managers = [
        inst.loader.as_ref().map(|l| l.join("Manager")),
        inst.game.as_ref().map(|g| g.join("@Mod Loader").join("Manager")),
    ];
    managers.into_iter().flatten().map(|m| m.join("steam_api64.dll")).find(|p| p.is_file())
}

/// Returns the ids Steam confirmed as no longer subscribed.
pub fn unsubscribe(dll: &Path, ids: &[u64]) -> Result<Vec<String>, String> {
    let list = ids.iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    let text = helper(LOADER_APP_ID, CHILD_ARG, dll, Some(&list))?;
    Ok(text.lines().filter_map(|l| l.strip_prefix("done ")).map(String::from).collect())
}

/// One lobby as Steam reports it.
#[derive(Serialize, Deserialize)]
pub struct RawLobby {
    pub id: u64,
    pub members: u32,
    pub limit: u32,
    pub data: HashMap<String, String>,
}

/// Public VTOL VR lobbies with a free slot.
pub fn lobbies(dll: &Path) -> Result<Vec<RawLobby>, String> {
    let text = helper(GAME_APP_ID, LOBBIES_ARG, dll, None)?;
    let line = text.lines().find_map(|l| l.strip_prefix("lobbies ")).ok_or("Steam returned no server list.")?;
    serde_json::from_str(line).map_err(|e| format!("Could not read the server list: {e}"))
}

/// Runs this program again as the Steam helper and returns what it printed.
fn helper(app_id: &str, job: &str, dll: &Path, extra: Option<&str>) -> Result<String, String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut child = Command::new(exe)
        .arg(job)
        .arg(dll)
        .args(extra)
        .env("SteamAppId", app_id)
        .env("SteamGameId", app_id)
        .current_dir(std::env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .creation_flags(0x0800_0000)
        .spawn()
        .map_err(|e| format!("Could not start the Steam helper: {e}"))?;

    // Read while it runs: a long list would otherwise fill the pipe and stall the helper.
    let mut pipe = child.stdout.take().ok_or("Could not read from the Steam helper.")?;
    let reader = std::thread::spawn(move || {
        let mut bytes = Vec::new();
        let _ = pipe.read_to_end(&mut bytes);
        bytes
    });
    let started = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break status;
        }
        if started.elapsed() > Duration::from_secs(60) {
            let _ = child.kill();
            return Err("Steam did not answer in time. Check Steam and try again.".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    let text = String::from_utf8_lossy(&reader.join().unwrap_or_default()).into_owned();
    if let Some(err) = text.lines().find_map(|l| l.strip_prefix("error ")) {
        return Err(err.to_string());
    }
    if !status.success() {
        return Err("The Steam helper stopped unexpectedly.".into());
    }
    Ok(text)
}

/// Child process entry: prints `done <id>` per confirmed item or one `lobbies <json>` line, and
/// `error <text>` when it fails.
pub fn run_child(job: &str, args: &[String]) {
    let result = match (job, args) {
        (CHILD_ARG, [dll, ids]) => {
            let ids: Vec<u64> = ids.split(',').filter_map(|s| s.parse().ok()).collect();
            unsubscribe_now(Path::new(dll), &ids).map(|done| done.iter().for_each(|id| println!("done {id}")))
        }
        (LOBBIES_ARG, [dll]) => lobbies_now(Path::new(dll)).and_then(|found| {
            println!("lobbies {}", serde_json::to_string(&found).map_err(|e| e.to_string())?);
            Ok(())
        }),
        _ => Err("Bad helper arguments".into()),
    };
    if let Err(e) = result {
        println!("error {e}");
    }
}

/// Looks up one function of the Steam library and returns early if it is missing.
/// The caller must give the signature of Steamworks' flat C API.
macro_rules! symbol {
    ($module:expr, $name:literal, $ty:ty) => {{
        let p = GetProcAddress($module, concat!($name, "\0").as_ptr());
        if p.is_null() {
            return Err(concat!("The Steam library has no ", $name, ".").into());
        }
        std::mem::transmute::<*const c_void, $ty>(p)
    }};
}

type Init = unsafe extern "C" fn() -> bool;
type Plain = unsafe extern "C" fn();
type Interface = unsafe extern "C" fn() -> *mut c_void;

fn load_library(dll: &Path) -> Result<*const c_void, String> {
    let wide: Vec<u16> = dll.as_os_str().encode_wide().chain(Some(0)).collect();
    // Safety: the path is NUL-terminated.
    let module = unsafe { LoadLibraryExW(wide.as_ptr(), std::ptr::null(), 0x8) };
    if module.is_null() {
        return Err("The Mod Loader's Steam library could not be loaded.".into());
    }
    Ok(module)
}

const NOT_READY: &str = "Steam is not ready. Start Steam, sign in and try again.";

fn unsubscribe_now(dll: &Path, ids: &[u64]) -> Result<Vec<u64>, String> {
    type Unsubscribe = unsafe extern "C" fn(*mut c_void, u64) -> u64;
    type State = unsafe extern "C" fn(*mut c_void, u64) -> u32;

    let module = load_library(dll)?;
    // Safety: every symbol is checked for null before it is used, and the signatures are those of
    // Steamworks' flat C API (ISteamUGC version 017).
    unsafe {
        let init = symbol!(module, "SteamAPI_Init", Init);
        let shutdown = symbol!(module, "SteamAPI_Shutdown", Plain);
        let callbacks = symbol!(module, "SteamAPI_RunCallbacks", Plain);
        let ugc_get = symbol!(module, "SteamAPI_SteamUGC_v017", Interface);
        let unsubscribe = symbol!(module, "SteamAPI_ISteamUGC_UnsubscribeItem", Unsubscribe);
        let state = symbol!(module, "SteamAPI_ISteamUGC_GetItemState", State);

        if !init() {
            return Err(NOT_READY.into());
        }
        let ugc = ugc_get();
        if ugc.is_null() {
            shutdown();
            return Err("Steam did not provide the Workshop interface.".into());
        }
        for &id in ids {
            unsubscribe(ugc, id);
        }
        let started = Instant::now();
        loop {
            // Give Steam at least one round of callbacks before reading the state.
            std::thread::sleep(Duration::from_millis(250));
            callbacks();
            let pending = ids.iter().any(|&id| state(ugc, id) & SUBSCRIBED != 0);
            if (!pending && started.elapsed() > Duration::from_secs(1)) || started.elapsed() > Duration::from_secs(25) {
                break;
            }
        }
        let done = ids.iter().copied().filter(|&id| state(ugc, id) & SUBSCRIBED == 0).collect();
        shutdown();
        Ok(done)
    }
}

fn lobbies_now(dll: &Path) -> Result<Vec<RawLobby>, String> {
    type Filter = unsafe extern "C" fn(*mut c_void, i32);
    type Request = unsafe extern "C" fn(*mut c_void) -> u64;
    type Completed = unsafe extern "C" fn(*mut c_void, u64, *mut bool) -> bool;
    type CallResult = unsafe extern "C" fn(*mut c_void, u64, *mut c_void, i32, i32, *mut bool) -> bool;
    type ByIndex = unsafe extern "C" fn(*mut c_void, i32) -> u64;
    type Count = unsafe extern "C" fn(*mut c_void, u64) -> i32;
    type Data = unsafe extern "C" fn(*mut c_void, u64, *const c_char) -> *const c_char;
    /// Steam's `LobbyMatchList_t`.
    const LOBBY_MATCH_LIST: i32 = 510;
    const WORLDWIDE: i32 = 3;

    let module = load_library(dll)?;
    // Safety: as above (ISteamMatchmaking version 009, ISteamUtils version 010). Strings returned by
    // Steam are copied before the next call.
    unsafe {
        let init = symbol!(module, "SteamAPI_Init", Init);
        let shutdown = symbol!(module, "SteamAPI_Shutdown", Plain);
        let matchmaking_get = symbol!(module, "SteamAPI_SteamMatchmaking_v009", Interface);
        let utils_get = symbol!(module, "SteamAPI_SteamUtils_v010", Interface);
        let distance = symbol!(module, "SteamAPI_ISteamMatchmaking_AddRequestLobbyListDistanceFilter", Filter);
        let slots = symbol!(module, "SteamAPI_ISteamMatchmaking_AddRequestLobbyListFilterSlotsAvailable", Filter);
        let most = symbol!(module, "SteamAPI_ISteamMatchmaking_AddRequestLobbyListResultCountFilter", Filter);
        let request = symbol!(module, "SteamAPI_ISteamMatchmaking_RequestLobbyList", Request);
        let completed = symbol!(module, "SteamAPI_ISteamUtils_IsAPICallCompleted", Completed);
        let result = symbol!(module, "SteamAPI_ISteamUtils_GetAPICallResult", CallResult);
        let by_index = symbol!(module, "SteamAPI_ISteamMatchmaking_GetLobbyByIndex", ByIndex);
        let members = symbol!(module, "SteamAPI_ISteamMatchmaking_GetNumLobbyMembers", Count);
        let limit = symbol!(module, "SteamAPI_ISteamMatchmaking_GetLobbyMemberLimit", Count);
        let data = symbol!(module, "SteamAPI_ISteamMatchmaking_GetLobbyData", Data);

        if !init() {
            return Err(NOT_READY.into());
        }
        let (matchmaking, utils) = (matchmaking_get(), utils_get());
        if matchmaking.is_null() || utils.is_null() {
            shutdown();
            return Err("Steam did not provide the server list interface.".into());
        }
        distance(matchmaking, WORLDWIDE);
        slots(matchmaking, 1);
        most(matchmaking, 250);
        let call = request(matchmaking);
        let started = Instant::now();
        let mut failed = false;
        while !completed(utils, call, &mut failed) {
            if started.elapsed() > Duration::from_secs(30) {
                shutdown();
                return Err("Steam did not answer the server search in time.".into());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let mut count: u32 = 0;
        let size = std::mem::size_of::<u32>() as i32;
        if !result(utils, call, (&mut count as *mut u32).cast(), size, LOBBY_MATCH_LIST, &mut failed) || failed {
            shutdown();
            return Err("Steam could not search for servers. Try again.".into());
        }
        let keys: Vec<(&str, CString)> = LOBBY_KEYS.iter().filter_map(|&k| CString::new(k).ok().map(|c| (k, c))).collect();
        let found = (0..count.min(250) as i32)
            .map(|i| {
                let id = by_index(matchmaking, i);
                let values = keys.iter().filter_map(|(name, key)| {
                    let value = data(matchmaking, id, key.as_ptr());
                    if value.is_null() {
                        return None;
                    }
                    let value = CStr::from_ptr(value).to_string_lossy().into_owned();
                    (!value.is_empty()).then(|| (name.to_string(), value))
                });
                RawLobby {
                    id,
                    members: members(matchmaking, id).max(0) as u32,
                    limit: limit(matchmaking, id).max(0) as u32,
                    data: values.collect(),
                }
            })
            .filter(|l| !l.data.is_empty())
            .collect();
        shutdown();
        Ok(found)
    }
}
