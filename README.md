# ATH Bot v5.3.0

Local-first quantitative trading desktop app for Windows — **V4.2 Adaptive Multi-Regime Rotation (Crypto + Tech)**, Pair Selection Advisor, hardened Windows security, and one-command reproducible release packaging. Engineered for low-power hardware (**Intel N6000 / 4GB RAM / 120GB SSD**).

> **Safety default:** `MODE=PAPER` when unset; `MODE=LIVE` requires explicit `LIVE_CONFIRM=CONFIRM_LIVE` (fail-closed). Secrets are never logged or exposed in UI/API responses. No `.bat`/`.cmd` files are used anywhere in the build or runtime.

### What's new in v5.3.0 — “Sổ lệnh” / Dispatch Board launcher
- **A distinct launcher, not another green SaaS dashboard:** warm paper background, sharp 1px rules, Bahnschrift display + Cascadia Mono figures, cobalt action accent, and one dark graphite “Hồ sơ hiện tại” instrument panel with a signal pilot LED and the real allowed-pair ribbon.
- **One clear action per state:** big `Bắt đầu bot` under the status headline when stopped; when running, the focus moves to `Mở Dashboard →`; `Dừng` / `Khởi động lại` stay secondary. Logs remain a collapsed ruled row.
- **Dispatch-board Settings:** steps 01 Mạng and 02 Chế độ sit side by side; step 03 Cặp hiển thị uses a full-width compact ticker grid so all allowed pairs are visible; LIVE mode gets a striped confirmation rail; the save bar stays pinned at the bottom.
- **Calmer data colour:** rainbow per-pair dots replaced by two sector tones (Crypto blue / tokenised equity grey); mode pilot colours: PAPER blue, DRY_RUN amber, LIVE red.
- **Dashboard theme bridge:** paper/cobalt tokens, Bahnschrift headings and sharp radii so the dashboard reads as the same product as the launcher (layout components unchanged).

### What's new in v5.2.0
- **Launcher redesign (the first screen customers actually see):** new sidebar workspace layout, clear status hero + 4 quick-info tiles, primary actions top-right, collapsed log drawer instead of a giant log panel, and a simple 3-step setup (network → mode → primary pair).
- **Simple settings by default:** the 17-checkbox “Theo dõi/đối soát” grid is removed from the main view and moved into a collapsed advanced fold; only the primary display pair is chosen by simple single-select cards. Wallet/RPC/Supabase/risk thresholds remain inside “Ví, bảo mật & nâng cao” (closed by default).
- **Visible version:** launcher sidebar shows `ATH Bot v5.2.0`; the release zip and `/health` carry the same version.

### What's new in v5.1.2
- **Market scanner covers the full rotation execution set** on the active network (plus `ENABLED_PAIRS`), so Overview/Pro show prices for all executable pairs instead of blank `—` rows (DEX-only pairs use the cached/DexScreener snapshot path).
- **Clearer money labels:** Settings now calls the AUTO value **“Trần cỡ lệnh tối đa (AUTO)”** with a hint explaining that the actual live sizing (e.g. `0.5%`) is signal/volatility-driven and usually lower; watch-only pairs outside the active rotation are tagged **“Chỉ theo dõi”** in Settings, and the Launcher explains allowlist vs. rotation execution.
- **Error/stale honesty:** the `500` + `noData` banner no longer claims old numbers are shown; stale Overview shows a **“Số cũ”** tag next to total assets and replaces “thời gian thực” with “dữ liệu lần cập nhật gần nhất”.
- **Polish:** remaining `Copy` buttons renamed to **Chép**, Simulator chart axis/end labels use `$` + thousands separators and consistent **“Năm 2026”** ticks, Launcher pair list shows a scroll hint and explains locked Dashboard buttons.
- All workspace binaries, dashboard dist copies, release folder and ZIP are rebuilt from one commit; stale `target/release/ath_bot.exe` is refreshed.

