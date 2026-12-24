#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod data;
mod install;
mod launch;
mod mods;
mod replace;
mod servers;
mod setup;
#[cfg(windows)]
mod steam;
mod update;
mod workshop;

use serde::Serialize;
use std::process::Command;
use std::time::Duration;
use sysinfo::System;
use tauri::{AppHandle, Emitter};

#[derive(Serialize, Clone)]
struct GameState {
    steam: bool,
    game: bool,
}

#[tauri::command]
async fn get_state() -> install::State {
    install::discover().state()
}

#[tauri::command]
async fn diagnose() -> Vec<install::Check> {
    let mut sys = System::new();
    let r = launch::running(&mut sys);
    install::diagnose(&install::discover(), r.steam)
}

#[tauri::command]
fn repair() -> Result<Vec<String>, String> {
    install::repair(&install::discover())
}

#[tauri::command]
async fn launch_game(modded: bool, vr: String) -> Result<String, String> {
    data::log("INFO", &format!("Launch requested: {} / {vr}", if modded { "modded" } else { "vanilla" }));
    let r = tauri::async_runtime::spawn_blocking(move || launch::launch(&install::discover(), modded, &vr))
        .await
        .map_err(|e| e.to_string())?;
    match &r {
        Ok(m) => data::log("INFO", m),
        Err(e) => data::log("ERROR", e),
    }
    r
}

#[tauri::command]
async fn list_mods() -> Vec<mods::ModEntry> {
    mods::list(&install::discover())
}

#[tauri::command]
fn set_load_on_start(id: String, source: String, enabled: bool) -> Result<(), String> {
    let r = mods::set_load_on_start(&install::discover(), &id, &source, enabled);
    if r.is_ok() {
        data::log("INFO", &format!("Load on Start {} for {source} mod {id}", if enabled { "enabled" } else { "disabled" }));
    }
    r
}

#[tauri::command]
async fn missing_mods() -> Vec<String> {
    mods::missing(&install::discover())
}

#[tauri::command]
async fn mod_preview(id: String, source: String) -> Option<String> {
    mods::preview(&install::discover(), &id, &source)
}

#[tauri::command]
async fn mod_size(id: String, source: String) -> u64 {
    mods::mod_dir(&install::discover(), &id, &source).map(|d| mods::dir_size(&d)).unwrap_or(0)
}

/// Local mods are moved to the launcher's trash folder, never erased. Workshop mods belong to Steam.
#[tauri::command]
fn remove_local_mod(id: String) -> Result<String, String> {
    let inst = install::discover();
    let dir = mods::mod_dir(&inst, &id, "local")?;
    let trash = mods::app_data_dir().join("trash");
    std::fs::create_dir_all(&trash).map_err(|e| e.to_string())?;
    let dest = trash.join(format!("{id}-{}", chrono::Local::now().format("%Y%m%d_%H%M%S")));
    std::fs::rename(&dir, &dest).map_err(|e| format!("Could not move the mod: {e}"))?;
    data::log("INFO", &format!("Moved local mod {id} to {}", dest.display()));
    Ok(format!("Moved to {}", dest.display()))
}

