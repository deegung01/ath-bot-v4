$wsh = New-Object -ComObject WScript.Shell
$desktop = [System.Environment]::GetFolderPath('Desktop')
Write-Output "Desktop directory: $desktop"
$shortcutPath = Join-Path $desktop "ATH Bot Test.lnk"
Write-Output "Shortcut target would be: $shortcutPath"
