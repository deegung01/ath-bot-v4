# Tier 2: Boundary & Corner Cases E2E Test Suite
# Tests boundary conditions, malformed tokens, host normalization, Base58 edge cases, fee saturation, Jupiter quotes.
# Zero external dependencies.

$ErrorActionPreference = "Stop"
. "$PSScriptRoot/common.ps1"

Write-Host "==========================================================" -ForegroundColor Magenta
Write-Host " TIER 2: BOUNDARY & CORNER CASES E2E TEST SUITE" -ForegroundColor Magenta
Write-Host "==========================================================" -ForegroundColor Magenta

$repoRoot = (Resolve-Path "$PSScriptRoot/../..").Path

function Test-ATHConfigRejection {
    param(
        [string]$ConfigText,
        [string]$ExpectedErrorSubstr = ""
    )
    $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) "ath_test_bnd_$([System.Guid]::NewGuid().ToString('N'))"
    New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
    try {
        $envPath = Join-Path $tempDir ".env"
        Set-ATHUtf8Content -Path $envPath -Content $ConfigText
        $psi = New-Object System.Diagnostics.ProcessStartInfo
        $psi.FileName = Join-Path $repoRoot "ath_bot.exe"
        $psi.EnvironmentVariables["ATH_ENV_FILE"] = $envPath
        $psi.UseShellExecute = $false
        $psi.CreateNoWindow = $true
        $psi.RedirectStandardError = $true
        $p = [System.Diagnostics.Process]::Start($psi)
        if (-not $p.WaitForExit(3000)) {
            try { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue } catch {}
            return $false
        }
        $err = $p.StandardError.ReadToEnd()
        if ($p.ExitCode -eq 0) { return $false }
        if ($ExpectedErrorSubstr -and ($err -notlike "*$ExpectedErrorSubstr*")) { return $false }
        return $true
    } finally {
        Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue
    }
}

# --------------------------------------------------------------------------------------------------
# Domain 1: Auth Token Boundaries
# --------------------------------------------------------------------------------------------------
Describe "Boundary Domain 1: Auth Token Boundaries" {
    It "1.1: Empty auth token in .env causes startup refusal (ConfigError::MissingToken)" {
        $cfg = "# cfg`nMODE=PAPER`nDASHBOARD_HOST=127.0.0.1`nDASHBOARD_PORT=8801`nDASHBOARD_AUTH_TOKEN="
        $rejected = Test-ATHConfigRejection $cfg "DASHBOARD_AUTH_TOKEN rỗng"
        Assert-True $rejected "Startup must fail when token is empty"
    }

    It "1.2: Whitespace-only auth token in .env rejected" {
        $cfg = "# cfg`nMODE=PAPER`nDASHBOARD_HOST=127.0.0.1`nDASHBOARD_PORT=8801`nDASHBOARD_AUTH_TOKEN=   `t   "
        $rejected = Test-ATHConfigRejection $cfg "DASHBOARD_AUTH_TOKEN rỗng"
        Assert-True $rejected "Startup must fail when token is whitespace"
    }

    $backend = $null
    try {
        $backend = Start-ATHBackend @{ "RPC_URL_PRIMARY" = "" }

        It "1.3: Empty Bearer token in request header returns 401" {
            $threw = $false
            try {
                $headers = @{ "Authorization" = "Bearer " }
                Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10 -ErrorAction Stop
            } catch {
                $threw = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
            }
            Assert-True $threw "Empty Bearer token must return 401"
        }

        It "1.4: Bearer token with arbitrary whitespace returns 401" {
            $threw = $false
            try {
                $headers = @{ "Authorization" = "Bearer    " }
                Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10 -ErrorAction Stop
            } catch {
                $threw = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
            }
            Assert-True $threw "Whitespace Bearer token must return 401"
        }

        It "1.5: Oversized token (10,000 characters) returns 401 without buffer overflow or crash" {
            $threw = $false
            $hugeToken = "x" * 10000
            try {
                $headers = @{ "Authorization" = "Bearer $hugeToken" }
                Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10 -ErrorAction Stop
            } catch {
                $threw = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
            }
            Assert-True $threw "Oversized token must return 401"
            # Verify server is still alive
            $health = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/health" -TimeoutSec 10
            Assert-Equal $health.ok $true "Server remains alive after oversized token request"
        }

        It "1.6: Token with non-ASCII or control characters returns 401" {
            $threw = $false
            try {
                $headers = @{ "Authorization" = "Bearer 89d45798!@#`u{0000}invalid" }
                Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10 -ErrorAction Stop
            } catch {
                $threw = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
            }
            Assert-True $threw "Token with invalid characters must return 401"
        }
    } finally {
        Stop-ATHBackend $backend
    }
}

