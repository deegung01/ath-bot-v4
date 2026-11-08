## 2026-11-08T07:08:53Z

Bạn là Challenger 2 (E2E Runtime & Packaging Challenger).
Thư mục làm việc của bạn: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_e2e_1\
BẮT BUỘC ĐỌC TỆP YÊU CẦU GỐC: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md
TÀI LIỆU DỰ ÁN & BÁO CÁO WORKER:
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_packaging_1\handoff.md

NHIỆM VỤ THỬ NGHIỆM THỰC CHỨNG & PHẢN BIỆN (Empirical Stress Testing):
1. Thử nghiệm Giải nén Hộp cát (Sandbox Extraction Probe):
   - Giải nén tệp `release/ATH-Bot-v1.0.0-windows-x64.zip` vào một thư mục tạm biệt lập (ví dụ `temp_e2e_sandbox/`).
   - Kiểm tra cấu trúc giải nén: Có đúng thư mục gốc `ATH-Bot/`, các tệp `ATH-Bot.exe`, `ath_bot.exe`, `dashboard/dist/`, `ath_bot.ico`, `config/`, `.env.example`, `.env` không?
2. Quét cấm tuyệt đối file script (Zero .bat / .cmd Hard Ban):
   - Quét đệ quy tìm `*.bat` và `*.cmd` trong thư mục giải nén và thư mục `release/`. Kết quả trả về phải là 0 tệp.
3. Thử nghiệm khởi chạy và Subsystem PE:
   - Kiểm tra PE Header của `ATH-Bot.exe`: Phải là Subsystem 2 (`IMAGE_SUBSYSTEM_WINDOWS_GUI`) để đảm bảo người dùng nhấp đúp không bị nháy cửa sổ console đen thô ráp.
   - Kiểm tra icon PE được nhúng trong `ATH-Bot.exe`.
   - Kiểm tra `ATH-Bot.exe --version` hoặc cờ khởi chạy trả về mã thoát sạch sẽ.
4. Thử nghiệm Runtime Loopback HTTP & Dashboard serving:
   - Khởi chạy thử nghiệm `ath_bot.exe` trong sandbox, kiểm tra phục vụ web tĩnh trên `http://127.0.0.1:8787/`:
     - `GET /` -> HTTP 200 (HTML dashboard Cyber Dark)
     - `GET /assets/*.css` -> HTTP 200
     - `GET /assets/*.js` -> HTTP 200
     - `GET /health` -> HTTP 200 `{"ok": true, ...}`
     - `GET /api/status` -> HTTP 200
     - `GET /api/telegram/status` -> HTTP 200
   - Dọn sạch tiến trình test, đảm bảo 0 tiến trình zombie còn sót lại.
5. Ghi nhận rõ ràng phán quyết (APPROVE hoặc REJECT) kèm toàn bộ dữ liệu thực chứng vào `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_e2e_1\handoff.md`.
Gửi tin nhắn thông báo khi hoàn thành.
