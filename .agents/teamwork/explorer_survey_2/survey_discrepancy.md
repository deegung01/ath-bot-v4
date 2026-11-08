# BÁO CÁO ĐỐI CHIẾU VÀ KHẢO SÁT SAI LỆCH THƯ MỤC `bot_ban_moi`

**Người thực hiện**: teamwork_explorer (Survey Explorer 2)  
**Thời điểm khảo sát**: 2026-11-07T04:15:00Z  
**Mục tiêu**: Kiểm tra thực trạng thư mục `bot_ban_moi/`, đối chiếu với gói nén gốc `agent-pack.zip` và bản kê `MANIFEST.sha256`, chỉ ra toàn bộ sai lệch cấu trúc, tệp thất lạc, tệp ngoại lai và trạng thái mã băm SHA-256.

---

## 1. TỔNG QUAN KẾT QUẢ KHẢO SÁT (EXECUTIVE SUMMARY)

Thư mục `bot_ban_moi/` hiện tại **bị biến dạng cấu trúc hoàn toàn** so với gói gốc chuẩn `agent-pack.zip` (`media_1794021040675_a0f15dcf.zip`) và bản kê `MANIFEST.sha256`:

1. **Biến mất toàn bộ 7 thư mục đánh số chuẩn**:
   - `01_bao_cao/` (12 tệp)
   - `02_so_lieu/` (5 tệp)
   - `03_ma_de_soi/` (4 tệp)
   - `04_du_lieu/` (4 tệp)
   - `05_spec/` (6 tệp)
   - `06_ma_van_hanh/` (159 tệp)
   - `07_dashboard/` (47 tệp)
   *(Hiện tại không có bất kỳ thư mục đánh số nào tồn tại trong `bot_ban_moi/`)*.

2. **Các tệp bị phân tán vào các tên thư mục kiểu hiện đại (modern software engineering)**:
   - `01_bao_cao/` bị đưa vào `docs/reports/`
   - `02_so_lieu/` bị đưa vào `data/sweeps/`
   - `03_ma_de_soi/` bị đưa vào `tests_and_probes/` (và một phần bị sao chép vào `engine/`)
   - `04_du_lieu/` bị đưa vào `data/candles/` (và một phần sao chép vào `build/p9/fixtures/`)
   - `05_spec/` bị đưa vào `docs/spec/`
   - `06_ma_van_hanh/` bị "phẳng hóa" (flatten) đẩy thẳng ra root thành `api/`, `argx/src/`, `engine/`, `shell/`, đè tệp `Cargo.toml` ở root.
   - `07_dashboard/` bị đổi tên thành `dashboard/` ở root.

3. **Số lượng tệp ngoại lai (extraneous files/artifacts) cực lớn**:
   - Phát hiện tới **17.892 cá thể tệp ngoại lai** không thuộc quy chuẩn `MANIFEST.sha256`.
   - Chủ yếu bao gồm:
     - `argx/node_modules/`: **16.699 tệp** thư viện npm.
     - `target/`: **583 tệp** build artifacts của Cargo/Rust.
     - `argx/.git/`: **161 tệp** repository git cục bộ riêng biệt.
     - `argx/dist/`: **114 tệp** TypeScript build output (.js, .map).
     - `argx/tests/`: **48 tệp** test bổ sung ngoài gói.
     - `argx/vendor/`: **17 tệp** vendor assets, fonts, license.
     - `argx/data/`: **5 tệp** database cục bộ (`argx.db`, `kanban.db`, `paper-summary.json`, logs).
     - `argx/` config/reports: **15 tệp** (`package.json`, `package-lock.json`, `PHASE_REPORT_P*.md`, backups `.env.bak.*`...).
     - `build/p9/fixtures/`: **15 tệp** phụ (các tệp nến thô OKX/Kraken, script fetch).

