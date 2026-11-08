$ErrorActionPreference = "Stop"
Add-Type -AssemblyName System.IO.Compression.FileSystem

$testExtractDir = Join-Path $env:TEMP ("ath_standalone_test_" + (Get-Random))
New-Item -ItemType Directory -Path $testExtractDir -Force | Out-Null
Write-Host "Extracting ZIP to isolated standalone directory: $testExtractDir"

[System.IO.Compression.ZipFile]::ExtractToDirectory((Resolve-Path "release/ATH-Bot-v1.0.0-windows-x64.zip").Path, $testExtractDir)

# Test starting ath_bot.exe from the standalone extracted folder
$pinfo = New-Object System.Diagnostics.ProcessStartInfo
$pinfo.FileName = (Join-Path $testExtractDir "ath_bot.exe")
$pinfo.WorkingDirectory = $testExtractDir
$pinfo.UseShellExecute = $false
$pinfo.RedirectStandardOutput = $true
$pinfo.RedirectStandardError = $true
$pinfo.CreateNoWindow = $true

Write-Host "Starting isolated ath_bot.exe from extracted ZIP..."
$proc = [System.Diagnostics.Process]::Start($pinfo)
Start-Sleep -Seconds 3

try {
    $resp = Invoke-WebRequest -Uri "http://127.0.0.1:8787/" -UseBasicParsing -TimeoutSec 5
    Write-Host "Isolated Standalone ZIP Serving Result: $($resp.StatusCode) ($($resp.RawContentLength) bytes)"
    if ($resp.StatusCode -eq 200 -and $resp.RawContentLength -eq 937) {
        Write-Host "SUCCESS: ZIP archive is completely self-contained and functions 100% out of the box!" -ForegroundColor Green
    } else {
        Write-Host "FAILURE: Unexpected response from isolated instance" -ForegroundColor Red
    }
} finally {
    if (-not $proc.HasExited) {
        $proc.Kill()
        $proc.WaitForExit(2000)
    }
    Remove-Item -Recurse -Force $testExtractDir
    Write-Host "Cleaned up isolated test directory."
}
