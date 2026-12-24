//! The setup window. The released setup file is this same program: started under a name containing
//! "setup" (or with `--setup` / `--uninstall`) it shows `ui/setup.html` instead of the launcher.

use crate::{data, install, replace};
use serde::Serialize;
use std::fs;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use tauri::AppHandle;
use winreg::{enums::HKEY_CURRENT_USER, RegKey};

const NAME: &str = "VTOL Launcher";
const EXE: &str = "VTOL Launcher.exe";
const LICENSE: &str = include_str!("../../LICENSE");
const UNINSTALL_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\VTOL Launcher";
const NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Install,
    Uninstall,
}

pub fn mode(args: &[String], exe: &Path) -> Option<Mode> {
    match args.first().map(String::as_str) {
        Some("--uninstall") => Some(Mode::Uninstall),
        Some("--setup") => Some(Mode::Install),
        _ => {
            let name = exe.file_stem()?.to_string_lossy().to_lowercase();
            name.contains("setup").then_some(Mode::Install)
        }
    }
}

fn install_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("The user folder was not found")?;
    Ok(PathBuf::from(base).join("Programs").join(NAME))
}

fn manager() -> Option<PathBuf> {
    install::discover().loader.map(|l| l.join("Manager"))
}

/// Copies the program and licence into `dir` and returns the installed program.
fn copy_files(source: &Path, dir: &Path) -> Result<PathBuf, String> {
    let target = dir.join(EXE);
    fs::create_dir_all(dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
    if source != target {
        replace::put(source, &target).map_err(|e| format!("Could not copy the program. Close VTOL Launcher and try again. ({e})"))?;
    }
    fs::write(dir.join("LICENSE.txt"), LICENSE).map_err(|e| e.to_string())?;
    // Left over from the earlier setup program.
    let _ = fs::remove_file(dir.join("Uninstall.exe"));
    Ok(target)
}

/// Shortcuts need the Windows shell, which PowerShell reaches without extra libraries. Folders are
/// asked from Windows, so a Desktop moved into OneDrive works too.
fn shortcuts(target: Option<&Path>, desktop: bool) -> Result<(), String> {
    let script = r#"$ErrorActionPreference='Stop'
$links = @([Environment]::GetFolderPath('Programs'), [Environment]::GetFolderPath('Desktop')) | ForEach-Object { Join-Path $_ 'VTOL Launcher.lnk' }
$i = 0
foreach ($link in $links) {
  if ($env:VTOL_TARGET -and ($i -eq 0 -or $env:VTOL_DESKTOP -eq '1')) {
    $s = (New-Object -ComObject WScript.Shell).CreateShortcut($link)
    $s.TargetPath = $env:VTOL_TARGET; $s.WorkingDirectory = Split-Path $env:VTOL_TARGET; $s.Save()
  } elseif (-not $env:VTOL_TARGET -and (Test-Path $link)) { Remove-Item $link }
  $i++
}"#;
    let ok = Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("VTOL_TARGET", target.map(Path::as_os_str).unwrap_or_default())
        .env("VTOL_DESKTOP", if desktop { "1" } else { "0" })
        .creation_flags(NO_WINDOW)
        .status()
        .map_err(|e| e.to_string())?
        .success();
    if ok { Ok(()) } else { Err("Windows did not create the shortcuts".into()) }
}

fn register(target: &Path, dir: &Path) -> std::io::Result<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(UNINSTALL_KEY)?;
    key.set_value("DisplayName", &NAME)?;
    key.set_value("DisplayVersion", &env!("CARGO_PKG_VERSION"))?;
    key.set_value("DisplayIcon", &target.as_os_str())?;
    key.set_value("InstallLocation", &dir.as_os_str())?;
    key.set_value("UninstallString", &format!("\"{}\" --uninstall", target.display()))?;
    key.set_value("NoModify", &1u32)?;
    key.set_value("NoRepair", &1u32)
}

pub fn installed_exe() -> Option<PathBuf> {
    install_dir().ok().map(|d| d.join(EXE))
}

/// Keeps the version Windows shows for an installed launcher current after an update.
pub fn record_version(version: &str) {
    if let Ok(key) = RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(UNINSTALL_KEY, winreg::enums::KEY_SET_VALUE) {
        let _ = key.set_value("DisplayVersion", &version);
    }
}