4. **Kiểm tra tính toàn vẹn theo `MANIFEST.sha256` (249 tệp khai báo)**:
   - **Khớp đường dẫn gốc & khớp SHA-256**: **7 tệp**
   - **Tồn tại trong `bot_ban_moi/` nhưng bị dời chỗ (Relocated) & khớp SHA-256 100%**: **237 tệp**
   - **Tệp bị mất hoàn toàn khỏi `bot_ban_moi/`**: **5 tệp**
     - `Cargo.toml` (bản workspace gốc tại root, sha256: `3a1adf98...`, bị đè bởi `workspace.Cargo.toml` của `06_ma_van_hanh`)
     - `PROMPT_ARGON.md` (sha256: `fb49368f...`)
     - `PROMPT_THEM_4_VAI_tuy_chon.md` (sha256: `d6a3272e...`)
     - `SWEEP_GRID_1D.json` (sha256: `bafdc57a...`)
     - `SWEEP_GRID_1H.json` (sha256: `1ac032dd...`)

5. **Hậu quả vận hành tức thì**:
   - `python verify_from_csv.py` chạy thất bại hoặc báo 0 tệp CSV vì tìm kiếm `./02_so_lieu/*.csv` mà thư mục này không còn tồn tại.
   - `RUNBOOK_CHAY_THAT.md` hướng dẫn chạy test dựa trên đường dẫn `04_du_lieu/`, `06_ma_van_hanh/` hoàn toàn bị gãy vỡ.

---

## 2. HIỆN TRẠNG CHI TIẾT THƯ MỤC `bot_ban_moi/`

### 2.1. Danh mục cấp cao nhất (Top-level Items)

| Tên mục | Loại | Số tệp thực tế | Trạng thái chuẩn | Nhận xét đánh giá |
|---|---|---|---|---|
| `api/` | Directory | 11 | **Sai lệch** | Thuộc `06_ma_van_hanh/api/`, bị lôi ra root |
| `argx/` | Directory | 17.116 | **Sai lệch nghiêm trọng** | Gốc chỉ có `argx/.env`. Hiện chứa `node_modules`, `dist`, `.git`, và `argx/src` (vốn là `06_ma_van_hanh/argx_src`) |
| `build/` | Directory | 17 | **Thừa 15 tệp** | Gốc chỉ có 2 tệp fixtures. Hiện có thêm 15 tệp thô/script |
| `dashboard/` | Directory | 47 | **Sai lệch** | Vốn là `07_dashboard/`, bị đổi tên |
| `data/` | Directory | 9 | **Bất thường / Ngoại lai** | Gồm `data/candles/` (từ `04_du_lieu`) và `data/sweeps/` (từ `02_so_lieu`) |
| `docs/` | Directory | 18 | **Bất thường / Ngoại lai** | Gồm `docs/reports/` (từ `01_bao_cao`) và `docs/spec/` (từ `05_spec`) |
| `engine/` | Directory | 45 | **Sai lệch** | Thuộc `06_ma_van_hanh/engine/`, bị lôi ra root |
| `shell/` | Directory | 45 | **Sai lệch** | Thuộc `06_ma_van_hanh/shell/`, bị lôi ra root |
| `target/` | Directory | 583 | **Ngoại lai** | Thư mục build artifact của Rust Cargo |
| `tests_and_probes/`| Directory | 4 | **Bất thường / Ngoại lai** | Vốn là `03_ma_de_soi/`, bị đổi tên |
| `Cargo.lock` | File | 1 | Khớp SHA-256 | Giống hệt bản gốc (và giống `06_ma_van_hanh/Cargo.lock`) |
| `Cargo.toml` | File | 1 | **Sai lệch nội dung** | Bị ghi đè bởi `06_ma_van_hanh/workspace.Cargo.toml` |
| `MANIFEST.sha256`| File | 1 | Khớp SHA-256 | Bản kê gốc chuẩn 249 tệp (khớp 100% với zip) |
| `README_AGENT.md`| File | 1 | Khớp SHA-256 | Tệp hướng dẫn agent tại root |
| `RUNBOOK_CHAY_THAT.md`| File | 1 | Khớp SHA-256 | Runbook hướng dẫn thực nghiệm |
| `verify_from_csv.py`| File | 1 | Khớp SHA-256 | Script kiểm chứng độc lập |

---

## 3. BẢNG ĐỐI CHIẾU MA TRẬN DỜI CHỖ (RELOCATION MATRIX)

