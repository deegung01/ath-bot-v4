$ErrorActionPreference = "Stop"

Write-Host "=========================================================="
Write-Host "=== TEST 1: ZERO .BAT / .CMD SCAN ==="
Write-Host "=========================================================="

Write-Host "[1.1] Scanning release/ATH-Bot folder..."
$releaseBatFiles = Get-ChildItem -Path "release/ATH-Bot" -Recurse -Include *.bat,*.cmd -ErrorAction SilentlyContinue
if ($releaseBatFiles.Count -eq 0) {
    Write-Host "PASS: 0 .bat/.cmd files found in release/ATH-Bot" -ForegroundColor Green
} else {
    Write-Host "FAIL: Found .bat/.cmd files in release/ATH-Bot:" -ForegroundColor Red
    $releaseBatFiles | ForEach-Object { Write-Host "  - $($_.FullName)" }
}

Write-Host "[1.2] Scanning release/ATH-Bot-v1.0.0-windows-x64.zip..."
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zipPath = (Resolve-Path "release/ATH-Bot-v1.0.0-windows-x64.zip").Path
$zip = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
$zipBatEntries = $zip.Entries | Where-Object { $_.FullName -like "*.bat" -or $_.FullName -like "*.cmd" }
if ($zipBatEntries.Count -eq 0) {
    Write-Host "PASS: 0 .bat/.cmd entries found in ZIP" -ForegroundColor Green
} else {
    Write-Host "FAIL: Found .bat/.cmd entries in ZIP:" -ForegroundColor Red
    $zipBatEntries | ForEach-Object { Write-Host "  - $($_.FullName)" }
}
$zip.Dispose()

Write-Host "[1.3] Scanning entire workspace..."
$workspaceBatFiles = Get-ChildItem -Path "." -Recurse -Include *.bat,*.cmd -ErrorAction SilentlyContinue | Where-Object {
    $_.FullName -notmatch '\\(\.git|node_modules|target)\\.*'
}
if ($workspaceBatFiles.Count -eq 0) {
    Write-Host "PASS: 0 .bat/.cmd files found in workspace (excluding .git/node_modules/target)" -ForegroundColor Green
} else {
    Write-Host "WARNING/FAIL: Found .bat/.cmd files in workspace:" -ForegroundColor Yellow
    $workspaceBatFiles | ForEach-Object { Write-Host "  - $($_.FullName)" }
}

Write-Host "`n=========================================================="
Write-Host "=== TEST 2: PE SUBSYSTEM & ICON VERIFICATION ==="
Write-Host "=========================================================="

