<p align="center"><img src="docs/banner.jpg" alt="VTOL Launcher: mods, packs and servers for VTOL VR" width="100%"></p>

<p align="center">
  <a href="https://github.com/B1progame/vtol-launcher/releases/latest"><img alt="Download the latest release" src="https://img.shields.io/github/v/release/B1progame/vtol-launcher?label=download&color=c4343f&style=for-the-badge"></a>
  <img alt="Windows 10 and 11" src="https://img.shields.io/badge/Windows-10%20%7C%2011-20242c?style=for-the-badge">
  <a href="LICENSE"><img alt="Licence: GPL-3.0" src="https://img.shields.io/badge/licence-GPL--3.0-20242c?style=for-the-badge"></a>
</p>

<p align="center">
  An unofficial launcher for <a href="https://store.steampowered.com/app/3018410/VTOL_VR_Mod_Loader/">VTOL VR Mod Loader</a>.<br>
  Press one button and fly. Manage mods without digging through folders.
</p>

<p align="center">
  <a href="#install">Install</a> &nbsp;&middot;&nbsp; <a href="#features">Features</a> &nbsp;&middot;&nbsp; <a href="#screenshots">Screenshots</a> &nbsp;&middot;&nbsp; <a href="#questions">Questions</a> &nbsp;&middot;&nbsp; <a href="#build-it-yourself">Build</a>
</p>

## Install

1. Download **`VTOL-Launcher-Setup.exe`** from the [latest release](https://github.com/B1progame/vtol-launcher/releases/latest).
2. Run it and choose how it should work:

| Choice | What happens |
|---|---|
| **Install separately** | Steam stays as it is. Start the launcher from the Start menu or desktop. |
| **Replace the Steam version** | **Play** on *VTOL VR Mod Loader* in Steam opens this launcher. The original is kept. |

<p align="center"><img src="docs/setup.jpg" alt="The setup window with the two install choices" width="72%"></p>

> The setup file is not code signed, so Windows SmartScreen may warn you. Choose **More info**, then **Run anyway**, if you trust the source. You can also [build it yourself](#build-it-yourself).

## Features

| | |
|---|---|
| **One-button launch** | Play modded or unmodded, with SteamVR, Oculus or OpenXR. |
| **Setup check** | Finds a broken mod setup and repairs it in one click. |
| **Mod management** | Search, filter, favourite and switch mods on or off. |
| **Mod packs** | Save sets of mods, export them and apply one before flying. |
| **Unsubscribe** | Remove one mod or a whole pack from your Steam subscriptions. Mods shared with other packs can be kept. |
| **Server browser** | Public lobbies with scenario, players and required mods. |
| **Automatic updates** | Looks for a new release at start and every 5 minutes, checks its SHA-256 and installs it. While you play it only tells you. Can be turned off. |
| **Backups and logs** | Restore an earlier selection and read what went wrong. |

## Screenshots

<sub>Shown with sample data.</sub>

<table>
  <tr>
    <td width="50%"><img src="docs/dashboard.jpg" alt="Dashboard with play buttons and setup check"><br><b>Dashboard</b>: launch and check the setup</td>
    <td width="50%"><img src="docs/mods.jpg" alt="Grid of mods with switches"><br><b>Mods</b>: everything you have installed</td>
  </tr>
  <tr>
    <td><img src="docs/pack.jpg" alt="A mod pack and its mods"><br><b>Mod packs</b>: one set per occasion</td>
    <td><img src="docs/servers.jpg" alt="Public server list"><br><b>Servers</b>: see who is flying</td>
  </tr>
  <tr>
    <td colspan="2" align="center"><img src="docs/settings.jpg" alt="Settings page" width="50%"><br><b>Settings</b>: including switching the Steam version back</td>
  </tr>
</table>

## Questions

**How do I get Steam's original Mod Manager back?**
Open **Settings > Steam version > Restore the original**, or uninstall VTOL Launcher from Windows settings.

**Steam opens the old manager again.**
A Steam update or file check restores the original file. Switch it on again in Settings.

**Does the server list need anything extra?**
No. It asks Steam directly. While it loads, Steam shows VTOL VR as running for a second or two.

**What does it send over the network?**
It asks Steam about Workshop items and servers, and asks GitHub at start and every 5 minutes whether there is a new version. Turn the updates off in Settings if you prefer to update by hand.

**What does it need?**
Windows 10 or 11 with the WebView2 runtime (part of Windows 11), Steam, VTOL VR and VTOL VR Mod Loader.

## Build it yourself

You need [Rust](https://rustup.rs/) with the MSVC toolchain.

```powershell
git clone https://github.com/B1progame/vtol-launcher.git
cd vtol-launcher
.\release.ps1
```

The script runs the tests, builds without your folder names inside, and writes `dist\VTOL-Launcher-Setup.exe`.

| Folder | Content |
|---|---|
| `src-tauri/src` | Rust: Steam, mods, profiles, server list, setup |
| `ui` | Plain HTML, CSS and JavaScript. No framework, no build step |
| `docs` | Images for this page |

## Credits and licence

The features and layout follow the Mod Manager of [VTOL VR Mod Loader](https://gitlab.com/vtolvr-mods/ModLoader) by Ben Wilson (Marsh) and contributors. Released under the [GNU GPL v3](LICENSE). The icon, logo and background are original work for this project.

VTOL VR is a game by Boundless Dynamics, LLC. This is a community project and is not made or endorsed by them or by the Mod Loader's developers.