Dưới đây là ma trận ánh xạ từng nhóm thư mục trong `MANIFEST.sha256` với vị trí bị dời chỗ hiện tại trong `bot_ban_moi/`:

### 3.1. Nhóm `01_bao_cao/` (12 tệp) $\rightarrow$ `docs/reports/`
Toàn bộ 12 tệp báo cáo markdown và file log thực thi backtest đã bị chuyển vào `docs/reports/`. Mã băm SHA-256 của cả 12 tệp đều khớp 100%.

| Đường dẫn khai báo trong MANIFEST | Vị trí hiện tại trong `bot_ban_moi/` | Trạng thái SHA-256 |
|---|---|---|
| `01_bao_cao/_bt_1d_run.log` | `docs/reports/_bt_1d_run.log` | Khớp (`8c28a9accf...`) |
| `01_bao_cao/_bt_1h_run.log` | `docs/reports/_bt_1h_run.log` | Khớp (`c62cba6318...`) |
| `01_bao_cao/backtest_1h_year.md` | `docs/reports/backtest_1h_year.md` | Khớp (`12c248f4bb...`) |
| `01_bao_cao/backtest_report.md` | `docs/reports/backtest_report.md` | Khớp (`36d92be7df...`) |
| `01_bao_cao/backtest_sweep_1h.md` | `docs/reports/backtest_sweep_1h.md` | Khớp (`01b658b4c5...`) |
| `01_bao_cao/backtest_sweep_realcost.md` | `docs/reports/backtest_sweep_realcost.md` | Khớp (`8866b8a752...`) |
| `01_bao_cao/backtest_sweep_validation.md` | `docs/reports/backtest_sweep_validation.md` | Khớp (`97465e82fd...`) |
| `01_bao_cao/backtest_year_1d.md` | `docs/reports/backtest_year_1d.md` | Khớp (`5ec416cfc4...`) |
| `01_bao_cao/notes_restyle_mock.md` | `docs/reports/notes_restyle_mock.md` | Khớp (`2eda652bbf...`) |
| `01_bao_cao/notes_sweep.md` | `docs/reports/notes_sweep.md` | Khớp (`9f756f53b6...`) |
| `01_bao_cao/notes_sweep_realcost.md` | `docs/reports/notes_sweep_realcost.md` | Khớp (`b8f33cf100...`) |
| `01_bao_cao/notes_sweep_validation.md` | `docs/reports/notes_sweep_validation.md` | Khớp (`a14cd23fe3...`) |

### 3.2. Nhóm `02_so_lieu/` (5 tệp) $\rightarrow$ `data/sweeps/`
Toàn bộ 5 tệp dữ liệu CSV kết quả sweep tham số bị chuyển vào `data/sweeps/`. Mã băm SHA-256 của cả 5 tệp đều khớp 100%.

| Đường dẫn khai báo trong MANIFEST | Vị trí hiện tại trong `bot_ban_moi/` | Trạng thái SHA-256 |
|---|---|---|
| `02_so_lieu/sweep_1d.csv` | `data/sweeps/sweep_1d.csv` | Khớp (`3f914a8b00...`) |
| `02_so_lieu/sweep_1d_confirm.csv` | `data/sweeps/sweep_1d_confirm.csv` | Khớp (`c0938338eb...`) |
| `02_so_lieu/sweep_1h.csv` | `data/sweeps/sweep_1h.csv` | Khớp (`acfc0f1d8a...`) |
| `02_so_lieu/sweep_2y_1h.csv` | `data/sweeps/sweep_2y_1h.csv` | Khớp (`83e695d0cc...`) |
| `02_so_lieu/sweep_realcost.csv` | `data/sweeps/sweep_realcost.csv` | Khớp (`5a255bc57a...`) |

### 3.3. Nhóm `03_ma_de_soi/` (4 tệp) $\rightarrow$ `tests_and_probes/` (và `engine/`)
Toàn bộ 4 tệp mã kiểm tra/săm soi bị chuyển vào `tests_and_probes/`. Ngoài ra, 3 tệp Rust (`economics.rs`, `engine_tests_backtest_year_1d.rs`, `gates.rs`) có nội dung trùng lặp hoàn toàn với các tệp tương ứng trong `engine/src/` và `engine/tests/`. Mã băm SHA-256 khớp 100%.

