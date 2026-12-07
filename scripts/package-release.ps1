param(
  [string]$Version = "0.1.0"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

Write-Host "==> Building Angeronia frontend & Tauri release binary..." -ForegroundColor Cyan
npm ci
npm run build
cargo build --release -p angeronia
cargo build --release -p angeronia-setup

$OutDir = Join-Path $RepoRoot "dist-release"
New-Item -ItemType Directory -Force -Path $OutDir | Out-Null

$StageDir = Join-Path $OutDir "portable-stage"
if (Test-Path $StageDir) { Remove-Item -Recurse -Force $StageDir }
New-Item -ItemType Directory -Force -Path $StageDir | Out-Null

Copy-Item "target\release\angeronia.exe" (Join-Path $StageDir "angeronia.exe") -Force
Copy-Item "LICENSE" (Join-Path $StageDir "LICENSE") -Force

$PortableZip = Join-Path $OutDir "Angeronia-$Version-windows-x64-portable.zip"
if (Test-Path $PortableZip) { Remove-Item -Force $PortableZip }
Compress-Archive -Path "$StageDir\*" -DestinationPath $PortableZip -CompressionLevel Optimal

$SetupStub = "target\release\angeronia-setup.exe"
$SetupOut = Join-Path $OutDir "Angeronia-Setup-$Version-windows-x64.exe"
Copy-Item $SetupStub $SetupOut -Force

$ZipBytes = [System.IO.File]::ReadAllBytes($PortableZip)
$LenBytes = [System.BitConverter]::GetBytes([uint64]$ZipBytes.LongLength)
$MagicBytes = [System.Text.Encoding]::ASCII.GetBytes("ANG_PAYLOAD_V1")

$Stream = [System.IO.File]::Open($SetupOut, [System.IO.FileMode]::Append, [System.IO.FileAccess]::Write)
try {
  $Stream.Write($ZipBytes, 0, $ZipBytes.Length)
  $Stream.Write($LenBytes, 0, $LenBytes.Length)
  $Stream.Write($MagicBytes, 0, $MagicBytes.Length)
} finally {
  $Stream.Dispose()
}

Remove-Item -Recurse -Force $StageDir
Write-Host "==> Release artifacts ready in $OutDir" -ForegroundColor Green
Get-ChildItem $OutDir
