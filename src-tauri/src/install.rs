//! Discovery of Steam, VTOL VR and the Mod Loader install, plus health checks and repair.

use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};

pub const VTOL_APP_ID: &str = "667970";
pub const LOADER_APP_ID: &str = "3018410";
pub const GAME_DIR: &str = "VTOL VR";
pub const LOADER_DIR: &str = "VTOL VR Mod Loader";

#[derive(Clone)]
pub struct Install {
    pub steam_root: Option<PathBuf>,
    pub game: Option<PathBuf>,
    pub loader: Option<PathBuf>,
}

#[derive(Serialize)]
pub struct State {
    pub steam_root: Option<String>,
    pub steam_exe: Option<String>,
    pub game: Option<String>,
    pub loader: Option<String>,
    pub account: Option<u32>,
    pub load_on_start: Option<String>,
}

#[derive(Serialize)]
pub struct Check {
    pub id: String,
    pub label: String,
    /// "ok" | "warn" | "fail"
    pub state: String,
    pub detail: String,
}

fn check(id: &str, label: &str, state: &str, detail: impl Into<String>) -> Check {
    Check { id: id.into(), label: label.into(), state: state.into(), detail: detail.into() }
}

fn s(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

// ---------- Steam discovery ----------

fn steam_root() -> Option<PathBuf> {
    #[cfg(windows)]
    {
        use winreg::{enums::HKEY_CURRENT_USER, RegKey};
        if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey("Software\\Valve\\Steam") {
            if let Ok(p) = key.get_value::<String, _>("SteamPath") {
                let p = PathBuf::from(p.replace('/', "\\"));
                if p.exists() {
                    return Some(p);
                }
            }
        }
    }
    ["C:\\Program Files (x86)\\Steam", "C:\\Program Files\\Steam"]
        .iter()
        .map(PathBuf::from)
        .find(|p| p.exists())
}

/// Returns (key, value) when a VDF line looks like `"key"   "value"`.
fn vdf_kv(line: &str) -> Option<(String, String)> {
    let t: Vec<&str> = line.split('"').collect();
    if t.len() >= 4 {
        Some((t[1].to_string(), t[3].replace("\\\\", "\\")))
    } else {
        None
    }
}

fn library_paths(root: &Path) -> Vec<PathBuf> {
    let mut libs = vec![root.to_path_buf()];
    if let Ok(text) = fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf")) {
        for line in text.lines() {
            if let Some((k, v)) = vdf_kv(line) {
                if k == "path" {
                    let p = PathBuf::from(v);
                    if p.exists() && !libs.iter().any(|l| l == &p) {
                        libs.push(p);
                    }
                }
            }
        }
    }
    libs
}

fn find_in_libraries(libs: &[PathBuf], dir: &str, marker: &str) -> Option<PathBuf> {
    libs.iter()
        .map(|l| l.join("steamapps").join("common").join(dir))
        .find(|p| p.join(marker).exists())
}

pub fn discover() -> Install {
    let root = steam_root();
    let libs = root.as_deref().map(library_paths).unwrap_or_default();
    Install {
        game: find_in_libraries(&libs, GAME_DIR, "VTOLVR.exe"),
        loader: find_in_libraries(&libs, LOADER_DIR, "winhttp.dll")
            .or_else(|| find_in_libraries(&libs, LOADER_DIR, "Managed")),
        steam_root: root,
    }
}

impl Install {
    pub fn steam_exe(&self) -> Option<PathBuf> {
        self.steam_root.as_ref().map(|r| r.join("steam.exe")).filter(|p| p.exists())
    }

    /// Steam32 account id of the most recently used Steam login.
    pub fn account(&self) -> Option<u32> {
        let root = self.steam_root.as_ref()?;
        if let Ok(text) = fs::read_to_string(root.join("config").join("loginusers.vdf")) {
            let mut current: Option<u64> = None;
            for line in text.lines() {
                let parts: Vec<&str> = line.split('"').collect();
                if parts.len() == 3 && parts[1].len() > 10 && parts[1].bytes().all(|b| b.is_ascii_digit()) {
                    current = parts[1].parse().ok();
                }
                if let Some((k, v)) = vdf_kv(line) {
                    if k == "MostRecent" && v == "1" {
                        if let Some(id) = current {
                            return Some((id & 0xFFFF_FFFF) as u32);
                        }
                    }
                }
            }
        }
        // Fallback: the userdata folder whose Load on Start file changed last.
        let mut best: Option<(std::time::SystemTime, u32)> = None;
        for e in fs::read_dir(root.join("userdata")).ok()?.flatten() {
            let f = e.path().join(LOADER_APP_ID).join("remote").join("Load on Start");
            if let (Ok(m), Ok(id)) = (fs::metadata(&f).and_then(|m| m.modified()), e.file_name().to_string_lossy().parse::<u32>()) {
                if best.map_or(true, |(t, _)| m > t) {
                    best = Some((m, id));
                }
            }
        }
        best.map(|(_, id)| id)
    }

