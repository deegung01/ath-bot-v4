# ATH Bot V4 E2E Shared Utilities
# Dot-sources tests/e2e/common.ps1 read-only. Strictly Windows PowerShell 5.1 compatible.

$ErrorActionPreference = "Stop"
. "$PSScriptRoot/common.ps1"

function Get-V4RepoRoot {
    return (Resolve-Path "$PSScriptRoot/../..").Path
}

function Invoke-V4SkipOrTest {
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

function New-V4WorkDir {
    param([string]$CustomWorkDir = "")
    if ($CustomWorkDir) {
        New-Item -ItemType Directory -Force -Path $CustomWorkDir | Out-Null
        return $CustomWorkDir
    }
    $id = [System.Guid]::NewGuid().ToString().Substring(0, 8)
    $dir = Join-Path $PSScriptRoot ".v4_tmp_$id"
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    return $dir
}

function Remove-V4WorkDir {
    param([string]$Path)
    if ($Path -and (Test-Path $Path)) {
        try {
            Remove-Item -Path $Path -Recurse -Force -ErrorAction SilentlyContinue
        } catch {}
    }
}

function Test-V4SourceZeroBatOrCmd {
    param([string]$DirectoryPath)
    if (-not (Test-Path $DirectoryPath)) {
        throw "Directory does not exist: $DirectoryPath"
    }
    $skipDirs = @("node_modules", ".git", "target")
    $queue = New-Object System.Collections.Generic.Queue[string]
    $queue.Enqueue((Resolve-Path $DirectoryPath).Path)
    while ($queue.Count -gt 0) {
        $dir = $queue.Dequeue()
        foreach ($f in [System.IO.Directory]::EnumerateFiles($dir)) {
            $ext = [System.IO.Path]::GetExtension($f).ToLowerInvariant()
            if ($ext -eq ".bat" -or $ext -eq ".cmd") {
                return $false
            }
        }
        foreach ($sub in [System.IO.Directory]::EnumerateDirectories($dir)) {
            $leaf = [System.IO.Path]::GetFileName($sub)
            if ($skipDirs -notcontains $leaf) {
                $queue.Enqueue($sub)
            }
        }
    }
    return $true
}

function Resolve-V4BackendExe {
    param([string]$OverridePath = "")
    $repoRoot = Get-V4RepoRoot
    $candidates = @()
    if ($OverridePath) { $candidates += $OverridePath }
    if ($env:ATH_BOT_EXE) { $candidates += $env:ATH_BOT_EXE }
    $candidates += @(
        (Join-Path $repoRoot "release/ATH-Bot/ath_bot.exe"),
        (Join-Path $repoRoot "ath_bot.exe"),
        (Join-Path $repoRoot "bot_ban_moi/target/release/ath_bot.exe"),
        (Join-Path $repoRoot "bot_ban_moi/target/release/api.exe"),
        (Join-Path $repoRoot "ath_api.exe")
    )
    foreach ($c in $candidates) {
        if ($c -and (Test-Path $c)) {
            return (Resolve-Path $c).Path
        }
    }
    throw "No ath_bot.exe backend binary found in expected locations."
}

function Start-V4MockServer {
    param(
        [int]$ApiPort = 0,
        [int]$ControlPort = 0,
        [string]$Token = "",
        [string]$StateFile = "",
        [string]$DistDir = "",
        [switch]$FallbackHarness,
        [string]$Upstreams = "all"
    )
    $repoRoot = Get-V4RepoRoot
    $scriptPath = Join-Path $PSScriptRoot "v4_mock_server.js"
    if (-not (Test-Path $scriptPath)) {
        throw "v4_mock_server.js not found at $scriptPath"
    }

    $argParts = @("`"$scriptPath`"")
    if ($ApiPort -gt 0) { $argParts += "--api-port $ApiPort" }
    if ($ControlPort -gt 0) { $argParts += "--control-port $ControlPort" }
    if ($Token) { $argParts += "--token `"$Token`"" }
    if ($StateFile) { $argParts += "--state-file `"$StateFile`"" }
    if ($DistDir) { $argParts += "--dist-dir `"$DistDir`"" }
    if ($FallbackHarness) { $argParts += "--fallback-harness" }
    if ($Upstreams) { $argParts += "--upstreams $Upstreams" }

    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = "node.exe"
    $psi.Arguments = ($argParts -join " ")
    $psi.WorkingDirectory = $repoRoot
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true

    $proc = [System.Diagnostics.Process]::Start($psi)
    $lineTask = $proc.StandardOutput.ReadLineAsync()
    if (-not $lineTask.Wait(10000)) {
        try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch {}
        throw "Timed out waiting for v4_mock_server.js startup JSON line"
    }
    $firstLine = $lineTask.Result
    if ([string]::IsNullOrWhiteSpace($firstLine)) {
        $err = $proc.StandardError.ReadToEnd()
        try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch {}
        throw "v4_mock_server.js exited without startup JSON. stderr: $err"
    }

    $startup = $firstLine | ConvertFrom-Json
    if (-not $startup.ok) {
        try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch {}
        throw "v4_mock_server.js startup failed: $firstLine"
    }

    $p = $startup.ports
    $controlUrl = "http://127.0.0.1:$($p.control)"
    $health = Invoke-ATHRestMethod -Uri "$controlUrl/health" -TimeoutSec 5
    if (-not $health.ok) {
        try { Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue } catch {}
        throw "v4_mock_server.js /health check failed"
    }

    return [PSCustomObject]@{
        Process              = $proc
        Ports                = $p
        AuthToken            = $startup.authToken
        ControlUrl           = $controlUrl
        ApiUrl               = "http://127.0.0.1:$($p.api)"
        RpcPrimaryUrl        = if ($p.rpcPrimary) { "http://127.0.0.1:$($p.rpcPrimary)" } else { "" }
        RpcFallback1Url      = if ($p.rpcFallback1) { "http://127.0.0.1:$($p.rpcFallback1)" } else { "" }
        RpcFallback2Url      = if ($p.rpcFallback2) { "http://127.0.0.1:$($p.rpcFallback2)" } else { "" }
        SolanaRpcPrimaryUrl  = if ($p.solanaRpcPrimary) { "http://127.0.0.1:$($p.solanaRpcPrimary)" } else { "" }
        SolanaRpcFallbackUrl = if ($p.solanaRpcFallback) { "http://127.0.0.1:$($p.solanaRpcFallback)" } else { "" }
        JupiterUrl           = if ($p.jupiter) { "http://127.0.0.1:$($p.jupiter)" } else { "" }
        JitoUrl              = if ($p.jito) { "http://127.0.0.1:$($p.jito)" } else { "" }
        TelegramUrl          = if ($p.telegram) { "http://127.0.0.1:$($p.telegram)" } else { "" }
        SupabaseUrl          = if ($p.supabase) { "http://127.0.0.1:$($p.supabase)" } else { "" }
        OkxUrl               = if ($p.okx) { "http://127.0.0.1:$($p.okx)" } else { "" }
        KrakenUrl            = if ($p.kraken) { "http://127.0.0.1:$($p.kraken)" } else { "" }
    }
}

function Stop-V4MockServer {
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

function Set-V4MockConfig {
    param(
        [Parameter(Mandatory=$true)]$Mock,
        [Parameter(Mandatory=$true)][hashtable]$Config
    )
    $body = $Config | ConvertTo-Json -Depth 12 -Compress
    return Invoke-ATHRestMethod -Uri "$($Mock.ControlUrl)/config" -Method "Post" -Body $body -TimeoutSec 10
}

function Invoke-V4TelegramEnqueue {
    param(
        [Parameter(Mandatory=$true)]$Mock,
        [Parameter(Mandatory=$true)][string]$ChatId,
        [Parameter(Mandatory=$true)][string]$Text
    )
    $body = (@{ chatId = $ChatId; text = $Text } | ConvertTo-Json -Compress)
    return Invoke-ATHRestMethod -Uri "$($Mock.ControlUrl)/telegram/enqueue" -Method "Post" -Body $body -TimeoutSec 10
}

function Get-V4MockLogs {
    param([Parameter(Mandatory=$true)]$Mock)
    return Invoke-ATHRestMethod -Uri "$($Mock.ControlUrl)/logs" -Method "Get" -TimeoutSec 10
}

function Reset-V4MockServer {
    param(
        [Parameter(Mandatory=$true)]$Mock,
        [switch]$ClearState
    )
    $body = (@{ clearState = [bool]$ClearState } | ConvertTo-Json -Compress)
    return Invoke-ATHRestMethod -Uri "$($Mock.ControlUrl)/reset" -Method "Post" -Body $body -TimeoutSec 10
}

function Invoke-V4WorkerStep {
    param(
        [Parameter(Mandatory=$true)]$Mock,
        [hashtable]$Payload = @{}
    )
    $body = $Payload | ConvertTo-Json -Depth 8 -Compress
    return Invoke-ATHRestMethod -Uri "$($Mock.ControlUrl)/worker/step" -Method "Post" -Body $body -TimeoutSec 10
}

function Invoke-V4RpcProbe {
    param(
        [Parameter(Mandatory=$true)]$Mock,
        [string]$Kind = "arbitrum",
        [string]$Method = ""
    )
    $payload = @{ kind = $Kind }
    if ($Method) { $payload["method"] = $Method }
    $body = ($payload | ConvertTo-Json -Compress)
    return Invoke-ATHRestMethod -Uri "$($Mock.ControlUrl)/rpc/probe" -Method "Post" -Body $body -TimeoutSec 10
}

function Wait-V4Condition {
    param(
        [Parameter(Mandatory=$true)][ScriptBlock]$Predicate,
        [int]$TimeoutMs = 12000,
        [int]$PollMs = 250
    )
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    while ($sw.ElapsedMilliseconds -lt $TimeoutMs) {
        try {
            if (& $Predicate) { return $true }
        } catch {}
        Start-Sleep -Milliseconds $PollMs
    }
    try {
        return [bool](& $Predicate)
    } catch {
        return $false
    }
}

function Start-V4Target {
    param(
        [ValidateSet("Mock", "Live")]
        [string]$Mode = "Mock",
        [hashtable]$EnvOverrides = @{},
        [string]$CustomWorkDir = "",
        [int]$ApiPort = 0,
        [string]$StateFile = "",
        [string]$DistDir = "",
        [switch]$FallbackHarness,
        [string]$BackendExePath = ""
    )

    $repoRoot = Get-V4RepoRoot
    $isCustom = ($CustomWorkDir -ne "")
    $workDir = New-V4WorkDir -CustomWorkDir $CustomWorkDir
    New-Item -ItemType Directory -Force -Path (Join-Path $workDir "data") | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $workDir "logs") | Out-Null

    $resolvedStateFile = if ($StateFile) { $StateFile } else { Join-Path $workDir "mock_state.json" }
    $token = if ($EnvOverrides.ContainsKey("DASHBOARD_AUTH_TOKEN")) { $EnvOverrides["DASHBOARD_AUTH_TOKEN"] } else { "v4-e2e-bearer-token-0123456789abcd" }

    $mock = Start-V4MockServer -ApiPort $ApiPort -Token $token -StateFile $resolvedStateFile -DistDir $DistDir -FallbackHarness:$FallbackHarness

    if ($Mode -eq "Mock") {
        $v4Cfg = @{}
        if ($EnvOverrides.ContainsKey("NETWORK")) { $v4Cfg["network"] = $EnvOverrides["NETWORK"] }
        if ($EnvOverrides.ContainsKey("MODE")) { $v4Cfg["mode"] = $EnvOverrides["MODE"] }
        if ($EnvOverrides.ContainsKey("KILL_SWITCH")) { $v4Cfg["killSwitch"] = ($EnvOverrides["KILL_SWITCH"] -eq "true") }
        if ($EnvOverrides.ContainsKey("SOL_RESERVE")) { $v4Cfg["solReserve"] = [double]$EnvOverrides["SOL_RESERVE"] }
        if ($EnvOverrides.ContainsKey("RPC_OFFLINE")) { $v4Cfg["rpcOffline"] = ($EnvOverrides["RPC_OFFLINE"] -eq "true") }
        if ($EnvOverrides.ContainsKey("SOLANA_CONFIGURED")) { $v4Cfg["solanaConfigured"] = ($EnvOverrides["SOLANA_CONFIGURED"] -eq "true") }
        if ($EnvOverrides.ContainsKey("SCENARIO")) { $v4Cfg["scenario"] = $EnvOverrides["SCENARIO"] }
        if ($v4Cfg.Count -gt 0) {
            Set-V4MockConfig -Mock $mock -Config @{ v4Api = $v4Cfg } | Out-Null
        }
        return [PSCustomObject]@{
            Mode            = "Mock"
            Process         = $mock.Process
            Port            = $mock.Ports.api
            Token           = $mock.AuthToken
            BaseUrl         = $mock.ApiUrl
            ControlUrl      = $mock.ControlUrl
            Mock            = $mock
            WorkDir         = $workDir
            StateFile       = $resolvedStateFile
            DbPath          = Join-Path $workDir "data/argx.db"
            HeartbeatPath   = Join-Path $workDir "data/heartbeat.json"
            SummaryPath     = Join-Path $workDir "data/paper-summary.json"
            HaltPath        = Join-Path $workDir "data/HALT"
            IsCustomWorkDir = $isCustom
        }
    }

    # Mode = Live
    $exePath = Resolve-V4BackendExe -OverridePath $BackendExePath
    $port = if ($EnvOverrides.ContainsKey("DASHBOARD_PORT")) { $EnvOverrides["DASHBOARD_PORT"] } else { Find-FreePort }
    $modeVal = if ($EnvOverrides.ContainsKey("MODE")) { $EnvOverrides["MODE"] } else { "PAPER" }
    $execMode = if ($EnvOverrides.ContainsKey("EXECUTION_MODE")) { $EnvOverrides["EXECUTION_MODE"] } else { "PAPER" }
    $hostAddr = if ($EnvOverrides.ContainsKey("DASHBOARD_HOST")) { $EnvOverrides["DASHBOARD_HOST"] } else { "127.0.0.1" }
    $network = if ($EnvOverrides.ContainsKey("NETWORK")) { $EnvOverrides["NETWORK"] } else { "Arbitrum One" }
    $chainId = if ($EnvOverrides.ContainsKey("CHAIN_ID")) { $EnvOverrides["CHAIN_ID"] } else { if ($network -match "Solana") { "solana-mainnet" } else { "42161" } }
    $stratVer = if ($EnvOverrides.ContainsKey("STRATEGY_VERSION")) { $EnvOverrides["STRATEGY_VERSION"] } else { "V4" }

    $defaultAllow = if ($network -match "Solana") {
        Join-Path $repoRoot "bot_ban_moi/config/allowlist.solana.json"
    } else {
        Join-Path $repoRoot "bot_ban_moi/config/allowlist.arbitrum.json"
    }
    $allowlistPath = if ($EnvOverrides.ContainsKey("ALLOWLIST_PATH")) { $EnvOverrides["ALLOWLIST_PATH"] } else { $defaultAllow }
    $liveDist = if ($DistDir) { $DistDir } else { Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist" }

    $lines = @(
        "# ATH Bot V4 Live E2E Environment (UTF-8 No-BOM)",
        "MODE=$modeVal",
        "EXECUTION_MODE=$execMode",
        "STRATEGY_VERSION=$stratVer",
        "V4_TARGET_VOL_PCT=18.0",
        "V4_KELLY_FRACTION=0.35",
        "SOLANA_JITO_ENABLED=false",
        "DASHBOARD_HOST=$hostAddr",
        "DASHBOARD_PORT=$port",
        "DASHBOARD_AUTH_TOKEN=$token",
        "DASHBOARD_CACHE_TTL_MS=0",
        "NETWORK=$network",
        "CHAIN_ID=$chainId",
        "WALLET_ADDRESS=0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5",
        "PRIVATE_KEY=",
        "DATA_DIR=./data",
        "LOG_DIR=./logs",
        "HALT_FILE=./data/HALT",
        "HEARTBEAT_FILE=./data/heartbeat.json",
        "KILL_SWITCH=false",
        "TELEGRAM_BOT_TOKEN=",
        "TELEGRAM_CHAT_ID="
    )
    if ($allowlistPath -and (Test-Path $allowlistPath)) {
        $lines += "ALLOWLIST_PATH=$allowlistPath"
    }
    $skipKeys = @("DASHBOARD_PORT", "DASHBOARD_AUTH_TOKEN", "MODE", "EXECUTION_MODE", "STRATEGY_VERSION", "DASHBOARD_HOST", "NETWORK", "CHAIN_ID", "ALLOWLIST_PATH")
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
    $psi.EnvironmentVariables["ATH_DIST_DIR"] = $liveDist
    $psi.EnvironmentVariables["ARGX_DIST_DIR"] = $liveDist
    $psi.EnvironmentVariables["DASHBOARD_CACHE_TTL_MS"] = "0"
    if ($allowlistPath -and (Test-Path $allowlistPath)) {
        $psi.EnvironmentVariables["ALLOWLIST_PATH"] = $allowlistPath
    }
    foreach ($k in $EnvOverrides.Keys) {
        $psi.EnvironmentVariables[$k] = [string]$EnvOverrides[$k]
    }
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true

    $proc = [System.Diagnostics.Process]::Start($psi)
    $baseUrl = "http://127.0.0.1:$port"
    $isReady = $false
    for ($i = 0; $i -lt 48; $i++) {
        Start-Sleep -Milliseconds 250
        if ($proc.HasExited) {
            $stdout = $proc.StandardOutput.ReadToEnd()
            $stderr = $proc.StandardError.ReadToEnd()
            Stop-V4MockServer $mock
            if (-not $isCustom) { Remove-V4WorkDir $workDir }
            throw "ath_bot.exe exited prematurely ($($proc.ExitCode)): stdout=$stdout stderr=$stderr"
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
        Stop-V4MockServer $mock
        if (-not $isCustom) { Remove-V4WorkDir $workDir }
        throw "Timed out waiting for ath_bot.exe /health at $baseUrl"
    }

    return [PSCustomObject]@{
        Mode            = "Live"
        Process         = $proc
        Port            = $port
        Token           = $token
        BaseUrl         = $baseUrl
        ControlUrl      = $mock.ControlUrl
        Mock            = $mock
        WorkDir         = $workDir
        EnvPath         = $envFilePath
        DbPath          = Join-Path $workDir "data/argx.db"
        HeartbeatPath   = Join-Path $workDir "data/heartbeat.json"
        SummaryPath     = Join-Path $workDir "data/paper-summary.json"
        HaltPath        = Join-Path $workDir "data/HALT"
        IsCustomWorkDir = $isCustom
    }
}

function Stop-V4Target {
    param(
        $Target,
        [switch]$KeepWorkDir
    )
    if ($null -eq $Target) { return }
    if ($Target.Mode -eq "Live" -and $Target.Process) {
        if (-not $Target.Process.HasExited) {
            try {
                Stop-Process -Id $Target.Process.Id -Force -ErrorAction SilentlyContinue
                $Target.Process.WaitForExit(3000) | Out-Null
            } catch {}
        }
    }
    if ($Target.Mock) {
        Stop-V4MockServer $Target.Mock
    }
    if (-not $KeepWorkDir -and -not $Target.IsCustomWorkDir -and $Target.WorkDir) {
        Remove-V4WorkDir $Target.WorkDir
    }
}

function Invoke-V4HttpWithStatus {
    param(
        [Parameter(Mandatory=$true)][string]$Uri,
        [ValidateSet("Get", "Post", "Delete", "Put")]
        [string]$Method = "Get",
        [hashtable]$Headers = @{},
        $Body = $null,
        [string]$ContentType = "application/json",
        [int]$TimeoutSec = 10
    )
    $params = @{
        Uri             = $Uri
        Method          = $Method
        TimeoutSec      = $TimeoutSec
        UseBasicParsing = $true
        ErrorAction     = "Stop"
    }
    if ($Headers -and $Headers.Count -gt 0) { $params["Headers"] = $Headers }
    if ($null -ne $Body) {
        $params["Body"] = $Body
        $params["ContentType"] = $ContentType
    }
    try {
        $resp = Invoke-WebRequest @params
        return [PSCustomObject]@{
            StatusCode = [int]$resp.StatusCode
            Body       = $resp.Content
        }
    } catch {
        $webResp = $_.Exception.Response
        if ($null -ne $webResp) {
            $code = [int]$webResp.StatusCode
            $bodyStr = ""
            if ($_.ErrorDetails -and -not [string]::IsNullOrEmpty($_.ErrorDetails.Message)) {
                $bodyStr = $_.ErrorDetails.Message
            }
            if ([string]::IsNullOrEmpty($bodyStr)) {
                try {
                    $stream = $webResp.GetResponseStream()
                    if ($null -ne $stream) {
                        if ($stream.CanSeek) { $stream.Position = 0 }
                        $sr = New-Object System.IO.StreamReader($stream)
                        $bodyStr = $sr.ReadToEnd()
                        $sr.Dispose()
                    }
                } catch {}
            }
            return [PSCustomObject]@{
                StatusCode = $code
                Body       = $bodyStr
            }
        }
        throw
    }
}

function Invoke-V4SqliteQuery {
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

function New-V4CandleSeries {
    param(
        [ValidateSet("UnderWarmup", "UptrendPullback", "RangeMeanRevert", "VolExpansionShock", "BearShieldCrash", "TwoHardSL")]
        [string]$Scenario = "UptrendPullback",
        [int]$Count = 520,
        [int64]$EndTsMs = 0
    )
    $hourMs = [int64]3600000
    if ($EndTsMs -le 0) {
        $nowMs = [DateTimeOffset]::UtcNow.ToUnixTimeMilliseconds()
        $EndTsMs = ([int64][Math]::Floor($nowMs / $hourMs) - 1) * $hourMs
    }
    $candles = New-Object System.Collections.ArrayList
    $n = if ($Scenario -eq "UnderWarmup") { if ($Count -gt 0 -and $Count -lt 505) { $Count } else { 120 } } else { [Math]::Max($Count, 520) }
    $startTs = $EndTsMs - ($n - 1) * $hourMs
    $c = 2000.0
    for ($i = 0; $i -lt $n; $i++) {
        $ts = $startTs + $i * $hourMs
        if ($Scenario -eq "RangeMeanRevert") {
            $c = [Math]::Round(2200.0 + [Math]::Sin($i * 0.45) * 18.0, 4)
            $vol = 135.0
        } elseif ($Scenario -eq "VolExpansionShock" -and $i -eq ($n - 1)) {
            $c = [Math]::Round($c * 1.01, 4)
            [void]$candles.Add(@{ ts = $ts; ts_ms = $ts; open = [Math]::Round($c * 0.99, 4); high = [Math]::Round($c * 1.045, 4); low = [Math]::Round($c * 0.955, 4); close = $c; volume = 420.0 })
            continue
        } elseif ($Scenario -eq "BearShieldCrash" -and $i -ge ($n - 12)) {
            $c = [Math]::Round($c * 0.985, 4)
            $vol = 260.0
        } else {
            $step = if ($i -lt ($n - 16)) { 0.25 } else { 0.85 }
            $c = [Math]::Round($c + $step, 4)
            $vol = if ($i -eq ($n - 1)) { 185.0 } else { 125.0 }
        }
        [void]$candles.Add(@{
            ts     = $ts
            ts_ms  = $ts
            open   = [Math]::Round($c - 1.0, 4)
            high   = [Math]::Round($c + 3.0, 4)
            low    = [Math]::Round($c - 2.5, 4)
            close  = $c
            volume = $vol
        })
    }
    return ,$candles.ToArray()
}

function Get-V4ProcessMetrics {
    param([Parameter(Mandatory=$true)]$Process)
    $Process.Refresh()
    return [PSCustomObject]@{
        WorkingSetMB = [Math]::Round($Process.WorkingSet64 / 1MB, 2)
        ThreadCount  = $Process.Threads.Count
    }
}
