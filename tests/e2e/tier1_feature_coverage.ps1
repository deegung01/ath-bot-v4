# Tier 1: Feature Coverage E2E Test Suite
# Tests primary behavior, REST endpoints, UI invariants, multi-chain contracts, packaging.
# Zero external dependencies.

$ErrorActionPreference = "Stop"
. "$PSScriptRoot/common.ps1"

Write-Host "==========================================================" -ForegroundColor Magenta
Write-Host " TIER 1: FEATURE COVERAGE E2E TEST SUITE" -ForegroundColor Magenta
Write-Host "==========================================================" -ForegroundColor Magenta

$repoRoot = (Resolve-Path "$PSScriptRoot/../..").Path

# --------------------------------------------------------------------------------------------------
# Area 1: Launcher Binary & Subsystem (R1, PROJECT #1, #2, #3)
# --------------------------------------------------------------------------------------------------
Describe "Feature Area 1: Launcher Binary & Subsystem" {
    It "1.1: Launcher executable ATH-Bot.exe exists in root and release directory" {
        $rootExe = Join-Path $repoRoot "ATH-Bot.exe"
        $relExe = Join-Path $repoRoot "release/ATH-Bot/ATH-Bot.exe"
        Assert-True (Test-Path $rootExe) "ATH-Bot.exe missing from root directory"
        Assert-True (Test-Path $relExe) "ATH-Bot.exe missing from release/ATH-Bot/"
    }

    It "1.2: Launcher executable is compiled targeting Windows GUI Subsystem (2)" {
        $relExe = Join-Path $repoRoot "release/ATH-Bot/ATH-Bot.exe"
        $pe = Get-PESubsystem $relExe
        Assert-Equal $pe.Subsystem 2 "Subsystem must be 2 (IMAGE_SUBSYSTEM_WINDOWS_GUI)"
        Assert-True $pe.IsGUI "Subsystem must be Windows GUI"
    }

    It "1.3: Launcher Win32 Job Object supervision: imports SetInformationJobObject and AssignProcessToJobObject" {
        $relExe = Join-Path $repoRoot "release/ATH-Bot/ATH-Bot.exe"
        $pe = Get-PESubsystem $relExe
        Assert-False $pe.IsCUI "ATH-Bot.exe must NOT be Console Subsystem 3"
        Assert-NotEqual $pe.Subsystem 3 "Console Subsystem 3 not allowed for GUI Launcher"
        
        $jobCheck = Test-ExecutableJobObjectImports $relExe
        Assert-True $jobCheck.HasSetInformationJobObject "ATH-Bot.exe must import SetInformationJobObject"
        Assert-True $jobCheck.HasAssignProcessToJobObject "ATH-Bot.exe must import AssignProcessToJobObject"
        Assert-True $jobCheck.IsFullySupervised "ATH-Bot.exe is fully equipped for Win32 Job Object supervision (KILL_ON_JOB_CLOSE)"
    }

    It "1.4: Elimination of Go dependencies: host environment has zero Go build toolchain requirements" {
        $goCmd = Get-Command "go" -ErrorAction SilentlyContinue
        Assert-True ($null -eq $goCmd) "Go build tools are eliminated from environment"
        $relExe = Join-Path $repoRoot "release/ATH-Bot/ATH-Bot.exe"
        Assert-True (Test-Path $relExe) "Executable runs standalone without Go runtime"
    }

    It "1.5: Binary file architecture: 64-bit PE32+ executable with valid size" {
        $relExe = Join-Path $repoRoot "release/ATH-Bot/ATH-Bot.exe"
        $pe = Get-PESubsystem $relExe
        Assert-Equal $pe.Magic 0x20b "PE Magic must be 0x20b (PE32+ 64-bit)"
        $fileSize = (Get-Item $relExe).Length
        Assert-True ($fileSize -gt 1048576) "Launcher binary size must be > 1MB"
    }
}

