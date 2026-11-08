$ErrorActionPreference = "Stop"

$pinfo = New-Object System.Diagnostics.ProcessStartInfo
$pinfo.FileName = (Resolve-Path "release/ATH-Bot/ATH-Bot.exe").Path
$pinfo.WorkingDirectory = (Resolve-Path "release/ATH-Bot").Path
$pinfo.UseShellExecute = $false
$proc = [System.Diagnostics.Process]::Start($pinfo)
Start-Sleep -Seconds 2
$running = -not $proc.HasExited
$pidVal = $proc.Id

Write-Host "Process ATH-Bot.exe started with PID $pidVal, running = $running"
if ($running) {
    Write-Host "SUCCESS: ATH-Bot.exe launched smoothly without immediate crash."
    $proc.Kill()
    $proc.WaitForExit(2000)
    Write-Host "Terminated ATH-Bot.exe test instance cleanly."
} else {
    Write-Host "ERROR: ATH-Bot.exe exited prematurely with code: $($proc.ExitCode)"
}
