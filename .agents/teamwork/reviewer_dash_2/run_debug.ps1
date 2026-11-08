$zipPath = "c:\Users\Admin\Documents\local bot trade\release\ATH-Bot-v1.0.0-windows-x64.zip"
$debugDir = "c:\Users\Admin\Documents\local bot trade\.agents\teamwork\reviewer_dash_2\debug_sandbox"

if (Test-Path $debugDir) {
    Remove-Item -Path $debugDir -Recurse -Force
}
New-Item -ItemType Directory -Path $debugDir | Out-Null
Expand-Archive -Path $zipPath -DestinationPath $debugDir -Force

$stdoutLog = Join-Path $debugDir "stdout.log"
$stderrLog = Join-Path $debugDir "stderr.log"

$p = Start-Process -FilePath (Join-Path $debugDir "ath_bot.exe") -WorkingDirectory $debugDir -RedirectStandardOutput $stdoutLog -RedirectStandardError $stderrLog -PassThru
Start-Sleep -Seconds 3

Write-Host "ExitCode: $($p.ExitCode)"
Write-Host "HasExited: $($p.HasExited)"

if (Test-Path $stdoutLog) {
    Write-Host "--- STDOUT ---"
    Get-Content $stdoutLog
}

if (Test-Path $stderrLog) {
    Write-Host "--- STDERR ---"
    Get-Content $stderrLog
}

if (-not $p.HasExited) {
    Stop-Process -Id $p.Id -Force
}
