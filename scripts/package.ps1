#Requires -Version 5.1
<#
.SYNOPSIS
    Packages Angeronia release installers (MSI/NSIS/DMG/DEB/AppImage) using Tauri v2
    and the custom Angeronia Imperial crest icons under src-tauri/icons/.
#>
[CmdletBinding()]
param(
    [Parameter(ValueFromRemainingArguments = $true)]
    [string[]]$TauriArgs
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot

Push-Location $RepoRoot
try {
    if (-not (Get-Command cargo -ErrorAction SilentlyContinue)) {
        Write-Error "cargo not found on PATH."
        exit 1
    }
    if (-not (Get-Command npm -ErrorAction SilentlyContinue)) {
        Write-Error "npm not found on PATH."
        exit 1
    }

    if (-not (Test-Path (Join-Path $RepoRoot "node_modules"))) {
        Write-Host "[Angeronia] Installing frontend dependencies..." -ForegroundColor Yellow
        npm install
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }

    Write-Host "[Angeronia] Building release installers (npm run tauri build)..." -ForegroundColor Magenta
    if ($TauriArgs -and $TauriArgs.Count -gt 0) {
        npm run tauri build -- @TauriArgs
    } else {
        npm run tauri build
    }
    if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }

    $BundleDir = Join-Path $RepoRoot "target\release\bundle"
    if (Test-Path $BundleDir) {
        Write-Host "[Angeronia] Generated release bundles in ${BundleDir}:" -ForegroundColor Green
        Get-ChildItem -Path $BundleDir -Recurse -File | ForEach-Object {
            Write-Host "  - $($_.FullName)"
        }
    }
}
finally {
    Pop-Location
}