# --------------------------------------------------------------------------------------------------
# Domain 2: Host & Port Validation Boundaries
# --------------------------------------------------------------------------------------------------
Describe "Boundary Domain 2: Host & Port Validation Boundaries" {
    It "2.1: Host 0.0.0.0 startup failure" {
        $cfg = "# cfg`nMODE=PAPER`nDASHBOARD_HOST=0.0.0.0`nDASHBOARD_PORT=8802`nDASHBOARD_AUTH_TOKEN=test-token-valid-length-32-bytes!"
        Assert-True (Test-ATHConfigRejection $cfg "không phải loopback") "Host 0.0.0.0 must be rejected"
    }

    It "2.2: Host 192.168.1.1 startup failure" {
        $cfg = "# cfg`nMODE=PAPER`nDASHBOARD_HOST=192.168.1.1`nDASHBOARD_PORT=8802`nDASHBOARD_AUTH_TOKEN=test-token-valid-length-32-bytes!"
        Assert-True (Test-ATHConfigRejection $cfg "không phải loopback") "External host must be rejected"
    }

    It "2.3: Host normalization: LocalHost with mixed case and trailing space resolves to loopback" {
        $backend = $null
        try {
            $backend = Start-ATHBackend @{
                "DASHBOARD_HOST" = "  LocalHost  "
                "RPC_URL_PRIMARY" = ""
            }
            $health = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/health" -TimeoutSec 10
            Assert-Equal $health.ok $true "LocalHost binds to loopback successfully"
            Assert-Equal $health.local $true "LocalHost marked as local"
        } finally {
            Stop-ATHBackend $backend
        }
    }

    It "2.4: Port boundary: Port 0 rejected" {
        $cfg = "# cfg`nMODE=PAPER`nDASHBOARD_HOST=127.0.0.1`nDASHBOARD_PORT=0`nDASHBOARD_AUTH_TOKEN=test-token-valid-length-32-bytes!"
        Assert-True (Test-ATHConfigRejection $cfg "DASHBOARD_PORT") "Port 0 must be rejected"
    }

    It "2.5: Port boundary: Port 65536 rejected (overflow > u16)" {
        $cfg = "# cfg`nMODE=PAPER`nDASHBOARD_HOST=127.0.0.1`nDASHBOARD_PORT=65536`nDASHBOARD_AUTH_TOKEN=test-token-valid-length-32-bytes!"
        Assert-True (Test-ATHConfigRejection $cfg "DASHBOARD_PORT") "Port 65536 must be rejected"
    }
}