#[tauri::command]
fn open_url(url: String) -> Result<(), String> {
    if !(url.starts_with("https://steamcommunity.com/") || url.starts_with("steam://")) {
        return Err("Only Steam links can be opened from here".into());
    }
    { use std::os::windows::process::CommandExt; Command::new("cmd").args(["/C", "start", "", &url]).creation_flags(0x0800_0000).spawn() }.map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
async fn workshop_details(ids: Vec<String>) -> std::collections::HashMap<String, workshop::Detail> {
    tauri::async_runtime::spawn_blocking(move || workshop::details(&ids)).await.unwrap_or_default()
}

#[tauri::command]
async fn steam_user_name(id: String) -> String {
    tauri::async_runtime::spawn_blocking(move || workshop::user_name(&id)).await.unwrap_or_default()
}

#[tauri::command]
async fn load_servers() -> servers::Servers {
    let r = tauri::async_runtime::spawn_blocking(|| servers::load(&install::discover())).await;
    match r {
        Ok(s) => { data::log("INFO", &format!("Server list: {} ({} servers)", s.status, s.servers.len())); s }
        Err(e) => servers::Servers { steam_running: true, status: format!("Server refresh failed: {e}"), servers: vec![] },
    }
}

#[tauri::command]
fn create_profile_ids(name: String, notes: String, icon: String, workshop: Vec<String>) -> Result<data::Profile, String> {
    data::create_profile_ids(&name, &notes, &icon, workshop)
}

#[tauri::command]
fn update_profile(id: String, name: String, notes: String, icon: String, workshop: Vec<String>, local: Vec<String>, inactive: Vec<String>) -> Result<data::Profile, String> {
    data::update_profile(&id, &name, &notes, &icon, workshop, local, inactive)
}

/// Unsubscribes Workshop mods in Steam and returns the ids Steam confirmed.
#[tauri::command]
async fn unsubscribe_mods(ids: Vec<String>) -> Result<Vec<String>, String> {
    let numbers: Vec<u64> = ids.iter().filter_map(|i| i.parse().ok()).collect();
    if numbers.is_empty() {
        return Err("No Workshop mods to unsubscribe".into());
    }
    let inst = install::discover();
    let dll = steam::library(&inst).ok_or("The Mod Loader's Steam library was not found")?;
    let result = tauri::async_runtime::spawn_blocking(move || steam::unsubscribe(&dll, &numbers))
        .await
        .map_err(|e| e.to_string())?;
    match &result {
        Ok(done) => data::log("INFO", &format!("Unsubscribed {} of {} mods: {}", done.len(), ids.len(), done.join(", "))),
        Err(e) => data::log("WARN", &format!("Unsubscribe failed: {e}")),
    }
    result
}

/// The folder of the Mod Manager that Steam starts.
fn steam_manager() -> Result<std::path::PathBuf, String> {
    install::discover().loader.map(|l| l.join("Manager")).ok_or_else(|| "VTOL VR Mod Loader was not found in Steam".into())
}

fn switch_steam_version(on: bool) -> Result<(), String> {
    let manager = steam_manager()?;
    let result = if on {
        let me = std::env::current_exe().map_err(|e| e.to_string())?;
        replace::replace(&manager, &me)
    } else {
        replace::restore(&manager)
    };
    match &result {
        Ok(()) => data::log("INFO", if on { "Steam version replaced" } else { "Steam version restored" }),
        Err(e) => data::log("WARN", e),
    }
    result
}

/// "original" | "replaced" | "missing"
#[tauri::command]
async fn steam_version() -> String {
    match steam_manager().map(|m| replace::status(&m)) {
        Ok(replace::Status::Original) => "original",
        Ok(replace::Status::Replaced) => "replaced",
        _ => "missing",
    }
    .into()
}

#[tauri::command]
async fn set_steam_version(replace: bool) -> Result<(), String> {
    switch_steam_version(replace)
}

#[tauri::command]
async fn list_profiles() -> Vec<data::Profile> {
    data::list_profiles()
}
#[tauri::command]
fn create_profile(name: String, notes: String, icon: String, all: bool) -> Result<data::Profile, String> {
    data::create_profile(&install::discover(), &name, &notes, &icon, all)
}
#[tauri::command]
fn delete_profiles(ids: Vec<String>) -> Result<usize, String> {
    data::delete_profiles(&ids)
}
#[tauri::command]
fn apply_profile(id: String) -> Result<String, String> {
    data::apply_profile(&install::discover(), &id)
}
#[tauri::command]
fn add_mod_to_profile(id: String, mod_id: String, source: String) -> Result<(), String> {
    data::add_mod_to_profile(&id, &mod_id, &source)
}
#[tauri::command]
fn export_profiles(ids: Vec<String>) -> Result<String, String> {
    data::export_profiles(&ids)
}
#[tauri::command]
fn import_profiles(path: String) -> Result<usize, String> {
    data::import_profiles(&path)
}
#[tauri::command]
async fn list_backups() -> Vec<data::Backup> {
    data::list_backups()
}
#[tauri::command]
fn create_backup() -> Result<String, String> {
    data::create_backup(&install::discover())
}
#[tauri::command]
fn restore_backup(name: String) -> Result<String, String> {
    data::restore_backup(&install::discover(), &name)
}
#[tauri::command]
fn delete_backup(name: String) -> Result<(), String> {
    data::delete_backup(&name)
}
#[tauri::command]
async fn app_info() -> serde_json::Value {
    let inst = install::discover();
    serde_json::json!({ "data": mods::app_data_dir().display().to_string(), "workshop": inst.workshop_dir().map(|p| p.display().to_string()).unwrap_or_default() })
}

/// Deletes launcher log files, keeping the one currently being written.
#[tauri::command]
fn delete_logs() -> Result<usize, String> {
    let dir = mods::app_data_dir().join("logs");
    let mut files: Vec<_> = std::fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten().map(|e| e.path()).filter(|p| p.extension().map_or(false, |x| x == "log")).collect();
    files.sort();
    files.pop();
    let n = files.iter().filter(|p| std::fs::remove_file(p).is_ok()).count();
    data::log("INFO", &format!("Deleted {n} old log files"));
    Ok(n)
}

#[tauri::command]
async fn read_log(kind: String, lines: usize) -> Result<String, String> {
    mods::read_log(&install::discover(), &kind, lines.clamp(10, 5000))
}

#[tauri::command]
fn open_folder(kind: String) -> Result<(), String> {
    let inst = install::discover();
    let path = match kind.as_str() {
        "game" => inst.game,
        "loader" => inst.loader,
        "workshop" => inst.workshop_dir(),
        "logs" => inst.loader.map(|l| l.join("Logs")),
        "data" => Some(mods::app_data_dir()),
        "exports" => Some(data::exports_path()),
        "backups" => Some(mods::app_data_dir().join("backups")),
        "applogs" => Some(mods::app_data_dir().join("logs")),
        _ => None,
    }
    .ok_or("That folder was not found")?;
    Command::new("explorer.exe").arg(path).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

/// Publishes the real process state once a second so the UI never has to guess.
fn monitor(app: AppHandle) {
    let mut sys = System::new();
    let mut last: Option<(bool, bool)> = None;
    loop {
        let r = launch::running(&mut sys);
        if last != Some((r.steam, r.game)) {
            last = Some((r.steam, r.game));
            let _ = app.emit("game-state", GameState { steam: r.steam, game: r.game });
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

/// Paints the Windows 11 title bar in the app's own dark tone instead of the system accent color.
#[cfg(windows)]
fn tint_title_bar(hwnd: isize) {
    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmSetWindowAttribute(hwnd: isize, attribute: u32, value: *const u32, size: u32) -> i32;
    }
    // Colors are 0x00BBGGRR. 34 = border, 35 = caption, 36 = caption text.
    for (attribute, color) in [(34u32, 0x0024_1C1Au32), (35, 0x000F_0C0B), (36, 0x00ED_EAE7)] {
        // Safety: a live window handle and a 4-byte value; older Windows just returns an error code.
        unsafe { DwmSetWindowAttribute(hwnd, attribute, &color, 4) };
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(job @ (steam::CHILD_ARG | steam::LOBBIES_ARG)) = args.first().map(String::as_str) {
        return steam::run_child(job, &args[1..]);
    }
    if let Some(flag @ ("--replace-steam" | "--restore-steam")) = args.first().map(String::as_str) {
        // Used by the setup and the uninstaller; a missing Mod Loader leaves nothing to restore.
        let on = flag == "--replace-steam";
        if !on && steam_manager().is_err() {
            return;
        }
        std::process::exit(if switch_steam_version(on).is_ok() { 0 } else { 1 });
    }

    let setup_mode = std::env::current_exe().ok().and_then(|exe| setup::mode(&args, &exe));

    tauri::Builder::default()
        .setup(move |app| {
            if setup_mode.is_some() {
                tauri::WebviewWindowBuilder::new(app, "setup", tauri::WebviewUrl::App("setup.html".into()))
                    .title("VTOL Launcher Setup")
                    .inner_size(760.0, 500.0)
                    .resizable(false)
                    .maximizable(false)
                    .decorations(false)
                    .shadow(true)
                    .center()
                    .build()?;
                return Ok(());
            }
            data::log("INFO", "Launcher started");
            let window = tauri::WebviewWindowBuilder::from_config(app.handle(), &app.config().app.windows[0])?.build()?;
            #[cfg(windows)]
            if let Ok(hwnd) = window.hwnd() {
                tint_title_bar(hwnd.0 as isize);
            }
            let handle = app.handle().clone();
            std::thread::spawn(move || monitor(handle));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_state,
            diagnose,
            repair,
            launch_game,
            list_mods,
            set_load_on_start,
            missing_mods,
            workshop_details,
            steam_user_name,
            load_servers,
            create_profile_ids,
            update_profile,
            unsubscribe_mods,
            update::check_update,
            update::install_update,
            update::restart,
            setup::setup_info,
            setup::setup_install,
            setup::setup_uninstall,
            setup::setup_launch,
            setup::setup_close,
            steam_version,
            set_steam_version,
            delete_logs,
            mod_preview,
            mod_size,
            remove_local_mod,
            open_url,
            list_profiles,
            create_profile,
            delete_profiles,
            apply_profile,
            add_mod_to_profile,
            export_profiles,
            import_profiles,
            list_backups,
            create_backup,
            restore_backup,
            delete_backup,
            app_info,
            read_log,
            open_folder
        ])
        .run(tauri::generate_context!())
        .expect("failed to run VTOL Launcher");
}
