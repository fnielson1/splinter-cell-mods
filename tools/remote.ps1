# Drives a running copy of the game through SplinterAPI's remote control, which
# is on unless System\scripts\SplinterAPI.ini has [remote] enabled=0.
#
#   .\tools\remote.ps1                              lists the copies
#   .\tools\remote.ps1 -Id 1234 'tap w 1000'        sends commands, in order
#   .\tools\remote.ps1 -Id 1234 'shot menu.png'     saves a screenshot
#
# Commands: status, tree (the screen as JSON, sliders with value, min and max; see GameDriver.psm1),
# world (the players, guards, cameras and turrets as JSON, with whom each sees),
# area <id> [height [degrees [step [light]]]] (where that one sees, as [yaw, from, to] from its eye),
# light <x> <y> <z> (how lit that point is), teleport <id> <x> <y> <z> (moves a player or guard; in co-op, in both copies),
# down <key>, up <key>, tap <key> [ms],
# move <dx> <dy> [ms], wait <ms>, shot <file.png>, and to test resyncing in co-op desync total|guard|keep|stop.
# Held keys are released when this script ends.
# click, scrollto and waitfor, which take tab-separated fields, are sent by GameDriver.psm1.
# status ends in "screens <menu screens, top one last, or none> coop frame <n>",
# the frame being 0 outside a co-op mission.
[CmdletBinding(PositionalBinding = $false)]
param(
    [Parameter(Position = 0)][int]$Id,
    [Parameter(ValueFromRemainingArguments)][string[]]$Command,
    [int]$ShotWidth = 960
)
$ErrorActionPreference = 'Stop'

if (-not $Id) {
    [IO.Directory]::GetFiles('\\.\pipe\') | ForEach-Object {
        if ($_ -match 'SplinterAPI-(\d+)$') {
            $game = Get-Process -Id $Matches[1]
            '{0}  {1}  started {2:HH:mm:ss}' -f $game.Id, $game.ProcessName, $game.StartTime
        }
    }
    return
}

$pipe = [IO.Pipes.NamedPipeClientStream]::new('.', "SplinterAPI-$Id", [IO.Pipes.PipeDirection]::InOut)
$pipe.Connect(3000)
try {
    $writer = [IO.StreamWriter]::new($pipe, [Text.UTF8Encoding]::new($false))
    $writer.AutoFlush = $true
    $reader = [IO.StreamReader]::new($pipe)
    foreach ($line in $Command) {
        $png = $null
        if ($line -match '^shot\s+(.+)$') {
            $png = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($Matches[1])
            $bmp = [IO.Path]::ChangeExtension($png, '.tmp.bmp')
            $line = "shot $bmp"
        }
        $writer.WriteLine($line)
        $reply = $reader.ReadLine()
        if ($reply -notmatch '^ok') { throw "$line -> $reply" }
        if ($png) {
            Add-Type -AssemblyName System.Drawing
            $full = [Drawing.Image]::FromFile($bmp)
            $height = [int]($full.Height * $ShotWidth / $full.Width)
            $small = [Drawing.Bitmap]::new($ShotWidth, $height)
            $graphics = [Drawing.Graphics]::FromImage($small)
            $graphics.DrawImage($full, 0, 0, $ShotWidth, $height)
            $small.Save($png, [Drawing.Imaging.ImageFormat]::Png)
            $graphics.Dispose(); $small.Dispose(); $full.Dispose()
            Remove-Item $bmp
            $png
        } elseif ($reply.Length -gt 3) {
            $reply.Substring(3)
        }
    }
} finally { $pipe.Dispose() }
