# Drives a running copy of the game through SplinterAPI's remote control the way
# browser tests drive a page: find a control by what the player sees, wait for it,
# act on it, and say what was on screen when it is not there.
#
#   Import-Module .\tools\GameDriver.psm1
#   $game = Connect-Game -Id 1234
#   $game | Invoke-GameClick -Text COOP
#   $game | Send-GameKey enter
#   $game | Wait-GameState -InMission
$ErrorActionPreference = 'Stop'

# Connects to a copy. The connection is one line out, one line back; -Transport
# replaces it, for tests.
function Connect-Game {
    [CmdletBinding()]
    param([int]$Id, [scriptblock]$Transport)
    if (-not $Transport) {
        $pipe = [IO.Pipes.NamedPipeClientStream]::new('.', "SplinterAPI-$Id", [IO.Pipes.PipeDirection]::InOut)
        $pipe.Connect(3000)
        $writer = [IO.StreamWriter]::new($pipe, [Text.UTF8Encoding]::new($false))
        $writer.AutoFlush = $true
        $reader = [IO.StreamReader]::new($pipe, [Text.UTF8Encoding]::new($false))
        $Transport = { param($line) $writer.WriteLine($line); $reader.ReadLine() }.GetNewClosure()
    }
    [pscustomobject]@{ Id = $Id; Transport = $Transport; Pipe = $pipe }
}

function Disconnect-Game {
    [CmdletBinding()]
    param([Parameter(Mandatory, ValueFromPipeline)]$Game)
    process { if ($Game.Pipe) { $Game.Pipe.Dispose() } }
}

function Send-GameCommand {
    [CmdletBinding()]
    param([Parameter(Mandatory, Position = 0, ValueFromPipeline)]$Game, [Parameter(Mandatory, Position = 1)][string]$Line)
    process {
        $reply = & $Game.Transport $Line
        if ($reply -notmatch '^ok') { throw "$Line -> $(if ($reply) { $reply } else { 'the game has gone' })" }
        if ($reply.Length -gt 3) { $reply.Substring(3) }
    }
}

function Send-GameKey {
    [CmdletBinding()]
    param([Parameter(Mandatory, ValueFromPipeline)]$Game, [Parameter(Mandatory, Position = 0)][string]$Key, [int]$Milliseconds = 100)
    process { $null = Send-GameCommand $Game "tap $Key $Milliseconds"; $Game }
}

# The screens, the co-op frame (0 outside a mission) and the controls.
function Get-GameTree {
    [CmdletBinding()]
    param([Parameter(Mandatory, ValueFromPipeline)]$Game)
    process { Send-GameCommand $Game 'tree' | ConvertFrom-Json }
}

function Select-GameControl($Tree, $Text, $Name, $Type, $Screen, $Value) {
    $Tree.controls | Where-Object {
        (-not $Text -or $_.text -eq $Text) -and (-not $Name -or $_.name -eq $Name) -and
        (-not $Type -or $_.type -eq $Type) -and (-not $Screen -or $_.screen -eq $Screen) -and
        (-not $Value -or $_.value -eq $Value)
    }
}

function Format-GameControl($Control) {
    $state = @(if ($Control.focused) { 'focused' }; if (-not $Control.enabled) { 'disabled' }) -join ', '
    "  $($Control.screen) $($Control.type) '$($Control.text)'$(if ($Control.value) { " = '$($Control.value)'" }) $($Control.name) $state".TrimEnd()
}

function Format-GameTree($Tree) {
    if (-not $Tree) { return 'the game never answered' }
    $screens = if ($Tree.screens) { $Tree.screens -join ', ' } else { 'none' }
    @("screens: $screens; co-op frame $($Tree.coopFrame)") + @($Tree.controls | ForEach-Object { Format-GameControl $_ }) -join "`n"
}

function Format-GameQuery($Text, $Name, $Type, $Screen) {
    $parts = @(
        if ($Type) { $Type } else { 'control' }
        if ($Text) { "'$Text'" }
        if ($Name) { "named $Name" }
        if ($Screen) { "on $Screen" }
    )
    $parts -join ' '
}

# The controls that match now, none or many. Text is compared ignoring case.
function Find-GameControl {
    [CmdletBinding()]
    param([Parameter(Mandatory, ValueFromPipeline)]$Game, [string]$Text, [string]$Name, [string]$Type, [string]$Screen)
    process { Select-GameControl (Get-GameTree $Game) $Text $Name $Type $Screen }
}

# Reads the tree until $Test returns something, which is then returned.
function Wait-GameTree($Game, [scriptblock]$Test, [string]$Wanted, [int]$Seconds) {
    $end = [DateTime]::UtcNow.AddSeconds($Seconds)
    $tree = $null
    while ($true) {
        $tree = Get-GameTree $Game
        $found = & $Test $tree
        if ($found) { return $found }
        if ([DateTime]::UtcNow -ge $end) { throw "waited $Seconds s for $Wanted`n$(Format-GameTree $tree)" }
        Start-Sleep -Milliseconds 200
    }
}

