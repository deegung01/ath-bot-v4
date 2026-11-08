# verify_forensic.ps1 — Independent Forensic Verification Script by auditor_dash_1
$ErrorActionPreference = 'Stop'
$proc = Start-Process -FilePath "c:\Users\Admin\Documents\local bot trade\release\ATH-Bot\ath_bot.exe" -WorkingDirectory "c:\Users\Admin\Documents\local bot trade\release\ATH-Bot" -PassThru

try {
    Start-Sleep -Seconds 3

    # Check 1: Health probe
    $h = Invoke-WebRequest -Uri "http://127.0.0.1:8787/health" -UseBasicParsing -TimeoutSec 5
    Write-Output "[CHECK 1] Health: StatusCode=$($h.StatusCode), Body=$($h.Content.Trim())"
    if ($h.StatusCode -ne 200) { throw "Health failed" }

    # Check 2: Root index.html
    $idx = Invoke-WebRequest -Uri "http://127.0.0.1:8787/" -UseBasicParsing -TimeoutSec 5
    Write-Output "[CHECK 2] Root index.html: StatusCode=$($idx.StatusCode), Length=$($idx.Content.Length) bytes"
    if ($idx.StatusCode -ne 200 -or $idx.Content -notmatch '<div id="root">') {
        throw "Root index.html missing root div"
    }

    # Check 3: Static JS chunk
    $js = Invoke-WebRequest -Uri "http://127.0.0.1:8787/assets/index-BP3ogxuL.js" -UseBasicParsing -TimeoutSec 5
    Write-Output "[CHECK 3] JS chunk: StatusCode=$($js.StatusCode), Length=$($js.Content.Length) bytes"
    if ($js.StatusCode -ne 200 -or $js.Content.Length -ne 354093) {
        throw "JS chunk size or status mismatch"
    }
    # Check if compiled code contains SwapDetailView identifiers
    if ($js.Content -notmatch "Chi tiết một lệnh swap") {
        throw "JS chunk does not contain SwapDetailView text!"
    }
    Write-Output "          Verified: JS chunk contains 'Chi tiết một lệnh swap'"

    # Check 4: Static CSS chunk
    $css = Invoke-WebRequest -Uri "http://127.0.0.1:8787/assets/index-B6L71c8u.css" -UseBasicParsing -TimeoutSec 5
    Write-Output "[CHECK 4] CSS chunk: StatusCode=$($css.StatusCode), Length=$($css.Content.Length) bytes"
    if ($css.StatusCode -ne 200 -or $css.Content.Length -ne 28993) {
        throw "CSS chunk size or status mismatch"
    }
    if ($css.Content -notmatch "grid-swap") {
        throw "CSS chunk does not contain grid-swap class!"
    }
    Write-Output "          Verified: CSS chunk contains .grid-swap class"

    # Check 5: Static vendor library
    $v = Invoke-WebRequest -Uri "http://127.0.0.1:8787/vendor/lightweight-charts.standalone.production.js" -UseBasicParsing -TimeoutSec 5
    Write-Output "[CHECK 5] Vendor asset: StatusCode=$($v.StatusCode), Length=$($v.Content.Length) bytes"
    if ($v.StatusCode -ne 200 -or $v.Content.Length -ne 197922) {
        throw "Vendor asset failed"
    }

    # Check 6: Unauthenticated access rejection (Security Enforcement)
    try {
        $unauth = Invoke-WebRequest -Uri "http://127.0.0.1:8787/api/status" -UseBasicParsing -TimeoutSec 5
        throw "Expected 401 Unauthorized but got $($unauth.StatusCode)"
    } catch {
        if ($_.Exception.Response.StatusCode.value__ -eq 401) {
            Write-Output "[CHECK 6] Security Check: Unauthenticated /api/status correctly rejected with HTTP 401"
        } else {
            throw "Security check unexpected error: $_"
        }
    }

    # Check 7: Authenticated /api/status
    $headers = @{ "Authorization" = "Bearer ath_prod_token_8787_local" }
    $st = Invoke-RestMethod -Uri "http://127.0.0.1:8787/api/status" -Headers $headers -TimeoutSec 5
    Write-Output "[CHECK 7] Authenticated /api/status: mode=$($st.mode), local=$($st.local), halted=$($st.halted)"

    # Check 8: Authenticated /api/market
    $m = Invoke-RestMethod -Uri "http://127.0.0.1:8787/api/market" -Headers $headers -TimeoutSec 5
    Write-Output "[CHECK 8] Authenticated /api/market: swap.available=$($m.swap.available), sources count=$($m.prices.perSource.Count)"
    if ($null -eq $m.swap) { throw "Market swap object null" }

    Write-Output "ALL 8 INDEPENDENT CHECKS PASSED EMPIRICALLY."
} finally {
    Write-Output "Cleaning up auditor test process PID $($proc.Id)..."
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
}
