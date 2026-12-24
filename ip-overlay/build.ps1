# Builds the 32-bit ASI plugin and lays it out like the game folder, so installing
# is copying the contents of OutDir over it. Needs Rust with the
# i686-pc-windows-msvc target, and Visual Studio's C++ tools for the linker.
param([string]$OutDir = (Join-Path $PSScriptRoot '..\dist\ip-overlay'))
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot
Push-Location $root   # .cargo\config.toml is picked up from the current folder
try {
    cargo build --release -p ip-overlay
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed.' }
} finally { Pop-Location }

$built = Join-Path $root 'target\i686-pc-windows-msvc\release\ip_overlay.dll'
foreach ($folder in 'System\scripts', 'Versus\System\scripts') {   # co-op and single player, Versus
    $out = Join-Path $OutDir $folder
    New-Item -ItemType Directory -Force $out | Out-Null
    Copy-Item $built (Join-Path $out 'ipoverlay.asi')
    Copy-Item (Join-Path $PSScriptRoot 'ipoverlay.ini') $out
}
Copy-Item (Join-Path $PSScriptRoot 'README.txt') (Join-Path $OutDir 'ipoverlay-README.txt')
Copy-Item (Join-Path $PSScriptRoot 'THIRD-PARTY.txt') (Join-Path $OutDir 'ipoverlay-THIRD-PARTY.txt')
