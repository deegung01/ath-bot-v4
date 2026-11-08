#!/usr/bin/env bash
# Dựng vỏ ATH Bot (và công cụ chẩn đoán). Go 1.22.5 nằm ở ~/go-toolchain (không cài system-wide).
set -euo pipefail
cd "$(dirname "$0")/.."

if ! command -v go >/dev/null 2>&1; then
  export PATH="$HOME/go-toolchain/go/bin:$PATH"
fi
go version

mkdir -p bin
echo "— go build ./... (kiểm tra mọi package)"
go build ./...
echo "— go test ./... (logic thuần)"
go test ./...
echo "— .exe GUI (không console, giữ symbols tránh Defender Bearfoos.A!ml): bin/ATH-Bot.exe"
go build -ldflags "-H=windowsgui" -o bin/ATH-Bot.exe ./cmd/ath-shell
echo "— công cụ chẩn đoán: bin/ath-drive.exe"
go build -o bin/ath-drive.exe ./cmd/ath-drive
ls -l bin/*.exe