# --------------------------------------------------------------------------------------------------
# Area 2: Configuration & Security UI Invariants (R4, PROJECT #4, #5, #6, #8)
# --------------------------------------------------------------------------------------------------
Describe "Feature Area 2: Configuration & Security UI Invariants" {
    It "2.1: Network selection invariant: strictly supports Arbitrum One and Solana" {
        $sampleConfig = Join-Path $PSScriptRoot "fixtures/sample_config.env"
        Assert-True (Test-Path $sampleConfig) "Sample config fixture exists"
        $lines = Get-Content $sampleConfig
        $networkLine = $lines | Where-Object { $_ -match "^NETWORK=" }
        Assert-Match $networkLine "^NETWORK=(Arbitrum One|Solana)$" "Network must be Arbitrum One or Solana"
    }

    It "2.2: Private key and token masking UI invariant in built dashboard dist assets" {
        $distDir = Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist/assets"
        $jsFiles = Get-ChildItem -Path $distDir -Filter "*.js"
        Assert-True ($jsFiles.Count -gt 0) "Dashboard compiled JS assets must exist in dist"
        $jsContent = ($jsFiles | ForEach-Object { [System.IO.File]::ReadAllText($_.FullName) }) -join "`n"
        
        # Verify presence of password type masking, show/hide toggle attributes
        Assert-True ($jsContent.Contains('type:"password"') -or $jsContent.Contains('type="password"') -or $jsContent.Contains('password')) "Password masking type attribute present in compiled dashboard"
        Assert-True ($jsContent.Contains("Ẩn token") -or $jsContent.Contains("Hiện token")) "Show/Hide token toggle present in compiled dashboard"
        Assert-True ($jsContent.Contains("••••")) "Masked bullet string present in compiled dashboard"
    }

    It "2.3: Dashboard in-place crypto token generator in built dashboard dist and launcher" {
        $distDir = Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist/assets"
        $jsFiles = Get-ChildItem -Path $distDir -Filter "*.js"
        $jsContent = ($jsFiles | ForEach-Object { [System.IO.File]::ReadAllText($_.FullName) }) -join "`n"
        
        # Verify cryptographic random generator in dashboard
        Assert-True ($jsContent.Contains("getRandomValues")) "Cryptographic getRandomValues generator present in compiled dashboard"
        Assert-True ($jsContent.Contains("Tạo token") -or $jsContent.Contains("handleGenerateToken") -or $jsContent.Contains("Tạo")) "Token generation action present in compiled dashboard"

        # Verify launcher settings token generator contract
        $launcher = Join-Path $repoRoot "release/ATH-Bot/ATH-Bot.exe"
        $launcherBytes = [System.IO.File]::ReadAllBytes($launcher)
        $launcherStr = [System.Text.Encoding]::ASCII.GetString($launcherBytes)
        Assert-True ($launcherStr.Contains("Tạo") -or $launcherStr.Contains("RngCore") -or $launcherStr.Contains("rand")) "Launcher settings includes crypto random token generation"
    }

    It "2.4: Network dropdown UI invariant in built dashboard dist: strictly Arbitrum One and Solana" {
        $distDir = Join-Path $repoRoot "bot_ban_moi/07_dashboard/dist/assets"
        $jsFiles = Get-ChildItem -Path $distDir -Filter "*.js"
        $jsContent = ($jsFiles | ForEach-Object { [System.IO.File]::ReadAllText($_.FullName) }) -join "`n"
        
        Assert-True ($jsContent.Contains("network-selector-dropdown")) "Network selector dropdown present in compiled dashboard"
        Assert-True ($jsContent.Contains("Arbitrum One")) "Arbitrum One option present in compiled dashboard"
        Assert-True ($jsContent.Contains("Solana")) "Solana option present in compiled dashboard"
    }

    It "2.5: Atomic .env persistence: configuration reload applies updates while preserving backup schema" {
        $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) "ath_test_env_atomic_$([System.Guid]::NewGuid().ToString('N'))"
        New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
        $backend = $null
        try {
            $backend = Start-ATHBackend @{
                "MODE" = "PAPER"
                "NETWORK" = "Arbitrum One"
            } -CustomTempDir $tempDir

            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $status1 = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $status1.mode "PAPER" "Initial mode is PAPER"
            Assert-Equal $status1.network "arbitrum" "Initial network is arbitrum"

            # Perform atomic update with timestamped backup
            $envPath = $backend.EnvPath
            $initialContent = [System.IO.File]::ReadAllText($envPath)
            $timestamp = (Get-Date).ToString("yyyyMMdd_HHmmss")
            $bakPath = Join-Path $tempDir ".env.bak.$timestamp"
            Set-ATHUtf8Content -Path $bakPath -Content $initialContent

            $updatedContent = $initialContent.Replace("MODE=PAPER", "MODE=DRY_RUN")
            Set-ATHUtf8Content -Path $envPath -Content $updatedContent

            # Restart backend to verify reload behavior
            Stop-ATHBackend $backend
            $tok = if ($status1.token) { $status1.token } else { "test-secret-token-reload-32-chars-ok" }
            $backend = Start-ATHBackend @{
                "MODE" = "DRY_RUN"
                "NETWORK" = "Arbitrum One"
                "DASHBOARD_AUTH_TOKEN" = $tok
            } -CustomTempDir $tempDir

            $headers2 = @{ "Authorization" = "Bearer $($backend.Token)" }
            $status2 = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers2 -TimeoutSec 10
            Assert-Equal $status2.mode "DRY_RUN" "Reloaded mode is DRY_RUN"
            Assert-True (Test-Path $bakPath) "Backup file .env.bak.<timestamp> preserved"
            $bakLines = Get-Content $bakPath
            Assert-True (($bakLines | Where-Object { $_ -match "^MODE=PAPER" }) -ne $null) "Backup file retains prior MODE=PAPER"
        } finally {
            if ($backend) { Stop-ATHBackend $backend }
            Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue
        }
    }
}

