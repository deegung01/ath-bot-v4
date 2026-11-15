# Tier 4: Real-World Application Scenarios E2E Test Suite
# Tests full end-to-end user workflows, lifecycle transitions, multi-chain operations, and packaging distribution.
# Zero external dependencies.

$ErrorActionPreference = "Stop"
. "$PSScriptRoot/common.ps1"

Write-Host "==========================================================" -ForegroundColor Magenta
Write-Host " TIER 4: REAL-WORLD APPLICATION SCENARIOS E2E TEST SUITE" -ForegroundColor Magenta
Write-Host "==========================================================" -ForegroundColor Magenta

$repoRoot = (Resolve-Path "$PSScriptRoot/../..").Path

# --------------------------------------------------------------------------------------------------
# Scenario 1: Cold Start & Health Handshake
# --------------------------------------------------------------------------------------------------
Describe "Scenario 1: Cold Start & Health Handshake" {
    It "Scenario 1: Cold start launcher check, backend startup, loopback bind, unauthenticated /health ping" {
        # 1. Launcher check
        $launcherPath = Join-Path $repoRoot "release/ATH-Bot/ATH-Bot.exe"
        Assert-True (Test-Path $launcherPath) "Launcher executable present in distribution"
        $pe = Get-PESubsystem $launcherPath
        Assert-Equal $pe.Subsystem 2 "Launcher is Windows GUI subsystem"

        # 2. Start backend
        $backend = $null
        try {
            $sw = [System.Diagnostics.Stopwatch]::StartNew()
            $backend = Start-ATHBackend @{
                "NETWORK" = "Arbitrum One"
                "MODE" = "PAPER"
            }
            $sw.Stop()

            Assert-True ($sw.ElapsedMilliseconds -lt 15000) "Server started and ready within SLA (<15s)"
            Assert-False $backend.Process.HasExited "Process is running"

            # 3. Unauthenticated health probe
            $health = Invoke-RestMethod -Uri "$($backend.BaseUrl)/health" -TimeoutSec 10
            Assert-Equal $health.ok $true "/health returns ok: true"
            Assert-Equal $health.local $true "/health returns local: true"
            Assert-True ($health.uptimeMs -ge 0) "/health returns valid uptimeMs"
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Scenario 2: Authenticated Operational Lifecycle
# --------------------------------------------------------------------------------------------------
Describe "Scenario 2: Authenticated Operational Lifecycle" {
    It "Scenario 2: Bearer token generation, /api/status, /api/market, /api/candles, /api/ledger inspection" {
        $backend = $null
        try {
            # 1. Generate strong 32-byte auth token
            $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
            $bytes = New-Object byte[] 32
            $rng.GetBytes($bytes)
            $token = [System.BitConverter]::ToString($bytes).Replace("-", "").ToLowerInvariant()

            $backend = Start-ATHBackend @{
                "DASHBOARD_AUTH_TOKEN" = $token
                "MODE" = "PAPER"
            }
            $headers = @{ "Authorization" = "Bearer $token" }

            # 2. Inspect /api/status
            $status = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $status.mode "PAPER" "Status reflects PAPER mode"
            Assert-Equal $status.halted $false "Status reflects running engine"
            Assert-True ($null -ne $status.host) "Host metrics delivered"

            # 3. Inspect /api/market
            $market = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/market" -Headers $headers -TimeoutSec 10
            Assert-True ($null -ne $market.pool) "Market pool data delivered"
            Assert-True ($null -ne $market.prices) "Consensus market prices delivered"
            Assert-True ($null -ne $market.swap) "Swap simulation contract delivered"

            # 4. Inspect /api/candles
            $candles = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/candles" -Headers $headers -TimeoutSec 10
            Assert-True ($candles -is [System.Array] -or ($null -ne $candles.candles)) "OHLCV candlestick stream delivered"

            # 5. Inspect /api/ledger
            $ledger = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/ledger" -Headers $headers -TimeoutSec 10
            Assert-True ($null -ne $ledger) "Ledger summary delivered"
            Assert-True ($null -ne $ledger.count -or $null -ne $ledger.totals) "Ledger records delivered"

            # 6. Unauthenticated rejection across all endpoints
            foreach ($ep in @("/api/status", "/api/market", "/api/candles", "/api/ledger")) {
                $threw401 = $false
                try {
                    Invoke-RestMethod -Uri "$($backend.BaseUrl)$ep" -TimeoutSec 10 -ErrorAction Stop
                } catch {
                    $threw401 = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
                }
                Assert-True $threw401 "Unauthenticated request to $ep returned 401 Unauthorized"
            }
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Scenario 3: Emergency Kill Switch & Engine Recovery
# --------------------------------------------------------------------------------------------------
Describe "Scenario 3: Emergency Kill Switch & Engine Recovery" {
    It "Scenario 3: Active engine, POST /api/halt, verify data/HALT, check status, POST /api/resume, verify recovery" {
        $backend = $null
        try {
            $backend = Start-ATHBackend
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

            # 1. Verify initially running
            $s0 = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $s0.halted $false "Engine initially operational"

            # 2. Trigger Emergency Kill Switch via HTTP
            $haltRes = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Post -Headers $headers -TimeoutSec 10
            Assert-Equal $haltRes.halted $true "Halt endpoint reports halted: true"

            # 3. Verify file created on disk
            $haltFile = Join-Path $backend.WorkDir "data/HALT"
            Assert-True (Test-Path $haltFile) "data/HALT exists on filesystem"

            # 4. Verify API status reports halted
            $sHalt = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $sHalt.halted $true "API status confirms halted"
            Assert-Equal $sHalt.haltFilePresent $true "API status confirms halt file present"

            # 5. Trigger Engine Recovery
            $resumeRes = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/resume" -Method Post -Headers $headers -TimeoutSec 10
            Assert-Equal $resumeRes.halted $false "Resume endpoint reports halted: false"

            # 6. Verify file removed from disk
            Assert-False (Test-Path $haltFile) "data/HALT deleted from filesystem"

            # 7. Verify API status reports running
            $sResume = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $sResume.halted $false "API status confirms operational resume"
            Assert-Equal $sResume.haltFilePresent $false "API status confirms halt file removed"
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Scenario 4: Multi-Chain Configuration Switching
# --------------------------------------------------------------------------------------------------
Describe "Scenario 4: Multi-Chain Configuration Switching" {
    It "Scenario 4: Switch from Arbitrum One to Solana, restart engine, verify chain status, address format, and fee model" {
        $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) "ath_test_sc4_$([System.Guid]::NewGuid().ToString('N'))"
        New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
        $backend = $null
        try {
            # 1. Arbitrum One Execution
            $backend = Start-ATHBackend @{
                "NETWORK" = "Arbitrum One"
                "CHAIN_ID" = "42161"
                "WALLET_ADDRESS" = "0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5"
            } -CustomTempDir $tempDir

            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $stArb = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $stArb.network "arbitrum" "Arbitrum network verified"
            Assert-Equal $stArb.chainId "42161" "Arbitrum chainId 42161 verified"
            Assert-Equal $stArb.gasModel "ARBITRUM_L2_L1" "Arbitrum L2/L1 gas model verified"
            Assert-True (Test-EVMAddress "0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5") "EVM address verified"

            Stop-ATHBackend $backend
            $backend = $null

            # 2. Solana Configuration Switch
            $backend = Start-ATHBackend @{
                "NETWORK" = "Solana"
                "CHAIN_ID" = "solana-mainnet"
                "WALLET_ADDRESS" = "So11111111111111111111111111111111111111112"
                "DASHBOARD_PORT" = Find-FreePort 8840
            } -CustomTempDir $tempDir

            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $stSol = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $stSol.network "solana" "Solana network verified"
            Assert-Equal $stSol.chainId "solana-mainnet" "Solana chainId solana-mainnet verified"
            Assert-Equal $stSol.gasModel "SOLANA_CU_PRIORITY" "Solana CU Priority fee model verified"
            Assert-True (Test-SolanaAddress "So11111111111111111111111111111111111111112") "Solana Base58 address verified"

            # Fee calculation check: 5,000 lamports base fee + priority fee
            $fee = Calculate-SolanaFeeLamports 200000 50000
            Assert-Equal $fee 15000 "Solana fee model calculation verified"
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
            Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Scenario 5: Commercial Packaging & Security Audit
# --------------------------------------------------------------------------------------------------
Describe "Scenario 5: Commercial Packaging & Security Audit" {
    It "Scenario 5: Inspect release/ATH-Bot/, check PE headers for Windows GUI subsystem 2 on ATH-Bot.exe, verify strictly 0 .bat and 0 .cmd" {
        $distDir = Join-Path $repoRoot "release/ATH-Bot"
        $zipPath = Join-Path $repoRoot "release/ATH-Bot-v1.0.0-windows-x64.zip"

        # 1. Inspect directory structure
        Assert-True (Test-Path $distDir) "Distribution folder exists"
        Assert-True (Test-Path $zipPath) "Distribution zip exists"

        # 2. Check PE Subsystem on ATH-Bot.exe
        $launcherPath = Join-Path $distDir "ATH-Bot.exe"
        Assert-True (Test-Path $launcherPath) "ATH-Bot.exe exists in release"
        $peLauncher = Get-PESubsystem $launcherPath
        Assert-Equal $peLauncher.Subsystem 2 "ATH-Bot.exe compiled with Windows GUI Subsystem 2"
        Assert-True $peLauncher.IsGUI "ATH-Bot.exe verified as pure Windows GUI application"

        # 3. Check PE Subsystem on ath_bot.exe
        $backendPath = Join-Path $distDir "ath_bot.exe"
        Assert-True (Test-Path $backendPath) "ath_bot.exe exists in release"
        $peBackend = Get-PESubsystem $backendPath
        Assert-Equal $peBackend.Subsystem 3 "ath_bot.exe compiled with Subsystem 3 (Console engine)"

        # 4. Verify strictly 0 .bat and 0 .cmd files in distribution directory
        $cleanDir = Test-ZeroBatOrCmd $distDir
        Assert-True $cleanDir "Strictly 0 .bat and 0 .cmd files in release/ATH-Bot/"

        # 5. Verify strictly 0 .bat and 0 .cmd files in distribution zip archive
        $cleanZip = Test-ZipZeroBatOrCmd $zipPath
        Assert-True $cleanZip "Strictly 0 .bat and 0 .cmd files in release/ATH-Bot-v1.0.0-windows-x64.zip"

        # 6. Verify dashboard static web assets exist
        $distWeb = Join-Path $distDir "dashboard/dist"
        Assert-True (Test-Path $distWeb) "dashboard/dist/ assets present"
        Assert-True (Test-Path (Join-Path $distWeb "index.html")) "index.html present"
    }
}

Write-Host "`nTier 4 Real-World Application Scenarios Complete: Total: $global:TotalTests, Passed: $global:PassedTests, Failed: $global:FailedTests" -ForegroundColor Cyan
if ($global:FailedTests -gt 0) {
    exit 1
}
exit 0
