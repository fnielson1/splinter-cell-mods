# Builds every mod into dist\ and zips them into one download. Each mod folder
# has its own build.ps1.
#   .\build.ps1
$ErrorActionPreference = 'Stop'
$dist = Join-Path $PSScriptRoot 'dist'
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }

# The zip is laid out like the game folder, so all mods are merged into it.
$staging = Join-Path $dist 'staging'
New-Item -ItemType Directory -Force $staging | Out-Null

foreach ($script in Get-ChildItem $PSScriptRoot -Directory | ForEach-Object { Join-Path $_.FullName 'build.ps1' } | Where-Object { Test-Path $_ }) {
    $name = Split-Path (Split-Path $script) -Leaf
    Write-Host "== $name"
    $out = Join-Path $dist $name
    & $script -OutDir $out
    foreach ($file in Get-ChildItem $out -Recurse -File) {
        $target = Join-Path $staging $file.FullName.Substring($out.Length + 1)
        if (Test-Path $target) { throw "Two mods provide the same file: $target" }
        New-Item -ItemType Directory -Force (Split-Path $target) | Out-Null
        Copy-Item $file.FullName $target
    }
}

$install = Join-Path $PSScriptRoot 'INSTALL.txt'
Copy-Item $install $dist
Copy-Item $install $staging
$zip = Join-Path $dist 'splinter-cell-mods.zip'
Compress-Archive -Path (Join-Path $staging '*') -DestinationPath $zip
Remove-Item $staging -Recurse -Force
Write-Host "-> $zip"
