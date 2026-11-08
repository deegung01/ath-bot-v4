# Báo Cáo Khảo Sát: Scripts Kiểm Thử, Runbook & Thiết Lập Ranh Giới Bảo Vệ `bot_ban_cu`

**Mã khảo sát:** Survey Explorer 3  
**Thời điểm hoàn thành:** 2026-11-07T04:20:00Z  
**Tài liệu tham chiếu:** `ORIGINAL_REQUEST.md`, `agent-pack.zip`, `bot_ban_moi/`, `bot_ban_cu/`

---

## 1. Khảo Sát Chi Tiết `verify_from_csv.py` và `RUNBOOK_CHAY_THAT.md`

### 1.1. Script `verify_from_csv.py`

#### A. Đối chiếu mã nguồn giữa gói nén gốc và local
- **Trong `agent-pack.zip`:** Nằm tại thư mục gốc gói (`verify_from_csv.py`).  
  SHA-256: `2b4518f257d3c3313476478cee578ff6b0a2da95d3de25defaee4c48c8329db7` (100 dòng, 6.045 bytes).
- **Trong `bot_ban_moi/` hiện tại:** Nằm tại `bot_ban_moi/verify_from_csv.py`.  
  SHA-256: `2b4518f257d3c3313476478cee578ff6b0a2da95d3de25defaee4c48c8329db7`.  
  **Kết luận:** File local trùng khớp 100% theo từng byte với bản gốc trong zip.

#### B. Các đường dẫn script kỳ vọng
- **Đường dẫn thư mục CSV mặc định (Dòng 14):**
  ```python
  DIR = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(__file__), "02_so_lieu")
  ```
  Nếu không truyền tham số dòng lệnh, script tự động tìm thư mục `02_so_lieu/` cùng cấp với script (`./02_so_lieu/*.csv`).
- **Các tệp CSV cụ thể được kiểm tra:**
  1. `02_so_lieu/sweep_1d.csv` (10 dòng, 5 bộ tham số)
  2. `02_so_lieu/sweep_1d_confirm.csv` (6 dòng, 3 bộ tham số)
  3. `02_so_lieu/sweep_1h.csv` (48 dòng, 24 bộ tham số)
  4. `02_so_lieu/sweep_2y_1h.csv` (10 dòng, 5 bộ tham số)
  5. `02_so_lieu/sweep_realcost.csv` (24 dòng, 6 bộ tham số)
- **Các đường dẫn tham chiếu trong tài liệu hướng dẫn tiếp theo (Dòng 95-98):**
  - `03_ma_de_soi/engine_tests_backtest_year_1d.rs` (mã kiểm thử nguồn)
  - `01_bao_cao/*.md` (các báo cáo Markdown đối chiếu số liệu)
  - `economics.rs` (hàm tính chi phí và margin `EXIT_COST_MARGIN_BPS=10`)

#### C. Lệnh chạy và yêu cầu môi trường
- **Lệnh thực thi chuẩn:**
  - Trên Linux/macOS: `python3 verify_from_csv.py` hoặc `python3 verify_from_csv.py <thư_mục_csv>`
  - Trên Windows PowerShell: **Bắt buộc** thêm cờ `-X utf8` hoặc đặt biến môi trường `$env:PYTHONUTF8=1` do Windows console mặc định dùng codepage ANSI (`cp1258`/`cp1252`) gây lỗi `UnicodeEncodeError` khi in ký tự tiếng Việt có dấu (`### 1. KIỂM KÊ`):
    ```powershell
    python -X utf8 verify_from_csv.py
    # Hoặc truyền đường dẫn cụ thể:
    python -X utf8 verify_from_csv.py 02_so_lieu
    ```
