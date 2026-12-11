$ErrorActionPreference = 'Stop'
$logDirectory = Join-Path $PSScriptRoot '../logs/local-tunnel'
New-Item -ItemType Directory -Force $logDirectory | Out-Null
try {
    $health = Invoke-RestMethod 'http://127.0.0.1:8765/health' -TimeoutSec 3
    if ($health.status -eq 'ok' -and $health.service -eq 'camera-only') {
        Write-Output 'Tinker Vision: http://127.0.0.1:8765/'
        exit 0
    }
} catch {}
if (Get-NetTCPConnection -LocalPort 8765 -State Listen -ErrorAction SilentlyContinue) {
    throw 'Port 8765 is occupied by an unverified service; refusing to replace it.'
}
$runId = Get-Date -Format 'yyyyMMdd-HHmmss-fff'
$tunnel = Start-Process ssh.exe -WindowStyle Hidden -PassThru -ArgumentList @(
    '-N', '-T', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=8',
    '-o', 'ExitOnForwardFailure=yes', '-o', 'ServerAliveInterval=15',
    '-o', 'ServerAliveCountMax=3', '-L', '127.0.0.1:8765:127.0.0.1:8765', 'tinker'
) -RedirectStandardError (Join-Path $logDirectory "$runId.err")
for ($attempt = 0; $attempt -lt 15; $attempt++) {
    if ($tunnel.HasExited) { throw "SSH tunnel exited; see logs/local-tunnel/$runId.err" }
    try {
        $health = Invoke-RestMethod 'http://127.0.0.1:8765/health' -TimeoutSec 2
        if ($health.status -eq 'ok' -and $health.service -eq 'camera-only') {
            Write-Output "Tinker Vision: http://127.0.0.1:8765/ (SSH PID $($tunnel.Id))"
            exit 0
        }
    } catch {}
    Start-Sleep -Milliseconds 500
}
throw 'Tunnel started but web health check failed; inspect logs/local-tunnel.'