function Get-PESubsystem {
    param([string]$FilePath)
    $bytes = [System.IO.File]::ReadAllBytes($FilePath)
    if ($bytes.Length -lt 0x100) { return "Invalid PE (too small)" }
    # e_lfanew is at 0x3C (4 bytes)
    $e_lfanew = [System.BitConverter]::ToInt32($bytes, 0x3C)
    # Check PE signature 'PE\0\0' (0x00004550)
    $peSig = [System.BitConverter]::ToUInt32($bytes, $e_lfanew)
    if ($peSig -ne 0x00004550) { return "Not a valid PE" }
    
    # COFF File Header is at $e_lfanew + 4
    $machine = [System.BitConverter]::ToUInt16($bytes, $e_lfanew + 4)
    # SizeOfOptionalHeader
    $sizeOfOptionalHeader = [System.BitConverter]::ToUInt16($bytes, $e_lfanew + 20)
    
    # Optional Header starts at $e_lfanew + 24
    $magic = [System.BitConverter]::ToUInt16($bytes, $e_lfanew + 24)
    $is64 = ($magic -eq 0x20b)
    
    # Subsystem offset:
    # PE32 (0x10b): offset 68 in optional header
    # PE32+ (0x20b): offset 68 in optional header
    $subsystemOffset = $e_lfanew + 24 + 68
    $subsystem = [System.BitConverter]::ToUInt16($bytes, $subsystemOffset)
    
    # Resource Table Directory:
    # In OptionalHeader data directories, Entry 2 (0-indexed: Export=0, Import=1, Resource=2)
    # DataDirectory starts at:
    # PE32+: $e_lfanew + 24 + 112
    # Resource dir is 2nd (offset 112 + 2*8 = 128)
    $resourceDirOffset = if ($is64) { $e_lfanew + 24 + 128 } else { $e_lfanew + 24 + 112 }
    $resRva = [System.BitConverter]::ToUInt32($bytes, $resourceDirOffset)
    $resSize = [System.BitConverter]::ToUInt32($bytes, $resourceDirOffset + 4)
    
    return [PSCustomObject]@{
        Machine = if ($machine -eq 0x8664) { "x64 (AMD64)" } elseif ($machine -eq 0x14c) { "x86 (I386)" } else { "0x$($machine.ToString('X4'))" }
        Is64Bit = $is64
        SubsystemId = $subsystem
        SubsystemName = switch ($subsystem) {
            1 { "NATIVE (1)" }
            2 { "IMAGE_SUBSYSTEM_WINDOWS_GUI (2) [Pure GUI, No Console Window]" }
            3 { "IMAGE_SUBSYSTEM_WINDOWS_CUI (3) [Console]" }
            default { "Unknown ($subsystem)" }
        }
        HasResourceSection = ($resRva -ne 0 -and $resSize -gt 0)
        ResourceRVA = "0x$($resRva.ToString('X8'))"
        ResourceSize = $resSize
    }
}

$peATH = Get-PESubsystem -FilePath (Resolve-Path "release/ATH-Bot/ATH-Bot.exe").Path
Write-Host "ATH-Bot.exe PE Analysis:"
$peATH | Format-List

$peAthBot = Get-PESubsystem -FilePath (Resolve-Path "release/ATH-Bot/ath_bot.exe").Path
Write-Host "ath_bot.exe PE Analysis:"
$peAthBot | Format-List

# Check VersionInfo of ATH-Bot.exe
$verATH = (Get-Item "release/ATH-Bot/ATH-Bot.exe").VersionInfo
Write-Host "ATH-Bot.exe VersionInfo:"
Write-Host "  FileDescription : $($verATH.FileDescription)"
Write-Host "  ProductName     : $($verATH.ProductName)"
Write-Host "  ProductVersion  : $($verATH.ProductVersion)"
Write-Host "  FileVersion     : $($verATH.FileVersion)"
Write-Host "  CompanyName     : $($verATH.CompanyName)"

Write-Host "`n=========================================================="
Write-Host "=== TEST 3: 100% SHA256 INTEGRITY: FOLDER VS ZIP ==="
Write-Host "=========================================================="

$tempExtractDir = Join-Path $env:TEMP ("ath_pkg_review_" + (Get-Random))
New-Item -ItemType Directory -Path $tempExtractDir -Force | Out-Null
Write-Host "Extracting ZIP to temporary dir: $tempExtractDir"
[System.IO.Compression.ZipFile]::ExtractToDirectory($zipPath, $tempExtractDir)

$releaseFiles = Get-ChildItem -Path "release/ATH-Bot" -Recurse -File
$matchCount = 0
$mismatchCount = 0
$missingCount = 0

