# V3 Tier 1: Feature Coverage E2E Test Suite (25 Tests: T1-R1-1..5 to T1-R5-1..5)
# Opaque-box tests derived from ORIGINAL_REQUEST.md (R1-R5), PROJECT.md, and TEST_INFRA.md.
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
Write-Host " V3 TIER 1: 5-PILLAR FEATURE COVERAGE (25 TESTS)" -ForegroundColor Magenta
Write-Host "==========================================================" -ForegroundColor Magenta

# --------------------------------------------------------------------------------------------------
# R1: Autonomous V3 24/7 Worker & Dual Storage (T1-R1-1..5)
# --------------------------------------------------------------------------------------------------
Describe "R1: Autonomous V3 24/7 Worker & Dual Storage" {
    if ($SkipBinaryCheck) {
        Invoke-SkipOrTest "T1-R1-1: Worker auto-migrates argx.db with V3/ledger tables" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R1-2: Worker executes PAPER BUY without PRIVATE_KEY and broadcasts=0" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R1-3: Worker executes TRAILING_STOP EXIT with fee, gas, net PnL & equity row" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R1-4: Worker atomically writes paper-summary.json and updates /api/ledger" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R1-5: Dual storage mirrors v3_state, trades, and bot_events to Supabase" $true "SkipBinaryCheck" {}
    } else {
        $mock = $null
        $backend = $null
        try {
            $mock = Start-V3MockServer
            $hourMs = [int64]3600000
            $nowMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
            # Anchor UptrendBuy 9 hours in the past so rally + exit bars remain closed 1H bars
            $buyEndTs = ([int64][Math]::Floor($nowMs / $hourMs) - 9) * $hourMs
            $buySeries = New-V3CandleSeries -Scenario "UptrendBuy" -Count 512 -EndTsMs $buyEndTs
            $lastBuyBar = $buySeries[$buySeries.Count - 1]

            Set-V3MockConfig -Mock $mock -Config @{
                okx    = @{ mode = "ok"; tickerPrice = [double]$lastBuyBar.close; candles = $buySeries }
                kraken = @{ mode = "ok"; tickerPrice = [double]$lastBuyBar.close; candles = $buySeries }
            } | Out-Null

            $backend = Start-V3Backend -EnvOverrides @{
                "OKX_API_BASE"              = $mock.OkxUrl
                "KRAKEN_API_BASE"           = $mock.KrakenUrl
                "V3_WORKER_INTERVAL_S"      = "1"
                "SUPABASE_URL"              = $mock.SupabaseUrl
                "SUPABASE_SERVICE_ROLE_KEY" = "sb_e2e_service_role_secret"
            }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

            It "T1-R1-1: Worker auto-migrates argx.db with v3_state, trades, equity, events, cycles" {
                $okDb = Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    if (-not (Test-Path $backend.DbPath)) { return $false }
                    $tbls = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT name FROM sqlite_master WHERE type='table'"
                    $names = @($tbls | ForEach-Object { $_.name })
                    return ($names -contains "v3_state") -and ($names -contains "trades") -and ($names -contains "equity") -and ($names -contains "events") -and ($names -contains "cycles")
                }
                Assert-True $okDb "SQLite argx.db must contain migrated v3_state, trades, equity, events, cycles tables"
            }

            It "T1-R1-2: Worker evaluates UptrendBuy in PAPER mode without PRIVATE_KEY (BUY row, broadcasts=0)" {
                $hasBuy = Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    $rows = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT side, mode, fill_price_usd, value_usd FROM trades WHERE side='BUY'"
                    return ($rows.Count -ge 1)
                }
                Assert-True $hasBuy "Worker must persist PAPER BUY row in SQLite trades"
                $buys = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT side, mode, fill_price_usd, value_usd FROM trades WHERE side='BUY'"
                Assert-Equal $buys[0].mode "PAPER" "Trade mode must be PAPER"
                Assert-True ([double]$buys[0].value_usd -gt 0) "BUY value_usd must be positive"

                $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st.mode "PAPER" "Status mode must be PAPER"
                Assert-Equal ([int]$st.broadcasts) 0 "Paper worker must perform 0 chain broadcasts"
            }

            It "T1-R1-3: Worker evaluates rally + TRAILING_STOP EXIT with fee, gas, net PnL & equity snapshot" {
                $entryPx = [double]$lastBuyBar.close
                $rallyList = New-Object System.Collections.ArrayList
                foreach ($c in $buySeries) { [void]$rallyList.Add($c) }

                # Push 6 rally bars (+9% peak) then wait for worker to track peak_px
                $peakH = $entryPx
                for ($step = 1; $step -le 6; $step++) {
                    $c = [Math]::Round($entryPx * (1.0 + $step * 0.015), 4)
                    $h = [Math]::Round($c + 5.0, 4)
                    $peakH = $h
                    [void]$rallyList.Add(@{
                        ts_ms  = $buyEndTs + $step * $hourMs
                        open   = [Math]::Round($c - 5.0, 4)
                        high   = $h
                        low    = [Math]::Round($c - 6.0, 4)
                        close  = $c
                        volume = 150.0
                    })
                }
                $rallyArr = $rallyList.ToArray()
                Set-V3MockConfig -Mock $mock -Config @{
                    okx    = @{ mode = "ok"; tickerPrice = [double]$rallyArr[$rallyArr.Count - 1].close; candles = $rallyArr }
                    kraken = @{ mode = "ok"; tickerPrice = [double]$rallyArr[$rallyArr.Count - 1].close; candles = $rallyArr }
                } | Out-Null

                $peakTracked = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    $vs = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT state_json FROM v3_state WHERE id=1"
                    if ($vs.Count -eq 0) { return $false }
                    $obj = $vs[0].state_json | ConvertFrom-Json
                    return ($obj.active -eq $true -and [double]$obj.peak_px -ge ($entryPx * 1.04))
                }
                Assert-True $peakTracked "Worker must track elevated peak_px >= +4% trailing activation"

                # Now append TrailingStop exit bar (-3.5% from peak)
                $stopHit = [Math]::Round($peakH * 0.965, 4)
                $exitBar = @{
                    ts_ms  = $buyEndTs + 7 * $hourMs
                    open   = [Math]::Round($peakH - 10.0, 4)
                    high   = [Math]::Round($peakH - 5.0, 4)
                    low    = $stopHit
                    close  = [Math]::Round($stopHit + 5.0, 4)
                    volume = 200.0
                }
                [void]$rallyList.Add($exitBar)
                $exitArr = $rallyList.ToArray()
                Set-V3MockConfig -Mock $mock -Config @{
                    okx    = @{ mode = "ok"; tickerPrice = [double]$exitBar.close; candles = $exitArr }
                    kraken = @{ mode = "ok"; tickerPrice = [double]$exitBar.close; candles = $exitArr }
                } | Out-Null

                $hasExit = Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    $rows = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT side, pool_fee_bps, gas_usd, realized_pnl_usd FROM trades WHERE side='EXIT'"
                    return ($rows.Count -ge 1)
                }
                Assert-True $hasExit "Worker must persist EXIT trade row on trailing stop trigger"
                $exits = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT side, gas_usd, realized_pnl_usd FROM trades WHERE side='EXIT'"
                Assert-True ([double]$exits[0].gas_usd -gt 0) "EXIT row must record L2 gas_usd > 0"
                Assert-True ([double]$exits[0].realized_pnl_usd -gt 0) "Winning trailing exit must record positive realized_pnl_usd"

                $eqRows = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT total_usd FROM equity ORDER BY at_ms DESC LIMIT 1"
                Assert-True ($eqRows.Count -ge 1) "Worker must insert snapshot into SQLite equity table"
                Assert-True ([double]$eqRows[0].total_usd -gt 1000.0) "Equity snapshot must reflect profitable exit"
            }

            It "T1-R1-4: Worker atomically writes paper-summary.json and updates /api/ledger" {
                Assert-True (Test-Path $backend.SummaryPath) "paper-summary.json must exist at $($backend.SummaryPath)"
                $summary = ([System.IO.File]::ReadAllText($backend.SummaryPath)) | ConvertFrom-Json
                Assert-Equal $summary.mode "PAPER" "paper-summary.json mode must be PAPER"
                Assert-True ([int]$summary.trades -ge 1) "paper-summary.json trades >= 1"
                Assert-True ([double]$summary.finalEquityUsd -gt [double]$summary.initialEquityUsd) "finalEquityUsd > initialEquityUsd"

                $ledger = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/ledger" -Headers $headers
                Assert-True ($ledger.rows.Count -ge 2) "/api/ledger must include BUY + EXIT trade rows"
            }

            It "T1-R1-5: Dual storage mirrors v3_state, trades, and bot_events to Supabase REST" {
                $sbOk = Wait-V3Condition -TimeoutMs 8000 -Predicate {
                    $l = Get-V3MockLogs -Mock $mock
                    return ($l.supabase.v3State.Count -ge 1 -and $l.supabase.trades.Count -ge 1 -and $l.supabase.botEvents.Count -ge 1)
                }
                Assert-True $sbOk "Mock Supabase must receive v3_state, trades, and bot_events POSTs"
            }
        } finally {
            if ($backend) { Stop-V3Backend $backend }
            if ($mock) { Stop-V3MockServer $mock }
        }
    }
}

