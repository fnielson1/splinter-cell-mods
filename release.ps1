# Publishes the zip that `build.ps1 -Tag` made as the release for that tag. Run by
# the release workflow. -NotesOnly prints the notes and publishes nothing.
param([Parameter(Mandatory)][string]$Tag, [switch]$NotesOnly)
$ErrorActionPreference = 'Stop'

$part, $version = $Tag -split '-v', 2
# what goes into each part, and so what its notes list changes to
$info = @{
    splinterapi = @{ Name = 'SplinterAPI'; Folder = 'splinter-api'; Paths = 'splinter-api', 'splinter-api-sdk', 'asi-loader' }
    ipoverlay   = @{ Name = 'IPOverlay';   Folder = 'ip-overlay';   Paths = 'ip-overlay', 'splinter-api-sdk' }
    menumouse   = @{ Name = 'MenuMouse';   Folder = 'menu-mouse';   Paths = 'menu-mouse', 'splinter-api-sdk' }
    cheats      = @{ Name = 'Cheats';      Folder = 'cheats';       Paths = 'cheats', 'splinter-api-sdk' }
    hdtextures  = @{ Name = 'HDTextures';  Folder = 'hd-textures';  Paths = 'hd-textures', 'splinter-api-sdk' }
    audiofollow = @{ Name = 'AudioFollow'; Folder = 'audio-follow'; Paths = 'audio-follow', 'splinter-api-sdk' }
    leveleditor = @{ Name = 'LevelEditor'; Folder = 'level-editor'; Paths = 'level-editor', 'splinter-api-sdk' }
    solocoop    = @{ Name = 'SoloCoop';    Folder = 'solo-coop';    Paths = 'solo-coop', 'splinter-api-sdk' }
}[$part]
if (-not $info) { throw "No part for the tag $Tag" }

Set-Location $PSScriptRoot
$previous = git tag --list "$part-v*" --sort=-v:refname | Where-Object { $_ -ne $Tag } | Select-Object -First 1
$notes = @()
if ($previous) {
    $notes += "## Changes since $previous", ''
    $notes += git log --no-merges '--format=- %s' "$previous..HEAD" -- $info.Paths
    $notes += ''
}
# the part's README says how to install it and which SplinterAPI it needs
$notes += '```text'
$notes += Get-Content (Join-Path $info.Folder 'README.txt') -Encoding UTF8
$notes += '```'
# GitHub lists every part's releases together; the README's links search for this
# word to show one part's
$notes += '', "Search word: mod$part"

if ($NotesOnly) { return $notes }

$file = Join-Path $PSScriptRoot 'dist\release-notes.md'
$notes | Set-Content $file -Encoding UTF8
# everyone needs SplinterAPI, so it is the one marked Latest
$latest = if ($part -eq 'splinterapi') { '--latest' } else { '--latest=false' }
gh release create $Tag "dist\$($info.Name)-$version.zip" --verify-tag --title "$($info.Name) $version" --notes-file $file $latest
if ($LASTEXITCODE -ne 0) { throw 'gh release create failed.' }
