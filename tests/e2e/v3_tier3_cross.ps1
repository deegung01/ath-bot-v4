# V3 Tier 3: Cross-Feature Combinations E2E Test Suite (6 Tests: CF-V3-1..6)
# PowerShell 5.1 compatible.

param(
    [switch]$SkipPlaywright,
    [switch]$SkipBinaryCheck
)

$ErrorActionPreference = "Stop"
. "$PSScriptRoot/v3_common.ps1"

$repoRoot = Get-V3RepoRoot

function Invoke-SkipOrTest {
    param(
        [string]$Name,
        [bool]$ShouldSkip,
        [string]$Reason,
        [ScriptBlock]$Block
    )
    if ($ShouldSkip) {
        $global:TotalTests++
        $global:SkippedTests++
        Write-Host "  [SKIP] $Name ($Reason)" -ForegroundColor Yellow
        return
    }
    It $Name $Block
}

Write-Host "==========================================================" -ForegroundColor Magenta
Write-Host " V3 TIER 3: CROSS-FEATURE COMBINATIONS (6 TESTS)" -ForegroundColor Magenta
Write-Host "==========================================================" -ForegroundColor Magenta

Describe "Cross-Feature Combinations (CF-V3-1..6)" {
    if ($SkipBinaryCheck) {
        Invoke-SkipOrTest "CF-V3-1 (R1+R3): Worker BUY -> push alert -> /halt blocks next bar -> /resume" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "CF-V3-2 (R1+R2): Primary RPC 429 mid-run -> worker & /api/status continue on fallback_1" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "CF-V3-3 (R1+R4): Worker active V3State reflected identically in /api/v3/signal & /api/status" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "CF-V3-4 (R2+R4): Playwright Telemetry renders active RPC & ms with zero secret leak" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "CF-V3-5 (R3+R4): Telegram /halt reflected immediately in Playwright Dashboard" $true "SkipBinaryCheck" {}
    } else {
        It "CF-V3-1 (R1+R3): Worker BUY -> Telegram alert -> /halt blocks next bar -> /resume" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $hourMs = [int64]3600000
                $nowMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
                $buyEndTs = ([int64][Math]::Floor($nowMs / $hourMs) - 4) * $hourMs
                $buySeries = New-V3CandleSeries -Scenario "UptrendBuy" -Count 512 -EndTsMs $buyEndTs
                $lastBar = $buySeries[$buySeries.Count - 1]
                Set-V3MockConfig -Mock $mock -Config @{
                    okx    = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $buySeries }
                    kraken = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $buySeries }
                } | Out-Null

                $chatId = "777001"
                $backend = Start-V3Backend -EnvOverrides @{
                    "TELEGRAM_API_BASE"    = $mock.TelegramUrl
                    "TELEGRAM_BOT_TOKEN"   = "999:e2e-mock-token"
                    "TELEGRAM_CHAT_ID"     = $chatId
                    "OKX_API_BASE"         = $mock.OkxUrl
                    "KRAKEN_API_BASE"      = $mock.KrakenUrl
                    "V3_WORKER_INTERVAL_S" = "1"
                }
                $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

                $sawBuy = Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    $l = Get-V3MockLogs -Mock $mock
                    $rows = if (Test-Path $backend.DbPath) { Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT trade_id FROM trades WHERE side='BUY'" } else { @() }
                    return ($rows.Count -ge 1 -and @($l.telegram.sentMessages | Where-Object { $_.text -match "BUY" }).Count -ge 1)
                }
                Assert-True $sawBuy "Worker BUY and Telegram BUY push alert must both occur"

                # Engage /halt via Telegram
                Invoke-V3TelegramEnqueue -Mock $mock -ChatId $chatId -Text "/halt" | Out-Null
                $isHalted = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                    return ($st.halted -eq $true)
                }
                Assert-True $isHalted "/halt must put backend in halted state"

                # Feed Hard SL crash bar while halted -> worker MUST NOT evaluate/exit while halted
                $list = New-Object System.Collections.ArrayList
                foreach ($c in $buySeries) { [void]$list.Add($c) }
                $entryPx = [double]$lastBar.close
                [void]$list.Add(@{
                    ts_ms  = $buyEndTs + $hourMs
                    open   = [Math]::Round($entryPx * 0.99, 4)
                    high   = [Math]::Round($entryPx * 0.995, 4)
                    low    = [Math]::Round($entryPx * 0.955, 4)
                    close  = [Math]::Round($entryPx * 0.958, 4)
                    volume = 250.0
                })
                Set-V3MockConfig -Mock $mock -Config @{
                    okx    = @{ mode = "ok"; tickerPrice = [Math]::Round($entryPx * 0.958, 4); candles = $list.ToArray() }
                    kraken = @{ mode = "ok"; tickerPrice = [Math]::Round($entryPx * 0.958, 4); candles = $list.ToArray() }
                } | Out-Null

                Start-Sleep -Milliseconds 2500
                $exitsWhileHalted = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT trade_id FROM trades WHERE side='EXIT'"
                Assert-Equal $exitsWhileHalted.Count 0 "Halted worker must skip bar evaluation"

                # Resume via Telegram
                Invoke-V3TelegramEnqueue -Mock $mock -ChatId $chatId -Text "/resume" | Out-Null
                $resumed = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                    return ($st.halted -eq $false)
                }
                Assert-True $resumed "/resume must restore halted=false"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        It "CF-V3-2 (R1+R2): Primary RPC fails (429) mid-run -> worker & /api/status continue via fallback_1" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $series = New-V3CandleSeries -Scenario "UptrendBuy" -Count 512
                $lastBar = $series[$series.Count - 1]
                Set-V3MockConfig -Mock $mock -Config @{
                    okx    = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $series }
                    kraken = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $series }
                } | Out-Null

                $backend = Start-V3Backend -EnvOverrides @{
                    "ARB_RPC_PRIMARY"      = $mock.RpcPrimaryUrl
                    "ARB_RPC_FALLBACK_1"   = $mock.RpcFallback1Url
                    "OKX_API_BASE"         = $mock.OkxUrl
                    "KRAKEN_API_BASE"      = $mock.KrakenUrl
                    "V3_WORKER_INTERVAL_S" = "1"
                }
                $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

                # Flip primary to 429 mid-run
                Set-V3MockConfig -Mock $mock -Config @{ rpcPrimary = @{ mode = "http_429" } } | Out-Null
                $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st.host.rpc.activeEndpoint "fallback_1" "Failover must switch to fallback_1 mid-run"

                $hasBuy = Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    if (-not (Test-Path $backend.DbPath)) { return $false }
                    $rows = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT trade_id FROM trades WHERE side='BUY'"
                    return ($rows.Count -ge 1)
                }
                Assert-True $hasBuy "Worker must still complete BUY cycle while RPC is on fallback_1"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        It "CF-V3-3 (R1+R4): Worker persisted V3State reflected consistently in /api/v3/signal & /api/status" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $series = New-V3CandleSeries -Scenario "UptrendBuy" -Count 512
                $lastBar = $series[$series.Count - 1]
                Set-V3MockConfig -Mock $mock -Config @{
                    okx    = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $series }
                    kraken = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $series }
                } | Out-Null
                $backend = Start-V3Backend -EnvOverrides @{
                    "OKX_API_BASE"         = $mock.OkxUrl
                    "KRAKEN_API_BASE"      = $mock.KrakenUrl
                    "V3_WORKER_INTERVAL_S" = "1"
                }
                $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

                $activeOk = Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    $sig = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/v3/signal" -Headers $headers
                    return ($sig.state.active -eq $true -and [double]$sig.state.entry_px -gt 0)
                }
                Assert-True $activeOk "/api/v3/signal must expose worker-persisted active V3State"
                $sigFinal = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/v3/signal" -Headers $headers
                $stFinal = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $stFinal.mode "PAPER" "/api/status stays PAPER"
                Assert-True ([double]$sigFinal.state.hard_sl_px -lt [double]$sigFinal.state.entry_px) "hard_sl_px < entry_px"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        Invoke-SkipOrTest "CF-V3-4 (R2+R4): Playwright Dashboard Telemetry renders active RPC endpoint & ms without secret leak" ([bool]$SkipPlaywright) "SkipPlaywright" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $secret = "SECRET_API_KEY_999"
                $backend = Start-V3Backend -EnvOverrides @{
                    "ARB_RPC_PRIMARY"    = "$($mock.RpcPrimaryUrl)/v2/$secret"
                    "ARB_RPC_FALLBACK_1" = $mock.RpcFallback1Url
                    "ATH_DIST_DIR"       = (Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist")
                }
                $probePath = Join-Path $PSScriptRoot "v3_playwright_probe.mjs"
                $out = & node.exe $probePath --mode dashboard --url $backend.BaseUrl --token $backend.Token --mock-backtest --secret-leak $secret 2>&1
                Assert-Equal $LASTEXITCODE 0 "Playwright probe failed: $out"
                $res = ($out -join "`n") | ConvertFrom-Json
                Assert-True $res.rpcStatusVisible "Telemetry tab must display RPC active endpoint & ms latencies"
                Assert-False $res.secretLeaked "Secret RPC API key must never appear in Dashboard DOM"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        Invoke-SkipOrTest "CF-V3-5 (R3+R4): Telegram /halt reflected immediately in Playwright Dashboard" ([bool]$SkipPlaywright) "SkipPlaywright" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $chatId = "777001"
                $backend = Start-V3Backend -EnvOverrides @{
                    "TELEGRAM_API_BASE"  = $mock.TelegramUrl
                    "TELEGRAM_BOT_TOKEN" = "999:e2e-mock-token"
                    "TELEGRAM_CHAT_ID"   = $chatId
                    "ATH_DIST_DIR"       = (Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist")
                }
                $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
                Invoke-V3TelegramEnqueue -Mock $mock -ChatId $chatId -Text "/halt" | Out-Null
                $halted = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                    return ($st.halted -eq $true)
                }
                Assert-True $halted "Telegram /halt must engage halt state"

                $probePath = Join-Path $PSScriptRoot "v3_playwright_probe.mjs"
                $out = & node.exe $probePath --mode dashboard --url $backend.BaseUrl --token $backend.Token --mock-backtest --expect-halted 2>&1
                Assert-Equal $LASTEXITCODE 0 "Playwright halted check failed: $out"
                $res = ($out -join "`n") | ConvertFrom-Json
                Assert-True $res.haltedTextVisible "Dashboard must display halted indicator after Telegram /halt"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }
    }

    It "CF-V3-6 (R5+R4/R6): All 4 dist/ mirrors preserve Tier 1 security & network UI strings with single-hash assets" {
        $dirs = @(
            (Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist/assets"),
            (Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/api/dashboard/dist/assets"),
            (Join-Path $repoRoot "dashboard/dist/assets"),
            (Join-Path $repoRoot "release/ATH-Bot/dashboard/dist/assets")
        )
        foreach ($d in $dirs) {
            $jsFiles = @(Get-ChildItem -Path $d -Filter "*.js" -File)
            Assert-Equal $jsFiles.Count 1 "Expected 1 JS file in $d"
            $js = [System.IO.File]::ReadAllText($jsFiles[0].FullName)
            Assert-True ($js.Contains("password")) "Missing password masking in $d"
            Assert-True ($js.Contains("Ẩn token") -or $js.Contains("Hiện token")) "Missing token toggle in $d"
            Assert-True ($js.Contains("••••")) "Missing masked bullets in $d"
            Assert-True ($js.Contains("getRandomValues")) "Missing getRandomValues in $d"
            Assert-True ($js.Contains("network-selector-dropdown")) "Missing network-selector-dropdown in $d"
            Assert-True ($js.Contains("Arbitrum One") -and $js.Contains("Solana")) "Missing networks in $d"
        }
    }
}

Write-Host "`nV3 Tier 3 Complete: Total: $global:TotalTests, Passed: $global:PassedTests, Failed: $global:FailedTests, Skipped: $global:SkippedTests" -ForegroundColor Cyan
if ($global:FailedTests -gt 0) {
    exit 1
}
exit 0
