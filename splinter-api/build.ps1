# Builds SplinterAPI, the mod the others need, and lays it out like the game
# folder, so installing is copying the contents of OutDir over it. The ASI loader
# goes with it, since every mod needs both.
param([string]$OutDir = (Join-Path $PSScriptRoot '..\dist\splinter-api'))
$ErrorActionPreference = 'Stop'

$root = Split-Path $PSScriptRoot
Push-Location $root   # .cargo\config.toml is picked up from the current folder
try {
    cargo build --release -p splinter-api
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed.' }
} finally { Pop-Location }

$built = Join-Path $root 'target\i686-pc-windows-msvc\release\splinter_api.dll'
foreach ($folder in 'System\scripts', 'Versus\System\scripts') {   # co-op and single player, Versus
    $out = Join-Path $OutDir $folder
    New-Item -ItemType Directory -Force $out | Out-Null
    Copy-Item $built (Join-Path $out 'SplinterAPI.asi')
}
Copy-Item (Join-Path $PSScriptRoot 'THIRD-PARTY.txt') (Join-Path $OutDir 'splinterapi-THIRD-PARTY.txt')
Copy-Item (Join-Path $PSScriptRoot 'README.txt') (Join-Path $OutDir 'splinterapi-README.txt')
& (Join-Path $root 'asi-loader\build.ps1') -OutDir $OutDir
