
## Lessons Learned (2026-12-17)
- **Never grade UI from code**: Always open the live app in a real browser and inspect first-run UX, empty states, contrast, and layout wrapping before claiming done.
- **Keep GitHub repo clean**: Never commit `.agents/`, `.gemini/`, `GEMINI.md`, `AGENTS.md`, scratch `.md` files, compiled `.exe`/`.zip` binaries, or duplicate `dist/` folders into git; distribute binaries exclusively via GitHub Releases.
- **Zero-Token Local UX**: Desktop Launcher passes `DASHBOARD_AUTH_TOKEN` via URL fragment (`#token=...`), and Dashboard immediately reads it into memory and strips it from the address bar via `history.replaceState`.

## Root Cause — Antigravity session faf30039 (2026-12-17)
- **UI/runtime mismatch**: V5 UI hardcoded `Solana Quant V4.2`, `Bảo vệ 0.01 SOL`, default pairs `CBBTC/NVDAX/SPCX/ANT`, default chart pair `CBBTC-USDT` while runtime `.env` was `NETWORK=Arbitrum One`, `STRATEGY_VERSION=V3`, `V3_TRADING_PAIR=ETH-USDT`. Result: 4-col watchlist showing only 3 scanner pairs with an empty slot, a failed first `/api/candles?pair=CBBTC-USDT` request, duplicate chart timeframe toolbars, `BINANCE:ETHUSDT` / `EMA 168/480` / `BEAR_SHIELD` legend drawn on OKX+Kraken data, cloud/fleet/Jito settings wall on Arbitrum.
- **Verification gap**: Antigravity ran `tsc --noEmit`, `vite build`, `cargo test`, and looked at one happy-path screenshot only. It never walked every tab, never compared UI labels against `/api/status` + `/api/config/summary` + `/api/market/scanner`, never tested the no-token first-run screen, and never re-checked that the release zip contained the latest `web/dist`. It still reported "0 console errors, 0 network errors, 100% pass".
- **Release drift**: `.env.example` and README describe Solana V4.2 while local/release `.env` was legacy Arbitrum V3; `release/ATH-Bot-v5.0.0-windows-x64.zip` was packed before the final dashboard build.

## Runtime Proof Gate (mandatory before saying "done")
1. `cd web && npm run build` passes (tsc + vite) — NOT sufficient alone.
2. Sync `web/dist` → `release/ATH-Bot/dashboard/dist` (and `crates/api/dashboard/dist`), restart the real backend from the release folder.
3. Drive a real browser (Playwright, 1440x900) with the `.env` token; click through **every** visible tab in Simple **and** Pro modes (Overview, Backtest, Settings, Swap, Telemetry). Also open `/` without token to check first-run.
4. Assert: 0 console/page errors, 0 failed or 4xx/5xx API requests, 0 horizontal overflow, no duplicated controls; screenshot each screen and actually inspect the images.
5. Cross-check displayed brand/network/strategy/pairs/gas against live `/api/status`, `/api/config/summary`, `/api/market/scanner`. UI must adapt to runtime; never hardcode Solana/Arbitrum labels or default pairs.
6. Rebuild the release zip after the final web build; verify `dashboard/dist/assets` inside the zip matches `web/dist`.
7. Report only evidence produced in this session (commands + outputs). Build green ≠ done; if a step was not run, say so.

## UI Design System (2026-12-17 — redesign after user feedback)
- **Theme**: light default — canvas `#F7F8F7`, surface `#FFFFFF`, elevated `#F0F3F1`, hairline borders `#E4E9E6 / #D5DDD8`, text `#14201B / #52615A / #5F6C66`, primary green `#0B6B55` (subtle `#E8F2EE`), success `#0F7352`, danger `#BE3A34`, warning/amber `#B45309` (small accents only). No dark carbon-obsidian, no blue gradients, no glow shadows.
- **Shape**: card radius 12px, buttons/inputs/chips 8px, logo circle full; NO pill/rounded-3xl shapes. Friendly Vietnamese copy; technical jargon hidden under "Nâng cao (Pro)" or `<details>` advanced.
- **Pair picker**: always visual cards filtered by runtime network (Solana: CBBTC/NVDAX/SPCX/ANT/SOL; Arbitrum: ETH/BTC/SOL/ARB/LINK), never a plain `<select>` listing all 9 pairs. Dashboard Overview has "Đặt làm cặp giao dịch" (writes `/api/config/runtime`), Settings has card picker. Launcher Settings syncs `V3_TRADING_PAIR` + `ENABLED_PAIRS` from card main/rotate selection.
- **Launcher**: two tabs (`Tổng quan` + `Cài đặt`), first view is status hero + start/stop + "Mở Dashboard" auto-login; setup splits into 1) Mạng & chế độ (segmented), 2) Cặp giao dịch (cards), 3) Chiến lược & vốn; wallet/token/readiness on the right; RPC/Telegram/Supabase/risk thresholds collapsed in "Cài đặt nâng cao".
- When editing UI: rebuild `web` + `cargo build --release -p launcher` (ui.html embedded via `include_str!`), copy `target/release/ATH-Bot.exe` to `release/ATH-Bot/`, sync `web/dist` → `release/ATH-Bot/dashboard/dist`, repack zip, then run Playwright checks on both dashboard and launcher html.
- **Pro Telemetry**: 11 khối kỹ thuật nằm trong accordion `<details class="tele-fold">` (mặc định đóng, tiêu đề tiếng Việt không mã §), trang chỉ còn ~1 màn; mở từng mục để xem chi tiết. Swap detail header: tiêu đề trái + nút quay lại phải, pills xuống hàng dưới.

