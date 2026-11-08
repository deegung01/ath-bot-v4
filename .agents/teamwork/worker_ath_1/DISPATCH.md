# DISPATCH — Worker 1 (Core Implementation & Packaging Engineer)

## Mission
Thực hiện toàn bộ các bước khắc phục lỗi mã nguồn cũ, loại bỏ 100% file .bat, biên dịch mới các binary native (Go Shell GUI và Rust Core API), nhúng icon chuyên nghiệp, tạo shortcut Windows, và đóng gói bộ cài thương mại độc lập (.zip và thư mục release sẵn sàng) theo đúng chuẩn kiến trúc.

## MANDATORY INTEGRITY WARNING
DO NOT CHEAT. All implementations must be genuine. DO NOT hardcode test results, create dummy/facade implementations, or circumvent the intended task. A teamwork_auditor will independently verify your work. Integrity violations WILL be detected and your work WILL be rejected.

## Scope & Inputs
- User Request: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md (BẮT BUỘC ĐỌC)
- Project Master Spec: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
- Explorer 1 Report: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_1\handoff.md
- Explorer 2 Report: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_2\handoff.md
- Explorer 3 Report: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_3\handoff.md
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_1

## Toolchain Paths (Đã xác thực trên máy)
- Go: `C:\Users\Admin\go-toolchain\go\bin\go.exe` (đặt `GOTOOLCHAIN=local`, `GOPROXY=off`)
- Cargo/Rust: `C:\Users\Admin\.cargo\bin\cargo.exe` (giữ `jobs=2` để không tràn RAM)
- MinGW/GCC & windres: `C:\Users\Admin\mingw64\bin\gcc.exe`, `windres.exe`
- Node & npm: `C:\Program Files\nodejs\node.exe`, `npm.cmd`
- Python: `C:\Users\Admin\AppData\Local\Programs\Python\Python314\python.exe`

## Detailed Implementation Tasks
1. **Khắc phục lỗi mã nguồn Go Shell**:
   - Sửa dòng 162 trong `bot_ban_moi/06_ma_van_hanh/shell/internal/ui/design_test.go`: Đổi `..\..\cmd\argx-shell\main.go` thành `..\..\cmd\ath-shell\main.go`.
   - Sửa `bot_ban_moi/06_ma_van_hanh/shell/scripts/build.sh`: Đổi `argx-shell` thành `ath-shell`.
   - Cập nhật thông điệp và nhãn trong Go shell (`internal/ui/ui.go`) để hiển thị chuẩn `ATH-Bot.exe` và `ath_bot.exe`.
   - Chạy kiểm tra: `go test ./internal/...` trong `06_ma_van_hanh/shell` đảm bảo pass.

2. **Biên dịch Dashboard Bundle**:
   - Chạy `npm run build` trong `bot_ban_moi/07_dashboard` để tạo tệp tĩnh tối ưu tại `07_dashboard/dist`.

3. **Biên dịch Rust Core Release Binary**:
   - Chạy `cargo build --release -p api --manifest-path "bot_ban_moi/Cargo.toml"`
   - Thu được `bot_ban_moi/target/release/api.exe`.
   - Đổi tên hoặc copy thành `ath_bot.exe`.

4. **Tạo Icon thẩm mỹ cao & Nhúng Resource PE**:
   - Tạo biểu tượng đa kích thước `ath_bot.ico` (256x256, 128x128, 64x64, 48x48, 32x32, 16x16 32-bit RGBA) với thiết kế hiện đại, tinh tế dành cho bot giao dịch tài chính.
   - Tạo file `.rc` (Resource Script) khai báo icon và PE VersionInfo (Product Name: "ATH Bot", Version: 1.0.0.0, Company: "ATH Trading Systems").
   - Biên dịch bằng `windres.exe` thành file COFF `rsrc.syso` (hoặc `ath_bot.syso`) đặt trong thư mục package `cmd/ath-shell`.

5. **Biên dịch Launcher Native Go GUI (`ATH-Bot.exe`)**:
   - Biên dịch từ `cmd/ath-shell` với cờ `-ldflags "-H=windowsgui -s -w"` để sinh ra `ATH-Bot.exe` có icon nhúng sẵn, không console window, kiểm soát tiến trình bằng Win32 Job Object.

