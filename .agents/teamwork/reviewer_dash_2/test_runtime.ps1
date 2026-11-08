$ErrorActionPreference = 'Stop'

Write-Host "=== REVIEWER 2 INDEPENDENT RUNTIME INTEGRITY PROBE ==="

# Check if port 8787 is already occupied
$existingConn = Get-NetTCPConnection -LocalPort 8787 -ErrorAction SilentlyContinue
if ($existingConn) {
    Write-Warning "Port 8787 is already in use by PID $($existingConn.OwningProcess). Checking process..."
}

$exePath = "c:\Users\Admin\Documents\local bot trade\release\ATH-Bot\ath_bot.exe"
$workDir = "c:\Users\Admin\Documents\local bot trade\release\ATH-Bot"

if (-not (Test-Path $exePath)) {
    throw "Executable does not exist at $exePath"
}

Write-Host "Starting ath_bot.exe from release package..."
$proc = Start-Process -FilePath $exePath -WorkingDirectory $workDir -PassThru

try {
    Start-Sleep -Seconds 3

    # Check process liveness
    if ($proc.HasExited) {
        throw "Process exited prematurely with exit code $($proc.ExitCode)"
    }
    Write-Host "Process running with PID $($proc.Id)"

    # Probe A: Check TCP binding
    $conns = Get-NetTCPConnection -LocalPort 8787 -ErrorAction Stop
    $boundIPs = ($conns | Select-Object -ExpandProperty LocalAddress) -join ", "
    Write-Host "[CHECK 1] TCP Port 8787 binding: $boundIPs"
    if ($boundIPs -notmatch "127.0.0.1") {
        throw "Port 8787 is not bound to 127.0.0.1"
    }

    # Probe B: Health endpoint
    $health = Invoke-WebRequest -Uri "http://127.0.0.1:8787/health" -UseBasicParsing -TimeoutSec 5
    Write-Host "[CHECK 2] GET /health -> Status: $($health.StatusCode), Body: $($health.Content.Trim())"
    if ($health.StatusCode -ne 200) { throw "/health returned non-200" }

    # Probe C: Static index.html
    $index = Invoke-WebRequest -Uri "http://127.0.0.1:8787/" -UseBasicParsing -TimeoutSec 5
    Write-Host "[CHECK 3] GET / -> Status: $($index.StatusCode), Length: $($index.Content.Length) bytes"
    if ($index.StatusCode -ne 200 -or $index.Content -notmatch '<div id="root">') {
        throw "index.html missing root div or returned non-200"
    }

    # Probe D: JavaScript bundle chunk
    $jsMatch = [regex]::Match($index.Content, 'src="\./(assets/index-[^"]+\.js)"')
    if (-not $jsMatch.Success) {
        throw "Could not extract JS asset from index.html"
    }
    $jsPath = $jsMatch.Groups[1].Value
    $js = Invoke-WebRequest -Uri "http://127.0.0.1:8787/$jsPath" -UseBasicParsing -TimeoutSec 5
    Write-Host "[CHECK 4] GET /$jsPath -> Status: $($js.StatusCode), Length: $($js.Content.Length) bytes"
    if ($js.StatusCode -ne 200 -or $js.Content.Length -lt 100000) {
        throw "JS asset failed verification"
    }

    # Probe E: CSS bundle chunk
    $cssMatch = [regex]::Match($index.Content, 'href="\./(assets/index-[^"]+\.css)"')
    if (-not $cssMatch.Success) {
        throw "Could not extract CSS asset from index.html"
    }
    $cssPath = $cssMatch.Groups[1].Value
    $css = Invoke-WebRequest -Uri "http://127.0.0.1:8787/$cssPath" -UseBasicParsing -TimeoutSec 5
    Write-Host "[CHECK 5] GET /$cssPath -> Status: $($css.StatusCode), Length: $($css.Content.Length) bytes"
    if ($css.StatusCode -ne 200 -or $css.Content.Length -lt 10000) {
        throw "CSS asset failed verification"
    }

    # Probe F: Vendor Lightweight Charts standalone
    $vendor = Invoke-WebRequest -Uri "http://127.0.0.1:8787/vendor/lightweight-charts.standalone.production.js" -UseBasicParsing -TimeoutSec 5
    Write-Host "[CHECK 6] GET /vendor/lightweight-charts.standalone.production.js -> Status: $($vendor.StatusCode), Length: $($vendor.Content.Length) bytes"
    if ($vendor.StatusCode -ne 200) {
        throw "Vendor library failed verification"
    }

    # Probe G: Security barrier - Unauthorized request to /api/status
    try {
        $unauth = Invoke-WebRequest -Uri "http://127.0.0.1:8787/api/status" -UseBasicParsing -TimeoutSec 5
        throw "Expected 401 Unauthorized for /api/status without token, but got $($unauth.StatusCode)"
    } catch [System.Net.WebException] {
        $resp = $_.Exception.Response
        if ($resp -and [int]$resp.StatusCode -eq 401) {
            Write-Host "[CHECK 7] Unauthenticated /api/status rejected with 401 Unauthorized as required."
        } else {
            throw "Expected 401 Unauthorized, but got: $($_.Exception.Message)"
        }
    }

    # Probe H: Authenticated /api/status
    $headers = @{ "Authorization" = "Bearer ath_prod_token_8787_local" }
    $authStatus = Invoke-RestMethod -Uri "http://127.0.0.1:8787/api/status" -Headers $headers -TimeoutSec 5
    Write-Host "[CHECK 8] Authenticated GET /api/status -> mode: $($authStatus.mode), local: $($authStatus.local)"
    if (-not $authStatus.mode) {
        throw "Authenticated status response invalid"
    }

    # Probe I: Authenticated /api/market
    $authMarket = Invoke-RestMethod -Uri "http://127.0.0.1:8787/api/market" -Headers $headers -TimeoutSec 5
    Write-Host "[CHECK 9] Authenticated GET /api/market -> swap.available: $($authMarket.swap.available), sources count: $($authMarket.prices.perSource.Count)"
    if ($null -eq $authMarket.swap) {
        throw "Market swap model missing"
    }

    Write-Host "=== ALL 9 INDEPENDENT RUNTIME INTEGRITY PROBES PASSED ==="

} finally {
    Write-Host "Teardown: Terminating test process PID $($proc.Id)..."
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1
    $remaining = Get-Process -Id $proc.Id -ErrorAction SilentlyContinue
    if ($remaining) {
        Write-Warning "Process $($proc.Id) still exists after Stop-Process!"
    } else {
        Write-Host "Teardown: Process $($proc.Id) cleanly stopped. Port 8787 released."
    }
}