### What's new in v5.1.1
- Static dashboard responses now send `Cache-Control: no-store` for `/` and HTML (hashed `/assets/*` are immutable), so upgrades are visible immediately instead of reusing old WebView2/browser cache.
- `/health` exposes the app version and the Simple-mode footer shows `ATH Bot v…` so customers can verify which build they are running.

### What's new in v5.1.0
- **Audit remediation:** safe LIVE rebalance (2-phase SELL → BUY, retry-safe order ids, persistent pending cycle), Solana SOL-USDT WSOL/native handling without phantom positions or gas over-counting, real feed consensus gates, checked amount casts, real cash/equity reconciliation, recovery gate before entries, CSPRNG auth tokens, DPAPI for token/RPC secrets, explicit CORS, separate auth-exchange rate limit.
- **UX overhaul:** first-run onboarding 3 steps, always-visible safety bar/emergency stop in Simple mode, truthful multi-asset rotation model on Overview/Settings/Simulator, plain-language default screens with technical details collapsed, Golden-snapshot vs live-cache explanation + risk warning, friendly 401/500/stale states, mobile layout fixes.
- **Ops:** ZIP **Deflated** packaging with clean-tree guard, verified root binary copies, CI typecheck + Golden assert + packaging smoke; DB WAL + 7-day backup; env path fixed to release exe dir.

---

## Highlights

### Strategy — V4.2 Adaptive Rotation 1D (Crypto + Tech)
- Presets: `CRYPTO_TECH_CORE` (3 Crypto: BTC/ETH/SOL-USDT + 8 Tech: NVDA, GOOGL, AAPL, MSFT, META, AMZN, AMD, TSLA), `CRYPTO_TECH_EXPANDED` (3 Crypto + 12 Tech), `CRYPTO_4H_TREND_ONLY` (3 Crypto, Donchian 4H).
- No gold (`GLD`/`SLV`) in presets/recommendations.
- **Momentum 4 khung** `RS = 0.25 * (r14 + r30 + r63 + r126)` with graceful warmup to start at `t = 55`.
- **Breadth scaling** `breadth_scale = clamp(eligible/total / 0.50, 0.40, 1.0)`; **vol targeting** `vol_scale = clamp(0.28 / realized_vol_20d, 0.30, 1.0)`; **DD brake** `dd_scale = max(0.40, 1 - 3*(dd - 0.15))`.
- Single exposure formula: `total_scale = min(0.95, vol_scale * dd_scale * breadth_scale)` — **no `dd_budget_scale`**, no hard halt to cash at 23%; `dd >= max_portfolio_dd (25%)` only emits `PORTFOLIO_DD_LIMIT` alert.
- Rebalance every **14 days** anchored Wednesday UTC (deferred to next market day if US equities closed), `top_k=3`, `buffer_k=2`, crypto slot cap 1 / tech slot cap 3, inverse-vol weights capped 40%, `min_weight_delta=0.05` (target `0` always exits immediately), **buy-and-hold drift** between rebalances, costs **10 bps/side**.
- Daily Cash Shield exit (`close <= EMA50`, stale/invalid feed or `vol20 <= 0`) with protective slippage escalation `50 → 100 → 200 bps`.
- **Live worker parity:** `v4_worker` uses the same engine functions as the backtest (`engine::v4_rotation::align_daily_series`, `compute_indicators`, `compute_rotation_plan_with_vol`), symbol mapping (`NVDA ↔ NVDAX-USDT` etc. via `v4_symbol_map`), idempotent rebalance day persistence (`last_rebalance_day_index`), startup + pre-rebalance **on-chain balance reconciliation** (`RECONCILE_DRIFT_DETECTED` when drift >2%), and safe skip `EXEC_PAIR_UNAVAILABLE_ON_NETWORK`.
- **Pair Selection Advisor:** `GET /api/v4/portfolio/presets`, `POST /api/v4/portfolio/evaluate-basket`; dashboard preset chips, sector badges/counts, warning/optimal banner, one-click “Áp dụng rổ khuyến nghị”.
- Legacy strategies (V2/V3, `V4_AUTO`, `V4_TREND_RIDER`, `TREND_UP`, `RANGE_MR`, `HYBRID`, `TREND_ONLY`, `GRID`, DEX 1H mode, WFO/What-If 1H UI) are **removed from UI/launcher** and rejected by public API with HTTP 400/410 `strategy_retired`. Runtime is forced to `STRATEGY_VERSION=V4`.

