# Build and start the Cortexa backend in a visible PowerShell window.
# stdout/stderr are teed to backend/backend.log (view live with scripts/backend-logs.ps1)
# and shown in the window. The server runs as cortexa-backend.exe, the process
# name scripts/stop-dev.ps1 uses to stop it.
$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$backendDir = Join-Path $repoRoot "backend"
$logPath = Join-Path $backendDir "backend.log"

Set-Location $backendDir

Write-Host "Building backend..."
cargo build
if ($LASTEXITCODE -ne 0) {
    Write-Host "Backend build failed. Fix the errors above and re-run." -ForegroundColor Red
    exit 1
}

$exePath = Join-Path $backendDir "target\debug\cortexa-backend.exe"
if (-not (Test-Path $exePath)) {
    Write-Host "Backend executable not found at $exePath" -ForegroundColor Red
    exit 1
}

$command = "& '$exePath' 2>&1 | Tee-Object -FilePath '$logPath'"
Start-Process powershell -ArgumentList "-NoExit", "-Command", $command
Write-Host "Backend started in a new window (process: cortexa-backend)."
Write-Host "Logs: $logPath - follow with scripts/backend-logs.ps1"