# --------------------------------------------------------------------------------------------------
# Domain 3: Operating Mode Boundaries
# --------------------------------------------------------------------------------------------------
Describe "Boundary Domain 3: Operating Mode Boundaries" {
    It "3.1: Invalid mode MODE='FAST' rejected during startup" {
        $cfg = "# cfg`nMODE=FAST`nDASHBOARD_HOST=127.0.0.1`nDASHBOARD_PORT=8803`nDASHBOARD_AUTH_TOKEN=test-token-valid-length-32-bytes!"
        Assert-True (Test-ATHConfigRejection $cfg "MODE") "Invalid mode FAST must be rejected"
    }

    It "3.2: Empty mode MODE='' safely defaults to DRY_RUN" {
        $backend = $null
        try {
            $backend = Start-ATHBackend @{
                "MODE" = ""
                "RPC_URL_PRIMARY" = ""
            }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $status = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $status.mode "DRY_RUN" "Empty mode safely defaults to DRY_RUN"
        } finally {
            Stop-ATHBackend $backend
        }
    }

    It "3.3: MODE='DRY_RUN' accepted and verified" {
        $backend = $null
        try {
            $backend = Start-ATHBackend @{
                "MODE" = "DRY_RUN"
                "RPC_URL_PRIMARY" = ""
            }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $status = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $status.mode "DRY_RUN" "Status reports DRY_RUN mode"
        } finally {
            Stop-ATHBackend $backend
        }
    }

    It "3.4: MODE='LIVE' accepted and verified" {
        $backend = $null
        try {
            $backend = Start-ATHBackend @{
                "MODE" = "LIVE"
                "RPC_URL_PRIMARY" = ""
            }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $status = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $status.mode "LIVE" "Status reports LIVE mode"
        } finally {
            Stop-ATHBackend $backend
        }
    }

    It "3.5: MODE='PAPER' accepted and verified" {
        $backend = $null
        try {
            $backend = Start-ATHBackend @{
                "MODE" = "PAPER"
                "RPC_URL_PRIMARY" = ""
            }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $status = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $status.mode "PAPER" "Status reports PAPER mode"
        } finally {
            Stop-ATHBackend $backend
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Domain 4: Address & Key Validation Boundaries
# --------------------------------------------------------------------------------------------------
Describe "Boundary Domain 4: Address & Key Validation Boundaries" {
    It "4.1: Solana address containing forbidden Base58 character '0' (zero) rejected" {
        $addrWithZero = "So11111111111111111111111111111111111111110"
        Assert-False (Test-SolanaAddress $addrWithZero) "Solana address containing '0' must be rejected"
    }

    It "4.2: Solana address containing forbidden Base58 character 'O' (capital o) rejected" {
        $addrWithCapO = "So1111111111111111111111111111111111111111O"
        Assert-False (Test-SolanaAddress $addrWithCapO) "Solana address containing 'O' must be rejected"
    }

    It "4.3: Solana address containing forbidden Base58 character 'I' (capital i) rejected" {
        $addrWithCapI = "So1111111111111111111111111111111111111111I"
        Assert-False (Test-SolanaAddress $addrWithCapI) "Solana address containing 'I' must be rejected"
    }

    It "4.4: Solana address containing forbidden Base58 character 'l' (lowercase L) rejected" {
        $addrWithLowerL = "So1111111111111111111111111111111111111111l"
        Assert-False (Test-SolanaAddress $addrWithLowerL) "Solana address containing 'l' must be rejected"
    }

    It "4.5: EVM 0x address rejected by Solana validator" {
        $evmAddr = "0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5"
        Assert-False (Test-SolanaAddress $evmAddr) "EVM 0x address must be rejected by Solana validator"
    }

    It "4.6: Solana Base58 address rejected by EVM validator" {
        $solAddr = "So11111111111111111111111111111111111111112"
        Assert-False (Test-EVMAddress $solAddr) "Solana address must be rejected by EVM validator"
    }
}

# --------------------------------------------------------------------------------------------------
# Domain 5: Solana Fee Calculation Boundaries
# --------------------------------------------------------------------------------------------------
Describe "Boundary Domain 5: Solana Fee Calculation Boundaries" {
    It "5.1: Compute units = 0, priority fee = 0 returns exactly 5,000 lamports base fee" {
        $fee = Calculate-SolanaFeeLamports 0 0
        Assert-Equal $fee 5000 "Zero CU/priority returns 5,000 lamports base fee"
    }

    It "5.2: Compute units = 200,000, priority = 50,000 micro-lamports returns 15,000 lamports" {
        $fee = Calculate-SolanaFeeLamports 200000 50000
        Assert-Equal $fee 15000 "Standard swap fee is 15,000 lamports"
    }

    It "5.3: High compute units (1,400,000) and priority fee (1,000,000) returns 1,405,000 lamports without overflow" {
        # 5,000 + (1,400,000 * 1,000,000 / 1,000,000) = 5,000 + 1,400,000 = 1,405,000 lamports
        $fee = Calculate-SolanaFeeLamports 1400000 1000000
        Assert-Equal $fee 1405000 "High priority fee calculation returns 1,405,000 lamports"
    }

    It "5.4: Zero sol_usd price conversion returns $0.00 USD fee" {
        $feeUsd = Convert-SolanaFeeToUsd 15000 0.0
        Assert-Equal $feeUsd 0.0 "Zero price converts to $0.00"
    }

    It "5.5: Standard conversion at $180/SOL produces exact floating point value" {
        $feeUsd = Convert-SolanaFeeToUsd 5000 180.0
        # 5000 / 1e9 * 180 = 0.000005 * 180 = 0.0009
        $rounded = [Math]::Round($feeUsd, 4)
        Assert-Equal $rounded 0.0009 "Base fee at $180/SOL is $0.0009"
    }
}

# --------------------------------------------------------------------------------------------------
# Domain 6: Solana / Jupiter Quote Simulation Boundaries (Genuine SUT Verification)
# --------------------------------------------------------------------------------------------------
Describe "Boundary Domain 6: Solana / Jupiter Quote Simulation Boundaries" {
    $backend = $null
    try {
        $backend = Start-ATHBackend @{
            "NETWORK" = "Solana"
            "CHAIN_ID" = "solana-mainnet"
            "WALLET_ADDRESS" = "So11111111111111111111111111111111111111112"
            "RPC_URL_PRIMARY" = ""
        }
        $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
        $market = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/market" -Headers $headers -TimeoutSec 10

        It "6.1: Real backend GET /api/market returns Jupiter v6 route with valid Solana mint contracts" {
            Assert-True ($null -ne $market.solanaRoute) "solanaRoute present in market payload"
            Assert-Equal $market.solanaRoute.dex "JUPITER_V6" "dex is JUPITER_V6"
            $solMint = "So11111111111111111111111111111111111111112"
            Assert-Equal $market.solanaRoute.quote.inputMint $solMint "inputMint matches SOL_MINT"
            $usdcMint = "EPjFWdd5AufqSSqeM2qN1xzybapC8G4wEGGkZwyTDt1v"
            Assert-Equal $market.solanaRoute.quote.outputMint $usdcMint "outputMint matches USDC_MINT"
        }

        It "6.2: Real backend Jupiter quote simulation calculation produces valid amounts and slippage threshold" {
            $quote = $market.solanaRoute.quote
            Assert-Equal $quote.inAmount 1000000000 "Standard 1 SOL input (1,000,000,000 lamports)"
            Assert-True ($quote.outAmount -gt 0) "outAmount is greater than zero"
            Assert-True ($quote.otherAmountThreshold -gt 0) "otherAmountThreshold is greater than zero"
            Assert-True ($quote.otherAmountThreshold -le $quote.outAmount) "otherAmountThreshold is less than or equal to outAmount"
            Assert-Equal $quote.swapMode "ExactIn" "Swap mode is ExactIn"
        }

        It "6.3: Real backend Solana fee model calculation (5,000 lamports base + 200,000 CU priority)" {
            $fee = $market.solanaRoute.fee
            Assert-Equal $fee.baseFeeLamports 5000 "baseFeeLamports is strictly 5,000"
            Assert-Equal $fee.computeUnits 200000 "computeUnits is 200,000"
            Assert-Equal $fee.priorityFeeMicroLamports 50000 "priorityFeeMicroLamports defaults to 50,000"
            Assert-Equal $fee.totalFeeLamports 15000 "totalFeeLamports calculation is 15,000 lamports"
        }

        It "6.4: Real backend Solana fee USD conversion delivered" {
            $fee = $market.solanaRoute.fee
            Assert-True ($null -ne $fee.totalFeeUsd) "totalFeeUsd is delivered"
            Assert-True ($fee.totalFeeUsd -gt 0) "totalFeeUsd is positive"
        }

        It "6.5: Real backend Jupiter route plan step validation" {
            $plan = $market.solanaRoute.quote.routePlan
            Assert-True ($plan.Count -ge 1) "Route plan contains at least 1 route step"
            Assert-Equal $plan[0].dex "Raydium CLMM" "Primary step routed through Raydium CLMM"
            Assert-Equal $plan[0].percent 100 "Route allocation is 100%"
        }
    } finally {
        if ($backend) { Stop-ATHBackend $backend }
    }
}

# --------------------------------------------------------------------------------------------------
# Domain 7: Telegram Edge Cases (Genuine SUT Verification)
# --------------------------------------------------------------------------------------------------
Describe "Boundary Domain 7: Telegram Edge Cases" {
    It "7.1: Unconfigured Telegram credentials report disabled in /api/telegram/status" {
        $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) "ath_test_tele_edge1_$([System.Guid]::NewGuid().ToString('N'))"
        New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
        $backend = $null
        try {
            $backend = Start-ATHBackend @{
                "TELEGRAM_BOT_TOKEN" = ""
                "TELEGRAM_CHAT_ID" = ""
            } -CustomTempDir $tempDir

            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $tele = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/telegram/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $tele.enabled $false "Telegram enabled is false when credentials are empty"
            Assert-True ($null -eq $tele.chatId) "Telegram chatId is null"
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
            Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue
        }
    }

    It "7.2: Whitespace in TELEGRAM_CHAT_ID is normalized and trimmed by backend" {
        $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) "ath_test_tele_edge2_$([System.Guid]::NewGuid().ToString('N'))"
        New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
        $backend = $null
        try {
            $backend = Start-ATHBackend @{
                "TELEGRAM_BOT_TOKEN" = "123456789:ABCdefGHIjklMNOpqrsTUVwxyz"
                "TELEGRAM_CHAT_ID" = "   987654321   "
            } -CustomTempDir $tempDir

            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $tele = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/telegram/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $tele.chatId "987654321" "Chat ID trimmed cleanly without whitespace"
            Assert-Equal $tele.enabled $true "Telegram is enabled"
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
            Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue
        }
    }

    It "7.3: Telegram status endpoint remains responsive and operational when bot is halted" {
        $backend = $null
        try {
            $backend = Start-ATHBackend @{
                "TELEGRAM_BOT_TOKEN" = "123456789:ABCdefGHIjklMNOpqrsTUVwxyz"
                "TELEGRAM_CHAT_ID" = "987654321"
            }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

            # Engage halt
            $h = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Post -Headers $headers -TimeoutSec 10
            Assert-Equal $h.halted $true "Halt engaged"

            # Query telegram status while halted
            $tele = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/telegram/status" -Headers $headers -TimeoutSec 10
            Assert-True ($null -ne $tele) "Telegram status is accessible while halted"
            Assert-Equal $tele.chatId "987654321" "ChatId preserved during halt"

            # Clean resume
            Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/resume" -Method Post -Headers $headers -TimeoutSec 10 | Out-Null
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
        }
    }

    It "7.4: Rapid querying rate: 10 successive rapid queries to /api/telegram/status succeed without deadlocks" {
        $backend = $null
        try {
            $backend = Start-ATHBackend @{
                "TELEGRAM_BOT_TOKEN" = "123456789:ABCdefGHIjklMNOpqrsTUVwxyz"
                "TELEGRAM_CHAT_ID" = "987654321"
            }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

            for ($i = 0; $i -lt 10; $i++) {
                $tele = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/telegram/status" -Headers $headers -TimeoutSec 10
                Assert-Equal $tele.chatId "987654321" "Successive call $i returned valid status"
            }
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
        }
    }

    It "7.5: Unauthenticated access to /api/telegram/status is strictly rejected with 401 Unauthorized" {
        $backend = $null
        try {
            $backend = Start-ATHBackend
            $threw401 = $false
            try {
                Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/telegram/status" -TimeoutSec 10 -ErrorAction Stop
            } catch {
                $threw401 = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
            }
            Assert-True $threw401 "Unauthenticated GET /api/telegram/status must return 401"
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Domain 8: Emergency Kill-Switch Boundaries
# --------------------------------------------------------------------------------------------------
Describe "Boundary Domain 8: Emergency Kill-Switch Boundaries" {
    It "8.1: Malformed KILL_SWITCH='1' or 'yes' rejected during config load" {
        $cfg1 = "# cfg`nMODE=PAPER`nDASHBOARD_HOST=127.0.0.1`nDASHBOARD_PORT=8804`nDASHBOARD_AUTH_TOKEN=test-token-valid-length-32-bytes!`nKILL_SWITCH=1"
        $cfg2 = "# cfg`nMODE=PAPER`nDASHBOARD_HOST=127.0.0.1`nDASHBOARD_PORT=8804`nDASHBOARD_AUTH_TOKEN=test-token-valid-length-32-bytes!`nKILL_SWITCH=yes"
        Assert-True (Test-ATHConfigRejection $cfg1 "KILL_SWITCH") "KILL_SWITCH=1 must be rejected"
        Assert-True (Test-ATHConfigRejection $cfg2 "KILL_SWITCH") "KILL_SWITCH=yes must be rejected"
    }

    It "8.2: KILL_SWITCH='true' in .env halts system permanently and cannot be un-halted by POST /api/resume" {
        $backend = $null
        try {
            $backend = Start-ATHBackend @{
                "KILL_SWITCH" = "true"
                "RPC_URL_PRIMARY" = ""
            }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $status1 = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $status1.halted $true "System halted when KILL_SWITCH=true"

            # Attempt resume
            $resumeRes = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/resume" -Method Post -Headers $headers -TimeoutSec 10
            Assert-Equal $resumeRes.halted $true "System remains halted because KILL_SWITCH=true in .env"
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
        }
    }

    It "8.3: HALT file creation in nested path handles gracefully without UTF-8 BOM" {
        $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) "ath_test_halt_nest_$([System.Guid]::NewGuid().ToString('N'))"
        New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
        try {
            $haltPath = Join-Path $tempDir "nested/sub/HALT"
            # Use Set-ATHUtf8Content: UTF-8 without 3-byte BOM
            Set-ATHUtf8Content -Path $haltPath -Content "HALT TRIGGERED"
            Assert-True (Test-Path $haltPath) "Nested HALT file created"
            
            # Verify file does not have 3-byte UTF-8 BOM (0xEF, 0xBB, 0xBF)
            $bytes = [System.IO.File]::ReadAllBytes($haltPath)
            $hasBom = ($bytes.Length -ge 3 -and $bytes[0] -eq 0xEF -and $bytes[1] -eq 0xBB -and $bytes[2] -eq 0xBF)
            Assert-False $hasBom "HALT file must strictly NOT contain a UTF-8 BOM"

            Remove-Item -Path $haltPath -Force
            Assert-False (Test-Path $haltPath) "Nested HALT file deleted"
        } finally {
            Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue
        }
    }

    It "8.4: Rapid halt/resume toggle cycles (10 iterations) maintain consistency" {
        $backend = $null
        try {
            $backend = Start-ATHBackend @{ "RPC_URL_PRIMARY" = "" }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

            for ($i = 0; $i -lt 10; $i++) {
                $h = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Post -Headers $headers -TimeoutSec 10
                Assert-Equal $h.halted $true "Halt cycle $i succeeds"
                $r = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/resume" -Method Post -Headers $headers -TimeoutSec 10
                Assert-Equal $r.halted $false "Resume cycle $i succeeds"
            }
            # Verify final state on disk is clean
            $haltFile = Join-Path $backend.WorkDir "data/HALT"
            Assert-False (Test-Path $haltFile) "data/HALT is clean after 10 cycles"
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
        }
    }

    It "8.5: DELETE /api/halt behaves identically to POST /api/resume" {
        $backend = $null
        try {
            $backend = Start-ATHBackend @{ "RPC_URL_PRIMARY" = "" }
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }

            # Halt first
            Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Post -Headers $headers -TimeoutSec 10 | Out-Null
            Assert-True (Test-Path (Join-Path $backend.WorkDir "data/HALT")) "HALT exists"

            # Resume via DELETE /api/halt
            $delRes = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Delete -Headers $headers -TimeoutSec 10
            Assert-Equal $delRes.halted $false "DELETE /api/halt resumes engine"
            Assert-False (Test-Path (Join-Path $backend.WorkDir "data/HALT")) "HALT removed via DELETE"
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
        }
    }
}

Write-Host "`nTier 2 Boundary & Corner Cases Complete: Total: $global:TotalTests, Passed: $global:PassedTests, Failed: $global:FailedTests" -ForegroundColor Cyan
if ($global:FailedTests -gt 0) {
    exit 1
}
exit 0
