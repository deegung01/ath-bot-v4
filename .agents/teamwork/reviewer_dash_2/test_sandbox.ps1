$ErrorActionPreference = 'Stop'
$testDir = "c:\Users\Admin\Documents\local bot trade\.agents\teamwork\reviewer_dash_2\test_unpack"

Write-Host "Adversarial Stress Test: Testing standalone release archive extraction and execution..."

if (Test-Path $testDir) {
    Remove-Item -Path $testDir -Recurse -Force
}
New-Item -ItemType Directory -Path $testDir | Out-Null

$zipPath = "c:\Users\Admin\Documents\local bot trade\release\ATH-Bot-v1.0.0-windows-x64.zip"
Write-Host "Extracting archive $zipPath to sandbox $testDir..."
Expand-Archive -Path $zipPath -DestinationPath $testDir -Force

# Verify extracted contents
$files = Get-ChildItem -Path $testDir
Write-Host "Extracted $($files.Count) root items from archive."

$exePath = Join-Path $testDir "ath_bot.exe"
if (-not (Test-Path $exePath)) {
    throw "Extracted archive missing ath_bot.exe at root level!"
}

$dashIndex = Join-Path $testDir "dashboard\dist\index.html"
if (-not (Test-Path $dashIndex)) {
    throw "Extracted archive missing dashboard\dist\index.html!"
}

$envPath = Join-Path $testDir ".env"
if (-not (Test-Path $envPath)) {
    throw "Extracted archive missing .env at root level!"
}

Write-Host "Starting extracted ath_bot.exe in isolated sandbox..."
$proc = Start-Process -FilePath $exePath -WorkingDirectory $testDir -PassThru

try {
    Start-Sleep -Seconds 3
    if ($proc.HasExited) {
        throw "Sandbox process exited with code $($proc.ExitCode)"
    }
    Write-Host "Sandbox process PID $($proc.Id) is running."

    $h = Invoke-WebRequest -Uri "http://127.0.0.1:8787/health" -UseBasicParsing -TimeoutSec 5
    Write-Host "Sandbox Health Check: $($h.StatusCode) $($h.Content.Trim())"
    if ($h.StatusCode -ne 200) { throw "Sandbox health check failed" }

    $idx = Invoke-WebRequest -Uri "http://127.0.0.1:8787/" -UseBasicParsing -TimeoutSec 5
    Write-Host "Sandbox Static Root: $($idx.StatusCode), Length: $($idx.Content.Length) bytes"
    if ($idx.StatusCode -ne 200) { throw "Sandbox static root failed" }

    Write-Host "SUCCESS: Standalone unpacked release functions 100% autonomously!"
} finally {
    Write-Host "Terminating sandbox process PID $($proc.Id)..."
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 1
    Remove-Item -Path $testDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "Sandbox cleaned up."
}
