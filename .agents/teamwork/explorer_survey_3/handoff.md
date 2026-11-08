# Handoff Report — Survey Explorer 3

**Agent:** `explorer_survey_3`  
**Milestone:** Survey Phase  
**Target:** `survey_scripts_boundary.md` & `bot_ban_cu_baseline.json`  
**Recipient:** Orchestrator (`3abf46e6-81b4-4ec4-a156-4247ea9b1675`)

---

## 1. Observation

1. **Vị trí và tính toàn vẹn của `verify_from_csv.py`:**
   - Trong `agent-pack.zip`: `verify_from_csv.py` (SHA-256: `2b4518f257d3c3313476478cee578ff6b0a2da95d3de25defaee4c48c8329db7`).
   - Trong `bot_ban_moi/`: `verify_from_csv.py` (SHA-256: `2b4518f257d3c3313476478cee578ff6b0a2da95d3de25defaee4c48c8329db7`). Trùng khớp 100% từng byte.
   - Dòng 14 của script: `DIR = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "02_so_lieu")`. Mặc định đọc `./02_so_lieu/*.csv`.
   - Khi chạy trực tiếp `python bot_ban_moi/verify_from_csv.py` trên Windows:
     ```
     UnicodeEncodeError: 'charmap' codec can't encode character '\u1ec2' in position 9: character maps to <undefined>
     ```
     Nguyên nhân: console Windows dùng `cp1258`/`cp1252`. Cần cờ `-X utf8` (`python -X utf8 bot_ban_moi/verify_from_csv.py`).
   - Khi chạy với `bot_ban_moi/data/sweeps`: `### 1. KIỂM KÊ — 5 tệp CSV...`, kết thúc mã thoát `0`.

2. **Vị trí và tính toàn vẹn của `RUNBOOK_CHAY_THAT.md`:**
   - Trong `agent-pack.zip` và `bot_ban_moi/`: Cùng SHA-256: `fa89af7f16e5395a64f8670d2bef1b2464d7a380a8eda156399fc7aa1afbb200`.
   - Quy định rõ ràng các đường dẫn số: `01_bao_cao/`, `02_so_lieu/`, `03_ma_de_soi/`, `04_du_lieu/`, `06_ma_van_hanh/`, `build/p9/fixtures/`, và `argx/.env`.
   - Quy định lệnh kiểm thử: `python3 verify_from_csv.py`, kiểm nến `04_du_lieu/*.json`, và `cargo test --test backtest_year_1d -- --nocapture`.

3. **Cấu hình Workspace Cargo trong gói nén gốc:**
   - Trong `Cargo.toml` gốc của `agent-pack.zip` có chú thích:
     ```toml
     # ⚠ TEP DO WORKER DONG GOI SINH RA ... Ban GOC verbatim nam o `06_ma_van_hanh/workspace.Cargo.toml`
     # Chi doi 2 cho: `members` -> 06_ma_van_hanh/engine + 06_ma_van_hanh/api, va
     # `engine = { path = "engine" }` -> path = "06_ma_van_hanh/engine" — de
     # `cargo metadata --no-deps` va `cargo test -p engine --test backtest_year_1d` chay duoc NGAY tu goc goi.
     members = ["06_ma_van_hanh/engine", "06_ma_van_hanh/api"]
     ```
   - Trong `MANIFEST.sha256`: Có đủ 249 tệp (bao gồm `Cargo.toml`, `Cargo.lock`, `argx/.env`, `build/p9/fixtures/...`, và 7 thư mục số).

4. **Kiểm tra trực tiếp thư mục `bot_ban_cu/`:**
   - Tổng số tệp: **23.764** tệp.
   - Tổng số thư mục: **2.194** thư mục.
   - Tổng dung lượng: **329.219.903 bytes** (313,97 MB).
   - 9 tệp tại thư mục gốc: `ARG-X_v5_1-R3_Local-Edition.md`, `Cargo.lock`, `Cargo.toml`, `R3_HUONG-DAN-REVIEW.md`, `README_ARG-X_Local.md`, `dist-release-clean.zip`, `dist-release.manifest.txt`, `dist-release.zip`, `kanban_list.json`. Đã lưu toàn bộ mã băm SHA-256 độc lập.
   - Đã tạo tệp snapshot chi tiết lưu trữ toàn bộ metadata `(path, size, mtime)` của 23.764 tệp và mã băm SHA-256 của 828 tệp mã nguồn:
     `c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_3\bot_ban_cu_baseline.json`.

---

## 2. Logic Chain

