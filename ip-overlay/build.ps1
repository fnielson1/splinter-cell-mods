# Builds the 32-bit DLLs and lays them out like the game folder, so installing
# is copying the contents of OutDir over it. Needs Visual Studio with C++.
param([string]$OutDir = (Join-Path $PSScriptRoot '..\dist\ip-overlay'))
$ErrorActionPreference = 'Stop'

$vswhere = "${env:ProgramFiles(x86)}\Microsoft Visual Studio\Installer\vswhere.exe"
$vs = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
if (-not $vs) { throw 'Visual Studio with the C++ tools was not found.' }
$vcvars = Join-Path $vs 'VC\Auxiliary\Build\vcvarsall.bat'

$targets = @(
    @{ Dll = 'd3d9'; Folder = 'System';        Flags = '' }             # co-op / single player
    @{ Dll = 'd3d8'; Folder = 'Versus\System'; Flags = '/DGAME_D3D8' }  # versus
)
foreach ($t in $targets) {
    $obj = Join-Path $PSScriptRoot "..\build\ip-overlay\$($t.Dll)"
    $out = Join-Path $OutDir $t.Folder
    New-Item -ItemType Directory -Force $obj, $out | Out-Null
    $obj = (Resolve-Path $obj).Path
    $cl = "cl /nologo /O2 /EHsc /MT /W3 /LD $($t.Flags) `"$PSScriptRoot\ipoverlay.cpp`" /Fo`"$obj\\`" /Fe`"$obj\$($t.Dll).dll`" /link /DEF:`"$PSScriptRoot\$($t.Dll).def`""
    # vcvarsall prints a harmless "vswhere.exe is not recognized" unless its folder is on PATH
    cmd /c "set `"PATH=%PATH%;$(Split-Path $vswhere)`" && call `"$vcvars`" x86 >nul && $cl"
    if ($LASTEXITCODE -ne 0) { throw "Building $($t.Dll).dll failed." }
    Copy-Item "$obj\$($t.Dll).dll", "$PSScriptRoot\ipoverlay.ini" $out
}
Copy-Item "$PSScriptRoot\README.txt" (Join-Path $OutDir 'ipoverlay-README.txt')
