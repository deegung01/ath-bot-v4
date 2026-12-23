# PROJECT AUDIT BRIEF — ATH Bot v5.1.1 (Windows Desktop)

> Tài liệu bàn giao cho kiểm toán viên/AI độc lập. Mục tiêu: mô tả **đúng hiện trạng** phần mềm desktop ATH Bot, kiến trúc, luồng dữ liệu, chiến lược, cơ chế an toàn, bằng chứng kiểm thử và các **điểm yếu ứng viên** cần soi. Không chứa secret/token thật.
> Ngày lập: 2026-12-20. Workspace: `C:\Users\Admin\Documents\local bot trade`. Git: branch `fix/network-parse-arbitrum-one`, HEAD `b70cfe2`, **working tree có nhiều thay đổi chưa commit** (toàn bộ V4/V4.2/UI/audit tooling nằm trong working tree).

---

## 1. Tóm tắt sản phẩm

- **ATH Bot** là bot giao dịch **spot long-only** trên DEX, đóng gói thành **ứng dụng desktop Windows**: launcher GUI + backend cục bộ + dashboard web cục bộ.
- Mạng hỗ trợ: **Arbitrum One** (thực thi `ETH-USDT`, `BTC-USDT` — WETH/WBTC vs USDT0) và **Solana** (USDT-quoted; nhóm tokenized stock/xStock như NVDAX-USDT, SPCX-USDT, ANT-USDT, AAPLX-USDT, MSFTX-USDT, TSLAX-USDT, GOOGLX-USDT, AMZNX-USDT, METAX-USDT, SPYX-USDT, QQQX-USDT, COINX-USDT, MSTRX-USDT, GLDX-USDT, CRCLX-USDT, CBBTC-USDT).
- Mục tiêu phần cứng: **Intel N6000 / 4GB RAM / 120GB SSD**, ưu tiên RAM thấp, SQLite cache, không phụ thuộc server bắt buộc.
- Chế độ mặc định: **PAPER** (nếu thiếu `MODE`); hỗ trợ `DRY_RUN`, `PAPER`, `LIVE` (LIVE cần thêm `LIVE_CONFIRM=CONFIRM_LIVE`).
- Tính năng chính:
  - Launcher Windows (WebView2) cấu hình mạng/chế độ/cặp/token/RPC, start/stop backend, xem log, kiểm tra kết nối.
  - Dashboard React: Tổng quan, Kiểm thử lịch sử (V4.2 Adaptive Rotation 1D + Donchian 4H), Cài đặt & An toàn (live config, license, cloud/Supabase), Swap, Telemetry/Ledger, Pair Selection Advisor.
  - Backend Axum API loopback, worker nền tự động chạy chiến lược/execution, SQLite, Telegram bot 2 chiều, Supabase cloud sync, license layer.
  - Chế độ Cloud Edition tùy chọn (`CLOUD_MODE=true`, Docker/Render + Supabase/Vercel).

---

## 2. Kiến trúc tổng thể (Desktop)

```
┌──────────────────────────── ATH-Bot.exe (launcher, Rust tao+wry/WebView2) ───────────────────────────┐
│ ui.html inline (tab Tổng quan / Cài đặt) · paths.rs tìm .env + backend exe · settings.rs đọc/ghi .env  │
│ process.rs: spawn con CREATE_NO_WINDOW + Win32 Job Object KILL_ON_JOB_CLOSE, health poll /health, log   │
└───────────────────────────────────────┬──────────────────────────────────────────────────────────────┘
                                        │ spawn (cùng thư mục / release/ATH-Bot/)
┌───────────────────────────────────────▼──────────────────────────────────────────────────────────────┐
│ ath_bot.exe (crates/api: Axum 0.8 + Tokio + rusqlite bundled)                                         │
│  ├─ static dashboard dist (web/dist) · REST /api/* (Bearer DASHBOARD_AUTH_TOKEN) · /health public     │
│  ├─ worker: v4_worker (strategy tick, rotation overlay, execution) · v3_worker legacy (chỉ V3 cũ)     │
│  ├─ feeds: OKX/Kraken 1H/4H, Yahoo Finance 1D, GeckoTerminal/DexScreener (read-only)                  │
│  ├─ engine: V4.2 rotation/Donchian/features/portfolio/sizing/backtest/WFO/execution/gates/chain         │
│  ├─ SQLite <DATA_DIR>/argx.db: candles cache, pair_states, orders, trades, events, runtime_config...    │
│  ├─ execution: Paper / DryRun / Live (Arbitrum Uniswap v3 · Solana Jupiter + Jito)                    │
│  └─ optional: Telegram long-poll, Supabase sync, license verification, HALT kill-switch file           │
└───────────────────────────────────────────────────────────────────────────────────────────────────────┘
```

- **Không có daemon/service Windows riêng**: người dùng chạy launcher; launcher giữ Job Object để con không mồ côi.
- **Không có backend từ xa bắt buộc**: cloud chỉ là tùy chọn để đồng bộ trạng thái/telegram từ xa.
- **Giao tiếp launcher ↔ backend**: file `.env` (cấu hình), health check TCP `127.0.0.1:<port>/health`, stdout/stderr pipe.
- **Token dashboard**: launcher sinh token 32-hex khi first-run; auto-login bằng URL fragment `#token=...` do launcher mở trong WebView2 / trình duyệt.