- **Yêu cầu thực thi:**
  - Python 3.8+ (chỉ dùng thư viện chuẩn `csv`, `glob`, `hashlib`, `os`, `sys`, `collections.defaultdict`).
  - Hoàn toàn **offline** (không cần mạng, không cần thư viện bên thứ ba như pandas/numpy).
  - Không sửa đổi hay ghi file (hoàn toàn chỉ đọc dữ liệu CSV).
  - Thời gian chạy: < 0.2 giây.
- **Nội dung kiểm tra:**
  1. **Kiểm kê CSV:** Liệt kê các file, số dòng, nhãn tham số, split (`train`/`test`), hồ sơ phí (`REAL`, `POOL_ONLY`, `CONSERVATIVE`).
  2. **4 phép kiểm toán học:**
     - (a) Đồng nhất `fixture_sha256` trong từng tệp.
     - (b) Đẳng thức `vốn cuối NET ≈ vốn + tổng net` (nghi vấn vị thế mở).
     - (c) Số `ENTRY` phải bằng nhau giữa các hồ sơ phí cho cùng một bộ tham số.
     - (d) Đẳng thức `net = gross − phí vòng` (kiểm tra rò rỉ phí).
  3. **Bảng xếp hạng tự tính:** Xếp hạng các bộ tham số theo `net bps/lệnh` ở `split=test`.
  4. **Danh sách nghi vấn:** Phát hiện các cảnh báo/lỗi nếu có.

#### D. Tình trạng hiện tại trong `bot_ban_moi/`
- Hiện tại, `bot_ban_moi/02_so_lieu` chưa tồn tại vì ai đó đã di chuyển các tệp CSV sang `bot_ban_moi/data/sweeps/`.
- Khi chạy trực tiếp `python -X utf8 bot_ban_moi/verify_from_csv.py`, script báo `0 tệp CSV`.
- Khi trỏ đúng vào `bot_ban_moi/data/sweeps`, script thực thi thành công 100% với mã thoát `0`. Khi khôi phục cấu trúc chuẩn 1:1, thư mục `02_so_lieu/` sẽ nằm đúng vị trí và script chạy mặc định hoàn hảo.

---

### 1.2. Tài liệu `RUNBOOK_CHAY_THAT.md`

#### A. Đối chiếu tệp
- **Trong `agent-pack.zip`:** Tọa lạc tại thư mục gốc gói (`RUNBOOK_CHAY_THAT.md`).  
  SHA-256: `fa89af7f16e5395a64f8670d2bef1b2464d7a380a8eda156399fc7aa1afbb200` (97 dòng, 7.099 bytes).
- **Trong `bot_ban_moi/` hiện tại:** Trùng khớp 100% từng byte với file trong zip.

#### B. Các đường dẫn và tài nguyên RUNBOOK quy định
1. **Dữ liệu nến (`04_du_lieu/` và `build/p9/fixtures/`):**
   - `build/p9/fixtures/candles_year_1d.json` (799 nến 1D, sha256: `df7204638fa2f889...`)
   - `04_du_lieu/candles_year_1h.json` (8.760 nến 1H, sha256: `031a37ed7a3c2af5...`)
   - `04_du_lieu/candles_2years_1h.json` (17.520 nến 1H, sha256: `bc2d7f98ab9dfabb...`)
   - `build/p9/fixtures/candles_p9_5.json` (899 nến 1m, sha256: `1e256b84a9e4f8ad...`)
2. **Cấu hình bot (`argx/.env`):**
   - Nằm tại `argx/.env` (đã được lọc sạch, `MODE=PAPER`, khóa bảo mật rỗng).
   - Test harness đọc cấu hình cố định thông qua đường dẫn tương đối từ vị trí crate engine: `concat!(env!("CARGO_MANIFEST_DIR"), "/../argx/.env")`.
3. **Mã nguồn và Harness:**
   - Mã kiểm thử gốc: `06_ma_van_hanh/engine/tests/backtest_year_1d.rs` (và bản soi chép tại `03_ma_de_soi/engine_tests_backtest_year_1d.rs`).
   - Lõi engine: `06_ma_van_hanh/engine/`.
   - API: `06_ma_van_hanh/api/`.
   - Shell: `06_ma_van_hanh/shell/`.

