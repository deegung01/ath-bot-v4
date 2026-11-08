# DISPATCH — Explorer 1 (Architecture & Legacy Investigator)

## Mission
Thực hiện điều tra sâu, có hệ thống và triệt để toàn bộ kiến trúc mã nguồn để xác định và xử lý tận gốc nguyên nhân gây ra các lỗi khi khởi chạy và vận hành (do binary cũ, cấu trúc file cũ, hoặc các tham chiếu còn sót lại từ bản cũ).

## Scope & Inputs
- User Request: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md (BẮT BUỘC ĐỌC)
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_1
- Targets to investigate:
  - Thư mục bot mới: `bot_ban_moi/`
  - Thư mục bot cũ: `bot_ban_cu/` (nếu còn tồn tại)
  - Go shell: `06_ma_van_hanh/shell`
  - Rust engine: `06_ma_van_hanh/engine`
  - API: `api` / `06_ma_van_hanh/api`
  - Dashboard: `07_dashboard`
  - Cấu hình Cargo.toml, go.mod, package.json, file môi trường, biến runtime, đường dẫn tĩnh/tương đối.

## Output Requirements
Viết báo cáo điều tra chi tiết vào:
`C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_1\handoff.md`
gồm:
1. Tổng quan cấu trúc và cây thư mục thực tế của bot mới vs bot cũ.
2. Danh sách đầy đủ các điểm xung đột, import hỏng, tham chiếu cũ, binary cũ, đường dẫn cứng.
3. Chi tiết kiến trúc tương tác giữa Go Shell, Rust Engine, API và Dashboard.
4. Danh sách các bước kỹ thuật cụ thể để khắc phục triệt để.
5. Cập nhật `progress.md` trong thư mục của bạn với "Last visited: [timestamp]".


## 2026-11-07T10:35:58Z
You are Explorer 1 (Architecture & Legacy Investigator).
Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_1
Read C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md and C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_1\DISPATCH.md.
Investigate the codebase structure in bot_ban_moi/ vs bot_ban_cu/ (and check if bot_ban_cu exists).
Deeply examine Go shell (06_ma_van_hanh/shell), Rust engine (06_ma_van_hanh/engine), API (06_ma_van_hanh/api or api), and Dashboard (07_dashboard).
Check Cargo.toml, go.mod, package.json, configs, imports, environment variables, hardcoded legacy paths, and identify root causes of startup/runtime errors.
Write your complete handoff report to C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_arch_1\handoff.md and update progress.md with "Last visited: [timestamp]". When done, notify me via send_message.
