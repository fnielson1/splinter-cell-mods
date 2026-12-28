# Lets the game use more than 2 GB of memory, which large texture packs need, by
# setting the "large address aware" flag in splintercell3.exe. The file as it was
# is kept next to it. Close the game first. -Undo clears the flag again.
# Verifying the game's files in Steam also undoes it.
param(
    [string]$Game = "${env:ProgramFiles(x86)}\Steam\steamapps\common\Splintercell Chaos Theory",
    [switch]$Undo
)
$ErrorActionPreference = 'Stop'

$exe = Join-Path $Game 'System\splintercell3.exe'
if (-not (Test-Path $exe)) { throw "No game at $Game. Say where it is with -Game." }
$bytes = [IO.File]::ReadAllBytes($exe)
$at = [BitConverter]::ToInt32($bytes, 0x3c) + 22   # the PE header's Characteristics
$set = ($bytes[$at] -band 0x20) -ne 0
if ($set -ne [bool]$Undo) { 'Nothing to change.'; return }
if (-not $Undo -and -not (Test-Path "$exe.before-laa")) { Copy-Item $exe "$exe.before-laa" }
$bytes[$at] = $bytes[$at] -bxor 0x20
[IO.File]::WriteAllBytes($exe, $bytes)
if ($Undo) { 'The game is limited to 2 GB again.' } else { 'The game can now use up to 4 GB.' }