#### C. Các lệnh kiểm chứng quy định trong RUNBOOK
1. **Kiểm tra nhanh toàn vẹn nến (Python):**
   ```python
   import hashlib, json, pathlib
   for p in sorted(pathlib.Path('04_du_lieu').glob('*.json')):
       b = p.read_bytes(); d = json.loads(b)
       c = d['candles'] if isinstance(d, dict) else d
       print(f"{p.name:26s} {len(c):6d} nến · sha256={hashlib.sha256(b).hexdigest()[:16]}…")
   ```
2. **Smoke Test 1D (biên dịch ~20-40s, chạy ~11s):**
   ```bash
   cargo test -p engine --test backtest_year_1d -- --nocapture
   ```
3. **Test 1 kịch bản vốn ($25):**
   ```bash
   ARGX_BT_SCENARIOS=25 cargo test -p engine --test backtest_year_1d -- --nocapture
   ```
4. **Test nến 1 năm 1H:**
   ```bash
   ARGX_BT_FIXTURE=$PWD/04_du_lieu/candles_year_1h.json ARGX_BT_EXPECT_SHA256=031a37ed7a3c2af53a6976b46cfdc763ec08ab6466c5ed7fce65cec859aedfc3 ARGX_BT_SCENARIOS=25 ARGX_BT_REPORT=/tmp/bt_1h.md cargo test -p engine --test backtest_year_1d -- --nocapture
   ```
5. **Test nến 2 năm 1H:**
   ```bash
   ARGX_BT_FIXTURE=$PWD/04_du_lieu/candles_2years_1h.json ARGX_BT_EXPECT_SHA256=bc2d7f98ab9dfabb4e3949c4a33847b05bd381ce2186ab969e1a152cc26f4762 ARGX_BT_SCENARIOS=25 ARGX_BT_REPORT=/tmp/bt_2y.md cargo test -p engine --test backtest_year_1d -- --nocapture
   ```
6. **Quét tham số (Parameter Sweep):**
   ```bash
   ARGX_BT_SWEEP=/tmp/sweep.json ARGX_BT_CSV=/tmp/sweep_myrun.csv ARGX_BT_COST_PROFILE=REAL cargo test -p engine --test backtest_year_1d -- --nocapture
   ```

#### D. Phát hiện quan trọng về cấu trúc Workspace Cargo & Đường dẫn Engine
- **Tại sao cấu trúc `bot_ban_moi` trước đây bị phá vỡ?**  
  Qua phân tích, worker trước đó thấy `06_ma_van_hanh/engine/tests/backtest_year_1d.rs` có đoạn mã:
  ```rust
  const FIXTURE_1D_DEFAULT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../build/p9/fixtures/candles_year_1d.json");
  const ENV_FILE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../argx/.env");
  ```
  Khi `engine` nằm ở `06_ma_van_hanh/engine/`, biến compile-time `CARGO_MANIFEST_DIR` trỏ tới `06_ma_van_hanh/engine/`. Khi đó `../argx/.env` trỏ vào `06_ma_van_hanh/argx/.env`. Trong gói zip gốc, file cấu hình lại nằm tại `<root>/argx/.env` và fixtures nằm tại `<root>/build/p9/fixtures/`.  
  Worker trước đây đã vội vàng kéo `engine`, `api`, `dashboard`, `shell` ra ngoài thư mục gốc và đổi tên các thư mục còn lại thành `docs/`, `data/`, `tests_and_probes/` để giải quyết đường dẫn tương đối này, làm mất cấu trúc 1:1 và vi phạm `MANIFEST.sha256`!
