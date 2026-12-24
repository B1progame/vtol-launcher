# VTOL Launcher

A launcher for [VTOL VR Mod Loader](https://store.steampowered.com/app/3018410/VTOL_VR_Mod_Loader/) on Windows, written in Rust with Tauri.
It is an unofficial community project, not made or endorsed by the game's or the Mod Loader's developers.

## What it does

- Play modded or unmodded, with a setup check and repair
- Turn mods on and off, search and filter them
- Mod packs (profiles), backups and logs
- Unsubscribe single mods or a whole mod pack
- Public server list with scenario, players and required mods

## Install

Run `VTOL-Launcher-Setup.exe` from the releases page and choose:

- **Install separately**: Steam stays as it is.
- **Replace the Steam version**: Play on VTOL VR Mod Loader in Steam opens this launcher.
  The original `Mod Manager.exe` is kept next to it. Uninstalling, or Settings > Steam version, puts it back.
  A Steam update or file check also restores the original; switch it on again in Settings.

The setup file is not code signed, so Windows may warn before running it.

## Requirements

- Windows 10 or 11 with the WebView2 runtime (included in Windows 11)
- Steam, VTOL VR and VTOL VR Mod Loader

## Server list

The list comes straight from Steam's matchmaking through the Steam library that ships with the Mod Loader.
While it loads, Steam shows VTOL VR as running for a second or two.

## Build

```powershell
.\release.ps1
```

It runs the tests, builds the program without your folder names inside, and makes the setup file in `dist\`.
It needs Rust and [NSIS](https://nsis.sourceforge.io/).

## Credits and licence

The features and layout follow the Mod Manager of the
[VTOL VR Mod Loader](https://gitlab.com/vtolvr-mods/ModLoader) by Ben Wilson (Marsh) and contributors.
Released under the [GNU GPL v3](LICENSE). The icon, logo and background are original work for this project. VTOL VR is a game by Boundless Dynamics, LLC.
