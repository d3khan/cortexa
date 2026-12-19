# Stop Cortexa development processes: cortexa-backend.exe and cortexa-frontend.exe
# (including child processes). Already-stopped processes are tolerated, and the
# script verifies that nothing is listening on port 8080 when it finishes.
$names = @("cortexa-backend", "cortexa-frontend")
$stoppedAny = $false

foreach ($name in $names) {
    $procs = @(Get-Process -Name $name -ErrorAction SilentlyContinue)
    if ($procs.Count -eq 0) {
        Write-Host "$name was not running."
        continue
    }
    foreach ($p in $procs) {
        # Stop child processes first (e.g. a cargo.exe wrapper that spawned the exe)
        $children = @(Get-CimInstance Win32_Process -Filter "ParentProcessId = $($p.Id)" -ErrorAction SilentlyContinue)
        foreach ($child in $children) {
            Stop-Process -Id $child.ProcessId -Force -ErrorAction SilentlyContinue
        }
        Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue
        Write-Host "Stopped $name (PID $($p.Id))."
        $stoppedAny = $true
    }
}

if (-not $stoppedAny) {
    Write-Host "No Cortexa processes to stop."
}

Start-Sleep -Milliseconds 750
$listener = @(Get-NetTCPConnection -LocalPort 8080 -State Listen -ErrorAction SilentlyContinue)
if ($listener.Count -gt 0) {
    $owningPids = ($listener | Select-Object -ExpandProperty OwningProcess | Sort-Object -Unique) -join ", "
    Write-Host "WARNING: port 8080 is still in use by PID(s) $owningPids." -ForegroundColor Yellow
    exit 1
}
Write-Host "Port 8080 is free."