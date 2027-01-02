# Compares the two players' SplinterAPI-state.log and says when they began to
# differ. Give both files, or one that two copies on one PC wrote together.
#   .\tools\compare-state.ps1 mine.log theirs.log
param([Parameter(Mandatory)][string]$First, [string]$Second)
$ErrorActionPreference = 'Stop'

# the frames of the last session in each process's part of the files
$copies = @{}
foreach ($file in @($First, $Second) | Where-Object { $_ }) {
    $id = $null; $frame = $null
    foreach ($line in [IO.File]::ReadLines((Resolve-Path $file).Path)) {
        if ($line -match '^=== .* process (\d+) ') {
            $copies["$file $($Matches[1])"] = @{}
        } elseif ($line -match '^frame (\d+) process (\d+) at (\S+)') {
            $id = "$file $($Matches[2])"; $frame = [int]$Matches[1]
            if (-not $copies[$id]) { $copies[$id] = @{} }
            $copies[$id][$frame] = @{ time = $Matches[3]; characters = [Collections.Generic.List[string]]::new() }
        } elseif ($id -and $line -match '^ \S+ at ') {
            $copies[$id][$frame].characters.Add($line.Trim())
        }
    }
}
if ($copies.Count -ne 2) { throw "Expected two copies' snapshots, found $($copies.Count)." }
$a, $b = @($copies.Values)

$both = @($a.Keys | Where-Object { $b.ContainsKey($_) } | Sort-Object)
if (-not $both) { throw 'The two have no frame in common.' }
$differing = 0
foreach ($frame in $both) {
    $only = @(Compare-Object @($a[$frame].characters) @($b[$frame].characters))
    if (-not $only) { continue }
    if (-not $differing) {
        "first difference at frame $frame ($($a[$frame].time) and $($b[$frame].time)):"
        $only | ForEach-Object { "  $(if ($_.SideIndicator -eq '<=') { '1' } else { '2' }): $($_.InputObject)" }
    }
    $differing++
}
"$($both.Count) frames compared ($($both[0]) to $($both[-1])), $differing differ"