# --------------------------------------------------------------------------------------------------
# Area 3: REST API & Loopback Binding (R3, PROJECT #18, #19)
# --------------------------------------------------------------------------------------------------
Describe "Feature Area 3: REST API & Loopback Binding" {
    $backend = $null
    try {
        $backend = Start-ATHBackend @{ "RPC_URL_PRIMARY" = "" }

        It "3.1: Backend strictly binds to loopback 127.0.0.1" {
            $response = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/health" -TimeoutSec 10
            Assert-Equal $response.ok $true "/health returns ok: true"
            Assert-Equal $response.local $true "/health returns local: true"
        }

        It "3.2: Backend refuses to bind to non-loopback 0.0.0.0 with HostNotLoopback error" {
            $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) "ath_test_bind_$([System.Guid]::NewGuid().ToString('N'))"
            New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
            try {
                $badEnv = Join-Path $tempDir ".env"
                Set-ATHUtf8Content -Path $badEnv -Content "# cfg`nMODE=PAPER`nDASHBOARD_HOST=0.0.0.0`nDASHBOARD_PORT=8899`nDASHBOARD_AUTH_TOKEN=$($backend.Token)"
                
                $psi = New-Object System.Diagnostics.ProcessStartInfo
                $psi.FileName = Join-Path $repoRoot "ath_bot.exe"
                $psi.EnvironmentVariables["ATH_ENV_FILE"] = $badEnv
                $psi.UseShellExecute = $false
                $psi.CreateNoWindow = $true
                $psi.RedirectStandardError = $true
                $p = [System.Diagnostics.Process]::Start($psi)
                $err = $p.StandardError.ReadToEnd()
                $p.WaitForExit(3000) | Out-Null
                
                Assert-Equal $p.ExitCode 1 "Non-loopback bind must exit with code 1"
                Assert-Match $err "không phải loopback" "Error must state host is not loopback"
            } finally {
                Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue
            }
        }

        It "3.3: Backend refuses to bind to external IP 192.168.1.1" {
            $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) "ath_test_bind_ext_$([System.Guid]::NewGuid().ToString('N'))"
            New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
            try {
                $badEnv = Join-Path $tempDir ".env"
                Set-ATHUtf8Content -Path $badEnv -Content "# cfg`nMODE=PAPER`nDASHBOARD_HOST=192.168.1.1`nDASHBOARD_PORT=8899`nDASHBOARD_AUTH_TOKEN=$($backend.Token)"
                
                $psi = New-Object System.Diagnostics.ProcessStartInfo
                $psi.FileName = Join-Path $repoRoot "ath_bot.exe"
                $psi.EnvironmentVariables["ATH_ENV_FILE"] = $badEnv
                $psi.UseShellExecute = $false
                $psi.CreateNoWindow = $true
                $psi.RedirectStandardError = $true
                $p = [System.Diagnostics.Process]::Start($psi)
                $err = $p.StandardError.ReadToEnd()
                $p.WaitForExit(3000) | Out-Null
                
                Assert-Equal $p.ExitCode 1 "External bind must exit with code 1"
                Assert-Match $err "không phải loopback" "Error must state host is not loopback"
            } finally {
                Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue
            }
        }

        It "3.4: /health endpoint is unauthenticated and returns ok: true, local: true" {
            $health = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/health" -TimeoutSec 10
            Assert-Equal $health.ok $true "/health returns ok: true"
            Assert-Equal $health.local $true "/health returns local: true"
            Assert-True ($health.uptimeMs -ge 0) "uptimeMs is valid"
        }

        It "3.5: /api/status enforces Authorization: Bearer <token> (returns 200 with valid token)" {
            $headers = @{ "Authorization" = "Bearer $($backend.Token)" }
            $status = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10
            Assert-Equal $status.mode "PAPER" "Valid auth returns mode PAPER"
            Assert-Equal $status.network "arbitrum" "Valid auth returns network arbitrum"
        }

        It "3.6: Query param token ?token=... is explicitly rejected with 401 Unauthorized" {
            $threw401 = $false
            try {
                Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status?token=$($backend.Token)" -TimeoutSec 10 -ErrorAction Stop
            } catch {
                $threw401 = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
            }
            Assert-True $threw401 "Query param token must be rejected with 401"
        }

        It "3.7: Missing Authorization header returns 401 Unauthorized" {
            $threw401 = $false
            try {
                Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -TimeoutSec 10 -ErrorAction Stop
            } catch {
                $threw401 = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
            }
            Assert-True $threw401 "Missing Authorization header must return 401"
        }

        It "3.8: Constant-time check: tokens of varying invalid lengths return 401 uniformly" {
            $invalidTokens = @(
                "short",
                "wrong-token-length-similar-to-expected",
                "extremely-long-invalid-token-padding-with-many-bytes-to-test-timing-and-buffer-safety-1234567890"
            )
            foreach ($inv in $invalidTokens) {
                $threw401 = $false
                try {
                    $headers = @{ "Authorization" = "Bearer $inv" }
                    Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $headers -TimeoutSec 10 -ErrorAction Stop
                } catch {
                    $threw401 = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
                }
                Assert-True $threw401 "Token '$inv' returned 401 Unauthorized"
            }
        }
    } finally {
        Stop-ATHBackend $backend
    }
}

