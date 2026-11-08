# BÁO CÁO KHẢO SÁT CẤU TRÚC GÓI GỐC VÀ ĐỐI CHIẾU THỰC TRẠNG `bot_ban_moi`

- **Thời gian thực hiện**: 2026-11-07T04:15:00Z
- **Người thực hiện**: `teamwork_explorer` (Survey Explorer 1)
- **Tài liệu tham chiếu**: `ORIGINAL_REQUEST.md`
- **File zip gốc**: `C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip`
- **Thư mục đối chiếu**: `c:\Users\Admin\Documents\local bot trade\bot_ban_moi`

---

## 1. Tóm tắt cốt lõi (Executive Summary)

1. **Cấu trúc gói gốc `agent-pack.zip`**:
   - File nén có dung lượng **3,403,813 bytes** (~3.25 MB), giải nén gồm **250 entries** với tổng kích thước **10,306,402 bytes** (~9.83 MiB).
   - **Cấu trúc gốc phẳng (Flat root)**: Bên trong file zip không có thư mục bọc ngoài (không có tiền tố như `agent-pack/`). Các tệp và thư mục con nằm trực tiếp ở cấp gốc của zip.
   - Gồm **10 tệp ở thư mục gốc** và **9 thư mục con cấp 1** (trong đó có 7 thư mục được đánh số theo quy chuẩn: `01_bao_cao`, `02_so_lieu`, `03_ma_de_soi`, `04_du_lieu`, `05_spec`, `06_ma_van_hanh`, `07_dashboard`, cùng với `argx` và `build`).
   - File `MANIFEST.sha256` chứa đúng **249 mục tệp**. Kiểm tra tự động 249 tệp trong zip cho kết quả **khớp 100% cả kích thước và mã băm SHA-256** so với `MANIFEST.sha256`.

2. **Thực trạng sai lệch tại `bot_ban_moi/`**:
   - Hiện tại `bot_ban_moi` **đã bị tái cấu trúc sai lệch hoàn toàn** so với gói gốc. Toàn bộ các thư mục đánh số gốc (`01_` đến `07_`) **đều không tồn tại ở cấp gốc**.
   - Thay vào đó, cây thư mục đã bị phân tán/gộp sang các tên thư mục chức năng: `docs/`, `data/`, `tests_and_probes/`, `engine/`, `api/`, `shell/`, `dashboard/`.
   - **4 tệp gốc bị mất hoàn toàn**: `PROMPT_ARGON.md`, `PROMPT_THEM_4_VAI_tuy_chon.md`, `SWEEP_GRID_1D.json`, `SWEEP_GRID_1H.json`.
   - **Tệp `Cargo.toml` bị sửa đổi**: Đã bị xóa toàn bộ phần ghi chú đầu tệp và thay đổi đường dẫn thành viên workspace (`06_ma_van_hanh/engine` -> `engine`).
   - **Thư mục phình to bất thường**:
     - `argx/`: Gốc chỉ có 1 tệp duy nhất (`argx/.env`), nhưng trên đĩa hiện có **17,116 tệp** (chứa toàn bộ `.git/`, `node_modules/`, `src/`, dự án Node.js).
     - `target/`: Thư mục biên dịch của Rust chứa **583 tệp** (~128 MB), hoàn toàn không có trong gói gốc.
     - `build/`: Gốc chỉ có 2 tệp fixtures, trên đĩa hiện có **17 tệp** (thừa 15 tệp script/raw fetch).
   - **Hệ quả vận hành**: Lệnh `python verify_from_csv.py` và các lệnh trong `RUNBOOK_CHAY_THAT.md` bị gãy vì không tìm thấy `02_so_lieu/*.csv` hay `04_du_lieu/*.json`.

---

## 2. Chi tiết cấu trúc tệp nén gốc (`agent-pack.zip`)

### 2.1. Thông số tổng quan
- **Kích thước file nén**: 3,403,813 bytes (3.25 MB).
- **Tổng số mục (entries)**: 250 (gồm 249 tệp dữ liệu/mã nguồn + 1 tệp `MANIFEST.sha256`).
- **Tổng dung lượng giải nén**: 10,306,402 bytes (9.83 MiB).
- **Tiền tố thư mục (Root prefix)**: Không có (`None` / Flat root). Mọi đường dẫn trong zip bắt đầu trực tiếp bằng tên thư mục con hoặc tên tệp gốc.

