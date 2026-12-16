# ATH Bot V4 Tier 3: Cross-Feature Combination E2E Suite (12 Tests: CF-V4-01..CF-V4-12)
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
Write-Host " V4 TIER 3: CROSS-FEATURE COMBINATIONS (12 TESTS | Mode=$Mode)" -ForegroundColor Magenta
Write-Host "==========================================================" -ForegroundColor Magenta

Describe "Cross-Feature Combinations (CF-V4-01..12)" {

    It "CF-V4-01 (F1+F2+F5): Uptrend pullback -> TREND_UP -> BUY -> Chandelier rally -> EXIT -> FSM + summary" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
            Assert-Equal $sig.regime "TREND_UP" "Expected TREND_UP signal"
            if ($Mode -eq "Mock") {
                $b = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2500.0 }
                Assert-Equal $b.side "BUY" "BUY executed"
                $r = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "rally"; pair = "ETH-USDT"; price = 2700.0 }
                Assert-True ([double]$r.pairState.chandelierStopPrice -gt 2500.0) "Chandelier stop trailed upward"
                $x = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "exit"; pair = "ETH-USDT"; price = 2620.0 }
                Assert-Equal $x.order.status "CONFIRMED" "EXIT order CONFIRMED"
                $l = Get-V4MockLogs -Mock $t.Mock
                Assert-True ($l.paperSummary.cycles.Count -ge 2) "paperSummary recorded cycle"
            }
        } finally {
            Stop-V4Target $t
        }
    }

    It "CF-V4-02 (F4+F5+F8): Multi-pair isolation (ETH-USDT active + BTC-USDT flat) across portfolio, signal & orders" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            if ($Mode -eq "Mock") {
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2550.0 } | Out-Null
            }
            $port = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/portfolio" -Headers $headers
            $ethSig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
            $btcSig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=BTC-USDT" -Headers $headers
            $ord = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/orders?pair=ETH-USDT&limit=10" -Headers $headers
            Assert-True ($ord.orders.Count -ge 1) "ETH-USDT orders returned"
            Assert-Equal $ethSig.pair "ETH-USDT" "ETH-USDT signal isolated"
            Assert-Equal $btcSig.pair "BTC-USDT" "BTC-USDT signal isolated"
            if ($Mode -eq "Mock") {
                $ethP = $port.pairs | Where-Object { $_.pair -eq "ETH-USDT" } | Select-Object -First 1
                $btcP = $port.pairs | Where-Object { $_.pair -eq "BTC-USDT" } | Select-Object -First 1
                Assert-Equal $ethP.active $true "ETH active"
                Assert-Equal $btcP.active $false "BTC flat"
            }
        } finally {
            Stop-V4Target $t
        }
    }

    It "CF-V4-03 (F5+F8): Worker BUY + Telegram push alert -> /halt blocks next trade -> /resume restores" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            if ($Mode -eq "Mock") {
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2520.0 } | Out-Null
            }
            Invoke-V4TelegramEnqueue -Mock $t.Mock -ChatId "777001" -Text "/halt" | Out-Null
            $st1 = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $st1.halted $true "/halt sets halted=true"
            if ($Mode -eq "Mock") {
                $blocked = Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "BTC-USDT"; price = 66500.0 }
                Assert-Equal $blocked.blockedByHalt $true "Halted worker blocks BUY"
            }
            Invoke-V4TelegramEnqueue -Mock $t.Mock -ChatId "777001" -Text "/resume" | Out-Null
            $st2 = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $st2.halted $false "/resume restores halted=false"
        } finally {
            Stop-V4Target $t
        }
    }

    It "CF-V4-04 (F2+F3+F8): POST /api/config/runtime updates sizing and reflects in /api/v4/signal & /api/v4/backtest" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            $patch = (@{ targetVolPct = 26.0; kellyFraction = 0.50 } | ConvertTo-Json -Compress)
            $r = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/config/runtime" -Method "Post" -Headers $headers -Body $patch
            Assert-Equal $r.StatusCode 200 "Runtime config update 200"
            $sig = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/signal?pair=ETH-USDT" -Headers $headers
            Assert-Equal ([double]$sig.sizing.targetVolPct) 26.0 "Signal reflects updated targetVolPct=26.0"
            Assert-Equal ([double]$sig.sizing.kellyFraction) 0.50 "Signal reflects updated kellyFraction=0.50"
            $bt = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/backtest" -Method "Post" -Headers $headers -Body (@{ pair = "ETH-USDT"; bars = 900 } | ConvertTo-Json -Compress)
            Assert-Equal $bt.StatusCode 200 "Backtest succeeds after runtime config update"
        } finally {
            Stop-V4Target $t
        }
    }

    It "CF-V4-05 (F3+F4+F11): POST /api/v4/wfo triggers 409 lock, persists result & respects RSS ceiling" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            if ($Mode -eq "Mock") { Set-V4MockConfig -Mock $t.Mock -Config @{ v4Api = @{ wfoDurationMs = 4000 } } | Out-Null }
            $r1 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/wfo" -Method "Post" -Headers $headers -Body (@{ bars = 4320 } | ConvertTo-Json -Compress)
            Assert-Equal $r1.StatusCode 202 "First WFO 202"
            $jId = ($r1.Body | ConvertFrom-Json).jobId
            $r2 = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/v4/wfo" -Method "Post" -Headers $headers -Body (@{ bars = 4320 } | ConvertTo-Json -Compress)
            Assert-Equal $r2.StatusCode 409 "Concurrent WFO 409"
            $done = Wait-V4Condition -TimeoutMs 10000 -PollMs 100 -Predicate {
                (Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/wfo/$jId" -Headers $headers).status -eq "COMPLETED"
            }
            Assert-True $done "WFO completed"
            $m = Get-V4ProcessMetrics -Process $t.Process
            Assert-True ($m.WorkingSetMB -le 220.0) "Peak RSS ($($m.WorkingSetMB) MB) <= 220 MB"
        } finally {
            Stop-V4Target $t
        }
    }

    It "CF-V4-06 (F6+F5+F8): Arbitrum primary RPC 429 mid-run -> fails over to fallback_1 -> recovers to primary" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            Set-V4MockConfig -Mock $t.Mock -Config @{ rpcPrimary = @{ mode = "http_429" } } | Out-Null
            $st1 = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers
            Assert-Equal $st1.host.rpc.activeEndpoint "fallback_1" "Mid-run 429 switches to fallback_1"
            Set-V4MockConfig -Mock $t.Mock -Config @{ rpcPrimary = @{ mode = "ok" } } | Out-Null
            $rec = Wait-V4Condition -TimeoutMs 10000 -PollMs 250 -Predicate {
                (Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status" -Headers $headers).host.rpc.activeEndpoint -eq "primary"
            }
            Assert-True $rec "Primary endpoint recovers cleanly"
        } finally {
            Stop-V4Target $t
        }
    }

    It "CF-V4-07 (F7+F4+F8): NETWORK=Solana switches /api/market, /api/status, /api/ledger to real SOL & Solscan" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath -EnvOverrides @{
                "NETWORK"           = "Solana"
                "CHAIN_ID"          = "solana-mainnet"
                "SOLANA_CONFIGURED" = "true"
                "SOL_RESERVE"       = "0.30"
            }
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            $st = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/status?network=Solana" -Headers $headers
            $mkt = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/market?network=Solana&pair=SOL-USDT" -Headers $headers
            $led = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/ledger?network=Solana" -Headers $headers
            Assert-Equal $st.network "Solana" "Status network Solana"
            Assert-NotEqual ([double]$mkt.prices.reference.price) ([double]$st.ethUsd) "No eth_usd fallback on Solana"
            Assert-Equal $led.explorer "https://solscan.io" "Solscan explorer active"
        } finally {
            Stop-V4Target $t
        }
    }

    Invoke-V4SkipOrTest "CF-V4-08 (F6+F8+F10): RPC URL with secret token renders Telemetry with 0 secret leak in DOM" ([bool]$SkipPlaywright) "SkipPlaywright" {
        $t = $null
        try {
            $secret = "SUPER_SECRET_RPC_KEY_9988"
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath -FallbackHarness:($Mode -eq "Mock") -EnvOverrides @{
                "ARB_RPC_PRIMARY" = "https://arb-mainnet.g.alchemy.com/v2/$secret"
            }
            $out = & node.exe $probePath --mode dashboard --url $t.BaseUrl --token $t.Token --scope full --secret-leak $secret 2>&1
            Assert-Equal $LASTEXITCODE 0 "Playwright secret-leak probe failed: $out"
            $res = ($out -join "`n") | ConvertFrom-Json
            Assert-Equal $res.secretLeaked $false "Secret RPC key must never leak into DOM"
            Assert-True $res.rpcStatusVisible "Telemetry RPC status must render"
        } finally {
            Stop-V4Target $t
        }
    }

    Invoke-V4SkipOrTest "CF-V4-09 (F8+F10): Telegram /halt -> Playwright Dashboard immediately displays halted banner" ([bool]$SkipPlaywright) "SkipPlaywright" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath -FallbackHarness:($Mode -eq "Mock")
            Invoke-V4TelegramEnqueue -Mock $t.Mock -ChatId "777001" -Text "/halt" | Out-Null
            $out = & node.exe $probePath --mode dashboard --url $t.BaseUrl --token $t.Token --scope full --expect-halted 2>&1
            Assert-Equal $LASTEXITCODE 0 "Playwright halted probe failed: $out"
            $res = ($out -join "`n") | ConvertFrom-Json
            Assert-True $res.haltedTextVisible "Dashboard must display HALTED banner"
        } finally {
            Stop-V4Target $t
        }
    }

    Invoke-V4SkipOrTest "CF-V4-10 (F1+F3+F10): Playwright V4SimulatorView triggers 8760 backtest & WFO -> Equity/DD/DSR with 0 errors" ([bool]$SkipPlaywright) "SkipPlaywright" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath -FallbackHarness:($Mode -eq "Mock")
            $out = & node.exe $probePath --mode dashboard --url $t.BaseUrl --token $t.Token --scope full 2>&1
            Assert-Equal $LASTEXITCODE 0 "Playwright simulator probe failed: $out"
            $res = ($out -join "`n") | ConvertFrom-Json
            Assert-True $res.simulatorLoaded "V4SimulatorView loaded"
            Assert-True $res.simulatorCanvasOk "Equity + DD canvases rendered"
            Assert-True $res.hasDsrScorecard "DSR scorecard rendered"
            Assert-Equal $res.consoleErrors.Count 0 "Zero console errors"
        } finally {
            Stop-V4Target $t
        }
    }

    Invoke-V4SkipOrTest "CF-V4-11 (F9+F10+F11): Launcher ui.html (47 IDs, V4 controls, masking) + zero .bat/.cmd pre-flight" ([bool]$SkipPlaywright) "SkipPlaywright" {
        $uiPath = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/ui.html"
        $out = & node.exe $probePath --mode launcher --file $uiPath --expect-v4 2>&1
        Assert-Equal $LASTEXITCODE 0 "Launcher probe failed: $out"
        $res = ($out -join "`n") | ConvertFrom-Json
        Assert-True $res.launcher47IdsOk "47 DOM IDs preserved"
        Assert-True $res.launcher10CmdsOk "10 sendIpc commands preserved"
        Assert-True $res.launcher5CbsOk "5 callbacks preserved"
        Assert-True $res.launcherV4FieldsOk "V4 launcher fields active"
        Assert-True (Test-V4SourceZeroBatOrCmd -DirectoryPath (Join-Path $repoRoot "bot_ban_moi")) "Zero .bat/.cmd"
    }

    It "CF-V4-12 (F4+F5+F8): POST /api/paper/reset clears active pair_states and resets equity to $1,000 cleanly" {
        $t = $null
        try {
            $t = Start-V4Target -Mode $Mode -BackendExePath $BackendExePath
            $headers = @{ "Authorization" = "Bearer $($t.Token)" }
            if ($Mode -eq "Mock") {
                Invoke-V4WorkerStep -Mock $t.Mock -Payload @{ action = "buy"; pair = "ETH-USDT"; price = 2500.0 } | Out-Null
            }
            $r = Invoke-V4HttpWithStatus -Uri "$($t.BaseUrl)/api/paper/reset" -Method "Post" -Headers $headers -Body (@{ initialEquityUsd = 1000 } | ConvertTo-Json -Compress)
            Assert-Equal $r.StatusCode 200 "Paper reset 200"
            $port = Invoke-ATHRestMethod -Uri "$($t.BaseUrl)/api/v4/portfolio" -Headers $headers
            Assert-Equal ([double]$port.equityUsd) 1000.0 "Equity reset to 1000.0"
            foreach ($ps in $port.pairs) {
                Assert-Equal $ps.active $false "Pair $($ps.pair) active cleared"
            }
        } finally {
            Stop-V4Target $t
        }
    }
}

Write-Host "`nV4 Tier 3 Complete: Total: $global:TotalTests, Passed: $global:PassedTests, Failed: $global:FailedTests, Skipped: $global:SkippedTests" -ForegroundColor Cyan
if ($global:FailedTests -gt 0) { exit 1 }
exit 0
