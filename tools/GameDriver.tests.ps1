# Checks what GameDriver sends and how it reads replies, with a made-up
# connection. The waiting and clicking themselves are tested in splinter-api.
#   powershell -ExecutionPolicy Bypass -File tools\GameDriver.tests.ps1
$ErrorActionPreference = 'Stop'
Import-Module "$PSScriptRoot\GameDriver.psm1" -Force

$sent = [Collections.Generic.List[string]]::new()
$reply = @{ line = 'ok' }
$game = Connect-Game -Transport { param($line) $sent.Add($line); $reply.line }.GetNewClosure()

function Check([string]$What, [bool]$Ok) {
    if (-not $Ok) { throw "failed: $What`n$($sent -join "`n")" }
    "ok: $What"
}

$null = Invoke-GameClick $game -Text 'CREATE GAME' -Type button -Seconds 5
Check 'a click names what it wants' ($sent[-1] -eq "click 5000`ttext=CREATE GAME`ttype=button")

$reply.line = 'ok {"screen":"P_MenuSolo","type":"button","text":"PLAY","x":10,"y":20}'
Check 'a found control is given' ((Wait-GameControl $game -Name B_Play -Value ON).text -eq 'PLAY')
Check 'a wait names what it wants' ($sent[-1] -eq "waitfor 30000`tname=B_Play`tvalue=ON")

$reply.line = 'ok'
$sent.Clear()
$null = Wait-GameState $game -Screen P_LobbyLan -InMission -Seconds 2
Check 'each state is waited for' (($sent -join '|') -eq "waitfor 2000`topen=P_LobbyLan|waitfor 2000`tmission=1")

$reply.line = "error timed out$([char]31)screens: none"
$failed = try { $null = Invoke-GameClick $game -Text PLAY; '' } catch { "$_" }
Check 'a failure keeps its lines' ($failed -match "timed out`nscreens: none")

$failed = try { $null = Invoke-GameClick $game -Screen P_MenuSolo; '' } catch { "$_" }
Check 'a click has to say which control' ($failed -match 'Say which control')
