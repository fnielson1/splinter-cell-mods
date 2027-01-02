# Starts two copies of the game side by side on this PC, for driving with
# remote.ps1. The Widescreen Fix is set to a small window for the launch only.
# With -Background the copies do not take the focus or the mouse, so that the PC
# can be used meanwhile (needs SplinterAPI 1.24.3).
# With -Ping the copies are as far apart as two players: -Ping 200, or a range
# such as -Ping 60-200. -Loss 3 drops 3 packets in a hundred, and -Reorder 5
# delivers 5 in a hundred out of order. Needs a SplinterAPI built with src/ping.rs.
param(
    [string]$Game = "${env:ProgramFiles(x86)}\Steam\steamapps\common\Splintercell Chaos Theory",
    [switch]$Background,
    # with -Background, leave the second copy a normal window to play in
    [switch]$JoinNormal,
    # a round trip between the copies in ms, or a range it wanders in: 200, 60-200
    [ValidatePattern('^(\d+(-\d+)?)?$')]
    [string]$Ping,
    # packets in a hundred that are lost, and that arrive out of order
    [ValidateRange(0, 100)][int]$Loss,
    [ValidateRange(0, 100)][int]$Reorder,
    # the ShaderModel of the first and of the second copy, 1 or 3; the game's own
    # setting when left out
    [ValidateSet(0, 1, 3)][int]$HostShader,
    [ValidateSet(0, 1, 3)][int]$JoinShader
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
$pingBefore = $env:SPLINTERAPI_PING
$env:SPLINTERAPI_PING = $Ping
$lossBefore = $env:SPLINTERAPI_LOSS
$env:SPLINTERAPI_LOSS = "$Loss"
$reorderBefore = $env:SPLINTERAPI_REORDER
$env:SPLINTERAPI_REORDER = "$Reorder"

$original = [IO.File]::ReadAllBytes($ini)
$settings = Join-Path $env:ProgramData "Ubisoft\Tom Clancy's Splinter Cell Chaos Theory\SplinterCell3.ini"
$settingsBefore = [IO.File]::ReadAllBytes($settings)
# each copy reads the settings as it starts
function Set-Shader($model) {
    if (-not $model) { return }
    $text = [IO.File]::ReadAllText($settings)
    if ($text -notmatch '(?m)^ShaderModel=') { throw "$settings has no ShaderModel setting." }
    [IO.File]::WriteAllText($settings, [regex]::Replace($text, '(?m)^(ShaderModel=)\d+', "`${1}$model"))
}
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

    Set-Shader $HostShader
    $first = Start-Process (Join-Path $system 'splintercell3.exe') -WorkingDirectory $system -PassThru
    Wait-Menu $first
    python -I (Join-Path $PSScriptRoot 'close-mutex.py') $first.Id
    if ($LASTEXITCODE -ne 0) { throw 'Could not make room for a second copy.' }
    Set-Shader $JoinShader
    if ($JoinNormal) { $env:SPLINTERAPI_BACKGROUND = $before }
    $second = Start-Process (Join-Path $system 'splintercell3.exe') -WorkingDirectory $system -PassThru
    Wait-Menu $second
} finally {
    [IO.File]::WriteAllBytes($ini, $original)
    [IO.File]::WriteAllBytes($settings, $settingsBefore)
    $env:SPLINTERAPI_BACKGROUND = $before
    $env:SPLINTERAPI_PING = $pingBefore
    $env:SPLINTERAPI_LOSS = $lossBefore
    $env:SPLINTERAPI_REORDER = $reorderBefore
}

$x = 0
foreach ($copy in $first, $second) {
    $copy.Refresh()
    # keep the size and order, only move, and do not activate
    [void][Win]::SetWindowPos($copy.MainWindowHandle, [IntPtr]::Zero, $x, 0, 0, 0, 0x15)
    $x += 958
    "$($copy.Id)"
}