### Golden Benchmark V4.2 (offline reproducer)
Data: `trade_logic/rotation-review/data/rotation_5y_daily_candles.json` (11 symbols, 1,825 UTC days, 2021-12-20 → 2026-12-18).

```bash
cargo run -q -p engine --example repro_rotation_5y -- trade_logic/rotation-review/data/rotation_5y_daily_candles.json
```

| Metric | Result |
|---|---:|
| Final equity | **$4,316.33** |
| Total return 5Y | **+331.63%** |
| APR | **35.22%** |
| Max drawdown | **15.66%** |
| Sharpe | **1.527** |
| Trades / Rebalances | **335 / 126** |
| Yearly (2022/23/24/25/26) | -7.08% / +129.00% / +69.16% / +18.48% / +1.21% |

### Desktop security & operations
- **Windows DPAPI secret store:** `PRIVATE_KEY`, `SOLANA_PRIVATE_KEY`, `TELEGRAM_BOT_TOKEN`, `SUPABASE_SERVICE_ROLE_KEY`, `DASHBOARD_AUTH_TOKEN`, and RPC URL keys (`RPC_URL_*`, `ARB_RPC_*`, `SOLANA_RPC_*`) are stored in `.env` as `dpapi:<base64>` (CurrentUser, `CRYPTPROTECT_UI_FORBIDDEN`). Launcher encrypts on save; API decrypts in RAM only (including token auth and RPC endpoints/signers). Plaintext secrets in legacy `.env` still load but trigger `PLAINTEXT_SECRET_DETECTED` + dashboard **“Khoá bảo vệ ngay”** one-click migration. Launcher/API backups never contain plaintext secrets. Never commit real tokens/RPC API keys; set `CORS_ALLOWED_ORIGIN` to the explicit dashboard origin (wildcard `*` is rejected).
- **Desktop Supabase:** `SUPABASE_ANON_KEY` + Row Level Security; `SUPABASE_SERVICE_ROLE_KEY` in desktop triggers a high-risk warning.
- **Auth without token in URL:** launcher WebView2 injects `window.__ATH_AUTH_TOKEN__` in RAM only (no URL/hash/localStorage). External browsers use one-time code: launcher calls `POST /api/auth/issue-code` (Bearer, 30s TTL, single-use) and opens `/?auth_code=...`; dashboard exchanges via `POST /api/auth/exchange` for an `HttpOnly` session cookie (`SameSite=Strict` locally; `SameSite=None; Secure` in `CLOUD_MODE=true` for cross-origin Vercel→Render). `Authorization: Bearer` is still supported for API/automation. `POST /api/auth/exchange` has its own rate-limit bucket so brute-force attempts cannot exhaust the operator mutation quota.
- **Loopback hardening:** when `CLOUD_MODE=false`, `Origin`/`Host` must be loopback (`127.0.0.1`/`localhost`/`::1`) else HTTP 403; mutation routes (`/api/config/runtime`, `/api/halt`, `/api/security/encrypt-secrets`, etc.) are rate-limited (HTTP 429).
- **Data feeds:** OKX/Kraken for Crypto 1H/4H/1D UTC; Yahoo Finance 1D prefers `indicators.adjclose` (fallback `quote.close`) to prevent stock-split false crashes. When `adjclose` is used, `open/high/low` are rescaled by `adjclose / quote.close` (when `quote.close > 0`) so OHLC stays consistent across splits; `low <= min(open, close)` and `high >= max(open, close)` invariants are enforced, with safe fallback to unscaled `quote.close` (or skipping the bar if raw close is missing). Tech weekend/stale data forward-filled with `is_market_open=false`; weekend Tech buy blocked when DEX quote deviates >`MAX_DEX_REF_DEVIATION_BPS` (default 300 bps) with `WEEKEND_PRICE_DEVIATION`.
- **Execution safety:** per-network pair allowlist + canonical Solana mint cross-check (`TOKEN_NOT_ALLOWED` fail-closed), Jupiter v6 program verification before signing, min pool liquidity `$250,000` / max price impact `50 bps` for Solana buys, `LOW_GAS_BALANCE` guard (<0.02 SOL), stale-feed rejection, `HALT` kill-switch file/API, recovery gate before orders. **Arbitrum execution supports only `ETH-USDT` (WETH/USDT0) and `BTC-USDT` (WBTC/USDT0)**; `v4_symbol_map` maps only those two and returns `EXEC_PAIR_UNAVAILABLE_ON_NETWORK` for `SOL-USDT`/Tech on Arbitrum (safe skip). **Solana execution is USDT-quoted** (USDT mint in allowlist; `USDC` kept `tradable:false` because execution does not support it yet). **SOL-USDT position custody:** new buys keep WSOL in the SPL ATA (`wrapAndUnwrapSol=false`), so reconciliation reads WSOL ATA only and never counts native SOL gas as a position; only when DB records an open legacy position while WSOL ATA = 0 does the reader fall back to native SOL minus the rent/fee reserve, and legacy exits wrap native SOL only for the amount being sold.
- **SQLite durability:** `PRAGMA journal_mode=WAL; synchronous=NORMAL; busy_timeout=5000; foreign_keys=ON`; automatic DB backup before each rebalance to `<DATA_DIR>/backups/argx-YYYYMMDD.db` retaining newest **7** backups; `VACUUM INTO` primary path, fallback to `PRAGMA wal_checkpoint(TRUNCATE)` + copy only if the checkpoint reports no error and `busy == 0` (otherwise backup fails without copying an un-checkpointed DB); `candles_cache` (20k candles/pair/tf, WITHOUT ROWID) + `daily_candles_cache`.
- **Single-instance launcher:** Win32 named mutex (`Local\ATH_BOT_DESKTOP_SINGLE_INSTANCE`), Job Object `KILL_ON_JOB_CLOSE`, port-collision check, 400-line log ring.
- **Footprint:** release backend measured **~23 MB RSS** during dashboard/backtest smoke on test machine (target `<150 MB`); local lightweight-charts vendor, no external CDN.

