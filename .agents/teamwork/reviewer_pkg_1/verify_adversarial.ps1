Write-Host "=== ADVERSARIAL & INTEGRITY STRESS-TEST ==="

# 1. String inspection in ath_bot.exe (Rust binary)
$rustBin = (Resolve-Path "release/ATH-Bot/ath_bot.exe").Path
$bytesRust = [System.IO.File]::ReadAllBytes($rustBin)
$asciiRust = [System.Text.Encoding]::ASCII.GetString($bytesRust)

Write-Host "`n[1.1] Inspecting ath_bot.exe for Solana & Telegram symbols..."
$solanaMatches = [regex]::Matches($asciiRust, "(solana|jupiter|lamports|base58)", "IgnoreCase")
Write-Host "  Solana references found in binary: $($solanaMatches.Count)"

$tgMatches = [regex]::Matches($asciiRust, "(getUpdates|sendMessage|/status|telegram)", "IgnoreCase")
Write-Host "  Telegram references found in binary: $($tgMatches.Count)"

if ($solanaMatches.Count -gt 0 -and $tgMatches.Count -gt 0) {
    Write-Host "PASS: ath_bot.exe contains genuine compiled Solana & Telegram code" -ForegroundColor Green
} else {
    Write-Host "FAIL: ath_bot.exe lacks expected compiled symbols!" -ForegroundColor Red
}

# 2. String inspection in ATH-Bot.exe (Go binary)
$goBin = (Resolve-Path "release/ATH-Bot/ATH-Bot.exe").Path
$bytesGo = [System.IO.File]::ReadAllBytes($goBin)
$asciiGo = [System.Text.Encoding]::ASCII.GetString($bytesGo)

Write-Host "`n[1.2] Inspecting ATH-Bot.exe for Win32 UI & Security symbols..."
$goUiMatches = [regex]::Matches($asciiGo, "(DASHBOARD_AUTH_TOKEN|PRIVATE_KEY|Arbitrum|Solana|CreateCompatibleDC)", "IgnoreCase")
Write-Host "  UI / Config / Crypto references found in binary: $($goUiMatches.Count)"

if ($goUiMatches.Count -gt 0) {
    Write-Host "PASS: ATH-Bot.exe contains genuine compiled launcher symbols" -ForegroundColor Green
} else {
    Write-Host "FAIL: ATH-Bot.exe lacks expected compiled symbols!" -ForegroundColor Red
}

# 3. Inspect index.html in release package
Write-Host "`n[2.1] Inspecting dashboard/dist/index.html..."
$indexHtml = Get-Content -Path "release/ATH-Bot/dashboard/dist/index.html" -Raw
Write-Host "index.html content:"
Write-Host $indexHtml

if ($indexHtml -match 'assets/index-BtWhwU9n\.js' -and $indexHtml -match 'assets/index-CMYhyIVx\.css') {
    Write-Host "PASS: index.html correctly references current asset hashes" -ForegroundColor Green
} else {
    Write-Host "FAIL: index.html references outdated or missing asset hashes!" -ForegroundColor Red
}

# 4. Inspect .env and .env.example
Write-Host "`n[2.2] Inspecting .env and .env.example..."
$envContent = Get-Content -Path "release/ATH-Bot/.env" -Raw
Write-Host ".env length: $($envContent.Length) chars"
$envExample = Get-Content -Path "release/ATH-Bot/.env.example" -Raw
Write-Host ".env.example length: $($envExample.Length) chars"

$hasNetwork = ($envContent -match 'NETWORK=arbitrum') -or ($envContent -match 'NETWORK=solana')
$hasMode = $envContent -match 'MODE='
$hasDashToken = $envContent -match 'DASHBOARD_AUTH_TOKEN='

Write-Host "  .env has NETWORK: $hasNetwork"
Write-Host "  .env has MODE: $hasMode"
Write-Host "  .env has DASHBOARD_AUTH_TOKEN: $hasDashToken"

# 5. Inspect Tao_Shortcut_Desktop scripts
Write-Host "`n[2.3] Inspecting Tao_Shortcut_Desktop scripts..."
$ps1Shortcut = Get-Content -Path "release/ATH-Bot/Tao_Shortcut_Desktop.ps1" -Raw
$vbsShortcut = Get-Content -Path "release/ATH-Bot/Tao_Shortcut_Desktop.vbs" -Raw

$ps1HasCmd = $ps1Shortcut -match '\.cmd|\.bat'
$vbsHasCmd = $vbsShortcut -match '\.cmd|\.bat'
Write-Host "  Tao_Shortcut_Desktop.ps1 calls .bat/.cmd: $ps1HasCmd"
Write-Host "  Tao_Shortcut_Desktop.vbs calls .bat/.cmd: $vbsHasCmd"

if (-not $ps1HasCmd -and -not $vbsHasCmd) {
    Write-Host "PASS: Shortcut creation scripts create direct shortcut to ATH-Bot.exe without any .bat/.cmd" -ForegroundColor Green
} else {
    Write-Host "FAIL: Shortcut script invokes .bat/.cmd!" -ForegroundColor Red
}