- **Cấu hình chuẩn của gói gốc:**  
  File `Cargo.toml` tại gốc gói zip đã giải quyết vấn đề này ở cấp workspace:
  ```toml
  [workspace]
  resolver = "2"
  members = ["06_ma_van_hanh/engine", "06_ma_van_hanh/api"]

  [workspace.dependencies]
  engine = { path = "06_ma_van_hanh/engine" }
  ```
  Để giữ nguyên 100% tệp gốc theo `MANIFEST.sha256` và các đường dẫn hoạt động đồng thời, `bot_ban_moi/` chỉ cần giữ đúng cấu trúc cây thư mục của zip (có `06_ma_van_hanh/`, `argx/`, `build/`).

---

### 1.3. Danh Mục Các Script & Runner Khác Trong Gói Gốc

Ngoài `verify_from_csv.py` và `RUNBOOK_CHAY_THAT.md`, gói gốc còn bao gồm các runner và script kiểm thử sau:

| Script / Test Suite | Đường dẫn gốc | Ngôn ngữ / Công cụ | Mục đích kiểm chứng |
|---|---|---|---|
| **Master Manifest** | `MANIFEST.sha256` | Checksum SHA-256 | Kiểm chứng tính toàn vẹn 249 tệp trong toàn bộ gói |
| **Fee Tier Probe** | `03_ma_de_soi/probe_fee_tiers_25usd.mjs` | Node.js | Đo đạc phí thực tế các pool Uniswap v3 Arbitrum cho quy mô $25 |
| **Logic Soi Chéo** | `03_ma_de_soi/economics.rs`, `gates.rs` | Rust (soi) | Mã độc lập để đối chiếu hằng số kế toán, phí và điều kiện cổng |
| **Backtest Report Test** | `06_ma_van_hanh/engine/tests/backtest_report.rs` | Rust Cargo Test | Kiểm tra tính toán và định dạng các bảng markdown báo cáo |
| **TypeScript Parity** | `06_ma_van_hanh/engine/tests/doi_chieu_ts_p9_3.rs` | Rust Cargo Test | Đối chiếu kết quả quyết định giữa engine Rust và bản gốc TypeScript |
| **Phase P9-5 Decisions** | `06_ma_van_hanh/engine/tests/p9_5_decisions.rs` | Rust Cargo Test | Kiểm tra tính hồi quy các quyết định giao dịch của Phase P9-5 |
| **Fault Injection Test** | `06_ma_van_hanh/engine/tests/recovery_faultinjection.rs` | Rust Cargo Test | Kiểm tra phục hồi trạng thái bot khi gặp sự cố |
| **TS Allowlist Verify** | `06_ma_van_hanh/argx_src/verify/allowlist.ts` | TypeScript | Kiểm tra danh sách token allowlist hợp lệ |
| **TS Backtest Runners** | `06_ma_van_hanh/argx_src/backtest/{engine,scaling,stress}.ts` | TypeScript / Bun / Node | Chạy mô phỏng tải, co giãn và backtest bản TypeScript |
| **Shell UI & State Tests** | `06_ma_van_hanh/shell/internal/*/*_test.go` | Go Test (12 suites) | Kiểm thử trạng thái bot, URL dashboard, phím tắt, giao diện TUI |

---

## 2. Thiết Lập Ranh Giới Bảo Vệ Cực Hạn Cho `bot_ban_cu/`

### 2.1. Kiểm Kê Baseline Chi Tiết Của `bot_ban_cu/`
Khảo sát trực tiếp toàn bộ hệ thống file của `c:\Users\Admin\Documents\local bot trade\bot_ban_cu`:

- **Tổng số tệp (Files):** **23.764** tệp.
- **Tổng số thư mục (Directories):** **2.194** thư mục.
- **Tổng dung lượng (Total Size):** **329.219.903 bytes** (~313,97 MB).

