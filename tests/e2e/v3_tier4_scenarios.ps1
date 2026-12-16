# V3 Tier 4: Real-World Application Scenarios E2E Test Suite (5 Scenarios: SC-V3-1..5)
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
Write-Host " V3 TIER 4: REAL-WORLD APPLICATION SCENARIOS (5 SCENARIOS)" -ForegroundColor Magenta
Write-Host "==========================================================" -ForegroundColor Magenta

Describe "Real-World Scenarios (SC-V3-1..5)" {
    if ($SkipBinaryCheck) {
        Invoke-SkipOrTest "SC-V3-1 (R1): 24/7 unattended paper loop (BUY -> Trailing Exit -> SQLite + Supabase + Ledger)" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "SC-V3-2 (R2): Multi-RPC chaos drill (429 -> 503 -> 200 -> primary recovery)" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "SC-V3-3 (R3): Remote operator incident loop (/v3, /pnl, 2x SL 72h breaker alert, /halt, /resume)" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "SC-V3-4 (R4): Analyst Playwright session on release dist/ (Overview EMA + Backtest tab)" $true "SkipBinaryCheck" {}
    } else {
        It "SC-V3-1 (R1): 24/7 autonomous paper loop across BUY -> Trailing Wave -> SQLite, paper-summary.json & Supabase" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $hourMs = [int64]3600000
                $nowMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
                $buyEndTs = ([int64][Math]::Floor($nowMs / $hourMs) - 10) * $hourMs
                $series = New-V3CandleSeries -Scenario "UptrendBuy" -Count 512 -EndTsMs $buyEndTs
                $lastBar = $series[$series.Count - 1]
                Set-V3MockConfig -Mock $mock -Config @{
                    okx    = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $series }
                    kraken = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $series }
                } | Out-Null

                $backend = Start-V3Backend -EnvOverrides @{
                    "OKX_API_BASE"              = $mock.OkxUrl
                    "KRAKEN_API_BASE"           = $mock.KrakenUrl
                    "V3_WORKER_INTERVAL_S"      = "1"
                    "SUPABASE_URL"              = $mock.SupabaseUrl
                    "SUPABASE_SERVICE_ROLE_KEY" = "sb_e2e_secret"
                }
                $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

                $sawBuy = Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    if (-not (Test-Path $backend.DbPath)) { return $false }
                    $rows = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT trade_id FROM trades WHERE side='BUY'"
                    return ($rows.Count -ge 1)
                }
                Assert-True $sawBuy "SC-V3-1 phase 1: BUY must execute"

                # Push rally (+9%) then Trailing Stop exit (-3.5%)
                $entryPx = [double]$lastBar.close
                $list = New-Object System.Collections.ArrayList
                foreach ($c in $series) { [void]$list.Add($c) }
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

                $sawExit = Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    $rows = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT trade_id FROM trades WHERE side='EXIT'"
                    return ($rows.Count -ge 1)
                }
                Assert-True $sawExit "SC-V3-1 phase 2: EXIT must execute"

                $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                $ledger = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/ledger" -Headers $headers
                $logs = Get-V3MockLogs -Mock $mock
                Assert-True ([double]$st.equityUsd -gt 1000.0) "/api/status equityUsd updated > 1000"
                Assert-True ($ledger.rows.Count -ge 2) "/api/ledger shows complete BUY + EXIT cycle"
                Assert-True ($logs.supabase.v3State.Count -ge 2) "Supabase v3_state synced across cycle"
                Assert-True ($logs.supabase.trades.Count -ge 2) "Supabase trades synced for BUY and EXIT"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        It "SC-V3-2 (R2): Multi-RPC chaos drill (Primary 429 -> Fallback_1 503 -> Fallback_2 200 -> Primary recovers)" {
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

                $st0 = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st0.host.rpc.activeEndpoint "primary" "Chaos step 0: primary"

                Set-V3MockConfig -Mock $mock -Config @{ rpcPrimary = @{ mode = "http_429" } } | Out-Null
                $st1 = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st1.host.rpc.activeEndpoint "fallback_1" "Chaos step 1: fallback_1"

                Set-V3MockConfig -Mock $mock -Config @{ rpcFallback1 = @{ mode = "http_503" } } | Out-Null
                $st2 = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st2.host.rpc.activeEndpoint "fallback_2" "Chaos step 2: fallback_2"

                Set-V3MockConfig -Mock $mock -Config @{
                    rpcPrimary   = @{ mode = "ok" }
                    rpcFallback1 = @{ mode = "ok" }
                } | Out-Null
                $rec = Wait-V3Condition -TimeoutMs 15000 -PollMs 500 -Predicate {
                    $st3 = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                    return ($st3.host.rpc.activeEndpoint -eq "primary")
                }
                Assert-True $rec "Chaos step 3: primary must recover"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        It "SC-V3-3 (R3): Remote operator incident loop (/v3 -> /pnl -> 2x Hard SL 72h breaker alert -> /halt -> /resume)" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $hourMs = [int64]3600000
                $nowMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
                $h0 = ([int64][Math]::Floor($nowMs / $hourMs) - 34) * $hourMs

                $series1 = New-V3CandleSeries -Scenario "UptrendBuy" -Count 512 -EndTsMs $h0
                $b1 = $series1[$series1.Count - 1]
                Set-V3MockConfig -Mock $mock -Config @{
                    okx    = @{ mode = "ok"; tickerPrice = [double]$b1.close; candles = $series1 }
                    kraken = @{ mode = "ok"; tickerPrice = [double]$b1.close; candles = $series1 }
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

                # Buy #1
                Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    (Test-Path $backend.DbPath) -and ((Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT trade_id FROM trades WHERE side='BUY'").Count -ge 1)
                } | Out-Null

                # Hard SL #1
                $list = New-Object System.Collections.ArrayList
                foreach ($c in $series1) { [void]$list.Add($c) }
                $e1 = [double]$b1.close
                $sl1Close = [Math]::Round($e1 * 0.962, 4)
                [void]$list.Add(@{
                    ts_ms = $h0 + $hourMs; open = [Math]::Round($e1 * 0.992, 4); high = [Math]::Round($e1 * 0.995, 4);
                    low = [Math]::Round($e1 * 0.960, 4); close = $sl1Close; volume = 200
                })
                Set-V3MockConfig -Mock $mock -Config @{
                    okx    = @{ mode = "ok"; tickerPrice = $sl1Close; candles = $list.ToArray() }
                    kraken = @{ mode = "ok"; tickerPrice = $sl1Close; candles = $list.ToArray() }
                } | Out-Null
                $sl1Ok = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    (Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT trade_id FROM trades WHERE side='EXIT'").Count -ge 1
                }
                Assert-True $sl1Ok "Hard SL #1 must execute"

                # 26 recovery bars starting smoothly from $sl1Close + Buy #2 without spiking -DI
                $recC = $sl1Close
                for ($k = 1; $k -le 26; $k++) {
                    $rStep = if ($k -le 18) { 4.0 } else { 0.5 }
                    $recC = [Math]::Round($recC + $rStep, 4)
                    [void]$list.Add(@{
                        ts_ms  = $h0 + ($k + 1) * $hourMs
                        open   = [Math]::Round($recC - 0.5, 4)
                        high   = [Math]::Round($recC + 1.0, 4)
                        low    = [Math]::Round($recC + 0.1, 4)
                        close  = $recC
                        volume = 120
                    })
                }
                $lastC = $recC
                $e2 = [Math]::Round($lastC + 1.5, 4)
                [void]$list.Add(@{
                    ts_ms  = $h0 + 28 * $hourMs
                    open   = [Math]::Round($lastC - 2.0, 4)
                    high   = [Math]::Round($lastC + 3.0, 4)
                    low    = [Math]::Round($lastC - 6.0, 4)
                    close  = $e2
                    volume = 170
                })
                Set-V3MockConfig -Mock $mock -Config @{
                    okx    = @{ mode = "ok"; tickerPrice = $e2; candles = $list.ToArray() }
                    kraken = @{ mode = "ok"; tickerPrice = $e2; candles = $list.ToArray() }
                } | Out-Null
                $buy2Ok = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    (Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT trade_id FROM trades WHERE side='BUY'").Count -ge 2
                }
                Assert-True $buy2Ok "Buy #2 after 24h cooldown must execute"

                # Hard SL #2 -> 72h Circuit Breaker push alert
                [void]$list.Add(@{
                    ts_ms = $h0 + 29 * $hourMs; open = [Math]::Round($e2 * 0.992, 4); high = [Math]::Round($e2 * 0.995, 4);
                    low = [Math]::Round($e2 * 0.960, 4); close = [Math]::Round($e2 * 0.962, 4); volume = 220
                })
                Set-V3MockConfig -Mock $mock -Config @{
                    okx    = @{ mode = "ok"; tickerPrice = [Math]::Round($e2 * 0.962, 4); candles = $list.ToArray() }
                    kraken = @{ mode = "ok"; tickerPrice = [Math]::Round($e2 * 0.962, 4); candles = $list.ToArray() }
                } | Out-Null
                $breakerAlert = Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    $l = Get-V3MockLogs -Mock $mock
                    return (@($l.telegram.sentMessages | Where-Object { $_.text -match "72h|Circuit|BREAKER" }).Count -ge 1)
                }
                Assert-True $breakerAlert "2 consecutive Hard SLs must push 72h Circuit Breaker Telegram alert"

                # Operator commands: /v3 -> /pnl -> /halt -> /resume
                Invoke-V3TelegramEnqueue -Mock $mock -ChatId $chatId -Text "/v3" | Out-Null
                Invoke-V3TelegramEnqueue -Mock $mock -ChatId $chatId -Text "/pnl" | Out-Null
                Invoke-V3TelegramEnqueue -Mock $mock -ChatId $chatId -Text "/halt" | Out-Null
                $halted = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                    return ($st.halted -eq $true)
                }
                Assert-True $halted "Operator /halt must engage halt"

                Invoke-V3TelegramEnqueue -Mock $mock -ChatId $chatId -Text "/resume" | Out-Null
                $resumed = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                    return ($st.halted -eq $false)
                }
                Assert-True $resumed "Operator /resume must clear halt"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        Invoke-SkipOrTest "SC-V3-4 (R4): Analyst Playwright session on release dist/ verifies EMA168/480, Backtest & responsive layout" ([bool]$SkipPlaywright) "SkipPlaywright" {
            $backend = $null
            try {
                $relDist = Join-Path $repoRoot "release/ATH-Bot/dashboard/dist"
                $backend = Start-V3Backend -EnvOverrides @{ "ATH_DIST_DIR" = $relDist }
                $probePath = Join-Path $PSScriptRoot "v3_playwright_probe.mjs"
                $out = & node.exe $probePath --mode dashboard --url $backend.BaseUrl --token $backend.Token --mock-backtest 2>&1
                Assert-Equal $LASTEXITCODE 0 "Analyst Playwright session failed: $out"
                $res = ($out -join "`n") | ConvertFrom-Json
                Assert-Equal $res.ok $true "Analyst session ok must be true"
                Assert-True $res.overviewCanvasOk "Overview candlestick + EMA chart must render"
                Assert-True $res.backtestCanvasOk "Backtest equity curve chart must render"
                Assert-True ($res.tradeRows -ge 1) "Backtest trade log rows must render"
                Assert-Equal $res.desktopOverflow $false "No desktop overflow"
                Assert-Equal $res.mobileOverflow $false "No mobile overflow"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
            }
        }
    }

    Invoke-SkipOrTest "SC-V3-5 (R5/R6): Operator pre-flight check (Launcher Playwright, CI workflow & release packaging)" ([bool]$SkipPlaywright) "SkipPlaywright" {
        $uiPath = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/ui.html"
        $probePath = Join-Path $PSScriptRoot "v3_playwright_probe.mjs"
        $out = & node.exe $probePath --mode launcher --file $uiPath 2>&1
        Assert-Equal $LASTEXITCODE 0 "Launcher Playwright probe failed: $out"
        $res = ($out -join "`n") | ConvertFrom-Json
        Assert-Equal $res.ok $true "Launcher Playwright probe ok must be true"
        Assert-Equal $res.privkeyType "password" "PRIVATE_KEY must stay type=password"
        Assert-False $res.privkeyHasToggle "PRIVATE_KEY must have no reveal toggle"
        Assert-True $res.hasTestConnBtn "1-click 'Kiểm tra RPC & Telegram' button must render"
        Assert-True ($res.capturedCmds -contains "test_connectivity") "Clicking connectivity test must emit test_connectivity IPC"

        $ciPath = Join-Path $repoRoot ".github/workflows/ci.yml"
        Assert-True (Test-Path $ciPath) ".github/workflows/ci.yml must exist"

        $relDir = Join-Path $repoRoot "release/ATH-Bot"
        $zipPath = Join-Path $repoRoot "release/ATH-Bot-v1.0.0-windows-x64.zip"
        if (-not $SkipBinaryCheck) {
            $peL = Get-PESubsystem (Join-Path $relDir "ATH-Bot.exe")
            $peB = Get-PESubsystem (Join-Path $relDir "ath_bot.exe")
            Assert-Equal $peL.Subsystem 2 "Release ATH-Bot.exe must be GUI Subsystem 2"
            Assert-Equal $peB.Subsystem 3 "Release ath_bot.exe must be Console Subsystem 3"
        }
        Assert-True (Test-ZeroBatOrCmd $relDir) "Zero .bat/.cmd in release/ATH-Bot/"
        Assert-True (Test-ZipZeroBatOrCmd $zipPath) "Zero .bat/.cmd in release ZIP"
    }
}

Write-Host "`nV3 Tier 4 Complete: Total: $global:TotalTests, Passed: $global:PassedTests, Failed: $global:FailedTests, Skipped: $global:SkippedTests" -ForegroundColor Cyan
if ($global:FailedTests -gt 0) {
    exit 1
}
exit 0