### 2.2. Bảng phân bổ thư mục cấp 1 trong zip

| Tên thư mục / Tệp cấp 1 | Số lượng tệp | Dung lượng (bytes) | Mô tả nội dung chính |
|---|---:|---:|---|
| **Root files** | 10 | 191,941 | `Cargo.lock`, `Cargo.toml`, `MANIFEST.sha256`, `PROMPT_ARGON.md`, `PROMPT_THEM_4_VAI_tuy_chon.md`, `README_AGENT.md`, `RUNBOOK_CHAY_THAT.md`, `SWEEP_GRID_1D.json`, `SWEEP_GRID_1H.json`, `verify_from_csv.py` |
| `01_bao_cao/` | 12 | 826,222 | Báo cáo backtest (`.md`), nhật ký chạy (`_bt_1d_run.log`, `_bt_1h_run.log`), ghi chú sweep |
| `02_so_lieu/` | 5 | 39,142 | Các tệp CSV kết quả quét backtest (`sweep_1d.csv`, `sweep_1h.csv`, `sweep_realcost.csv`...) |
| `03_ma_de_soi/` | 4 | 198,523 | Mã nguồn kiểm tra/soi logic (`economics.rs`, `engine_tests_backtest_year_1d.rs`, `gates.rs`, `probe_fee_tiers_25usd.mjs`) |
| `04_du_lieu/` | 4 | 4,061,107 | 4 bộ nến JSON: `candles_year_1d.json`, `candles_year_1h.json`, `candles_2years_1h.json`, `candles_p9_5.json` |
| `05_spec/` | 6 | 356,797 | Đặc tả kỹ thuật (`ARG-X_v5_1-R3-Local-Edition.md`, `spec.md`, `DASHBOARD_SPEC.md`, `DESIGN_RULES.md`, `argx.env.example`...) |
| `06_ma_van_hanh/` | 159 | 2,918,357 | Mã vận hành hệ thống (gồm `api/`: 11 tệp, `argx_src/`: 56 tệp, `engine/`: 45 tệp, `shell/`: 45 tệp, `Cargo.lock`, `workspace.Cargo.toml`) |
| `07_dashboard/` | 47 | 1,468,981 | Giao diện Dashboard (gồm `anh/`: 6 ảnh chụp màn hình, `mau_thiet_ke/`: 2 html, `ui/`, `package.json`, `index.html`...) |
| `argx/` | 1 | 4,416 | Duy nhất 1 tệp cấu hình mẫu: `argx/.env` (bản cấu hình PAPER an toàn) |
| `build/` | 2 | 240,916 | Thư mục con `build/p9/fixtures/` chứa 2 bộ nến chuẩn (`candles_year_1d.json`, `candles_p9_5.json`) |
| **TỔNG CỘNG** | **250** | **10,306,402** | |

### 2.3. Chi tiết các tệp ở thư mục gốc (Root Files)
1. `Cargo.lock` (119,130 bytes): Khóa phiên bản các phụ thuộc Rust workspace.
2. `Cargo.toml` (3,010 bytes): Tệp định nghĩa workspace Rust, trỏ thành viên vào `06_ma_van_hanh/engine` và `06_ma_van_hanh/api`.
3. `MANIFEST.sha256` (28,258 bytes): Danh mục bảng băm toàn vẹn của 249 tệp trong gói.
4. `PROMPT_ARGON.md` (9,480 bytes): Tài liệu prompt ngữ cảnh ARG-X.
5. `PROMPT_THEM_4_VAI_tuy_chon.md` (9,764 bytes): Hướng dẫn vai trò kiểm thử tùy chọn.
6. `README_AGENT.md` (6,827 bytes): Hướng dẫn dành cho AI Agent tiếp nhận gói.
7. `RUNBOOK_CHAY_THAT.md` (7,099 bytes): Hướng dẫn quy trình chạy kiểm thử thực tế và tái lập số liệu.
8. `SWEEP_GRID_1D.json` (1,673 bytes): Cấu hình lưới tham số quét khung 1D.
9. `SWEEP_GRID_1H.json` (655 bytes): Cấu hình lưới tham số quét khung 1H.
10. `verify_from_csv.py` (6,045 bytes): Script kiểm chứng độc lập số liệu từ `02_so_lieu/*.csv`.

