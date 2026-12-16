# V3 Tier 2: Boundary & Corner Cases E2E Test Suite (25 Tests: T2-R1-1..5 to T2-R5-1..5)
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
Write-Host " V3 TIER 2: BOUNDARY & CORNER CASES (25 TESTS)" -ForegroundColor Magenta
Write-Host "==========================================================" -ForegroundColor Magenta

# --------------------------------------------------------------------------------------------------
# R1 Boundaries (T2-R1-1..5)
# --------------------------------------------------------------------------------------------------
Describe "R1 Boundaries: Idempotency, Degraded Storage, Halt & Vol Shock" {
    if ($SkipBinaryCheck) {
        Invoke-SkipOrTest "T2-R1-1: hour_index idempotency prevents duplicate BUY on repeat ticks" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R1-2: Unreachable Supabase 503 degrades gracefully while SQLite persists" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R1-3: Fresh/missing SQLite DB does not cause 500 on /api/v3/signal or /api/status" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R1-4: Kill switch HALT blocks worker entry evaluation" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R1-5: >4% 1H vol shock locks worker 24h without trading" $true "SkipBinaryCheck" {}
    } else {
        It "T2-R1-1: hour_index idempotency prevents duplicate BUY on repeat ticks" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $series = New-V3CandleSeries -Scenario "UptrendBuy" -Count 512
                $lastBar = $series[$series.Count - 1]
                Set-V3MockConfig -Mock $mock -Config @{
                    okx      = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $series }
                    kraken   = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $series }
                } | Out-Null

                $backend = Start-V3Backend -EnvOverrides @{
                    "OKX_API_BASE"         = $mock.OkxUrl
                    "KRAKEN_API_BASE"      = $mock.KrakenUrl
                    "V3_WORKER_INTERVAL_S" = "1"
                }

                $bought = Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    if (-not (Test-Path $backend.DbPath)) { return $false }
                    $rows = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT trade_id FROM trades WHERE side='BUY'"
                    return ($rows.Count -ge 1)
                }
                Assert-True $bought "Worker must record initial SQLite BUY"

                # Wait 2.5s across multiple 1s ticks with identical closed candle hour_index
                Start-Sleep -Milliseconds 2500
                $buysAfter = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT trade_id FROM trades WHERE side='BUY'"
                Assert-Equal $buysAfter.Count 1 "Repeat ticks on same hour_index must produce strictly 1 BUY row (idempotent)"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        It "T2-R1-2: Supabase HTTP 503 keeps /api/status 200 OK and local persistence healthy" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $series = New-V3CandleSeries -Scenario "UptrendBuy" -Count 512
                $lastBar = $series[$series.Count - 1]
                Set-V3MockConfig -Mock $mock -Config @{
                    okx      = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $series }
                    kraken   = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $series }
                    supabase = @{ mode = "http_503" }
                } | Out-Null
                $backend = Start-V3Backend -EnvOverrides @{
                    "OKX_API_BASE"              = $mock.OkxUrl
                    "KRAKEN_API_BASE"           = $mock.KrakenUrl
                    "V3_WORKER_INTERVAL_S"      = "1"
                    "SUPABASE_URL"              = $mock.SupabaseUrl
                    "SUPABASE_SERVICE_ROLE_KEY" = "sb_e2e_secret"
                }
                $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
                $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st.mode "PAPER" "/api/status must stay 200 OK despite Supabase 503"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        It "T2-R1-3: Missing/unmigrated DB safe read on /api/v3/signal & /api/status returns 200 without 500" {
            $backend = $null
            try {
                $backend = Start-V3Backend -EnvOverrides @{
                    "V3_WORKER_INTERVAL_S" = "3600"
                    "DATA_DIR"             = "./missing_data_dir_e2e"
                }
                $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
                $sigResp = Invoke-V3HttpGetWithStatus -Uri "$($backend.BaseUrl)/api/v3/signal" -Headers $headers
                Assert-Equal $sigResp.StatusCode 200 "/api/v3/signal must return 200 even when DB file is missing"
                $stResp = Invoke-V3HttpGetWithStatus -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $stResp.StatusCode 200 "/api/status must return 200 even when DB file is missing"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
            }
        }

        It "T2-R1-4: Kill switch HALT blocks worker from opening trades on UptrendBuy bars" {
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

                $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) "ath_v3_halt_$([System.Guid]::NewGuid().ToString('N').Substring(0,8))"
                New-Item -ItemType Directory -Force -Path (Join-Path $tempDir "data") | Out-Null
                Set-ATHUtf8Content -Path (Join-Path $tempDir "data/HALT") -Content "halted_before_start"

                $backend = Start-V3Backend -CustomTempDir $tempDir -EnvOverrides @{
                    "OKX_API_BASE"         = $mock.OkxUrl
                    "KRAKEN_API_BASE"      = $mock.KrakenUrl
                    "V3_WORKER_INTERVAL_S" = "1"
                }
                Start-Sleep -Milliseconds 2500
                if (Test-Path $backend.DbPath) {
                    $buys = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT trade_id FROM trades"
                    Assert-Equal $buys.Count 0 "Worker must NOT open trades while HALT file is present"
                }
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($tempDir -and (Test-Path $tempDir)) { Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        It "T2-R1-5: >4% 1H vol shock locks worker 24h with zero trades" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $series = New-V3CandleSeries -Scenario "VolShock"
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
                $locked = Wait-V3Condition -TimeoutMs 12000 -Predicate {
                    if (-not (Test-Path $backend.DbPath)) { return $false }
                    $vs = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT state_json FROM v3_state WHERE id=1"
                    if ($vs.Count -eq 0) { return $false }
                    $obj = $vs[0].state_json | ConvertFrom-Json
                    return ([int64]$obj.locked_until_h -gt [int64]$obj.last_bar_h)
                }
                Assert-True $locked "Vol shock (>4% 1H range) must set locked_until_h > last_bar_h"
                $trades = Invoke-V3SqliteQuery -DbPath $backend.DbPath -Sql "SELECT trade_id FROM trades"
                Assert-Equal $trades.Count 0 "Vol shock must execute 0 trades"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }
    }
}

