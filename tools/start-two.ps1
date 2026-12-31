# Starts two copies of the game side by side on this PC, for driving with
# remote.ps1. The Widescreen Fix is set to a small window for the launch only.
# With -Background the copies do not take the focus or the mouse, so that the PC
# can be used meanwhile (needs SplinterAPI 1.24.3).
param(
    [string]$Game = "${env:ProgramFiles(x86)}\Steam\steamapps\common\Splintercell Chaos Theory",
    [switch]$Background
)
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\GameDriver.psm1"

$system = Join-Path $Game 'System'
$ini = Join-Path $system 'scripts\SplinterCellChaosTheory.WidescreenFix.ini'
if (Get-Process splintercell3 -ErrorAction SilentlyContinue) { throw 'The game is already running.' }
if (-not (Test-Path $ini)) { throw 'The Widescreen Fix is needed for windowed mode.' }

Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Win {
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
}
'@
[void][Win]::SetProcessDPIAware()

# the copies started from here inherit this; SplinterAPI reads it
$before = $env:SPLINTERAPI_BACKGROUND
if ($Background) { $env:SPLINTERAPI_BACKGROUND = '1' }

$original = [IO.File]::ReadAllBytes($ini)
try {
    $text = [IO.File]::ReadAllText($ini)
    $wanted = @{ ResX = 960; ResY = 600; ForceWindowedMode = 1; CenterWindow = 0; ForceWindowStyle = 2; DoNotNotifyOnTaskSwitch = 1 }
    foreach ($setting in $wanted.GetEnumerator()) {
        if ($text -notmatch "(?m)^$($setting.Key)\s*=") { throw "$ini has no $($setting.Key) setting." }
        $text = [regex]::Replace($text, "(?m)^($($setting.Key)\s*=\s*)\d+", "`${1}$($setting.Value)")
    }
    [IO.File]::WriteAllText($ini, $text)

    # until a copy shows its first menu
    function Wait-Menu($copy) {
        $end = [DateTime]::UtcNow.AddSeconds(120)
        while ($true) {
            if ($copy.HasExited) { throw 'The game has closed.' }
            try {
                $game = Connect-Game -Id $copy.Id
                try { $null = Wait-GameState $game -Screen P_MenuGameType -Seconds 1; return } finally { Disconnect-Game $game }
            } catch {
                if ([DateTime]::UtcNow -ge $end) { throw "The game did not reach its menu: $_" }
                Start-Sleep -Milliseconds 500
            }
        }
    }

    $first = Start-Process (Join-Path $system 'splintercell3.exe') -WorkingDirectory $system -PassThru
    Wait-Menu $first
    python -I (Join-Path $PSScriptRoot 'close-mutex.py') $first.Id
    if ($LASTEXITCODE -ne 0) { throw 'Could not make room for a second copy.' }
    $second = Start-Process (Join-Path $system 'splintercell3.exe') -WorkingDirectory $system -PassThru
    Wait-Menu $second
} finally {
    [IO.File]::WriteAllBytes($ini, $original)
    $env:SPLINTERAPI_BACKGROUND = $before
}

$x = 0
foreach ($copy in $first, $second) {
    $copy.Refresh()
    # keep the size and order, only move, and do not activate
    [void][Win]::SetWindowPos($copy.MainWindowHandle, [IntPtr]::Zero, $x, 0, 0, 0, 0x15)
    $x += 958
    "$($copy.Id)"
}
