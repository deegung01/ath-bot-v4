$ErrorActionPreference = 'Stop'

$root = 'C:\Users\Admin\Documents\local bot trade\release\ATH-Bot'
$zip  = 'C:\Users\Admin\Documents\local bot trade\release\ATH-Bot-v1.0.0-windows-x64.zip'

# --- 1. Loai bo tep rac van hanh / backup truoc khi dong goi ---
# `.env.bak.<timestamp>`  : ban sao luu cua `.env` do launcher sinh ra luc chay (co the chua khoa that)
# `logs/`                 : thu muc log runtime (shell.log, supervise.log)
# Day KHONG phai thanh phan payload phat hanh; goi v1.0.0 da dong bang truoc day cung khong co chung.
$items = Get-ChildItem -Path $root -Force | Where-Object {
    $_.Name -ne 'logs' -and ($_.Name -notlike '.env.bak.*')
}

Write-Output '=== ITEMS TO PACKAGE ==='
$items | Sort-Object Name | ForEach-Object {
    if ($_.PSIsContainer) { Write-Output ("  [DIR ] " + $_.Name) }
    else                  { Write-Output ("  [FILE] " + $_.Name) }
}
Write-Output ("Item count at top level: " + $items.Count)

# --- 2. Xoa zip cu va dong goi lai ---
if (Test-Path $zip) { Remove-Item $zip -Force }
Compress-Archive -Path $items.FullName -DestinationPath $zip -Force

$zi = Get-Item $zip
Write-Output ''
Write-Output '=== ZIP CREATED ==='
Write-Output ("Path : " + $zi.FullName)
Write-Output ("Bytes: " + $zi.Length)

# --- 3. Liet ke entry trong zip + quet chinh sach Zero .bat/.cmd ---
Add-Type -AssemblyName System.IO.Compression.FileSystem
$archive = [System.IO.Compression.ZipFile]::OpenRead($zip)
$names = @()
foreach ($e in $archive.Entries) { $names += $e.FullName }
$archive.Dispose()

Write-Output ''
Write-Output '=== ZIP ENTRIES ==='
$names | Sort-Object | ForEach-Object { Write-Output ("  " + $_) }
Write-Output ("Entry count: " + $names.Count)

$badInZip = @($names | Where-Object { $_ -like '*.bat' -or $_ -like '*.cmd' })
Write-Output ("BAT/CMD in zip: " + $badInZip.Count)
if ($badInZip.Count -gt 0) { $badInZip | ForEach-Object { Write-Output ("  !! " + $_) } }

$badInDir = @(Get-ChildItem -Path $root -Recurse -Force -Include *.bat, *.cmd -ErrorAction SilentlyContinue)
Write-Output ("BAT/CMD in dir: " + $badInDir.Count)
if ($badInDir.Count -gt 0) { $badInDir | ForEach-Object { Write-Output ("  !! " + $_.FullName) } }

Write-Output ''
Write-Output '=== SHA256 ==='
Get-FileHash 'C:\Users\Admin\Documents\local bot trade\release\ATH-Bot\ath_bot.exe' -Algorithm SHA256 |
    ForEach-Object { Write-Output ("  ath_bot.exe : " + $_.Hash) }
Get-FileHash $zip -Algorithm SHA256 |
    ForEach-Object { Write-Output ("  release zip : " + $_.Hash) }