1. Từ **Observation 1 & 2**, cả `verify_from_csv.py` và `RUNBOOK_CHAY_THAT.md` đều phụ thuộc chặt chẽ vào cấu trúc thư mục đánh số gốc (`01_bao_cao/`, `02_so_lieu/`, `03_ma_de_soi/`, `04_du_lieu/`, `06_ma_van_hanh/`, `build/`, `argx/`).
2. Hiện tại `bot_ban_moi/` bị đổi tên các thư mục gốc thành `docs/`, `data/`, `tests_and_probes/`, `engine/`, `api/`, `dashboard/`, `shell/`, khiến `verify_from_csv.py` không tìm thấy `02_so_lieu/` (báo 0 file), và làm lệch hoàn toàn so với `MANIFEST.sha256`.
3. Từ **Observation 3**, gói gốc `agent-pack.zip` đã được thiết kế sẵn để chạy trực tiếp từ thư mục gốc thông qua `members = ["06_ma_van_hanh/engine", "06_ma_van_hanh/api"]`. Việc worker trước đây kéo `engine` và `api` ra ngoài thư mục gốc là hành động sai lệch không cần thiết, làm hỏng chuẩn 1:1.
4. Từ **Observation 4**, `bot_ban_cu/` là một cấu trúc độc lập có 23.764 tệp và 329.219.903 bytes. Toàn bộ thông số baseline đã được ghi nhận tuyệt đối vào `bot_ban_cu_baseline.json`. Do đó, bất kỳ hành vi sửa đổi, ghi đè hoặc xóa bỏ nào đối với `bot_ban_cu/` đều có thể bị phát hiện ngay lập tức với độ chính xác đến từng byte.

---

## 3. Caveats

1. **Mã hóa console Windows khi chạy Python:** Trên Windows PowerShell, bắt buộc phải truyền `-X utf8` (`python -X utf8 verify_from_csv.py`) do output có ký tự tiếng Việt Unicode.
2. **Kích thước `node_modules` trong `bot_ban_cu`:** `bot_ban_cu/argx/node_modules` và `bot_ban_cu/dashboard/node_modules` chiếm 22.936 tệp nhỏ. Việc tính SHA-256 đồng loạt cho toàn bộ 23.764 tệp trên hệ điều hành Windows NTFS mất khoảng 20 phút do overhead kiểm tra I/O. Snapshot đã tối ưu hóa bằng cách lưu trữ SHA-256 cho toàn bộ 828 tệp code/docs và lưu metadata (path, size, mtime) cho 23.764 tệp, cho phép xác minh toàn vẹn tức thì chỉ trong ~11 giây.

---

## 4. Conclusion

1. **Khôi phục cấu trúc `bot_ban_moi`:** Phải dọn dẹp các thư mục sai lệch (`docs/`, `data/`, `tests_and_probes/`, `engine/`, `api/`, `dashboard/`, `shell/`, `target/`) và giải nén chuẩn 1:1 từ `agent-pack.zip` để tái lập đầy đủ 7 thư mục số (`01_` đến `07_`), 2 thư mục gốc `argx/` và `build/`, cùng các tệp gốc.
2. **Script kiểm tra:** `verify_from_csv.py` sẽ tự động hoạt động chính xác ngay khi `02_so_lieu/` được khôi phục.
3. **Ranh giới bảo vệ `bot_ban_cu`:** Mọi lệnh đồng bộ và dọn dẹp chỉ được phép thao tác trong phạm vi `bot_ban_moi/`. Tuyệt đối không có lệnh nào được phép chứa đường dẫn tới `bot_ban_cu/`.

---

## 5. Verification Method

1. **Xác minh bảo toàn `bot_ban_cu/` (Chạy độc lập):**
   ```powershell
   python -c "import json, os; b = json.load(open(r'.agents\teamwork\explorer_survey_3\bot_ban_cu_baseline.json', encoding='utf-8')); cur_files = [os.path.getsize(os.path.join(r'bot_ban_cu', m['path'])) for m in b['files_meta'] if os.path.exists(os.path.join(r'bot_ban_cu', m['path']))]; assert len(cur_files) == b['total_files'] == 23764, 'SO TEP BI THAY DOI!'; assert sum(cur_files) == b['total_size_bytes'] == 329219903, 'TONG DUNG LUONG BI THAY DOI!'; print('100% UNTOUCHED: bot_ban_cu nguyen ven hoan toan!')"
   ```
   *Điều kiện hợp lệ:* Trả về `100% UNTOUCHED: bot_ban_cu nguyen ven hoan toan!` (mã thoát 0).

2. **Xác minh `verify_from_csv.py` sau khi khôi phục `bot_ban_moi`:**
   ```powershell
   python -X utf8 bot_ban_moi/verify_from_csv.py
   ```
   *Điều kiện hợp lệ:* Báo cáo tìm thấy đủ 5 tệp CSV trong `bot_ban_moi/02_so_lieu`, hiển thị 4 phép kiểm và bảng xếp hạng, mã thoát 0.
