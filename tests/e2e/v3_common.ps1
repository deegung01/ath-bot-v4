# V3 5-Pillar E2E Shared Utilities
# Dot-sources tests/e2e/common.ps1 without modifying it. PowerShell 5.1 compatible.

$ErrorActionPreference = "Stop"
. "$PSScriptRoot/common.ps1"

function Get-V3RepoRoot {
    return (Resolve-Path "$PSScriptRoot/../..").Path
}

function Start-V3MockServer {
    $repoRoot = Get-V3RepoRoot
    $scriptPath = Join-Path $PSScriptRoot "v3_mock_server.js"
    if (-not (Test-Path $scriptPath)) {
        throw "v3_mock_server.js not found at $scriptPath"
    }

    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = "node.exe"
    $psi.Arguments = "`"$scriptPath`""
    $psi.WorkingDirectory = $repoRoot
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true

    $proc = [System.Diagnostics.Process]::Start($psi)
    $lineTask = $proc.StandardOutput.ReadLineAsync()
    if (-not $lineTask.Wait(8000)) {
        try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch {}
        throw "Timed out waiting for v3_mock_server.js startup JSON line"
    }
    $firstLine = $lineTask.Result
    if ([string]::IsNullOrWhiteSpace($firstLine)) {
        $err = $proc.StandardError.ReadToEnd()
        try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch {}
        throw "v3_mock_server.js exited without startup JSON. stderr: $err"
    }

    $startup = $firstLine | ConvertFrom-Json
    if (-not $startup.ok) {
        try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch {}
        throw "v3_mock_server.js startup failed: $firstLine"
    }

    $p = $startup.ports
    $controlUrl = "http://127.0.0.1:$($p.control)"
    $health = Invoke-ATHRestMethod -Uri "$controlUrl/health" -TimeoutSec 5
    if (-not $health.ok) {
        try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch {}
        throw "v3_mock_server.js /health check failed"
    }

    return [PSCustomObject]@{
        Process         = $proc
        Ports           = $p
        ControlUrl      = $controlUrl
        RpcPrimaryUrl   = "http://127.0.0.1:$($p.rpcPrimary)"
        RpcFallback1Url = "http://127.0.0.1:$($p.rpcFallback1)"
        RpcFallback2Url = "http://127.0.0.1:$($p.rpcFallback2)"
        TelegramUrl     = "http://127.0.0.1:$($p.telegram)"
        SupabaseUrl     = "http://127.0.0.1:$($p.supabase)"
        OkxUrl          = "http://127.0.0.1:$($p.okx)"
        KrakenUrl       = "http://127.0.0.1:$($p.kraken)"
    }
}

function Stop-V3MockServer {
    param($Mock)
    if ($Mock -and $Mock.Process) {
        if (-not $Mock.Process.HasExited) {
            try {
                Stop-Process -Id $Mock.Process.Id -Force -ErrorAction SilentlyContinue
                $Mock.Process.WaitForExit(3000) | Out-Null
            } catch {}
        }
    }
}

function Set-V3MockConfig {
    param(
        [Parameter(Mandatory=$true)]$Mock,
        [Parameter(Mandatory=$true)][hashtable]$Config
    )
    $body = $Config | ConvertTo-Json -Depth 12 -Compress
    return Invoke-ATHRestMethod -Uri "$($Mock.ControlUrl)/config" -Method "Post" -Body $body -TimeoutSec 10
}

function Invoke-V3TelegramEnqueue {
    param(
        [Parameter(Mandatory=$true)]$Mock,
        [Parameter(Mandatory=$true)][string]$ChatId,
        [Parameter(Mandatory=$true)][string]$Text
    )
    $body = (@{ chatId = $ChatId; text = $Text } | ConvertTo-Json -Compress)
    return Invoke-ATHRestMethod -Uri "$($Mock.ControlUrl)/telegram/enqueue" -Method "Post" -Body $body -TimeoutSec 10
}

function Get-V3MockLogs {
    param([Parameter(Mandatory=$true)]$Mock)
    return Invoke-ATHRestMethod -Uri "$($Mock.ControlUrl)/logs" -Method "Get" -TimeoutSec 10
}

function Reset-V3MockServer {
    param([Parameter(Mandatory=$true)]$Mock)
    return Invoke-ATHRestMethod -Uri "$($Mock.ControlUrl)/reset" -Method "Post" -Body "{}" -TimeoutSec 10
}

function Wait-V3Condition {
    param(
        [Parameter(Mandatory=$true)][ScriptBlock]$Predicate,
        [int]$TimeoutMs = 12000,
        [int]$PollMs = 250
    )
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
        try {
            if (& $Predicate) {
                return $true
            }
        } catch {}
        Start-Sleep -Milliseconds $PollMs
    }
    try {
        return [bool](& $Predicate)
    } catch {
        return $false
    }
}

function Start-V3Backend {
    param(
        [hashtable]$EnvOverrides = @{},
        [string]$CustomTempDir = ""
    )
    $repoRoot = Get-V3RepoRoot
    $exePath = Join-Path $repoRoot "ath_bot.exe"
    if (-not (Test-Path $exePath)) {
        throw "ath_bot.exe not found at $exePath"
    }

    $tempId = [System.Guid]::NewGuid().ToString().Substring(0, 8)
    $workDir = if ($CustomTempDir) { $CustomTempDir } else { Join-Path ([System.IO.Path]::GetTempPath()) "ath_v3_test_$tempId" }
    New-Item -ItemType Directory -Force -Path $workDir | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $workDir "data") | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $workDir "logs") | Out-Null

    $port = if ($EnvOverrides.ContainsKey("DASHBOARD_PORT")) { $EnvOverrides["DASHBOARD_PORT"] } else { Find-FreePort }
    $token = if ($EnvOverrides.ContainsKey("DASHBOARD_AUTH_TOKEN")) { $EnvOverrides["DASHBOARD_AUTH_TOKEN"] } else { "v3-test-token-$tempId-32-chars-ok" }
    $mode = if ($EnvOverrides.ContainsKey("MODE")) { $EnvOverrides["MODE"] } else { "PAPER" }
    $execMode = if ($EnvOverrides.ContainsKey("EXECUTION_MODE")) { $EnvOverrides["EXECUTION_MODE"] } else { "PAPER" }
    $hostAddr = if ($EnvOverrides.ContainsKey("DASHBOARD_HOST")) { $EnvOverrides["DASHBOARD_HOST"] } else { "127.0.0.1" }
    $network = if ($EnvOverrides.ContainsKey("NETWORK")) { $EnvOverrides["NETWORK"] } else { "Arbitrum One" }
    $chainId = if ($EnvOverrides.ContainsKey("CHAIN_ID")) { $EnvOverrides["CHAIN_ID"] } else { "42161" }

    $defaultAllowlist = Join-Path $repoRoot "bot_ban_moi/06_ma_van_hanh/argx/config/allowlist.arbitrum.json"
    $allowlistPath = if ($EnvOverrides.ContainsKey("ALLOWLIST_PATH")) {
        $EnvOverrides["ALLOWLIST_PATH"]
    } elseif (Test-Path $defaultAllowlist) {
        $defaultAllowlist
    } else {
        ""
    }

    $cacheTtl = if ($EnvOverrides.ContainsKey("DASHBOARD_CACHE_TTL_MS")) { $EnvOverrides["DASHBOARD_CACHE_TTL_MS"] } else { "0" }

    $lines = @(
        "# ATH Bot V3 E2E Environment (UTF-8 No-BOM)",
        "MODE=$mode",
        "EXECUTION_MODE=$execMode",
        "STRATEGY_VERSION=V3",
        "DASHBOARD_HOST=$hostAddr",
        "DASHBOARD_PORT=$port",
        "DASHBOARD_AUTH_TOKEN=$token",
        "DASHBOARD_CACHE_TTL_MS=$cacheTtl",
        "NETWORK=$network",
        "CHAIN_ID=$chainId",
        "WALLET_ADDRESS=0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5",
        "PRIVATE_KEY=",
        "RPC_URL_PRIMARY=",
        "RPC_URL_FALLBACK=",
        "ARB_RPC_PRIMARY=",
        "ARB_RPC_FALLBACK_1=",
        "ARB_RPC_FALLBACK_2=",
        "DATA_DIR=./data",
        "LOG_DIR=./logs",
        "HALT_FILE=./data/HALT",
        "KILL_SWITCH=false",
        "TELEGRAM_BOT_TOKEN=",
        "TELEGRAM_CHAT_ID="
    )
    if ($allowlistPath) {
        $lines += "ALLOWLIST_PATH=$allowlistPath"
    }

    $skipKeys = @("DASHBOARD_PORT", "DASHBOARD_AUTH_TOKEN", "MODE", "EXECUTION_MODE", "DASHBOARD_HOST", "NETWORK", "CHAIN_ID", "ALLOWLIST_PATH", "DASHBOARD_CACHE_TTL_MS")
    foreach ($k in $EnvOverrides.Keys) {
        if ($k -notin $skipKeys) {
            $lines += "$k=$($EnvOverrides[$k])"
        }
    }

    $envFilePath = Join-Path $workDir ".env"
    Set-ATHUtf8Content -Path $envFilePath -Content ($lines -join "`n")

    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $exePath
    $psi.WorkingDirectory = $workDir
    $psi.EnvironmentVariables["ATH_ENV_FILE"] = $envFilePath
    $psi.EnvironmentVariables["ARGX_ENV_FILE"] = $envFilePath
    $psi.EnvironmentVariables["DASHBOARD_CACHE_TTL_MS"] = [string]$cacheTtl
    if ($allowlistPath) {
        $psi.EnvironmentVariables["ALLOWLIST_PATH"] = $allowlistPath
    }
    foreach ($procKey in @("TELEGRAM_API_BASE", "OKX_API_BASE", "KRAKEN_API_BASE", "V3_WORKER_INTERVAL_S", "RPC_RECOVERY_COOLDOWN_MS", "ATH_DIST_DIR", "ARGX_DIST_DIR", "SUPABASE_URL", "SUPABASE_SERVICE_ROLE_KEY", "CLOUD_MODE")) {
        if ($EnvOverrides.ContainsKey($procKey)) {
            $psi.EnvironmentVariables[$procKey] = [string]$EnvOverrides[$procKey]
        }
    }
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true

    $proc = [System.Diagnostics.Process]::Start($psi)

    $baseUrl = "http://127.0.0.1:$port"
    $isReady = $false
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 250
        if ($proc.HasExited) {
            $stdout = $proc.StandardOutput.ReadToEnd()
            $stderr = $proc.StandardError.ReadToEnd()
            throw "ath_bot.exe exited prematurely with code $($proc.ExitCode). stdout=$stdout stderr=$stderr"
        }
        try {
            $health = Invoke-RestMethod -Uri "$baseUrl/health" -TimeoutSec 5 -ErrorAction Stop
            if ($health.ok -eq $true) {
                $isReady = $true
                break
            }
        } catch {}
    }

    if (-not $isReady) {
        try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch {}
        throw "Timed out waiting for ath_bot.exe at $baseUrl/health"
    }

    return [PSCustomObject]@{
        Process         = $proc
        Port            = $port
        Token           = $token
        BaseUrl         = $baseUrl
        WorkDir         = $workDir
        EnvPath         = $envFilePath
        DbPath          = Join-Path $workDir "data/argx.db"
        SummaryPath     = Join-Path $workDir "data/paper-summary.json"
        HaltPath        = Join-Path $workDir "data/HALT"
        IsCustomWorkDir = ($CustomTempDir -ne "")
    }
}