---

## Architecture

```text
ATH-Bot.exe (launcher: Rust tao+wry/WebView2, settings, DPAPI, Job Object, named mutex)
   └─ spawns ath_bot.exe (Axum loopback API :8787 + dashboard/dist + workers)
        ├─ V4.2 rotation worker + v4_symbol_map + reconciliation + recovery
        ├─ execution: PAPER / DRY_RUN / LIVE (Arbitrum Uniswap v3 · Solana Jupiter v6/Jito)
        ├─ feeds: OKX / Kraken / Yahoo Finance / DEX liquidity (read-only)
        ├─ engine: v4_rotation, v4_portfolio, v4_basket, v4_donchian, secret_store, db
        └─ SQLite DATA_DIR/argx.db (WAL, backups/) + optional Telegram/Supabase/license
```

### Repository layout

```text
Cargo.toml                  Rust workspace: engine, api, launcher, xtask
crates/engine/              V4.2 rotation/portfolio/basket/donchian, DB, secret_store, v4_symbol_map, chain/gates
crates/api/                 Axum API, feeds, execution, v4_worker, auth.rs, security.rs, launcher-facing handlers
crates/launcher/            Windows WebView2 launcher (ui.html, settings, DPAPI, mutex, process supervision)
crates/engine/examples/     repro_rotation_5y.rs (offline Golden Benchmark)
web/                        React 19 + Vite 7 + TypeScript + Tailwind dashboard
xtask/                      `cargo run -p xtask -- package` / `sync-dist`
config/                     allowlist.solana.json, allowlist.arbitrum.json
trade_logic/rotation-review/ Golden data, source snapshot, V4.2 patch, reproducer, result JSON
.env.example                Clean config template (no real secrets)
```

---

## Build, Test & Package

Prerequisites: Rust stable (Windows MSVC toolchain), Node.js 20+, npm.