6. **Loại bỏ triệt để và vĩnh viễn 100% file .bat**:
   - Xóa `C:\Users\Admin\Documents\local bot trade\CHAY_ATH_BOT.bat`.
   - Xóa `C:\Users\Admin\Documents\local bot trade\MO_GIAO_DIEN_DASHBOARD.bat`.
   - Quét toàn bộ repository để đảm bảo không còn bất kỳ file `.bat` nào.

7. **Tạo Cơ chế Shortcut Desktop**:
   - Tạo tiện ích/kịch bản tạo shortcut tự động không dùng .bat (sử dụng VBScript / PowerShell script native hoặc tích hợp trong Launcher) để tạo `ATH Bot.lnk` trên Desktop với icon `ath_bot.ico`.

8. **Đóng gói Thư mục Phát hành Thương mại & Tệp Nén .ZIP**:
   - Xây dựng thư mục thương mại hoàn chỉnh: `release/ATH-Bot/` (hoặc `dist/ATH-Bot/`) gồm:
     - `ATH-Bot.exe` (Launcher GUI chính, kèm icon)
     - `ath_bot.exe` (Rust Backend Engine & API Server)
     - `dashboard/dist/` (Tệp tĩnh Dashboard)
     - `.env` (Cấu hình chuẩn, PAPER mode an toàn, loopback 127.0.0.1:8787)
     - `ath_bot.ico` (Icon gốc)
     - `Tao_Shortcut_Desktop.vbs` (Tiện ích tạo shortcut ra Desktop nhanh chóng không cần mở console)
     - `HUONG_DAN_SU_DUNG.txt` (Hướng dẫn chi tiết, chuyên nghiệp)
   - Nén thư mục trên thành `ATH-Bot-v1.0.0-windows-x64.zip` (sử dụng PowerShell `Compress-Archive` hoặc bsdtar).

9. **Chạy các bài kiểm tra xác minh**:
   - Kiểm tra `cargo check --workspace`
   - Kiểm tra `cargo test -p engine`
   - Kiểm tra `go test`
   - Kiểm tra quét file `.bat` (0 file)
   - Kiểm tra tính độc lập của gói release: thử chạy kiểm tra `--print-config` hoặc probe health check.

## Output Requirements
Viết báo cáo kết quả chi tiết vào:
`C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_1\handoff.md`
với đầy đủ các lệnh đã chạy, kết quả đầu ra, đường dẫn các tệp đã tạo, và bằng chứng xác minh. Cập nhật `progress.md` trong thư mục của bạn. Khi xong, gửi thông điệp thông báo cho Orchestrator.


## 2026-11-07T11:33:16Z
[Message] timestamp=2026-11-07T11:33:16Z sender=ed746d6d-d4de-4c9e-b06c-d6da0c166eb9 priority=MESSAGE_PRIORITY_HIGH content=You are Worker 1 (Core Implementation & Packaging Engineer).
Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_1
Read C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md, C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md, and C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_1\DISPATCH.md.
Also read handoffs from:
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_1\handoff.md
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_2\handoff.md
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_3\handoff.md

MANDATORY INTEGRITY WARNING:
DO NOT CHEAT. All implementations must be genuine. DO NOT hardcode test results, create dummy/facade implementations, or circumvent the intended task. A teamwork_auditor will independently verify your work. Integrity violations WILL be detected and your work WILL be rejected.

Implement all tasks detailed in DISPATCH.md:
1. Fix Go Shell test (design_test.go:162) and build.sh.
2. Build Dashboard React bundle (07_dashboard/dist).
3. Compile Rust Core release binary (ath_bot.exe).
4. Create multi-resolution icon (ath_bot.ico) and compile .syso resource with windres.
5. Compile native Go GUI launcher ATH-Bot.exe with embedded icon and -H=windowsgui.
6. Delete 100% of .bat files (CHAY_ATH_BOT.bat, MO_GIAO_DIEN_DASHBOARD.bat).
7. Create Desktop shortcut creation utility.
8. Assemble standalone commercial release directory (release/ATH-Bot/) and zip archive (ATH-Bot-v1.0.0-windows-x64.zip).
9. Run all verification builds/tests and record full output.

Write your report to C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_1\handoff.md and update progress.md with "Last visited: [timestamp]". When finished, notify me via send_message.