function Stop-V3Backend {
    param($Context)
    Stop-ATHBackend $Context
}

function Invoke-V3HttpGetWithStatus {
    param(
        [Parameter(Mandatory=$true)][string]$Uri,
        [hashtable]$Headers = @{},
        [int]$TimeoutSec = 10
    )
    try {
        $resp = Invoke-WebRequest -Uri $Uri -Method "Get" -Headers $Headers -TimeoutSec $TimeoutSec -UseBasicParsing -ErrorAction Stop
        return [PSCustomObject]@{
            StatusCode = [int]$resp.StatusCode
            Body       = $resp.Content
        }
    } catch {
        $webResp = $_.Exception.Response
        if ($null -ne $webResp) {
            $code = [int]$webResp.StatusCode
            $body = ""
            try {
                $sr = New-Object System.IO.StreamReader($webResp.GetResponseStream())
                $body = $sr.ReadToEnd()
                $sr.Dispose()
            } catch {}
            return [PSCustomObject]@{
                StatusCode = $code
                Body       = $body
            }
        }
        throw
    }
}

function Invoke-V3SqliteQuery {
    param(
        [Parameter(Mandatory=$true)][string]$DbPath,
        [Parameter(Mandatory=$true)][string]$Sql
    )
    if (-not (Test-Path $DbPath)) {
        throw "SQLite DB not found: $DbPath"
    }
    $sqlB64 = [Convert]::ToBase64String([System.Text.Encoding]::UTF8.GetBytes($Sql))
    $pyCode = "import base64,json,sqlite3,sys;db_uri='file:'+sys.argv[1].replace('\\\\','/')+'?mode=ro';conn=sqlite3.connect(db_uri,uri=True,timeout=5.0);conn.row_factory=sqlite3.Row;sql=base64.b64decode(sys.argv[2]).decode('utf-8');rows=[dict(r) for r in conn.execute(sql).fetchall()];conn.close();print(json.dumps({'rows':rows}))"
    $out = & python.exe -c $pyCode $DbPath $sqlB64 2>&1
    if ($LASTEXITCODE -ne 0) {
        throw "Python sqlite3 query failed (exit $LASTEXITCODE): $out"
    }
    $parsed = ($out -join "`n") | ConvertFrom-Json
    return ,$parsed.rows
}

