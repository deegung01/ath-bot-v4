$ErrorActionPreference = 'Stop'
$proc = Start-Process -FilePath "c:\Users\Admin\Documents\local bot trade\release\ATH-Bot\ath_bot.exe" -WorkingDirectory "c:\Users\Admin\Documents\local bot trade\release\ATH-Bot" -PassThru
try {
    Start-Sleep -Seconds 3

    # 1. Probe health (no auth required)
    $h = Invoke-WebRequest -Uri "http://127.0.0.1:8787/health" -UseBasicParsing -TimeoutSec 5
    Write-Output "Probe 1: Health status code = $($h.StatusCode) (Content: $($h.Content.Trim()))"
    if ($h.StatusCode -ne 200) { throw "Health check failed" }

    # 2. Probe index.html
    $idx = Invoke-WebRequest -Uri "http://127.0.0.1:8787/" -UseBasicParsing -TimeoutSec 5
    Write-Output "Probe 2: Static index.html status code = $($idx.StatusCode), Length = $($idx.Content.Length) bytes"
    if ($idx.StatusCode -ne 200 -or $idx.Content -notmatch '<div id="root">') {
        throw "Static index check failed: missing root div"
    }

    # 3. Probe static JS chunk
    if ($idx.Content -match 'src="\./(assets/index-[^"]+\.js)"') {
        $jsRel = $matches[1]
        $js = Invoke-WebRequest -Uri "http://127.0.0.1:8787/$jsRel" -UseBasicParsing -TimeoutSec 5
        Write-Output "Probe 3: Static JS asset ($jsRel) status code = $($js.StatusCode), Length = $($js.Content.Length) bytes"
        if ($js.StatusCode -ne 200) { throw "JS asset failed" }
    } else {
        throw "Could not find JS asset in index.html"
    }

    # 4. Probe static CSS chunk
    if ($idx.Content -match 'href="\./(assets/index-[^"]+\.css)"') {
        $cssRel = $matches[1]
        $css = Invoke-WebRequest -Uri "http://127.0.0.1:8787/$cssRel" -UseBasicParsing -TimeoutSec 5
        Write-Output "Probe 4: Static CSS asset ($cssRel) status code = $($css.StatusCode), Length = $($css.Content.Length) bytes"
        if ($css.StatusCode -ne 200) { throw "CSS asset failed" }
    } else {
        throw "Could not find CSS asset in index.html"
    }

    # 5. Probe static vendor library
    $v = Invoke-WebRequest -Uri "http://127.0.0.1:8787/vendor/lightweight-charts.standalone.production.js" -UseBasicParsing -TimeoutSec 5
    Write-Output "Probe 5: Static vendor asset status code = $($v.StatusCode), Length = $($v.Content.Length) bytes"
    if ($v.StatusCode -ne 200) { throw "Vendor asset failed" }

    # 6. Probe /api/status with Authorization Bearer
    $headers = @{ "Authorization" = "Bearer ath_prod_token_8787_local" }
    $st = Invoke-RestMethod -Uri "http://127.0.0.1:8787/api/status" -Headers $headers -TimeoutSec 5
    Write-Output "Probe 6: API status mode = $($st.mode), local = $($st.local), halted = $($st.halted)"
    if (-not $st.mode) { throw "API status failed" }

    # 7. Probe /api/market with Authorization Bearer
    $m = Invoke-RestMethod -Uri "http://127.0.0.1:8787/api/market" -Headers $headers -TimeoutSec 5
    Write-Output "Probe 7: API market swap available = $($m.swap.available), sources count = $($m.prices.perSource.Count)"
    if ($null -eq $m.swap) { throw "API market failed" }

    Write-Output "VERIFICATION SUCCESS: All 7 loopback probes passed with HTTP 200 and valid payloads!"
} finally {
    Write-Output "Cleaning up test process PID $($proc.Id)..."
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
}