# --------------------------------------------------------------------------------------------------
# R2: Mid-Flight Multi-RPC Auto-Failover (T1-R2-1..5)
# --------------------------------------------------------------------------------------------------
Describe "R2: Mid-Flight Multi-RPC Auto-Failover" {
    if ($SkipBinaryCheck) {
        Invoke-SkipOrTest "T1-R2-1: ARB_RPC_PRIMARY -> FALLBACK_1 -> FALLBACK_2 wired in /api/status" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R2-2: /api/status exposes per-endpoint latencyMs >= 0 and up=true" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R2-3: Mid-flight failover on HTTP 429 switches activeEndpoint to fallback_1" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R2-4: Mid-flight failover on HTTP 503 switches activeEndpoint to fallback_2" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R2-5: Primary recovery restores activeEndpoint back to primary" $true "SkipBinaryCheck" {}
    } else {
        $mock = $null
        $backend = $null
        try {
            $mock = Start-V3MockServer
            $backend = Start-V3Backend -EnvOverrides @{
                "ARB_RPC_PRIMARY"          = $mock.RpcPrimaryUrl
                "ARB_RPC_FALLBACK_1"       = $mock.RpcFallback1Url
                "ARB_RPC_FALLBACK_2"       = $mock.RpcFallback2Url
                "RPC_RECOVERY_COOLDOWN_MS" = "2000"
            }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

            It "T1-R2-1: ARB_RPC_PRIMARY -> FALLBACK_1 -> FALLBACK_2 wiring exposes activeEndpoint='primary' and 3 endpoints" {
                $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st.host.rpc.activeEndpoint "primary" "Initial activeEndpoint must be primary"
                Assert-Equal $st.host.rpc.endpoints.Count 3 "host.rpc.endpoints must contain 3 configured RPC endpoints"
            }

            It "T1-R2-2: /api/status exposes numeric latencyMs >= 0 and up=true per healthy endpoint" {
                $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                foreach ($ep in $st.host.rpc.endpoints) {
                    Assert-Equal $ep.up $true "Endpoint $($ep.label) must report up=true"
                    Assert-True ($null -ne $ep.latencyMs -and [double]$ep.latencyMs -ge 0) "Endpoint $($ep.label) latencyMs must be >= 0"
                }
            }

            It "T1-R2-3: Mid-flight failover on HTTP 429 from primary switches to fallback_1" {
                Set-V3MockConfig -Mock $mock -Config @{ rpcPrimary = @{ mode = "http_429" } } | Out-Null
                $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st.host.rpc.activeEndpoint "fallback_1" "HTTP 429 on primary must fail over to fallback_1"
                $l = Get-V3MockLogs -Mock $mock
                Assert-True ($l.rpc.fallback1.Count -ge 1) "fallback_1 must receive RPC traffic after primary 429"
            }

            It "T1-R2-4: Mid-flight failover on HTTP 503 from fallback_1 switches to fallback_2" {
                Set-V3MockConfig -Mock $mock -Config @{
                    rpcPrimary   = @{ mode = "http_429" }
                    rpcFallback1 = @{ mode = "http_503" }
                } | Out-Null
                $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st.host.rpc.activeEndpoint "fallback_2" "HTTP 503 on fallback_1 must fail over to fallback_2"
                $l = Get-V3MockLogs -Mock $mock
                Assert-True ($l.rpc.fallback2.Count -ge 1) "fallback_2 must serve RPC traffic"
            }

            It "T1-R2-5: Restoring primary to 200 recovers activeEndpoint back to primary after cooldown" {
                Set-V3MockConfig -Mock $mock -Config @{
                    rpcPrimary   = @{ mode = "ok" }
                    rpcFallback1 = @{ mode = "ok" }
                    rpcFallback2 = @{ mode = "ok" }
                } | Out-Null
                $recovered = Wait-V3Condition -TimeoutMs 15000 -PollMs 500 -Predicate {
                    $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                    return ($st.host.rpc.activeEndpoint -eq "primary")
                }
                Assert-True $recovered "activeEndpoint must recover back to primary once healthy"
            }
        } finally {
            if ($backend) { Stop-V3Backend $backend }
            if ($mock) { Stop-V3MockServer $mock }
        }
    }
}

