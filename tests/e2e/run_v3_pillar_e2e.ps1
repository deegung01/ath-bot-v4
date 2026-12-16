# ==============================================================================
# ATH BOT V3 5-PILLAR E2E MASTER TEST RUNNER
# Additive runner for V3 Tiers 1-4 (61+ tests). Does not modify run_all_e2e.ps1.
# PowerShell 5.1 compatible, zero external dependencies.
# ==============================================================================

param(
    [ValidateSet("all", "1", "2", "3", "4")]
    [string]$Tier = "all",
    [switch]$SkipPlaywright,
    [switch]$SkipBinaryCheck,
    [switch]$DryRun
)

$ErrorActionPreference = "Continue"

$startTime = [System.DateTime]::UtcNow
$scriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$logPath = Join-Path $scriptDir "v3_e2e_results.log"

$allTiers = @(
    @{ Id = "1"; Name = "V3 Tier 1: 5-Pillar Feature Coverage"; Script = "v3_tier1_pillars.ps1"; MinTests = 25; IdPattern = "T1-R[1-5]-[1-5]" },
    @{ Id = "2"; Name = "V3 Tier 2: Boundary & Corner Cases"; Script = "v3_tier2_boundaries.ps1"; MinTests = 25; IdPattern = "T2-R[1-5]-[1-5]" },
    @{ Id = "3"; Name = "V3 Tier 3: Cross-Feature Combinations"; Script = "v3_tier3_cross.ps1"; MinTests = 6; IdPattern = "CF-V3-[1-6]" },
    @{ Id = "4"; Name = "V3 Tier 4: Real-World Scenarios"; Script = "v3_tier4_scenarios.ps1"; MinTests = 5; IdPattern = "SC-V3-[1-5]" }
)

$selectedTiers = if ($Tier -eq "all") { $allTiers } else { @($allTiers | Where-Object { $_.Id -eq $Tier }) }

Write-Host "==============================================================================" -ForegroundColor Cyan
Write-Host " ATH BOT V3 5-PILLAR E2E VERIFICATION SUITE" -ForegroundColor Cyan
Write-Host " Tier: $Tier | SkipPlaywright: $SkipPlaywright | SkipBinaryCheck: $SkipBinaryCheck | DryRun: $DryRun" -ForegroundColor Cyan
Write-Host " Start Time UTC: $($startTime.ToString('yyyy-MM-dd HH:mm:ss'))" -ForegroundColor Cyan
Write-Host "==============================================================================" -ForegroundColor Cyan

if ($DryRun) {
    $catalogTotal = 0
    $parseFailures = 0
    $psToParse = @(
        (Join-Path $scriptDir "run_v3_pillar_e2e.ps1"),
        (Join-Path $scriptDir "v3_common.ps1")
    ) + ($selectedTiers | ForEach-Object { Join-Path $scriptDir $_.Script })

    foreach ($psFile in $psToParse) {
        $tokens = $null
        $errors = $null
        [System.Management.Automation.Language.Parser]::ParseFile($psFile, [ref]$tokens, [ref]$errors) | Out-Null
        if ($errors -and $errors.Count -gt 0) {
            Write-Host "  [FAIL] AST parse errors in $($psFile): $($errors.Count)" -ForegroundColor Red
            $parseFailures += $errors.Count
        } else {
            Write-Host "  [PASS] AST parse OK: $(Split-Path -Leaf $psFile)" -ForegroundColor Green
        }
    }

    foreach ($jsName in @("v3_mock_server.js", "v3_playwright_probe.mjs")) {
        $jsPath = Join-Path $scriptDir $jsName
        & node.exe --check $jsPath 2>&1 | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Write-Host "  [FAIL] node --check failed: $jsName" -ForegroundColor Red
            $parseFailures++
        } else {
            Write-Host "  [PASS] node --check OK: $jsName" -ForegroundColor Green
        }
    }

    foreach ($t in $selectedTiers) {
        $tp = Join-Path $scriptDir $t.Script
        $txt = [System.IO.File]::ReadAllText($tp)
        $ids = @([regex]::Matches($txt, $t.IdPattern) | ForEach-Object { $_.Value } | Sort-Object -Unique)
        $catalogTotal += $ids.Count
        if ($ids.Count -lt $t.MinTests) {
            Write-Host "  [FAIL] $($t.Name): found $($ids.Count) test IDs, expected >= $($t.MinTests)" -ForegroundColor Red
            $parseFailures++
        } else {
            Write-Host "  [PASS] $($t.Name): $($ids.Count) distinct test IDs (>= $($t.MinTests)): $($ids -join ', ')" -ForegroundColor Green
        }
    }

    Write-Host "`nDry-Run Catalog Audit Total: $catalogTotal distinct tests | Failures: $parseFailures" -ForegroundColor Cyan
    if ($parseFailures -eq 0 -and ($Tier -ne "all" -or $catalogTotal -ge 61)) {
        exit 0
    }
    exit 1
}