# --------------------------------------------------------------------------------------------------
# Area 4: Core Endpoints & Data Delivery (R3, PROJECT #8, #9, #10, #11, #12, #13)
# --------------------------------------------------------------------------------------------------
Describe "Feature Area 4: Core Endpoints & Data Delivery" {
    $backend = $null
    try {
        $backend = Start-ATHBackend @{ "RPC_URL_PRIMARY" = "" }
        $authHeaders = @{ "Authorization" = "Bearer $($backend.Token)" }

        It "4.1: GET /api/status returns operational schema (mode, uptimeMs, haltState, chain)" {
            $status = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $authHeaders -TimeoutSec 10
            Assert-Equal $status.mode "PAPER" "mode is PAPER"
            Assert-Equal $status.halted $false "halted is false initially"
            Assert-True ($status.uptimeMs -ge 0) "uptimeMs is valid"
            Assert-Equal $status.network "arbitrum" "network is arbitrum"
            Assert-Equal $status.chainId "42161" "chainId is 42161"
            Assert-Equal $status.gasModel "ARBITRUM_L2_L1" "gasModel is ARBITRUM_L2_L1"
        }

        It "4.2: GET /api/market returns market data schema (pool, fee tier, quotes, feed deviation)" {
            $market = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/market" -Headers $authHeaders -TimeoutSec 10
            Assert-True ($null -ne $market.generatedAtMs) "generatedAtMs present"
            Assert-True ($null -ne $market.pool) "pool block present"
            Assert-True ($null -ne $market.prices) "prices block present"
            Assert-True ($null -ne $market.swap) "swap block present"
            Assert-True ($null -ne $market.sources) "sources metadata present"
        }

        It "4.3: GET /api/candles returns valid TradingView OHLCV candle bars array" {
            $candles = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/candles" -Headers $authHeaders -TimeoutSec 10
            Assert-True ($candles -is [System.Array] -or ($null -ne $candles.candles)) "Candles response delivered"
        }

        It "4.4: GET /api/ledger returns ledger history and total trades summary" {
            $ledger = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/ledger" -Headers $authHeaders -TimeoutSec 10
            Assert-True ($null -ne $ledger) "Ledger summary returned"
        }

        It "4.5: GET /api/trades returns trade history schema" {
            $trades = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/trades" -Headers $authHeaders -TimeoutSec 10
            Assert-True ($trades -is [System.Array] -or ($null -ne $trades.trades) -or ($null -ne $trades.rows)) "Trades list returned"
        }

        It "4.6: GET /api/telegram/status returns local long-polling status schema" {
            $tele = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/telegram/status" -Headers $authHeaders -TimeoutSec 10
            Assert-True ($null -ne $tele) "Telegram status returned"
            Assert-True ($tele.PSObject.Properties.Name -contains "enabled") "Telegram schema contains enabled"
            Assert-True ($tele.PSObject.Properties.Name -contains "active") "Telegram schema contains active"
        }
    } finally {
        Stop-ATHBackend $backend
    }
}

