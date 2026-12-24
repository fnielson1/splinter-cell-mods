# Builds the 32-bit ASI plugin and lays it out like the game folder, so installing
# is copying the contents of OutDir over it. Needs Rust with the
# i686-pc-windows-msvc target, and Visual Studio's C++ tools for the linker.
param([string]$OutDir = (Join-Path $PSScriptRoot '..\dist\menu-mouse'))
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot
Push-Location $root   # .cargo\config.toml is picked up from the current folder
try {
    cargo build --release -p menu-mouse
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed.' }
} finally { Pop-Location }

$built = Join-Path $root 'target\i686-pc-windows-msvc\release\menu_mouse.dll'
$out = Join-Path $OutDir 'System\scripts'
New-Item -ItemType Directory -Force $out | Out-Null
Copy-Item $built (Join-Path $out 'MenuMouse.asi')
Copy-Item (Join-Path $PSScriptRoot 'MenuMouse.ini') $out
Copy-Item (Join-Path $PSScriptRoot 'README.txt') (Join-Path $OutDir 'menumouse-README.txt')
Copy-Item (Join-Path $PSScriptRoot 'THIRD-PARTY.txt') (Join-Path $OutDir 'menumouse-THIRD-PARTY.txt')
