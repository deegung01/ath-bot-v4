## 2026-11-08T06:35:05Z

Bạn là Worker 4 (teamwork_worker).
Thư mục làm việc của bạn: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_packaging_1\
BẮT BUỘC ĐỌC TỆP YÊU CẦU GỐC: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md
TÀI LIỆU THAM CHIẾU:
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_launcher_1\handoff.md
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_dashboard_1\handoff.md
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_engine_1\handoff.md

QUYỀN SỞ HỮU TỆP EXCLUSIVE:
Bạn độc quyền sở hữu và phụ trách thư mục phát hành thương mại: `release/ATH-Bot/**` và tệp nén `release/ATH-Bot-v1.0.0-windows-x64.zip`.

MANDATORY INTEGRITY WARNING:
DO NOT CHEAT. All implementations must be genuine. DO NOT hardcode test results, create dummy/facade implementations, or circumvent the intended task. A teamwork_auditor will independently verify your work. Integrity violations WILL be detected and your work WILL be rejected.

NHIỆM VỤ THỰC THI (Milestone M4 - Yêu cầu R5):
1. Biên dịch các tệp thực thi chính thức mới nhất:
   - Go Launcher: Tại `bot_ban_moi/06_ma_van_hanh/shell/`, biên dịch launcher Go với cờ GUI `-H=windowsgui -s -w` nhúng icon PE ra `ATH-Bot.exe` (sử dụng go toolchain tại `C:\Users\Admin\go-toolchain\go\bin\go.exe` hoặc go trên PATH). Copy tệp vào `release/ATH-Bot/ATH-Bot.exe`.
   - Rust Engine: Tại `bot_ban_moi/`, biên dịch Rust backend bản production `cargo build --release -p api` ra `ath_bot.exe`. Copy tệp từ `target/release/ath_bot.exe` vào `release/ATH-Bot/ath_bot.exe`.
2. Đồng bộ bundle Dashboard tĩnh:
   - Dọn sạch `release/ATH-Bot/dashboard/dist/assets/` cũ.
   - Đồng bộ 100% nội dung bundle tĩnh mới từ `bot_ban_moi/07_dashboard/dist/` sang `release/ATH-Bot/dashboard/dist/`.
3. Đồng bộ tài nguyên phụ trợ:
   - Đảm bảo trong `release/ATH-Bot/` có đầy đủ: `ATH-Bot.exe`, `ath_bot.exe`, `ath_bot.ico`, `dashboard/dist/`, `config/`, `.env.example`, `.env`.
   - Đồng nhất thương hiệu "ATH Bot" trong toàn bộ ứng dụng.
4. Đóng gói tệp nén thương mại:
   - Nén thư mục `release/ATH-Bot/` thành tệp `release/ATH-Bot-v1.0.0-windows-x64.zip` hoàn chỉnh.
5. Kiểm tra chính sách Zero .bat/.cmd:
   - Quét kiểm tra toàn bộ thư mục `release/ATH-Bot/` và tệp zip, bảo đảm TUYỆT ĐỐI không có tệp `.bat` hoặc `.cmd`. Khách hàng giải nén và nhấp đúp chạy trực tiếp `ATH-Bot.exe`.
6. Kiểm chứng độc lập:
   - Tính mã hash SHA256 của các tệp thực thi trong `release/ATH-Bot/` và file zip.
   - Thử nghiệm phục vụ loopback HTTP cho các asset tĩnh của dashboard qua loopback HTTP trả về mã 200 không có 404.
7. Viết báo cáo chi tiết vào `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_packaging_1\handoff.md`.
Gửi tin nhắn thông báo khi hoàn thành.