# --------------------------------------------------------------------------------------------------
# R3: 2-Way Telegram Command & Push Alert Center (T1-R3-1..5)
# --------------------------------------------------------------------------------------------------
Describe "R3: 2-Way Telegram Command & Push Alert Center" {
    if ($SkipBinaryCheck) {
        Invoke-SkipOrTest "T1-R3-1: Authorized /v3 command replies with V3 state & armor summary" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R3-2: Authorized /pnl command replies with equity & PnL summary" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R3-3: Authorized /halt creates HALT file and status reports halted=true" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R3-4: Authorized /resume removes HALT file and status reports halted=false" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R3-5: Push alerts sent automatically for BUY and TRAILING_STOP events" $true "SkipBinaryCheck" {}
    } else {
        $mock = $null
        $backend = $null
        try {
            $mock = Start-V3MockServer
            $hourMs = [int64]3600000
            $nowMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
            $buyEndTs = ([int64][Math]::Floor($nowMs / $hourMs) - 9) * $hourMs
            $buySeries = New-V3CandleSeries -Scenario "UptrendBuy" -Count 512 -EndTsMs $buyEndTs
            $lastBuyBar = $buySeries[$buySeries.Count - 1]

            Set-V3MockConfig -Mock $mock -Config @{
                okx    = @{ mode = "ok"; tickerPrice = [double]$lastBuyBar.close; candles = $buySeries }
                kraken = @{ mode = "ok"; tickerPrice = [double]$lastBuyBar.close; candles = $buySeries }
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

            It "T1-R3-5: Worker sends automatic Telegram push alerts for BUY and TRAILING_STOP" {
                $sawBuyAlert = Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    $l = Get-V3MockLogs -Mock $mock
                    return (@($l.telegram.sentMessages | Where-Object { $_.text -match "BUY" }).Count -ge 1)
                }
                Assert-True $sawBuyAlert "Telegram must receive automatic BUY push alert"

                # Advance to TRAILING_STOP
                $entryPx = [double]$lastBuyBar.close
                $list = New-Object System.Collections.ArrayList
                foreach ($c in $buySeries) { [void]$list.Add($c) }
                $peakH = $entryPx
                for ($s = 1; $s -le 6; $s++) {
                    $c = [Math]::Round($entryPx * (1.0 + $s * 0.015), 4)
                    $peakH = [Math]::Round($c + 5.0, 4)
                    [void]$list.Add(@{ ts_ms = $buyEndTs + $s * $hourMs; open = $c - 5; high = $peakH; low = $c - 6; close = $c; volume = 140 })
                }
                Set-V3MockConfig -Mock $mock -Config @{
                    okx    = @{ mode = "ok"; tickerPrice = $peakH; candles = $list.ToArray() }
                    kraken = @{ mode = "ok"; tickerPrice = $peakH; candles = $list.ToArray() }
                } | Out-Null
                Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    $vs = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT state_json FROM v3_state WHERE id=1"
                    if ($vs.Count -eq 0) { return $false }
                    $obj = $vs[0].state_json | ConvertFrom-Json
                    return ($obj.active -eq $true -and [double]$obj.peak_px -ge ($entryPx * 1.04))
                } | Out-Null

                [void]$list.Add(@{
                    ts_ms  = $buyEndTs + 7 * $hourMs
                    open   = [Math]::Round($peakH - 10, 4)
                    high   = [Math]::Round($peakH - 5, 4)
                    low    = [Math]::Round($peakH * 0.965, 4)
                    close  = [Math]::Round($peakH * 0.968, 4)
                    volume = 190
                })
                Set-V3MockConfig -Mock $mock -Config @{
                    okx    = @{ mode = "ok"; tickerPrice = [Math]::Round($peakH * 0.968, 4); candles = $list.ToArray() }
                    kraken = @{ mode = "ok"; tickerPrice = [Math]::Round($peakH * 0.968, 4); candles = $list.ToArray() }
                } | Out-Null

                $sawTrailAlert = Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    $l = Get-V3MockLogs -Mock $mock
                    return (@($l.telegram.sentMessages | Where-Object { $_.text -match "TRAILING_STOP" }).Count -ge 1)
                }
                Assert-True $sawTrailAlert "Telegram must receive automatic TRAILING_STOP push alert"
            }

            It "T1-R3-1: Authorized /v3 command replies with live V3 state and armor summary" {
                $beforeCount = (Get-V3MockLogs -Mock $mock).telegram.sentMessages.Count
                Invoke-V3TelegramEnqueue -Mock $mock -ChatId $chatId -Text "/v3" | Out-Null
                $got = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    $l = Get-V3MockLogs -Mock $mock
                    $tail = @($l.telegram.sentMessages | Select-Object -Skip $beforeCount)
                    return (@($tail | Where-Object { $_.text -match "V3|EMA|Equity|Armor" }).Count -ge 1)
                }
                Assert-True $got "Telegram /v3 must produce a reply with V3 metrics"
            }

            It "T1-R3-2: Authorized /pnl command replies with realized PnL & win/loss stats" {
                $beforeCount = (Get-V3MockLogs -Mock $mock).telegram.sentMessages.Count
                Invoke-V3TelegramEnqueue -Mock $mock -ChatId $chatId -Text "/pnl" | Out-Null
                $got = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    $l = Get-V3MockLogs -Mock $mock
                    $tail = @($l.telegram.sentMessages | Select-Object -Skip $beforeCount)
                    return (@($tail | Where-Object { $_.text -match "PnL|Equity|Win|PAPER" }).Count -ge 1)
                }
                Assert-True $got "Telegram /pnl must reply with PnL/equity summary"
            }

            It "T1-R3-3: Authorized /halt creates HALT file and /api/status reports halted=true" {
                Invoke-V3TelegramEnqueue -Mock $mock -ChatId $chatId -Text "/halt" | Out-Null
                $halted = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    if (-not (Test-Path $backend.HaltPath)) { return $false }
                    $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                    return ($st.halted -eq $true)
                }
                Assert-True $halted "/halt must write HALT file and /api/status must report halted=true"
            }

            It "T1-R3-4: Authorized /resume deletes HALT file and /api/status reports halted=false" {
                Invoke-V3TelegramEnqueue -Mock $mock -ChatId $chatId -Text "/resume" | Out-Null
                $resumed = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    if (Test-Path $backend.HaltPath) { return $false }
                    $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                    return ($st.halted -eq $false)
                }
                Assert-True $resumed "/resume must delete HALT file and /api/status must report halted=false"
            }
        } finally {
            if ($backend) { Stop-V3Backend $backend }
            if ($mock) { Stop-V3MockServer $mock }
        }
    }
}

