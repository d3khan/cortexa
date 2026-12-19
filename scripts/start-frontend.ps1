# Run the Cortexa desktop frontend from this (visible) terminal.
# Build and startup errors print directly here. The app runs as
# cortexa-frontend.exe, the process name scripts/stop-dev.ps1 uses to stop it.
$ErrorActionPreference = "Stop"

$repoRoot = Split-Path -Parent $PSScriptRoot
$frontendDir = Join-Path $repoRoot "frontend"

Set-Location $frontendDir

Write-Host "Building and starting frontend..."
cargo run
$exitCode = $LASTEXITCODE
if ($exitCode -ne 0) {
    Write-Host "Frontend failed to start (exit code $exitCode). See the errors above." -ForegroundColor Red
    exit $exitCode
}