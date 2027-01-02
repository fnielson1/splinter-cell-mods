# Starts two copies of the game on this PC and takes both into a co-op mission:
# the first hosts, the second joins. Writes their process ids. Every step waits
# for what it clicks, and says what was on screen when it is not there.
#
#   .\tools\start-coop.ps1
#   .\tools\start-coop.ps1 -Mission 'SEOUL 3'
#   .\tools\start-coop.ps1 -Background    leaves the focus and the mouse alone
#   .\tools\start-coop.ps1 -Background -JoinNormal   the same, but the joiner can be played
#   .\tools\start-coop.ps1 -Ping 60-200   a connection with a wandering ping
#   .\tools\start-coop.ps1 -Loss 3 -Reorder 5   one that loses and shuffles packets
#
# Both copies use the current profile, and nobody else on the network may be
# hosting a game with its name.
param([string]$Mission = 'PANAMA', [switch]$Background, [switch]$JoinNormal, [string]$Ping, [int]$Loss, [int]$Reorder,
    [int]$HostShader, [int]$JoinShader)
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\GameDriver.psm1"

$ids = @(& "$PSScriptRoot\start-two.ps1" -Background:$Background -JoinNormal:$JoinNormal -Ping $Ping -Loss $Loss -Reorder $Reorder -HostShader $HostShader -JoinShader $JoinShader | Where-Object { $_ -match '^\d+$' })
$hostGame = Connect-Game -Id $ids[0]
$joinGame = Connect-Game -Id $ids[1]
try {
    foreach ($game in $hostGame, $joinGame) {
        $null = $game |
            Invoke-GameClick -Text COOP -Screen P_MenuGameType |
            Invoke-GameClick -Text LAN -Screen P_OfflineOnline
    }

    $null = $hostGame |
        Invoke-GameClick -Text 'CREATE GAME' -Screen P_MenuCoop |
        Invoke-GameClick -Text MISSION -Screen P_MenuRoomCreateLan |
        Invoke-GameClick -Text $Mission -Screen P_OptionPopup |
        Wait-GameState -NoScreen P_OptionPopup
    $null = Wait-GameControl $hostGame -Text MISSION -Value $Mission -Screen P_MenuRoomCreateLan
    $null = $hostGame | Invoke-GameClick -Text 'CREATE GAME' -Type button -Screen P_MenuRoomCreateLan
    $room = (Wait-GameControl $hostGame -Name L_SessionName_Val -Screen P_LobbyLan).text

    $null = $joinGame |
        Invoke-GameClick -Text 'JOIN GAME' -Screen P_MenuCoop |
        Invoke-GameClick -Text $room -Type item -Screen P_MenuRoomListLan |
        Invoke-GameClick -Name B_Join -Screen P_MenuRoomListLan |
        Invoke-GameClick -Name B_ReadyLaunch -Text READY -Screen P_LobbyLan

    $null = $hostGame | Invoke-GameClick -Name B_ReadyLaunch -Text LAUNCH -Screen P_LobbyLan
    foreach ($game in $hostGame, $joinGame) { $null = $game | Wait-GameState -InMission -Seconds 120 }
} finally {
    Disconnect-Game $hostGame
    Disconnect-Game $joinGame
}
$ids