---

## 3. Mã nguồn, build, đóng gói

| Thành phần | Đường dẫn | Ghi chú |
|---|---|---|
| Workspace Rust | `Cargo.toml` | members: `crates/engine`, `crates/api`, `crates/launcher`; edition 2021; release `strip=true, lto="thin"` |
| Engine thuần | `crates/engine/src/` | strategy/backtest/features/portfolio/rotation/donchian/execution logic, gates, chain adapters, db, economics |
| API server | `crates/api/src/` | axum routes, feeds, execution, workers, license, telegram, supabase, status, ledger |
| Launcher GUI | `crates/launcher/src/` | Rust `tao` + `wry` (WebView2), `ui.html` inline, Win32 Job Object |
| Web dashboard | `web/` | React 19, Vite 7, TypeScript 5.9, Tailwind 3; build ra `web/dist` |
| Config allowlist | `config/allowlist.{solana,arbitrum}.json` | allowlist cặp + mint/contract |
| Bản phát hành | `release/ATH-Bot/` | `ATH-Bot.exe` (launcher), `ath_bot.exe` (API), `dashboard/dist`, `.env.example`, config, LICENSE |
| Gói zip | `release/ATH-Bot-v5.1.1-windows-x64.zip` | đóng gói bởi `cargo run -p xtask -- package` (ZIP Deflated, clean-tree guard, SHA-256) |
| Audit/repro bundle | `trade_logic/rotation-review/`, `trade_logic/ATH-Bot-rotation-logic-and-test.zip` | source rotation + dữ liệu 5 năm + patch V4.2 + reproducer |

**Lệnh build/verify chuẩn**
```bash
cargo test --workspace
cargo build --release -p api -p launcher
npm --prefix web run build
# Golden V4.2 offline:
cargo run -q -p engine --example repro_rotation_5y -- trade_logic/rotation-review/data/rotation_5y_daily_candles.json
```
- Bản release hiện tại: `ath_bot.exe` sha256 prefix `1e50c8445c43fa96` (13,661,184 B), `ATH-Bot.exe` sha prefix `5056ee6c75861cce` (1,799,680 B), web dist index hash `a4a0a7dd8a6f8965`; binary/zip được copy/sync thủ công giữa `target/release`, root và `release/ATH-Bot` (rủi ro lệch bản nếu quên sync).
- Không được tạo `.bat`/`.cmd`; launcher là `.exe` duy nhất.

---

## 4. Process & runtime model

- **Launcher** (`crates/launcher`):
  - `paths.rs` dò `.env`/`.env.example` cạnh exe hoặc layout dev (`ath_bot/.env`, `argx/.env`); tìm `ath_bot.exe`/`ath.exe`/`argx.exe`/`target/release/api.exe`.
  - `settings.rs` đọc/ghi `.env` (CRLF/LF, giữ secret dạng masked `****` khi DTO trả UI), validate cặp theo allowlist mạng, validate số (slippage, vol, Kelly, RPC...), sinh token 32-hex; first-run bootstrap tạo `.env` từ `.env.example` + token + cặp mặc định.
  - `ui.html` là GUI WebView2: tab Tổng quan (trạng thái, start/stop/mở Dashboard, logs) + tab Cài đặt (mạng, chế độ, cặp, token, RPC, Jito, cloud, license); gọi backend qua `window.ipc.postMessage` và event `window.__ATH_ON_*`.
  - `process.rs` kiểm tra port trùng, tạo Job Object `KILL_ON_JOB_CLOSE`, spawn con ẩn cửa sổ, gom log vòng 400 dòng, poll `/health` để coi là ready.
  - Hạn chế tiềm ẩn: chỉ Windows; phụ thuộc WebView2 runtime; không installer/code-signing/auto-update; không có single-instance mutex toàn hệ thống (chỉ check port/trạng thái nội bộ); nếu người dùng chạy trực tiếp `ath_bot.exe` sẽ bỏ qua Job Object.
- **Backend (`crates/api/src/main.rs`)**:
  - Đọc `.env` qua `ATH_ENV_FILE`/`ARGX_ENV_FILE` hoặc cạnh exe/cwd; parse config fail-closed (MODE/slippage/token); bind `127.0.0.1:<port>` mặc định, `CLOUD_MODE=true` bind `0.0.0.0:$PORT` + CORS config.
  - Khởi tạo `AppState`: config, token, feeds, chain reader/failover (Arbitrum Alloy; Solana RPC), SQLite, Solana client, license, runtime overrides (SQLite), worker wakeup; spawn `v4_worker::spawn_strategy_worker` (và Telegram poll nếu có token).
  - Static serving `dashboard/dist` + SPA fallback; mọi route `/api/*` yêu cầu Bearer token (trừ `/health`).
  - Kill-switch: file `HALT` (env `HALT_FILE`), POST `/api/halt`, DELETE `/api/resume` (alias `/halt`, `/resume`); worker kiểm tra `kill_switch().halted()` trước tick.
