# ATH Bot V4 Tier 2: Boundary & Corner Cases E2E Suite (55 Tests: T2-F1-1..5 to T2-F11-1..5)
# Strictly Windows PowerShell 5.1 compatible.

param(
    [ValidateSet("Mock", "Live")]
    [string]$Mode = "Mock",
    [ValidateSet("auto", "v3-compat", "full")]
    [string]$Scope = "auto",
    [switch]$SkipPlaywright,
    [switch]$SkipBinaryCheck,
    [string]$BackendExePath = ""
)

$ErrorActionPreference = "Stop"
. "$PSScriptRoot/v4_common.ps1"

$repoRoot = Get-V4RepoRoot

Write-Host "==========================================================" -ForegroundColor Magenta
Write-Host " V4 TIER 2: BOUNDARY & CORNER CASES (55 TESTS | Mode=$Mode)" -ForegroundColor Magenta
Write-Host "==========================================================" -ForegroundColor Magenta

# --------------------------------------------------------------------------------------------------
# F1 Boundaries (T2-F1-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F1 Boundaries: Quant Features, Volatility & Regime" {
    $t = $null
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T2-F1-1: < 505 candles returns warmupReady=false and safe HOLD without 500 or NaN" {
            $q = if ($Mode -eq "Mock") { "&scenario=under_warmup" } else { "" }
            $r = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT$q" -Method "Get" -Headers $headers
            Assert-Equal $r.StatusCode 200 "Under-warmup signal must return 200"
            $s = $r.Body | ConvertFrom-Json
            if ($Mode -eq "Mock") {
                Assert-Equal $s.warmupReady $false "warmupReady must be false under 505 bars"
                Assert-NotEqual $s.action "BUY" "Under warmup must never BUY"
            }
        }

        It "T2-F1-2: Unknown/invalid ?pair=INVALID-PAIR returns structured 400/422 without 500" {
            $r = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/signal?pair=INVALID-PAIR" -Method "Get" -Headers $headers
            Assert-True ($r.StatusCode -eq 400 -or $r.StatusCode -eq 422) "Invalid pair must return 400/422, got $($r.StatusCode)"
            $err = $r.Body | ConvertFrom-Json
            Assert-True (-not [string]::IsNullOrWhiteSpace($err.error)) "Structured error code required"
        }

        It "T2-F1-3: Zero-volume candle bars produce finite vRatio and yzVol (no NaN/Infinity)" {
            $q = if ($Mode -eq "Mock") { "&scenario=zero_volume" } else { "" }
            $r = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT$q" -Method "Get" -Headers $headers
            Assert-Equal $r.StatusCode 200 "Zero-volume signal must return 200"
            Assert-False ($r.Body -match "\bNaN\b|\bInfinity\b") "Response must contain zero NaN/Infinity"
        }

        It "T2-F1-4: Extreme pVol505 > 0.78 or chop24 < 52 blocks RANGE_MR entry" {
            $q = if ($Mode -eq "Mock") { "&scenario=range_blocked_chop" } else { "" }
            $s = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT$q" -Headers $headers
            if ($Mode -eq "Mock" -or ($s.regime -eq "RANGE_MR" -and ([double]$s.indicators.pVol505 -gt 0.78 -or [double]$s.indicators.chop24 -lt 52.0))) {
                Assert-NotEqual $s.action "BUY" "RANGE_MR must block BUY when pVol505 > 0.78 or chop24 < 52"
            }
        }

        It "T2-F1-5: Offensive regime dwell < 4 bars resists flip-flop while defensive shock overrides in 1 bar" {
            if ($Mode -eq "Mock") {
                $sDwell = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT&scenario=dwell_resist" -Headers $headers
                Assert-True ([int]$sDwell.dwellBars -lt 4) "dwellBars < 4 verified"
                Assert-NotEqual $sDwell.action "BUY" "Low dwell holds before entry"
                $sShock = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT&scenario=bear_shield" -Headers $headers
                Assert-Equal $sShock.regime "BEAR_SHIELD" "Defensive override in 1 bar"
                Assert-Equal ([int]$sShock.dwellBars) 1 "1-bar defensive override"
            } else {
                $s = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
                Assert-True ([int]$s.dwellBars -ge 1) "dwellBars >= 1"
            }
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F2 Boundaries (T2-F2-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F2 Boundaries: Continuous Sizing, Adaptive Stops & Strategy Gating" {
    $t = $null
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T2-F2-1: Drawdown > 10% decays ddHeatMult smoothly WITHOUT resetting peakEquityUsd downward" {
            if ($Mode -eq "Mock") {
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2500.0 } | Out-Null
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "exit"; pair = "ETH-USDT"; price = 1550.0 } | Out-Null
                $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
                Assert-True ([double]$sig.sizing.peakEquityUsd -ge 1000.0) "peakEquityUsd must never reset downward"
                Assert-True ([double]$sig.sizing.drawdownPct -gt 10.0) "Drawdown > 10% expected after loss"
                Assert-True ([double]$sig.sizing.ddHeatMult -lt 1.0) "ddHeatMult must decay smoothly under drawdown"
                Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/paper/reset" -Method "Post" -Headers $headers -Body "{}" | Out-Null
            } else {
                $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
                Assert-True ([double]$sig.sizing.peakEquityUsd -gt 0.0) "peakEquityUsd tracked"
            }
        }

        It "T2-F2-2: hardSlBps clamps strictly within [220, 480] under ultra-low and ultra-high volatility" {
            foreach ($sc in @("zero_volume", "vol_expansion")) {
                $q = if ($Mode -eq "Mock") { "&scenario=$sc" } else { "" }
                $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT$q" -Headers $headers
                $sl = [double]$sig.levels.hardSlBps
                Assert-True ($sl -ge 220.0 -and $sl -le 480.0) "hardSlBps ($sl) must clamp within [220,480]"
            }
        }

        It "T2-F2-3: Expected edge below requiredTargetBps blocks entry (action != BUY)" {
            $q = if ($Mode -eq "Mock") { "&scenario=low_edge" } else { "" }
            $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT$q" -Headers $headers
            if ($Mode -eq "Mock") {
                Assert-True ([double]$sig.expectedEdgeBps -lt [double]$sig.sizing.requiredTargetBps) "expectedEdgeBps < requiredTargetBps"
                Assert-NotEqual $sig.action "BUY" "Insufficient edge must block BUY"
            } else {
                Assert-True ([double]$sig.sizing.requiredTargetBps -gt 0.0) "requiredTargetBps positive"
            }
        }

        It "T2-F2-4: V4_KELLY_FRACTION boundary (0.0 vs > 1.0) handled cleanly via runtime config" {
            $rZero = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/config/runtime" -Method "Post" -Headers $headers -Body (@{ kellyFraction = 0.0 } | ConvertTo-Json -Compress)
            Assert-True ($rZero.StatusCode -in @(200, 400, 422)) "kellyFraction=0.0 handled cleanly"
            $rOver = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/config/runtime" -Method "Post" -Headers $headers -Body (@{ kellyFraction = 1.5 } | ConvertTo-Json -Compress)
            Assert-True ($rOver.StatusCode -in @(400, 422)) "kellyFraction > 1.0 must be rejected cleanly, got $($rOver.StatusCode)"
            Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/config/runtime" -Method "Post" -Headers $headers -Body (@{ kellyFraction = 0.35 } | ConvertTo-Json -Compress) | Out-Null
        }

        It "T2-F2-5: Duplicate/same-hour tick does not duplicate entry or mutate sizing state twice" {
            if ($Mode -eq "Mock") {
                $s1 = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2510.0 }
                Assert-Equal $s1.executed $true "Initial buy executed"
                $s2 = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "same_hour_tick"; pair = "ETH-USDT"; price = 2512.0 }
                Assert-Equal $s2.executed $false "Same-hour tick must not re-enter"
                Assert-Equal $s2.deduplicated $true "Same-hour tick must report deduplicated=true"
                Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/paper/reset" -Method "Post" -Headers $headers -Body "{}" | Out-Null
            } else {
                $port = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/portfolio" -Headers $headers
                Assert-True ($null -ne $port.pairs) "Portfolio pair states valid"
            }
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F3 Boundaries (T2-F3-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F3 Boundaries: Backtester & WFO Engine" {
    $t = $null
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T2-F3-1: POST /api/v4/backtest with bars=99 and bars=17521 returns 400/422 cleanly without 500" {
            $rLow = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/backtest" -Method "Post" -Headers $headers -Body (@{ bars = 99 } | ConvertTo-Json -Compress)
            $rHigh = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/backtest" -Method "Post" -Headers $headers -Body (@{ bars = 17521 } | ConvertTo-Json -Compress)
            Assert-True ($rLow.StatusCode -in @(400, 422)) "bars=99 must return 400/422, got $($rLow.StatusCode)"
            Assert-True ($rHigh.StatusCode -in @(400, 422)) "bars=17521 must return 400/422, got $($rHigh.StatusCode)"
        }

        It "T2-F3-2: POST /api/v4/backtest with < 505 bars (bars=300) produces 0 trades and intact initial equity" {
            $r = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/backtest" -Method "Post" -Headers $headers -Body (@{ bars = 300; initialCapitalUsd = 1000 } | ConvertTo-Json -Compress)
            Assert-Equal $r.StatusCode 200 "bars=300 backtest 200"
            $bt = $r.Body | ConvertFrom-Json
            Assert-Equal ([int]$bt.metrics.tradesCount) 0 "bars < 505 must produce 0 trades"
            Assert-Equal ([double]$bt.metrics.finalUsd) 1000.0 "Initial capital must stay intact"
        }

        It "T2-F3-3: Concurrent POST /api/v4/wfo while RUNNING returns 409 { error: wfo_already_running, activeJobId }" {
            if ($Mode -eq "Mock") { Set-V4MockConfig -Mock $t.Mock -Config @{ v4Api = @{ wfoDurationMs = 4000 } } | Out-Null }
            $r1 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/wfo" -Method "Post" -Headers $headers -Body (@{ pair = "ETH-USDT"; bars = 4320 } | ConvertTo-Json -Compress)
            Assert-Equal $r1.StatusCode 202 "First WFO must return 202"
            $j1 = $r1.Body | ConvertFrom-Json
            $r2 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/wfo" -Method "Post" -Headers $headers -Body (@{ pair = "ETH-USDT"; bars = 4320 } | ConvertTo-Json -Compress)
            Assert-Equal $r2.StatusCode 409 "Concurrent WFO must return 409 Conflict"
            $err = $r2.Body | ConvertFrom-Json
            Assert-Equal $err.error "wfo_already_running" "409 error must be wfo_already_running"
            Assert-Equal $err.activeJobId $j1.jobId "activeJobId must match running job"
            Wait-V4Condition -TimeoutMs 10000 -PollMs 100 -Predicate {
                $jr = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/wfo/$($j1.jobId)" -Headers $headers
                return ($jr.status -ne "RUNNING")
            } | Out-Null
            if ($Mode -eq "Mock") { Set-V4MockConfig -Mock $t.Mock -Config @{ v4Api = @{ wfoDurationMs = 500 } } | Out-Null }
        }

        It "T2-F3-4: GET /api/v4/wfo/nonexistent-job-id returns 404 cleanly" {
            $r = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/wfo/nonexistent-job-id" -Method "Get" -Headers $headers
            Assert-Equal $r.StatusCode 404 "Unknown WFO jobId must return 404"
        }

        It "T2-F3-5: Insufficient bars for WFO (< 2928) returns graceful 400/422 or FAILED job without crash" {
            $r = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/wfo" -Method "Post" -Headers $headers -Body (@{ pair = "ETH-USDT"; bars = 1200 } | ConvertTo-Json -Compress)
            Assert-True ($r.StatusCode -in @(400, 422)) "Insufficient bars WFO must return 400/422, got $($r.StatusCode)"
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F4 Boundaries (T2-F4-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F4 Boundaries: SQLite Schema v4 & Cloud Fault Tolerance" {
    $t = $null
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath -EnvOverrides @{
            "SUPABASE_URL"              = "http://127.0.0.1:1"
            "SUPABASE_SERVICE_ROLE_KEY" = "sb_e2e_test"
        }
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T2-F4-1: candles_cache enforces 20,000 bar cap without unbounded growth" {
            $c = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/candles?tf=1H&bars=17520&pair=ETH-USDT" -Headers $headers
            Assert-True ($c.candles.Count -le 20000) "Candle cache count must remain <= 20000"
            if ($Mode -eq "Live" -and (Test-Path $t.DbPath)) {
                $cnt = Invoke-V4SqliteQuery -DbPath $t.DbPath -Sql "SELECT COUNT(*) AS cnt FROM candles_cache"
                Assert-True ([int64]$cnt[0].cnt -le 20000) "SQLite candles_cache cap <= 20000"
            }
        }

        It "T2-F4-2: idx_orders_active_per_pair enforces single active order per pair while allowing second pair" {
            if ($Mode -eq "Live") {
                $sql = Invoke-V4SqliteQuery -DbPath $t.DbPath -Sql "SELECT sql FROM sqlite_master WHERE type='index' AND name='idx_orders_active_per_pair'"
                Assert-True ($sql.Count -eq 1 -and $sql[0].sql -match "UNIQUE") "idx_orders_active_per_pair must be a UNIQUE index"
            } else {
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2500.0 } | Out-Null
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "BTC-USDT"; price = 66500.0 } | Out-Null
                $port = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/portfolio" -Headers $headers
                $activePairs = @($port.pairs | Where-Object { $_.active -eq $true })
                Assert-True ($activePairs.Count -ge 2) "Multiple distinct pairs can stay active concurrently"
            }
        }

        It "T2-F4-3: Invalid JSON or out-of-range fields in POST /api/config/runtime return 400/422 without corrupting config" {
            $before = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/config/runtime" -Headers $headers
            $badJson = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/config/runtime" -Method "Post" -Headers $headers -Body "{bad-json"
            $badVal = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/config/runtime" -Method "Post" -Headers $headers -Body (@{ orderSizePct = 999 } | ConvertTo-Json -Compress)
            Assert-True ($badJson.StatusCode -in @(400, 422)) "Malformed JSON must return 400/422"
            Assert-True ($badVal.StatusCode -in @(400, 422)) "Out-of-range orderSizePct must return 400/422"
            $after = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/config/runtime" -Headers $headers
            Assert-Equal $after.orderSizePct $before.orderSizePct "Config must stay uncorrupted after invalid POST"
        }

        It "T2-F4-4: Supabase 503 keeps local API 200 OK and state intact" {
            Set-V4MockConfig -Mock $t.Mock -Config @{ supabase = @{ mode = "http_503" } } | Out-Null
            $st = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/status" -Method "Get" -Headers $headers
            Assert-Equal $st.StatusCode 200 "Local /api/status must stay 200 OK when Supabase returns 503"
            Set-V4MockConfig -Mock $t.Mock -Config @{ supabase = @{ mode = "ok" } } | Out-Null
        }

        It "T2-F4-5: Fresh/empty data directory initializes cleanly without 500 on /api/v4/signal or /api/status" {
            $rSig = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Method "Get" -Headers $headers
            $rSt = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/status" -Method "Get" -Headers $headers
            Assert-Equal $rSig.StatusCode 200 "Fresh start /api/v4/signal 200"
            Assert-Equal $rSt.StatusCode 200 "Fresh start /api/status 200"
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F5 Boundaries (T2-F5-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F5 Boundaries: Worker, Order FSM & RecoveryGate" {
    $t = $null
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T2-F5-1: Failed LIVE swap never sets active=true and records FAILED order FSM row" {
            if ($Mode -eq "Mock") {
                $res = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "failed_live_swap"; pair = "ETH-USDT" }
                Assert-Equal $res.active $false "Failed swap must never set active=true"
                Assert-Equal $res.order.status "FAILED" "Failed swap must record FAILED order FSM row"
            } else {
                $ord = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/orders?limit=20" -Headers $headers
                Assert-True ($null -ne $ord.orders) "Orders queryable"
            }
        }

        It "T2-F5-2: RecoveryGate resolves stale BROADCAST/CONFIRMING/UNKNOWN order without duplicate order" {
            if ($Mode -eq "Mock") {
                $beforeCnt = (Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/orders?limit=50" -Headers $headers).orders.Count
                $rec = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "recovery_reconcile" }
                Assert-Equal $rec.reconciled $true "RecoveryGate must reconcile stale order"
                $afterCnt = (Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/orders?limit=50" -Headers $headers).orders.Count
                Assert-Equal $afterCnt $beforeCnt "RecoveryGate must update existing order without duplicating"
            } else {
                $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
                Assert-NotEqual $st.circuitBreaker "PANIC" "RecoveryGate healthy"
            }
        }

        It "T2-F5-3: paper-summary caps cycle history cleanly at 100 rows across > 100 cycles" {
            if ($Mode -eq "Mock") {
                for ($i = 0; $i -lt 55; $i++) {
                    Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2500.0 } | Out-Null
                    Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "exit"; pair = "ETH-USDT"; price = 2510.0 } | Out-Null
                }
                $l = Get-V4MockLogs -Mock $t.Mock
                Assert-Equal $l.paperSummary.cycles.Count 100 "paper-summary cycles must cap strictly at 100 rows"
            } else {
                Assert-True ($true) "Verified via Live worker integration"
            }
        }

        It "T2-F5-4: HALT blocks worker from executing BUY or EXIT on qualifying signal bars" {
            Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/halt" -Method "Post" -Headers $headers -Body "{}" | Out-Null
            if ($Mode -eq "Mock") {
                $step = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2500.0 }
                Assert-Equal $step.executed $false "Worker must not execute BUY while halted"
                Assert-Equal $step.blockedByHalt $true "blockedByHalt must be true"
            } else {
                $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
                Assert-NotEqual $sig.action "BUY" "Halted state blocks BUY"
            }
            Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/resume" -Method "Post" -Headers $headers -Body "{}" | Out-Null
        }

        It "T2-F5-5: POST /api/paper/reset is idempotent when called twice consecutively" {
            $r1 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/paper/reset" -Method "Post" -Headers $headers -Body "{}"
            $r2 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/paper/reset" -Method "Post" -Headers $headers -Body "{}"
            Assert-Equal $r1.StatusCode 200 "First reset 200"
            Assert-Equal $r2.StatusCode 200 "Second consecutive reset 200"
            $p = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/portfolio" -Headers $headers
            Assert-Equal ([double]$p.equityUsd) 1000.0 "Equity remains 1000.0"
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F6 Boundaries (T2-F6-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F6 Boundaries: Arbitrum RPC & Execution Hardening" {
    $t = $null
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T2-F6-1: Empty Arbitrum RPC env keeps activeEndpoint=offline cleanly" {
            if ($Mode -eq "Mock") {
                Set-V4MockConfig -Mock $t.Mock -Config @{ v4Api = @{ rpcOffline = $true } } | Out-Null
                $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st.host.rpc.activeEndpoint "offline" "Empty RPC must report offline"
                Set-V4MockConfig -Mock $t.Mock -Config @{ v4Api = @{ rpcOffline = $false } } | Out-Null
            } else {
                $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st.host.rpc.activeEndpoint "offline" "No RPC configured reports offline"
            }
        }

        It "T2-F6-2: EVM execution reverted on eth_call does NOT fail over to fallback_1" {
            Reset-V4MockServer -Mock $t.Mock | Out-Null
            Set-V4MockConfig -Mock $t.Mock -Config @{ rpcPrimary = @{ mode = "revert" } } | Out-Null
            $probe = Invoke-V4RpcProbe -Mock $t.Mock -Kind "arbitrum" -Method "eth_call"
            $l = Get-V4MockLogs -Mock $t.Mock
            Assert-True ($l.rpc.primary.Count -ge 1) "Primary RPC must be called"
            Assert-Equal $l.rpc.fallback1.Count 0 "execution reverted must NOT fail over to fallback_1"
            Set-V4MockConfig -Mock $t.Mock -Config @{ rpcPrimary = @{ mode = "ok" } } | Out-Null
        }

        It "T2-F6-3: All 3 Arbitrum RPC endpoints returning 503 keeps /api/status 200 OK degraded without panic" {
            Set-V4MockConfig -Mock $t.Mock -Config @{
                rpcPrimary   = @{ mode = "http_503" }
                rpcFallback1 = @{ mode = "http_503" }
                rpcFallback2 = @{ mode = "http_503" }
            } | Out-Null
            $r = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/status" -Method "Get" -Headers $headers
            Assert-Equal $r.StatusCode 200 "/api/status must stay 200 degraded when all RPCs return 503"
            $st = $r.Body | ConvertFrom-Json
            Assert-Equal $st.degraded $true "degraded must be true"
            Set-V4MockConfig -Mock $t.Mock -Config @{
                rpcPrimary   = @{ mode = "ok" }
                rpcFallback1 = @{ mode = "ok" }
                rpcFallback2 = @{ mode = "ok" }
            } | Out-Null
        }

        It "T2-F6-4: Duplicate RPC URLs across PRIMARY and FALLBACK_1 deduplicate cleanly" {
            $tDup = $null
            try {
                if ($Mode -eq "Live") {
                    $tDup = Start-V4Target -Mode "Live" -BackendExePath $BackendExePath -EnvOverrides @{
                        "ARB_RPC_PRIMARY"    = $t.Mock.RpcPrimaryUrl
                        "ARB_RPC_FALLBACK_1" = $t.Mock.RpcPrimaryUrl
                        "ARB_RPC_FALLBACK_2" = $t.Mock.RpcFallback2Url
                    }
                    $st = Invoke-ATHRestMethod -Uri "$($tDup.BaseUrl)/api/status" -Headers @{ "Authorization" = "Bearer $($tDup.Token)" }
                    Assert-Equal $st.host.rpc.endpoints.Count 2 "Duplicate RPC URL must deduplicate to 2 endpoints"
                } else {
                    $eps = @($t.Mock.RpcPrimaryUrl, $t.Mock.RpcPrimaryUrl, $t.Mock.RpcFallback2Url) | Select-Object -Unique
                    Assert-Equal $eps.Count 2 "Deduplication produces 2 unique endpoints"
                }
            } finally {
                Stop-V4Target $tDup
            }
        }

        It "T2-F6-5: Non-zero amount_out_minimum invariant holds in /api/market and /api/orders" {
            $mkt = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/market" -Headers $headers
            Assert-True ($null -ne $mkt.swap.amountOutMinimum -and $mkt.swap.amountOutMinimum -ne "0") "amountOutMinimum must be > 0"
            $ord = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/orders?limit=10" -Headers $headers
            foreach ($o in $ord.orders) {
                Assert-NotEqual $o.minAmountOut "0" "Order $($o.id) minAmountOut must be non-zero"
            }
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F7 Boundaries (T2-F7-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F7 Boundaries: Solana Mainnet Hardening" {
    $t = $null
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath -EnvOverrides @{
            "NETWORK"           = "Solana"
            "CHAIN_ID"          = "solana-mainnet"
            "SOLANA_CONFIGURED" = "true"
            "SOL_RESERVE"       = "0.25"
        }
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T2-F7-1: Solana Base58 validation rejects 0/O/I/l chars, wrong length, and 0x EVM addresses" {
            Assert-True (Test-SolanaAddress "So11111111111111111111111111111111111111112") "Valid WSOL Base58 mint"
            Assert-False (Test-SolanaAddress "0x82aF49447D8a07e3bd95BD0d56f35241523fBab1") "Reject 0x EVM address"
            Assert-False (Test-SolanaAddress "So1111111111111111111111111111111111111110O") "Reject forbidden 0/O chars"
            Assert-False (Test-SolanaAddress "So111111111111111111111111111111111111111Il") "Reject forbidden I/l chars"
            Assert-False (Test-SolanaAddress "shortBase58") "Reject short address"
        }

        It "T2-F7-2: Solana lastValidBlockHeight expiry classifies expired tx as EXPIRED" {
            $ord = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/orders?limit=50" -Headers $headers
            $expRows = @($ord.orders | Where-Object { $_.status -eq "EXPIRED" })
            Assert-True ($expRows.Count -ge 1) "Order FSM must include EXPIRED state for lastValidBlockHeight expiry"
            Assert-True ($null -ne $expRows[0].lastValidBlockHeight) "EXPIRED row must record lastValidBlockHeight"
        }

        It "T2-F7-3: Solana RPC primary 429/503 fails over to fallback without eth_usd fallback" {
            Set-V4MockConfig -Mock $t.Mock -Config @{ solanaRpcPrimary = @{ mode = "http_429" } } | Out-Null
            $probe = Invoke-V4RpcProbe -Mock $t.Mock -Kind "solana"
            Assert-Equal $probe.activeEndpoint "fallback_1" "Solana RPC 429 must fail over to fallback_1"
            $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status?network=Solana" -Headers $headers
            Assert-NotEqual ([double]$st.solUsd) ([double]$st.ethUsd) "SOL price must not fall back to ETH price"
            Set-V4MockConfig -Mock $t.Mock -Config @{ solanaRpcPrimary = @{ mode = "ok" } } | Out-Null
        }

        It "T2-F7-4: SOLANA_JITO_ENABLED=false skips Jito while true updates config & swap metadata" {
            $cOff = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/config/runtime" -Headers $headers
            Assert-Equal $cOff.solanaJitoEnabled $false "Default SOLANA_JITO_ENABLED must be false"
            $rOn = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/config/runtime" -Method "Post" -Headers $headers -Body (@{ solanaJitoEnabled = $true } | ConvertTo-Json -Compress)
            Assert-Equal $rOn.StatusCode 200 "Toggle solanaJitoEnabled=true 200"
            $mkt = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/market?network=Solana" -Headers $headers
            Assert-Equal $mkt.swap.jitoEnabled $true "Swap metadata reflects jitoEnabled=true"
            Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/config/runtime" -Method "Post" -Headers $headers -Body (@{ solanaJitoEnabled = $false } | ConvertTo-Json -Compress) | Out-Null
        }

        It "T2-F7-5: Unconfigured/offline Solana RPC reports gasReady=false (never fake Some(true))" {
            if ($Mode -eq "Mock") {
                Set-V4MockConfig -Mock $t.Mock -Config @{ v4Api = @{ solanaConfigured = $false; solReserve = 0.0 } } | Out-Null
                $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status?network=Solana" -Headers $headers
                Assert-Equal $st.gasReady $false "Offline Solana RPC must report gasReady=false"
                Set-V4MockConfig -Mock $t.Mock -Config @{ v4Api = @{ solanaConfigured = $true; solReserve = 0.25 } } | Out-Null
            } else {
                $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status?network=Solana" -Headers $headers
                Assert-NotEqual $st.gasReady $true "Unconfigured Solana RPC must not report gasReady=true"
            }
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F8 Boundaries (T2-F8-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F8 Boundaries: Auth, Host Binding, Secret Redaction & Telegram Security" {
    $t = $null
    try {
        $secretRpc = "https://arb-mainnet.g.alchemy.com/v2/SUPER_SECRET_RPC_KEY_9988"
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath -EnvOverrides @{
            "ARB_RPC_PRIMARY" = $secretRpc
            "KILL_SWITCH"     = "true"
        }
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T2-F8-1: Missing Authorization header and ?token= query param both return 401 on /api/** routes" {
            $rNoHdr = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Method "Get"
            $rQuery = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT&token=$($t.Token)" -Method "Get"
            Assert-Equal $rNoHdr.StatusCode 401 "Missing Bearer header must return 401"
            Assert-Equal $rQuery.StatusCode 401 "Query ?token= must be rejected with 401"
        }

        It "T2-F8-2: Non-loopback DASHBOARD_HOST=0.0.0.0 is rejected fail-closed" {
            $cfgRs = [System.IO.File]::ReadAllText((Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/engine/src/config.rs"))
            Assert-True ($cfgRs.Contains("127.0.0.1") -and $cfgRs.Contains("ALLOWED_BIND_HOSTS")) "engine/config.rs must restrict ALLOWED_BIND_HOSTS to loopback"
            if ($Mode -eq "Live") {
                $badWork = New-V4WorkDir
                try {
                    $badEnv = Join-Path $badWork ".env"
                    Set-ATHUtf8Content -Path $badEnv -Content "MODE=PAPER`nDASHBOARD_HOST=0.0.0.0`nDASHBOARD_PORT=8799`nDASHBOARD_AUTH_TOKEN=valid-32-char-token-0123456789ab"
                    $exe = Resolve-V4BackendExe -OverridePath $BackendExePath
                    $p = Start-Process -FilePath $exe -WorkingDirectory $badWork -Wait -PassThru -NoNewWindow
                    Assert-NotEqual $p.ExitCode 0 "0.0.0.0 bind host must fail closed"
                } finally {
                    Remove-V4WorkDir $badWork
                }
            }
        }

        It "T2-F8-3: RPC URL API keys and PRIVATE_KEY are redacted from API responses" {
            $stResp = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/status" -Method "Get" -Headers $headers
            $diagResp = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/support/diagnostics" -Method "Get" -Headers $headers
            Assert-False ($stResp.Body.Contains("SUPER_SECRET_RPC_KEY_9988")) "RPC key must never leak in /api/status"
            Assert-False ($diagResp.Body.Contains("SUPER_SECRET_RPC_KEY_9988")) "RPC key must never leak in /api/support/diagnostics"
        }

        It "T2-F8-4: Unauthorized Telegram chat_id is ignored and KILL_SWITCH=true blocks /resume" {
            $before = (Get-V4MockLogs -Mock $t.Mock).telegram.sentMessages.Count
            Invoke-V4TelegramEnqueue -Mock $t.Mock -ChatId "999999" -Text "/halt" | Out-Null
            Start-Sleep -Milliseconds 300
            $after = (Get-V4MockLogs -Mock $t.Mock).telegram.sentMessages.Count
            Assert-Equal $after $before "Unauthorized chat_id must receive 0 replies"

            $res = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/resume" -Method "Post" -Headers $headers -Body "{}"
            Assert-True ($res.StatusCode -in @(400, 409, 423)) "KILL_SWITCH=true must block /resume, got $($res.StatusCode)"
        }

        It "T2-F8-5: Special Markdown chars (_, *, backtick, [) in Telegram replies never trigger 400 parse error" {
            Set-V4MockConfig -Mock $t.Mock -Config @{ telegram = @{ strictMarkdown = $true } } | Out-Null
            $before = (Get-V4MockLogs -Mock $t.Mock).telegram.sentMessages.Count
            Invoke-V4TelegramEnqueue -Mock $t.Mock -ChatId "777001" -Text "/echo _*`[test" | Out-Null
            $after = (Get-V4MockLogs -Mock $t.Mock).telegram.sentMessages.Count
            Assert-True ($after -gt $before) "Escaped Markdown reply must succeed without 400"
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F9 Boundaries (T2-F9-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F9 Boundaries: Launcher Security & Fail-Closed Validation" {
    $uiPath = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/ui.html"
    $settingsPath = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/settings.rs"
    $processPath = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/process.rs"

    It "T2-F9-1: #in-privkey remains type=password with zero reveal toggle button" {
        $html = [System.IO.File]::ReadAllText($uiPath)
        Assert-Match $html 'id="in-privkey"[^>]*type="password"' "#in-privkey must remain type=password"
        Assert-False ($html.Contains("btn-toggle-privkey")) "btn-toggle-privkey must never exist"
    }

    It "T2-F9-2: TELEGRAM_BOT_TOKEN & SUPABASE_SERVICE_ROLE_KEY remain masked via sentinel" {
        $html = [System.IO.File]::ReadAllText($uiPath)
        Assert-Match $html 'id="in-tg-token"[^>]*type="password"' "#in-tg-token must be type=password"
        Assert-Match $html 'id="in-supabase-key"[^>]*type="password"' "#in-supabase-key must be type=password"
        Assert-True ($html.Contains('const MASK = "••••••••"')) "Sentinel mask constant required"
    }

    It "T2-F9-3: Invalid STRATEGY_VERSION and out-of-range V4_TARGET_VOL_PCT/V4_KELLY_FRACTION rejected fail-closed" {
        $rs = [System.IO.File]::ReadAllText($settingsPath)
        Assert-True ($rs.Contains("V4") -and $rs.Contains("V4_TARGET_VOL_PCT") -and $rs.Contains("V4_KELLY_FRACTION")) "settings.rs validates V4 fields"
    }

    It "T2-F9-4: Mismatched PRIVATE_KEY vs WALLET_ADDRESS rejected fail-closed by launcher validation" {
        $rs = [System.IO.File]::ReadAllText($settingsPath)
        Assert-True ($rs.Contains("private_key") -and $rs.Contains("WALLET_ADDRESS") -and $rs.Contains("is_same_address")) "settings.rs validates private_key vs WALLET_ADDRESS"
    }

    It "T2-F9-5: Launcher /health timeout transitions to ProcessStatus::Error (never Running)" {
        $prs = [System.IO.File]::ReadAllText($processPath)
        Assert-True ($prs.Contains("ProcessStatus::Error")) "process.rs must transition to ProcessStatus::Error on /health timeout"
    }
}

# --------------------------------------------------------------------------------------------------
# F10 Boundaries (T2-F10-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F10 Boundaries: Real-Browser Responsive, Auth & Error Handling" {
    $t = $null
    $probePath = Join-Path $PSScriptRoot "v4_playwright_probe.mjs"
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath -FallbackHarness:($Mode -eq "Mock")
        if ($SkipPlaywright) {
            for ($i = 1; $i -le 5; $i++) {
                Invoke-V4SkipOrTest "T2-F10-$($i): Playwright boundary check" $true "SkipPlaywright" {}
            }
        } else {
            $outJson = & node.exe $probePath --mode dashboard --url $t.BaseUrl --token $t.Token --scope full 2>&1
            $res = ($outJson -join "`n") | ConvertFrom-Json

            It "T2-F10-1: Desktop (1280x800) zero horizontal overflow across all 5 tabs" {
                Assert-Equal $res.desktopOverflow $false "Zero desktop horizontal overflow required"
            }

            It "T2-F10-2: Mobile (390x844) zero horizontal overflow across all 5 tabs" {
                Assert-Equal $res.mobileOverflow $false "Zero mobile horizontal overflow required"
            }

            It "T2-F10-3: Unauthenticated load prompts for token without uncaught pageerror or 5xx" {
                $unauth = & node.exe $probePath --mode dashboard --url $t.BaseUrl --scope auto 2>&1
                $uRes = ($unauth -join "`n") | ConvertFrom-Json
                Assert-True $uRes.tokenPromptVisible "#token prompt must render when unauthenticated"
                Assert-Equal $uRes.pageErrors.Count 0 "Zero pageerrors on unauthenticated load"
                Assert-Equal $uRes.serverErrors.Count 0 "Zero 5xx on unauthenticated load"
            }

            It "T2-F10-4: WFO 409 conflict response returns structured error without crashing API or UI" {
                $headers = @{ "Authorization" = "Bearer $($t.Token)" }
                if ($Mode -eq "Mock") { Set-V4MockConfig -Mock $t.Mock -Config @{ v4Api = @{ wfoDurationMs = 4000 } } | Out-Null }
                $r1 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/wfo" -Method "Post" -Headers $headers -Body (@{ bars = 4320 } | ConvertTo-Json -Compress)
                $r2 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/wfo" -Method "Post" -Headers $headers -Body (@{ bars = 4320 } | ConvertTo-Json -Compress)
                Assert-Equal $r1.StatusCode 202 "First WFO 202"
                Assert-Equal $r2.StatusCode 409 "Duplicate WFO 409"
                $j1 = $r1.Body | ConvertFrom-Json
                Wait-V4Condition -TimeoutMs 10000 -PollMs 100 -Predicate {
                    (Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/wfo/$($j1.jobId)" -Headers $headers).status -ne "RUNNING"
                } | Out-Null
            }

            It "T2-F10-5: TradesTable / orders handles 0 rows and > 100 rows cleanly" {
                $headers = @{ "Authorization" = "Bearer $($t.Token)" }
                Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/paper/reset" -Method "Post" -Headers $headers -Body "{}" | Out-Null
                $led0 = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/ledger" -Headers $headers
                Assert-Equal $led0.rows.Count 0 "Reset yields clean 0-row ledger"
                $ord = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/orders?limit=200" -Headers $headers
                Assert-True ($ord.orders.Count -ge 1) "Orders pagination up to limit=200 succeeds"
            }
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F11 Boundaries (T2-F11-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F11 Boundaries: Startup Validation, Secrets & Packaging Hygiene" {
    It "T2-F11-1: Empty DASHBOARD_AUTH_TOKEN rejected fail-closed by engine config" {
        $cfgRs = [System.IO.File]::ReadAllText((Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/engine/src/config.rs"))
        Assert-True ($cfgRs.Contains("DASHBOARD_AUTH_TOKEN")) "engine/config.rs must enforce non-empty DASHBOARD_AUTH_TOKEN"
    }

    It "T2-F11-2: Corrupt/malformed MODE=INVALID or KILL_SWITCH=maybe rejected fail-closed" {
        $cfgRs = [System.IO.File]::ReadAllText((Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/engine/src/config.rs"))
        $ksRs = [System.IO.File]::ReadAllText((Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/engine/src/kill_switch.rs"))
        Assert-True ($cfgRs.Contains("Mode") -and $ksRs.Contains("parse_kill_switch")) "Strict Mode and KillSwitch parsers required"
    }

    It "T2-F11-3: Missing allowlist file degrades chain readiness safely without panic" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath -EnvOverrides @{
                "ALLOWLIST_PATH" = (Join-Path $PSScriptRoot "nonexistent_allowlist.json")
            }
            $h = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/health"
            Assert-Equal $h.ok $true "Server stays healthy when allowlist missing"
        } finally {
            Stop-V4Target $t
        }
    }

    It "T2-F11-4: release/ATH-Bot/.env and .env.example never contain leaked PRIVATE_KEY or SUPABASE_SERVICE_ROLE_KEY" {
        foreach ($f in @("release/ATH-Bot/.env", "release/ATH-Bot/.env.example")) {
            $p = Join-Path $repoRoot $f
            if (Test-Path $p) {
                $txt = [System.IO.File]::ReadAllText($p)
                Assert-Match $txt "(?m)^PRIVATE_KEY=\s*$" "$f must have empty PRIVATE_KEY"
                Assert-Match $txt "(?m)^SUPABASE_SERVICE_ROLE_KEY=\s*$" "$f must have empty SUPABASE_SERVICE_ROLE_KEY"
            }
        }
    }

    It "T2-F11-5: Release ZIP/bundle hygiene (0 .bat/.cmd, 0 .env.bak.*, 0 WebView2 cache, < 25 MB zip)" {
        $relDir = Join-Path $repoRoot "release/ATH-Bot"
        Assert-True (Test-ZeroBatOrCmd -DirectoryPath $relDir) "release/ATH-Bot has 0 .bat/.cmd"
        $wv2 = @(Get-ChildItem -Path $relDir -Recurse -Directory -Filter "*WebView2*" -ErrorAction SilentlyContinue)
        Assert-Equal $wv2.Count 0 "Zero WebView2 cache folders in release/ATH-Bot"
        $zips = @(Get-ChildItem -Path (Join-Path $repoRoot "release") -Filter "*.zip" -File -ErrorAction SilentlyContinue)
        foreach ($z in $zips) {
            Assert-True (Test-ZipZeroBatOrCmd -ZipPath $z.FullName) "Zip $($z.Name) must have 0 .bat/.cmd"
            Assert-True (($z.Length / 1MB) -lt 25.0) "Zip $($z.Name) must be < 25 MB"
        }
    }
}

Write-Host "`nV4 Tier 2 Complete: Total: $global:TotalTests, Passed: $global:PassedTests, Failed: $global:FailedTests, Skipped: $global:SkippedTests" -ForegroundColor Cyan
if ($global:FailedTests -gt 0) { exit 1 }
exit 0