$tierResults = @()
$totalPassed = 0
$totalFailed = 0
$totalSkipped = 0
$totalDurationMs = 0
$expectedMinTotal = 0
$logBuffer = New-Object System.Text.StringBuilder

[void]$logBuffer.AppendLine("==============================================================================")
[void]$logBuffer.AppendLine("ATH BOT V3 5-PILLAR E2E VERIFICATION LOG")
[void]$logBuffer.AppendLine("Execution Date UTC: $($startTime.ToString('yyyy-MM-dd HH:mm:ss'))")
[void]$logBuffer.AppendLine("Options: Tier=$Tier SkipPlaywright=$SkipPlaywright SkipBinaryCheck=$SkipBinaryCheck")
[void]$logBuffer.AppendLine("==============================================================================")
[void]$logBuffer.AppendLine("")

foreach ($t in $selectedTiers) {
    $expectedMinTotal += $t.MinTests
    $tierPath = Join-Path $scriptDir $t.Script
    Write-Host "`n>>> Running $($t.Name)..." -ForegroundColor Yellow
    [void]$logBuffer.AppendLine("------------------------------------------------------------------------------")
    [void]$logBuffer.AppendLine("START: $($t.Name) ($($t.Script))")
    [void]$logBuffer.AppendLine("------------------------------------------------------------------------------")

    $argList = "-NoProfile -ExecutionPolicy Bypass -File `"$tierPath`""
    if ($SkipPlaywright) { $argList += " -SkipPlaywright" }
    if ($SkipBinaryCheck) { $argList += " -SkipBinaryCheck" }

    $stdoutFile = Join-Path $scriptDir "temp_v3_$($t.Script).stdout.log"
    $stderrFile = Join-Path $scriptDir "temp_v3_$($t.Script).stderr.log"

    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $p = Start-Process -FilePath "powershell.exe" `
        -ArgumentList $argList `
        -Wait -PassThru -NoNewWindow `
        -RedirectStandardOutput $stdoutFile `
        -RedirectStandardError $stderrFile
    $sw.Stop()

    $outContent = if (Test-Path $stdoutFile) { Get-Content $stdoutFile -Raw } else { "" }
    $errContent = if (Test-Path $stderrFile) { Get-Content $stderrFile -Raw } else { "" }

    if ($outContent) {
        Write-Host $outContent
        [void]$logBuffer.AppendLine($outContent)
    }
    if ($errContent) {
        Write-Host $errContent -ForegroundColor DarkRed
        [void]$logBuffer.AppendLine($errContent)
    }

    Remove-Item $stdoutFile -Force -ErrorAction SilentlyContinue
    Remove-Item $stderrFile -Force -ErrorAction SilentlyContinue

    $passed = 0
    $failed = 0
    $skipped = 0
    if ($outContent -match "Total:\s*(\d+),\s*Passed:\s*(\d+),\s*Failed:\s*(\d+)(?:,\s*Skipped:\s*(\d+))?") {
        $passed = [int]$matches[2]
        $failed = [int]$matches[3]
        if ($matches[4]) { $skipped = [int]$matches[4] }
    } elseif ($p.ExitCode -eq 0) {
        $passed = ([regex]::Matches($outContent, "\[PASS\]")).Count
        $failed = ([regex]::Matches($outContent, "\[FAIL\]")).Count
        $skipped = ([regex]::Matches($outContent, "\[SKIP\]")).Count
    } else {
        $failed = 1
    }

    if (-not $SkipPlaywright -and -not $SkipBinaryCheck -and ($passed + $failed) -lt $t.MinTests) {
        $failed += ($t.MinTests - ($passed + $failed))
    }

    $totalPassed += $passed
    $totalFailed += $failed
    $totalSkipped += $skipped
    $totalDurationMs += $sw.ElapsedMilliseconds

    $tierRecord = [PSCustomObject]@{
        TierName  = $t.Name
        Script    = $t.Script
        ExitCode  = $p.ExitCode
        Passed    = $passed
        Failed    = $failed
        Skipped   = $skipped
        DurationS = [Math]::Round($sw.ElapsedMilliseconds / 1000.0, 2)
        Status    = if ($p.ExitCode -eq 0 -and $failed -eq 0) { "PASSED" } else { "FAILED" }
    }
    $tierResults += $tierRecord

    [void]$logBuffer.AppendLine("END: $($t.Name) - Status: $($tierRecord.Status), Passed: $passed, Failed: $failed, Skipped: $skipped, Time: $($tierRecord.DurationS)s`n")
}

