# Builds the downloads into dist\, one zip for each part, named after the part and
# its version in Cargo.toml. Each part's folder has its own build.ps1.
#   .\build.ps1                          every part
#   .\build.ps1 -Part menumouse          one part
#   .\build.ps1 -Tag menumouse-v1.1.0    the part a release tag names; fails when
#                                        the tag's version is not the part's own
param([string]$Part, [string]$Tag)
$ErrorActionPreference = 'Stop'

$parts = [ordered]@{
    splinterapi = @{ Folder = 'splinter-api'; Name = 'SplinterAPI' }
    ipoverlay   = @{ Folder = 'ip-overlay';   Name = 'IPOverlay' }
    menumouse   = @{ Folder = 'menu-mouse';   Name = 'MenuMouse' }
    cheats      = @{ Folder = 'cheats';       Name = 'Cheats' }
    hdtextures  = @{ Folder = 'hd-textures';  Name = 'HDTextures' }
    audiofollow = @{ Folder = 'audio-follow'; Name = 'AudioFollow' }
    leveleditor = @{ Folder = 'level-editor'; Name = 'LevelEditor' }
    solocoop    = @{ Folder = 'solo-coop';    Name = 'SoloCoop' }
}

function Get-PartVersion([string]$key) {
    $manifest = Join-Path $PSScriptRoot "$($parts[$key].Folder)\Cargo.toml"
    $line = Select-String -Path $manifest -Pattern '^version\s*=\s*"([^"]+)"' | Select-Object -First 1
    if (-not $line) { throw "No version in $manifest" }
    $line.Matches[0].Groups[1].Value
}

if ($Tag) {
    if ($Tag -notmatch '^([a-z]+)-v(.+)$' -or -not $parts.Contains($Matches[1])) {
        throw "The tag $Tag is not <part>-v<version>, with part one of: $($parts.Keys -join ', ')"
    }
    $Part = $Matches[1]
    $tagged = $Matches[2]
    $version = Get-PartVersion $Part
    if ($tagged -ne $version) { throw "The tag $Tag does not match ${Part}'s version $version in its Cargo.toml" }
}
if ($Part -and -not $parts.Contains($Part)) { throw "No part $Part. The parts are: $($parts.Keys -join ', ')" }

$dist = Join-Path $PSScriptRoot 'dist'
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }

foreach ($key in $(if ($Part) { $Part } else { $parts.Keys })) {
    $name = $parts[$key].Name
    Write-Host "== $name"
    $out = Join-Path $dist $key   # laid out like the game folder
    & (Join-Path $PSScriptRoot "$($parts[$key].Folder)\build.ps1") -OutDir $out
    $zip = Join-Path $dist "$name-$(Get-PartVersion $key).zip"
    Compress-Archive -Path (Join-Path $out '*') -DestinationPath $zip
    Write-Host "-> $zip"
}