# --------------------------------------------------------------------------------------------------
# R4: Historical Backtest API, Equity Curve & Chart Overlays (T1-R4-1..5)
# --------------------------------------------------------------------------------------------------
Describe "R4: Historical Backtest API, Equity Curve & Chart Overlays" {
    if ($SkipBinaryCheck) {
        Invoke-SkipOrTest "T1-R4-1: GET /api/v3/backtest returns 200 OK with V3/1H/warmupRequired schema" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R4-2: Backtest summary includes Win Rate, Max DD, Profit Factor, Return %" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R4-3: Backtest equityCurve includes time, close, ema168, ema480, v3EquityUsd, buyHoldEquityUsd" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R4-4: Backtest trades[] includes entry/exit timestamps, prices, fee, gas, netPnlUsd, reason" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T1-R4-5: Playwright renders Overview EMA168/480 overlays and Backtest tab cleanly" $true "SkipBinaryCheck" {}
    } else {
        $mock = $null
        $backend = $null
        try {
            $mock = Start-V3MockServer
            $series = New-V3CandleSeries -Scenario "UptrendBuyAndTrailingExit"
            $lastBar = $series[$series.Count - 1]
            Set-V3MockConfig -Mock $mock -Config @{
                okx    = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $series }
                kraken = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $series }
            } | Out-Null

            $backend = Start-V3Backend -EnvOverrides @{
                "OKX_API_BASE"    = $mock.OkxUrl
                "KRAKEN_API_BASE" = $mock.KrakenUrl
                "ATH_DIST_DIR"    = (Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist")
            }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $script:btCache = $null

            It "T1-R4-1: GET /api/v3/backtest with Bearer token returns 200 OK & V3/1H metadata" {
                $script:btCache = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/v3/backtest?bars=1000" -Headers $headers
                $bt = $script:btCache
                Assert-Equal $bt.strategyVersion "V3" "strategyVersion must be V3"
                Assert-Equal $bt.timeframe "1H" "timeframe must be 1H"
                Assert-Equal ([int]$bt.warmupRequired) 505 "warmupRequired must be 505"
                Assert-Equal $bt.warmupReady $true "warmupReady must be true for >= 505 bars"
                Assert-True ($bt.sources.Count -ge 1) "sources array must be populated"
            }

            It "T1-R4-2: Backtest summary exposes Win Rate %, Max DD %, Profit Factor & Buy&Hold metrics" {
                $bt = if ($null -ne $script:btCache) { $script:btCache } else { Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/v3/backtest?bars=1000" -Headers $headers }
                $s = $bt.summary
                Assert-True ($null -ne $s.initialEquityUsd) "initialEquityUsd present"
                Assert-True ($null -ne $s.finalEquityUsd) "finalEquityUsd present"
                Assert-True ($null -ne $s.buyHoldFinalUsd) "buyHoldFinalUsd present"
                Assert-True ($null -ne $s.returnPct) "returnPct present"
                Assert-True ($null -ne $s.buyHoldReturnPct) "buyHoldReturnPct present"
                Assert-True ($null -ne $s.winRatePct) "winRatePct present"
                Assert-True ($null -ne $s.maxDrawdownPct) "maxDrawdownPct present"
                Assert-True ($null -ne $s.profitFactor) "profitFactor present"
                Assert-True ([int]$s.totalTrades -ge 1) "UptrendBuyAndTrailingExit must produce >= 1 trade"
            }

            It "T1-R4-3: Backtest equityCurve points include time, close, ema168, ema480, v3EquityUsd, buyHoldEquityUsd" {
                $bt = if ($null -ne $script:btCache) { $script:btCache } else { Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/v3/backtest?bars=1000" -Headers $headers }
                Assert-True ($bt.equityCurve.Count -ge 505) "equityCurve must have >= 505 points"
                $pt = $bt.equityCurve[$bt.equityCurve.Count - 1]
                Assert-True ($null -ne $pt.time -and [int64]$pt.time -gt 0) "point time present"
                Assert-True ([double]$pt.close -gt 0) "point close > 0"
                Assert-True ([double]$pt.ema168 -gt 0) "point ema168 > 0"
                Assert-True ([double]$pt.ema480 -gt 0) "point ema480 > 0"
                Assert-True ([double]$pt.v3EquityUsd -gt 0) "point v3EquityUsd > 0"
                Assert-True ([double]$pt.buyHoldEquityUsd -gt 0) "point buyHoldEquityUsd > 0"
            }

            It "T1-R4-4: Backtest trades[] log entries expose entry/exit, fee, gas, netPnlUsd & TRAILING_STOP reason" {
                $bt = if ($null -ne $script:btCache) { $script:btCache } else { Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/v3/backtest?bars=1000" -Headers $headers }
                Assert-True ($bt.trades.Count -ge 1) "trades array must contain >= 1 trade"
                $t = $bt.trades[0]
                Assert-True ([int64]$t.exitTime -gt [int64]$t.entryTime) "exitTime > entryTime"
                Assert-True ([double]$t.entryPx -gt 0 -and [double]$t.exitPx -gt 0) "entryPx & exitPx > 0"
                Assert-True ([double]$t.feeUsd -gt 0) "feeUsd > 0"
                Assert-True ([double]$t.gasUsd -gt 0) "gasUsd > 0"
                Assert-True ([double]$t.netPnlUsd -gt 0) "netPnlUsd > 0"
                Assert-Equal $t.reason "TRAILING_STOP" "Trade exit reason must be TRAILING_STOP"
            }

            Invoke-SkipOrTest "T1-R4-5: Playwright renders Overview EMA168/480 overlays & Backtest tab with 0 errors" ([bool]$SkipPlaywright) "SkipPlaywright" {
                $probePath = Join-Path $PSScriptRoot "v3_playwright_probe.mjs"
                $out = & node.exe $probePath --mode dashboard --url $backend.BaseUrl --token $backend.Token 2>&1
                Assert-Equal $LASTEXITCODE 0 "Playwright probe failed (exit $LASTEXITCODE): $out"
                $res = ($out -join "`n") | ConvertFrom-Json
                Assert-Equal $res.ok $true "Playwright dashboard probe ok must be true"
                Assert-Equal $res.consoleErrors.Count 0 "Zero console errors expected"
                Assert-Equal $res.pageErrors.Count 0 "Zero page errors expected"
                Assert-True $res.hasEmaLegend "Overview chart must render EMA 168 / EMA 480 legend"
                Assert-True $res.overviewCanvasOk "Overview .lwc canvas must render with non-zero box"
                Assert-True $res.backtestCanvasOk "Backtest view must render Equity Curve canvas"
            }
        } finally {
            if ($backend) { Stop-V3Backend $backend }
            if ($mock) { Stop-V3MockServer $mock }
        }
    }
}

# --------------------------------------------------------------------------------------------------
# R5: Desktop Launcher Contract, CI/CD & Clean dist/ Sync (T1-R5-1..5)
# --------------------------------------------------------------------------------------------------
Describe "R5: Desktop Launcher Contract, CI/CD & Clean dist/ Sync" {
    $uiPath = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/ui.html"
    $settingsPath = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/settings.rs"
    $ciPath = Join-Path $repoRoot ".github/workflows/ci.yml"

    It "T1-R5-1: launcher/src/ui.html preserves all 47 original DOM IDs" {
        Assert-True (Test-Path $uiPath) "launcher/src/ui.html must exist"
        $html = [System.IO.File]::ReadAllText($uiPath)
        $expectedIds = @(
            "tab-control", "tab-settings", "hdr-status", "hdr-mode", "hdr-status-text",
            "panel-control", "btn-start", "btn-stop", "btn-restart", "btn-dashboard",
            "kpi-status", "kpi-network", "kpi-mode", "kpi-port", "kpi-wallet",
            "log-count", "btn-autoscroll", "btn-clear-logs", "log-container",
            "panel-settings", "settings-banner", "settings-banner-text",
            "in-network", "in-mode", "in-confirm", "in-wallet", "btn-toggle-wallet",
            "btn-copy-wallet", "in-privkey", "btn-derive", "in-rpc-primary",
            "in-rpc-fallback", "in-host", "in-port", "in-token", "btn-gen-token",
            "btn-toggle-token", "btn-copy-token", "in-tg-token", "in-tg-chat",
            "in-slippage", "in-quote-age", "in-dev-bps", "readiness-list",
            "btn-clear-key", "btn-reload-env", "btn-save-env"
        )
        foreach ($id in $expectedIds) {
            Assert-True ($html.Contains("id=`"$id`"")) "Missing preserved DOM ID '$id' in ui.html"
        }
    }

    It "T1-R5-2: launcher/src/ui.html preserves 10 original sendIpc commands and 5 callbacks" {
        $html = [System.IO.File]::ReadAllText($uiPath)
        $cmds = @("init", "start_bot", "stop_bot", "restart_bot", "open_dashboard", "load_settings", "gen_token", "derive_address", "save_settings", "clear_private_key")
        foreach ($c in $cmds) {
            Assert-Match $html "sendIpc\s*\(\s*`"$c`"" "Missing sendIpc(`"$c`") in ui.html"
        }
        $cbs = @("__ATH_ON_STATE__", "__ATH_ON_SETTINGS__", "__ATH_ON_TOKEN__", "__ATH_ON_DERIVE__", "__ATH_ON_SAVE_RESULT__")
        foreach ($cb in $cbs) {
            Assert-True ($html.Contains($cb)) "Missing callback $cb in ui.html"
        }
    }

    It "T1-R5-3: Launcher ui.html & settings.rs include V3/Cloud/Multi-RPC inputs & 1-click connectivity test" {
        $html = [System.IO.File]::ReadAllText($uiPath)
        $rs = [System.IO.File]::ReadAllText($settingsPath)
        Assert-True ($html.Contains("test_connectivity")) "ui.html must invoke sendIpc('test_connectivity')"
        Assert-True ($html.Contains("__ATH_ON_CONNECTIVITY_TEST__")) "ui.html must define __ATH_ON_CONNECTIVITY_TEST__"
        Assert-Match $html "Kiểm tra RPC" "ui.html must render 'Kiểm tra RPC & Telegram' button"
        Assert-Match $html "(supabase|SUPABASE_URL)" "ui.html must include Supabase URL input"
        Assert-Match $html "(arb-rpc|arbRpc|ARB_RPC)" "ui.html must include ARB_RPC inputs"
        Assert-True ($rs.Contains("v3_hard_sl_bps") -and $rs.Contains("supabase_service_role_key") -and $rs.Contains("execution_mode")) "settings.rs must support V3 & Supabase fields"
    }

    It "T1-R5-4: .github/workflows/ci.yml exists and covers v3_engine, api, launcher, and 07_dashboard" {
        Assert-True (Test-Path $ciPath) ".github/workflows/ci.yml must exist"
        $yml = [System.IO.File]::ReadAllText($ciPath)
        Assert-Match $yml "windows-latest" "CI workflow must run on windows-latest"
        Assert-Match $yml "v3_engine" "CI workflow must test v3_engine"
        Assert-Match $yml "cargo\s+check.*-p\s+api" "CI workflow must check -p api"
        Assert-Match $yml "cargo\s+test.*-p\s+launcher" "CI workflow must test -p launcher"
        Assert-Match $yml "typecheck" "CI workflow must run dashboard typecheck"
        Assert-Match $yml "build" "CI workflow must run dashboard build"
    }

    It "T1-R5-5: Clean dist/ mirror parity across 07_dashboard, api/dashboard, dashboard, and release/ATH-Bot" {
        $srcDist = Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist"
        $targets = @(
            $srcDist,
            (Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/api/dashboard/dist"),
            (Join-Path $repoRoot "dashboard/dist"),
            (Join-Path $repoRoot "release/ATH-Bot/dashboard/dist")
        )
        $srcIndex = Join-Path $srcDist "index.html"
        Assert-True (Test-Path $srcIndex) "Source 07_dashboard/dist/index.html must exist"
        $srcHash = (Get-FileHash -Path $srcIndex -Algorithm SHA256).Hash

        foreach ($dir in $targets) {
            $idx = Join-Path $dir "index.html"
            Assert-True (Test-Path $idx) "Missing index.html in $dir"
            $h = (Get-FileHash -Path $idx -Algorithm SHA256).Hash
            Assert-Equal $h $srcHash "index.html SHA-256 mismatch in $dir"

            $assetsDir = Join-Path $dir "assets"
            $jsCount = @(Get-ChildItem -Path $assetsDir -Filter "*.js" -File).Count
            $cssCount = @(Get-ChildItem -Path $assetsDir -Filter "*.css" -File).Count
            Assert-Equal $jsCount 1 "Expected strictly 1 JS bundle in $assetsDir (no stale hashes), found $jsCount"
            Assert-Equal $cssCount 1 "Expected strictly 1 CSS bundle in $assetsDir (no stale hashes), found $cssCount"
        }
    }
}

Write-Host "`nV3 Tier 1 Complete: Total: $global:TotalTests, Passed: $global:PassedTests, Failed: $global:FailedTests, Skipped: $global:SkippedTests" -ForegroundColor Cyan
if ($global:FailedTests -gt 0) {
    exit 1
}
exit 0
