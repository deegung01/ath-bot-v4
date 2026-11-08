$env:PATH = "C:\Users\Admin\mingw64\bin;C:\Users\Admin\go-toolchain\go\bin;" + $env:PATH
Set-Location "C:\Users\Admin\Documents\local bot trade\bot_ban_moi\06_ma_van_hanh\shell"
Set-Location "cmd\ath-shell"
windres -i ath-bot.rc -O coff -o ath-bot.syso
if ($LASTEXITCODE -ne 0) {
    Write-Error "windres failed with code $LASTEXITCODE"
    exit 1
}
Set-Location "..\.."
go build -ldflags "-H=windowsgui" -o bin/ATH-Bot.exe ./cmd/ath-shell
if ($LASTEXITCODE -ne 0) {
    Write-Error "go build failed with code $LASTEXITCODE"
    exit 1
}
$file = Get-Item "bin\ATH-Bot.exe"
Write-Host "File created, size: $($file.Length)"
$stream = [System.IO.File]::OpenRead($file.FullName)
Write-Host "File OpenRead success, length: $($stream.Length)"
$stream.Close()
Write-Host "Clean read test passed 100%!"
