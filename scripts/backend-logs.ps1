# Show the last 50 lines of backend/backend.log, then follow new output.
# Press Ctrl+C to stop following.
$repoRoot = Split-Path -Parent $PSScriptRoot
$logPath = Join-Path $repoRoot "backend\backend.log"

if (-not (Test-Path $logPath)) {
    Write-Host "No log file found at $logPath. Start the backend first with scripts/start-backend.ps1." -ForegroundColor Yellow
    exit 1
}

Get-Content -Path $logPath -Tail 50 -Wait