---

## 3. Khảo sát tệp `MANIFEST.sha256`

- **Số dòng tổng cộng**: 252 dòng.
- **Dòng tiêu đề / chú thích**: 3 dòng đầu:
  ```
  # MANIFEST.sha256 — ARG-X agent-pack; tao 2026-11-03 00:19:04; 249 tep; 10278144 bytes (9.80 MiB)
  # dinh dang cac dong du lieu: sha256<TAB>kich_thuoc_byte<TAB>so_dong_n<TAB>duong_dan_tuong_doi
  # 'so_dong' = so byte '\n' (tuong duong `wc -l`); voi tep NHI PHAN (.png) con so nay vo nghia.
  ```
- **Số lượng mục tệp**: Đúng 249 dòng dữ liệu.
- **Định dạng mỗi dòng**:
  `<sha256_hex_64_chars>\t<size_in_bytes>\t<line_count>\t<relative_path>`
- **Đặc điểm đường dẫn tương đối (`relative_path`)**:
  - Không có dấu chấm gạch chéo `./` ở đầu.
  - Sử dụng dấu gạch chéo xuôi `/`.
  - Phân bố đường dẫn theo danh mục:
    - `01_bao_cao/...`: 12 mục
    - `02_so_lieu/...`: 5 mục
    - `03_ma_de_soi/...`: 4 mục
    - `04_du_lieu/...`: 4 mục
    - `05_spec/...`: 6 mục
    - `06_ma_van_hanh/...`: 159 mục
    - `07_dashboard/...`: 47 mục
    - Root files: 9 mục (không liệt kê chính tệp `MANIFEST.sha256`)
    - `argx/.env`: 1 mục
    - `build/p9/fixtures/...`: 2 mục
- **Kết quả đối chiếu tự động**:
  - Toàn bộ 249 tệp trong `MANIFEST.sha256` đều hiện diện trong file zip gốc.
  - Kiểm tra hàm băm SHA-256 từng tệp trong zip: **249/249 tệp khớp tuyệt đối (100% PASS)**.
  - Tệp duy nhất trong zip không có trong manifest chính là bản thân tệp `MANIFEST.sha256`.

---

## 4. Đối chiếu thực trạng thư mục `bot_ban_moi/`

### 4.1. Hiện trạng cấp 1 tại `bot_ban_moi`

| Mục hiện tại ở `bot_ban_moi/` | Loại | Số tệp | Dung lượng | Đánh giá trạng thái |
|---|---|---:|---:|---|
| `Cargo.lock` | Tệp | 1 | 119,130 B | Khớp 100% SHA-256 gốc |
| `Cargo.toml` | Tệp | 1 | 2,382 B | **SAI LỆCH**: Bị cắt bỏ chú thích và sửa `members` |
| `MANIFEST.sha256` | Tệp | 1 | 28,258 B | Khớp 100% SHA-256 gốc |
| `README_AGENT.md` | Tệp | 1 | 6,827 B | Khớp 100% SHA-256 gốc |
| `RUNBOOK_CHAY_THAT.md` | Tệp | 1 | 7,099 B | Khớp 100% SHA-256 gốc |
| `verify_from_csv.py` | Tệp | 1 | 6,045 B | Khớp 100% SHA-256 gốc |
| `api/` | Thư mục | 11 | 305,219 B | **SAI LỆCH**: Vốn là `06_ma_van_hanh/api/` bị kéo ra root |
| `argx/` | Thư mục | 17,116 | 134,524,537 B | **SAI LỆCH NGHIÊM TRỌNG**: Gốc chỉ có `argx/.env`, hiện chứa `.git/`, `node_modules/`, `src/` |
| `build/` | Thư mục | 17 | 8,351,429 B | **SAI LỆCH**: Gốc có 2 tệp fixtures, hiện có thêm 15 tệp script/raw |
| `dashboard/` | Thư mục | 47 | 1,468,981 B | **SAI LỆCH**: Vốn là `07_dashboard/` bị đổi tên |
| `data/` | Thư mục | 9 | 4,100,249 B | **SAI LỆCH**: Chứa gộp `02_so_lieu/` (`data/sweeps/`) và `04_du_lieu/` (`data/candles/`) |
| `docs/` | Thư mục | 18 | 1,183,019 B | **SAI LỆCH**: Chứa gộp `01_bao_cao/` (`docs/reports/`) và `05_spec/` (`docs/spec/`) |
| `engine/` | Thư mục | 45 | 1,050,599 B | **SAI LỆCH**: Vốn là `06_ma_van_hanh/engine/` bị kéo ra root |
| `shell/` | Thư mục | 45 | 639,607 B | **SAI LỆCH**: Vốn là `06_ma_van_hanh/shell/` bị kéo ra root |
| `target/` | Thư mục | 583 | 128,690,856 B | **RÁC PHÁT SINH**: Thư mục build của Cargo, không thuộc gói |
| `tests_and_probes/` | Thư mục | 4 | 198,523 B | **SAI LỆCH**: Vốn là `03_ma_de_soi/` bị đổi tên |

