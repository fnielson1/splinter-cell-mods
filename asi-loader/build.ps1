# Downloads Ultimate ASI Loader (https://github.com/ThirteenAG/Ultimate-ASI-Loader),
# which loads the mods' .asi files, and puts it in place of the Direct3D DLL each
# game loads. To update it, change the version and the hash from the release page.
param([string]$OutDir = (Join-Path $PSScriptRoot '..\dist\asi-loader'))
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$version = 'v10.1.4'
$sha256 = '3b4b3a491ae0a55cb9c2a4ad0106dc4126368a7efb2e02d39d4f7119fd129a0a'
$url = "https://github.com/ThirteenAG/Ultimate-ASI-Loader/releases/download/$version/Ultimate-ASI-Loader-NoPDB.zip"

$cache = Join-Path $PSScriptRoot "..\target\asi-loader\$version"
$zip = Join-Path $cache 'loader.zip'
if (-not (Test-Path $zip)) {
    New-Item -ItemType Directory -Force $cache | Out-Null
    Invoke-WebRequest $url -OutFile $zip -UseBasicParsing
}
if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $sha256) {
    Remove-Item $zip
    throw "The download of $url does not match the expected hash."
}
Expand-Archive $zip -DestinationPath $cache -Force
$loader = Join-Path $cache 'dinput8.dll'   # the same DLL works under any supported name

$targets = @(
    @{ Dll = 'd3d9.dll'; Folder = 'System' }         # co-op / single player
    @{ Dll = 'd3d8.dll'; Folder = 'Versus\System' }  # versus
)
foreach ($t in $targets) {
    $out = Join-Path $OutDir $t.Folder
    New-Item -ItemType Directory -Force $out | Out-Null
    Copy-Item $loader (Join-Path $out $t.Dll)
}
Copy-Item (Join-Path $PSScriptRoot 'LICENSE.txt') (Join-Path $OutDir 'asiloader-LICENSE.txt')