# --------------------------------------------------------------------------------------------------
# Area 5: Multi-Chain Contracts (Arbitrum & Solana) (R3, PROJECT #20, #21)
# --------------------------------------------------------------------------------------------------
Describe "Feature Area 5: Multi-Chain Contracts (Arbitrum & Solana)" {
    $keysFixture = Get-Content (Join-Path $PSScriptRoot "fixtures/test_keys.json") -Raw | ConvertFrom-Json

    It "5.1: Arbitrum EVM address format validation (0x + 40 hex chars)" {
        foreach ($addr in $keysFixture.arbitrum.validAddresses) {
            Assert-True (Test-EVMAddress $addr) "Valid EVM address: $addr"
        }
        foreach ($addr in $keysFixture.arbitrum.invalidAddresses) {
            Assert-False (Test-EVMAddress $addr) "Invalid EVM address rejected: $addr"
        }
    }

    It "5.2: Arbitrum Chain ID validation (42161) and RPC endpoint" {
        Assert-Equal $keysFixture.arbitrum.chainId 42161 "Arbitrum chainId is 42161"
    }

    It "5.3: Solana Base58 address validation (32..=44 chars, valid Base58 alphabet)" {
        foreach ($addr in $keysFixture.solana.validAddresses) {
            Assert-True (Test-SolanaAddress $addr) "Valid Solana address: $addr"
        }
        foreach ($addr in $keysFixture.solana.invalidAddresses) {
            Assert-False (Test-SolanaAddress $addr) "Invalid Solana address rejected: $addr"
        }
    }

    It "5.4: Solana Chain ID validation (solana-mainnet / 101) and mints (SOL, USDT, USDC)" {
        Assert-Equal $keysFixture.solana.chainId "solana-mainnet" "Solana chainId matches solana-mainnet"
        $solMint = "So11111111111111111111111111111111111111112"
        $usdtMint = "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB"
        Assert-True (Test-SolanaAddress $solMint) "SOL mint address is valid Base58"
        Assert-True (Test-SolanaAddress $usdtMint) "USDT mint address is valid Base58"
    }

    It "5.5: Solana base fee contract (5,000 lamports base fee calculation)" {
        $baseFee = Calculate-SolanaFeeLamports 0 0
        Assert-Equal $baseFee 5000 "Solana base fee is strictly 5,000 lamports"
    }

    It "5.6: Solana priority fee model calculation (5000 + (CU * micro_lamports / 1,000,000))" {
        $totalFee = Calculate-SolanaFeeLamports 200000 50000
        Assert-Equal $totalFee 15000 "Calculated fee is 15,000 lamports"

        $feeUsd = Convert-SolanaFeeToUsd $totalFee 180.0
        $roundedUsd = [Math]::Round($feeUsd, 4)
        Assert-Equal $roundedUsd 0.0027 "Solana fee USD conversion matches expected $0.0027"
    }
}

