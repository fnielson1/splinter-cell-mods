# Checks GameDriver.psm1 against made-up replies, without the game.
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\GameDriver.psm1" -Force

function Control($type, $text, [bool]$enabled = $true, $y = 100) {
    @{ screen = 'P_MenuSolo'; type = $type; text = $text; name = ''; focused = $false; enabled = $enabled; x = 10; y = $y }
}
# a game that gives each reply in turn, then the last one again
function FakeGame([object[][]]$trees) {
    $state = @{ next = 0; sent = [Collections.Generic.List[string]]::new() }
    $replies = $trees | ForEach-Object { 'ok ' + (@{ screens = @('P_MenuSolo'); coopFrame = 0; controls = @($_) } | ConvertTo-Json -Compress -Depth 4) }
    $game = Connect-Game -Transport {
        param($line)
        $state.sent.Add($line)
        if ($line -ne 'tree') { return 'ok' }
        $reply = @($replies)[[Math]::Min($state.next, @($replies).Count - 1)]
        $state.next++
        $reply
    }.GetNewClosure()
    $game | Add-Member Sent $state.sent -PassThru
}
function Check($what, [bool]$passed) { if (-not $passed) { throw "failed: $what" }; "ok: $what" }
function Failure([scriptblock]$action) { try { & $action | Out-Null; '' } catch { "$_" } }

$menu = , @((Control button 'COOP'), (Control label 'LAUNCH'), (Control button 'LAUNCH' $true 200))
Check 'text ignores case' (@(Find-GameControl (FakeGame $menu) -Text coop).Count -eq 1)
Check 'type narrows' ((Wait-GameControl (FakeGame $menu) -Text LAUNCH -Type button).y -eq 200)
$two = Failure { Wait-GameControl (FakeGame $menu) -Text LAUNCH }
Check 'two matches are named' ($two -match 'matches 2 controls' -and $two -match 'label' -and $two -match 'button')

$slow = @((, (Control label 'Loading')), (, (Control button 'PLAY' $true 50)), (, (Control button 'PLAY' $true 80)), (, (Control button 'PLAY' $true 80)))
$game = FakeGame @(@((Control label 'Loading')), @((Control button 'PLAY' $true 50)), @((Control button 'PLAY' $true 80)), @((Control button 'PLAY' $true 80)))
Check 'waits until it is there and still' ((Wait-GameControl $game -Text PLAY).y -eq 80 -and $game.Sent.Count -eq 4)

$missing = Failure { Wait-GameControl (FakeGame $menu) -Text QUIT -Seconds 1 }
Check 'a timeout says what was on screen' ($missing -match "waited 1 s for a usable control 'QUIT'" -and $missing -match 'P_MenuSolo' -and $missing -match "button 'COOP'")
$disabled = Failure { Wait-GameControl (FakeGame (, @((Control button 'GO' $false)))) -Text GO -Seconds 1 }
Check 'a disabled control is not usable' ($disabled -match 'disabled')
Check 'a screen is waited for' ($null -ne (Wait-GameState (FakeGame $menu) -Screen P_MenuSolo))
$none = Failure { Wait-GameState (FakeGame $menu) -InMission -Seconds 1 }
Check 'a mission is waited for' ($none -match 'a co-op mission')
