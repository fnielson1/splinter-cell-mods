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
# the release before this one by version, so that old notes can be made again
$tags = @(git tag --list "$part-v*" --sort=-v:refname)
$at = [array]::IndexOf($tags, $Tag)
$previous = if ($at -lt 0) { $tags | Select-Object -First 1 } else { $tags[$at + 1] }
$end = if ($at -lt 0) { 'HEAD' } else { $Tag }

# the notes are ten lines at most
$notes = @()
if ($previous) {
    # a mod's notes list its own changes, not those to the SDK all mods share
    $own = @($info.Paths | Where-Object { $part -eq 'splinterapi' -or $_ -ne 'splinter-api-sdk' })
    [Console]::OutputEncoding = [Text.Encoding]::UTF8
    # commits that only say the new version tell a reader nothing
    $changes = @(git log --no-merges '--format=%s' "$previous..$end" -- $own | Where-Object { $_ -notmatch '^[\w -]+ \d+\.\d+\.\d+$' })
    if (-not $changes) { $changes = @('No changes of its own') }
    $shown = if ($changes.Count -gt 4) { 3 } else { $changes.Count }
    $notes += "## Changes since $previous", ''
    $notes += $changes | Select-Object -First $shown | ForEach-Object { "- $_" }
    if ($changes.Count -gt $shown) { $notes += "- and $($changes.Count - $shown) more" }
} else {
    $notes += 'First release.'
}
$first = if ($part -in 'splinterapi', 'audiofollow') { '' } else { ' after SplinterAPI' }
$readme = "https://github.com/fnielson1/splinter-cell-mods/blob/$Tag/$($info.Folder)/README.txt"
$notes += '', "Close the game and extract into the game folder$first. [More in the README]($readme)."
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
