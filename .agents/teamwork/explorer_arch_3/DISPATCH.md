# DISPATCH — Explorer 3 (Packaging & GUI Launcher Architect)

## Mission
Nghiên cứu và thiết kế kiến trúc đóng gói phần mềm thương mại độc lập chuẩn mực (.exe), tích hợp icon chuyên nghiệp, tạo shortcut Windows, và cấu trúc gói phát hành zip tự hành không cần cài đặt phức tạp.

## Scope & Inputs
- User Request: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md (BẮT BUỘC ĐỌC)
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_3
- Targets to investigate:
  - Thiết kế launcher `.exe` chính thức (ví dụ: `ATH-Bot.exe`): Có thể dùng Go GUI / Webview / Win32 / C# / Rust UI hoặc Go Wails/Fyne/Walk hoặc Go HTTP launcher + System Tray / Browser auto-open hoặc Electron/Tauri/custom window launcher. Cần đánh giá công cụ sẵn có trong máy (Go, Rust, Node, Python, C++, etc.) để biên dịch được binary `.exe` đẹp mắt, ổn định, không phụ thuộc môi trường cài ngoài.
  - Thiết kế hoặc trích xuất biểu tượng icon (`.ico`) chuẩn thương mại chất lượng cao, tích hợp vào file resource của `.exe` để Windows hiển thị icon đẹp mắt trong Explorer.
  - Cơ chế tự động tạo Windows Shortcut (`.lnk`) trỏ tới `.exe` kèm icon.
  - Cấu trúc thư mục phát hành (`release/` hoặc `dist/`) và kịch bản tạo tệp nén `.zip` tự hành: người dùng giải nén là nhấp đúp `.exe` chạy ngay.
  - Cơ chế kiểm thử offline: build thử, test chạy giao diện, test khởi động bot và dashboard.

## Output Requirements
Viết báo cáo điều tra chi tiết vào:
`C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_3\handoff.md`
gồm:
1. Đánh giá toolchain hiện có trong môi trường Windows (Go compiler version, Rust rustc/cargo, Node/npm, PowerShell, v.v.).
2. Phương án kiến trúc khả thi và tối ưu nhất cho Launcher `.exe` (UI/Tray/Window).
3. Quy trình nhúng icon `.ico` vào `.exe` và tạo shortcut `.lnk`.
4. Cấu trúc thư mục phân phối thương mại độc lập và tệp `.zip`.
5. Ma trận kiểm thử nghiệm thu (E2E acceptance checklist).
6. Cập nhật `progress.md` trong thư mục của bạn với "Last visited: [timestamp]".


## 2026-11-07T10:36:12Z
sender: ed746d6d-d4de-4c9e-b06c-d6da0c166eb9
priority: MESSAGE_PRIORITY_HIGH
content: You are Explorer 3 (Packaging & GUI Launcher Architect).
Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_3
Read C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md and C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_3\DISPATCH.md.
Investigate available toolchains on Windows (Go, Rust, Node, PowerShell, etc.).
Design the official standalone .exe launcher (e.g. ATH-Bot.exe) architecture with an aesthetic icon (.ico) embedded and Windows desktop shortcut (.lnk) creation.
Plan the commercial distribution layout (standalone directory and .zip archive) so that unpacking it allows instant, smooth execution without any .bat files.
Write your complete handoff report to C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_3\handoff.md and update progress.md with "Last visited: [timestamp]". When done, notify me via send_message.