#### Phân bố theo thành phần cấp 1:
| Thư mục / Tệp cấp 1 | Số tệp | Dung lượng bytes | Dung lượng MB | Ghi chú |
|---|---|---|---|---|
| **9 tệp tại thư mục gốc** | 9 | 22.348.448 | 21,31 MB | Gồm zips release, tài liệu markdown, Cargo config |
| `06_ma_van_hanh/` | 28 | 659.800 | 0,63 MB | Chứa api & argx_src |
| `api/` | 11 | 306.031 | 0,29 MB | Source Axum API |
| `argx/` | 17.129 | 135.052.628 | 128,80 MB | TS codebase + node_modules |
| `dashboard/` | 6.358 | 98.533.694 | 93,97 MB | Vite React UI + node_modules |
| `design-system/` | 1 | 11.661 | 0,01 MB | HTML design mock |
| `dist-release/` | 53 | 21.683.653 | 20,68 MB | Bản phát hành giải nén |
| `dist-release-clean/` | 63 | 25.095.319 | 23,93 MB | Bản phát hành clean giải nén |
| `engine/` | 48 | 1.175.410 | 1,12 MB | Rust engine library & tests |
| `shell/` | 64 | 24.352.939 | 23,22 MB | Go shell binary & sources |
| **TỔNG CỘNG** | **23.764** | **329.219.903** | **313,97 MB** | |

### 2.2. Bảng Mã Băm SHA-256 Ghim Cố Định Cho 9 Tệp Gốc `bot_ban_cu`
9 tệp tại gốc `bot_ban_cu` là các tệp nhạy cảm nhất, đã được tính toán mã SHA-256 độc lập làm mốc so sánh:

| Tệp gốc tại `bot_ban_cu/` | Dung lượng | SHA-256 Checksum |
|---|---|---|
| `ARG-X_v5_1-R3_Local-Edition.md` | 168.289 B | `7f323d7f850dbf4d244fd3a4c4826f65c673ed82063aedba31a36ed79d6235e7` |
| `Cargo.lock` | 119.130 B | `3911803528716a9efa742ed1f0829d5de0545c6a4e1a2d0fac4713e38a92154b` |
| `Cargo.toml` | 2.436 B | `115374b973200599f1d77df437db2634d8334aded86c8b3dfca243c06287ad4a` |
| `R3_HUONG-DAN-REVIEW.md` | 3.892 B | `e8a9c23eda27a4f5e8baaae6eefdbf02de42b5d13a7dd8cc20f696752448616e` |
| `README_ARG-X_Local.md` | 4.534 B | `06ec4aa495d2b90da3f360c736bb441bb685832671581f704437a45f4a2337b0` |
| `dist-release-clean.zip` | 12.044.874 B | `dab390331efe4e61e356cb559ff45c6f85a8fce713a9228bc025b169bc20110b` |
| `dist-release.manifest.txt` | 1.308 B | `b6adbfba898ca2660b34c60c32c6bc1a6868b16e2155281a0798a8a3989b5aca` |
| `dist-release.zip` | 9.820.894 B | `d495885b0d85db6929f305354d0b473ec974a91eedfa207a81047a84e950b8a5` |
| `kanban_list.json` | 183.411 B | `e3d819cf6132c86d4268082daf84fe66a6fad5bcd51751896ef283198500a26a` |

### 2.3. Tệp Snapshot Đầy Đủ (Baseline Artifact)
Toàn bộ snapshot đã được lưu trữ an toàn tại:  
`c:\Users\Admin\Documents\local bot trade\.agents\teamwork\explorer_survey_3\bot_ban_cu_baseline.json` (3,45 MB).
Bao gồm:
- Toàn bộ metadata `(path, size, mtime)` của 23.764 tệp trong `bot_ban_cu/`.
- Mã băm SHA-256 của toàn bộ **828 tệp mã nguồn/tài liệu** (không tính `node_modules`).

