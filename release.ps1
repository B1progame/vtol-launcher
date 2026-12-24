# Builds the release and the setup file without the build machine's folder names inside.
$ErrorActionPreference = "Stop"
$root = $PSScriptRoot
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=~"
# Tauri records the project folder in the program, so build through a temporary drive letter.
$drive = [char[]](90..68) | ForEach-Object { "$($_):" } | Where-Object { -not (Test-Path "$_\") } | Select-Object -First 1
subst $drive $root
Push-Location "$drive\src-tauri"
try {
    cargo test --release
    if ($LASTEXITCODE) { throw "Tests failed" }
    cargo build --release
    if ($LASTEXITCODE) { throw "Build failed" }
} finally {
    Pop-Location
    subst $drive /d
}

# The setup file is the program itself; its name makes it open the setup window.
New-Item -ItemType Directory -Force "$root\dist" | Out-Null
Copy-Item "$root\src-tauri\target\release\vtol-launcher.exe" "$root\dist\VTOL-Launcher-Setup.exe" -Force
"Built $root\dist\VTOL-Launcher-Setup.exe"
