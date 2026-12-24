//! Process detection and the actual game launch through Steam.

use crate::install::{self, Install, VTOL_APP_ID};
use std::process::Command;
use std::time::{Duration, Instant};
use sysinfo::{ProcessesToUpdate, System};

pub struct Running {
    pub steam: bool,
    pub game: bool,
}

pub fn running(sys: &mut System) -> Running {
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let has = |name: &str| sys.processes().values().any(|p| p.name().eq_ignore_ascii_case(name));
    Running { steam: has("steam.exe"), game: has("VTOLVR.exe") }
}

/// Starts VTOL VR through Steam. Returns as soon as Steam has been asked; the UI follows
/// the real process state afterwards, so a slow start can never be mistaken for a failure.
pub fn launch(inst: &Install, modded: bool, vr: &str) -> Result<String, String> {
    let mut sys = System::new();
    let state = running(&mut sys);
    if state.game {
        return Err("VTOL VR is already running.".into());
    }
    let steam_exe = inst.steam_exe().ok_or("Steam was not found.")?;
    if inst.game.is_none() {
        return Err("VTOL VR was not found in any Steam library.".into());
    }

    if modded {
        install::repair(inst)?;
        let loader = inst.loader.as_ref().ok_or("The VTOL VR Mod Loader tool is not installed.")?;
        if !loader.join("Managed").join("Mod Loader.dll").exists() {
            return Err("Mod Loader.dll is missing. Verify the Mod Loader tool's files in Steam.".into());
        }
    }

    let mut started_steam = false;
    if !state.steam {
        Command::new(&steam_exe).spawn().map_err(|e| format!("Could not start Steam: {e}"))?;
        started_steam = true;
        // Wait until Steam's UI process exists, then give it a moment to finish logging in.
        let deadline = Instant::now() + Duration::from_secs(45);
        loop {
            std::thread::sleep(Duration::from_millis(500));
            sys.refresh_processes(ProcessesToUpdate::All, true);
            if sys.processes().values().any(|p| p.name().eq_ignore_ascii_case("steamwebhelper.exe")) {
                break;
            }
            if Instant::now() > deadline {
                return Err("Steam did not finish starting within 45 seconds.".into());
            }
        }
        std::thread::sleep(Duration::from_secs(6));
    }

    let mut args: Vec<String> = vec!["-applaunch".into(), VTOL_APP_ID.into(), "--doorstop-enabled".into(), if modded { "true".into() } else { "false".into() }];
    match vr {
        "oculus" => args.push("oculus".into()),
        "openxr" => args.push("openxr".into()),
        _ => {}
    }
    Command::new(&steam_exe).args(&args).spawn().map_err(|e| format!("Could not ask Steam to start the game: {e}"))?;

    Ok(format!(
        "Asked Steam to start VTOL VR ({}{}).",
        if modded { "modded" } else { "vanilla" },
        if started_steam { ", Steam was started first" } else { "" }
    ))
}