```bash
# Typecheck all crates
cargo check --workspace

# Full test suite
cargo test --workspace

# Dashboard production build
npm --prefix web run build

# One-command release packaging (no manual copies, no .bat/.cmd)
cargo run -p xtask -- package
```

`xtask package` performs:
0. refuses to run when the git working tree is dirty (override explicitly with `ATH_ALLOW_DIRTY=1`, not recommended)
1. `npm --prefix web run build`
2. sync `web/dist` → `dashboard/dist`, `crates/api/dashboard/dist` (hash verified)
3. `cargo build --release -p api -p launcher`
4. clean staging `release/ATH-Bot/`: `ath_bot.exe`, `ATH-Bot.exe`, `dashboard/dist/`, `config/`, `.env.example`, `LICENSE` (never `.env`)
5. sync binary root copies `ATH-Bot.exe` / `ath_bot.exe` and verify their SHA-256 matches the staged binaries
6. create `release/ATH-Bot-v5.3.0-windows-x64.zip` with every entry compressed using ZIP **Deflated** (method 8, not STORE)
7. write `release/SHA256SUMS.txt` and `release/BUILD_INFO.txt` (version, `git rev-parse --short HEAD`, UTC build time, target, zip name)

CI: `.github/workflows/ci.yml` (windows-latest, Node 22, Rust stable) runs `npm ci --prefix web`, `npm --prefix web run typecheck` (`tsc --noEmit`), `cargo check --workspace`, `cargo test --workspace`, the offline Golden V4.2 reproducer with metric assertions (`finalUsd`, `maxDdPct`, `tradesCount`, `rebalanceCount`), `npm --prefix web run build`, and a `cargo run -p xtask -- package` smoke that extracts the zip and checks binaries/absence of `.env`.

---

## Quick Start (release build)

### Trải nghiệm launcher — 3 bước

1. Chạy `ATH-Bot.exe` (trong `release/ATH-Bot/` hoặc workspace root). Lần đầu launcher tự tạo `.env` (mặc định `PAPER`) và sinh **mã kết nối** Dashboard (32-hex, lưu dạng DPAPI).
2. Trong tab **Cài đặt** của launcher:
   - **Bước 1 — Mạng & cặp:** chọn mạng, bấm thẻ để chọn **cặp chính** (cặp hiển thị trên biểu đồ), tick **Theo dõi/đối soát** cho các cặp muốn lưu vào `ENABLED_PAIRS` (hiển thị/quét/đối soát — rổ tín hiệu xoay vòng do chiến lược quyết định), rồi bấm **Lưu thay đổi**.
   - **Bước 2 — Chế độ chạy:** chọn **Mô phỏng (PAPER)** (mặc định — ví ảo, không dùng tiền thật), **Chạy thử (DRY_RUN)** (tính toán/không gửi lệnh thật) hoặc **Tiền thật (LIVE)** (cần khoá riêng + gõ `CONFIRM_LIVE`).
3. Về tab **Tổng quan**, bấm **Bắt đầu bot** rồi **Mở Dashboard**. Launcher mở trình duyệt mặc định tại loopback và tự đăng nhập bằng mã kết nối một lần (30 giây, dùng một lần; không đưa Bearer token vào URL). Nếu mở Dashboard thủ công bằng trình duyệt, bấm **Chép mã kết nối** trong launcher rồi dán vào ô kết nối của Dashboard.