# --------------------------------------------------------------------------------------------------
# R2 Boundaries (T2-R2-1..5)
# --------------------------------------------------------------------------------------------------
Describe "R2 Boundaries: Offline Mode, Non-Revert Failover, All-Down, Redaction & Dedup" {
    if ($SkipBinaryCheck) {
        Invoke-SkipOrTest "T2-R2-1: Empty RPC env preserves offline mode" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R2-2: EVM execution reverted does NOT trigger failover" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R2-3: All 3 RPC endpoints 503 returns degraded status without panic" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R2-4: RPC API key / query params redacted from APIs & logs" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R2-5: Duplicate RPC URLs deduplicated cleanly" $true "SkipBinaryCheck" {}
    } else {
        It "T2-R2-1: Empty ARB_RPC_PRIMARY and RPC_URL_PRIMARY preserves offline mode" {
            $backend = $null
            try {
                $backend = Start-V3Backend
                $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
                $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st.host.rpc.activeEndpoint "offline" "Empty RPC env must keep activeEndpoint='offline'"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
            }
        }

        It "T2-R2-2: EVM execution reverted on eth_call does NOT fail over to fallback_1" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                Set-V3MockConfig -Mock $mock -Config @{
                    rpcPrimary = @{ mode = "revert" }
                } | Out-Null
                $backend = Start-V3Backend -EnvOverrides @{
                    "ARB_RPC_PRIMARY"    = $mock.RpcPrimaryUrl
                    "ARB_RPC_FALLBACK_1" = $mock.RpcFallback1Url
                }
                $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
                # Trigger both /api/status and /api/market (which runs eth_call)
                $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/market" -Headers $headers | Out-Null

                Assert-Equal $st.host.rpc.activeEndpoint "primary" "EVM revert must keep activeEndpoint='primary'"
                $l = Get-V3MockLogs -Mock $mock
                $fbEthCallCount = @($l.rpc.fallback1 | Where-Object { $_.methods -contains "eth_call" }).Count
                Assert-Equal $fbEthCallCount 0 "EVM execution reverted must NOT fail over eth_call to fallback_1"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        It "T2-R2-3: All 3 RPC endpoints 503 returns 200 degraded status without panic" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                Set-V3MockConfig -Mock $mock -Config @{
                    rpcPrimary   = @{ mode = "http_503" }
                    rpcFallback1 = @{ mode = "http_503" }
                    rpcFallback2 = @{ mode = "http_503" }
                } | Out-Null
                $backend = Start-V3Backend -EnvOverrides @{
                    "ARB_RPC_PRIMARY"    = $mock.RpcPrimaryUrl
                    "ARB_RPC_FALLBACK_1" = $mock.RpcFallback1Url
                    "ARB_RPC_FALLBACK_2" = $mock.RpcFallback2Url
                }
                $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
                $resp = Invoke-V3HttpGetWithStatus -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $resp.StatusCode 200 "All RPC 503 must still return HTTP 200 degraded payload"
                $st = $resp.Body | ConvertFrom-Json
                Assert-Equal $st.host.rpc.primaryUp $false "primaryUp must be false when all 503"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        It "T2-R2-4: RPC path & query secrets redacted from /api/status, /api/v3/signal, and logs" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $secretUrl = "$($mock.RpcPrimaryUrl)/v2/SECRET_API_KEY_999?apikey=DO_NOT_LEAK"
                $backend = Start-V3Backend -EnvOverrides @{
                    "ARB_RPC_PRIMARY"    = $secretUrl
                    "ARB_RPC_FALLBACK_1" = "$($mock.RpcFallback1Url)/v2/FB_SECRET_777?token=HIDE_ME"
                }
                $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
                $stRaw = (Invoke-V3HttpGetWithStatus -Uri "$($backend.BaseUrl)/api/status" -Headers $headers).Body
                $sigRaw = (Invoke-V3HttpGetWithStatus -Uri "$($backend.BaseUrl)/api/v3/signal" -Headers $headers).Body

                # Induce primary 429 so FailoverChainReader also logs sanitized error output
                Set-V3MockConfig -Mock $mock -Config @{ rpcPrimary = @{ mode = "http_429" } } | Out-Null
                $stFailRaw = (Invoke-V3HttpGetWithStatus -Uri "$($backend.BaseUrl)/api/status" -Headers $headers).Body

                $secrets = @("SECRET_API_KEY_999", "DO_NOT_LEAK", "FB_SECRET_777", "HIDE_ME")
                foreach ($sec in $secrets) {
                    Assert-False ($stRaw.Contains($sec) -or $stFailRaw.Contains($sec)) "/api/status must redact RPC secret '$sec'"
                    Assert-False ($sigRaw.Contains($sec)) "/api/v3/signal must redact RPC secret '$sec'"
                }

                # Stop backend process cleanly so stdout/stderr pipes flush, then scan stdout/stderr and WorkDir/logs
                if (-not $backend.Process.HasExited) {
                    Stop-Process -Id $backend.Process.Id -Force -ErrorAction SilentlyContinue
                    $backend.Process.WaitForExit(3000) | Out-Null
                }
                $stdoutLog = $backend.Process.StandardOutput.ReadToEnd()
                $stderrLog = $backend.Process.StandardError.ReadToEnd()
                $logBlob = "$stdoutLog`n$stderrLog"
                $logsDir = Join-Path $backend.WorkDir "logs"
                if (Test-Path $logsDir) {
                    foreach ($lf in @(Get-ChildItem -Path $logsDir -File -Recurse -ErrorAction SilentlyContinue)) {
                        $logBlob += "`n" + ([System.IO.File]::ReadAllText($lf.FullName))
                    }
                }
                foreach ($sec in $secrets) {
                    Assert-False ($logBlob.Contains($sec)) "Backend logs must redact RPC secret '$sec'"
                }
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        It "T2-R2-5: Duplicate RPC URLs across PRIMARY and FALLBACK_1 deduplicated cleanly" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $backend = Start-V3Backend -EnvOverrides @{
                    "ARB_RPC_PRIMARY"    = $mock.RpcPrimaryUrl
                    "ARB_RPC_FALLBACK_1" = $mock.RpcPrimaryUrl
                    "ARB_RPC_FALLBACK_2" = $mock.RpcFallback2Url
                }
                $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
                $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st.host.rpc.endpoints.Count 2 "Duplicate primary/fallback_1 URL must deduplicate to 2 endpoints"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }
    }
}

