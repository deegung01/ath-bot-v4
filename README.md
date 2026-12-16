# LOCAL BOT TRADE — ATH BOT v3 ALL-IN-ONE

Dự án gồm mã nguồn **ATH Bot v3 All-In-One** (`bot_ban_moi/`), gói phát hành thương mại Windows x64 (`release/ATH-Bot/`), và bản lưu trữ tham chiếu (`bot_ban_cu/`).

---

## 1. Kiến trúc ATH Bot v3 All-In-One (`bot_ban_moi/`)
* **`06_ma_van_hanh/engine/` (Rust Core)**: Động cơ chiến lược **V3 Cash Shield + 3 Giáp** (Hard SL `-3.5%`, Trailing Stop `+4%/-3%`, Circuit Breaker `2-SL Lock 72h`, Warm-up 505 nến 1H), hỗ trợ hồ sơ `HYBRID` (Trend + Range scalp an toàn khi sideway) và `TREND_ONLY`, tự thích nghi vốn `AUTO` / `MANUAL`.
* **`06_ma_van_hanh/api/` (Axum Backend)**: Máy chủ REST API & Telemetry cục bộ (bất biến loopback `127.0.0.1:8787`, Bearer Token), đa cặp `ETH-USDT` / `BTC-USDT` / `SOL-USDT`, Live Scanner 3 cặp (`/api/market/scanner`), Cấu hình Nóng (`/api/config/runtime`), Resume (`/api/resume`), Multi-RPC Arbitrum Failover, Telegram 2 chiều và đồng bộ Supabase Cloud.
* **`06_ma_van_hanh/launcher/` (Rust WebView2 Launcher)**: Trình khởi chạy `ATH-Bot.exe` (`tao` + `wry` WebView2), tối ưu nhẹ cho **Intel N6000 / 4GB RAM**, che vĩnh viễn bí mật, **0 tệp `.bat`/`.cmd`**.
* **`07_dashboard/` (Web Dashboard — Chart-First Cockpit 2026)**: Giao diện React + TypeScript (Carbon-Obsidian Pro, `lightweight-charts` offline) với Live Scanner 3 cặp, 3 Preset 1-Click (`An toàn` / `Cân bằng` / `Tăng trưởng`), biểu đồ nến trung tâm, Cấu hình Nóng, nút Resume 2 bước, Xuất CSV (`ath-bot-trades.csv`), và Bộ mô phỏng V3.

---

## 2. Gói phát hành thương mại (`release/ATH-Bot/`)
* Chứa `ATH-Bot.exe`, `ath_bot.exe`, `dashboard/dist/`, `.env` (mặc định `MODE=PAPER`, `V3_CAPITAL_MODE=AUTO`, `V3_TRADING_PAIR=ETH-USDT`, `V3_STRATEGY_PROFILE=HYBRID`), `HUONG_DAN_SU_DUNG.txt` và gói nén `release/ATH-Bot-v1.0.0-windows-x64.zip`.
* Hỗ trợ **1-Click Cloud Free-Tier** (Supabase + Render + Vercel + UptimeRobot) để giám sát từ xa không cần mở port.

---

## 3. Lưu trữ (`bot_ban_cu/`)
Giữ nguyên trạng mã nguồn và tài liệu thế hệ trước để đối chiếu khi cần.