Ghi chú vận hành:
- **Chế độ:** `PAPER` là ví ảo (không dùng tiền thật); `DRY_RUN` tính toán nhưng không gửi lệnh thật; `LIVE` là tiền thật, bắt buộc `LIVE_CONFIRM=CONFIRM_LIVE`, ví hợp lệ và khoá riêng. Mặc định luôn là `PAPER`.
- **Mã kết nối:** `DASHBOARD_AUTH_TOKEN` được gọi là **mã kết nối** trong launcher/Dashboard; không commit, không đưa lên URL/history.
- Tab **Cài đặt & An toàn** trên Dashboard: nếu có cảnh báo plaintext secret, bấm **Khoá bảo vệ ngay** (DPAPI).
- Tab **Kiểm thử lịch sử** trên Dashboard: chọn rổ `Khuyến nghị: 3 Crypto + 8 Tech`, tối đa 1825 nến 1D (5 năm, warm-up 55 ngày) — đây là mô phỏng nghiên cứu, không phải kết quả giao dịch thật.
- Muốn bật LIVE: chọn **Tiền thật (LIVE)** trong launcher, nhập ví + khoá riêng và gõ `CONFIRM_LIVE` (hoặc chỉnh `MODE=LIVE` + `LIVE_CONFIRM=CONFIRM_LIVE` trong `.env`); hiểu rõ rủi ro, mặc định luôn PAPER.

### Mô hình xoay vòng đa mã: bot thực tế vs backtest

- **Bot đang chạy (live/paper worker):** worker V4.2 dùng cùng lõi engine với backtest để xoay vòng **rổ mặc định 3 Crypto + 8 Tech** (`CRYPTO_TECH_CORE`: BTC/ETH/SOL + NVDA/GOOGL/AAPL/MSFT/META/AMZN/AMD/TSLA), rebalance 14 ngày, phí giả định 10 bps/side. **Cặp chính** (`V3_TRADING_PAIR`) chỉ là cặp hiển thị/chính và là cổng allowlist — không phải cặp duy nhất bot theo dõi. Các cặp tick **Theo dõi/đối soát** lưu vào `ENABLED_PAIRS` cho mạng hiện tại (hiển thị trong tổng quan/danh mục và dùng cho các luồng quét/đối soát tương thích — không đổi rổ tín hiệu xoay vòng của chiến lược).
- **Theo mạng:** trên **Arbitrum One** chỉ thực thi `ETH-USDT` và `BTC-USDT`; tín hiệu `SOL-USDT`/Tech trên Arbitrum bị bỏ qua an toàn với `EXEC_PAIR_UNAVAILABLE_ON_NETWORK`. Trên **Solana**, các cặp thực thi là cặp **USDT** trong `config/allowlist.solana.json` (17 cặp; `USDC` để `tradable:false`).
- **Backtest (Kiểm thử lịch sử):** mô phỏng rổ đa mã (mặc định 11 mã, hoặc rổ tùy chọn) trên nến 1D đã đóng, tối đa 5 năm. Đây là nghiên cứu chiến lược: backtest có thể hiện lợi nhuận của cả rổ 11 mã trong khi bot live trên Arbitrum chỉ vào lệnh được ETH/BTC và bỏ qua các tín hiệu không có cặp thực thi; kết quả cũng phụ thuộc khoảng ngày, dữ liệu cache/feed, phí, trượt giá và thanh khoản. Không có gì đảm bảo backtest lặp lại trong live.

### Golden snapshot offline vs dữ liệu cache live

- **Golden Benchmark V4.2** ở trên là **snapshot offline cố định** (`trade_logic/rotation-review/data/rotation_5y_daily_candles.json`: 11 mã, 1.825 ngày UTC, 2021-12-20 → 2026-12-18), chạy lại bằng lệnh reproducer và được CI kiểm tra hồi quy (`finalUsd`, `maxDdPct`, `tradesCount`, `rebalanceCount`). Đây là mốc đối chiếu kỹ thuật, không phải lời hứa hiệu suất.
- **Dữ liệu live/backtest trên Dashboard** lấy nến 1D đã đóng từ feed OKX/Kraken/Yahoo hoặc cache SQLite (`candles_cache`/`daily_candles_cache`; response có trường `sources`/`candlesLoaded`). Khoảng ngày, nến mới nhất và số điểm dữ liệu có thể khác snapshot Golden, nên con số hiển thị trên Dashboard có thể lệch so với bảng Golden; hãy đọc kèm khoảng ngày, nguồn dữ liệu và ghi chú từ API.
- **Cảnh báo rủi ro:** Hiệu suất quá khứ và kết quả mô phỏng (kể cả Golden benchmark) **không đảm bảo** lợi nhuận tương lai. Crypto và chứng khoán token hóa biến động mạnh; chế độ LIVE có thể thua lỗ đáng kể hoặc mất vốn. Luôn thử bằng Mô phỏng (PAPER)/Chạy thử (DRY_RUN) trước, hiểu rõ phí/slippage/rủi ro thanh khoản và chỉ dùng số tiền chấp nhận mất.