function New-V3CandleSeries {
    param(
        [ValidateSet("UnderWarmup", "UptrendBuy", "UptrendBuyAndTrailingExit", "TwoHardSLCircuitBreaker", "VolShock", "MacroTrendBreak")]
        [string]$Scenario = "UptrendBuyAndTrailingExit",
        [int]$Count = 520,
        [int64]$EndTsMs = 0
    )

    $hourMs = [int64]3600000
    if ($EndTsMs -le 0) {
        $nowMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        # Last closed 1H bar start timestamp (2 hours before current UTC hour boundary)
        $EndTsMs = ([int64][Math]::Floor($nowMs / $hourMs) - 1) * $hourMs
    }

    $candles = New-Object System.Collections.ArrayList

    if ($Scenario -eq "UnderWarmup") {
        $n = if ($Count -gt 0 -and $Count -lt 505) { $Count } else { 120 }
        $startTs = $EndTsMs - ($n - 1) * $hourMs
        for ($i = 0; $i -lt $n; $i++) {
            $c = [Math]::Round(2000.0 + $i * 2.0, 4)
            [void]$candles.Add(@{
                ts_ms  = $startTs + $i * $hourMs
                open   = [Math]::Round($c - 1.0, 4)
                high   = [Math]::Round($c + 2.0, 4)
                low    = [Math]::Round($c - 2.0, 4)
                close  = $c
                volume = 125.0
            })
        }
        return ,$candles.ToArray()
    }

    if ($Scenario -eq "UptrendBuy") {
        $n = [Math]::Max($Count, 512)
        $warmupCount = $n - 1
        $startTs = $EndTsMs - ($n - 1) * $hourMs
        $c = 2000.0
        for ($i = 0; $i -lt $warmupCount; $i++) {
            $step = if ($i -lt ($warmupCount - 12)) { 0.15 } else { 0.50 }
            if ($i -gt 0) {
                $c = [Math]::Round($c + $step, 4)
            }
            [void]$candles.Add(@{
                ts_ms  = $startTs + $i * $hourMs
                open   = [Math]::Round($c - 0.5, 4)
                high   = [Math]::Round($c + 1.0, 4)
                low    = [Math]::Round($c + 0.1, 4)
                close  = $c
                volume = 120.0
            })
        }
        $lastC = $c
        # Final bar: green pullback dipping below ema7d*1.006 without triggering Bear-Impulse (-DI <= 1.25 * +DI)
        [void]$candles.Add(@{
            ts_ms  = $EndTsMs
            open   = [Math]::Round($lastC - 2.0, 4)
            high   = [Math]::Round($lastC + 3.0, 4)
            low    = [Math]::Round($lastC - 4.8, 4)
            close  = [Math]::Round($lastC + 1.5, 4)
            volume = 180.0
        })
        return ,$candles.ToArray()
    }

    if ($Scenario -eq "UptrendBuyAndTrailingExit") {
        $warmupCount = 510
        $extraBars = 8 # 1 Buy + 6 Rally + 1 TrailingStop Exit
        $total = $warmupCount + $extraBars
        $startTs = $EndTsMs - ($total - 1) * $hourMs
        $idx = 0
        $c = 2000.0
        for ($i = 0; $i -lt $warmupCount; $i++) {
            $step = if ($i -lt ($warmupCount - 12)) { 0.15 } else { 0.50 }
            if ($i -gt 0) {
                $c = [Math]::Round($c + $step, 4)
            }
            [void]$candles.Add(@{
                ts_ms  = $startTs + $idx * $hourMs
                open   = [Math]::Round($c - 0.5, 4)
                high   = [Math]::Round($c + 1.0, 4)
                low    = [Math]::Round($c + 0.1, 4)
                close  = $c
                volume = 120.0
            })
            $idx++
        }
        $lastC = $c
        # Buy bar
        $entryC = [Math]::Round($lastC + 1.5, 4)
        [void]$candles.Add(@{
            ts_ms  = $startTs + $idx * $hourMs
            open   = [Math]::Round($lastC - 2.0, 4)
            high   = [Math]::Round($lastC + 3.0, 4)
            low    = [Math]::Round($lastC - 4.8, 4)
            close  = $entryC
            volume = 180.0
        })
        $idx++
        # 6 rally bars (+9% total, <4% single-bar range)
        $peakH = $entryC
        for ($step = 1; $step -le 6; $step++) {
            $rc = [Math]::Round($entryC * (1.0 + $step * 0.015), 4)
            $h = [Math]::Round($rc + 5.0, 4)
            $peakH = $h
            [void]$candles.Add(@{
                ts_ms  = $startTs + $idx * $hourMs
                open   = [Math]::Round($rc - 5.0, 4)
                high   = $h
                low    = [Math]::Round($rc - 6.0, 4)
                close  = $rc
                volume = 150.0
            })
            $idx++
        }
        # Trailing stop exit bar (-3.5% from peakH)
        $stopHit = [Math]::Round($peakH * 0.965, 4)
        [void]$candles.Add(@{
            ts_ms  = $startTs + $idx * $hourMs
            open   = [Math]::Round($peakH - 10.0, 4)
            high   = [Math]::Round($peakH - 5.0, 4)
            low    = $stopHit
            close  = [Math]::Round($stopHit + 5.0, 4)
            volume = 200.0
        })
        return ,$candles.ToArray()
    }

    if ($Scenario -eq "TwoHardSLCircuitBreaker") {
        # 510 warmup + Buy1 + SL1 + 26 recovery bars + Buy2 + SL2 -> 72h lock
        $warmup = 510
        $cooldown = 26
        $total = $warmup + 2 + $cooldown + 2
        $startTs = $EndTsMs - ($total - 1) * $hourMs
        $idx = 0
        $c = 2000.0
        for ($i = 0; $i -lt $warmup; $i++) {
            $step = if ($i -lt ($warmup - 12)) { 0.15 } else { 0.50 }
            if ($i -gt 0) {
                $c = [Math]::Round($c + $step, 4)
            }
            [void]$candles.Add(@{
                ts_ms  = $startTs + $idx * $hourMs
                open   = [Math]::Round($c - 0.5, 4)
                high   = [Math]::Round($c + 1.0, 4)
                low    = [Math]::Round($c + 0.1, 4)
                close  = $c
                volume = 120.0
            })
            $idx++
        }
        $lastC = $c
        # Trade 1 Buy
        $entry1 = [Math]::Round($lastC + 1.5, 4)
        [void]$candles.Add(@{
            ts_ms  = $startTs + $idx * $hourMs
            open   = [Math]::Round($lastC - 2.0, 4)
            high   = [Math]::Round($lastC + 3.0, 4)
            low    = [Math]::Round($lastC - 4.8, 4)
            close  = $entry1
            volume = 150.0
        })
        $idx++
        # Trade 1 Hard SL (-4.0%)
        $sl1Close = [Math]::Round($entry1 * 0.962, 4)
        [void]$candles.Add(@{
            ts_ms  = $startTs + $idx * $hourMs
            open   = [Math]::Round($entry1 * 0.992, 4)
            high   = [Math]::Round($entry1 * 0.995, 4)
            low    = [Math]::Round($entry1 * 0.960, 4)
            close  = $sl1Close
            volume = 200.0
        })
        $idx++
        # 26 recovery uptrend bars past 24h SL cooldown without spiking -DI
        $recC = $sl1Close
        for ($k = 1; $k -le $cooldown; $k++) {
            $rStep = if ($k -le 18) { 4.0 } else { 0.5 }
            $recC = [Math]::Round($recC + $rStep, 4)
            [void]$candles.Add(@{
                ts_ms  = $startTs + $idx * $hourMs
                open   = [Math]::Round($recC - 0.5, 4)
                high   = [Math]::Round($recC + 1.0, 4)
                low    = [Math]::Round($recC + 0.1, 4)
                close  = $recC
                volume = 120.0
            })
            $idx++
        }
        $lastC = $recC
        # Trade 2 Buy
        $entry2 = [Math]::Round($lastC + 1.5, 4)
        [void]$candles.Add(@{
            ts_ms  = $startTs + $idx * $hourMs
            open   = [Math]::Round($lastC - 2.0, 4)
            high   = [Math]::Round($lastC + 3.0, 4)
            low    = [Math]::Round($lastC - 6.0, 4)
            close  = $entry2
            volume = 160.0
        })
        $idx++
        # Trade 2 Hard SL -> triggers 72h Circuit Breaker lock
        [void]$candles.Add(@{
            ts_ms  = $startTs + $idx * $hourMs
            open   = [Math]::Round($entry2 * 0.992, 4)
            high   = [Math]::Round($entry2 * 0.995, 4)
            low    = [Math]::Round($entry2 * 0.960, 4)
            close  = [Math]::Round($entry2 * 0.962, 4)
            volume = 220.0
        })
        return ,$candles.ToArray()
    }

    if ($Scenario -eq "VolShock") {
        $warmup = 510
        $total = $warmup + 1
        $startTs = $EndTsMs - ($total - 1) * $hourMs
        $c = 2000.0
        for ($i = 0; $i -lt $warmup; $i++) {
            $step = if ($i -lt ($warmup - 12)) { 0.15 } else { 0.50 }
            if ($i -gt 0) {
                $c = [Math]::Round($c + $step, 4)
            }
            [void]$candles.Add(@{
                ts_ms  = $startTs + $i * $hourMs
                open   = [Math]::Round($c - 0.5, 4)
                high   = [Math]::Round($c + 1.0, 4)
                low    = [Math]::Round($c + 0.1, 4)
                close  = $c
                volume = 120.0
            })
        }
        $lastC = $c
        # Final bar: 6.5% 1H range (> 4% vol shock threshold)
        [void]$candles.Add(@{
            ts_ms  = $EndTsMs
            open   = $lastC
            high   = [Math]::Round($lastC * 1.035, 4)
            low    = [Math]::Round($lastC * 0.970, 4)
            close  = [Math]::Round($lastC * 1.01, 4)
            volume = 350.0
        })
        return ,$candles.ToArray()
    }

    # MacroTrendBreak (designed with wider V3_HARD_SL_BPS e.g. 600 bps so close < ema20d*0.985 exits cleanly)
    $warmup = 510
    $total = $warmup + 4
    $startTs = $EndTsMs - ($total - 1) * $hourMs
    $idx = 0
    $c = 2000.0
    for ($i = 0; $i -lt $warmup; $i++) {
        $step = if ($i -lt ($warmup - 12)) { 0.15 } else { 0.50 }
        if ($i -gt 0) {
            $c = [Math]::Round($c + $step, 4)
        }
        [void]$candles.Add(@{
            ts_ms  = $startTs + $idx * $hourMs
            open   = [Math]::Round($c - 0.5, 4)
            high   = [Math]::Round($c + 1.0, 4)
            low    = [Math]::Round($c + 0.1, 4)
            close  = $c
            volume = 120.0
        })
        $idx++
    }
    $lastC = $c
    $entryM = [Math]::Round($lastC + 1.5, 4)
    [void]$candles.Add(@{
        ts_ms  = $startTs + $idx * $hourMs
        open   = [Math]::Round($lastC - 2.0, 4)
        high   = [Math]::Round($lastC + 3.0, 4)
        low    = [Math]::Round($lastC - 4.8, 4)
        close  = $entryM
        volume = 180.0
    })
    $idx++
    for ($d = 1; $d -le 3; $d++) {
        $dc = [Math]::Round($entryM * (1.0 - $d * 0.017), 4)
        [void]$candles.Add(@{
            ts_ms  = $startTs + $idx * $hourMs
            open   = [Math]::Round($dc + 4.0, 4)
            high   = [Math]::Round($dc + 6.0, 4)
            low    = [Math]::Round($dc - 2.0, 4)
            close  = $dc
            volume = 190.0
        })
        $idx++
    }
    return ,$candles.ToArray()
}