    pub fn load_on_start_path(&self) -> Option<PathBuf> {
        let root = self.steam_root.as_ref()?;
        let id = self.account()?;
        let p = root.join("userdata").join(id.to_string()).join(LOADER_APP_ID).join("remote").join("Load on Start");
        p.exists().then_some(p)
    }

    pub fn workshop_dir(&self) -> Option<PathBuf> {
        let game = self.game.as_ref()?;
        let steamapps = game.parent()?.parent()?;
        let p = steamapps.join("workshop").join("content").join(LOADER_APP_ID);
        p.exists().then_some(p)
    }

    pub fn state(&self) -> State {
        State {
            steam_root: self.steam_root.as_deref().map(s),
            steam_exe: self.steam_exe().as_deref().map(s),
            game: self.game.as_deref().map(s),
            loader: self.loader.as_deref().map(s),
            account: self.account(),
            load_on_start: self.load_on_start_path().as_deref().map(s),
        }
    }
}

// ---------- Doorstop config ----------

fn doorstop_config_text(loader: &Path) -> String {
    let managed = loader.join("Managed");
    let dll = managed.join("Mod Loader.dll");
    format!(
        "# General options for Unity Doorstop\r\n[General]\r\n\r\n# Mod Manager passes --doorstop-enabled on launch\r\nenabled=false\r\n\r\ntarget_assembly={}\r\n\r\nredirect_output_log=false\r\nignore_disable_switch=false\r\n\r\n[UnityMono]\r\ndll_search_path_override={}\r\ndebug_enabled=false\r\ndebug_address=127.0.0.1:10000\r\ndebug_suspend=false\r\n\r\n[Il2Cpp]\r\ncoreclr_path=\r\ncorlib_dir=\r\n",
        s(&dll),
        s(&managed)
    )
}

fn ini_value(text: &str, key: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let l = l.trim();
        let (k, v) = l.split_once('=')?;
        (k.trim().eq_ignore_ascii_case(key)).then(|| v.trim().to_string())
    })
}

fn read_trim(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok().map(|t| t.trim_start_matches('\u{feff}').trim().to_string())
}

fn same_path(a: &str, b: &Path) -> bool {
    a.trim_end_matches(['\\', '/']).eq_ignore_ascii_case(s(b).trim_end_matches(['\\', '/']))
}

// ---------- Diagnostics ----------

pub fn diagnose(inst: &Install, steam_running: bool) -> Vec<Check> {
    let mut out = Vec::new();

    out.push(match inst.steam_exe() {
        None => check("steam", "Steam client", "fail", "Steam was not found. Install Steam or start it once."),
        Some(p) if steam_running => check("steam", "Steam client", "ok", format!("Running ({})", s(&p))),
        Some(p) => check("steam", "Steam client", "warn", format!("Installed but not running ({}). It will be started on launch.", s(&p))),
    });

    out.push(match &inst.game {
        Some(g) => check("game", "VTOL VR", "ok", s(g)),
        None => check("game", "VTOL VR", "fail", "VTOLVR.exe was not found in any Steam library."),
    });

    let Some(loader) = &inst.loader else {
        out.push(check("loader", "VTOL VR Mod Loader", "fail", "Install the \"VTOL VR Mod Loader\" tool (app 3018410) from Steam."));
        return out;
    };
    let dll = loader.join("Managed").join("Mod Loader.dll");
    out.push(if dll.exists() {
        check("loader", "VTOL VR Mod Loader", "ok", s(loader))
    } else {
        check("loader", "VTOL VR Mod Loader", "fail", format!("Managed\\Mod Loader.dll is missing in {}. Verify the tool's files in Steam.", s(loader)))
    });

    out.push(if loader.join("SteamQueries").join("SteamQueries.exe").exists() {
        check("queries", "SteamQueries helper", "ok", "Present")
    } else {
        check("queries", "SteamQueries helper", "fail", "SteamQueries\\SteamQueries.exe is missing; mods cannot be listed in game.")
    });

    let Some(game) = &inst.game else { return out };

    // winhttp.dll (Doorstop proxy)
    let src = loader.join("winhttp.dll");
    let dst = game.join("winhttp.dll");
    out.push(match (fs::metadata(&src), fs::metadata(&dst)) {
        (_, Err(_)) => check("winhttp", "Doorstop loader (winhttp.dll)", "fail", "Missing in the game folder. Repair will copy it."),
        (Ok(a), Ok(b)) if a.len() != b.len() => check("winhttp", "Doorstop loader (winhttp.dll)", "warn", "Differs from the Mod Loader's copy. Repair will update it."),
        _ => check("winhttp", "Doorstop loader (winhttp.dll)", "ok", "Installed"),
    });

    // doorstop_config.ini
    let cfg = game.join("doorstop_config.ini");
    out.push(match fs::read_to_string(&cfg) {
        Err(_) => check("doorstop", "Doorstop config", "fail", "doorstop_config.ini is missing. Repair will create it."),
        Ok(t) => {
            let target = ini_value(&t, "target_assembly").unwrap_or_default();
            if target.is_empty() {
                check("doorstop", "Doorstop config", "fail", "target_assembly is empty. Repair will fix it.")
            } else if !Path::new(&target).exists() {
                check("doorstop", "Doorstop config", "fail", format!("target_assembly points to a file that does not exist: {target}"))
            } else if !same_path(&target, &dll) {
                check("doorstop", "Doorstop config", "warn", format!("target_assembly points elsewhere: {target}"))
            } else {
                check("doorstop", "Doorstop config", "ok", "Points to the installed Mod Loader")
            }
        }
    });

    // modloaderpath.txt
    out.push(match read_trim(&game.join("modloaderpath.txt")) {
        None => check("pathfile", "modloaderpath.txt", "fail", "Missing. The loader cannot find its files; Repair will create it."),
        Some(p) if same_path(&p, loader) => check("pathfile", "modloaderpath.txt", "ok", p),
        Some(p) => check("pathfile", "modloaderpath.txt", "fail", format!("Points to {p} instead of {}", s(loader))),
    });

    // legacy loader that blocks the new one
    out.push(if game.join("VTOLVR_ModLoader").exists() {
        check("legacy", "Old mod loader", "fail", "A VTOLVR_ModLoader folder exists in the game directory. Remove it and verify game files.")
    } else {
        check("legacy", "Old mod loader", "ok", "None found")
    });

    out.push(match inst.load_on_start_path() {
        Some(p) => check("los", "Load on Start settings", "ok", s(&p)),
        None => check("los", "Load on Start settings", "warn", "No Load on Start file found yet. Start the official manager once or toggle a mod in Steam."),
    });

    out
}

