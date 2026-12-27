# Drives a running copy of the game from outside, through SplinterAPI's remote
# control: find a control by what the player sees, wait for it, act on it. The
# waiting and clicking are SplinterAPI's own, the same that mods get.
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
        # a reply is one line, with another character where a message had more
        if ($reply) { $reply = $reply.Replace([string][char]31, "`n") }
        if ($reply -notmatch '^ok') { throw "$($Line.Replace("`t", ' ')) -> $(if ($reply) { $reply } else { 'the game has gone' })" }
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

# The controls that match now, none or many. Text is compared ignoring case.
function Find-GameControl {
    [CmdletBinding()]
    param([Parameter(Mandatory, ValueFromPipeline)]$Game, [string]$Text, [string]$Name, [string]$Type, [string]$Screen)
    process {
        (Get-GameTree $Game).controls | Where-Object {
            (-not $Text -or $_.text -eq $Text) -and (-not $Name -or $_.name -eq $Name) -and
            (-not $Type -or $_.type -eq $Type) -and (-not $Screen -or $_.screen -eq $Screen)
        }
    }
}

function Format-GameQuery($Text, $Name, $Type, $Screen, $Value) {
    if (-not $Text -and -not $Name -and -not $Type) { throw 'Say which control: -Text, -Name or -Type.' }
    $fields = @(
        if ($Text) { "text=$Text" }
        if ($Name) { "name=$Name" }
        if ($Type) { "type=$Type" }
        if ($Screen) { "screen=$Screen" }
        if ($Value) { "value=$Value" }
    )
    $fields -join "`t"
}

# Waits for exactly one usable control and returns it.
function Wait-GameControl {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory, ValueFromPipeline)]$Game, [string]$Text, [string]$Name, [string]$Type, [string]$Screen,
        [string]$Value, [int]$Seconds = 30
    )
    process {
        $query = Format-GameQuery $Text $Name $Type $Screen $Value
        Send-GameCommand $Game "waitfor $($Seconds * 1000)`t$query" | ConvertFrom-Json
    }
}

# Waits for the control and clicks it with the mouse, as a player would.
function Invoke-GameClick {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory, ValueFromPipeline)]$Game, [string]$Text, [string]$Name, [string]$Type, [string]$Screen,
        [string]$Value, [int]$Seconds = 30
    )
    process {
        $query = Format-GameQuery $Text $Name $Type $Screen $Value
        $null = Send-GameCommand $Game "click $($Seconds * 1000)`t$query"
        $Game
    }
}

# Waits for the control, scrolls until it is in view and returns it.
function Show-GameControl {
    [CmdletBinding()]
    param(
        [Parameter(Mandatory, ValueFromPipeline)]$Game, [string]$Text, [string]$Name, [string]$Type, [string]$Screen,
        [string]$Value, [int]$Seconds = 30
    )
    process {
        $query = Format-GameQuery $Text $Name $Type $Screen $Value
        Send-GameCommand $Game "scrollto $($Seconds * 1000)`t$query" | ConvertFrom-Json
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
            if ($Screen) { "open=$Screen" }
            if ($NoScreen) { "closed=$NoScreen" }
            if ($InMission) { 'mission=1' }
            if ($OutOfMission) { 'mission=0' }
        )
        if (-not $wanted) { throw 'Say what to wait for.' }
        foreach ($state in $wanted) { $null = Send-GameCommand $Game "waitfor $($Seconds * 1000)`t$state" }
        $Game
    }
}

Export-ModuleMember -Function Connect-Game, Disconnect-Game, Send-GameCommand, Send-GameKey, Get-GameTree,
    Find-GameControl, Wait-GameControl, Show-GameControl, Invoke-GameClick, Wait-GameState