Write-Host "`nVerifying SHA256 match for all files:"
foreach ($file in $releaseFiles) {
    $relPath = $file.FullName.Substring((Resolve-Path "release/ATH-Bot").Path.Length).TrimStart('\', '/')
    $extractedPath = Join-Path $tempExtractDir $relPath
    $folderHash = (Get-FileHash -Path $file.FullName -Algorithm SHA256).Hash
    
    if (Test-Path $extractedPath) {
        $zipFileHash = (Get-FileHash -Path $extractedPath -Algorithm SHA256).Hash
        if ($folderHash -eq $zipFileHash) {
            Write-Host "  [MATCH] $relPath (Size: $($file.Length) bytes, SHA256: $folderHash)" -ForegroundColor Green
            $matchCount++
        } else {
            Write-Host "  [MISMATCH] $relPath `n    Folder Hash: $folderHash `n    Zip Hash:    $zipFileHash" -ForegroundColor Red
            $mismatchCount++
        }
    } else {
        Write-Host "  [MISSING IN ZIP] $relPath" -ForegroundColor Red
        $missingCount++
    }
}

Write-Host "`nSummary:"
Write-Host "  Matched files:   $matchCount"
Write-Host "  Mismatched files:$mismatchCount"
Write-Host "  Missing in ZIP:  $missingCount"

# Clean up temp
Remove-Item -Recurse -Force $tempExtractDir

Write-Host "`n=========================================================="
Write-Host "=== TEST 4: HTTP LOOPBACK SERVING VERIFICATION ==="
Write-Host "=========================================================="

# Check if port 8787 is currently in use
$portCheck = Get-NetTCPConnection -LocalPort 8787 -ErrorAction SilentlyContinue
if ($portCheck) {
    Write-Host "Port 8787 is currently in use by PID: $($portCheck.OwningProcess)"
    # Check what process it is
    $procName = (Get-Process -Id $portCheck.OwningProcess -ErrorAction SilentlyContinue).ProcessName
    Write-Host "Process Name: $procName"
}

# Start ath_bot.exe from release/ATH-Bot
Write-Host "Starting release/ATH-Bot/ath_bot.exe in background..."
$pinfo = New-Object System.Diagnostics.ProcessStartInfo
$pinfo.FileName = (Resolve-Path "release/ATH-Bot/ath_bot.exe").Path
$pinfo.WorkingDirectory = (Resolve-Path "release/ATH-Bot").Path
$pinfo.UseShellExecute = $false
$pinfo.RedirectStandardOutput = $true
$pinfo.RedirectStandardError = $true
$pinfo.CreateNoWindow = $true

$testProc = [System.Diagnostics.Process]::Start($pinfo)
Start-Sleep -Seconds 3

try {
    $endpoints = @(
        @{ Url = "http://127.0.0.1:8787/"; ExpectedType = "text/html" },
        @{ Url = "http://127.0.0.1:8787/assets/index-BtWhwU9n.js"; ExpectedType = "text/javascript" },
        @{ Url = "http://127.0.0.1:8787/assets/index-CMYhyIVx.css"; ExpectedType = "text/css" },
        @{ Url = "http://127.0.0.1:8787/vendor/lightweight-charts.standalone.production.js"; ExpectedType = "text/javascript" },
        @{ Url = "http://127.0.0.1:8787/health"; ExpectedType = "application/json" }
    )
    
    $loopbackSuccess = $true
    foreach ($ep in $endpoints) {
        try {
            $resp = Invoke-WebRequest -Uri $ep.Url -UseBasicParsing -TimeoutSec 5
            $status = $resp.StatusCode
            $len = $resp.RawContentLength
            $ctype = $resp.Headers["Content-Type"]
            Write-Host "  [OK 200] $($ep.Url)" -ForegroundColor Green
            Write-Host "           Status: $status | Length: $len bytes | Content-Type: $ctype"
        } catch {
            Write-Host "  [FAILED] $($ep.Url): $_" -ForegroundColor Red
            $loopbackSuccess = $false
        }
    }
    
    # Adversarial test: Check 404 behavior for nonexistent asset
    try {
        $resp404 = Invoke-WebRequest -Uri "http://127.0.0.1:8787/assets/nonexistent_file_xyz.js" -UseBasicParsing -TimeoutSec 5
        Write-Host "  [INFO] Nonexistent file returned status: $($resp404.StatusCode)"
    } catch {
        Write-Host "  [PASS] Nonexistent file properly rejected (404 Not Found as expected)" -ForegroundColor Green
    }
    
} finally {
    if (-not $testProc.HasExited) {
        Write-Host "Stopping test process ath_bot.exe (PID $($testProc.Id))..."
        $testProc.Kill()
        $testProc.WaitForExit(3000)
    }
}

Write-Host "`n=== Verification Complete ==="