API health: `GET http://127.0.0.1:8787/health` (public). All `/api/*` require Bearer token or HttpOnly session cookie.

---

## Configuration Notes

- `.env` is local-only and gitignored; never commit it. Secrets should be stored as `dpapi:...`; plaintext legacy values still load but show warnings.
- Key env groups: `NETWORK`, `CHAIN_ID`, `MODE` (`PAPER|DRY_RUN|LIVE`), `LIVE_CONFIRM`, `ENABLED_PAIRS`, `V3_TRADING_PAIR`, RPC endpoints (Arbitrum: `ARB_RPC_PRIMARY`/`ARB_RPC_FALLBACK_1`/`ARB_RPC_FALLBACK_2` + legacy `RPC_URL_*`; Solana: `SOLANA_RPC_PRIMARY`/`SOLANA_RPC_FALLBACK_1`/`SOLANA_RPC_FALLBACK_2`), `DASHBOARD_HOST=127.0.0.1`, `DASHBOARD_PORT=8787`, `DASHBOARD_AUTH_TOKEN` (gọi là **mã kết nối** trong launcher/Dashboard, nút **Chép mã kết nối**), `SUPABASE_URL`/`SUPABASE_ANON_KEY`, `TELEGRAM_BOT_TOKEN`/`TELEGRAM_CHAT_ID`, `MAX_SLIPPAGE_BPS`, `MAX_FEED_QUOTE_DEVIATION_BPS`, `MAX_DEX_REF_DEVIATION_BPS=300`, `V4_TARGET_VOL_PCT=28`, `V4_KELLY_FRACTION=0.35`, `V4_MAX_CONCURRENT_PAIRS=3`. `V3_TRADING_PAIR` là cặp chính (hiển thị/chính), `ENABLED_PAIRS` là danh sách cặp theo dõi/đối soát của mạng; worker xoay vòng V4.2 mặc định dùng preset `CRYPTO_TECH_CORE` (3 Crypto + 8 Tech; có thể ghi đè danh sách tín hiệu bằng `V4_ROTATION_SYMBOLS`) trên các cặp thực thi được của mạng. `.env.example` ships `V4_TARGET_VOL_PCT=28`, `ENABLED_PAIRS=ETH-USDT,BTC-USDT` (Arbitrum), and the unified Solana RPC keys; the Settings form also defaults to 28 (if `V4_TARGET_VOL_PCT` is absent from `.env`, the API/launcher fallback uses 28.0; an explicit `V4_TARGET_VOL_PCT` — including hot runtime updates — overrides it).
- Allowlists: `config/allowlist.solana.json` (17 USDT-quoted Solana pairs; WSOL/USDT + 16 base tokens tradable, **USDC `tradable:false`**) and `config/allowlist.arbitrum.json` (WETH, WBTC, USDT0 tradable; USDC `tradable:false`), with `v4_symbol_map` executing only `ETH-USDT`/`BTC-USDT` on Arbitrum. Solana execution cross-checks canonical hardcoded mint vs allowlist fail-closed.
- `STRATEGY_VERSION` is normalized to `V4`; V3/V2 engine code removed from active build (legacy routes return 410 `strategy_retired`).
- Backtest-only fields (camelCase or snake_case accepted): `preset`, `pairs`, `allocation_mode`, `strategy_preset` (`ROTATION_1D`/`DONCHIAN_4H` only), `rebalance_days` (default 14), `top_k` (3), `buffer_k` (2), `crypto_max_slots` (1), `tech_max_slots` (3), `portfolio_target_vol` (0.28), `min_weight_delta` (0.05), `max_portfolio_dd` (0.25 alert only).

---

## License

MIT — see [LICENSE](LICENSE).
