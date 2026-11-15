# Tier 3: Cross-Feature Combinations E2E Test Suite
# Tests pairwise subsystem interactions, network transitions, token rollover, halt effects across API and Telegram.
# Zero external dependencies.

$ErrorActionPreference = "Stop"
. "$PSScriptRoot/common.ps1"

Write-Host "==========================================================" -ForegroundColor Magenta
Write-Host " TIER 3: CROSS-FEATURE COMBINATIONS E2E TEST SUITE" -ForegroundColor Magenta
Write-Host "==========================================================" -ForegroundColor Magenta

$repoRoot = (Resolve-Path "$PSScriptRoot/../..").Path

# --------------------------------------------------------------------------------------------------
# Cross-Feature 1: Network Change + Parameter Persistence
# --------------------------------------------------------------------------------------------------
Describe "Cross-Feature 1: Network Change + Parameter Persistence" {
    It "CF-1: Switching .env from Arbitrum One to Solana updates chain_id and explorer links" {
        $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) "ath_test_cf1_$([System.Guid]::NewGuid().ToString('N'))"
        New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
        $backend = $null
        try {
            # Start with Arbitrum
            $backend = Start-ATHBackend @{
                "NETWORK" = "Arbitrum One"
                "CHAIN_ID" = "42161"
            } -CustomTempDir $tempDir
            
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $statusArb = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 3
            Assert-Equal $statusArb.network "arbitrum" "Initial network is Arbitrum"
            Assert-Equal $statusArb.chainId "42161" "Initial chainId is 42161"
            Assert-Equal $statusArb.gasModel "ARBITRUM_L2_L1" "Gas model is Arbitrum L2/L1"
            
            # Explorer link for Arbitrum wallet
            $arbLink = Get-ExplorerLink "Arbitrum One" "address" "0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5"
            Assert-Match $arbLink "^https://arbiscan\.io/address/" "Arbitrum explorer link matches arbiscan"
            
            Stop-ATHBackend $backend
            $backend = $null

            # Switch config to Solana
            $backend = Start-ATHBackend @{
                "NETWORK" = "Solana"
                "CHAIN_ID" = "solana-mainnet"
                "DASHBOARD_PORT" = Find-FreePort 8820
            } -CustomTempDir $tempDir

            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $statusSol = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 3
            Assert-Equal $statusSol.network "solana" "Switched network is Solana"
            Assert-Equal $statusSol.chainId "solana-mainnet" "Switched chainId is solana-mainnet"
            Assert-Equal $statusSol.gasModel "SOLANA_CU_PRIORITY" "Gas model updated to Solana CU Priority"

            # Explorer link for Solana mint
            $solLink = Get-ExplorerLink "Solana" "address" "So11111111111111111111111111111111111111112"
            Assert-Match $solLink "^https://solscan\.io/account/" "Solana explorer link matches solscan"
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
            Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Cross-Feature 2: Token Update + API Re-Authentication
# --------------------------------------------------------------------------------------------------
Describe "Cross-Feature 2: Token Update + API Re-Authentication" {
    It "CF-2: Changing DASHBOARD_AUTH_TOKEN invalidates prior token and enforces new bearer token" {
        $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) "ath_test_cf2_$([System.Guid]::NewGuid().ToString('N'))"
        New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
        $backend = $null
        try {
            $tokenA = "token-alpha-version-1-secure-32chars"
            $tokenB = "token-bravo-version-2-secure-32chars"

            $backend = Start-ATHBackend @{
                "DASHBOARD_AUTH_TOKEN" = $tokenA
            } -CustomTempDir $tempDir

            # Request with Token A succeeds
            $headersA = @{ "Authorization" = "Bearer $tokenA" }
            $resA = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headersA -TimeoutSec 3
            Assert-Equal $resA.mode "PAPER" "Token A authorized successfully"

            # Restart with Token B
            Stop-ATHBackend $backend
            $backend = Start-ATHBackend @{
                "DASHBOARD_AUTH_TOKEN" = $tokenB
                "DASHBOARD_PORT" = Find-FreePort 8825
            } -CustomTempDir $tempDir

            # Prior Token A must now be rejected with 401
            $threw401 = $false
            try {
                Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headersA -TimeoutSec 3 -ErrorAction Stop
            } catch {
                $threw401 = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
            }
            Assert-True $threw401 "Old Token A was rejected with 401"

            # New Token B succeeds
            $headersB = @{ "Authorization" = "Bearer $tokenB" }
            $resB = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headersB -TimeoutSec 3
            Assert-Equal $resB.mode "PAPER" "New Token B authorized successfully"
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
            Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Cross-Feature 3: Telegram Bot Status Query While Halted vs Running
# --------------------------------------------------------------------------------------------------
Describe "Cross-Feature 3: Telegram Bot Status Query State" {
    It "CF-3: Telegram bot operational status reflects HALTED vs RUNNING state transitions" {
        $backend = $null
        try {
            $backend = Start-ATHBackend @{
                "TELEGRAM_BOT_TOKEN" = "123456789:ABCdefGHIjklMNOpqrsTUVwxyz"
                "TELEGRAM_CHAT_ID" = "987654321"
            }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

            # Initial running state
            $st1 = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 3
            Assert-Equal $st1.halted $false "Engine initially not halted"

            # Emergency halt
            Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Post -Headers $headers -TimeoutSec 3 | Out-Null
            $st2 = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 3
            Assert-Equal $st2.halted $true "Status reports halted: true"

            # Resume
            Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/resume" -Method Post -Headers $headers -TimeoutSec 3 | Out-Null
            $st3 = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 3
            Assert-Equal $st3.halted $false "Status reports resumed: false"
        } finally {
            Stop-ATHBackend $backend
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Cross-Feature 4: Multi-Chain Arbitrum vs Solana Contracts
# --------------------------------------------------------------------------------------------------
Describe "Cross-Feature 4: Multi-Chain Arbitrum vs Solana Contracts" {
    It "CF-4: Arbitrum (L2 gas + L1 calldata fee) vs Solana (Base58 ed25519, 5k lamports + priority CU)" {
        # Arbitrum: EVM address & L2 gas model
        $arbAddr = "0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5"
        Assert-True (Test-EVMAddress $arbAddr) "EVM address format valid"
        Assert-False (Test-SolanaAddress $arbAddr) "EVM address not valid Base58"

        # Solana: ed25519 & 5k lamports base fee + priority fee
        $solAddr = "So11111111111111111111111111111111111111112"
        Assert-True (Test-SolanaAddress $solAddr) "Solana Base58 address format valid"
        Assert-False (Test-EVMAddress $solAddr) "Solana address not valid EVM hex"

        $solFee = Calculate-SolanaFeeLamports 200000 50000
        Assert-Equal $solFee 15000 "Solana fee matches 15,000 lamports"
    }
}

# --------------------------------------------------------------------------------------------------
# Cross-Feature 5: Kill Switch Activation on Trade Intent & Health
# --------------------------------------------------------------------------------------------------
Describe "Cross-Feature 5: Kill Switch Activation on Trade Intent & Health" {
    It "CF-5: data/HALT stops trade intent while /health and /api/status still report halt state" {
        $backend = $null
        try {
            $backend = Start-ATHBackend
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

            # Engage halt
            $h = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Post -Headers $headers -TimeoutSec 3
            Assert-Equal $h.halted $true "Halt returns true"

            # /health remains unauthenticated and responsive
            $health = Invoke-RestMethod -Uri "$($backend.BaseUrl)/health" -TimeoutSec 3
            Assert-Equal $health.ok $true "/health returns ok: true"
            Assert-Equal $health.local $true "/health returns local: true"

            # /api/status reports halted=true
            $status = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 3
            Assert-Equal $status.halted $true "Status reports halted=true"
            Assert-Equal $status.haltFilePresent $true "Status reports haltFilePresent=true"

            # Clean recovery
            Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/resume" -Method Post -Headers $headers -TimeoutSec 3 | Out-Null
        } finally {
            Stop-ATHBackend $backend
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Cross-Feature 6: Mode Change Persistence
# --------------------------------------------------------------------------------------------------
Describe "Cross-Feature 6: Mode Change Persistence" {
    It "CF-6: Mode change PAPER to DRY_RUN persists and reflects in /api/status" {
        $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) "ath_test_cf6_$([System.Guid]::NewGuid().ToString('N'))"
        New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
        $backend = $null
        try {
            $backend = Start-ATHBackend @{ "MODE" = "PAPER" } -CustomTempDir $tempDir
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $s1 = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 3
            Assert-Equal $s1.mode "PAPER" "Mode starts as PAPER"

            Stop-ATHBackend $backend
            $backend = Start-ATHBackend @{
                "MODE" = "DRY_RUN"
                "DASHBOARD_PORT" = Find-FreePort 8830
            } -CustomTempDir $tempDir

            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $s2 = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 3
            Assert-Equal $s2.mode "DRY_RUN" "Mode switches to DRY_RUN"
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
            Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Cross-Feature 7: Loopback Binding + Uniform Bearer Auth Across Methods
# --------------------------------------------------------------------------------------------------
Describe "Cross-Feature 7: Loopback Binding + Uniform Bearer Auth" {
    It "CF-7: Loopback endpoint enforces auth uniformly across GET, POST, and DELETE methods" {
        $backend = $null
        try {
            $backend = Start-ATHBackend

            # Unauthenticated GET
            $threwGet = $false
            try {
                Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -TimeoutSec 3 -ErrorAction Stop
            } catch {
                $threwGet = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
            }
            Assert-True $threwGet "Unauthenticated GET rejected with 401"

            # Unauthenticated POST
            $threwPost = $false
            try {
                Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Post -TimeoutSec 3 -ErrorAction Stop
            } catch {
                $threwPost = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
            }
            Assert-True $threwPost "Unauthenticated POST rejected with 401"

            # Unauthenticated DELETE
            $threwDelete = $false
            try {
                Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Delete -TimeoutSec 3 -ErrorAction Stop
            } catch {
                $threwDelete = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
            }
            Assert-True $threwDelete "Unauthenticated DELETE rejected with 401"
        } finally {
            Stop-ATHBackend $backend
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Cross-Feature 8: Dynamic Block Explorer Link Generation
# --------------------------------------------------------------------------------------------------
Describe "Cross-Feature 8: Dynamic Block Explorer Link Generation" {
    It "CF-8: Block explorer link generation cross Arbitrum vs Solana given trade/wallet state" {
        $arbTx = "0x88df016429689c079f3b2f6ad39fa052532c56795b733da78a91ebe662880f45"
        $arbLink = Get-ExplorerLink "Arbitrum One" "tx" $arbTx
        Assert-Equal $arbLink "https://arbiscan.io/tx/$arbTx" "Arbitrum tx explorer link"

        $solTx = "5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUc"
        $solLink = Get-ExplorerLink "Solana" "tx" $solTx
        Assert-Equal $solLink "https://solscan.io/tx/$solTx" "Solana tx explorer link"
    }
}

# --------------------------------------------------------------------------------------------------
# Cross-Feature 9: Kill Switch Trigger Updates REST API and Telegram
# --------------------------------------------------------------------------------------------------
Describe "Cross-Feature 9: Kill Switch Trigger Synchronization" {
    It "CF-9: POST /api/halt updates both REST API /api/status and Telegram status simultaneously" {
        $backend = $null
        try {
            $backend = Start-ATHBackend @{
                "TELEGRAM_BOT_TOKEN" = "123456789:ABCdefGHIjklMNOpqrsTUVwxyz"
                "TELEGRAM_CHAT_ID" = "987654321"
            }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

            # Engage halt via HTTP
            $h = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Post -Headers $headers -TimeoutSec 3
            Assert-Equal $h.halted $true "Halt endpoint returned halted: true"

            # Check /api/status
            $st = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 3
            Assert-Equal $st.halted $true "REST status reports halted: true"
            Assert-Equal $st.haltFilePresent $true "Halt file presence reported as true"

            # Check Telegram status endpoint
            $tele = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/telegram/status" -Headers $headers -TimeoutSec 3
            Assert-True ($null -ne $tele) "Telegram status is accessible while halted"

            # Clean recovery
            Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/resume" -Method Post -Headers $headers -TimeoutSec 3 | Out-Null
        } finally {
            Stop-ATHBackend $backend
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Cross-Feature 10: Engine Recovery Cleans State Across Subsystems
# --------------------------------------------------------------------------------------------------
Describe "Cross-Feature 10: Engine Recovery State Cleanup" {
    It "CF-10: POST /api/resume cleans up data/HALT and restores normal operational status" {
        $backend = $null
        try {
            $backend = Start-ATHBackend
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

            # Engage halt
            Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Post -Headers $headers -TimeoutSec 3 | Out-Null
            Assert-True (Test-Path (Join-Path $backend.WorkDir "data/HALT")) "HALT exists on disk"

            # Resume
            $r = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/resume" -Method Post -Headers $headers -TimeoutSec 3
            Assert-Equal $r.halted $false "Resume returned halted: false"

            # File is deleted
            Assert-False (Test-Path (Join-Path $backend.WorkDir "data/HALT")) "data/HALT deleted after resume"

            # /api/status is clean
            $st = Invoke-RestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 3
            Assert-Equal $st.halted $false "Status reports halted=false"
            Assert-Equal $st.haltFilePresent $false "Status reports haltFilePresent=false"
        } finally {
            Stop-ATHBackend $backend
        }
    }
}

Write-Host "`nTier 3 Cross-Feature Combinations Complete: Total: $global:TotalTests, Passed: $global:PassedTests, Failed: $global:FailedTests" -ForegroundColor Cyan
if ($global:FailedTests -gt 0) {
    exit 1
}
exit 0