#[derive(Serialize)]
pub struct Info {
    uninstall: bool,
    version: &'static str,
    folder: String,
    /// "original" | "replaced" | "missing"
    steam: &'static str,
    installed: bool,
}

#[tauri::command]
pub async fn setup_info() -> Result<Info, String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = install_dir()?;
    let steam = match manager().map(|m| replace::status(&m)) {
        Some(replace::Status::Original) => "original",
        Some(replace::Status::Replaced) => "replaced",
        _ => "missing",
    };
    Ok(Info {
        uninstall: mode(&args, &exe) == Some(Mode::Uninstall),
        version: env!("CARGO_PKG_VERSION"),
        installed: dir.join(EXE).is_file(),
        folder: dir.to_string_lossy().into_owned(),
        steam,
    })
}

/// Installs and returns a note when something minor could not be done.
#[tauri::command]
pub async fn setup_install(replace_steam: bool, desktop: bool) -> Result<String, String> {
    let dir = install_dir()?;
    let source = std::env::current_exe().map_err(|e| e.to_string())?;
    let target = copy_files(&source, &dir)?;
    register(&target, &dir).map_err(|e| format!("Could not register the app: {e}"))?;
    let mut notes = Vec::new();
    if let Err(e) = shortcuts(Some(&target), desktop) {
        notes.push(e);
    }
    if let Some(manager) = manager() {
        let switched = if replace_steam { replace::replace(&manager, &target) } else { replace::restore(&manager) };
        if let Err(e) = switched {
            notes.push(e);
        }
    }
    data::log("INFO", &format!("Setup finished, replace Steam version: {replace_steam}"));
    Ok(notes.join(" "))
}

#[tauri::command]
pub async fn setup_uninstall() -> Result<String, String> {
    let mut notes = Vec::new();
    if let Some(manager) = manager() {
        if let Err(e) = replace::restore(&manager) {
            notes.push(e);
        }
    }
    if let Err(e) = shortcuts(None, false) {
        notes.push(e);
    }
    let _ = RegKey::predef(HKEY_CURRENT_USER).delete_subkey_all(UNINSTALL_KEY);
    data::log("INFO", "Uninstalled");
    Ok(notes.join(" "))
}

/// Starts the installed launcher and closes the setup.
#[tauri::command]
pub fn setup_launch(app: AppHandle) -> Result<(), String> {
    Command::new(install_dir()?.join(EXE)).spawn().map_err(|e| e.to_string())?;
    app.exit(0);
    Ok(())
}

/// Closes the setup. After an uninstall the program files go once this process has ended.
#[tauri::command]
pub fn setup_close(app: AppHandle, remove_files: bool) {
    if remove_files {
        if let Ok(dir) = install_dir() {
            // Only the files the setup wrote; the folder goes if that leaves it empty.
            let line = format!(
                "/c ping -n 3 127.0.0.1 >nul & del /q \"{0}\\{EXE}\" \"{0}\\LICENSE.txt\" & rmdir \"{0}\"",
                dir.display()
            );
            let _ = Command::new("cmd.exe").raw_arg(line).current_dir(std::env::temp_dir()).creation_flags(NO_WINDOW).spawn();
        }
    }
    app.exit(0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_setup_names_and_flags_open_the_setup() {
        let at = |name: &str, args: &[&str]| mode(&args.iter().map(|a| a.to_string()).collect::<Vec<_>>(), Path::new(name));
        assert!(at(r"C:\Downloads\VTOL-Launcher-Setup (1).exe", &[]) == Some(Mode::Install));
        assert!(at(r"C:\x\VTOL Launcher.exe", &["--uninstall"]) == Some(Mode::Uninstall));
        assert!(at(r"C:\setup folder\VTOL Launcher.exe", &[]).is_none());
        assert!(at(r"C:\x\Mod Manager.exe", &[]).is_none());
    }

    #[test]
    fn copying_installs_program_and_licence() {
        let root = std::env::temp_dir().join(format!("vtol-setup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("source.exe"), b"program").unwrap();
        let dir = root.join("installed");
        let target = copy_files(&root.join("source.exe"), &dir).unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"program");
        assert!(dir.join("LICENSE.txt").is_file());
        copy_files(&target, &dir).unwrap(); // running the installed program again changes nothing
        fs::remove_dir_all(&root).unwrap();
    }
}
