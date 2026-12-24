# Builds the 32-bit DLLs and lays them out like the game folder, so installing
# is copying the contents of OutDir over it. Needs Rust with the
# i686-pc-windows-msvc target, and Visual Studio's C++ tools for the linker.
param([string]$OutDir = (Join-Path $PSScriptRoot '..\dist\ip-overlay'))
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot
Push-Location $root   # .cargo\config.toml is picked up from the current folder
try {
    cargo build --release -p ip-overlay-d3d9 -p ip-overlay-d3d8
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed.' }
} finally { Pop-Location }

$built = Join-Path $root 'target\i686-pc-windows-msvc\release'
$targets = @(
    @{ Dll = 'd3d9.dll'; Folder = 'System' }         # co-op / single player
    @{ Dll = 'd3d8.dll'; Folder = 'Versus\System' }  # versus
)
foreach ($t in $targets) {
    $out = Join-Path $OutDir $t.Folder
    New-Item -ItemType Directory -Force $out | Out-Null
    Copy-Item (Join-Path $built $t.Dll), (Join-Path $PSScriptRoot 'ipoverlay.ini') $out
}
Copy-Item (Join-Path $PSScriptRoot 'README.txt') (Join-Path $OutDir 'ipoverlay-README.txt')
Copy-Item (Join-Path $PSScriptRoot 'THIRD-PARTY.txt') (Join-Path $OutDir 'ipoverlay-THIRD-PARTY.txt')
