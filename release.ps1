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

$makensis = (Get-Command makensis -ErrorAction SilentlyContinue).Source
if (-not $makensis) { $makensis = Get-ChildItem "$env:LOCALAPPDATA\tauri\NSIS*\makensis.exe", "${env:ProgramFiles(x86)}\NSIS\makensis.exe" -ErrorAction SilentlyContinue | Select-Object -First 1 -ExpandProperty FullName }
if (-not $makensis) { throw "makensis was not found. Install NSIS." }
New-Item -ItemType Directory -Force "$root\dist" | Out-Null
& $makensis /V2 "$root\installer\setup.nsi"
if ($LASTEXITCODE) { throw "Setup build failed" }
"Built $root\dist\VTOL-Launcher-Setup.exe"