# --------------------------------------------------------------------------------------------------
# R3 Boundaries (T2-R3-1..5)
# --------------------------------------------------------------------------------------------------
Describe "R3 Boundaries: Chat ID Lock, KILL_SWITCH Env Lock, Unknown Cmd, Markdown Safety & Disabled Token" {
    if ($SkipBinaryCheck) {
        Invoke-SkipOrTest "T2-R3-1: Unauthorized chat_id strictly ignored" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R3-2: /resume warns and stays halted when KILL_SWITCH=true" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R3-3: Unknown Telegram command returns graceful help reply" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R3-4: Special Markdown chars do not trigger Telegram 400 parse error" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R3-5: Empty TELEGRAM_BOT_TOKEN disables poller cleanly" $true "SkipBinaryCheck" {}
    } else {
        $mockTg = $null
        $backendTg = $null
        try {
            $mockTg = Start-V3MockServer
            Set-V3MockConfig -Mock $mockTg -Config @{
                telegram = @{ mode = "ok"; strictMarkdown = $true }
            } | Out-Null

            $backendTg = Start-V3Backend -EnvOverrides @{
                "TELEGRAM_API_BASE"  = $mockTg.TelegramUrl
                "TELEGRAM_BOT_TOKEN" = "999:e2e-mock-token"
                "TELEGRAM_CHAT_ID"   = "777001"
            }
            $headersTg = @{ "Authorization" = "Bearer $($backendTg.Token)" }

            It "T2-R3-1: Unauthorized chat_id /halt is strictly ignored (0 replies, 0 HALT writes)" {
                Invoke-V3TelegramEnqueue -Mock $mockTg -ChatId "999888" -Text "/halt" | Out-Null
                $polled = Wait-V3Condition -TimeoutMs 6000 -Predicate {
                    return ((Get-V3MockLogs -Mock $mockTg).telegram.getUpdatesCount -ge 2)
                }
                Assert-True $polled "Telegram poller must run getUpdates"
                Start-Sleep -Milliseconds 400
                Assert-False (Test-Path $backendTg.HaltPath) "Unauthorized chat_id /halt must NOT create HALT file"
                $sent = (Get-V3MockLogs -Mock $mockTg).telegram.sentMessages
                Assert-Equal $sent.Count 0 "Unauthorized chat_id must receive 0 replies"
            }

            It "T2-R3-3: Unknown/malformed Telegram command returns graceful help reply without panic" {
                $before = (Get-V3MockLogs -Mock $mockTg).telegram.sentMessages.Count
                Invoke-V3TelegramEnqueue -Mock $mockTg -ChatId "777001" -Text "/unknown_cmd_test_foo" | Out-Null
                $replied = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    return ((Get-V3MockLogs -Mock $mockTg).telegram.sentMessages.Count -gt $before)
                }
                Assert-True $replied "Unknown command must produce a graceful help reply"
                $st = Invoke-ATHRestMethod -Uri "$($backendTg.BaseUrl)/api/status" -Headers $headersTg
                Assert-Equal $st.halted $false "Unknown command must not alter halt state"
            }

            It "T2-R3-4: Special Markdown chars (_, *, ``, [) do not trigger Telegram 400 parse failure" {
                $before = (Get-V3MockLogs -Mock $mockTg).telegram.sentMessages.Count
                Invoke-V3TelegramEnqueue -Mock $mockTg -ChatId "777001" -Text "/unknown_a_b*c[d" | Out-Null
                $repliedSpecial = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    return ((Get-V3MockLogs -Mock $mockTg).telegram.sentMessages.Count -gt $before)
                }
                Assert-True $repliedSpecial "Command with special Markdown chars (_, *, [) must succeed under strictMarkdown=true without HTTP 400"

                $beforeV3 = (Get-V3MockLogs -Mock $mockTg).telegram.sentMessages.Count
                Invoke-V3TelegramEnqueue -Mock $mockTg -ChatId "777001" -Text "/v3" | Out-Null
                $repliedV3 = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    return ((Get-V3MockLogs -Mock $mockTg).telegram.sentMessages.Count -gt $beforeV3)
                }
                Assert-True $repliedV3 "/v3 reply must succeed under strictMarkdown=true without HTTP 400"
            }
        } finally {
            if ($backendTg) { Stop-V3Backend $backendTg }
            if ($mockTg) { Stop-V3MockServer $mockTg }
        }

        It "T2-R3-2: /resume keeps halted=true when KILL_SWITCH=true in .env" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $backend = Start-V3Backend -EnvOverrides @{
                    "KILL_SWITCH"        = "true"
                    "TELEGRAM_API_BASE"  = $mock.TelegramUrl
                    "TELEGRAM_BOT_TOKEN" = "999:e2e-mock-token"
                    "TELEGRAM_CHAT_ID"   = "777001"
                }
                $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
                Invoke-V3TelegramEnqueue -Mock $mock -ChatId "777001" -Text "/resume" | Out-Null
                $gotWarn = Wait-V3Condition -TimeoutMs 10000 -Predicate {
                    $l = Get-V3MockLogs -Mock $mock
                    return ($l.telegram.sentMessages.Count -ge 1)
                }
                Assert-True $gotWarn "/resume with KILL_SWITCH=true must reply to operator"
                $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers
                Assert-Equal $st.halted $true "KILL_SWITCH=true in .env must keep halted=true after /resume"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }

        It "T2-R3-5: Empty TELEGRAM_BOT_TOKEN disables Telegram poller cleanly" {
            $mock = $null
            $backend = $null
            try {
                $mock = Start-V3MockServer
                $backend = Start-V3Backend -EnvOverrides @{
                    "TELEGRAM_API_BASE"  = $mock.TelegramUrl
                    "TELEGRAM_BOT_TOKEN" = ""
                    "TELEGRAM_CHAT_ID"   = "777001"
                }
                Start-Sleep -Milliseconds 1200
                $l = Get-V3MockLogs -Mock $mock
                Assert-Equal $l.telegram.getMeCount 0 "Empty token must not call getMe"
                Assert-Equal $l.telegram.getUpdatesCount 0 "Empty token must not poll getUpdates"
            } finally {
                if ($backend) { Stop-V3Backend $backend }
                if ($mock) { Stop-V3MockServer $mock }
            }
        }
    }
}

