# ATH Bot V4.1 — Quantitative Multi-Pair Solana & Arbitrum Trading Engine

[![License: MIT](https://img.shields.io/badge/License-MIT-emerald.svg)](LICENSE)

**ATH Bot V4.1** là phần mềm giao dịch định lượng tự hành 1-Click trên Windows x64 (`ATH-Bot.exe` + `ath_bot.exe`), tối ưu siêu nhẹ cho phần cứng phổ thông (**Intel N6000 / 4GB RAM / 120GB SSD**), tuyệt đối **không dùng `.bat` / `.cmd`**, mặc định an toàn **`MODE=PAPER`**.

---

## 1. Điểm nổi bật V4.1
- **1-Click Zero-Config Bootstrap**: Giải nén ZIP và mở `ATH-Bot.exe` — tự động khởi tạo `.env` từ `.env.example`, tự sinh `DASHBOARD_AUTH_TOKEN` ngẫu nhiên 32-hex và tự chép vào Clipboard khi bấm **Mở Web Dashboard**.
- **Đa cặp tự luân chuyển trên Solana Mainnet (Jupiter v6)**:
  - Danh mục mặc định: `ENABLED_PAIRS=CBBTC-USDT,NVDAX-USDT,SPCX-USDT,ANT-USDT` (hỗ trợ thêm `SOL-USDT`, `ETH-USDT`, `BTC-USDT`, `ARB-USDT`, `LINK-USDT`).
  - **Bảo vệ phí Gas SOL gốc**: Không dùng WSOL trong danh mục mặc định và khóa cứng dự trữ `>= 0.01 SOL` (`minSolBalanceLamports = 10_000_000`) để ví treo 24/7 cả tháng không bao giờ kẹt gas.
  - **Nguồn nến 1H đa tầng**: OKX + Kraken + **GeckoTerminal / DexScreener** cho token SPL trên Solana, lưu đệm SQLite `candles_cache`.
- **Quản trị Rủi ro Định lượng V4**:
  - **Bayesian 4-State Regime Filter**: `TREND_UP`, `RANGE_MR`, `VOL_EXPANSION`, `BEAR_SHIELD` (tự động giữ 100% USDT Cash Shield khi thị trường xấu).
  - **Shared Portfolio Equity & Volatility-Parity Rotation**: Xếp hạng đa cặp theo sức mạnh tương đối (`0.2*r7d + 0.3*r14d + 0.5*r30d`) chia biến động Yang-Zhang, trần `<= 40%` mỗi cặp, trần `<= 15%` độ sâu thanh khoản pool, và **ngắt `BUY` toàn danh mục khi Drawdown chạm `10%`**.
  - **Walk-Forward Optimization (WFO) & Deflated Sharpe Ratio (DSR)**: Tích hợp sẵn bộ mô phỏng 17.520 nến 1H và kiểm định chống overfit ngay trên giao diện Web.
- **Bảo mật & Chống ký mù (Fail-Closed)**:
  - Xác thực Program ID `JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4` bên trong giao dịch Solana trước khi ký Ed25519 cục bộ.
  - Đối soát `RecoveryGate` fail-closed (`confirmed` / `finalized`), Loopback `127.0.0.1:8787`, Constant-time Bearer Auth, che khoá riêng vĩnh viễn.

---

## 2. Cấu trúc dự án
- `bot_ban_moi/06_ma_van_hanh/engine/`: Rust Quant & Chain Core (`v4_vol`, `v4_features`, `v4_regime`, `v4_sizing`, `v4_strategy`, `v4_portfolio`, `v4_backtest`, `v4_wfo`, `chain/solana`, `recovery`, `db`).
- `bot_ban_moi/06_ma_van_hanh/api/`: Axum REST API, Autonomous 24/7 V4 Multi-Pair Worker, GeckoTerminal/OKX/Kraken Feeds, Telegram 2 chiều & Supabase Telemetry.
- `bot_ban_moi/06_ma_van_hanh/launcher/`: Trình điều khiển Desktop `ATH-Bot.exe` (`tao` + `wry` Edge WebView2).
- `bot_ban_moi/07_dashboard/`: Giao diện Web **Chart-First Cockpit** (React + TypeScript + `lightweight-charts` offline).
- `release/ATH-Bot/`: Bản đóng gói thương mại/mã nguồn mở 1-Click Windows x64 (`< 15 MB` ZIP).

---

## 3. Khởi chạy & Kiểm thử từ mã nguồn
```powershell
# Chạy toàn bộ kiểm thử Rust workspace
cargo test --manifest-path bot_ban_moi/Cargo.toml --workspace --offline

# Kiểm tra kiểu & build giao diện Web Dashboard
npm --prefix bot_ban_moi/07_dashboard run build

# Build binary phát hành tối ưu dung lượng
cargo build --release --manifest-path bot_ban_moi/Cargo.toml -p api -p launcher --offline
```

## 4. Giấy phép
Phát hành theo giấy phép **[MIT License](LICENSE)**. Phần mềm chỉ phục vụ mục đích công cụ kỹ thuật tự quản (non-custodial); người dùng tự chịu trách nhiệm với rủi ro thị trường khi bật chế độ `LIVE`.
