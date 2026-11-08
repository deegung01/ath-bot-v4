# DISPATCH — Challenger 2 (E2E Commercial Packaging & Offline Runtime Challenger)

## Mission
Thực hiện kiểm thử thực nghiệm đối kháng (empirical verification):
1. Độc lập giải nén gói phát hành `release/ATH-Bot-v1.0.0-windows-x64.zip` vào một thư mục tạm biệt lập (sandbox).
2. Kiểm tra tính độc lập (standalone) của gói giải nén: không cần cài đặt Node.js/npm, không cần Golang hay Rust toolchain tại runtime.
3. Khởi chạy thử nghiệm backend/API từ thư mục giải nén, kiểm tra các endpoint qua HTTP client:
   - `GET http://127.0.0.1:8787/health` -> 200 OK
   - `GET http://127.0.0.1:8787/` -> 200 OK (trả về HTML React dashboard với tiêu đề ATH Bot)
   - `GET http://127.0.0.1:8787/api/status` -> 200 OK
4. Dừng tiến trình và xác nhận không có tiến trình zombie treo port `8787`.
5. Đưa ra phán quyết: APPROVE hoặc REQUEST_CHANGES.

## Scope & Inputs
- User Request: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md (BẮT BUỘC ĐỌC)
- Project Master Spec: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
- Worker 2 Handoff: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_ath_2\handoff.md
- Release Zip: C:\Users\Admin\Documents\local bot trade\release\ATH-Bot-v1.0.0-windows-x64.zip
- Working directory: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_com_2

## Challenge Requirements
1. Tạo thư mục tạm (ví dụ `chal2_test_extract/`), giải nén `release/ATH-Bot-v1.0.0-windows-x64.zip` bằng Python `zipfile` hoặc PowerShell `Expand-Archive`.
2. Kiểm tra kích thước và danh sách file giải nén (phải đầy đủ `ATH-Bot.exe`, `ath_bot.exe`, `dashboard/dist/`, `.env`, `ath_bot.ico`, `Tao_Shortcut_Desktop.vbs`, `Tao_Shortcut_Desktop.ps1`, `HUONG_DAN_SU_DUNG.txt`).
3. Khởi chạy `ath_bot.exe` độc lập trong sandbox, query các endpoint, ghi nhận HTTP Status và response body.
4. Chấm dứt tiến trình kiểm thử một cách an toàn và dọn dẹp thư mục tạm.
5. Đưa ra phán quyết: APPROVE nếu 100% kiểm thử đạt yêu cầu, hoặc REQUEST_CHANGES.

## Output Requirements
Viết báo cáo vào: `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\challenger_com_2\handoff.md`. Khi xong, gửi thông điệp thông báo cho Orchestrator.
