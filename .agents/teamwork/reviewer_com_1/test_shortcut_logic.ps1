$wsh = New-Object -ComObject WScript.Shell
$scPath = Join-Path $PSScriptRoot "test_shortcut.lnk"
$sc = $wsh.CreateShortcut($scPath)
$sc.TargetPath = (Resolve-Path "release\ATH-Bot\ATH-Bot.exe").Path
$sc.WorkingDirectory = (Resolve-Path "release\ATH-Bot").Path
$sc.IconLocation = ((Resolve-Path "release\ATH-Bot\ath_bot.ico").Path + ",0")
$sc.Description = "ATH Bot - Commercial Edition"
$sc.Save()

$read = $wsh.CreateShortcut($scPath)
Write-Host "Created Shortcut Target: $($read.TargetPath)"
Write-Host "Created Shortcut WorkingDir: $($read.WorkingDirectory)"
Write-Host "Created Shortcut Icon: $($read.IconLocation)"
Remove-Item $scPath -Force
Write-Host "Shortcut test SUCCESS!"