- **Worker loop** (`v4_worker.rs`):
  - `V4_WORKER_INTERVAL_S` mặc định 60s, tick ngay lần đầu; chọn pair theo `ENABLED_PAIRS` (mặc định cặp đang chạy), kiểm tra allowlist mạng, `mode` Paper/DryRun/Live, recovery/mạng, lấy ≥505 nến 1H/4H từ cache/feed, tính V4 signal, overlay rotation plan (sector caps, cash shield, forced exits), gọi `execution::execute_order`.
  - `v3_worker` legacy vẫn tồn tại trong code nhưng runtime bị ép `STRATEGY_VERSION=V4`; test V3 worker bị ignore.
  - **Điểm cần soi**: live worker vẫn dùng **V4 1H signal engine + rotation plan overlay** làm tín hiệu vào lệnh/thoát, không chạy trực tiếp backtest V4.2 daily rotation (RS 4 khung 63/126 ngày, breadth, 14-day rebalance, drift) — có thể lệch hành vi so với kết quả backtest.

---

## 5. Bản đồ tính năng người dùng (dashboard)

- **Tổng quan (`OverviewV5.tsx`)**:
  - Header trạng thái kết nối/mode/network; hero tổng tài sản, lãi lỗ, phân bổ tiền mặt/vị thế, drawdown; watchlist cặp (scanner + cặp đang chạy, không giới hạn 5); chart nến local lightweight-charts (1H/4H/1D) + vùng giá vào/SL/trail; card tín hiệu V4/regime; position/history; event ticker; telemetry nâng cao (accordion).
  - Pro mode mở rộng: DecisionCard, QuantRegimePanel, StatusPanel, QuickPresetsCard, scanner bar, Telegram widget.
- **Kiểm thử lịch sử (`V4SimulatorView.tsx`)**:
  - Chỉ còn chiến lược canonical **ROTATION_1D** (Crypto + Tech, preset `CRYPTO_TECH_CORE` 11 mã / `CRYPTO_TECH_EXPANDED` 15 mã) và **DONCHIAN_4H** (Crypto-only, preset `CRYPTO_4H_TREND_ONLY`).
  - Pair Selection Advisor: preset chips, badge Crypto/Tech/Other, đếm số lượng/khuyến nghị, banner cảnh báo, nút “Áp dụng rổ khuyến nghị”; gọi `POST /api/v4/portfolio/evaluate-basket` debounce 300ms.
  - Kết quả: metrics, yearlyReturns, equity + drawdown chart, nhật ký rebalance (1D); chọn 365/730/1095/1825 nến; vốn mô phỏng; advanced config (rebalance, topK, bufferK, crypto/tech slots, σ*, minWeightDelta).
  - Các chiến lược cũ (V2/V3, V4_AUTO, V4_TREND_RIDER, TREND_UP, RANGE_MR, HYBRID/TREND_ONLY/GRID, V4 1H DEX, WFO UI, What-If 1H) đã bị **xóa khỏi UI** và API trả `strategy_retired`.
- **Cài đặt & An toàn (`ServiceCenterView.tsx`)**:
  - Cấu hình bot: network, mode (PAPER/DRY_RUN/LIVE + xác nhận), capital mode, order size, risk (hard SL, trail, breaker), target vol/Kelly, Jito; hiển thị chiến lược cố định “ATH V4 · Xoay vòng 1D (Crypto + Tech)”; pair picker theo mạng + advisor; áp dụng runtime config qua `POST /api/config/runtime` (ghi SQLite, hot reload).
  - Dịch vụ: license status/activate, service info, support diagnostics, cloud endpoint, hướng dẫn Supabase SQL, Render/Vercel snippet, copy SQL; kiểm tra kết nối.
  - Không còn select chiến lược cũ.
- **Swap (`SwapDetailView.tsx`)** + `SwapSection`: xem/thực hiện swap (paper/dry-run/live tùy mode), slippage, estimate, ký và gửi giao dịch.
- **Telemetry/Ledger/Sections**: bảng giá, pool, thanh khoản, volume, latency, notes, ledger/trades/cycles/decisions/alerts; virtual rows cho bảng lớn.
- **Pair catalog**: `web/src/pairMeta.ts` (21 cặp; 17 Solana + 5 Arbitrum, SOL dùng chung), advisor universe `basket.ts` gồm Crypto mở rộng + 12 Tech.
- **Responsive/minimal light UI**: CSS custom, font tối thiểu 12px, sidebar sticky, accordion telemetry, mobile layout; Playwright đã verify 1440x900, 0 console error, 0 request lỗi.

---

## 6. Chiến lược & engine định lượng

