# Common Test Framework & Utilities for ATH Bot E2E Test Suite
# Windows PowerShell native, zero external dependencies

$ErrorActionPreference = "Stop"

# Global Test Metrics
if (-not (Get-Variable -Name "GlobalTestRun" -Scope Global -ErrorAction SilentlyContinue)) {
    $global:GlobalTestRun = $true
    $global:TotalTests = 0
    $global:PassedTests = 0
    $global:FailedTests = 0
    $global:SkippedTests = 0
    $global:TestFailures = @()
    $global:CurrentSuite = ""
}

# Global Incremental Port Pointer (Prevents WSAEADDRINUSE 10048 across sequential test runs)
if (-not (Get-Variable -Name "GlobalNextPort" -Scope Global -ErrorAction SilentlyContinue)) {
    $global:GlobalNextPort = 8800
}

# --- Assertion Helpers ---

function Assert-Equal {
    param(
        $Actual,
        $Expected,
        [string]$Message = ""
    )
    if ($Actual -ne $Expected) {
        $msg = "Assertion Failed: Expected <$Expected> but got <$Actual>. $Message"
        throw $msg
    }
}

function Assert-NotEqual {
    param(
        $Actual,
        $Expected,
        [string]$Message = ""
    )
    if ($Actual -eq $Expected) {
        $msg = "Assertion Failed: Expected value not to equal <$Expected>. $Message"
        throw $msg
    }
}

function Assert-True {
    param(
        $Condition,
        [string]$Message = ""
    )
    if (-not $Condition) {
        $msg = "Assertion Failed: Expected `$true but was `$false. $Message"
        throw $msg
    }
}

function Assert-False {
    param(
        $Condition,
        [string]$Message = ""
    )
    if ($Condition) {
        $msg = "Assertion Failed: Expected `$false but was `$true. $Message"
        throw $msg
    }
}

function Assert-Match {
    param(
        [string]$Actual,
        [string]$Pattern,
        [string]$Message = ""
    )
    if ($Actual -notmatch $Pattern) {
        $msg = "Assertion Failed: String <$Actual> does not match pattern <$Pattern>. $Message"
        throw $msg
    }
}

function Assert-Throws {
    param(
        [ScriptBlock]$Action,
        [string]$ExpectedSubstring = "",
        [string]$Message = ""
    )
    $threw = $false
    $caughtMsg = ""
    try {
        & $Action
    } catch {
        $threw = $true
        $caughtMsg = $_.ToString()
    }

    if (-not $threw) {
        throw "Assertion Failed: Expected script block to throw an exception, but it succeeded. $Message"
    }

    if ($ExpectedSubstring -and ($caughtMsg -notlike "*$ExpectedSubstring*")) {
        throw "Assertion Failed: Threw exception with message <$caughtMsg>, which does not contain <$ExpectedSubstring>. $Message"
    }
}

# --- BDD Style Test Structuring ---

function Describe {
    param(
        [string]$SuiteName,
        [ScriptBlock]$Block
    )
    $global:CurrentSuite = $SuiteName
    Write-Host "`n=== [SUITE] $SuiteName ===" -ForegroundColor Cyan
    & $Block
}

function It {
    param(
        [string]$TestName,
        [ScriptBlock]$Block
    )
    $global:TotalTests++
    try {
        & $Block
        $global:PassedTests++
        Write-Host "  [PASS] $TestName" -ForegroundColor Green
    } catch {
        $global:FailedTests++
        $failureRecord = [PSCustomObject]@{
            Suite   = $global:CurrentSuite
            Test    = $TestName
            Error   = $_.ToString()
            Script  = $_.InvocationInfo.ScriptName
            Line    = $_.InvocationInfo.ScriptLineNumber
        }
        $global:TestFailures += $failureRecord
        Write-Host "  [FAIL] $TestName" -ForegroundColor Red
        Write-Host "         Error: $($_.ToString())" -ForegroundColor DarkRed
    }
}

# --- Network & Free Port Helpers ---

