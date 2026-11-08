# LOCAL BOT TRADE — ATH BOT

Thư mục dự án được phân tách thành 2 thư mục độc lập, sạch sẽ và nguyên vẹn 100%:

---

## 1. 📁 `bot_ban_moi/` (ATH Bot — Phiên bản Sẵn sàng Bàn giao / Production-Ready)
Đã được kiểm định toàn diện, nâng cấp chất lượng bàn giao (Delivery Readiness **97.5/100**) và đồng bộ hóa thương hiệu **ATH Bot** trên toàn bộ các tầng (khớp 100% bảng băm `MANIFEST.sha256` gồm **275/275 tệp**):
* **`01_bao_cao/`**: Báo cáo backtest thực tế và Báo cáo Kiểm định Chất lượng Bàn giao (`DELIVERY_AUDIT_REPORT_ATH_BOT.md`).
* **`02_so_lieu/`**: 5 tệp CSV kết quả sweep gốc (`sweep_1d.csv`, `sweep_1d_confirm.csv`, `sweep_1h.csv`, `sweep_2y_1h.csv`, `sweep_realcost.csv`).
* **`03_ma_de_soi/`**: Mã nguồn đối chiếu trọng tâm (`economics.rs`, `gates.rs`, `engine_tests_backtest_year_1d.rs`, `probe_fee_tiers_25usd.mjs`).
* **`04_du_lieu/`**: Dữ liệu nến thật (`candles_year_1d.json`, `candles_year_1h.json`, `candles_2years_1h.json`, `candles_p9_5.json`).
* **`05_spec/`**: Đặc tả kiến trúc toàn văn của **ATH Bot**, `DASHBOARD_SPEC.md`, `DESIGN_RULES.md`, `.env.example`.
* **`06_ma_van_hanh/`**: Toàn bộ mã nguồn vận hành đã đồng bộ hóa sang **ATH Bot** (hỗ trợ biến môi trường `ATH_*` tương thích ngược với `ARGX_*`) gồm `engine/` (Rust), `api/` (Axum), `shell/` (Go Win32 `athshell`), `argx_src/` (TypeScript).
* **`07_dashboard/`**: Giao diện **ATH Bot — Trading Terminal** (React + Vite + TypeScript) đã tích hợp gói biểu đồ `lightweight-charts` offline, `tsconfig.json`, nút **Dừng Khẩn Cấp (Emergency Kill-Switch)** có xác nhận 2 bước và gói build `dist/` sẵn sàng chạy ngay.
* **`argx/` & `build/`**: File môi trường `.env` (chế độ PAPER an toàn) và `build/p9/fixtures/`.
* **Các tệp gốc**: `Cargo.toml`, `Cargo.lock`, `MANIFEST.sha256` (275 tệp khớp 100%), `README_AGENT.md`, `RUNBOOK_CHAY_THAT.md`, `verify_from_csv.py` (tự động hỗ trợ UTF-8 trên Windows PowerShell).

---

## 2. 📁 `bot_ban_cu/` (Bản bot cũ lưu trữ)
Toàn bộ mã nguồn, các gói phát hành (`dist-release`), giao diện dashboard cũ và tài liệu trước đây của dự án (23.764 tệp, 329.219.903 bytes), được giữ nguyên trạng 100% để đối chiếu khi cần.
