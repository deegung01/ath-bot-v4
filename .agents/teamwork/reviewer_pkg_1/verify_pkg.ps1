Write-Host "=== 1. RELEASE DIRECTORY STRUCTURE ==="
Get-ChildItem -Path "release/ATH-Bot" -Recurse | Select-Object FullName, Length, LastWriteTime | Format-Table -AutoSize

Write-Host "`n=== 2. ZIP ARCHIVE CONTENT ==="
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zipPath = (Resolve-Path "release/ATH-Bot-v1.0.0-windows-x64.zip").Path
$zip = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
$zip.Entries | Select-Object FullName, Length, CompressedLength, LastWriteTime | Format-Table -AutoSize
$zipCount = $zip.Entries.Count
Write-Host "Total entries in zip: $zipCount"
$zip.Dispose()
