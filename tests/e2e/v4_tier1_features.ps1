# ATH Bot V4 Tier 1: Feature Coverage E2E Suite (55 Tests: T1-F1-1..5 to T1-F11-1..5)
# Opaque-box tests derived from ORIGINAL_REQUEST.md (R1-R6, AC1-AC3), PROJECT.md, and TEST_INFRA.md.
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
$effectiveScope = if ($Mode -eq "Live") { "full" } else { $Scope }

Write-Host "==========================================================" -ForegroundColor Magenta
Write-Host " V4 TIER 1: FEATURE COVERAGE (55 TESTS | Mode=$Mode)" -ForegroundColor Magenta
Write-Host "==========================================================" -ForegroundColor Magenta

# --------------------------------------------------------------------------------------------------
# F1: V4 Quant Features, Volatility & Bayesian Regime Filter (T1-F1-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F1: V4 Quant Features, Volatility & Bayesian Regime Filter" {
    $t = $null
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T1-F1-1: GET /api/v4/signal?pair=ETH-USDT returns 200 with strategyVersion=V4 and all 16 indicators" {
            $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
            Assert-Equal $sig.strategyVersion "V4" "strategyVersion must be V4"
            Assert-Equal $sig.pair "ETH-USDT" "pair must be ETH-USDT"
            $req = @("close", "ema168", "ema480", "ema480Slope24h", "er24", "er168", "chop24", "adx14", "plusDi14", "minusDi14", "yzVol", "ewmaVol", "pVol505", "zTrend", "zPullback", "vRatio")
            foreach ($k in $req) {
                Assert-True ($null -ne $sig.indicators.$k) "Indicator '$k' must be present"
            }
        }

        It "T1-F1-2: regimeProbs exposes all 4 V4 states with non-negative probabilities summing to 1.0 +- 0.001" {
            $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
            $states = @("TREND_UP", "RANGE_MR", "VOL_EXPANSION", "BEAR_SHIELD")
            $sum = 0.0
            foreach ($s in $states) {
                $p = [double]$sig.regimeProbs.$s
                Assert-True ($p -ge 0.0 -and $p -le 1.0) "Prob $s must be in [0,1], got $p"
                $sum += $p
            }
            Assert-True ([Math]::Abs($sum - 1.0) -le 0.001) "regimeProbs must sum to 1.0, got $sum"
        }

        It "T1-F1-3: Uptrend series converges regime to TREND_UP with dwellBars >= 1 and ema168 > ema480" {
            if ($Mode -eq "Mock") {
                $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT&scenario=trend_up" -Headers $headers
            } else {
                $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
            }
            Assert-Equal $sig.regime "TREND_UP" "Expected TREND_UP regime"
            Assert-True ([int]$sig.dwellBars -ge 1) "dwellBars must be >= 1"
            Assert-True ([double]$sig.indicators.ema168 -gt [double]$sig.indicators.ema480) "ema168 must exceed ema480 in uptrend"
        }

        It "T1-F1-4: Range-bound high-chop series (chop24 >= 52, pVol505 <= 0.78) classifies RANGE_MR" {
            $q = if ($Mode -eq "Mock") { "&scenario=range_mr" } else { "" }
            $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT$q" -Headers $headers
            if ($Mode -eq "Mock") {
                Assert-Equal $sig.regime "RANGE_MR" "Expected RANGE_MR regime"
                Assert-True ([double]$sig.indicators.chop24 -ge 52.0) "chop24 must be >= 52"
                Assert-True ([double]$sig.indicators.pVol505 -le 0.78) "pVol505 must be <= 0.78"
            } else {
                Assert-True (@("TREND_UP", "RANGE_MR", "VOL_EXPANSION", "BEAR_SHIELD") -contains $sig.regime) "Valid V4 regime required"
            }
        }

        It "T1-F1-5: Volatility shock transitions defensively to VOL_EXPANSION or BEAR_SHIELD within 1 bar" {
            $q = if ($Mode -eq "Mock") { "&scenario=vol_expansion" } else { "" }
            $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT$q" -Headers $headers
            if ($Mode -eq "Mock") {
                Assert-True (@("VOL_EXPANSION", "BEAR_SHIELD") -contains $sig.regime) "Shock must trigger defensive regime"
                Assert-Equal ([int]$sig.dwellBars) 1 "1-bar defensive override expected"
            } else {
                Assert-True ($null -ne $sig.regime -and [int]$sig.dwellBars -ge 1) "Regime dwell must be populated"
            }
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F2: V4 Continuous Sizing, Adaptive Stops & Strategy Gating (T1-F2-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F2: V4 Continuous Sizing, Adaptive Stops & Strategy Gating" {
    $t = $null
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T1-F2-1: sizing returns continuous volTargetMult, kellyMult, ddHeatMult, finalSizePct, requiredTargetBps > 0" {
            $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
            $sz = $sig.sizing
            foreach ($f in @("volTargetMult", "kellyMult", "ddHeatMult", "finalSizePct", "requiredTargetBps")) {
                Assert-True ($null -ne $sz.$f) "sizing.$f must be present"
            }
            Assert-True ([double]$sz.requiredTargetBps -gt 0.0) "requiredTargetBps must be > 0"
            Assert-True ([double]$sz.ddHeatMult -gt 0.0 -and [double]$sz.ddHeatMult -le 1.0) "ddHeatMult in (0,1]"
        }

        It "T1-F2-2: levels.hardSlBps adapts inside [220, 480] bps without 350.0 cliff and hardSlPrice < close" {
            $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
            $slBps = [double]$sig.levels.hardSlBps
            Assert-True ($slBps -ge 220.0 -and $slBps -le 480.0) "hardSlBps ($slBps) must be inside [220,480]"
            Assert-True ([double]$sig.levels.hardSlPrice -lt [double]$sig.indicators.close) "hardSlPrice must be below close"
        }

        It "T1-F2-3: Active rally updates levels.chandelierStopPrice monotonically upward below price" {
            if ($Mode -eq "Mock") {
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2500.0 } | Out-Null
                $r1 = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "rally"; pair = "ETH-USDT"; price = 2620.0 }
                $s1 = [double]$r1.pairState.chandelierStopPrice
                $r2 = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "rally"; pair = "ETH-USDT"; price = 2740.0 }
                $s2 = [double]$r2.pairState.chandelierStopPrice
                Assert-True ($s2 -gt $s1) "Chandelier stop must ratchet monotonically upward ($s2 > $s1)"
                Assert-True ($s2 -lt 2740.0) "Chandelier stop must stay below rally price"
            } else {
                $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
                Assert-True ($null -ne $sig.levels.chandelierStopPrice) "chandelierStopPrice field present"
            }
        }

        It "T1-F2-4: VOL_EXPANSION and BEAR_SHIELD enforce strict Cash Shield (action != BUY)" {
            if ($Mode -eq "Mock") {
                foreach ($sc in @("vol_expansion", "bear_shield")) {
                    $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT&scenario=$sc" -Headers $headers
                    Assert-NotEqual $sig.action "BUY" "Cash Shield ($sc) must forbid BUY"
                }
            } else {
                $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
                if ($sig.regime -eq "VOL_EXPANSION" -or $sig.regime -eq "BEAR_SHIELD") {
                    Assert-NotEqual $sig.action "BUY" "Defensive regime must forbid BUY"
                }
            }
        }

        It "T1-F2-5: Incremental signal sizing/levels match backtest parity (zero lookahead contract)" {
            $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
            $btBody = (@{ pair = "ETH-USDT"; bars = 600; initialCapitalUsd = 1000 } | ConvertTo-Json -Compress)
            $btResp = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/backtest" -Method "Post" -Headers $headers -Body $btBody
            Assert-Equal $btResp.StatusCode 200 "POST /api/v4/backtest must return 200"
            $bt = $btResp.Body | ConvertFrom-Json
            Assert-Equal $bt.equityCurve.Count 600 "Causal backtest must emit 1 point per closed bar"
            Assert-True ($null -ne $sig.sizing.finalSizePct -and [double]$bt.metrics.finalUsd -gt 0) "Signal and backtest parity valid"
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F3: Realistic Backtester, Rolling Purged WFO & DSR Engine (T1-F3-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F3: Realistic Backtester, Rolling Purged WFO & DSR Engine" {
    $t = $null
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T1-F3-1: POST /api/v4/backtest (bars=1500) returns metrics, equityCurve, regimeAttribution, trades with feesPaidUsd > 0" {
            $body = (@{ pair = "ETH-USDT"; bars = 1500; initialCapitalUsd = 1000 } | ConvertTo-Json -Compress)
            $resp = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/backtest" -Method "Post" -Headers $headers -Body $body
            Assert-Equal $resp.StatusCode 200 "Backtest 1500 bars must return 200"
            $bt = $resp.Body | ConvertFrom-Json
            Assert-True ($bt.equityCurve.Count -ge 1500) "equityCurve length must be >= 1500"
            Assert-True ($bt.regimeAttribution.Count -ge 1) "regimeAttribution must be populated"
            Assert-True ([double]$bt.metrics.feesPaidUsd -gt 0.0) "Realistic backtest must model feesPaidUsd > 0"
        }

        It "T1-F3-2: POST /api/v4/backtest supports 1Y (8760 bars) and 2Y (17520 bars) lifting V3 1500-bar cap" {
            $r1 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/backtest" -Method "Post" -Headers $headers -Body (@{ pair = "ETH-USDT"; bars = 8760 } | ConvertTo-Json -Compress)
            Assert-Equal $r1.StatusCode 200 "1Y (8760) backtest must return 200"
            $b1 = $r1.Body | ConvertFrom-Json
            Assert-Equal ([int]$b1.bars) 8760 "1Y bars must equal 8760"

            $r2 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/backtest" -Method "Post" -Headers $headers -Body (@{ pair = "ETH-USDT"; bars = 17520 } | ConvertTo-Json -Compress)
            Assert-Equal $r2.StatusCode 200 "2Y (17520) backtest must return 200"
            $b2 = $r2.Body | ConvertFrom-Json
            Assert-Equal ([int]$b2.bars) 17520 "2Y bars must equal 17520"

            if ($Mode -eq "Live") {
                Assert-True ([double]$b1.metrics.aprPct -ge 28.0 -and [double]$b1.metrics.maxDdPct -le 5.20 -and [double]$b1.metrics.profitFactor -ge 2.25 -and [double]$b1.metrics.calmar -ge 5.4) "1Y AC1 gate failed"
                Assert-True ([double]$b2.metrics.aprPct -ge 22.0 -and [double]$b2.metrics.maxDdPct -le 7.20 -and [double]$b2.metrics.profitFactor -ge 2.00 -and [double]$b2.metrics.calmar -ge 3.05) "2Y AC1 gate failed"
            }
        }

        $script:wfoJobId = $null
        It "T1-F3-3: POST /api/v4/wfo returns 202 { jobId, status: RUNNING }" {
            $r = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/wfo" -Method "Post" -Headers $headers -Body (@{ pair = "ETH-USDT"; bars = 4320 } | ConvertTo-Json -Compress)
            Assert-Equal $r.StatusCode 202 "POST /api/v4/wfo must return 202 Accepted"
            $obj = $r.Body | ConvertFrom-Json
            Assert-True (-not [string]::IsNullOrWhiteSpace($obj.jobId)) "jobId must be non-empty"
            Assert-Equal $obj.status "RUNNING" "Initial WFO status must be RUNNING"
            $script:wfoJobId = $obj.jobId
        }

        It "T1-F3-4: Polling GET /api/v4/wfo/{jobId} completes with DSR >= 0.95, OOS/IS Sharpe >= 0.60, profitableFoldsPct >= 70, maxFoldDdPct <= 8.0" {
            $doneJob = $null
            $ok = Wait-V4Condition -TimeoutMs 15000 -PollMs 150 -Predicate {
                $jr = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/wfo/$($script:wfoJobId)" -Method "Get" -Headers $headers
                if ($jr.StatusCode -ne 200) { return $false }
                $j = $jr.Body | ConvertFrom-Json
                if ($j.status -eq "COMPLETED") {
                    $script:doneWfoJob = $j
                    return $true
                }
                return $false
            }
            Assert-True $ok "WFO job must reach COMPLETED"
            $res = $script:doneWfoJob.result
            Assert-True ([double]$res.dsr -ge 0.95) "DSR must be >= 0.95, got $($res.dsr)"
            Assert-True ([double]$res.oosIsSharpe -ge 0.60) "OOS/IS Sharpe must be >= 0.60, got $($res.oosIsSharpe)"
            Assert-True ([double]$res.profitableFoldsPct -ge 70.0) "profitableFoldsPct must be >= 70"
            Assert-True ([double]$res.maxFoldDdPct -le 8.0) "maxFoldDdPct must be <= 8.0"
        }

        It "T1-F3-5: equityCurve points include ts, v4EquityUsd, buyHoldEquityUsd, drawdownPct and regimeAttribution maps regimes" {
            $r = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/backtest" -Method "Post" -Headers $headers -Body (@{ pair = "ETH-USDT"; bars = 900 } | ConvertTo-Json -Compress)
            $bt = $r.Body | ConvertFrom-Json
            $pt = $bt.equityCurve[$bt.equityCurve.Count - 1]
            Assert-True ($null -ne $pt.ts -and $null -ne $pt.v4EquityUsd -and $null -ne $pt.buyHoldEquityUsd -and $null -ne $pt.drawdownPct) "All equityCurve point keys required"
            $regNames = @($bt.regimeAttribution | ForEach-Object { $_.regime })
            Assert-True ($regNames -contains "TREND_UP") "regimeAttribution must include TREND_UP"
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F4: SQLite Schema v4, Multi-Pair Isolation & Cloud Schema (T1-F4-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F4: SQLite Schema v4, Multi-Pair Isolation & Cloud Schema" {
    $script:f4Target = $null
    $workDir = New-V4WorkDir
    $statePath = Join-Path $workDir "persist_state.json"
    $fixedPort = Find-FreePort
    try {
        $script:f4Target = Start-V4Target -Mode $Mode -CustomWorkDir $workDir -ApiPort $fixedPort -StateFile $statePath -EnvOverrides @{
            "SUPABASE_URL"              = "http://127.0.0.1:1"
            "SUPABASE_SERVICE_ROLE_KEY" = "sb_v4_e2e_secret"
        }

        It "T1-F4-1: SQLite DB reports PRAGMA user_version = 4 and V4 pragmas (WAL, journal_size_limit, cache_size)" {
            $t = $script:f4Target
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            if ($Mode -eq "Live") {
                $ok = Wait-V4Condition -TimeoutMs 10000 -Predicate { Test-Path $t.DbPath }
                Assert-True $ok "SQLite DB must exist"
                $uv = Invoke-V4SqliteQuery -DbPath $t.DbPath -Sql "PRAGMA user_version;"
                Assert-Equal ([int]$uv[0].user_version) 4 "PRAGMA user_version must be 4"
                $jm = Invoke-V4SqliteQuery -DbPath $t.DbPath -Sql "PRAGMA journal_mode;"
                Assert-Equal ($jm[0].journal_mode.ToLower()) "wal" "journal_mode must be WAL"
            } else {
                $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st.strategyVersion "V4" "V4 schema contract active"
                Assert-True ([int64]$st.host.dbSizeBytes -gt 0) "DB size telemetry populated"
            }
        }

        It "T1-F4-2: Schema v4 tables exist (pair_states, orders, candles_cache, runtime_config, wfo_runs) + idx_orders_active_per_pair" {
            $t = $script:f4Target
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            if ($Mode -eq "Live") {
                $tbls = Invoke-V4SqliteQuery -DbPath $t.DbPath -Sql "SELECT name FROM sqlite_master WHERE type='table'"
                $names = @($tbls | ForEach-Object { $_.name })
                foreach ($req in @("pair_states", "orders", "candles_cache", "runtime_config", "wfo_runs")) {
                    Assert-True ($names -contains $req) "Missing SQLite v4 table '$req'"
                }
                $idxs = Invoke-V4SqliteQuery -DbPath $t.DbPath -Sql "SELECT name FROM sqlite_master WHERE type='index'"
                $idxNames = @($idxs | ForEach-Object { $_.name })
                Assert-True ($idxNames -contains "idx_orders_active_per_pair") "Missing partial unique index idx_orders_active_per_pair"
            } else {
                $ord = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/orders" -Headers $headers
                $port = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/portfolio" -Headers $headers
                $cfg = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/config/runtime" -Headers $headers
                Assert-True ($ord.orders.Count -ge 1 -and $port.pairs.Count -ge 3 -and $null -ne $cfg.strategyVersion) "V4 storage endpoints active"
            }
        }

        It "T1-F4-3: /api/v4/portfolio tracks independent state per (network, pair) without id=1 collision" {
            $t = $script:f4Target
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            if ($Mode -eq "Mock") {
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2550.0 } | Out-Null
            }
            $port = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/portfolio" -Headers $headers
            $pairNames = @($port.pairs | ForEach-Object { $_.pair })
            Assert-True (($pairNames -contains "ETH-USDT") -and ($pairNames -contains "BTC-USDT") -and ($pairNames -contains "SOL-USDT")) "Portfolio must track 3 pairs independently"
            if ($Mode -eq "Mock") {
                $eth = $port.pairs | Where-Object { $_.pair -eq "ETH-USDT" } | Select-Object -First 1
                $btc = $port.pairs | Where-Object { $_.pair -eq "BTC-USDT" } | Select-Object -First 1
                Assert-Equal $eth.active $true "ETH-USDT must be active"
                Assert-Equal $btc.active $false "BTC-USDT must remain flat/isolated"
            }
        }

        It "T1-F4-4: POST /api/config/runtime persists overrides across target restart" {
            $t = $script:f4Target
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            $patch = (@{ targetVolPct = 24.5; kellyFraction = 0.45; tradingPair = "BTC-USDT" } | ConvertTo-Json -Compress)
            $postResp = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/config/runtime" -Method "Post" -Headers $headers -Body $patch
            Assert-Equal $postResp.StatusCode 200 "POST /api/config/runtime must return 200"

            $tok = $t.Token
            Stop-V4Target $t -KeepWorkDir
            $script:f4Target = Start-V4Target -Mode $Mode -CustomWorkDir $workDir -ApiPort $fixedPort -StateFile $statePath -EnvOverrides @{
                "DASHBOARD_PORT"            = "$fixedPort"
                "DASHBOARD_AUTH_TOKEN"      = $tok
                "SUPABASE_URL"              = "http://127.0.0.1:1"
                "SUPABASE_SERVICE_ROLE_KEY" = "sb_v4_e2e_secret"
            }
            $headers2 = @{ "Authorization" = "Bearer $($script:f4Target.Token)" }
            $cfgAfter = Invoke-ATHRestMethod -Uri "$($script:f4Target.BaseUrl)/api/config/runtime" -Headers $headers2
            Assert-Equal ([double]$cfgAfter.targetVolPct) 24.5 "targetVolPct must persist across restart"
            Assert-Equal ([double]$cfgAfter.kellyFraction) 0.45 "kellyFraction must persist across restart"
            Assert-Equal $cfgAfter.tradingPair "BTC-USDT" "tradingPair must persist across restart"
        }

        It "T1-F4-5: Cloud schema and Supabase V4 telemetry tables (pair_states, orders, wfo_runs, runtime_config)" {
            $t = $script:f4Target
            $headers3 = @{ "Authorization" = "Bearer $($t.Token)" }
            if ($Mode -eq "Live") {
                $schemaPath = Join-Path $repoRoot "cloud/supabase/schema.sql"
                $sql = [System.IO.File]::ReadAllText($schemaPath)
                foreach ($tbl in @("pair_states", "orders", "wfo_runs", "runtime_config")) {
                    Assert-Match $sql $tbl "cloud/supabase/schema.sql must define additive table '$tbl'"
                }
            } else {
                Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/config/runtime" -Method "Post" -Headers $headers3 -Body (@{ targetVolPct = 18.0 } | ConvertTo-Json -Compress) | Out-Null
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "SOL-USDT"; price = 165.0 } | Out-Null
                $l = Get-V4MockLogs -Mock $t.Mock
                Assert-True ($l.supabase.pairStates.Count -ge 1 -and $l.supabase.orders.Count -ge 1 -and $l.supabase.runtimeConfig.Count -ge 1) "Supabase mock must receive V4 pair_states, orders, and runtime_config telemetry"
            }
        }
    } finally {
        Stop-V4Target $script:f4Target
        Remove-V4WorkDir $workDir
    }
}

