# Builds the 32-bit ASI plugin and lays it out like the game folder, so installing
# is copying the contents of OutDir over it. gMod (GPL 3.0) is downloaded, not
# built: to update it, change the version and the hashes from the release page.
# Needs Rust with the i686-pc-windows-msvc target, and Visual Studio's C++ tools
# for the linker.
param([string]$OutDir = (Join-Path $PSScriptRoot '..\dist\hdtextures'))
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$gmod = 'v1.10.4.0'
$downloads = @(
    @{ File = 'gMod.dll'; Sha256 = '6a741f72f55066829f97e2a3603578eba4f986212ad88a167740792f1ff279a9'
       Url = "https://github.com/gwdevhub/gMod/releases/download/$gmod/gMod.dll" }
    @{ File = 'LICENSE'; Sha256 = '3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986'
       Url = "https://raw.githubusercontent.com/gwdevhub/gMod/$gmod/LICENSE" }
)

$root = Split-Path $PSScriptRoot
$cache = Join-Path $root "target\gmod\$gmod"
New-Item -ItemType Directory -Force $cache | Out-Null
foreach ($d in $downloads) {
    $file = Join-Path $cache $d.File
    if (-not (Test-Path $file)) { Invoke-WebRequest $d.Url -OutFile $file -UseBasicParsing }
    if ((Get-FileHash $file -Algorithm SHA256).Hash -ne $d.Sha256) {
        Remove-Item $file
        throw "The download of $($d.Url) does not match the expected hash."
    }
}

Push-Location $root   # .cargo\config.toml is picked up from the current folder
try {
    cargo build --release -p hd-textures
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed.' }
} finally { Pop-Location }

$built = Join-Path $root 'target\i686-pc-windows-msvc\release\hd_textures.dll'
$out = Join-Path $OutDir 'System\scripts'
$folder = Join-Path $out 'HDTextures'
New-Item -ItemType Directory -Force (Join-Path $folder 'packs') | Out-Null
Copy-Item $built (Join-Path $out 'HDTextures.asi')
Copy-Item (Join-Path $PSScriptRoot 'HDTextures.ini') $out
Copy-Item (Join-Path $cache 'gMod.dll') $folder
Copy-Item (Join-Path $cache 'LICENSE') (Join-Path $folder 'gMod-LICENSE.txt')
"gMod $gmod, unchanged. Source: https://github.com/gwdevhub/gMod/tree/$gmod" |
    Set-Content (Join-Path $folder 'gMod-SOURCE.txt') -Encoding UTF8
'Put .zip and .tpf texture packs here. See hdtextures-README.txt in the game folder.' |
    Set-Content (Join-Path $folder 'packs\README.txt') -Encoding UTF8
foreach ($name in 'README.txt', 'prepare-pack.py', 'upscale-pack.py', 'gigachad-skip.txt', 'displace-skip.txt', 'large-address.ps1') {
    Copy-Item (Join-Path $PSScriptRoot $name) (Join-Path $OutDir "hdtextures-$name")
}
