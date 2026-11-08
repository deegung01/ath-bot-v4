# Dispatch Record — 2026-11-07T03:28:13Z

## 2026-11-07T03:28:13Z
Sender: 2c009e69-63ad-4241-81f1-467c8d6c2b06
Priority: MESSAGE_PRIORITY_HIGH

Content:
Kiểm tra đối chiếu thư mục `bot_ban_moi/` với file nén gốc `agent-pack.zip`, dọn dẹp các thư mục sai lệch và đồng bộ khôi phục cấu trúc chuẩn 1:1 theo gói gốc và `MANIFEST.sha256`, đồng thời giữ nguyên thư mục `bot_ban_cu/` tách biệt.

Working directory: C:\Users\Admin\Documents\local bot trade
Integrity mode: development

Tài liệu/tệp tham chiếu:
- File zip gốc: `C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip` (gói gốc `agent-pack.zip`)

## Requirements

### R1. Đối chiếu và đồng bộ cấu trúc `bot_ban_moi/` theo gói gốc
Kiểm tra đối chiếu toàn bộ cây thư mục và các tệp trong `bot_ban_moi/` với file gốc `agent-pack.zip`. Nếu phát hiện bất kỳ sai lệch nào về cấu trúc (như các thư mục gốc bị đổi tên/gộp thành `docs/`, `data/`, `tests_and_probes/`, `engine/`, `api/`, `dashboard/`...) hoặc tệp bị thiếu/sai lệch, phải dọn dẹp các thư mục sai lệch và đồng bộ, khôi phục lại cấu trúc chuẩn 1:1 đúng như trong `agent-pack.zip` (bao gồm các thư mục đánh số gốc: `01_bao_cao`, `02_so_lieu`, `03_ma_de_soi`, `04_du_lieu`, `05_spec`, `06_ma_van_hanh`, `07_dashboard`...).

### R2. Đảm bảo toàn vẹn mã nguồn và dữ liệu theo MANIFEST
Toàn bộ các file trong `bot_ban_moi/` sau khi đồng bộ phải khớp chính xác mã băm SHA-256 được khai báo trong `MANIFEST.sha256` của gói gốc. Đảm bảo các script và tài liệu như `verify_from_csv.py` và `RUNBOOK_CHAY_THAT.md` trỏ đúng đường dẫn thực tế (`02_so_lieu/`, `04_du_lieu/`, `06_ma_van_hanh/`...).

### R3. Bảo toàn nguyên vẹn thư mục `bot_ban_cu/`
Không chỉnh sửa, di chuyển, ghi đè hoặc xóa bỏ bất kỳ tệp hoặc thư mục nào thuộc `bot_ban_cu/`.

## Acceptance Criteria

### Tính chuẩn hóa cấu trúc thư mục
- [ ] Cây thư mục của `bot_ban_moi/` khớp 1:1 với cấu trúc cây thư mục của `agent-pack.zip` (không còn các thư mục bị đổi tên như `docs/`, `engine/`, `tests_and_probes/`...).
- [ ] Đầy đủ các thư mục và tệp gốc theo gói `agent-pack.zip` gồm `01_bao_cao/`, `02_so_lieu/`, `03_ma_de_soi/`, `04_du_lieu/`, `05_spec/`, `06_ma_van_hanh/`, `07_dashboard/` và các file ở thư mục gốc của gói.

### Tính toàn vẹn dữ liệu
- [ ] 100% các file trong `bot_ban_moi/` được xác minh khớp mã băm SHA-256 với `MANIFEST.sha256`.
- [ ] Lệnh xác minh `verify_from_csv.py` chạy thành công không có lỗi sai lệch đường dẫn hoặc thiếu file.

### Bảo toàn `bot_ban_cu`
- [ ] Thư mục `bot_ban_cu/` được bảo toàn nguyên vẹn, không có file nào bị thay đổi hay xóa bỏ.


## 2026-11-07T06:36:01Z
Sender: 7ff6c2e8-7c60-4d2a-9dd8-189b18fdcc52
Priority: MESSAGE_PRIORITY_HIGH

Content:
Giao việc cho team và worker chạy mô hình 3.8 Flash. Thực hiện rà soát, kiểm tra toàn diện chất lượng bot để sẵn sàng bàn giao cho khách hàng khó tính (tra cứu mạng internet đối chiếu các tiêu chuẩn thực hành tốt nhất), đồng thời đổi tên bot mới thành ATH Bot một cách đồng bộ toàn diện trên toàn hệ thống và chạy kiểm thử kỹ lưỡng.

Working directory: C:\Users\Admin\Documents\local bot trade
Integrity mode: development