$endTime = [System.DateTime]::UtcNow
$totalSec = [Math]::Round($totalDurationMs / 1000.0, 2)

Write-Host "`n==============================================================================" -ForegroundColor Cyan
Write-Host " V3 5-PILLAR E2E EXECUTION SUMMARY TABLE" -ForegroundColor Cyan
Write-Host "==============================================================================" -ForegroundColor Cyan
$summaryTable = $tierResults | Format-Table -Property TierName, Status, Passed, Failed, Skipped, DurationS -AutoSize | Out-String
Write-Host $summaryTable

[void]$logBuffer.AppendLine("==============================================================================")
[void]$logBuffer.AppendLine("V3 E2E SUITE EXECUTION SUMMARY")
[void]$logBuffer.AppendLine("==============================================================================")
[void]$logBuffer.AppendLine($summaryTable)
[void]$logBuffer.AppendLine("Overall Metrics: Total Passed: $totalPassed | Total Failed: $totalFailed | Total Skipped: $totalSkipped | Execution Time: $($totalSec)s")
[void]$logBuffer.AppendLine("Completion Time UTC: $($endTime.ToString('yyyy-MM-dd HH:mm:ss'))")

$fullStrictPass = ($totalFailed -eq 0) -and ($SkipPlaywright -or $SkipBinaryCheck -or ($totalPassed -ge $expectedMinTotal -and $totalSkipped -eq 0))

if ($fullStrictPass) {
    Write-Host ">>> V3 E2E SUITE PASSED ($totalPassed Passed, 0 Failed, $totalSkipped Skipped, Duration: $($totalSec)s) <<<" -ForegroundColor Green
    [void]$logBuffer.AppendLine(">>> VERDICT: V3 E2E TIERS PASSED <<<")
} else {
    Write-Host ">>> V3 E2E SUITE FAILED ($totalFailed failed, $totalPassed passed, $totalSkipped skipped) <<<" -ForegroundColor Red
    [void]$logBuffer.AppendLine(">>> VERDICT: FAILURES ENCOUNTERED ($totalFailed failed) <<<")
}

[System.IO.File]::WriteAllText($logPath, $logBuffer.ToString(), [System.Text.UTF8Encoding]::new($false))
Write-Host "Summary log written to: $logPath" -ForegroundColor DarkGray

if ($fullStrictPass) {
    exit 0
}
exit 1