# --------------------------------------------------------------------------------------------------
# R4 Boundaries (T2-R4-1..5)
# --------------------------------------------------------------------------------------------------
Describe "R4 Boundaries: Backtest Auth, <505 Warmup, Bars Clamping, Zero CDNs & Responsive Layout" {
    if ($SkipBinaryCheck) {
        Invoke-SkipOrTest "T2-R4-1: GET /api/v3/backtest rejects missing token & ?token= with 401" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R4-2: <505 candles returns warmupReady=false, trades=0 & explicit note" $true "SkipBinaryCheck" {}
        Invoke-SkipOrTest "T2-R4-3: ?bars=10, 9999, invalid clamp safely without 500" $true "SkipBinaryCheck" {}
    } else {
        $mock = $null
        $backend = $null
        try {
            $mock = Start-V3MockServer
            $shortSeries = New-V3CandleSeries -Scenario "UnderWarmup" -Count 120
            $lastBar = $shortSeries[$shortSeries.Count - 1]
            Set-V3MockConfig -Mock $mock -Config @{
                okx    = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $shortSeries }
                kraken = @{ mode = "ok"; tickerPrice = [double]$lastBar.close; candles = $shortSeries }
            } | Out-Null

            $backend = Start-V3Backend -EnvOverrides @{
                "OKX_API_BASE"    = $mock.OkxUrl
                "KRAKEN_API_BASE" = $mock.KrakenUrl
                "ATH_DIST_DIR"    = (Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist")
            }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

            It "T2-R4-1: GET /api/v3/backtest enforces Bearer auth (401 without header or with ?token=)" {
                $r1 = Invoke-V3HttpGetWithStatus -Uri "$($backend.BaseUrl)/api/v3/backtest"
                Assert-Equal $r1.StatusCode 401 "Missing Authorization header must return 401"
                $r2 = Invoke-V3HttpGetWithStatus -Uri "$($backend.BaseUrl)/api/v3/backtest?token=$($backend.Token)"
                Assert-Equal $r2.StatusCode 401 "Query ?token= must return 401"
            }

            It "T2-R4-2: <505 candles returns warmupReady=false, trades=[], Buy&Hold baseline & explicit note" {
                $bt = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/v3/backtest" -Headers $headers
                Assert-Equal $bt.warmupReady $false "120 bars must report warmupReady=false"
                Assert-Equal $bt.trades.Count 0 "<505 bars must execute 0 trades"
                Assert-Equal ([double]$bt.summary.finalEquityUsd) ([double]$bt.summary.initialEquityUsd) "V3 equity unchanged before warmup"
                Assert-True ([double]$bt.summary.buyHoldFinalUsd -gt [double]$bt.summary.initialEquityUsd) "Buy & Hold baseline still computed"
                Assert-True ($bt.notes.Count -ge 1) "Explicit warmup note must be present"
            }

            It "T2-R4-3: ?bars=10, ?bars=9999, and ?bars=invalid return 200 safely clamped" {
                foreach ($q in @("bars=10", "bars=9999", "bars=invalid")) {
                    $r = Invoke-V3HttpGetWithStatus -Uri "$($backend.BaseUrl)/api/v3/backtest?$q" -Headers $headers
                    Assert-Equal $r.StatusCode 200 "Query ?$q must not fail 4xx/5xx"
                    $obj = $r.Body | ConvertFrom-Json
                    Assert-True ([int]$obj.candlesLoaded -le 1500) "candlesLoaded must be clamped <= 1500"
                }
            }
        } finally {
            if ($backend) { Stop-V3Backend $backend }
            if ($mock) { Stop-V3MockServer $mock }
        }
    }

    It "T2-R4-4: Zero external CDNs in built dashboard dist/, launcher ui.html, and local /vendor/ lwc exists" {
        $distDir = Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist"
        $lwcVendor = Join-Path $repoRoot "bot_ban_moi/07_dashboard/public/vendor/lightweight-charts.standalone.production.js"
        Assert-True (Test-Path $lwcVendor) "Local lightweight-charts bundle must exist in public/vendor/"

        $filesToScan = @((Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/ui.html"))
        if (Test-Path $distDir) {
            $filesToScan += (Get-ChildItem -Path $distDir -Recurse -Include *.html,*.js,*.css -File | ForEach-Object { $_.FullName })
        }
        $badPattern = "fonts\.googleapis\.com|fonts\.gstatic\.com|unpkg\.com|cdn\.jsdelivr\.net|cdnjs\.cloudflare\.com"
        foreach ($f in $filesToScan) {
            $txt = [System.IO.File]::ReadAllText($f)
            Assert-False ($txt -match $badPattern) "External CDN URL found in $f"
        }
    }

    Invoke-SkipOrTest "T2-R4-5: Playwright desktop (1280px) & mobile (390px) zero overflow, 0 console errors & 0 external requests" ([bool]$SkipBinaryCheck -or [bool]$SkipPlaywright) "Skip flag" {
        $backend = $null
        try {
            $backend = Start-V3Backend -EnvOverrides @{
                "ATH_DIST_DIR" = (Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist")
            }
            $probePath = Join-Path $PSScriptRoot "v3_playwright_probe.mjs"
            $out = & node.exe $probePath --mode dashboard --url $backend.BaseUrl --token $backend.Token --mock-backtest 2>&1
            Assert-Equal $LASTEXITCODE 0 "Playwright probe failed: $out"
            $res = ($out -join "`n") | ConvertFrom-Json
            Assert-Equal $res.desktopOverflow $false "Desktop 1280px horizontal overflow detected"
            Assert-Equal $res.mobileOverflow $false "Mobile 390px horizontal overflow detected"
            Assert-Equal $res.externalRequests.Count 0 "External network requests detected: $($res.externalRequests -join ',')"
            Assert-Equal $res.consoleErrors.Count 0 "Console errors detected"
            Assert-Equal $res.pageErrors.Count 0 "Page errors detected"
        } finally {
            if ($backend) { Stop-V3Backend $backend }
        }
    }
}

# --------------------------------------------------------------------------------------------------
# R5 & R6 Boundaries (T2-R5-1..5)
# --------------------------------------------------------------------------------------------------
Describe "R5 & R6 Boundaries: Secret Masking, Zero .bat/.cmd, ZIP Hygiene & Fail-Closed Launcher" {
    $uiPath = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/ui.html"
    $settingsPath = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/launcher/src/settings.rs"
    $relDir = Join-Path $repoRoot "release/ATH-Bot"
    $zipPath = Join-Path $repoRoot "release/ATH-Bot-v1.0.0-windows-x64.zip"

    It "T2-R5-1: PRIVATE_KEY permanently masked as password with zero reveal toggle" {
        $html = [System.IO.File]::ReadAllText($uiPath)
        Assert-Match $html 'id="in-privkey"[^>]*type="password"' "#in-privkey must be type='password'"
        Assert-False ($html.Contains("btn-toggle-privkey")) "No reveal toggle permitted for PRIVATE_KEY"
        Assert-False ($html -match 'in-privkey[^;]*\.type\s*=') "No JS code may mutate #in-privkey.type"
        $rs = [System.IO.File]::ReadAllText($settingsPath)
        Assert-True ($rs.Contains("pub has_private_key: bool")) "SettingsDto must expose has_private_key boolean without raw key"
    }

    It "T2-R5-2: SUPABASE_SERVICE_ROLE_KEY and TELEGRAM_BOT_TOKEN masked via bullet sentinel" {
        $html = [System.IO.File]::ReadAllText($uiPath)
        Assert-Match $html 'id="in-tg-token"[^>]*type="password"' "#in-tg-token must be type='password'"
        Assert-Match $html 'supabase[^>]*type="password"|type="password"[^>]*supabase' "Supabase service role key input must be type='password'"
        $rs = [System.IO.File]::ReadAllText($settingsPath)
        Assert-True ($rs.Contains('pub const MASKED_KEY: &str = "••••••••"')) "settings.rs must enforce MASKED_KEY sentinel"
    }

    It "T2-R5-3: Strictly zero .bat or .cmd files in repo source, release/ATH-Bot/, and ZIP" {
        $repoScripts = @(Get-ChildItem -Path $repoRoot -Recurse -Include *.bat,*.cmd -File -ErrorAction SilentlyContinue | Where-Object {
            $_.FullName -notmatch "\\node_modules\\" -and $_.FullName -notmatch "\\\.git\\" -and $_.FullName -notmatch "\\target\\"
        })
        Assert-Equal $repoScripts.Count 0 "Zero .bat/.cmd permitted in repo"
        if (Test-Path $relDir) {
            Assert-True (Test-ZeroBatOrCmd $relDir) "Zero .bat/.cmd permitted in release/ATH-Bot/"
        }
        if (Test-Path $zipPath) {
            Assert-True (Test-ZipZeroBatOrCmd $zipPath) "Zero .bat/.cmd permitted in release ZIP"
        }
    }

    It "T2-R5-4: Release ZIP cleanliness (zero .env.bak.*, zero WebView2 cache, size < 15 MB)" {
        Assert-True (Test-Path $zipPath) "Release ZIP must exist at $zipPath"
        $zipBytes = (Get-Item $zipPath).Length
        Assert-True ($zipBytes -lt 15728640) "Release ZIP size ($zipBytes B) must stay < 15 MB for N6000/120GB SSD"

        Add-Type -AssemblyName System.IO.Compression.FileSystem
        $zip = [System.IO.Compression.ZipFile]::OpenRead((Resolve-Path $zipPath).Path)
        try {
            $bakEntries = @($zip.Entries | Where-Object { $_.FullName -like "*.env.bak.*" })
            $wvEntries = @($zip.Entries | Where-Object { $_.FullName -like "*WebView2*" })
            Assert-Equal $bakEntries.Count 0 "Zero .env.bak.* files allowed in ZIP"
            Assert-Equal $wvEntries.Count 0 "Zero .WebView2 cache folders allowed in ZIP"
        } finally {
            $zip.Dispose()
        }
    }

    It "T2-R5-5: Default PAPER safety in .env.example & fail-closed address derivation contract" {
        $envEx = Join-Path $relDir ".env.example"
        Assert-True (Test-Path $envEx) "release/ATH-Bot/.env.example must exist"
        $txt = [System.IO.File]::ReadAllText($envEx)
        Assert-Match $txt "(?m)^MODE=PAPER\r?$" "Default MODE=PAPER required in .env.example"
        Assert-Match $txt "(?m)^EXECUTION_MODE=PAPER\r?$" "Default EXECUTION_MODE=PAPER required in .env.example"
        $rs = [System.IO.File]::ReadAllText($settingsPath)
        Assert-True ($rs.Contains("is_same_address") -and $rs.Contains("KHOÁ KHÔNG KHỚP VÍ")) "Fail-closed private key address check must exist in settings.rs"
    }
}

Write-Host "`nV3 Tier 2 Complete: Total: $global:TotalTests, Passed: $global:PassedTests, Failed: $global:FailedTests, Skipped: $global:SkippedTests" -ForegroundColor Cyan
if ($global:FailedTests -gt 0) {
    exit 1
}
exit 0
