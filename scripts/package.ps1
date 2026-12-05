# Build the release and pack it.
#
#   powershell -File scripts\package.ps1              build, then pack
#   powershell -File scripts\package.ps1 -SkipBuild   pack what is already built
#   powershell -File scripts\package.ps1 -SkipBuild -DownloadUrl <address> -Notes <text>
#
#   -DownloadUrl   where latest.json sends the user for the new version
#   -Notes         the release notes latest.json shows
#
# Output in dist\:
#   todo-app-<version>-win-x64\       the exe, the README and the LICENSE (green, portable)
#   todo-app-<version>-win-x64.zip    the same, zipped
#   latest.json                       the release manifest for the update check
#   todo-app-<version>-setup.exe      an installer, when Inno Setup is installed
#   SHA256SUMS.txt                    the hash of each file above
param(
    [switch]$SkipBuild = $false,
    # Left out, the manifest carries a placeholder address and no notes.
    [string]$DownloadUrl = "",
    [string]$Notes = ""
)
$ErrorActionPreference = "Stop"
[Console]::OutputEncoding = [Text.Encoding]::UTF8

# A string as JSON wants it: backslashes, quotes and line breaks escaped.
function Json([string]$text) {
    $text.Replace('\', '\\').Replace('"', '\"').Replace("`r", '').Replace("`n", '\n')
}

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
if (-not $DownloadUrl) { $DownloadUrl = "<下载地址>/$name.zip" }
$manifest = "{`n  `"version`": `"$version`",`n  `"url`": `"$(Json $DownloadUrl)`",`n  `"notes`": `"$(Json $Notes)`"`n}`n"
[IO.File]::WriteAllText((Join-Path $dist "latest.json"), $manifest, (New-Object Text.UTF8Encoding($false)))

"{0:N1} MB  {1}" -f ((Get-Item $exe).Length / 1MB), $exe
"{0:N1} MB  {1}" -f ((Get-Item $zip).Length / 1MB), $zip

$packed = @($zip)
$inno = Get-Command "ISCC.exe" -ErrorAction SilentlyContinue
if ($inno) {
    $setup = Join-Path $dist "todo-app-$version-setup.exe"
    & $inno.Source (Join-Path $PSScriptRoot "installer.iss") "/DVersion=$version" | Select-Object -Last 3
    if ($LASTEXITCODE -ne 0) { throw "ISCC.exe failed with exit code $LASTEXITCODE" }
    "{0:N1} MB  {1}" -f ((Get-Item $setup).Length / 1MB), $setup
    $packed += $setup
} else {
    "Inno Setup is not installed: no installer built (the zip is complete on its own)."
}

# The hash of everything packed, in one file, to check a download against.
# Line feeds only: sha256sum -c takes a carriage return for part of the file name.
$sums = foreach ($file in $packed) {
    (Get-FileHash $file -Algorithm SHA256).Hash.ToLower() + "  " + (Split-Path -Leaf $file)
}
[IO.File]::WriteAllText((Join-Path $dist "SHA256SUMS.txt"), ($sums -join "`n") + "`n", (New-Object Text.UTF8Encoding($false)))
$sums