### 6.1. V4.2 Adaptive Multi-Regime Rotation (chiến lược chính, backtest 1D UTC)
- File: `crates/engine/src/v4_rotation.rs`, `v4_portfolio.rs`, `v4_basket.rs`; preset mặc định `CRYPTO_TECH_CORE` (BTC/ETH/SOL-USDT + NVDA/GOOGL/AAPL/MSFT/META/AMZN/AMD/TSLA; không GLD/SLV).
- **Dữ liệu**: OKX 1D UTC cho Crypto, Yahoo Finance `range=5y&interval=1d` cho Tech; nến Tech cuối tuần/lễ forward-fill + `is_market_open=false`; warmup 55 ngày; bắt đầu `t=55` (1770 điểm equity).
- **Chỉ báo causal**: EMA50 (alpha 2/51); `ret14/ret30/ret63/ret126` với graceful warmup `d.saturating_sub(w)`; `vol20` = std mẫu log-return 20 ngày × √365.
- **RS** = `0.25 * (r14 + r30 + r63 + r126)` (fallback legacy `0.2*r7+0.3*r14+0.5*r30` chỉ khi `ret_63d==0 && ret_126d==0`).
- **Eligibility**: `!is_stale && close>0 && ema50>0 && close>ema50 && ann_vol_20d>0 && rs>min_rs_threshold`.
- **Chọn rổ**: sort RS giảm dần (tie pair name); Pass 1 hysteresis giữ vị thế mở trong `top_k+buffer_k` (`3+2`) tôn trọng sector caps (`Crypto=1, Tech=3, Other=1`); Pass 2 lấp đủ `top_k`; không đủ điều kiện → 100% cash.
- **Weights**: inverse-vol `1/max(vol, 0.08)` chuẩn hóa, cap `max_pair_weight=0.40`; `vol_scale=clamp(0.28/realized_port_vol_20d, 0.30, 1.0)`; `dd_scale=1` nếu dd≤0.15 else `max(0.40, 1-3*(dd-0.15))`; `breadth = eligible_count/total_assets`, `breadth_scale=clamp(breadth/0.50, 0.40, 1.0)`.
- **Công thức exposure duy nhất**: `total_scale = min(max_total_exposure=0.95, vol_scale * dd_scale * breadth_scale)`; **đã xóa `dd_budget_scale`** (set 1.0) và **không halt 100% cash ở 23%/25%**; `dd>=max_portfolio_dd=0.25` chỉ push alert `PORTFOLIO_DD_LIMIT`.
- **Schedule**: rebalance mỗi 14 ngày neo thứ Tư UTC `(day_index-6) % 14 == 0`, dời sang ngày mở kế tiếp nếu rổ có Tech và ngày đó đóng cửa; daily Cash Shield exit khi `close<=ema50` hoặc stale/invalid; **Buy-and-Hold drift** thực giữa các kỳ rebalance (không constant-mix); phí+trượt giá `10 bps` mỗi chiều; `min_weight_delta=0.05` (target=0 luôn bán ngay; điều chỉnh ≤5% bỏ qua).
- **Kết quả Golden 5 năm (dữ liệu `trade_logic/rotation-review/data/rotation_5y_daily_candles.json`, 2021-12-20→2026-12-18)**: finalUsd **4316.32996**, totalReturn **+331.632996%**, APR **35.220957%**, MaxDD **15.662589%**, Sharpe **1.526699**, trades **335**, rebalance **126**, fees $204.1211; yearly 2022 **-7.0809%**, 2023 **+128.9969%**, 2024 **+69.1616%**, 2025 **+18.4810%**, 2026 **+1.2114%**. Equity 1770 điểm.
- Reproducer offline: `crates/engine/examples/repro_rotation_5y.rs`; bundle audit: `trade_logic/rotation-review/`.

### 6.2. Chiến lược phụ & legacy
- **DONCHIAN_4H**: `crates/engine/src/v4_donchian.rs` — Donchian 30/15 + EMA 24/72 + ATR 3.5, Crypto-only preset `CRYPTO_4H_TREND_ONLY`; là chiến lược phụ, test nhanh 1200 nến 4H cho kết quả yếu hơn rotation.
- **V4 1H engine**: `v4_strategy.rs`, `v4_regime.rs`, `v4_sizing.rs`, `v4_features.rs`, `v4_backtest.rs`, `v4_wfo.rs` vẫn tồn tại nội bộ; phục vụ live worker và unit test; public backtest/WFO không còn phục vụ như chiến lược chọn được (`strategy_retired`).
- **V3/V2**: `v3_engine.rs`, `v3_worker.rs`, `v3_live.rs` legacy — endpoint `/api/v3/signal`, `/api/v3/backtest` trả 410 `strategy_retired`; runtime ép `STRATEGY_VERSION=V4`; một số test legacy V3 worker bị ignore.
- **Fill model backtest 1H cũ**: pool fee 5 bps, base slip 2 bps, vol slip 0.03, impact k 15 bps, stop penetration ×0.10, max slip 50 bps, gas $0.05/$0.01; nhưng không dùng cho V4.2 rotation.
- **Metric definitions V4.2**: APR dùng years = `(last_ts-first_ts)/(365*86400000)` trên curve sau warmup; Sharpe = daily return sample std × √365; yearly lấy equity cuối năm UTC so với vốn đầu/năm trước.

---

## 7. API surface (chính)

- **Public**: `GET /health` (không token; trả mode/strategyVersion/ok).
- **Auth Bearer** (`DASHBOARD_AUTH_TOKEN`): 
  - `GET /api/status`, `/api/market`, `/api/market/scanner`, `/api/candles`, `/api/ledger`, `/api/trades`, `/api/cycles`, `/api/decisions`, `/api/alerts`, `/api/orders`, `/api/telegram/status`
  - `GET /api/v4/signal`, `GET /api/v4/portfolio`, `GET /api/v4/portfolio/presets`, `POST /api/v4/portfolio/evaluate-basket`, `POST /api/v4/backtest`
  - `POST /api/v4/wfo` → **410 `strategy_retired`**; `GET /api/v4/wfo/{job_id}` đọc job cũ nếu có
  - `GET /api/v3/signal`, `GET /api/v3/backtest` → **410 `strategy_retired`**
  - `GET /api/config/summary`, `GET/POST /api/config/runtime` (patch runtime + persist SQLite; reject chiến lược cũ `strategy_retired`)
  - `GET /api/execution/readiness`, `POST /api/paper/reset`
  - `GET /api/license/status`, `POST /api/license/activate`, `GET /api/service/info`, `GET /api/support/diagnostics`, `GET /api/fleet/instances`
  - `POST /api/halt`, `DELETE /api/halt` (alias `POST/DELETE /api/resume`, `POST /halt`, `POST /resume`)
