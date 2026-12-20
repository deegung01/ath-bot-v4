# ATH Bot v5.0.0

Local-first quantitative trading desktop app for Windows — **V4.2 Adaptive Multi-Regime Rotation (Crypto + Tech)**, Pair Selection Advisor, hardened Windows security, and one-command reproducible release packaging. Engineered for low-power hardware (**Intel N6000 / 4GB RAM / 120GB SSD**).

> **Safety default:** `MODE=PAPER` when unset; `MODE=LIVE` requires explicit `LIVE_CONFIRM=CONFIRM_LIVE` (fail-closed). Secrets are never logged or exposed in UI/API responses. No `.bat`/`.cmd` files are used anywhere in the build or runtime.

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
- **Windows DPAPI secret store:** `PRIVATE_KEY`, `SOLANA_PRIVATE_KEY`, `TELEGRAM_BOT_TOKEN`, `SUPABASE_SERVICE_ROLE_KEY` stored in `.env` as `dpapi:<base64>` (CurrentUser, `CRYPTPROTECT_UI_FORBIDDEN`). Launcher encrypts on save; API decrypts in RAM only. Plaintext secrets in legacy `.env` trigger `PLAINTEXT_SECRET_DETECTED` + dashboard **“Mã hóa secret ngay”** one-click migration. Launcher/API backups never contain plaintext secrets.
- **Desktop Supabase:** `SUPABASE_ANON_KEY` + Row Level Security; `SUPABASE_SERVICE_ROLE_KEY` in desktop triggers a high-risk warning.
- **Auth without token in URL:** launcher WebView2 injects `window.__ATH_AUTH_TOKEN__` in RAM only (no URL/hash/localStorage). External browsers use one-time code: launcher calls `POST /api/auth/issue-code` (Bearer, 30s TTL, single-use) and opens `/?auth_code=...`; dashboard exchanges via `POST /api/auth/exchange` for `HttpOnly; SameSite=Strict` session cookie. `Authorization: Bearer` is still supported for API/automation.
- **Loopback hardening:** when `CLOUD_MODE=false`, `Origin`/`Host` must be loopback (`127.0.0.1`/`localhost`/`::1`) else HTTP 403; mutation routes (`/api/config/runtime`, `/api/halt`, `/api/security/encrypt-secrets`, etc.) are rate-limited (HTTP 429).
- **Data feeds:** OKX/Kraken for Crypto 1H/4H/1D UTC; Yahoo Finance 1D prefers `indicators.adjclose` (fallback `quote.close`) to prevent stock-split false crashes; Tech weekend/stale data forward-filled with `is_market_open=false`; weekend Tech buy blocked when DEX quote deviates >`MAX_DEX_REF_DEVIATION_BPS` (default 300 bps) with `WEEKEND_PRICE_DEVIATION`.
- **Execution safety:** per-network pair allowlist + canonical Solana mint cross-check (`TOKEN_NOT_ALLOWED` fail-closed), Jupiter v6 program verification before signing, min pool liquidity `$250,000` / max price impact `50 bps` for Solana buys, `LOW_GAS_BALANCE` guard (<0.02 SOL), stale-feed rejection, `HALT` kill-switch file/API, recovery gate before orders.
- **SQLite durability:** `PRAGMA journal_mode=WAL; synchronous=NORMAL; busy_timeout=5000; foreign_keys=ON`; automatic DB backup before each rebalance to `<DATA_DIR>/backups/argx-YYYYMMDD.db` retaining newest **7** backups; `candles_cache` (20k candles/pair/tf, WITHOUT ROWID) + `daily_candles_cache`.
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
1. `npm --prefix web run build`
2. sync `web/dist` → `dashboard/dist`, `crates/api/dashboard/dist` (hash verified)
3. `cargo build --release -p api -p launcher`
4. clean staging `release/ATH-Bot/`: `ath_bot.exe`, `ATH-Bot.exe`, `dashboard/dist/`, `config/`, `.env.example`, `LICENSE` (never `.env`)
5. sync binary root copies `ATH-Bot.exe` / `ath_bot.exe`
6. create `release/ATH-Bot-v5.0.0-windows-x64.zip`
7. write `release/SHA256SUMS.txt` and `release/BUILD_INFO.txt` (version, `git rev-parse --short HEAD`, UTC build time, target, zip name)

CI: `.github/workflows/ci.yml` runs `cargo check --workspace`, `cargo test --workspace`, and `npm --prefix web run build` on pushes/PRs to `main`.

---

## Quick Start (release build)

1. Chạy `ATH-Bot.exe` trong `release/ATH-Bot/` (hoặc workspace root).
2. Chọn mạng / chế độ / cặp trong tab Cài đặt → lưu; mặc định `PAPER`.
3. Bấm **Mở Dashboard** — WebView2 tự nhận token trong RAM (không hiện token trên URL).
4. Tab **Kiểm thử lịch sử**: chọn `Khuyến nghị: 3 Crypto + 8 Tech`, 1825 nến (5 năm), chạy kiểm thử.
5. Tab **Cài đặt & An toàn**: nếu có cảnh báo plaintext secret, bấm **Mã hóa secret ngay** (DPAPI).
6. Muốn bật LIVE: chỉnh `MODE=LIVE` + `LIVE_CONFIRM=CONFIRM_LIVE` trong `.env` (hiểu rõ rủi ro; mặc định luôn PAPER).

API health: `GET http://127.0.0.1:8787/health` (public). All `/api/*` require Bearer token or HttpOnly session cookie.

---

## Configuration Notes

- `.env` is local-only and gitignored; never commit it. Secrets should be stored as `dpapi:...`; plaintext legacy values still load but show warnings.
- Key env groups: `NETWORK`, `CHAIN_ID`, `MODE` (`PAPER|DRY_RUN|LIVE`), `LIVE_CONFIRM`, `ENABLED_PAIRS`, `V3_TRADING_PAIR`, RPC endpoints (Arbitrum/Solana), `DASHBOARD_HOST=127.0.0.1`, `DASHBOARD_PORT=8787`, `DASHBOARD_AUTH_TOKEN`, `SUPABASE_URL`/`SUPABASE_ANON_KEY`, `TELEGRAM_BOT_TOKEN`/`TELEGRAM_CHAT_ID`, `MAX_SLIPPAGE_BPS`, `MAX_FEED_QUOTE_DEVIATION_BPS`, `MAX_DEX_REF_DEVIATION_BPS=300`, `V4_TARGET_VOL_PCT=28`, `V4_KELLY_FRACTION=0.35`, `V4_MAX_CONCURRENT_PAIRS=3`.
- Allowlists: `config/allowlist.solana.json` (17 verified Solana pairs/tokens) and `config/allowlist.arbitrum.json` (5 pairs). Solana execution cross-checks canonical hardcoded mint vs allowlist fail-closed.
- `STRATEGY_VERSION` is normalized to `V4`; V3/V2 engine code removed from active build (legacy routes return 410 `strategy_retired`).
- Backtest-only fields (camelCase or snake_case accepted): `preset`, `pairs`, `allocation_mode`, `strategy_preset` (`ROTATION_1D`/`DONCHIAN_4H` only), `rebalance_days` (default 14), `top_k` (3), `buffer_k` (2), `crypto_max_slots` (1), `tech_max_slots` (3), `portfolio_target_vol` (0.28), `min_weight_delta` (0.05), `max_portfolio_dd` (0.25 alert only).

---

## License

MIT — see [LICENSE](LICENSE).
