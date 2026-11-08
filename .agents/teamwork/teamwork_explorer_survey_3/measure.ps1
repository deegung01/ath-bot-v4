$root = "C:\Users\Admin\Documents\local bot trade"

$categories = [ordered]@{
    "Python Caches (__pycache__)" = @(Get-ChildItem -Path "$root\build" -Recurse -Force -Filter "__pycache__" -Directory | Get-ChildItem -Recurse -Force -File)
    "Rust Build Cache (target)" = @(Get-ChildItem -Path "$root\target" -Recurse -Force -File -ErrorAction SilentlyContinue)
    "Root Stray Files (off, *.bak.zips)" = @(Get-ChildItem -Path "$root" -Filter "off" -File; Get-ChildItem -Path "$root" -Filter "*.bak.*" -File)
    "Shell Temp Outputs & Old Exe" = @(Get-ChildItem -Path "$root\shell" -Include "g8b.*","run2.*","shell.*","argx-shell8b.exe" -Recurse -File)
    "Shell Historical Logs (shell\bin\logs)" = @(Get-ChildItem -Path "$root\shell\bin\logs" -Recurse -Force -File -ErrorAction SilentlyContinue)
    "Build p9 Backups (_backup_*)" = @(Get-ChildItem -Path "$root\build\p9" -Filter "_backup_*" -Directory | Get-ChildItem -Recurse -Force -File -ErrorAction SilentlyContinue)
    "Build Probe node_modules" = @(Get-ChildItem -Path "$root\build\probe\node_modules" -Recurse -Force -File -ErrorAction SilentlyContinue)
    "Build Ad-hoc Tests & Scratch Scripts" = @(Get-ChildItem -Path "$root\build" -Include "p0_*.py","p1_*.py","p2_*.py","p3_*.py","p4_*.py","apply_*.py","check_*.py","fix_*.py","t.*","t2.*","out.txt","*.tmp","prev_*","only*","p0_check_output.txt","p2_online_out.txt","p3_check.txt" -File)
    "Build p7 & p9 Junk Logs (*.log)" = @(Get-ChildItem -Path "$root\build\p7","$root\build\p9" -Filter "*.log" -Recurse -File -ErrorAction SilentlyContinue)
    "Argx Build Scratch & Logs" = @(Get-ChildItem -Path "$root\argx" -Include "build_gate.log","build_tsc.log" -File; Get-ChildItem -Path "$root\argx\build" -Recurse -Force -File -ErrorAction SilentlyContinue)
}

$results = foreach ($name in $categories.Keys) {
    $files = $categories[$name]
    $count = ($files | Measure-Object).Count
    $bytes = ($files | Measure-Object -Property Length -Sum).Sum
    if (-not $bytes) { $bytes = 0 }
    [PSCustomObject]@{
        Category = $name
        Files = $count
        SizeBytes = $bytes
        SizeMB = [math]::Round($bytes / 1MB, 2)
    }
}

$results | Format-Table -AutoSize
$totalFiles = ($results | Measure-Object -Property Files -Sum).Sum
$totalMB = ($results | Measure-Object -Property SizeMB -Sum).Sum
Write-Host "TOTAL: $totalFiles files, $totalMB MB"