- `POST /api/v4/backtest` nhận `pair`/`pairs`/`preset` (CRYPTO_TECH_CORE, EXPANDED, CRYPTO_4H_TREND_ONLY), `bars` (100..17520; rotation 1D tối đa 1825), `initialCapitalUsd`, `allocation_mode`, `strategy_preset` (`ROTATION_1D|DONCHIAN_4H`), `rebalance_days`, `top_k`, `buffer_k`, `crypto_max_slots`, `tech_max_slots`, `portfolio_target_vol`, `min_weight_delta`, `max_portfolio_dd`; alias snake_case; chiến lược cũ trả 400 `strategy_retired`.
- Response rotation gồm `mode`, `pairs`, `symbols`, `bars`, `candlesLoaded`, `sources`, `degraded`, `warmupRequired/Ready`, `metrics`, `equityCurve`, `yearlyReturns`, `trades`, `rebalances`, `alerts`, `notes`, `config` echo.
- Auth: token chỉ qua header `Authorization: Bearer` (không query); auth guard test cho route mới; cloud mode CORS middleware theo `CORS_ALLOWED_ORIGIN`.

---

## 8. Dữ liệu, cache, feeds & persistence

- **Feeds read-only**:
  - OKX Public API (`/api/v5/market/candles`, `/history-candles`, `instId`, `bar=1H/4H/1Dutc`, pagination `after`, limit 300; chỉ nến đã đóng) + Kraken OHLC fallback; chống lệch giá bằng consensus mid/kiểm tra deviation `MAX_FEED_QUOTE_DEVIATION_BPS`.
  - Yahoo Finance chart `v8/finance/chart/{SYMBOL}?range=5y&interval=1d` (timeout 10s, retry tối đa 2 exponential backoff) cho Tech; parse `chart.result[0]` timestamp + quote OHLCV; cache SQLite.
  - Solana DEX-only pairs dùng GeckoTerminal/cache SQLite (hạn chế quota); DexScreener đọc pool liquidity cho gate mua Solana (timeout/fallback `None` → fail-closed).
- **SQLite** (`<DATA_DIR>/argx.db`, `engine/src/db.rs`, migration idempotent `CREATE TABLE IF NOT EXISTS`):
  - Bảng: `schema_meta`, `intents`, `cycles`, `executions`, `txs`, `route_costs`, `equity`, `events`, `trades`, `v3_state`, `pair_states`, `orders`, `candles_cache` (WITHOUT ROWID, cap 20,000 nến/(pair,tf)), `daily_candles_cache` (WITHOUT ROWID, cap ≥2500), `runtime_config`, `wfo_runs`.
  - Cache nến tăng dần: warm hit từ SQLite; cold/backfill fetch đủ `bars`; lỗi mạng có cache cũ → trả `sqlite_cache_stale` degraded.
  - `runtime_config` lưu runtime overrides (strategy version, network, pair, params), portfolio peak/equity history, rearm legacy keys (chỉ đọc để test legacy không tác động), cấu hình khác; hot reload sau `POST /api/config/runtime`.
  - Rủi ro: một file SQLite không mã hóa; không có backup/restore/rotation tự động; ghi đồng thời worker/API cùng file (busy timeout/WAL cần kiểm chứng); cache cap cứng có thể mất lịch sử cũ; migration chỉ additive.
- **Concurrency / tài nguyên**:
  - Feeds blocking reqwest chạy qua `spawn_blocking`/thread riêng; nhiều request đồng thời có thể tốn RAM/thread; V4.2 rotation fetch có Semaphore max 3 + stagger 150–250ms (xem `v4_live.rs`); giới hạn ring buffer live 200 ngày 1D / 600 nến intraday.
  - Không có rate-limit nội bộ cho API dashboard; worker chạy tuần tự từng pair (delay nhỏ giữa pair); nhiều pair → thời gian tick tăng.
  - Mục tiêu RSS <150MB; đo thực tế debug ~30MB khi backtest UI; chưa benchmark release/N6000.

---

## 9. Luồng thực thi & an toàn (safety controls)

