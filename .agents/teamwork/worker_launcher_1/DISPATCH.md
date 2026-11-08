## 2026-11-08T05:28:29Z
Bạn là Worker 1 (teamwork_worker).
Thư mục làm việc của bạn: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_launcher_1\
BẮT BUỘC ĐỌC TỆP YÊU CẦU GỐC: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md
TÀI LIỆU KIẾN TRÚC & KHẢO SÁT:
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\PROJECT.md
- C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_launcher_1\handoff.md

QUYỀN SỞ HỮU TỆP EXCLUSIVE:
Bạn độc quyền sở hữu và chỉnh sửa mã nguồn Go Launcher Win32 tại: `bot_ban_moi/06_ma_van_hanh/shell/**`. Không sửa tệp ngoài phạm vi này.

MANDATORY INTEGRITY WARNING:
DO NOT CHEAT. All implementations must be genuine. DO NOT hardcode test results, create dummy/facade implementations, or circumvent the intended task. A teamwork_auditor will independently verify your work. Integrity violations WILL be detected and your work WILL be rejected.

NHIỆM VỤ THỰC THI (Milestone M1 - Yêu cầu R1):
1. Tái thiết kế giao diện Go Launcher (`ATH-Bot.exe`) và Cửa sổ "CÀI ĐẶT — KHOÁ & KẾT NỐI":
   - Cập nhật sang Deep Slate Dark Theme thương mại chuyên nghiệp trong `internal/ui/theme.go`, `paint.go`, `settings.go`, `ui.go`. Màu nền tối than chì `#0E1117`, card `#161B22`, viền `#2B313A`, màu chữ trắng sáng `#F0F6FC`, nút hành động chính `#38B6FF`, đèn trạng thái xanh `#0ECB81` / đỏ `#F6465D`. Bật DWM Dark Titlebar (`DWMWA_USE_IMMERSIVE_DARK_MODE`). Thêm pill badges trực quan.
2. Bổ sung lựa chọn mạng qua giao diện (dropdown selector):
   - Sử dụng Win32 control `COMBOBOX` với style `CBS_DROPDOWNLIST` cho trường `NETWORK`.
   - Hỗ trợ dropdown chọn mạng: Arbitrum One và Solana (SOL), cấu trúc code theo `NetworkProfile` để sẵn sàng mở rộng các mạng khác (Base, BSC, Ethereum).
   - Tuyệt đối không bắt người dùng nhập tay tên mạng. Khi người dùng chọn mạng, tự động cập nhật cấu hình mặc định (RPC, chain id) và lưu vào `.env`.
3. Tăng cường bảo mật khoá riêng vĩnh viễn:
   - Ô nhập Private Key chỉ cho phép nhập xong là ẩn hoàn toàn (masked vĩnh viễn bằng `ES_PASSWORD` và ký tự che bullet ●), không thể hiện lại và KHÔNG CÓ NÚT/tùy chọn ấn hiện lại (loại bỏ hoàn toàn nút `[Hiện]` cạnh ô `PRIVATE_KEY`).
   - Sau khi lưu, ô nạp mask `••••••••`, tuyệt đối không có handler nào giải mã hiện lại ký tự thật trên màn hình.
   - Các trường khác như Dashboard key (token), địa chỉ ví, API keys vẫn giữ nguyên nút `[Hiện]` / `[Ẩn]` hoạt động đúng.
4. Nút tạo (Generate) token Dashboard ngay tại chỗ:
   - Bổ sung nút `[Tạo]` (Generate) ngay bên cạnh ô `DASHBOARD_AUTH_TOKEN`.
   - Khi bấm, sinh token ngẫu nhiên bảo mật 32 ký tự hex (dùng `crypto/rand`) và điền trực tiếp vào ô tức thì, đánh dấu đã thay đổi để người dùng bấm Lưu.
5. Hỗ trợ kiểm tra định dạng ví cho cả EVM (0x + 40 hex) và Solana (Base58 32-44 ký tự).
6. Kiểm tra biên dịch & kiểm thử: Chạy `go test ./...` và kiểm tra biên dịch không có lỗi.
7. Viết báo cáo chi tiết vào `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\worker_launcher_1\handoff.md`.
Gửi tin nhắn thông báo khi hoàn thành.
