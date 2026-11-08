#!/usr/bin/env bash
# watchdog-hang.sh — bắt lỗi "vỏ mở lên nhưng ĐỨNG" (intermittent) và lưu bằng chứng.
# Mỗi lần thử: mở vỏ (có ARGX_SHELL_DIAG để dump goroutine), chờ 6s, ping luồng UI.
# Không phản hồi ⇒ lưu dump + log NGAY (đó là bằng chứng chỗ đứng).
set -u
cd "C:/Users/Admin/Documents/local bot trade/shell" || exit 1
EV="${1:-/c/Users/Admin/AppData/Local/hermes/profiles/code/cache/scratch/p8-2/evidence}"
mkdir -p "$EV"
ROOT_ARG='C:\Users\Admin\AppData\Local\Temp\argx-fakeproj'
for i in $(seq 1 "${2:-6}"); do
  ./bin/argx-drive.exe reap ArgxShellMainWindow >/dev/null 2>&1
  sleep 1
  rm -f bin/logs/goroutines.txt bin/logs/shell.log
  powershell -NoProfile -Command "\$env:ARGX_SHELL_DIAG='5'; Start-Process -FilePath 'C:\Users\Admin\Documents\local bot trade\shell\bin\argx-shell.exe' -ArgumentList '--root','$ROOT_ARG' | Out-Null" >/dev/null 2>&1
  sleep 6
  out="$(timeout 10 ./bin/argx-drive.exe ping ArgxShellMainWindow 2>&1 | tail -1)"
  echo "lần $i: $out"
  case "$out" in
    *responding=true*) echo "  → OK" ;;
    *)
      echo "  → ĐỨNG! lưu bằng chứng"
      cp bin/logs/goroutines.txt "$EV/hang-goroutines-$i.txt" 2>/dev/null
      cp bin/logs/shell.log "$EV/hang-shelllog-$i.txt" 2>/dev/null
      ;;
  esac
done
./bin/argx-drive.exe reap ArgxShellMainWindow >/dev/null 2>&1