- **Modes**: `Mode::parse`: thiếu/empty → `PAPER`; `DRY_RUN`/`PAPER`/`LIVE`; `LIVE` chỉ có hiệu lực khi `LIVE_CONFIRM=CONFIRM_LIVE` (fail-closed, log warning nếu thiếu); `.env` không có private key → chỉ paper/dry-run; private key present cảnh báo không log value.
- **Buys/sells**: Execution pipeline chuẩn bị quote → gates → ký/gửi/confirm (Axum). Paper: mô phỏng fill/impact/fee/gas; DryRun: gọi thật chuẩn bị/quote/estimate nhưng không ký phát; Live: Arbitrum Uniswap v3 (`arbitrum_exec.rs`) hoặc Solana Jupiter v6 (`solana.rs`), Jito bundle tùy chọn.
- **Allowlist & token safety**:
  - Allowlist theo mạng trong `crates/api` + `config/allowlist.*.json`; launcher/settings/API/worker đều filter.
  - Solana: `solana_mint_for_pair` hardcoded canonical mint cross-check với allowlist, reject mismatch fail-closed `TOKEN_NOT_ALLOWED`; Jupiter quote response phải khớp mint; transaction phải invoke Jupiter v6 program trước khi ký; Jito tip allowlist.
  - Gates (`engine/src/gates.rs`): allowlist target, stale quote (`MAX_QUOTE_AGE_MS`), quote deviation, price impact (`MAX_PRICE_IMPACT_BPS`), slippage vs max, gas cap, simulation success, economics (edge/profit).
  - V4.2 safety bổ sung: `MIN_POOL_LIQUIDITY_USD` mặc định $250,000 (chỉ mua LIVE Solana, thiếu dữ liệu → reject `LOW_POOL_LIQUIDITY`), `MAX_PRICE_IMPACT_BPS` mặc định 50 bps; protective exit leo thang slippage `50→100→200 bps` tối đa 3 lần cách 3s; `LOW_GAS_BALANCE` <0.02 SOL alert + block mở mới; stale feed crypto >36h / tech >5 ngày → không mua mới.
  - Kill switch: file HALT + API; worker skip tick; alert/event; dashboard hiển thị.
  - Supabase/Telegram: token/chat id/service role key trong `.env`; masked khi trả DTO UI; diagnostics scrub secret; không log token.
- **License layer** (`crates/api/src/license.rs`): 
  - Offline key `ATH-<TIER>-<HEX>` checksum = keccak-based (`ath-bot-v4-license-v2`), online Supabase table `licenses`; fallback `TRIAL`/`FULL` all-in-one mặc định (local hiện `trial_default` trả FULL, ghi chú 0đ). License chỉ là lớp mềm phía client, không enforce ở engine/execution.
- **Rủi ro bảo mật ứng viên**:
  - `.env` lưu plaintext token/private key/Supabase keys/Telegram token; không dùng Windows DPAPI/credential vault/ACL đặc biệt.
  - Token dashboard có thể lộ qua URL fragment (lịch sử/DevTools/tiện ích mở rộng); WebView2 load HTML inline và gọi backend loopback không TLS; CORS cloud cần audit kỹ.
  - Không có rate limit/CSRF/Origin check mạnh cho API loopback; nếu malware/local process đọc được `.env` hoặc token thì chiếm quyền điều khiển bot (kể cả LIVE nếu key có).
  - Allowlist file có thể bị sửa cục bộ; Solana có canonical mint hardcoded chống ghi đè, Arbitrum dựa allowlist file + token address; cần kiểm tra xem mọi đường thực thi có cross-check hardcoded không.
  - Phụ thuộc endpoint công khai bên thứ ba (OKX, Kraken, Yahoo, GeckoTerminal, DexScreener, Jupiter, RPC); không có SLAs; có thể bị chặn/rate limit/trả dữ liệu xấu; consensus/validation cần audit.
  - Kiểm tra secret trong log/Telemetry/diagnostics/Support endpoint chưa được fuzz toàn diện.

---

## 10. Kiểm thử & bằng chứng hiện có

- **Test suite** (tính đến 2026-12-20):
  - `cargo test --workspace` **PASS**: API 154 passed / 2 ignored; engine lib 404 passed / 3 ignored; integration (backtest_report, backtest_year_1d, p9_5_decisions, v4_zero_lookahead, multi_chain_stress, recovery_faultinjection, doi_chieu_ts_p9_3) toàn bộ pass; launcher 29 passed.
  - Có ~642 `#[test]/#[tokio::test]` khai báo trong repo; một số test legacy fixture cần data cũ hoặc ignored (config, v3 worker, v3_engine fixture).
  - Tests bao phủ: config fail-closed, allowlist/Solana mint, gates, execution paper/dryrun/live mock, V3/V4 engine/backtest/WFO/rotation/portfolio/donchian, feeds/cache, API routes auth/DTO, worker rotation/execution, launcher settings/process paths.
  - Điểm yếu test: nhiều test dùng mock/local fixtures; chưa có property-based/fuzz; chưa có chaos test mạng thật; chưa có load test đa cặp/24h; Playwright UI/e2e nằm ở script tạm ngoài repo, không tự động trong CI; working tree dirty; build warning còn (dead_code, unused variable `run_v4_worker_tick_with_exec`...).