function Find-FreePort {
    param([int]$StartPort = 0)
    
    # Global incremental port pointer avoids TCP TIME_WAIT socket collision (WSAEADDRINUSE 10048)
    if ($StartPort -le 0) {
        $global:GlobalNextPort = [Math]::Max($global:GlobalNextPort + 1, 8800)
        if ($global:GlobalNextPort -gt 9900) { $global:GlobalNextPort = 8800 }
        $searchStart = $global:GlobalNextPort
    } else {
        $searchStart = [Math]::Max($StartPort, $global:GlobalNextPort + 1)
        if ($searchStart -gt 9900) { $searchStart = 8800 }
        $global:GlobalNextPort = $searchStart
    }

    for ($port = $searchStart; $port -le 9999; $port++) {
        try {
            $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, $port)
            $listener.Start()
            $listener.Stop()
            $global:GlobalNextPort = $port
            return $port
        } catch {
            continue
        }
    }

    # Wrap-around search
    for ($port = 8800; $port -lt $searchStart; $port++) {
        try {
            $listener = [System.Net.Sockets.TcpListener]::new([System.Net.IPAddress]::Loopback, $port)
            $listener.Start()
            $listener.Stop()
            $global:GlobalNextPort = $port
            return $port
        } catch {
            continue
        }
    }
    throw "No free loopback port found in range 8800-9999"
}

# --- HTTP Request Wrapper with 10s Default Timeout ---

function Invoke-ATHRestMethod {
    param(
        [Parameter(Mandatory=$true)]
        [string]$Uri,
        [string]$Method = "Get",
        [hashtable]$Headers = @{},
        $Body = $null,
        [string]$ContentType = "application/json",
        [int]$TimeoutSec = 10
    )
    $params = @{
        Uri         = $Uri
        Method      = $Method
        TimeoutSec  = $TimeoutSec
    }
    if ($Headers -and $Headers.Count -gt 0) {
        $params["Headers"] = $Headers
    }
    if ($Body) {
        $params["Body"] = $Body
        $params["ContentType"] = $ContentType
    }
    return Invoke-RestMethod @params
}

# --- UTF-8 No-BOM File Helpers ---

function Set-ATHUtf8Content {
    param(
        [Parameter(Mandatory=$true)]
        [string]$Path,
        [Parameter(Mandatory=$true)]
        [string]$Content
    )
    $parent = Split-Path -Parent $Path
    if ($parent -and -not (Test-Path $parent)) {
        New-Item -ItemType Directory -Force -Path $parent | Out-Null
    }
    [System.IO.File]::WriteAllText($Path, $Content, [System.Text.UTF8Encoding]::new($false))
}

# --- Backend Process Management ---

function Start-ATHBackend {
    param(
        [hashtable]$EnvOverrides = @{},
        [string]$CustomTempDir = ""
    )

    $root = (Resolve-Path "$PSScriptRoot/../..").Path
    $exePath = Join-Path $root "ath_bot.exe"
    if (-not (Test-Path $exePath)) {
        throw "ath_bot.exe not found at $exePath"
    }

    $tempId = [System.Guid]::NewGuid().ToString().Substring(0, 8)
    $workDir = if ($CustomTempDir) { $CustomTempDir } else { Join-Path ([System.IO.Path]::GetTempPath()) "ath_test_$tempId" }
    New-Item -ItemType Directory -Force -Path $workDir | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $workDir "data") | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $workDir "logs") | Out-Null

    $port = if ($EnvOverrides.ContainsKey("DASHBOARD_PORT")) { $EnvOverrides["DASHBOARD_PORT"] } else { Find-FreePort }
    $token = if ($EnvOverrides.ContainsKey("DASHBOARD_AUTH_TOKEN")) { $EnvOverrides["DASHBOARD_AUTH_TOKEN"] } else { "test-secret-token-$tempId-32-chars-ok" }
    $mode = if ($EnvOverrides.ContainsKey("MODE")) { $EnvOverrides["MODE"] } else { "PAPER" }
    $hostAddr = if ($EnvOverrides.ContainsKey("DASHBOARD_HOST")) { $EnvOverrides["DASHBOARD_HOST"] } else { "127.0.0.1" }
    $network = if ($EnvOverrides.ContainsKey("NETWORK")) { $EnvOverrides["NETWORK"] } else { "Arbitrum One" }
    $chainId = if ($EnvOverrides.ContainsKey("CHAIN_ID")) { $EnvOverrides["CHAIN_ID"] } else { "42161" }

    $envContent = @"
