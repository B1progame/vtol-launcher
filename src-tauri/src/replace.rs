//! Putting this launcher in place of the Mod Manager that Steam starts, and undoing it.
//!
//! Only `Manager\Mod Manager.exe` of the Steam Mod Loader changes. Its original is kept next to it.
//! Steam puts the original back when it updates or verifies the app; replacing again is safe.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const TARGET: &str = "Mod Manager.exe";
const BACKUP: &str = "Mod Manager.steam-original.exe";
/// Backup name used by the first hand-made swap of this launcher.
const OLD_BACKUP: &str = "Mod Manager.csharp-plain.exe.bak";
const ASIDE: &str = "Mod Manager.replaced-launcher.old";
/// Present in every build of this launcher, so it can recognise itself.
const MARKER: &[u8] = b"vtol-launcher:replaces-mod-manager";
/// Steam's Mod Manager.exe is the small .NET start file; this launcher is several megabytes.
const ORIGINAL_MAX_BYTES: u64 = 1_000_000;

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Status {
    Original,
    Replaced,
    Missing,
}

fn is_launcher(path: &Path) -> bool {
    fs::read(path).map_or(false, |b| b.windows(MARKER.len()).any(|w| w == MARKER))
}

fn is_original(path: &Path) -> bool {
    fs::metadata(path).map_or(false, |m| m.len() < ORIGINAL_MAX_BYTES) && !is_launcher(path)
}

fn backup(manager: &Path) -> Option<PathBuf> {
    [BACKUP, OLD_BACKUP].iter().map(|n| manager.join(n)).find(|p| is_original(p))
}

pub fn status(manager: &Path) -> Status {
    let target = manager.join(TARGET);
    if !target.is_file() {
        Status::Missing
    } else if is_original(&target) {
        Status::Original
    } else {
        Status::Replaced
    }
}

/// Moves the current file out of the way first: Windows allows renaming a running program, not
/// overwriting it.
pub(crate) fn put(source: &Path, target: &Path) -> io::Result<()> {
    let aside = target.with_file_name(ASIDE);
    let _ = fs::remove_file(&aside);
    if target.exists() {
        fs::rename(target, &aside)?;
    }
    if let Err(e) = fs::copy(source, target) {
        let _ = fs::rename(&aside, target);
        return Err(e);
    }
    let _ = fs::remove_file(&aside); // fails while that program still runs; removed next time
    Ok(())
}

pub fn replace(manager: &Path, launcher: &Path) -> Result<(), String> {
    let target = manager.join(TARGET);
    if !target.is_file() {
        return Err(format!("Steam's Mod Manager was not found in {}.", manager.display()));
    }
    if is_original(&target) {
        fs::copy(&target, manager.join(BACKUP)).map_err(|e| format!("Could not keep a copy of the original: {e}"))?;
    } else if backup(manager).is_none() {
        return Err("There is no copy of Steam's original. In Steam, verify the files of VTOL VR Mod Loader, then try again.".into());
    }
    if launcher == target {
        return Ok(());
    }
    put(launcher, &target).map_err(|e| format!("Could not replace the Mod Manager. Close it and try again. ({e})"))
}

pub fn restore(manager: &Path) -> Result<(), String> {
    if status(manager) != Status::Replaced {
        return Ok(());
    }
    let original = backup(manager)
        .ok_or("There is no copy of Steam's original. In Steam, verify the files of VTOL VR Mod Loader to get it back.")?;
    put(&original, &manager.join(TARGET)).map_err(|e| format!("Could not restore the original. Close the launcher and try again. ({e})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vtol-replace-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn launcher(dir: &Path) -> PathBuf {
        let path = dir.join("launcher.exe");
        let mut bytes = vec![0u8; 2_000_000];
        bytes.extend_from_slice(MARKER);
        fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn replace_then_restore_gives_back_the_same_file() {
        let dir = folder("roundtrip");
        fs::write(dir.join(TARGET), b"steam original").unwrap();
        let mine = launcher(&dir);
        assert_eq!(status(&dir), Status::Original);
        replace(&dir, &mine).unwrap();
        replace(&dir, &mine).unwrap(); // a second time must not overwrite the backup with ourselves
        assert_eq!(status(&dir), Status::Replaced);
        restore(&dir).unwrap();
        assert_eq!(fs::read(dir.join(TARGET)).unwrap(), b"steam original");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_steam_update_refreshes_the_backup() {
        let dir = folder("update");
        fs::write(dir.join(TARGET), b"version 1").unwrap();
        let mine = launcher(&dir);
        replace(&dir, &mine).unwrap();
        fs::write(dir.join(TARGET), b"version 2").unwrap(); // Steam restores its file
        replace(&dir, &mine).unwrap();
        restore(&dir).unwrap();
        assert_eq!(fs::read(dir.join(TARGET)).unwrap(), b"version 2");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn older_swap_is_restored_and_a_lost_original_is_reported() {
        let dir = folder("legacy");
        fs::write(dir.join(TARGET), vec![1u8; 2_000_000]).unwrap(); // a launcher without the marker
        let mine = launcher(&dir);
        assert!(replace(&dir, &mine).is_err());
        assert!(restore(&dir).is_err());
        fs::write(dir.join(OLD_BACKUP), b"steam original").unwrap();
        replace(&dir, &mine).unwrap();
        restore(&dir).unwrap();
        assert_eq!(fs::read(dir.join(TARGET)).unwrap(), b"steam original");
        fs::remove_dir_all(&dir).unwrap();
    }
}