- **Golden V4.2 offline (bắt buộc)**: reproducer trên `trade_logic/rotation-review/data/rotation_5y_daily_candles.json` ra đúng metrics mục 6.1, annual returns đúng; đã đối chiếu API thật (`POST /api/v4/backtest` preset CORE bars 1825) cùng số.
- **API/UI thực tế**:
  - API rotation cold run OKX+Yahoo ~7.8s, 1825 nến, sources `[okx, yahoo]`, warmupReady true, degraded false; config echo V4.2; `alerts=[]`.
  - Dashboard Playwright 1440x900: 0 console error, 0 bad response, 0 overflowX; hiển thị $4316.33, +35.22% APR, tổng +331.63%, MaxDD -15.66%, 335 chân, yearly 5 năm; ảnh `screenshots/web-13-v42-adaptive.png`; RSS đỉnh ~30MB (debug).
  - Release `ath_bot.exe` smoke test API trả cùng metrics; `ATH-Bot.exe` launcher smoke/static UI Playwright pass trước đó.
  - Chiến lược cũ bị chặn: backtest profile/preset cũ → 400 `strategy_retired`; WFO / v3 routes → 410 `strategy_retired`; config runtime V3/profile cũ → 400/`strategy_retired`; UI/launcher không còn option cũ.
- **Giới hạn bằng chứng**: chưa test đặt lệnh thật trên DEX/mainnet với tiền thật; chưa kiểm chứng kết quả backtest V4.2 với dữ liệu độc lập ngoài Yahoo/OKX; chưa chạy stress test phí 3×/bỏ NVDA/14 pha ngày lịch của spec (chỉ chạy golden chính).

---

## 11. Điểm yếu / câu hỏi kiểm toán ưu tiên

### 11.1. Định lượng & chiến lược
1. Backtest V4.2 là daily rotation nhưng **live worker chạy V4 1H signal + rotation overlay**; có drift hành vi giữa backtest và live không? Có cần port đúng V4.2 vào live worker không?
2. Overfitting/survivorship: universe 11 mã được chọn hậu nghiệm (NVDA/TSLA...), chỉ 5 năm, 1 lần test; chưa có walk-forward/out-of-sample V4.2; kết quả +331% có đáng tin khi đổi universe/period không?
3. Dữ liệu: Yahoo `quote.close` (không adjclose), OKX 1Dutc, không xử lý split/dividend rõ ràng; forward-fill Tech cuối tuần; lookahead: tín hiệu và fill cùng close ngày t; cần audit độ chính xác dữ liệu và khả năng sống sót khi feed lỗi.
4. Chi phí/trượt giá backtest 10 bps/chiều cố định, chưa mô phỏng impact depth/MEV/Jito thực tế; kết quả trên DEX Solana/Arbitrum có thể kém hơn.
5. `dd_scale`/`breadth_scale`/`min_weight_delta`/drift được thiết kế khớp golden; cần kiểm tra có thiên lệch tham số (curve-fit) hay không; test độ bền các tham số lân cận.

### 11.2. Kiến trúc desktop & vận hành
6. Release sync thủ công nhiều bản copy (`root`, `target/release`, `release/ATH-Bot`, `dashboard/dist` 4 nơi) → dễ lệch binary/web/config; zip không có chữ ký số, không có auto-update/installer/MSI/uninstaller.
7. Launcher chỉ Windows/WebView2; phụ thuộc runtime cài sẵn; nếu WebView2 lỗi/cũ, UI chết; không có single-instance lock toàn cục; chạy trực tiếp backend bỏ qua Job Object.
8. Backend single-process: worker + API + feeds cùng进程; feed blocking/reqwest + spawn_blocking; SQLite một file không encrypt/backup; chưa rõ xử lý busy/lock khi worker + API + nhiều request đồng thời; không có graceful shutdown/rotation log/restore backup.
9. Khôi phục sau crash: order/tx state trong SQLite có recovery idempotency test, nhưng cần audit `recovery.rs`, nonce, pending tx, duplicate broadcast, reconciliation số dư on-chain.
10. Cloud mode (`CLOUD_MODE=true`, Render free, Supabase service role key) mở rộng bề mặt tấn công; CORS/loopback/token/license qua Internet cần audit.

### 11.3. Bảo mật
11. `.env` plaintext secrets (private key, dashboard token, Telegram token, Supabase service role key); không dùng DPAPI/keyring; quyền file/ACL chưa rõ.
12. Auth: token trong URL hash, không TLS loopback, không rate-limit/khóa tài khoản, `/health` public; nếu local malware đọc token/.env → chiếm bot; CORS cloud phải fail-closed.
13. License offline checksum dễ bị reverse/craft key; `trial_default` trả FULL all-in-one; license không được enforce trong execution -> không phải cơ chế bảo vệ thực sự.
14. Solana safety tốt hơn (canonical mint, Jupiter program, pool liquidity, impact, slippage escalation) nhưng cần audit Arbitrum equivalent, Jito tip allowlist, token decimals/rounding, quote route poisoning, RPC giả mạo.
15. Telegram bot/Supabase sync có thể rò dữ liệu nhạy cảm hoặc bị lợi dụng nếu token/chat id lộ; support diagnostics cần kiểm tra scrub thật sự mọi trường.

### 11.4. UI/UX & chất lượng mã
16. UI là web local trong WebView2; nhiều view/cũ còn code legacy V3/V4 (`v3_live.rs`, `v3_worker.rs`, comments/labels) tăng bề mặt bảo trì; working tree nhiều thay đổi chưa commit, release binary build từ source dirty.
17. Không thấy test tự động end-to-end/Playwright trong CI repo (script verify nằm temp); chưa có coverage report; nhiều dead_code warnings; chưa có load/soak test 24/7 nhiều cặp trên N6000.
18. Trải nghiệm người dùng: không có hướng dẫn backup/restore `.env`/DB, không có cảnh báo khi token/private key lưu plaintext, không có chẩn đoán nguồn feed lỗi theo thời gian dài, không có giới hạn rõ ràng khi chọn 20–30 cặp (RAM/API/rate limit).

