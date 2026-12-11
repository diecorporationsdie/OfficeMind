# SPDX-License-Identifier: AGPL-3.0-or-later
# OfficeMind — dual licensed: AGPLv3/GPLv3 (public) or commercial. See LICENSE-COMMERCIAL.md.
#
# Portable packaging: builds the release binary with Tauri and lays out a
# portable folder next to the .exe with accounts/ and the license artifacts
# (§2.3, §12.6).
#
# Usage:  pwsh -File scripts/package-portable.ps1 [-SkipBuild]

param(
    [switch]$SkipBuild
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
$tauri = Join-Path $root 'src-tauri'
$release = Join-Path $tauri 'target\release'
$outDir = Join-Path $root 'dist-portable'

if (-not $SkipBuild) {
    Write-Host '==> Building frontend + Tauri release binary' -ForegroundColor Cyan
    Push-Location $root
    try {
        & npm run app:build
        if ($LASTEXITCODE -ne 0) { throw "tauri build failed with exit code $LASTEXITCODE" }
    } finally {
        Pop-Location
    }
}

$exe = Join-Path $release 'officemind.exe'
if (-not (Test-Path $exe)) {
    $exe = Join-Path $release 'OfficeMind.exe'
}
if (-not (Test-Path $exe)) {
    throw "Release executable not found under $release"
}

Write-Host "==> Assembling portable folder: $outDir" -ForegroundColor Cyan
if (Test-Path $outDir) { Remove-Item $outDir -Recurse -Force }
New-Item -ItemType Directory -Force -Path $outDir | Out-Null

Copy-Item $exe (Join-Path $outDir 'OfficeMind.exe')

# §2.3 — the five account folders ship next to the executable.
foreach ($channel in @('telegram', 'gmailcom', 'mailru', 'whatsapp', 'max')) {
    New-Item -ItemType Directory -Force -Path (Join-Path $outDir "accounts\$channel") | Out-Null
}

# §12.6 — licensing artifacts travel with the distribution.
foreach ($file in @('LICENSE', 'LICENSE-GPLv3', 'LICENSE-COMMERCIAL.md', 'NOTICE', 'THIRD_PARTY_NOTICES', 'README.md')) {
    $src = Join-Path $root $file
    if (Test-Path $src) { Copy-Item $src (Join-Path $outDir $file) }
}
if (Test-Path (Join-Path $root 'docs\sbom.cdx.json')) {
    New-Item -ItemType Directory -Force -Path (Join-Path $outDir 'docs') | Out-Null
    Copy-Item (Join-Path $root 'docs\sbom.cdx.json') (Join-Path $outDir 'docs\sbom.cdx.json')
}

$size = (Get-Item (Join-Path $outDir 'OfficeMind.exe')).Length
Write-Host ("==> Done. OfficeMind.exe = {0:N1} MB" -f ($size / 1MB)) -ForegroundColor Green
Get-ChildItem $outDir | Select-Object Name, Length | Format-Table -AutoSize