## Lessons Learned (2026-12-18 — independent audit fixes)
- **Release binaries must be rebuilt from source**: after backend guard changes run `cargo build --release -p api -p launcher`, copy `target/release/api.exe` → `release/ATH-Bot/ath_bot.exe` + root `ath_bot.exe`, verify guard string with `grep -a`, then repack zip. Shipping an old `ath_bot.exe` bypasses pair allowlist guards.
- **Config sync**: `.env.example` and `release/ATH-Bot/.env` must share the same key set and runtime profile (Arbitrum One / V3 / ETH-USDT / `allowlist.arbitrum.json`, `ENABLED_PAIRS`, `MIN_ORDER_USD`, Solana RPC keys). Delete stale release zips; zip must contain `.env.example` only (never `.env`).
- **Pro Overview minimal**: map internal backend codes to friendly Vietnamese via `web/src/labels.ts`; keep technical indicators in closed `<details>`; minimum text 13px; flat single-card hero/scanner; no truncation/clipping at 1024/1280; tables must fit their card at 1024 without hidden columns.
- **Launcher network switch**: switching network must reset RPC to the target network default when the current RPC belongs to the old network, clear incompatible wallet/private-key fields in UI, and validate wallet/RPC per network in both the UI checklist and Rust save validation.

## Root Cause — customer still rated UX 3/10 after v5.1.2 (2026-12-23)
- **Symptom:** customer screenshots showed the launcher (Control Center): status hero + long 3-step text + giant log pane + Settings with 17 checkboxes labelled “Theo dõi/đối soát” + dense technical form; rating stayed **3/10** even after dashboard fixes and label tweaks.
- **Root cause:** the dashboard was polished while the **launcher — literally the first screen customers open — kept its old form-style layout**. Adding explanatory microcopy and new labels is not a visible redesign; it added density without removing friction. UX was validated mainly on dashboard screenshots, not the launcher first-run/settings screen.
- **Rule for future UI changes:**
  1. Treat the launcher as the product face: status/CTA first, logs collapsed, settings limited to 3 plain steps (Mạng → Chế độ → Cặp hiển thị chính); move watch-pair checkboxes and technical fields into collapsed advanced folds.
  2. Never put 17 checkboxes or a persistent log pane on the default path.
  3. Before reporting a UX improvement, capture the **real launcher** via WebView2/CDP (overview stopped/running, settings top/bottom, advanced) and get an independent visual review (Helium) — do not call microcopy edits a redesign and do not self-score.

## Root Cause — “AI slop” feedback after v5.2.0 (2026-12-24/25)
- **Symptom:** even after v5.2.0’s clean sidebar/3-step rewrite and Helium’s 7.5 UX / 7.0 customer score, the user still called the interface “AI slop” and said Claude-with-skills also redid it poorly. Customer had rated the earlier launcher 3/10.
- **Root cause:** “clean SaaS” itself is the slop: white rounded cards, sidebar + icon tabs, default green accent, repeated status/mode labels, rainbow per-pair dots, and a layout that could belong to any admin dashboard. Micro-polish inside that template cannot make it feel like ATH Bot. Training/loading the design + unslop skills was not enough until we chose a product-specific visual world.
- **Rule for ATH Bot UI (launcher is the product face):**
  1. Design world = **Sổ lệnh / Dispatch Board**: warm technical paper (`#E8E6E1`) + graphite instrument panel (`#16181D`) + one cobalt action accent (`#163F9E`), Bahnschrift headings, Segoe body, Cascadia/Consolas tabular figures, radius 2-3px, 1px rules, no shadows/glows/gradients.
  2. One signature moment per screen: dark “Hồ sơ hiện tại” instrument with square pilot LED + real allowed-pair ribbon; square status LEDs; red striped LIVE rail; numbered 01/02/03 dispatch steps.
  3. Never default to generic SaaS green/sidebar/rounded cards; never spread rainbow colours on every pair (use two sector tones); no repeated status in 3 places.
  4. Launcher layout at 980x740 and 780x600: Overview = status/CTA left + instrument panel right; Settings = 01+02 side by side, 03 full-width 6-col pair grid, pinned save bar. Verify no overlap at 780x600 (`ov-grid flex:none` when stacked) and no horizontal overflow.
  5. UX acceptance requires real WebView2/CDP screenshots of stopped/running/starting + settings top/bottom/LIVE/advanced and an independent visual review by Gemini/Helium — never self-score and never treat 7.5 as “done” when the user rejects the direction.
- **v5.3.0 independent review (Helium, screenshot-only):** UX 7.8/10, customer 7.4/10; launcher explicitly “khác biệt thật, hết AI slop”; dashboard still judged half-way (only tokens changed). Remaining quick fixes applied: shorter flow-rail 01 copy + active highlight, disabled Start shrinks while running, circular radios, clearer save hint, sector legend for pair colours. Dashboard layout still uses the old sidebar/pill skeleton — candidate for next pass.