| Đường dẫn khai báo trong MANIFEST | Vị trí hiện tại trong `bot_ban_moi/` | Trạng thái SHA-256 |
|---|---|---|
| `03_ma_de_soi/economics.rs` | `tests_and_probes/economics.rs` | Khớp (`2a3e3cb788...`) |
| `03_ma_de_soi/engine_tests_backtest_year_1d.rs` | `tests_and_probes/engine_tests_backtest_year_1d.rs` | Khớp (`b8c0985761...`) |
| `03_ma_de_soi/gates.rs` | `tests_and_probes/gates.rs` | Khớp (`26348d692f...`) |
| `03_ma_de_soi/probe_fee_tiers_25usd.mjs` | `tests_and_probes/probe_fee_tiers_25usd.mjs` | Khớp (`d41336d41a...`) |

### 3.4. Nhóm `04_du_lieu/` (4 tệp) $\rightarrow$ `data/candles/` (và `build/p9/fixtures/`)
Toàn bộ 4 bộ nến JSON bị chuyển vào `data/candles/`. Đồng thời 2 tệp nến 1H cũng bị sao chép thừa vào `build/p9/fixtures/`. Mã băm SHA-256 khớp 100%.

| Đường dẫn khai báo trong MANIFEST | Vị trí hiện tại trong `bot_ban_moi/` | Trạng thái SHA-256 |
|---|---|---|
| `04_du_lieu/candles_2years_1h.json` | `data/candles/candles_2years_1h.json` | Khớp (`bc2d7f98ab...`) |
| `04_du_lieu/candles_p9_5.json` | `data/candles/candles_p9_5.json` | Khớp (`1e256b84a9...`) |
| `04_du_lieu/candles_year_1d.json` | `data/candles/candles_year_1d.json` | Khớp (`df7204638f...`) |
| `04_du_lieu/candles_year_1h.json` | `data/candles/candles_year_1h.json` | Khớp (`031a37ed7a...`) |

### 3.5. Nhóm `05_spec/` (6 tệp) $\rightarrow$ `docs/spec/`
Toàn bộ 6 tài liệu đặc tả kỹ thuật và file biến môi trường mẫu bị chuyển vào `docs/spec/`. Mã băm SHA-256 khớp 100%.

| Đường dẫn khai báo trong MANIFEST | Vị trí hiện tại trong `bot_ban_moi/` | Trạng thái SHA-256 |
|---|---|---|
| `05_spec/ARG-X_v5_1-R3-Local-Edition.md` | `docs/spec/ARG-X_v5_1-R3-Local-Edition.md` | Khớp (`201587b403...`) |
| `05_spec/argx/.env.example` | `docs/spec/argx/.env.example` | Khớp (`e8e86ac857...`) |
| `05_spec/argx.env.example` | `docs/spec/argx.env.example` | Khớp (`e8e86ac857...`) |
| `05_spec/DASHBOARD_SPEC.md` | `docs/spec/DASHBOARD_SPEC.md` | Khớp (`48f91c6d68...`) |
| `05_spec/DESIGN_RULES.md` | `docs/spec/DESIGN_RULES.md` | Khớp (`c131f5ea21...`) |
| `05_spec/spec.md` | `docs/spec/spec.md` | Khớp (`201587b403...`) |

### 3.6. Nhóm `06_ma_van_hanh/` (159 tệp) $\rightarrow$ Phẳng hóa ra Root
159 tệp mã vận hành bị rã ra và đặt thẳng vào root:
- `06_ma_van_hanh/api/...` (11 tệp) $\rightarrow$ `api/...` (khớp SHA-256 100%)
- `06_ma_van_hanh/argx_src/...` (56 tệp) $\rightarrow$ `argx/src/...` (khớp SHA-256 100%)
- `06_ma_van_hanh/engine/...` (45 tệp) $\rightarrow$ `engine/...` (khớp SHA-256 100%)
- `06_ma_van_hanh/shell/...` (45 tệp) $\rightarrow$ `shell/...` (khớp SHA-256 100%)
- `06_ma_van_hanh/Cargo.lock` (1 tệp) $\rightarrow$ `Cargo.lock` (khớp SHA-256 100%)
- `06_ma_van_hanh/workspace.Cargo.toml` (1 tệp) $\rightarrow$ `Cargo.toml` (đè lên file root `Cargo.toml`)