/// Makes the install consistent. Only writes files that differ; backs up the Doorstop config.
pub fn repair(inst: &Install) -> Result<Vec<String>, String> {
    let game = inst.game.as_ref().ok_or("VTOL VR was not found")?;
    let loader = inst.loader.as_ref().ok_or("The VTOL VR Mod Loader tool was not found")?;
    if !loader.join("Managed").join("Mod Loader.dll").exists() {
        return Err("Mod Loader.dll is missing from the Mod Loader tool. Verify its files in Steam.".into());
    }
    let mut done = Vec::new();

    let cfg = game.join("doorstop_config.ini");
    let wanted = doorstop_config_text(loader);
    let current = fs::read_to_string(&cfg).ok();
    let needs = match &current {
        None => true,
        Some(t) => {
            let target = ini_value(t, "target_assembly").unwrap_or_default();
            let dso = ini_value(t, "dll_search_path_override").unwrap_or_default();
            !same_path(&target, &loader.join("Managed").join("Mod Loader.dll")) || !same_path(&dso, &loader.join("Managed"))
        }
    };
    if needs {
        if current.is_some() {
            let _ = fs::copy(&cfg, game.join("doorstop_config.ini.bak"));
        }
        fs::write(&cfg, wanted).map_err(|e| format!("Could not write doorstop_config.ini: {e}"))?;
        done.push("Wrote doorstop_config.ini".to_string());
    }

    let want_path = s(loader);
    if read_trim(&game.join("modloaderpath.txt")).as_deref() != Some(want_path.as_str()) {
        fs::write(game.join("modloaderpath.txt"), &want_path).map_err(|e| format!("Could not write modloaderpath.txt: {e}"))?;
        done.push("Wrote modloaderpath.txt".to_string());
    }

    let want_game = s(game);
    if read_trim(&loader.join("vtolvrpath.txt")).as_deref() != Some(want_game.as_str()) {
        fs::write(loader.join("vtolvrpath.txt"), &want_game).map_err(|e| format!("Could not write vtolvrpath.txt: {e}"))?;
        done.push("Wrote vtolvrpath.txt".to_string());
    }

    let src = loader.join("winhttp.dll");
    let dst = game.join("winhttp.dll");
    if src.exists() {
        let differs = match (fs::metadata(&src), fs::metadata(&dst)) {
            (Ok(a), Ok(b)) => a.len() != b.len(),
            _ => true,
        };
        if differs {
            fs::copy(&src, &dst).map_err(|e| format!("Could not copy winhttp.dll (is the game running?): {e}"))?;
            done.push("Copied winhttp.dll".to_string());
        }
    }
    Ok(done)
}
