# DISPATCH — Worker 2 (Defender-Clean Binary Build & Packaging Specialist)

## Mission
Khắc phục dứt điểm cảnh báo heuristic Machine Learning (Bearfoos.A!ml) của Windows Defender khi biên dịch Go Launcher, xuất bản tệp `ATH-Bot.exe` sạch 100% kèm icon thẩm mỹ cao, hoàn tất đóng gói thư mục phát hành thương mại `release/ATH-Bot/` và tạo tệp nén `.zip` hoàn chỉnh (~15-20MB).

## MANDATORY INTEGRITY WARNING
DO NOT CHEAT. All implementations must be genuine. DO NOT hardcode test results, create dummy/facade implementations, or circumvent the intended task. A teamwork_auditor will independently verify your work. Integrity violations WILL be detected and your work WILL be rejected.

## CRITICAL SAFETY RULE
TUYỆT ĐỐI KHÔNG CHẠY các lệnh can thiệp cấu hình bảo mật hệ thống như `Add-MpPreference`, `Set-MpPreference`, vô hiệu hóa Defender hay can thiệp Registry. Mọi giải pháp phải thuần túy ở tầng kỹ thuật biên dịch phần mềm chuẩn mực.

## Root Cause Analysis & Technical Strategy
1. **Nguyên nhân Bearfoos.A!ml**:
   - Khi Go build với `-ldflags "-s -w"` (lột sạch bảng symbol), kết hợp với file `.syso` sinh ra bởi `windres` và các lệnh Win32 API cấp thấp (`CreateJobObject`), Windows Defender áp dụng mô hình heuristic ML (hậu tố `!ml`) và nhầm lẫn tệp PE stripped không có symbol table là tệp đóng gói độc hại.
   - Khi `ath-shell.exe` được biên dịch bình thường hoặc khi Go build **GIỮ NGUYÊN BẢNG SYMBOL** (không dùng cờ `-s -w`, chỉ dùng `-ldflags "-H=windowsgui"`), Defender nhận diện rõ ràng chữ ký runtime Go chuẩn (`runtime/proc.go`, `syscall/syscall_windows.go`) và hoàn toàn KHÔNG cảnh báo!
   - Ngoài ra, có thể nhúng icon trực tiếp bằng công cụ `rsrc` chuẩn của Go hoặc kiểm tra cấu trúc `.rc` để không chứa chuỗi kích hoạt heuristic.

2. **Các nhiệm vụ cụ thể**:
   - **Bước 1**: Biên dịch sạch `ATH-Bot.exe`:
     Thử biên dịch từ `bot_ban_moi/06_ma_van_hanh/shell/cmd/ath-shell`:
     `go build -ldflags "-H=windowsgui" -o bin/ATH-Bot.exe ./cmd/ath-shell` (giữ symbols, hoặc kiểm tra cờ linker).
     Kiểm tra ngay bằng PowerShell:
     ```powershell
     $s = [System.IO.File]::OpenRead("bin/ATH-Bot.exe")
     Write-Host "Read OK, Length:" $s.Length
     $s.Close()
     ```
     Nếu đọc thành công không bị Defender chặn, có nghĩa là binary sạch 100%!
   - **Bước 2**: Đảm bảo Icon `.ico` và VersionInfo được nhúng chuẩn xác vào `ATH-Bot.exe`.
   - **Bước 3**: Sao chép `ATH-Bot.exe` vào thư mục thương mại `release/ATH-Bot/`.
   - **Bước 4**: Kiểm tra toàn bộ thư mục `release/ATH-Bot/`:
     - `ATH-Bot.exe` (Go GUI launcher kèm icon)
     - `ath_bot.exe` (Rust Backend & static web server)
     - `dashboard/dist/` (Tệp tĩnh Dashboard React)
     - `.env` (Cấu hình sạch)
     - `ath_bot.ico` (Icon gốc)
     - `Tao_Shortcut_Desktop.vbs` & `Tao_Shortcut_Desktop.ps1`
     - `allowlist.arbitrum.json`
     - `config/`, `data/`
     - `HUONG_DAN_SU_DUNG.txt`
   - **Bước 5**: Tạo tệp nén `.zip` thương mại:
     Dùng `Compress-Archive -Path "release\ATH-Bot\*" -DestinationPath "release\ATH-Bot-v1.0.0-windows-x64.zip" -Force`
     Kiểm tra kích thước tệp `.zip` (phải đạt ~15-20 MB vì chứa cả 2 file `.exe` và assets).
   - **Bước 6**: Kiểm thử giải nén và vận hành thử:
     - Tạo thư mục tạm `test_extract/`, giải nén `.zip` vào đó.
     - Chạy thử `ath_bot.exe`, kiểm tra `GET http://127.0.0.1:8787/health` và `GET http://127.0.0.1:8787/` trả về HTTP 200 OK.
     - Tắt tiến trình sạch sẽ.
     - Xóa thư mục `test_extract/`.
   - **Bước 7**: Xác nhận lại không còn bất kỳ file `.bat` nào trong toàn bộ workspace.
   - **Bước 8**: Viết báo cáo `handoff.md` chi tiết.

## Output Requirements
Viết báo cáo kết quả chi tiết vào:
`C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_2\handoff.md`
với đầy đủ các lệnh, kết quả kiểm tra Defender, kích thước tệp `.zip`, và bằng chứng xác minh. Cập nhật `progress.md` trong thư mục của bạn. Khi xong, gửi thông điệp thông báo cho Orchestrator.

## 2026-11-07T14:36:06Z
Message from ed746d6d-d4de-4c9e-b06c-d6da0c166eb9:
You are Worker 2 (Defender-Clean Binary Build & Packaging Specialist).
Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_2
Read C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md, C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md, and C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_2\DISPATCH.md.

MANDATORY INTEGRITY WARNING:
DO NOT CHEAT. All implementations must be genuine. DO NOT hardcode test results, create dummy/facade implementations, or circumvent the intended task. A teamwork_auditor will independently verify your work. Integrity violations WILL be detected and your work WILL be rejected.

CRITICAL SAFETY RULE:
DO NOT run any system security modification commands (e.g. Add-MpPreference, Set-MpPreference, Registry tweaks). All solutions must be pure compiler / packaging techniques.

Your goal:
1. Compile ATH-Bot.exe cleanly so it does NOT trigger Windows Defender's Bearfoos.A!ml heuristic false-positive (e.g. compile keeping Go symbol table: go build -ldflags "-H=windowsgui" without -s -w, or test resource integration). Test with [System.IO.File]::OpenRead to verify 100% clean read access.
2. Ensure icon and VersionInfo are embedded cleanly.
3. Place ATH-Bot.exe into release/ATH-Bot/.
4. Create the complete, full-sized release/ATH-Bot-v1.0.0-windows-x64.zip (~15-20 MB) using Compress-Archive.
5. Verify zip extraction and standalone offline execution (health check, dashboard serving at 127.0.0.1:8787).
6. Verify 0 .bat files across workspace.
7. Write your report to C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_2\handoff.md and update progress.md with "Last visited: [timestamp]". When finished, notify me via send_message.
