# HƯỚNG DẪN WORKFLOW MULTI-AGENT CHO DỰ ÁN TRADING BOT

## 1. Kiến trúc phân quyền (Hierarchy)
- **Architect (Lead / Orchestrator)**:
  - Tiếp nhận yêu cầu từ người dùng.
  - Phân tích rủi ro, đọc spec (`05_spec/ARG-X_v5_1-R3-Local-Edition.md`).
  - Lập checklist phân rã task nguyên tử.
- **Researcher (Điều tra / Khảo sát)**:
  - Read-only: Định vị file, tra cứu symbol, đọc dữ liệu nến (`04_du_lieu`), đọc log backtest (`01_bao_cao`).
  - Không chỉnh sửa file nguồn.
- **Trading-Bot-Coder (Kỹ sư triển khai)**:
  - Triển khai code từng module nhỏ (Rust engine, Axum API, Vite Dashboard).
  - Tối ưu RAM (build jobs = 2, không lạm dụng allocation).
- **QA-Reviewer (Kiểm định độc lập)**:
  - Chạy `cargo test`, script kiểm tra số liệu (`verify_from_csv.py`).
  - Kiểm tra các cổng an toàn (Economic Gates §61, Breaker §62).
  - Nghiệm thu trước khi hợp nhất mã.

## 2. Quy trình bàn giao (Handoff Protocol)
1. **Plan first**: Architect tạo bảng kế hoạch trước khi đụng vào code.
2. **Context minimizing**: Chỉ gửi đoạn code cần sửa cho Coder, tránh nhồi toàn bộ codebase làm tràn context window.
3. **Verification loop**: Sau khi Coder sửa xong -> QA-Reviewer bắt buộc chạy test -> Nếu pass mới trả lời người dùng.

## 3. Quy tắc Bảo toàn Cấu trúc Gói & Tên File (Strict Archive Fidelity)
1. **Không tự ý đổi tên (Zero Arbitrary Renaming)**: Khi giải nén, cập nhật hoặc di chuyển một gói dự án (`.zip`, release pack), BẮT BUỘC giữ nguyên 100% tên file và cấu trúc thư mục gốc của gói đó. Tuyệt đối không tự ý dịch tên thư mục (ví dụ: không đổi `02_so_lieu` thành `data/sweeps`) hoặc gộp/tách thư mục làm lệch cấu trúc chuẩn của bản phát hành.
2. **Đối chiếu Manifest 1:1**: Nếu gói dự án có kèm tệp kiểm tra toàn vẹn (như `MANIFEST.sha256`, `SHA256SUMS.txt`), sau khi cập nhật phải chạy kiểm tra đối chiếu 1:1 đảm bảo không thiếu bất kỳ tệp nào, không thừa tệp lạ, và khớp mã băm SHA256.
3. **Tách biệt phiên bản sạch sẽ**: Khi người dùng yêu cầu tách bản cũ và bản mới, mỗi bản được đặt trong một thư mục gốc riêng biệt (ví dụ `bot_ban_cu/` và `bot_ban_moi/`), nhưng bên trong mỗi thư mục phải bảo toàn nguyên trạng cấu trúc nội bộ của phiên bản đó để mọi script và đường dẫn tương đối hoạt động ngay lập tức.

## 4. Quy tắc Đồng bộ hóa khi Đổi tên Dự án (Full-Stack Rebranding Synchronization)
1. **Đồng bộ xuyên suốt (End-to-End Consistency)**: Khi người dùng yêu cầu đổi tên bot/dự án (ví dụ sang `ATH Bot`), phải rà soát và cập nhật đồng bộ trên tất cả các tầng: Giao diện người dùng (UI/Dashboard titles, headers), Vỏ ứng dụng (Go Shell window title), Tài liệu/Báo cáo (`.md`), Cấu hình hiển thị, và tạo lại `MANIFEST.sha256` mới khớp 100% với các tệp sau khi đổi tên.
2. **Bảo toàn khóa kỹ thuật (Preserve Technical Identifiers)**: Khi đổi tên thương hiệu hiển thị, cần kiểm tra kỹ các tiền tố biến môi trường (như `ARGX_*` nếu được code cứng trong parser hoặc test) — nếu thay đổi phải cập nhật đồng bộ cả trong code lẫn test, hoặc giữ tương thích ngược để không làm gãy bất kỳ bài kiểm thử nào.
3. **Kiểm thử toàn diện trước khi Ship**: Mọi thay đổi diện rộng bắt buộc phải chạy qua toàn bộ chuỗi kiểm thử (`cargo test`/`cargo check`, `verify_from_csv.py`, `npm run build`/`tsc`, kiểm tra `MANIFEST.sha256`) trước khi bàn giao.

## 5. Cấu hình Model cho Subagents
- **Workers (Thực thi code, đồng bộ file, chạy test)**: Ưu tiên sử dụng model `flash` (Gemini 3.8 Flash) để tối ưu tốc độ thực thi.


