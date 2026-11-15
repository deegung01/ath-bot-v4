# ==============================================================================
# ATH BOT E2E MASTER TEST RUNNER
# Executes Tiers 1-4, aggregates results, generates summary log and returns exit code 0/1.
# PowerShell Windows native, zero external dependencies.
# ==============================================================================

$ErrorActionPreference = "Continue"

$startTime = [System.DateTime]::UtcNow
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$logPath = Join-Path $scriptDir "e2e_results.log"

$tiers = @(
    @{ Name = "Tier 1: Feature Coverage"; Script = "tier1_feature_coverage.ps1"; MinTests = 45 },
    @{ Name = "Tier 2: Boundary & Corner Cases"; Script = "tier2_boundary_corner.ps1"; MinTests = 42 },
    @{ Name = "Tier 3: Cross-Feature Combinations"; Script = "tier3_cross_feature.ps1"; MinTests = 10 },
    @{ Name = "Tier 4: Real-World Application Scenarios"; Script = "tier4_real_world_scenarios.ps1"; MinTests = 5 }
)

Write-Host "==============================================================================" -ForegroundColor Cyan
Write-Host " ATH BOT END-TO-END AUTOMATED VERIFICATION SUITE" -ForegroundColor Cyan
Write-Host " Execution Mode: Opaque-Box Native PowerShell (No External Packages)" -ForegroundColor Cyan
Write-Host " Start Time UTC: $($startTime.ToString('yyyy-MM-dd HH:mm:ss'))" -ForegroundColor Cyan
Write-Host "==============================================================================" -ForegroundColor Cyan

$tierResults = @()
$totalPassed = 0
$totalFailed = 0
$totalDurationMs = 0
$logBuffer = New-Object System.Text.StringBuilder

[void]$logBuffer.AppendLine("==============================================================================")
[void]$logBuffer.AppendLine("ATH BOT END-TO-END VERIFICATION LOG")
[void]$logBuffer.AppendLine("Execution Date UTC: $($startTime.ToString('yyyy-MM-dd HH:mm:ss'))")
[void]$logBuffer.AppendLine("==============================================================================")
[void]$logBuffer.AppendLine("")

foreach ($tier in $tiers) {
    $tierPath = Join-Path $scriptDir $tier.Script
    Write-Host "`n>>> Running $($tier.Name)..." -ForegroundColor Yellow
    [void]$logBuffer.AppendLine("------------------------------------------------------------------------------")
    [void]$logBuffer.AppendLine("START: $($tier.Name) ($($tier.Script))")
    [void]$logBuffer.AppendLine("------------------------------------------------------------------------------")

    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process -FilePath "powershell.exe" `
        -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$tierPath`"" `
        -Wait -PassThru -NoNewWindow -RedirectStandardOutput (Join-Path $scriptDir "temp_$($tier.Script).stdout.log") -RedirectStandardError (Join-Path $scriptDir "temp_$($tier.Script).stderr.log")
    $sw.Stop()

    $stdoutFile = Join-Path $scriptDir "temp_$($tier.Script).stdout.log"
    $stderrFile = Join-Path $scriptDir "temp_$($tier.Script).stderr.log"

    $outContent = if (Test-Path $stdoutFile) { Get-Content $stdoutFile -Raw } else { "" }
    $errContent = if (Test-Path $stderrFile) { Get-Content $stderrFile -Raw } else { "" }

    # Display stdout to console
    if ($outContent) {
        Write-Host $outContent
        [void]$logBuffer.AppendLine($outContent)
    }
    if ($errContent) {
        Write-Host $errContent -ForegroundColor DarkRed
        [void]$logBuffer.AppendLine($errContent)
    }

    # Clean up temp files
    Remove-Item $stdoutFile -Force -ErrorAction SilentlyContinue
    Remove-Item $stderrFile -Force -ErrorAction SilentlyContinue

    # Parse pass/fail counts from stdout
    $passed = 0
    $failed = 0
    if ($outContent -match "Total:\s*(\d+),\s*Passed:\s*(\d+),\s*Failed:\s*(\d+)") {
        $passed = [int]$matches[2]
        $failed = [int]$matches[3]
    } elseif ($p.ExitCode -eq 0) {
        # Fallback counting [PASS] strings
        $passed = ([regex]::Matches($outContent, "\[PASS\]")).Count
        $failed = ([regex]::Matches($outContent, "\[FAIL\]")).Count
    } else {
        $failed = 1
    }

    $totalPassed += $passed
    $totalFailed += $failed
    $totalDurationMs += $sw.ElapsedMilliseconds

    $tierRecord = [PSCustomObject]@{
        TierName   = $tier.Name
        Script     = $tier.Script
        ExitCode   = $p.ExitCode
        Passed     = $passed
        Failed     = $failed
        DurationS  = [Math]::Round($sw.ElapsedMilliseconds / 1000.0, 2)
        Status     = if ($p.ExitCode -eq 0 -and $failed -eq 0) { "PASSED" } else { "FAILED" }
    }
    $tierResults += $tierRecord

    [void]$logBuffer.AppendLine("END: $($tier.Name) - Status: $($tierRecord.Status), Passed: $passed, Failed: $failed, Time: $($tierRecord.DurationS)s`n")
}

$endTime = [System.DateTime]::UtcNow
$totalSec = [Math]::Round($totalDurationMs / 1000.0, 2)

Write-Host "`n==============================================================================" -ForegroundColor Cyan
Write-Host " E2E SUITE EXECUTION SUMMARY TABLE" -ForegroundColor Cyan
Write-Host "==============================================================================" -ForegroundColor Cyan

$summaryTable = $tierResults | Format-Table -Property TierName, Status, Passed, Failed, DurationS -AutoSize | Out-String
Write-Host $summaryTable

[void]$logBuffer.AppendLine("==============================================================================")
[void]$logBuffer.AppendLine("E2E SUITE EXECUTION SUMMARY")
[void]$logBuffer.AppendLine("==============================================================================")
[void]$logBuffer.AppendLine($summaryTable)
[void]$logBuffer.AppendLine("Overall Metrics: Total Passed: $totalPassed | Total Failed: $totalFailed | Execution Time: $($totalSec)s")
[void]$logBuffer.AppendLine("Completion Time UTC: $($endTime.ToString('yyyy-MM-dd HH:mm:ss'))")

if ($totalFailed -eq 0) {
    Write-Host ">>> ALL TESTS PASSED SUCCESSFULLY! (100% Pass Rate: $totalPassed Passed, 0 Failed, Duration: $($totalSec)s) <<<" -ForegroundColor Green
    [void]$logBuffer.AppendLine(">>> VERDICT: ALL E2E TIERS PASSED (100% SUCCESS) <<<")
} else {
    Write-Host ">>> E2E TEST SUITE ENCOUNTERED FAILURES ($totalFailed tests failed) <<<" -ForegroundColor Red
    [void]$logBuffer.AppendLine(">>> VERDICT: FAILURES ENCOUNTERED ($totalFailed failed) <<<")
}

[System.IO.File]::WriteAllText($logPath, $logBuffer.ToString(), [System.Text.UTF8Encoding]::new($false))
Write-Host "Summary log written to: $logPath" -ForegroundColor DarkGray

if ($totalFailed -eq 0) {
    exit 0
} else {
    exit 1
}
