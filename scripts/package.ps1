# Build the release and pack it.
#
#   powershell -File scripts\package.ps1              build, then pack
#   powershell -File scripts\package.ps1 -SkipBuild   pack what is already built
#
# Output in dist\:
#   todo-app-<version>-win-x64\       the exe, the README and the LICENSE (green, portable)
#   todo-app-<version>-win-x64.zip    the same, zipped
#   latest.json                       the release manifest for the update check
#   todo-app-<version>-setup.exe      an installer, when Inno Setup is installed
param([switch]$SkipBuild = $false)
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8

$root = Split-Path -Parent $PSScriptRoot
$version = (Select-String -Path (Join-Path $root "Cargo.toml") -Pattern '^version = "([^"]+)"').Matches[0].Groups[1].Value
$exe = Join-Path $root "target\release\todo-app.exe"

if (-not $SkipBuild) {
    Push-Location $root
    try { cargo build --release } finally { Pop-Location }
}
if (-not (Test-Path $exe)) { throw "no release exe at $exe" }

$dist = Join-Path $root "dist"
$name = "todo-app-$version-win-x64"
$stage = Join-Path $dist $name
New-Item -ItemType Directory -Force $dist | Out-Null
if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
New-Item -ItemType Directory $stage | Out-Null
Copy-Item $exe $stage
Copy-Item (Join-Path $root "README.md") $stage
# MIT asks that copies carry the copyright and permission notice.
Copy-Item (Join-Path $root "LICENSE") $stage

$zip = Join-Path $dist "$name.zip"
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path $stage -DestinationPath $zip
# The manifest tells the app what the latest version is; publish it next to the zip
# and put its address in the settings ("更新信息地址").
# Written by hand: PowerShell 5's ConvertTo-Json escapes every non-ASCII
# character, and Set-Content adds a byte-order mark. This is UTF-8 and readable.
$manifest = "{`n  `"version`": `"$version`",`n  `"url`": `"<下载地址>/$name.zip`",`n  `"notes`": `"`"`n}`n"
[IO.File]::WriteAllText((Join-Path $dist "latest.json"), $manifest, (New-Object Text.UTF8Encoding($false)))

"{0:N1} MB  {1}" -f ((Get-Item $exe).Length / 1MB), $exe
"{0:N1} MB  {1}" -f ((Get-Item $zip).Length / 1MB), $zip
(Get-FileHash $zip -Algorithm SHA256).Hash + "  sha256"

$inno = Get-Command "ISCC.exe" -ErrorAction SilentlyContinue
if ($inno) {
    & $inno.Source (Join-Path $PSScriptRoot "installer.iss") "/DVersion=$version" | Select-Object -Last 3
    "installer: " + (Join-Path $dist "todo-app-$version-setup.exe")
} else {
    "Inno Setup is not installed: no installer built (the zip is complete on its own)."
}