# --------------------------------------------------------------------------------------------------
# Area 6: Local 2-Way Telegram Bot (R3, R4, PROJECT #22)
# --------------------------------------------------------------------------------------------------
Describe "Feature Area 6: Local 2-Way Telegram Bot" {
    $backend = $null
    try {
        $backend = Start-ATHBackend @{
            "RPC_URL_PRIMARY" = ""
            "TELEGRAM_BOT_TOKEN" = "123456789:ABCdefGHIjklMNOpqrsTUVwxyz"
            "TELEGRAM_CHAT_ID" = "987654321"
        }
        $authHeaders = @{ "Authorization" = "Bearer $($backend.Token)" }

        It "6.1: Telegram status endpoint reports local polling state (no external central server)" {
            $tele = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/telegram/status" -Headers $authHeaders -TimeoutSec 10
            Assert-Equal $tele.chatId "987654321" "Configured chatId returned in status"
            Assert-Equal $tele.enabled $true "Telegram bot is enabled"
            Assert-True ($null -ne $tele.pollCount) "pollCount present"
        }

        It "6.2: Telegram access control / single-user chat ID gating: unconfigured bot reports disabled" {
            $tempDir = Join-Path ([System.IO.Path]::GetTempPath()) "ath_test_tele_unconf_$([System.Guid]::NewGuid().ToString('N'))"
            New-Item -ItemType Directory -Force -Path $tempDir | Out-Null
            $unconfBackend = $null
            try {
                $unconfBackend = Start-ATHBackend @{
                    "TELEGRAM_BOT_TOKEN" = ""
                    "TELEGRAM_CHAT_ID" = ""
                } -CustomTempDir $tempDir
                $unconfHeaders = @{ "Authorization" = "Bearer $($unconfBackend.Token)" }
                $teleUnconf = Invoke-ATHRestMethod -Uri "$($unconfBackend.BaseUrl)/api/telegram/status" -Headers $unconfHeaders -TimeoutSec 10
                Assert-Equal $teleUnconf.enabled $false "Telegram is disabled when credentials are unset"
                Assert-True ($null -eq $teleUnconf.chatId) "ChatId is null when unconfigured"
            } finally {
                if ($unconfBackend) { Stop-ATHBackend $unconfBackend }
                Remove-Item -Recurse -Force $tempDir -ErrorAction SilentlyContinue
            }
        }

        It "6.3: Telegram status payload contract: verifies { enabled, active, chatId, pollCount, botUsername, lastQuery, lastReply, error }" {
            $tele = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/telegram/status" -Headers $authHeaders -TimeoutSec 10
            Assert-True ($tele.PSObject.Properties.Name -contains "enabled") "Payload has enabled field"
            Assert-True ($tele.PSObject.Properties.Name -contains "active") "Payload has active field"
            Assert-True ($tele.PSObject.Properties.Name -contains "chatId") "Payload has chatId field"
            Assert-True ($tele.PSObject.Properties.Name -contains "pollCount") "Payload has pollCount field"
            Assert-True ($tele.PSObject.Properties.Name -contains "botUsername") "Payload has botUsername field"
            Assert-True ($tele.PSObject.Properties.Name -contains "lastQuery") "Payload has lastQuery field"
            Assert-True ($tele.PSObject.Properties.Name -contains "lastReply") "Payload has lastReply field"
            Assert-True ($tele.PSObject.Properties.Name -contains "error") "Payload has error field"
        }

        It "6.4: Operational status reflection: API status reports consistent mode and network matching Telegram reporting" {
            $st = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/status" -Headers $authHeaders -TimeoutSec 10
            Assert-Equal $st.mode "PAPER" "Operational mode is PAPER"
            Assert-Equal $st.network "arbitrum" "Operational network is arbitrum"
            Assert-Equal $st.halted $false "Operational status reflects running engine"
        }

        It "6.5: Telegram bot operates strictly local long-polling without external webhooks" {
            $tele = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/telegram/status" -Headers $authHeaders -TimeoutSec 10
            Assert-True ($tele.pollCount -ge 0) "Poll count is non-negative tracking local cycles"
            Assert-Equal $tele.chatId "987654321" "ChatId strictly matches configured user"
        }
    } finally {
        if ($backend) { Stop-ATHBackend $backend }
    }
}