### 4.2. Bảng ánh xạ dịch chuyển (Relocation Map) của các tệp gốc

Qua quét băm SHA-256 đối chiếu toàn bộ các tệp trên đĩa:

| Gốc trong `agent-pack.zip` | Vị trí hiện tại bị dịch chuyển trong `bot_ban_moi/` | Số tệp | Tình trạng nội dung |
|---|---|---:|---|
| `01_bao_cao/*` | `docs/reports/*` | 12/12 | Nội dung khớp SHA-256 gốc |
| `02_so_lieu/*` | `data/sweeps/*` | 5/5 | Nội dung khớp SHA-256 gốc |
| `03_ma_de_soi/*` | `tests_and_probes/*` (và copy vào `engine/src`, `engine/tests`) | 4/4 | Nội dung khớp SHA-256 gốc |
| `04_du_lieu/*` | `data/candles/*` (và copy vào `build/p9/fixtures`) | 4/4 | Nội dung khớp SHA-256 gốc |
| `05_spec/*` | `docs/spec/*` | 6/6 | Nội dung khớp SHA-256 gốc |
| `06_ma_van_hanh/api/*` | `api/*` | 11/11 | Nội dung khớp SHA-256 gốc |
| `06_ma_van_hanh/argx_src/*` | `argx/src/*` | 56/56 | Nội dung khớp SHA-256 gốc |
| `06_ma_van_hanh/engine/*` | `engine/*` | 45/45 | Nội dung khớp SHA-256 gốc |
| `06_ma_van_hanh/shell/*` | `shell/*` | 45/45 | Nội dung khớp SHA-256 gốc |
| `06_ma_van_hanh/Cargo.lock` | Trùng SHA với `Cargo.lock` ở root | 1/1 | Khớp SHA-256 gốc |
| `06_ma_van_hanh/workspace.Cargo.toml` | Đã bị dỡ bỏ hoặc thay bằng `Cargo.toml` ở root | 1/1 | Có trong zip gốc |
| `07_dashboard/*` | `dashboard/*` | 47/47 | Nội dung khớp SHA-256 gốc |
| Root: `PROMPT_ARGON.md` | **BỊ THIẾU HOÀN TOÀN TRÊN ĐĨA** | 0/1 | Cần khôi phục từ zip |
| Root: `PROMPT_THEM_4_VAI_tuy_chon.md` | **BỊ THIẾU HOÀN TOÀN TRÊN ĐĨA** | 0/1 | Cần khôi phục từ zip |
| Root: `SWEEP_GRID_1D.json` | **BỊ THIẾU HOÀN TOÀN TRÊN ĐĨA** | 0/1 | Cần khôi phục từ zip |
| Root: `SWEEP_GRID_1H.json` | **BỊ THIẾU HOÀN TOÀN TRÊN ĐĨA** | 0/1 | Cần khôi phục từ zip |
| Root: `Cargo.toml` | `Cargo.toml` (bị sửa nội dung `members`) | 1/1 | Cần khôi phục bản gốc từ zip |

### 4.3. Các sai phạm kiến trúc và ảnh hưởng thực tế