### 3.7. Nhóm `07_dashboard/` (47 tệp) $\rightarrow$ `dashboard/`
Toàn bộ 47 tệp của dashboard frontend (React/Vite/TS, ảnh chụp kiểm thử, mẫu thiết kế) bị đổi tên thư mục thành `dashboard/`. Tất cả 47 tệp đều khớp SHA-256 100%.

---

## 4. CHI TIẾT TÍNH TOÀN VẸN & DANH SÁCH TỆP THẤT LẠC (MISSING FILES)

Trong số 249 tệp của `MANIFEST.sha256`:
- **Đã tìm thấy nội dung**: 244 tệp (7 ở đúng đường dẫn, 237 ở vị trí dời chỗ).
- **Thất lạc hoàn toàn (5 tệp)**:

| STT | Tệp trong MANIFEST | Kích thước | SHA-256 mong đợi | Nguyên nhân & Hướng khôi phục |
|---|---|---|---|---|
| 1 | `Cargo.toml` (Root) | 3.010 bytes | `3a1adf984550171ab60d44be65f4c7740d1e288a16d598b4ba8758882df46951` | Bị ghi đè bởi `workspace.Cargo.toml`. Cần trích xuất lại từ `agent-pack.zip`. |
| 2 | `PROMPT_ARGON.md` | 9.480 bytes | `fb49368fb4c1ffdcea9794df631f34a4bd40120ccb8a0a5eb422b90b2351543b` | Bị xóa mất khỏi root. Cần trích xuất lại từ `agent-pack.zip`. |
| 3 | `PROMPT_THEM_4_VAI_tuy_chon.md` | 9.764 bytes | `d6a3272efb2bfb482c2001c26b1d843d6eb8d68449594f963f950e188089326a` | Bị xóa mất khỏi root. Cần trích xuất lại từ `agent-pack.zip`. |
| 4 | `SWEEP_GRID_1D.json` | 1.673 bytes | `bafdc57a2b708d0edbb957e065f8a16ba6d15256940a0b683a6fbb71e524041a` | Bị xóa mất khỏi root. Cần trích xuất lại từ `agent-pack.zip`. |
| 5 | `SWEEP_GRID_1H.json` | 655 bytes | `1ac032dd07a6c340c973884dec469716be2f33a1b21d476927df676b52c780a3` | Bị xóa mất khỏi root. Cần trích xuất lại từ `agent-pack.zip`. |

---

## 5. DANH SÁCH CHI TIẾT THƯ MỤC VÀ TỆP NGOẠI LAI CẦN DỌN DẸP

Khi tiến hành pha phục hồi (implementation/remediation), các mục sau đây **phải được dọn dẹp triệt để** để trả về trạng thái sạch 1:1 chuẩn theo `agent-pack.zip`:

### 5.1. Các thư mục rác / build artifacts / dependencies
1. `bot_ban_moi/target/` (583 tệp, ~hàng trăm MB - build artifacts của Cargo).
2. `bot_ban_moi/argx/node_modules/` (16.699 tệp - thư viện npm).
3. `bot_ban_moi/argx/dist/` (114 tệp - output biên dịch TS).
4. `bot_ban_moi/argx/.git/` (161 tệp - git local repository).
5. `bot_ban_moi/argx/data/` (5 tệp - sqlite databases `argx.db`, `kanban.db` và log files).
6. `bot_ban_moi/argx/tests/` (48 tệp - test bổ sung ngoài gói).
7. `bot_ban_moi/argx/vendor/` (17 tệp - fonts, lightweight-charts bundles).
8. `bot_ban_moi/argx/config/` (1 tệp: `allowlist.arbitrum.json`).
9. `bot_ban_moi/argx/scripts/` (1 tệp: `verify-allowlist.ts`).

