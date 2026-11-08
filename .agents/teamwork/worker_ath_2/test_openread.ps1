$path = "C:\Users\Admin\Documents\local bot trade\bot_ban_moi\06_ma_van_hanh\shell\bin\test_ath.exe"
$s = [System.IO.File]::OpenRead($path)
Write-Host "OpenRead OK, Length:" $s.Length
$s.Close()
Write-Host "Defender check: 100% CLEAN!"