# ATH Bot Environment Configuration (UTF-8 No-BOM)
MODE=$mode
DASHBOARD_HOST=$hostAddr
DASHBOARD_PORT=$port
DASHBOARD_AUTH_TOKEN=$token
NETWORK=$network
CHAIN_ID=$chainId
WALLET_ADDRESS=0x95222290DD7278Aa3Ddd389Cc1E1d165CC4BAfe5
PRIVATE_KEY=
RPC_URL_PRIMARY=
RPC_URL_FALLBACK=
DATA_DIR=./data
LOG_DIR=./logs
HALT_FILE=./data/HALT
KILL_SWITCH=false
TELEGRAM_BOT_TOKEN=
TELEGRAM_CHAT_ID=
"@

    # Apply any additional custom env overrides
    foreach ($k in $EnvOverrides.Keys) {
        if ($k -notin @("DASHBOARD_PORT", "DASHBOARD_AUTH_TOKEN", "MODE", "DASHBOARD_HOST", "NETWORK", "CHAIN_ID")) {
            $envContent += "`n$k=$($EnvOverrides[$k])"
        }
    }

    $envFilePath = Join-Path $workDir ".env"
    Set-ATHUtf8Content -Path $envFilePath -Content $envContent

    $psi = New-Object System.Diagnostics.ProcessStartInfo
    $psi.FileName = $exePath
    $psi.WorkingDirectory = $workDir
    $psi.EnvironmentVariables["ATH_ENV_FILE"] = $envFilePath
    $psi.EnvironmentVariables["ARGX_ENV_FILE"] = $envFilePath
    $psi.UseShellExecute = $false
    $psi.CreateNoWindow = $true
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true

    $proc = [System.Diagnostics.Process]::Start($psi)

    # Poll for health readiness with 10s timeout
    $baseUrl = "http://127.0.0.1:$port"
    $isReady = $false
    for ($i = 0; $i -lt 40; $i++) {
        Start-Sleep -Milliseconds 250
        if ($proc.HasExited) {
            $stdout = $proc.StandardOutput.ReadToEnd()
            $stderr = $proc.StandardError.ReadToEnd()
            throw "ath_bot.exe exited prematurely with code $($proc.ExitCode). Output: $stdout $stderr"
        }
        try {
            $health = Invoke-RestMethod -Uri "$baseUrl/health" -TimeoutSec 10 -ErrorAction Stop
            if ($health.ok -eq $true) {
                $isReady = $true
                break
            }
        } catch {
            # continue polling
        }
    }

    if (-not $isReady) {
        try { Stop-Process -Id $proc.Id -Force } catch {}
        throw "Timed out waiting for ath_bot to become healthy at $baseUrl/health"
    }

    return [PSCustomObject]@{
        Process         = $proc
        Port            = $port
        Token           = $token
        BaseUrl         = $baseUrl
        WorkDir         = $workDir
        EnvPath         = $envFilePath
        IsCustomWorkDir = ($CustomTempDir -ne "")
    }
}

function Stop-ATHBackend {
    param($Context)
    if ($Context -and $Context.Process) {
        if (-not $Context.Process.HasExited) {
            try {
                Stop-Process -Id $Context.Process.Id -Force -ErrorAction SilentlyContinue
                $Context.Process.WaitForExit(3000) | Out-Null
            } catch {}
        }
    }
    if ($Context -and -not $Context.IsCustomWorkDir -and $Context.WorkDir -and (Test-Path $Context.WorkDir)) {
        try {
            Remove-Item -Path $Context.WorkDir -Recurse -Force -ErrorAction SilentlyContinue
        } catch {}
    }
}

# --- PE Inspection Helper ---