# Waits for exactly one usable control and returns it. One that is still moving,
# as on a screen sliding in, is not usable yet.
function Wait-GameControl {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory, ValueFromPipeline)]$Game, [string]$Text, [string]$Name, [string]$Type, [string]$Screen,
        [string]$Value, [int]$Seconds = 30
    )
    process {
        if (-not $Text -and -not $Name -and -not $Type) { throw 'Say which control: -Text, -Name or -Type.' }
        $wanted = Format-GameQuery $Text $Name $Type $Screen
        if ($Value) { $wanted += " set to '$Value'" }
        $seen = @{ place = $null }
        Wait-GameTree $Game {
            param($tree)
            $matched = @(Select-GameControl $tree $Text $Name $Type $Screen $Value)
            # waiting does not make two controls into one
            if ($matched.Count -gt 1) {
                throw "$wanted matches $($matched.Count) controls`n$(@($matched | ForEach-Object { Format-GameControl $_ }) -join "`n")"
            }
            # a screen on its way in has its controls in the corner
            if ($matched.Count -eq 0 -or -not $matched[0].enabled -or -not ($matched[0].x -or $matched[0].y)) {
                $seen.place = $null
                return
            }
            $place = "$($matched[0].screen) $($matched[0].x) $($matched[0].y)"
            if ($seen.place -eq $place) { return $matched[0] }
            $seen.place = $place
        } "a usable $wanted" $Seconds
    }
}

function Get-GameCursor($Game) {
    if ((Send-GameCommand $Game 'status') -notmatch 'cursor (\d+),(\d+)') { throw 'This version of the mod does not say where the cursor is.' }
    [int]$Matches[1], [int]$Matches[2]
}

# Moves the menu cursor to a place on the 640x480 page. A movement does not move
# the cursor by as much, so this looks where it got to and moves again.
function Move-GameCursor($Game, [int]$X, [int]$Y) {
    $gain = 1.0, 1.0
    for ($try = 0; $try -lt 25; $try++) {
        $at = Get-GameCursor $Game
        $left = ($X - $at[0]), ($Y - $at[1])
        if ([Math]::Abs($left[0]) -le 4 -and [Math]::Abs($left[1]) -le 4) { return }
        $by = 0, 1 | ForEach-Object { [int][Math]::Round($left[$_] / $gain[$_]) }
        $null = Send-GameCommand $Game "move $($by[0]) $($by[1]) 50"
        $null = Send-GameCommand $Game 'wait 60'
        # how far a movement really goes, from what this one did
        $now = Get-GameCursor $Game
        foreach ($axis in 0, 1) {
            if ([Math]::Abs($by[$axis]) -ge 20 -and $now[$axis] -ne $at[$axis]) {
                $gain[$axis] = [Math]::Max(0.2, [Math]::Min(5.0, ($now[$axis] - $at[$axis]) / $by[$axis]))
            }
        }
    }
    throw "the cursor would not go to $X,$Y; it is at $((Get-GameCursor $Game) -join ',')"
}

# Waits for the control and clicks it with the mouse, as a player would.
function Invoke-GameClick {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory, ValueFromPipeline)]$Game, [string]$Text, [string]$Name, [string]$Type, [string]$Screen,
        [string]$Value, [int]$Seconds = 30
    )
    process {
        $control = Wait-GameControl $Game -Text $Text -Name $Name -Type $Type -Screen $Screen -Value $Value -Seconds $Seconds
        # a little way in from the top left corner
        Move-GameCursor $Game ($control.x + 12) ($control.y + 7)
        $null = Send-GameCommand $Game 'tap mouse1 100'
        $Game
    }
}

# Waits for a screen to be open or gone, or for a co-op mission to run or end.
function Wait-GameState {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory, ValueFromPipeline)]$Game, [string]$Screen, [string]$NoScreen, [switch]$InMission,
        [switch]$OutOfMission, [int]$Seconds = 60
    )
    process {
        $wanted = @(
            if ($Screen) { "the screen $Screen" }
            if ($NoScreen) { "the screen $NoScreen to close" }
            if ($InMission) { 'a co-op mission' }
            if ($OutOfMission) { 'the co-op mission to end' }
        ) -join ' and '
        if (-not $wanted) { throw 'Say what to wait for.' }
        $null = Wait-GameTree $Game {
            param($tree)
            (-not $Screen -or $tree.screens -contains $Screen) -and
            (-not $NoScreen -or $tree.screens -notcontains $NoScreen) -and
            (-not $InMission -or $tree.coopFrame -gt 0) -and
            (-not $OutOfMission -or $tree.coopFrame -eq 0)
        } $wanted $Seconds
        $Game
    }
}

Export-ModuleMember -Function Connect-Game, Disconnect-Game, Send-GameCommand, Send-GameKey, Get-GameTree,
    Find-GameControl, Wait-GameControl, Invoke-GameClick, Wait-GameState