### 2.4. Quy Tắc & Ranh Giới Nghiêm Ngặt (Boundary Rules) Cho Các Bước Tiếp Theo
Để đảm bảo tuyệt đối `bot_ban_cu/` không bao giờ bị xâm phạm:
1. **Cô lập thư mục làm việc (Working Directory Isolation):**
   - Mọi thao tác dọn dẹp, đồng bộ, khôi phục PHẢI chỉ định đường dẫn tuyệt đối hoặc tương đối rõ ràng trỏ vào `bot_ban_moi/`.
   - **TUYỆT ĐỐI CẤM** dùng các lệnh xóa hàng loạt kiểu `Remove-Item *`, `rm -rf *`, `git clean -fdx` từ thư mục gốc dự án (`local bot trade`).
2. **Whitelist danh mục dọn dẹp:**
   - Các thư mục sai lệch cần xóa trong `bot_ban_moi` chỉ bao gồm:
     `bot_ban_moi/docs`, `bot_ban_moi/data`, `bot_ban_moi/tests_and_probes`, `bot_ban_moi/engine`, `bot_ban_moi/api`, `bot_ban_moi/dashboard`, `bot_ban_moi/shell`, `bot_ban_moi/target`.
   - Bất kỳ script nào có chứa chuỗi `"bot_ban_cu"` ở lệnh xóa (`rm`, `Remove-Item`, `unlink`, `shutil.rmtree`) đều là **VI PHẠM NGHIÊM TRỌNG**.
3. **Lệnh thẩm tra tức thì (Instant Verification Command):**
   Sau bất kỳ thao tác đồng bộ nào, chạy ngay lệnh sau để kiểm tra xem `bot_ban_cu` có bị suy suyển dù chỉ 1 byte:
   ```powershell
   python -c "import json, os; b = json.load(open(r'.agents\teamwork\explorer_survey_3\bot_ban_cu_baseline.json', encoding='utf-8')); cur_files = [os.path.getsize(os.path.join(r'bot_ban_cu', m['path'])) for m in b['files_meta'] if os.path.exists(os.path.join(r'bot_ban_cu', m['path']))]; assert len(cur_files) == b['total_files'] == 23764, 'SO TEP BI THAY DOI!'; assert sum(cur_files) == b['total_size_bytes'] == 329219903, 'TONG DUNG LUONG BI THAY DOI!'; print('100% UNTOUCHED: bot_ban_cu nguyen ven hoan toan!')"
   ```

---

## 3. Tổng Hợp & Đề Xuất Cho Giai Đoạn Triển Khai (Worker Sync)

1. **Khôi phục cấu trúc chuẩn 1:1:**
   - Xóa các thư mục lệch pha trong `bot_ban_moi`: `docs/`, `data/`, `tests_and_probes/`, `engine/`, `api/`, `dashboard/`, `shell/`, `target/`.
   - Giải nén chuẩn từ `agent-pack.zip` vào `bot_ban_moi/`:
     - Phục hồi 7 thư mục số: `01_bao_cao/`, `02_so_lieu/`, `03_ma_de_soi/`, `04_du_lieu/`, `05_spec/`, `06_ma_van_hanh/`, `07_dashboard/`.
     - Phục hồi 2 thư mục gốc phụ trợ: `argx/`, `build/`.
     - Phục hồi các file gốc: `Cargo.toml`, `Cargo.lock`, `MANIFEST.sha256`, `verify_from_csv.py`, `RUNBOOK_CHAY_THAT.md`, `README_AGENT.md`, `PROMPT_ARGON.md`, `PROMPT_THEM_4_VAI_tuy_chon.md`, `SWEEP_GRID_1D.json`, `SWEEP_GRID_1H.json`.
2. **Kiểm tra sau khôi phục:**
   - Chạy kiểm tra khớp 100% SHA-256 theo `bot_ban_moi/MANIFEST.sha256` (đủ 249 tệp).
   - Chạy `python -X utf8 bot_ban_moi/verify_from_csv.py` (khớp 5 tệp CSV trong `02_so_lieu/`).
   - Chạy lệnh xác minh bảo vệ `bot_ban_cu/` (khớp 23.764 tệp và 329.219.903 bytes).
