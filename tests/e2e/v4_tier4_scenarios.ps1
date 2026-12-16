# ATH Bot V4 Tier 4: Real-World Application Scenarios E2E Suite (6 Scenarios: SC-V4-01..SC-V4-06)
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
$probePath = Join-Path $PSScriptRoot "v4_playwright_probe.mjs"

Write-Host "==========================================================" -ForegroundColor Magenta
Write-Host " V4 TIER 4: REAL-WORLD SCENARIOS (6 SCENARIOS | Mode=$Mode)" -ForegroundColor Magenta
Write-Host "==========================================================" -ForegroundColor Magenta

Describe "Real-World Application Scenarios (SC-V4-01..06)" {

    It "SC-V4-01 (F1+F2+F4+F5): Autonomous 24/7 Multi-Pair Paper Trading Lifecycle (BUY -> Rally -> Chandelier EXIT)" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }

            $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
            Assert-Equal $sig.strategyVersion "V4" "V4 strategy active"

            if ($Mode -eq "Mock") {
                $buy = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2500.0 }
                Assert-Equal $buy.executed $true "BUY executed"
                $rally = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "rally"; pair = "ETH-USDT"; price = 2720.0 }
                Assert-True ([double]$rally.pairState.chandelierStopPrice -gt 2500.0) "Chandelier stop raised"
                $exit = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "exit"; pair = "ETH-USDT"; price = 2640.0 }
                Assert-Equal $exit.order.status "CONFIRMED" "EXIT order CONFIRMED"

                $port = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/portfolio" -Headers $headers
                Assert-True ([double]$port.equityUsd -gt 1000.0) "Portfolio equity increased after winning trade"
                $led = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/ledger" -Headers $headers
                Assert-True ($led.rows.Count -ge 2) "Ledger contains BUY + EXIT rows"
                $l = Get-V4MockLogs -Mock $t.Mock
                Assert-True ([int64]$l.heartbeat.tsMs -gt 0) "Heartbeat updated"
                Assert-True ($l.paperSummary.cycles.Count -ge 2) "paperSummary updated"
                Assert-True ($l.supabase.pairStates.Count -ge 2 -and $l.supabase.orders.Count -ge 2) "Supabase V4 sync recorded"
            } else {
                $ok = Wait-V4Condition -TimeoutMs 15000 -Predicate { (Test-Path $t.DbPath) -and (Test-Path $t.HeartbeatPath) }
                Assert-True $ok "SQLite DB and HEARTBEAT_FILE created"
            }
        } finally {
            Stop-V4Target $t
        }
    }

    It "SC-V4-02 (F3+F10+F11): Quant Analyst 2Y (17520 bars) Backtest & Rolling Purged WFO (409 lock + DSR >= 0.95 + RSS)" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }

            $btResp = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/backtest" -Method "Post" -Headers $headers -Body (@{ pair = "ETH-USDT"; bars = 17520; initialCapitalUsd = 1000 } | ConvertTo-Json -Compress)
            Assert-Equal $btResp.StatusCode 200 "2Y 17520-bar backtest 200"
            $bt = $btResp.Body | ConvertFrom-Json
            Assert-Equal ([int]$bt.bars) 17520 "2Y backtest returned 17520 bars"
            Assert-True ($bt.regimeAttribution.Count -ge 4) "All 4 regimes attributed"

            if ($Mode -eq "Mock") { Set-V4MockConfig -Mock $t.Mock -Config @{ v4Api = @{ wfoDurationMs = 4000 } } | Out-Null }
            $sw = [System.Diagnostics.Stopwatch]::StartNew()
            $w1 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/wfo" -Method "Post" -Headers $headers -Body (@{ pair = "ETH-USDT"; bars = 8760 } | ConvertTo-Json -Compress)
            Assert-Equal $w1.StatusCode 202 "WFO started 202"
            $jobId = ($w1.Body | ConvertFrom-Json).jobId
            $w2 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/wfo" -Method "Post" -Headers $headers -Body (@{ pair = "ETH-USDT"; bars = 8760 } | ConvertTo-Json -Compress)
            Assert-Equal $w2.StatusCode 409 "Concurrent WFO rejected with 409"

            $doneJob = $null
            $done = Wait-V4Condition -TimeoutMs 15000 -PollMs 100 -Predicate {
                $j = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/wfo/$jobId" -Headers $headers
                if ($j.status -eq "COMPLETED") { $script:sc2Wfo = $j; return $true }
                return $false
            }
            $sw.Stop()
            Assert-True $done "WFO job completed"
            Assert-True ([double]$script:sc2Wfo.result.dsr -ge 0.95) "WFO DSR >= 0.95"
            Assert-True ([double]$script:sc2Wfo.result.oosIsSharpe -ge 0.60) "OOS/IS Sharpe >= 0.60"
            $m = Get-V4ProcessMetrics -Process $t.Process
            Assert-True ($m.WorkingSetMB -le 220.0) "Peak RSS ($($m.WorkingSetMB) MB) <= 220 MB"
            if ($Mode -eq "Live") {
                Assert-True ($sw.ElapsedMilliseconds -lt 3000) "WFO latency < 3s on N6000"
            }
        } finally {
            Stop-V4Target $t
        }
    }

    It "SC-V4-03 (F6+F8): Arbitrum Multi-RPC Chaos (429 -> 503 -> 200 -> recovery) & Telegram Incident Drill" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }

            Set-V4MockConfig -Mock $t.Mock -Config @{ rpcPrimary = @{ mode = "http_429" } } | Out-Null
            $st1 = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $st1.host.rpc.activeEndpoint "fallback_1" "Primary 429 -> fallback_1"

            Set-V4MockConfig -Mock $t.Mock -Config @{ rpcPrimary = @{ mode = "http_429" }; rpcFallback1 = @{ mode = "http_503" } } | Out-Null
            $st2 = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $st2.host.rpc.activeEndpoint "fallback_2" "Fallback_1 503 -> fallback_2"

            Set-V4MockConfig -Mock $t.Mock -Config @{ rpcPrimary = @{ mode = "ok" }; rpcFallback1 = @{ mode = "ok" }; rpcFallback2 = @{ mode = "ok" } } | Out-Null
            $rec = Wait-V4Condition -TimeoutMs 10000 -PollMs 250 -Predicate {
                (Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers).host.rpc.activeEndpoint -eq "primary"
            }
            Assert-True $rec "Primary RPC recovered"

            $before = (Get-V4MockLogs -Mock $t.Mock).telegram.sentMessages.Count
            Invoke-V4TelegramEnqueue -Mock $t.Mock -ChatId "777001" -Text "/status" | Out-Null
            Invoke-V4TelegramEnqueue -Mock $t.Mock -ChatId "777001" -Text "/pnl" | Out-Null
            Invoke-V4TelegramEnqueue -Mock $t.Mock -ChatId "777001" -Text "/halt" | Out-Null
            $stH = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $stH.halted $true "Telegram /halt activated"
            Invoke-V4TelegramEnqueue -Mock $t.Mock -ChatId "777001" -Text "/resume" | Out-Null
            $stR = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $stR.halted $false "Telegram /resume cleared halt"
            $after = (Get-V4MockLogs -Mock $t.Mock).telegram.sentMessages.Count
            Assert-True (($after - $before) -ge 4) "All 4 Telegram incident commands replied"
        } finally {
            Stop-V4Target $t
        }
    }

    It "SC-V4-04 (F4+F7+F8): Solana Mainnet Network Cutover (real SOL price, gasReady, Jito, Solscan, isolated pair_states)" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath -EnvOverrides @{
                "NETWORK"           = "Solana"
                "CHAIN_ID"          = "solana-mainnet"
                "SOLANA_CONFIGURED" = "true"
                "SOL_RESERVE"       = "0.40"
            }
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }

            Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/config/runtime" -Method "Post" -Headers $headers -Body (@{ tradingPair = "SOL-USDT"; solanaJitoEnabled = $true } | ConvertTo-Json -Compress) | Out-Null
            $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status?network=Solana" -Headers $headers
            $mkt = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/market?network=Solana&pair=SOL-USDT" -Headers $headers
            Assert-Equal $st.network "Solana" "Network Solana"
            Assert-Equal $st.gasReady $true "gasReady true with 0.40 SOL"
            Assert-NotEqual ([double]$mkt.prices.reference.price) ([double]$st.ethUsd) "Real SOL price distinct from ETH"
            Assert-Equal $mkt.swap.jitoEnabled $true "Jito flag reflected in swap details"

            if ($Mode -eq "Mock") {
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "SOL-USDT"; price = 165.4 } | Out-Null
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "exit"; pair = "SOL-USDT"; price = 172.0 } | Out-Null
            }
            $led = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/ledger?network=Solana" -Headers $headers
            Assert-Equal $led.explorer "https://solscan.io" "Solscan explorer active"
            $port = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/portfolio" -Headers $headers
            $solPair = $port.pairs | Where-Object { $_.pair -eq "SOL-USDT" } | Select-Object -First 1
            Assert-True ($null -ne $solPair) "Isolated SOL-USDT pair state tracked"
        } finally {
            Stop-V4Target $t
        }
    }

    Invoke-V4SkipOrTest "SC-V4-05 (F8+F10): End-to-End Real-Browser Analyst Session (1280x800 & 390x844 across all V4 views)" ([bool]$SkipPlaywright) "SkipPlaywright" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath -FallbackHarness:($Mode -eq "Mock")
            $out = & node.exe $probePath --mode dashboard --url $t.BaseUrl --token $t.Token --scope full --pair BTC-USDT 2>&1
            Assert-Equal $LASTEXITCODE 0 "Full browser analyst session failed: $out"
            $res = ($out -join "`n") | ConvertFrom-Json
            Assert-True $res.ok "Analyst session ok"
            Assert-True $res.allV4ViewChecksPassed "All V4 views verified"
            Assert-Equal $res.desktopOverflow $false "0 desktop overflow"
            Assert-Equal $res.mobileOverflow $false "0 mobile overflow"
            Assert-Equal $res.consoleErrors.Count 0 "0 console errors"
            Assert-Equal $res.pageErrors.Count 0 "0 page errors"
            Assert-Equal $res.serverErrors.Count 0 "0 5xx responses"
            Assert-Equal $res.externalRequests.Count 0 "0 external requests"
        } finally {
            Stop-V4Target $t
        }
    }

    It "SC-V4-06 (F9+F11): Commercial Pre-Release Packaging, Launcher & Security Audit" {
        $uiPath = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/ui.html"
        if (-not $SkipPlaywright) {
            $out = & node.exe $probePath --mode launcher --file $uiPath --expect-v4 2>&1
            Assert-Equal $LASTEXITCODE 0 "Launcher Playwright audit failed: $out"
        }
        $relDir = Join-Path $repoRoot "release/ATH-Bot"
        Assert-True (Test-Path $relDir) "release/ATH-Bot must exist"
        Assert-True (Test-V4SourceZeroBatOrCmd -DirectoryPath $repoRoot) "0 .bat/.cmd files anywhere in repo"
        Assert-True (Test-ZeroBatOrCmd -DirectoryPath $relDir) "0 .bat/.cmd files in release/ATH-Bot"

        $launcherExe = Join-Path $relDir "ATH-Bot.exe"
        $backendExe = Join-Path $relDir "ath_bot.exe"
        if (Test-Path $launcherExe) {
            Assert-True ((Get-PESubsystem -FilePath $launcherExe).IsGUI) "ATH-Bot.exe PE Subsystem=2 (GUI)"
            Assert-True ((Test-ExecutableJobObjectImports -FilePath $launcherExe).IsFullySupervised) "ATH-Bot.exe Job Object verified"
        }
        if (Test-Path $backendExe) {
            Assert-True ((Get-PESubsystem -FilePath $backendExe).IsCUI) "ath_bot.exe PE Subsystem=3 (CUI)"
        }

        $bytes = (Get-ChildItem -Path $relDir -Recurse -File -ErrorAction SilentlyContinue | Measure-Object -Property Length -Sum).Sum
        Assert-True (($bytes / 1MB) -lt 250.0) "Release footprint < 250 MB"

        if ($Mode -eq "Live") {
            $srcIdx = Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist/index.html"
            $srcHash = (Get-FileHash -Path $srcIdx -Algorithm SHA256).Hash
            foreach ($dir in @("bot_ban_moi/06_ma_van_hanh/api/dashboard/dist", "dashboard/dist", "release/ATH-Bot/dashboard/dist")) {
                $idx = Join-Path $repoRoot "$dir/index.html"
                Assert-True (Test-Path $idx) "Missing dist mirror: $idx"
                Assert-Equal ((Get-FileHash -Path $idx -Algorithm SHA256).Hash) $srcHash "4-way dist SHA-256 mismatch: $dir"
            }
        }
    }
}

Write-Host "`nV4 Tier 4 Complete: Total: $global:TotalTests, Passed: $global:PassedTests, Failed: $global:FailedTests, Skipped: $global:SkippedTests" -ForegroundColor Cyan
if ($global:FailedTests -gt 0) { exit 1 }
exit 0