### 5.2. Các tệp cấu hình / báo cáo phụ ở root `argx/`
- `argx/.env.bak.*` (các bản backup env)
- `argx/eslint.config.mjs`, `argx/vitest.config.ts`, `argx/tsconfig*.json`
- `argx/package.json`, `argx/package-lock.json`, `argx/.gitignore`
- `argx/PHASE_REPORT_P*.md`, `argx/P4_PROGRESS.md`, `argx/SPEC_CONFLICTS.md`
*(Lưu ý: Gói chuẩn `agent-pack.zip` trong `argx/` CHỈ có duy nhất tệp `argx/.env`)*.

### 5.3. Các tệp nến thô và script phụ trong `build/p9/fixtures/`
Trong `build/p9/fixtures/`, bản chuẩn chỉ có 2 tệp:
- `candles_p9_5.json`
- `candles_year_1d.json`

15 tệp thừa cần dọn dẹp:
- `_build_fixture.mjs`, `_fetch_okx.mjs`, `_fetch_okx_1d.py`, `_fetch_okx_candles.py`
- `_raw_kraken_*.json`, `_raw_okx_*.json`
- `kraken_1m_raw.json`
- `candles_2years_1h.json`, `candles_2years_4h.json`, `candles_year_1h.json` (đây là bản copy trùng lặp, bản chuẩn nằm ở `04_du_lieu/`).

### 5.4. Các thư mục cấu trúc sai lệch
- `bot_ban_moi/docs/`
- `bot_ban_moi/data/`
- `bot_ban_moi/tests_and_probes/`
- `bot_ban_moi/api/` (sau khi khôi phục vào `06_ma_van_hanh/api/`)
- `bot_ban_moi/engine/` (sau khi khôi phục vào `06_ma_van_hanh/engine/`)
- `bot_ban_moi/shell/` (sau khi khôi phục vào `06_ma_van_hanh/shell/`)
- `bot_ban_moi/dashboard/` (sau khi khôi phục vào `07_dashboard/`)

---

## 6. KHẲNG ĐỊNH VỀ THƯ MỤC `bot_ban_cu/`

- Thư mục `c:\Users\Admin\Documents\local bot trade\bot_ban_cu` đã được khảo sát độc lập ở chế độ chỉ đọc (read-only).
- **Không có bất kỳ thao tác chỉnh sửa, đổi tên, ghi đè hoặc di chuyển nào** tác động lên `bot_ban_cu/`. Thư mục này được bảo toàn nguyên vẹn 100%.

---

## 7. KẾT LUẬN & KIẾN NGHỊ CHO PHA TIẾP THEO

1. **Khẳng định tính tương thích dữ liệu**: 237 tệp bị phân tán vẫn giữ nguyên vẹn nội dung và khớp mã băm SHA-256 100%. Do đó, không có dấu hiệu bị hư hỏng nội dung mã nguồn nội tại, mà sai lệch thuần túy nằm ở **cấu trúc cây thư mục** và **sự xâm nhập của các thư mục rác / build artifacts**.
2. **5 tệp thất lạc**: Cần được trích xuất trực tiếp từ file nén gốc `C:\Users\Admin\.gemini\antigravity\brain\4f24257c-f50e-4e3f-bfc3-1a1df5c0cf13\.user_uploaded\media_1794021040675_a0f15dcf.zip`.
3. **Chiến lược khôi phục an toàn nhất**:
   - Sử dụng file nén gốc `agent-pack.zip` làm nguồn sự thật tuyệt đối (single source of truth).
   - Có thể dọn dẹp các thư mục sai lệch (`docs`, `data`, `tests_and_probes`, `api`, `engine`, `shell`, `dashboard`, `target`, các file thừa trong `argx`, `build`) và đồng bộ chuẩn 1:1 từ `agent-pack.zip`.
   - Chạy kiểm tra hash SHA-256 toàn diện với `MANIFEST.sha256` và chạy thử `python verify_from_csv.py` để nghiệm thu.
