# Builds every mod into dist\. Each mod folder has its own build.ps1.
#   .\build.ps1
$ErrorActionPreference = 'Stop'
$dist = Join-Path $PSScriptRoot 'dist'
if (Test-Path $dist) { Remove-Item $dist -Recurse -Force }

foreach ($script in Get-ChildItem $PSScriptRoot -Directory | ForEach-Object { Join-Path $_.FullName 'build.ps1' } | Where-Object { Test-Path $_ }) {
    $name = Split-Path (Split-Path $script) -Leaf
    Write-Host "== $name"
    & $script -OutDir (Join-Path $dist $name)
    $zip = Join-Path $dist "$name.zip"
    Compress-Archive -Path (Join-Path $dist "$name\*") -DestinationPath $zip
    Write-Host "-> $zip"
}