1. **Gãy chuỗi kiểm tra tự động (`verify_from_csv.py`)**:
   - Khi chạy `python verify_from_csv.py`, script mặc định tìm `./02_so_lieu/*.csv`.
   - Vì thư mục `02_so_lieu` bị dọn đi biến thành `data/sweeps/`, script báo cáo `0 tệp CSV trong 02_so_lieu` và không chạy được bất kỳ phép kiểm toán nào.
2. **Gãy chuỗi hướng dẫn vận hành (`RUNBOOK_CHAY_THAT.md`)**:
   - Runbook quy định rõ:
     - `pathlib.Path('04_du_lieu').glob('*.json')`
     - `ARGX_BT_FIXTURE=$PWD/04_du_lieu/candles_year_1h.json ...`
     - Đối chiếu báo cáo với `01_bao_cao/backtest_year_1d.md`.
   - Vì các thư mục này bị đổi tên, mọi lệnh kiểm thử trong runbook đều sẽ báo lỗi `File not found`.
3. **Phình to dung lượng và rác ngoại lai**:
   - Thư mục `bot_ban_moi/argx` bị biến thành kho chứa mã nguồn Node.js đầy đủ với thư mục `.git/` và `node_modules/` chiếm tới **134.5 MB** và hơn **17,000 tệp**, trong khi gói gốc chỉ có duy nhất 1 tệp `argx/.env` (4.4 KB).
   - Thư mục `target/` chiếm **128.6 MB** (583 tệp biên dịch thừa).

---

## 5. Khuyến nghị kế hoạch đồng bộ (Roadmap cho Implementer)

Để đạt mục tiêu đồng bộ 1:1 chuẩn xác theo Acceptance Criteria của `ORIGINAL_REQUEST.md`:

1. **Bước 1 - Dọn dẹp các thư mục ngoại lai và sai lệch**:
   - Xóa bỏ hoàn toàn các thư mục rác không thuộc gói gốc: `target/`.
   - Xóa các tệp dư thừa trong `build/p9/fixtures/` (chỉ giữ lại 2 tệp `candles_p9_5.json` và `candles_year_1d.json`).
   - Xóa bỏ các thư mục chức năng sai lệch: `docs/`, `data/`, `tests_and_probes/`, `api/`, `engine/`, `shell/`, `dashboard/`.
   - Làm sạch `argx/`: Chỉ giữ lại duy nhất tệp `argx/.env`.
2. **Bước 2 - Khôi phục cấu trúc chuẩn 1:1 từ `agent-pack.zip`**:
   - Giải nén/khôi phục toàn bộ các thư mục số:
     - `01_bao_cao/` (12 tệp)
     - `02_so_lieu/` (5 tệp)
     - `03_ma_de_soi/` (4 tệp)
     - `04_du_lieu/` (4 tệp)
     - `05_spec/` (6 tệp)
     - `06_ma_van_hanh/` (159 tệp bao gồm `api/`, `argx_src/`, `engine/`, `shell/`, `Cargo.lock`, `workspace.Cargo.toml`)
     - `07_dashboard/` (47 tệp)
   - Khôi phục 4 tệp root bị thiếu: `PROMPT_ARGON.md`, `PROMPT_THEM_4_VAI_tuy_chon.md`, `SWEEP_GRID_1D.json`, `SWEEP_GRID_1H.json`.
   - Khôi phục nguyên trạng tệp `Cargo.toml` ở root đúng bản gốc trong zip (với các chú thích và `members = ["06_ma_van_hanh/engine", "06_ma_van_hanh/api"]`).
3. **Bước 3 - Xác thực toàn vẹn độc lập (Validation Gate)**:
   - Chạy script kiểm tra băm SHA-256 toàn bộ 249 tệp trong `bot_ban_moi/` đối chiếu với `MANIFEST.sha256`, đảm bảo đạt **100% PASS (249/249 khớp tuyệt đối)**.
   - Chạy `python -X utf8 verify_from_csv.py` ở thư mục gốc `bot_ban_moi/`, đảm bảo đọc được đủ 5 tệp CSV từ `./02_so_lieu` và in đầy đủ bảng xếp hạng.
   - Xác nhận thư mục `bot_ban_cu/` được bảo toàn nguyên vẹn, không bị đụng chạm.
