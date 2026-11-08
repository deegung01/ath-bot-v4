<#
==============================================================================
TIỆN ÍCH TẠO LỐI TẮT DESKTOP — ATH BOT (COMMERCIAL EDITION)
Native PowerShell Script — Tuyệt đối KHÔNG dùng file .bat
==============================================================================
#>
$ErrorActionPreference = "Stop"

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$DesktopDir = [System.Environment]::GetFolderPath('Desktop')
$ExePath = Join-Path $ScriptDir "ATH-Bot.exe"
$IconPath = Join-Path $ScriptDir "ath_bot.ico"
$ShortcutPath = Join-Path $DesktopDir "ATH Bot.lnk"

if (-not (Test-Path $ExePath)) {
    Write-Host "LỖI: Không tìm thấy tệp ATH-Bot.exe tại: $ScriptDir" -ForegroundColor Red
    exit 1
}

$WshShell = New-Object -ComObject WScript.Shell
$Shortcut = $WshShell.CreateShortcut($ShortcutPath)
$Shortcut.TargetPath = $ExePath
$Shortcut.WorkingDirectory = $ScriptDir
if (Test-Path $IconPath) {
    $Shortcut.IconLocation = "$IconPath,0"
} else {
    $Shortcut.IconLocation = "$ExePath,0"
}
$Shortcut.Description = "ATH Bot — Phần Mềm Giao Dịch Tự Động Chuyên Nghiệp"
$Shortcut.Save()

Write-Host "============================================================" -ForegroundColor Cyan
Write-Host " ATH BOT — TẠO LỐI TẮT DESKTOP THÀNH CÔNG!" -ForegroundColor Green
Write-Host "============================================================" -ForegroundColor Cyan
Write-Host "• Tệp thực thi: $ExePath"
Write-Host "• Lối tắt:      $ShortcutPath"
Write-Host "`nBây giờ bạn có thể nhấp đúp biểu tượng ATH Bot trên màn hình Desktop để khởi động.`n"