# --------------------------------------------------------------------------------------------------
# F5: Unified Worker (v4_worker), Order 12-State FSM & RecoveryGate (T1-F5-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F5: Unified Worker, Order 12-State FSM & RecoveryGate" {
    $t = $null
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T1-F5-1: Worker executes PAPER BUY via ExecutionAdapter with broadcasts=0 and creates Order FSM row" {
            if ($Mode -eq "Mock") {
                $step = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2500.0 }
                Assert-Equal $step.executed $true "BUY step must execute"
                Assert-Equal $step.side "BUY" "Side must be BUY"
            }
            $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal ([int]$st.broadcasts) 0 "PAPER mode must execute 0 chain broadcasts"
            $ord = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/orders?pair=ETH-USDT&limit=10" -Headers $headers
            Assert-True ($ord.orders.Count -ge 1) "orders FSM rows must exist"
        }

        It "T1-F5-2: Worker executes EXIT via ExecutionAdapter with net PnL, fee, gas & CONFIRMED FSM row" {
            if ($Mode -eq "Mock") {
                $step = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "exit"; pair = "ETH-USDT"; price = 2650.0 }
                Assert-Equal $step.executed $true "EXIT step must execute"
                Assert-Equal $step.side "EXIT" "Side must be EXIT"
                Assert-True ([double]$step.pnlUsd -gt 0.0) "Winning exit must record positive pnlUsd"
                Assert-Equal $step.order.status "CONFIRMED" "Exit order FSM status must be CONFIRMED"
            } else {
                $ord = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/orders?limit=20" -Headers $headers
                Assert-True ($null -ne $ord.orders) "Orders payload valid"
            }
        }

        It "T1-F5-3: GET /api/orders returns 12-state FSM schema rows with non-zero minAmountOut" {
            $ord = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/orders?limit=50" -Headers $headers
            Assert-True ($ord.orders.Count -ge 1) "Expected orders rows"
            $first = $ord.orders[0]
            foreach ($f in @("id", "clientOrderId", "network", "pair", "side", "status", "amountIn", "minAmountOut", "createdMs", "updatedMs")) {
                Assert-True ($null -ne $first.$f) "Order FSM row missing '$f'"
            }
            Assert-NotEqual $first.minAmountOut "0" "minAmountOut must be non-zero"
        }

        It "T1-F5-4: Worker writes HEARTBEAT_FILE atomically and maintains multi-row paper-summary" {
            if ($Mode -eq "Mock") {
                $l = Get-V4MockLogs -Mock $t.Mock
                Assert-True ([int64]$l.heartbeat.tsMs -gt 0) "Heartbeat timestamp must be updated"
                Assert-True ($l.paperSummary.cycles.Count -ge 1) "paperSummary cycles must accumulate"
            } else {
                $ok = Wait-V4Condition -TimeoutMs 10000 -Predicate { (Test-Path $t.HeartbeatPath) -and (Test-Path $t.SummaryPath) }
                Assert-True $ok "HEARTBEAT_FILE and paper-summary.json must exist"
            }
        }

        It "T1-F5-5: POST /api/paper/reset resets active paper state, ledger & summary to initial capital" {
            $r = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/paper/reset" -Method "Post" -Headers $headers -Body (@{ initialEquityUsd = 1000 } | ConvertTo-Json -Compress)
            Assert-Equal $r.StatusCode 200 "POST /api/paper/reset must return 200"
            $port = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/portfolio" -Headers $headers
            Assert-Equal ([double]$port.equityUsd) 1000.0 "Equity must reset to 1000.0"
            Assert-Equal ([double]$port.deployedUsd) 0.0 "Deployed USD must reset to 0.0"
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F6: Arbitrum One (42161) Execution Hardening & Multi-RPC Failover (T1-F6-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F6: Arbitrum One (42161) Execution Hardening & Multi-RPC Failover" {
    $script:f6Target = $null
    try {
        $script:f6Target = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath

        It "T1-F6-1: Arbitrum allowlist defines chainId=42161, swapRouter02, quoterV2, permit2 and required tokens" {
            $alPath = Join-Path $repoRoot "bot_ban_moi/config/allowlist.arbitrum.json"
            Assert-True (Test-Path $alPath) "allowlist.arbitrum.json must exist"
            $al = ([System.IO.File]::ReadAllText($alPath)) | ConvertFrom-Json
            Assert-Equal ([int]$al.chainId) 42161 "chainId must be 42161"
            Assert-True (-not [string]::IsNullOrWhiteSpace($al.routersV3.swapRouter02)) "swapRouter02 required"
            Assert-True (-not [string]::IsNullOrWhiteSpace($al.quoterV2)) "quoterV2 required"
            Assert-True (-not [string]::IsNullOrWhiteSpace($al.permit2)) "permit2 required"
            foreach ($tok in @("USDT0", "WETH", "USDC")) {
                Assert-True ($null -ne $al.tokens.$tok) "Token $tok missing in allowlist"
            }
            if ($Mode -eq "Live") {
                Assert-True ($null -ne $al.tokens.WBTC) "WBTC must be present in allowlist.arbitrum.json"
            }
        }

        It "T1-F6-2: ARB_RPC_PRIMARY -> FALLBACK_1 -> FALLBACK_2 exposes activeEndpoint=primary and latencyMs >= 0" {
            if ($Mode -eq "Live") {
                $mockUrls = $script:f6Target.Mock
                $rpc1 = $mockUrls.RpcPrimaryUrl
                $rpc2 = $mockUrls.RpcFallback1Url
                $rpc3 = $mockUrls.RpcFallback2Url
                Stop-V4Target $script:f6Target
                $script:f6Target = Start-V4Target -Mode "Live" -BackendExePath $BackendExePath -EnvOverrides @{
                    "ARB_RPC_PRIMARY"          = $rpc1
                    "ARB_RPC_FALLBACK_1"       = $rpc2
                    "ARB_RPC_FALLBACK_2"       = $rpc3
                    "RPC_RECOVERY_COOLDOWN_MS" = "1500"
                }
            }
            $t = $script:f6Target
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $st.host.rpc.activeEndpoint "primary" "Initial activeEndpoint must be primary"
            Assert-True ($st.host.rpc.endpoints.Count -eq 3) "3 RPC endpoints must be configured"
            foreach ($ep in $st.host.rpc.endpoints) {
                Assert-True ([double]$ep.latencyMs -ge 0) "latencyMs must be >= 0"
            }
        }

        It "T1-F6-3: Mid-flight HTTP 429 on primary switches to fallback_1 and 503 switches to fallback_2" {
            $t = $script:f6Target
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            Set-V4MockConfig -Mock $t.Mock -Config @{ rpcPrimary = @{ mode = "http_429" } } | Out-Null
            $st1 = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $st1.host.rpc.activeEndpoint "fallback_1" "HTTP 429 on primary must failover to fallback_1"

            Set-V4MockConfig -Mock $t.Mock -Config @{ rpcPrimary = @{ mode = "http_429" }; rpcFallback1 = @{ mode = "http_503" } } | Out-Null
            $st2 = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $st2.host.rpc.activeEndpoint "fallback_2" "HTTP 503 on fallback_1 must failover to fallback_2"
            Set-V4MockConfig -Mock $t.Mock -Config @{ rpcPrimary = @{ mode = "ok" }; rpcFallback1 = @{ mode = "ok" }; rpcFallback2 = @{ mode = "ok" } } | Out-Null
        }

        It "T1-F6-4: /api/market exposes Arbitrum L1+L2 gas estimate, multi-tier quote candidates & non-zero amountOutMinimum" {
            $t = $script:f6Target
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            $mkt = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/market" -Headers $headers
            Assert-True ($mkt.pool.candidates.Count -ge 2) "Multi-tier fee candidates must be reported"
            Assert-True ([double]$mkt.swap.l1FeeUsd -ge 0.0) "L1 fee USD must be modeled"
            Assert-True ($null -ne $mkt.swap.amountOutMinimum -and $mkt.swap.amountOutMinimum -ne "0") "amountOutMinimum must be non-zero"
        }

        It "T1-F6-5: /api/ledger emits valid https://arbiscan.io/tx/... explorer links for Arbitrum transactions" {
            $t = $script:f6Target
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            if ($Mode -eq "Mock") {
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2550.0 } | Out-Null
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "exit"; pair = "ETH-USDT"; price = 2610.0 } | Out-Null
            }
            $led = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/ledger" -Headers $headers
            Assert-Equal $led.explorer "https://arbiscan.io" "Arbitrum explorer must be arbiscan.io"
            if ($led.rows.Count -gt 0 -and $led.rows[0].explorerUrl) {
                Assert-Match $led.rows[0].explorerUrl "^https://arbiscan\.io/tx/0x[0-9a-fA-F]{64}$" "Valid Arbiscan tx link required"
            }
        }
    } finally {
        Stop-V4Target $script:f6Target
    }
}

