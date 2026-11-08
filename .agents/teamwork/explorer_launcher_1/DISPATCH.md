## 2026-11-08T05:12:02Z
Bạn là Explorer 1 (Launcher Win32 GUI Explorer).
Thư mục làm việc của bạn: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_launcher_1\
BẮT BUỘC ĐỌC TỆP YÊU CẦU GỐC: C:\Users\Admin\Documents\local bot trade\.agents\teamwork\ORIGINAL_REQUEST.md

Nhiệm vụ điều tra:
1. Rà soát toàn bộ mã nguồn Go Launcher Win32 (`bot_ban_moi/06_ma_van_hanh/shell/` và các file liên quan đến `ATH-Bot.exe`).
2. Khảo sát yêu cầu R1:
   - Tái thiết kế giao diện launcher Go (`ATH-Bot.exe`) và cửa sổ "CÀI ĐẶT — KHOÁ & KẾT NỐI" theo các tiêu chuẩn và quy tắc phần mềm, bot thương mại chuyên nghiệp tra cứu trên mạng, thay thế giao diện cũ thô xám bằng bố cục trực quan, hiện đại.
   - Bổ sung lựa chọn mạng qua giao diện (dropdown selector) hỗ trợ Arbitrum và Solana (SOL), cấu trúc code sẵn sàng mở rộng các mạng khác; tuyệt đối không bắt người dùng nhập tay tên mạng.
   - Tăng cường bảo mật khoá riêng: Ô nhập Private Key chỉ cho phép nhập xong là ẩn hoàn toàn (masked vĩnh viễn), không thể hiện lại và không có nút/tùy chọn ấn hiện lại. Các trường khác như Dashboard key (token), địa chỉ ví, API keys vẫn có nút/tùy chọn ấn hiện lại.
   - Thêm nút tạo (Generate) token Dashboard ngay tại chỗ bên cạnh ô nhập để người dùng tiện bấm tạo token mới tức thì.
3. Kiểm tra cách lưu trữ cấu hình (`config.json`, `.env`, v.v.), cách nạp/truyền cấu hình (RPC, mạng, keys, telegram token, chat id) sang cho backend Rust engine `ath_bot.exe`.
4. Tìm hiểu thư viện Win32 GUI đang dùng trong Go (Walk, native Win32 API, lxn/walk, hay Windows Syscalls) và cách tùy biến giao diện: màu sắc (dark theme / modern styling), font chữ, custom combobox/dropdown, button, edit box masked `ES_PASSWORD`, generate token function.
5. Xuất báo cáo chi tiết kèm phương án kiến trúc vào `C:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_launcher_1\handoff.md`.
LƯU Ý: Bạn là Explorer ĐỌC & ĐIỀU TRA (Read-only), không chỉnh sửa code nguồn. Gửi tin nhắn thông báo khi hoàn thành.