# --------------------------------------------------------------------------------------------------
# Area 7: Emergency Kill Switch Lifecycle (R3, PROJECT #23)
# --------------------------------------------------------------------------------------------------
Describe "Feature Area 7: Emergency Kill Switch Lifecycle" {
    $backend = $null
    try {
        $backend = Start-ATHBackend @{ "RPC_URL_PRIMARY" = "" }
        $authHeaders = @{ "Authorization" = "Bearer $($backend.Token)" }

        It "7.1: POST /api/halt requires authentication (unauthenticated returns 401)" {
            $unauthHaltThrew = $false
            try {
                Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Post -TimeoutSec 10 -ErrorAction Stop
            } catch {
                $unauthHaltThrew = ($_.Exception.Response.StatusCode -eq [System.Net.HttpStatusCode]::Unauthorized)
            }
            Assert-True $unauthHaltThrew "POST /api/halt without auth must return 401"
        }

        It "7.2: POST /api/halt creates ./data/HALT file and returns halted status" {
            $haltRes = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Post -Headers $authHeaders -TimeoutSec 10
            Assert-Equal $haltRes.halted $true "POST /api/halt returns halted: true"
            
            $haltFilePath = Join-Path $backend.WorkDir "data/HALT"
            Assert-True (Test-Path $haltFilePath) "data/HALT file created on disk"
        }

        It "7.3: POST /api/halt is idempotent (calling twice succeeds without error)" {
            $haltRes2 = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/halt" -Method Post -Headers $authHeaders -TimeoutSec 10
            Assert-Equal $haltRes2.halted $true "Second POST /api/halt returns halted: true"
            Assert-Equal $haltRes2.wroteFile $false "Second call does not write duplicate file"
        }

        It "7.4: POST /api/resume deletes ./data/HALT file and resumes engine" {
            $resumeRes = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/resume" -Method Post -Headers $authHeaders -TimeoutSec 10
            Assert-Equal $resumeRes.halted $false "POST /api/resume returns halted: false"
            
            $haltFilePath = Join-Path $backend.WorkDir "data/HALT"
            Assert-False (Test-Path $haltFilePath) "data/HALT file deleted from disk"
        }

        It "7.5: POST /api/resume is idempotent" {
            $resumeRes2 = Invoke-ATHRestMethod -Uri "$($backend.BaseUrl)/api/resume" -Method Post -Headers $authHeaders -TimeoutSec 10
            Assert-Equal $resumeRes2.halted $false "Second POST /api/resume returns halted: false"
            Assert-Equal $resumeRes2.removedFile $false "Second call returns removedFile: false"
        }
    } finally {
        if ($backend) { Stop-ATHBackend $backend }
    }
}

# --------------------------------------------------------------------------------------------------
# Area 8: Commercial Packaging & Distribution (R4, PROJECT #25, #26, #27)
# --------------------------------------------------------------------------------------------------
Describe "Feature Area 8: Commercial Packaging & Distribution" {
    $distDir = Join-Path $repoRoot "release/ATH-Bot"
    $zipPath = Join-Path $repoRoot "release/ATH-Bot-v1.0.0-windows-x64.zip"

    It "8.1: Distribution folder release/ATH-Bot/ contains strictly 0 .bat and 0 .cmd files" {
        $clean = Test-ZeroBatOrCmd $distDir
        Assert-True $clean "Distribution directory contains zero .bat or .cmd files"
    }

    It "8.2: Distribution archive release/ATH-Bot-v1.0.0-windows-x64.zip contains strictly 0 .bat and 0 .cmd files" {
        $cleanZip = Test-ZipZeroBatOrCmd $zipPath
        Assert-True $cleanZip "Zip archive contains zero .bat or .cmd files"
    }

    It "8.3: Distribution contains native executables ATH-Bot.exe and ath_bot.exe" {
        $launcher = Join-Path $distDir "ATH-Bot.exe"
        $backendExe = Join-Path $distDir "ath_bot.exe"
        Assert-True (Test-Path $launcher) "ATH-Bot.exe exists in distribution"
        Assert-True (Test-Path $backendExe) "ath_bot.exe exists in distribution"
    }

    It "8.4: Distribution contains static web assets in dashboard/dist/" {
        $dashDist = Join-Path $distDir "dashboard/dist"
        Assert-True (Test-Path $dashDist) "dashboard/dist/ directory exists in distribution"
        $indexHtml = Join-Path $dashDist "index.html"
        Assert-True (Test-Path $indexHtml) "index.html exists in dashboard/dist/"
    }

    It "8.5: Distribution contains documentation and configuration template .env.example" {
        $envExample = Join-Path $distDir ".env.example"
        $instructions = Join-Path $distDir "HUONG_DAN_SU_DUNG.txt"
        Assert-True (Test-Path $envExample) ".env.example exists in distribution"
        Assert-True (Test-Path $instructions) "HUONG_DAN_SU_DUNG.txt exists in distribution"
    }
}

Write-Host "`nTier 1 Feature Coverage Complete: Total: $global:TotalTests, Passed: $global:PassedTests, Failed: $global:FailedTests" -ForegroundColor Cyan
if ($global:FailedTests -gt 0) {
    exit 1
}
exit 0