Tài liệu/tệp tham chiếu:
- Thư mục bot mới: `bot_ban_moi/` (hoặc tên thư mục mới nếu nhóm quyết định đổi tên thư mục)
- Thư mục bot cũ lưu trữ bảo toàn: `bot_ban_cu/`

## Requirements

### R1. Kiểm tra toàn diện chất lượng bot sẵn sàng bàn giao (Comprehensive Audit for Delivery)
Thực hiện rà soát, kiểm tra và đánh giá toàn diện bản bot mới để xác định mức độ sẵn sàng bàn giao cho khách hàng khó tính. Tra cứu tài liệu và tiêu chuẩn trên internet để đối chiếu các thông lệ tốt nhất về: kiến trúc trading bot, chất lượng mã nguồn, tính năng, hiệu năng, bảo mật, UI/UX của Dashboard `07_dashboard`, báo cáo backtest số liệu và tài liệu vận hành. Lập báo cáo đánh giá chi tiết; nhóm được quyền tự quyết định phạm vi khắc phục trực tiếp các vấn đề phát hiện được hoặc đề xuất lộ trình xử lý.

### R2. Đổi tên đồng bộ và nhất quán thành ATH Bot
Đổi tên bot mới thành **ATH Bot** (ví dụ `ATH Bot`, `ath_bot` hoặc `ATH-Bot` tùy ngữ cảnh mã nguồn/tài liệu) một cách đồng bộ và nhất quán trên toàn bộ hệ thống: giao diện dashboard `07_dashboard`, mã vận hành `06_ma_van_hanh`, cấu hình dự án (Cargo.toml, package.json, v.v.), tiêu đề tài liệu hướng dẫn và mã nguồn. Nhóm tự quyết định việc có đổi tên thư mục gốc `bot_ban_moi/` hay giữ nguyên tên thư mục gốc. Quá trình đổi tên phải đảm bảo không làm gãy bất kỳ đường dẫn, biến môi trường hay bài kiểm thử nào, đồng thời cập nhật lại bảng băm sha256 (`MANIFEST.sha256`) tương ứng nếu các file thay đổi.

### R3. Kiểm thử toàn diện và xác minh độc lập
Chạy và kiểm tra kỹ lưỡng toàn bộ các bộ kiểm thử sẵn có trong hệ thống, bao gồm kiểm tra mã nguồn Rust (`cargo test`, `cargo check`), xác minh số liệu dữ liệu bằng Python (`verify_from_csv.py`), kiểm tra build và typecheck của Dashboard, cùng các bài kiểm thử hồi quy cần thiết để đảm bảo hệ thống vận hành hoàn hảo không có lỗi sau khi đổi tên.

### R4. Bảo toàn nguyên vẹn thư mục bot cũ
Thư mục `bot_ban_cu/` phải được giữ nguyên trạng thái độc lập, không chỉnh sửa, không di chuyển hay xóa bỏ bất kỳ tệp tin hoặc thư mục con nào.

## Acceptance Criteria

### Báo cáo đánh giá chất lượng bàn giao
- [ ] Báo cáo kiểm tra và đánh giá toàn diện được lập thành văn bản, đối chiếu cụ thể với các tiêu chuẩn thực hành trading bot về code, security, UI/UX, performance và tài liệu.
- [ ] Các điểm chưa đạt hoặc khuyến nghị nâng cấp được liệt kê rõ ràng kèm đánh giá mức độ sẵn sàng bàn giao cho khách hàng khó tính.

### Đồng bộ thương hiệu ATH Bot
- [ ] Toàn bộ các định danh dự án, tiêu đề giao diện Dashboard, tài liệu hướng dẫn và cấu hình liên quan được cập nhật đồng bộ sang tên ATH Bot, không còn tồn tại các tên cũ xung đột hoặc gây hiểu nhầm.
- [ ] Bảng băm `MANIFEST.sha256` (hoặc file kiểm tra toàn vẹn tương ứng) được cập nhật lại khớp chính xác 100% với trạng thái tệp sau khi đổi tên.

### Xác minh kiểm thử và tính toàn vẹn hệ thống
- [ ] `cargo check` và `cargo test` chạy thành công không có lỗi biên dịch hay lỗi kiểm thử trong các module Rust.
- [ ] Script kiểm tra dữ liệu `verify_from_csv.py` chạy thành công và khớp số liệu.
- [ ] Dashboard `07_dashboard` build thành công không có lỗi typecheck hoặc bundling.
- [ ] Không có đường dẫn import, cấu hình môi trường hoặc script vận hành nào bị gãy hỏng do quá trình đổi tên.
- [ ] Thư mục `bot_ban_cu/` giữ nguyên vẹn 100% không có bất kỳ thay đổi nào.