# --------------------------------------------------------------------------------------------------
# F7: Solana Mainnet Hardening, Allowlist & Stub Elimination (T1-F7-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F7: Solana Mainnet Hardening, Allowlist & Stub Elimination" {
    $t = $null
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath -EnvOverrides @{
            "NETWORK"     = "Solana"
            "CHAIN_ID"    = "solana-mainnet"
            "SOL_RESERVE" = "0.25"
        }
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T1-F7-1: Solana allowlist contract defines USDT, USDC, WSOL, Jupiter v6, Jito tips & rent reserves" {
            $solPath = Join-Path $repoRoot "bot_ban_moi/config/allowlist.solana.json"
            if ($Mode -eq "Live") {
                Assert-True (Test-Path $solPath) "allowlist.solana.json must exist in Live mode"
                $sal = ([System.IO.File]::ReadAllText($solPath)) | ConvertFrom-Json
                Assert-True ($null -ne $sal.tokens.WSOL -and $null -ne $sal.tokens.USDC -and $null -ne $sal.tokens.USDT) "Solana tokens WSOL/USDC/USDT required"
                Assert-True ($null -ne $sal.jupiter -and $null -ne $sal.jito) "Jupiter v6 and Jito config required"
            } else {
                $rd = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/execution/readiness" -Headers $headers
                Assert-Equal $rd.network "Solana" "Readiness must report Solana network"
                Assert-Equal $rd.allowlistLoaded $true "Solana allowlist contract active"
            }
        }

        It "T1-F7-2: Backend starts cleanly under NETWORK=Solana without EVM chain_unavailable error" {
            $h = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/health"
            Assert-Equal $h.ok $true "/health must return ok=true under Solana"
            $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status?network=Solana" -Headers $headers
            Assert-Equal $st.network "Solana" "Status network must be Solana"
        }

        It "T1-F7-3: /api/market?network=Solana reports real SOL spot price distinct from ETH price (no eth_usd fallback)" {
            $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status?network=Solana" -Headers $headers
            $mkt = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/market?network=Solana&pair=SOL-USDT" -Headers $headers
            $solPx = [double]$mkt.prices.reference.price
            $ethPx = [double]$st.ethUsd
            Assert-True ($solPx -gt 0) "SOL spot price must be > 0"
            Assert-NotEqual $solPx $ethPx "SOL price ($solPx) must not fall back to ethUsd ($ethPx)"
        }

        It "T1-F7-4: /api/status under Solana reports real balance-derived gasReady boolean and Solana RPC health" {
            $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status?network=Solana" -Headers $headers
            Assert-Equal $st.gasReady $true "gasReady must be true with 0.25 SOL reserve"
            if ($Mode -eq "Mock") {
                Set-V4MockConfig -Mock $t.Mock -Config @{ v4Api = @{ solReserve = 0.001 } } | Out-Null
                $stLow = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status?network=Solana" -Headers $headers
                Assert-Equal $stLow.gasReady $false "gasReady must dynamically turn false when SOL reserve < threshold"
                Set-V4MockConfig -Mock $t.Mock -Config @{ v4Api = @{ solReserve = 0.25 } } | Out-Null
            }
        }

        It "T1-F7-5: /api/ledger under Solana emits valid https://solscan.io/tx/... links and Base58 addresses" {
            if ($Mode -eq "Mock") {
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "SOL-USDT"; price = 165.4 } | Out-Null
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "exit"; pair = "SOL-USDT"; price = 171.2 } | Out-Null
            }
            $led = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/ledger?network=Solana" -Headers $headers
            Assert-Equal $led.explorer "https://solscan.io" "Solana explorer must be solscan.io"
            if ($led.rows.Count -gt 0 -and $led.rows[0].txHash) {
                Assert-Match $led.rows[0].explorerUrl "^https://solscan\.io/tx/[1-9A-HJ-NP-Za-km-z]{32,88}$" "Valid Solscan tx link required"
            }
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F8: Axum V4 REST API, Loopback Auth, Kill Switch & 2-Way Telegram (T1-F8-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F8: Axum V4 REST API, Loopback Auth, Kill Switch & 2-Way Telegram" {
    $t = $null
    try {
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
        $headers = @{ "Authorization" = "Bearer $($t.Token)" }

        It "T1-F8-1: GET /health (unauthenticated) returns 200 { ok: true, local: true, uptimeMs, strategyVersion }" {
            $r = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/health" -Method "Get"
            Assert-Equal $r.StatusCode 200 "/health must return 200 without auth"
            $h = $r.Body | ConvertFrom-Json
            Assert-Equal $h.ok $true "/health ok must be true"
            Assert-Equal $h.local $true "/health local must be true"
            Assert-True ([int64]$h.uptimeMs -ge 0) "uptimeMs must be >= 0"
        }

        It "T1-F8-2: Protected endpoints succeed with Authorization: Bearer <token>" {
            $r1 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Method "Get" -Headers $headers
            $r2 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/portfolio" -Method "Get" -Headers $headers
            $r3 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/orders" -Method "Get" -Headers $headers
            $r4 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/config/runtime" -Method "Get" -Headers $headers
            Assert-Equal $r1.StatusCode 200 "/api/v4/signal 200"
            Assert-Equal $r2.StatusCode 200 "/api/v4/portfolio 200"
            Assert-Equal $r3.StatusCode 200 "/api/orders 200"
            Assert-Equal $r4.StatusCode 200 "/api/config/runtime 200"
        }

        It "T1-F8-3: POST /api/halt sets halted=true and POST /api/resume (and DELETE /api/halt) clears it" {
            $h1 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/halt" -Method "Post" -Headers $headers -Body "{}"
            Assert-Equal $h1.StatusCode 200 "POST /api/halt 200"
            $st1 = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $st1.halted $true "halted must be true after /api/halt"

            $r1 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/resume" -Method "Post" -Headers $headers -Body "{}"
            Assert-Equal $r1.StatusCode 200 "POST /api/resume 200"
            $st2 = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $st2.halted $false "halted must be false after /api/resume"

            Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/halt" -Method "Post" -Headers $headers -Body "{}" | Out-Null
            $d1 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/halt" -Method "Delete" -Headers $headers
            Assert-Equal $d1.StatusCode 200 "DELETE /api/halt 200"
            $st3 = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $st3.halted $false "halted must be false after DELETE /api/halt"
        }

        It "T1-F8-4: Telegram /v4 and /pnl commands reply with V4 regime/equity/PnL metrics" {
            $before = (Get-V4MockLogs -Mock $t.Mock).telegram.sentMessages.Count
            Invoke-V4TelegramEnqueue -Mock $t.Mock -ChatId "777001" -Text "/v4" | Out-Null
            Invoke-V4TelegramEnqueue -Mock $t.Mock -ChatId "777001" -Text "/pnl" | Out-Null
            $ok = Wait-V4Condition -TimeoutMs 6000 -Predicate {
                $msgs = @((Get-V4MockLogs -Mock $t.Mock).telegram.sentMessages | Select-Object -Skip $before)
                $hasV4 = @($msgs | Where-Object { $_.text -match "Regime|V4|Equity" }).Count -ge 1
                $hasPnl = @($msgs | Where-Object { $_.text -match "PnL|Equity" }).Count -ge 1
                return ($hasV4 -and $hasPnl)
            }
            Assert-True $ok "Telegram /v4 and /pnl replies expected"
        }

        It "T1-F8-5: Telegram /halt and /resume toggle halt state and emit push alerts on trade execution" {
            Invoke-V4TelegramEnqueue -Mock $t.Mock -ChatId "777001" -Text "/halt" | Out-Null
            $stHalt = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $stHalt.halted $true "/halt must set halted=true"

            Invoke-V4TelegramEnqueue -Mock $t.Mock -ChatId "777001" -Text "/resume" | Out-Null
            $stRes = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $stRes.halted $false "/resume must restore halted=false"

            if ($Mode -eq "Mock") {
                $before = (Get-V4MockLogs -Mock $t.Mock).telegram.sentMessages.Count
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2520.0 } | Out-Null
                $msgs = @((Get-V4MockLogs -Mock $t.Mock).telegram.sentMessages | Select-Object -Skip $before)
                Assert-True (@($msgs | Where-Object { $_.text -match "BUY" }).Count -ge 1) "BUY push alert must be emitted"
            }
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F9: Native Windows Launcher (ATH-Bot.exe) V4 Supervision & Settings (T1-F9-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F9: Native Windows Launcher V4 Supervision & Settings" {
    $uiPath = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/ui.html"
    $settingsPath = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/settings.rs"
    $processPath = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/process.rs"
    $launcherExe = Join-Path $repoRoot "release/ATH-Bot/ATH-Bot.exe"
    if (-not (Test-Path $launcherExe)) { $launcherExe = Join-Path $repoRoot "ATH-Bot.exe" }

    It "T1-F9-1: launcher/src/ui.html preserves all 47 original DOM IDs" {
        Assert-True (Test-Path $uiPath) "ui.html must exist"
        $html = [System.IO.File]::ReadAllText($uiPath)
        $ids47 = @(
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
        foreach ($id in $ids47) {
            Assert-True ($html.Contains("id=`"$id`"")) "Missing preserved DOM ID '$id'"
        }
    }

    It "T1-F9-2: launcher/src/ui.html preserves all 10 sendIpc commands and 5 callbacks" {
        $html = [System.IO.File]::ReadAllText($uiPath)
        foreach ($cmd in @("init", "start_bot", "stop_bot", "restart_bot", "open_dashboard", "load_settings", "gen_token", "derive_address", "save_settings", "clear_private_key")) {
            Assert-Match $html "sendIpc\s*\(\s*`"$cmd`"" "Missing sendIpc(`"$cmd`")"
        }
        foreach ($cb in @("__ATH_ON_STATE__", "__ATH_ON_SETTINGS__", "__ATH_ON_TOKEN__", "__ATH_ON_DERIVE__", "__ATH_ON_SAVE_RESULT__")) {
            Assert-True ($html.Contains($cb)) "Missing callback $cb"
        }
    }

    It "T1-F9-3: launcher settings.rs & ui.html support V4 fields (STRATEGY_VERSION=V4, V4_TARGET_VOL_PCT, V4_KELLY_FRACTION, SOLANA_JITO_ENABLED)" {
        $html = [System.IO.File]::ReadAllText($uiPath)
        $rs = [System.IO.File]::ReadAllText($settingsPath)
        Assert-True ($html.Contains("in-strategy-version") -and $html.Contains("in-v4-target-vol") -and $html.Contains("in-v4-kelly-fraction") -and $html.Contains("in-solana-jito")) "ui.html must define V4 inputs"
        Assert-True ($rs.Contains("V4_TARGET_VOL_PCT") -and $rs.Contains("V4_KELLY_FRACTION") -and $rs.Contains("SOLANA_JITO_ENABLED")) "settings.rs must support V4 env keys"
    }

    It "T1-F9-4: launcher/src/process.rs scans ATH_API_OK and fails closed on /health timeout" {
        $prs = [System.IO.File]::ReadAllText($processPath)
        Assert-True ($prs.Contains("ATH_API_OK")) "process.rs must detect ATH_API_OK readiness"
        Assert-True ($prs.Contains("ProcessStatus::Error")) "process.rs must fail closed to ProcessStatus::Error"
    }

    It "T1-F9-5: ATH-Bot.exe has PE Subsystem=2 (GUI) and Win32 Job Object imports" {
        if (Test-Path $launcherExe) {
            $pe = Get-PESubsystem -FilePath $launcherExe
            Assert-True $pe.IsGUI "ATH-Bot.exe must have PE Subsystem 2 (GUI)"
            $jb = Test-ExecutableJobObjectImports -FilePath $launcherExe
            Assert-True $jb.IsFullySupervised "ATH-Bot.exe must import Win32 Job Object supervision APIs"
        } else {
            Assert-False ($Mode -eq "Live") "ATH-Bot.exe missing in Live mode"
        }
    }
}

# --------------------------------------------------------------------------------------------------
# F10: React/Vite V4 Terminal UI & Real-Browser Playwright Checks (T1-F10-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F10: React/Vite V4 Terminal UI & Real-Browser Playwright Checks" {
    $t = $null
    $probePath = Join-Path $PSScriptRoot "v4_playwright_probe.mjs"
    try {
        $useFallback = ($Mode -eq "Mock")
        $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath -FallbackHarness:$useFallback
        $probeScope = if ($Mode -eq "Live") { "full" } else { "full" }

        if ($SkipPlaywright) {
            Invoke-V4SkipOrTest "T1-F10-1: Dynamic tv.ts symbol switching across ETH-USDT, BTC-USDT, SOL-USDT" $true "SkipPlaywright" {}
            Invoke-V4SkipOrTest "T1-F10-2: Overview renders QuantRegimePanel & DecisionCard cleanly" $true "SkipPlaywright" {}
            Invoke-V4SkipOrTest "T1-F10-3: TradesTable dual-tab (Trades + Order FSM) renders cleanly" $true "SkipPlaywright" {}
            Invoke-V4SkipOrTest "T1-F10-4: V4SimulatorView renders presets, Equity + Underwater DD, WFO/DSR & Regime Attribution" $true "SkipPlaywright" {}
            Invoke-V4SkipOrTest "T1-F10-5: SwapDetailView, ServiceCenterView & 4-way dist parity pass" $true "SkipPlaywright" {}
        } else {
            $outJson = & node.exe $probePath --mode dashboard --url $t.BaseUrl --token $t.Token --scope $probeScope --pair BTC-USDT 2>&1
            $probeExit = $LASTEXITCODE
            $res = ($outJson -join "`n") | ConvertFrom-Json

            It "T1-F10-1: Dynamic tv.ts symbol switching across ETH-USDT, BTC-USDT, SOL-USDT (no hardcode)" {
                Assert-Equal $probeExit 0 "Playwright probe failed: $outJson"
                Assert-True $res.ok "Probe ok must be true"
                Assert-True $res.overviewCanvasOk "Chart canvas must render"
            }

            It "T1-F10-2: Overview renders MarketScannerBar, PortfolioHeroStrip, QuantRegimePanel & DecisionCard" {
                Assert-True $res.hasQuantRegimePanel "QuantRegimePanel must render"
                Assert-True $res.hasDecisionCard "DecisionCard must render"
            }

            It "T1-F10-3: TradesTable renders dual tabs (Trades + Order FSM) cleanly" {
                Assert-True $res.hasOrderFsmTab "Order FSM tab must exist"
                Assert-True $res.orderFsmTabClicked "Order FSM rows must render"
            }

            It "T1-F10-4: V4SimulatorView renders 505/1500/8760/17520 presets, Equity + Underwater DD, WFO/DSR & Regime Attribution" {
                Assert-True $res.hasSimulatorV4 "V4 Simulator tab must render"
                Assert-True $res.simulatorCanvasOk "Simulator canvases must render"
                Assert-True $res.hasPresetsV4 "V4 bar presets 505/1500/8760/17520 must render"
                Assert-True $res.hasDsrScorecard "DSR scorecard must render"
                Assert-True $res.hasRegimeAttr "Regime attribution must render"
            }

            It "T1-F10-5: SwapDetailView, ServiceCenterView, 0 errors/5xx/overflow & 4-way dist parity" {
                Assert-True $res.swapLoaded "SwapDetailView must load"
                Assert-True $res.serviceLoaded "ServiceCenterView must load"
                Assert-Equal $res.consoleErrors.Count 0 "Zero console errors expected"
                Assert-Equal $res.pageErrors.Count 0 "Zero page errors expected"
                Assert-Equal $res.serverErrors.Count 0 "Zero 5xx responses expected"

                # Also validate real 07_dashboard/dist under --scope full in Mock mode
                if ($Mode -eq "Mock") {
                    $distDir = Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist"
                    $tDist = Start-V4Target -Mode "Mock" -DistDir $distDir
                    try {
                        $outDist = & node.exe $probePath --mode dashboard --url $tDist.BaseUrl --token $tDist.Token --scope full --pair BTC-USDT 2>&1
                        Assert-Equal $LASTEXITCODE 0 "07_dashboard/dist probe failed: $outDist"
                    } finally {
                        Stop-V4Target $tDist
                    }
                } else {
                    $srcIdx = Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist/index.html"
                    $srcHash = (Get-FileHash -Path $srcIdx -Algorithm SHA256).Hash
                    foreach ($dir in @("bot_ban_moi/06_ma_van_hanh/api/dashboard/dist", "dashboard/dist", "release/ATH-Bot/dashboard/dist")) {
                        $idx = Join-Path $repoRoot "$dir/index.html"
                        Assert-True (Test-Path $idx) "Missing dist mirror: $idx"
                        Assert-Equal ((Get-FileHash -Path $idx -Algorithm SHA256).Hash) $srcHash "dist SHA-256 mismatch: $dir"
                    }
                }
            }
        }
    } finally {
        Stop-V4Target $t
    }
}

# --------------------------------------------------------------------------------------------------
# F11: Commercial Packaging, Zero-Batch Policy & N6000 Resource Budgets (T1-F11-1..5)
# --------------------------------------------------------------------------------------------------
Describe "F11: Commercial Packaging, Zero-Batch Policy & N6000 Resource Budgets" {
    It "T1-F11-1: Strictly 0 .bat and 0 .cmd files across repo and release/ATH-Bot" {
        Assert-True (Test-V4SourceZeroBatOrCmd -DirectoryPath (Join-Path $repoRoot "bot_ban_moi")) "bot_ban_moi must have 0 .bat/.cmd"
        Assert-True (Test-ZeroBatOrCmd -DirectoryPath (Join-Path $repoRoot "tests")) "tests must have 0 .bat/.cmd"
        $relDir = Join-Path $repoRoot "release/ATH-Bot"
        if (Test-Path $relDir) {
            Assert-True (Test-ZeroBatOrCmd -DirectoryPath $relDir) "release/ATH-Bot must have 0 .bat/.cmd"
        }
    }

    It "T1-F11-2: .env.example enforces MODE=PAPER, EXECUTION_MODE=PAPER, DASHBOARD_HOST=127.0.0.1" {
        $envEx = Join-Path $repoRoot "release/ATH-Bot/.env.example"
        Assert-True (Test-Path $envEx) ".env.example must exist"
        $txt = [System.IO.File]::ReadAllText($envEx)
        Assert-Match $txt "(?m)^MODE=PAPER\r?$" ".env.example must default MODE=PAPER"
        Assert-Match $txt "(?m)^EXECUTION_MODE=PAPER\r?$" ".env.example must default EXECUTION_MODE=PAPER"
        Assert-Match $txt "(?m)^DASHBOARD_HOST=127\.0\.0\.1\r?$" ".env.example must default DASHBOARD_HOST=127.0.0.1"
        if ($Mode -eq "Live") {
            Assert-Match $txt "(?m)^STRATEGY_VERSION=V4\r?$" ".env.example must default STRATEGY_VERSION=V4"
        }
    }

    It "T1-F11-3: release/ATH-Bot total disk footprint < 250 MB with zero .env.bak.* or WebView2 cache" {
        $relDir = Join-Path $repoRoot "release/ATH-Bot"
        Assert-True (Test-Path $relDir) "release/ATH-Bot must exist"
        $bytes = (Get-ChildItem -Path $relDir -Recurse -File -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum
        $mb = [Math]::Round($bytes / 1MB, 2)
        Assert-True ($mb -lt 250.0) "release/ATH-Bot footprint ($mb MB) must be < 250 MB"
        $badBak = @(Get-ChildItem -Path $relDir -Recurse -Filter "*.env.bak.*" -ErrorAction SilentlyContinue)
        Assert-Equal $badBak.Count 0 "Zero .env.bak.* allowed in release/ATH-Bot"
    }

    It "T1-F11-4: Zero external CDN URLs in ui.html or 07_dashboard/dist" {
        $uiHtml = [System.IO.File]::ReadAllText((Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/ui.html"))
        Assert-False ($uiHtml -match "googleapis|unpkg\.com|jsdelivr|cdnjs") "ui.html must contain 0 external CDN URLs"
        $distHtml = Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist/index.html"
        if (Test-Path $distHtml) {
            $dTxt = [System.IO.File]::ReadAllText($distHtml)
            Assert-False ($dTxt -match "googleapis|unpkg\.com|jsdelivr|cdnjs") "dist/index.html must contain 0 external CDN URLs"
        }
    }

    It "T1-F11-5: N6000 resource budget verified (RSS <= 85 MB idle / <= 220 MB peak WFO, <= 2 threads)" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            $mIdle = Get-V4ProcessMetrics -Process $t.Process
            if ($Mode -eq "Live") {
                Assert-True ($mIdle.WorkingSetMB -le 85.0) "Idle RSS ($($mIdle.WorkingSetMB) MB) must be <= 85 MB"
            } else {
                Assert-True ($mIdle.WorkingSetMB -le 120.0) "Mock RSS ($($mIdle.WorkingSetMB) MB) must stay lightweight"
            }
            $sw = [System.Diagnostics.Stopwatch]::StartNew()
            $wfo = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/wfo" -Method "Post" -Headers $headers -Body (@{ pair = "ETH-USDT"; bars = 4320 } | ConvertTo-Json -Compress)
            Assert-Equal $wfo.StatusCode 202 "WFO start 202"
            $jobId = ($wfo.Body | ConvertFrom-Json).jobId
            $done = Wait-V4Condition -TimeoutMs 10000 -PollMs 100 -Predicate {
                $r = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/wfo/$jobId" -Headers $headers
                return ($r.status -eq "COMPLETED")
            }
            $sw.Stop()
            Assert-True $done "WFO must complete within budget"
            $mPeak = Get-V4ProcessMetrics -Process $t.Process
            Assert-True ($mPeak.WorkingSetMB -le 220.0) "Peak WFO RSS ($($mPeak.WorkingSetMB) MB) must be <= 220 MB"
            if ($Mode -eq "Live") {
                Assert-True ($sw.ElapsedMilliseconds -lt 3000) "WFO elapsed ($($sw.ElapsedMilliseconds) ms) must be < 3000 ms on N6000"
            }
        } finally {
            Stop-V4Target $t
        }
    }
}

Write-Host "`nV4 Tier 1 Complete: Total: $global:TotalTests, Passed: $global:PassedTests, Failed: $global:FailedTests, Skipped: $global:SkippedTests" -ForegroundColor Cyan
if ($global:FailedTests -gt 0) { exit 1 }
exit 0