---

## 12. Danh mục file chính cho auditor

| File | Vai trò |
|---|---|
| `crates/api/src/main.rs` | entrypoint backend: env/config, bind loopback/cloud, state, worker spawn, static UI |
| `crates/api/src/app.rs` | router, AppState, auth, config, allowlist helpers; static service |
| `crates/api/src/v4_live.rs` | API signal/portfolio/presets/evaluate-basket/backtest, rotation request plan, WFO retired, config echo |
| `crates/api/src/v4_worker.rs` | live loop, per-pair tick, rotation overlay, execution, recovery, safety gates |
| `crates/api/src/v3_live.rs` / `v3_worker.rs` | legacy V3 endpoints (retired) + worker cũ (ignored) |
| `crates/api/src/feeds.rs` | OKX/Kraken/Yahoo/Gecko/DexScreener clients, consensus, staleness, SQLite caches |
| `crates/api/src/execution.rs` | Paper/DryRun/Live order execution, Solana/Arbitrum adapters, protective exit, liquidity gate |
| `crates/api/src/license.rs` | offline/online license, config summary/runtime patch, diagnostics |
| `crates/api/src/telegram.rs`, `supabase.rs`, `status.rs`, `ledger.rs`, `halt.rs`, `store.rs` | Telegram/Supabase/status/ledger/kill-switch/storage |
| `crates/engine/src/v4_rotation.rs` | V4.2 daily rotation backtest, indicators, drift, minWeightDelta, yearly returns |
| `crates/engine/src/v4_portfolio.rs` | RS 4 khung, breadth/vol/DD scaling, sector caps, hysteresis, weights |
| `crates/engine/src/v4_basket.rs` | sector classify, presets, Pair Advisor rules |
| `crates/engine/src/v4_strategy.rs` / `v4_regime.rs` / `v4_sizing.rs` / `v4_features.rs` | V4 1H strategy engine (live overlay + legacy unit tests) |
| `crates/engine/src/v4_donchian.rs` | Donchian 4H backtester |
| `crates/engine/src/v4_backtest.rs` / `v4_wfo.rs` | V4 1H backtest/fill model/WFO (internal/retired UI) |
| `crates/engine/src/v3_engine.rs` | legacy V3 3-armor/grid engine |
| `crates/engine/src/gates.rs`, `economics.rs`, `chain/*` | execution gates, cost model, Arbitrum/Solana chain/signer/allowlist |
| `crates/engine/src/db.rs` | SQLite schema/migrations/cache/queries |
| `crates/launcher/src/*` | Windows launcher: `app.rs`, `process.rs`, `settings.rs`, `paths.rs`, `ui.html` |
| `web/src/App.tsx`, `views/V4SimulatorView.tsx`, `views/ServiceCenterView.tsx`, `views/OverviewV5.tsx`, `views/SwapDetailView.tsx` | dashboard chính |
| `web/src/api.ts`, `types.ts`, `pairMeta.ts`, `basket.ts`, `useBasketAdvisor.ts`, `components/BasketAdvisor.tsx` | API client, types, pair/advisor |
| `config/allowlist.{solana,arbitrum}.json` | allowlist cặp |
| `.env.example`, `README.md`, `CONTEXT.md`, `AGENTS.md`, `trade_logic/rotation-review/` | cấu hình mẫu, tài liệu, bundle audit V4.2 |

---

## 13. Checklist câu hỏi cho kiểm toán viên

1. **Đúng đắn tài chính**: V4.2 rotation có lookahead, survivorship, overfit, hay lỗi giá/cost/fee/rebalance/drift không? So khớp độc lập với `repro_rotation_5y` và dữ liệu JSON.
2. **Live vs backtest parity**: live worker có thực thi đúng V4.2 không? Có race/mismatch giữa signal 1H, rotation plan, forced exit, min_weight_delta, cash shield?
3. **An toàn tài sản**: còn đường nào ký/gửi lệnh vượt allowlist, sai mint, sai decimals, slippage/impact quá cao, hoặc khi thiếu dữ liệu liquidity? Audit luồng Arbitrum + Solana + recovery/retry.
4. **Bảo mật desktop**: token/private key/API key có thể bị lộ qua `.env`, URL, log, diagnostics, IPC, WebView2, CORS cloud, Supabase/Telegram không?
5. **Ổn định vận hành**: crash/restart giữa lệnh, SQLite lock/corruption, feed downtime, memory leak 24/7, N6000/4GB, worker interval, job object/port conflict.
6. **Chất lượng & phát hành**: test coverage thực, build reproducibility, artifact sync, code-signing, update path, dirty worktree, legacy dead code.
7. **Tuân thủ UX/sản phẩm**: người dùng có thể vô tình bật LIVE / nhập sai / hiểu sai kết quả backtest / chọn cấu hình quá tải không? Thông báo lỗi có trung thực, fail-closed không?
8. **Đề xuất ưu tiên**: liệt kê finding theo severity (Critical/High/Medium/Low), bằng chứng file:line + cách tái hiện, và bản vá tối thiểu.
