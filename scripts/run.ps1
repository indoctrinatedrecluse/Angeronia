#Requires -Version 5.1
<#
.SYNOPSIS
    Launches Angeronia (Tauri v2 + SolidJS) in development mode for local testing.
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
        Write-Error "cargo was not found on PATH. Install the Rust toolchain from https://rustup.rs/."
        exit 1
    }

    if (-not (Get-Command npm -ErrorAction SilentlyContinue)) {
        Write-Error "npm was not found on PATH. Install Node.js from https://nodejs.org/."
        exit 1
    }

    if (-not (Test-Path (Join-Path $RepoRoot "node_modules"))) {
        Write-Host "[Angeronia] Installing frontend dependencies..." -ForegroundColor Yellow
        npm install
        if ($LASTEXITCODE -ne 0) { exit $LASTEXITCODE }
    }

    Write-Host "[Angeronia] Igniting The Forge (npm run tauri dev)..." -ForegroundColor Magenta
    if ($TauriArgs -and $TauriArgs.Count -gt 0) {
        npm run tauri dev -- @TauriArgs
    } else {
        npm run tauri dev
    }
    exit $LASTEXITCODE
}
finally {
    Pop-Location
}