function Get-PESubsystem {
    param([string]$FilePath)
    if (-not (Test-Path $FilePath)) {
        throw "Binary file not found: $FilePath"
    }
    $bytes = [System.IO.File]::ReadAllBytes($FilePath)
    $peOffset = [System.BitConverter]::ToInt32($bytes, 0x3C)
    $magic = [System.BitConverter]::ToUInt16($bytes, $peOffset + 24)
    # Offset 68 in Optional Header is the Subsystem
    $subsystem = [System.BitConverter]::ToUInt16($bytes, $peOffset + 24 + 68)
    return [PSCustomObject]@{
        PEOffset  = $peOffset
        Magic     = $magic
        Subsystem = $subsystem
        IsGUI     = ($subsystem -eq 2)
        IsCUI     = ($subsystem -eq 3)
    }
}

# --- Win32 Job Object Supervision Inspector ---

function Test-ExecutableJobObjectImports {
    param([string]$FilePath)
    if (-not (Test-Path $FilePath)) {
        throw "Binary file not found: $FilePath"
    }
    $bytes = [System.IO.File]::ReadAllBytes($FilePath)
    $ascii = [System.Text.Encoding]::ASCII.GetString($bytes)
    return [PSCustomObject]@{
        HasCreateJobObject          = ($ascii.Contains("CreateJobObjectW") -or $ascii.Contains("CreateJobObjectA"))
        HasSetInformationJobObject  = $ascii.Contains("SetInformationJobObject")
        HasAssignProcessToJobObject = $ascii.Contains("AssignProcessToJobObject")
        IsFullySupervised           = ($ascii.Contains("SetInformationJobObject") -and $ascii.Contains("AssignProcessToJobObject"))
    }
}

# --- Packaging & Cleanliness Checks ---

function Test-ZeroBatOrCmd {
    param([string]$DirectoryPath)
    if (-not (Test-Path $DirectoryPath)) {
        throw "Directory does not exist: $DirectoryPath"
    }
    $scripts = Get-ChildItem -Path $DirectoryPath -Recurse -Include *.bat,*.cmd -File -ErrorAction SilentlyContinue
    return ($scripts.Count -eq 0)
}

function Test-ZipZeroBatOrCmd {
    param([string]$ZipPath)
    if (-not (Test-Path $ZipPath)) {
        throw "Zip file not found: $ZipPath"
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $zip = [System.IO.Compression.ZipFile]::OpenRead((Resolve-Path $ZipPath).Path)
    $badEntries = $zip.Entries | Where-Object { $_.FullName -like "*.bat" -or $_.FullName -like "*.cmd" }
    $badCount = ($badEntries | Measure-Object).Count
    $zip.Dispose()
    return ($badCount -eq 0)
}

# --- Multi-Chain Domain Calculations & Checks ---

function Test-EVMAddress {
    param([string]$Address)
    return ($Address -match "^0x[0-9a-fA-F]{40}$")
}

function Test-SolanaAddress {
    param([string]$Address)
    if ([string]::IsNullOrWhiteSpace($Address)) { return $false }
    if ($Address.Length -lt 32 -or $Address.Length -gt 44) { return $false }
    # Case-sensitive check: Base58 Bitcoin alphabet forbids: 0, O, I, l
    if ($Address -cmatch "[0OIl]") { return $false }
    # Must only contain valid Base58 chars
    return ($Address -cmatch "^[1-9A-HJ-NP-Za-km-z]{32,44}$")
}

function Calculate-SolanaFeeLamports {
    param(
        [uint64]$ComputeUnits,
        [uint64]$MicroLamportsPerCU
    )
    $baseFee = [uint64]5000
    $priority = [uint64]([Math]::Floor(($ComputeUnits * $MicroLamportsPerCU) / 1000000.0))
    return ($baseFee + $priority)
}

function Convert-SolanaFeeToUsd {
    param(
        [uint64]$FeeLamports,
        [double]$SolUsd
    )
    return (($FeeLamports / 1000000000.0) * $SolUsd)
}

function Get-ExplorerLink {
    param(
        [string]$Network,
        [string]$Type, # "address" or "tx"
        [string]$Identifier
    )
    if ($Network -match "Solana") {
        if ($Type -eq "address") { return "https://solscan.io/account/$Identifier" }
        return "https://solscan.io/tx/$Identifier"
    } else {
        if ($Type -eq "address") { return "https://arbiscan.io/address/$Identifier" }
        return "https://arbiscan.io/tx/$Identifier"
    }
}
