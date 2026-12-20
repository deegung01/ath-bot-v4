# ATH Bot — Trading logic bundle (for external review)

This folder packages the strategy logic used by ATH Bot so another AI / engineer can review and test it independently.

## Files in this bundle

| File | Role |
|---|---|
| `crates/engine/src/v4_strategy.rs` | V4 state machine: entry/exit decisions, adaptive hard SL, Chandelier trailing stop, Cash Shield, TP/SL cooldowns |
| `crates/engine/src/v4_features.rs` | Causal indicator/feature tracker (EMA168/480, ADX, ER, chop, vol, P_vol, regression slope, R² etc.) |
| `crates/engine/src/v4_regime.rs` | 4-state regime filter (`TREND_UP`, `RANGE_MR`, `VOL_EXPANSION`, `BEAR_SHIELD`) |
| `crates/engine/src/v4_vol.rs` | Volatility estimators (Yang-Zhang / EWMA) |
| `crates/engine/src/v4_sizing.rs` | Position sizing (vol-target × Kelly × drawdown decay) |
| `crates/engine/src/v4_portfolio.rs` | Multi-pair rotation / sector caps / cash shield / volatility-parity allocation / DD brake & re-arm |
| `crates/engine/src/v4_basket.rs` | AssetSector classification, basket presets (CRYPTO_TECH_CORE/EXPANDED/CRYPTO_4H_TREND_ONLY), Pair Selection Advisor rules |
| `crates/engine/src/v4_rotation.rs` | Daily UTC multi-asset rotation backtest (Crypto+Tech), forward-fill weekends, 55d warmup, sector caps, yearly returns |
| `crates/engine/src/v4_donchian.rs` | Donchian(30/15) 4H + EMA(24/72) + ATR 3.5 Crypto backtest preset DONCHIAN_4H |
| `crates/engine/src/v4_backtest.rs` | Backtest driver + realistic fill model (fees, dynamic slippage, stop penetration, gap-down) |
| `crates/engine/src/v4_wfo.rs` | Rolling Purged Walk-Forward + DSR scorecard |
| `crates/engine/src/economics.rs` | Cost / edge / profitability model |
| `crates/engine/src/v3_engine.rs` | Legacy V3 strategy engine (current local `.env` runs `STRATEGY_VERSION=V3`) |
| `crates/api/src/v4_live.rs` | `/api/v4/backtest` handler: single & multi-pair (`pairs[]`, equal-weight portfolio aggregation, `pairResults`), defaults, profile/preset wiring |

`ATH-Bot-trading-logic.md` concatenates the same files with headings (single file to hand to another AI). `ATH-Bot-trading-logic.zip` contains the files + this README.

## Current backtest result (V4_AUTO, $1,000, σ*=18%, Kelly=0.35, 1H)

Latest verified via `POST /api/v4/backtest` (OKX + Kraken 1H data ending 2026-12-18):

| Window / pair(s) | Total return | Max DD | Sharpe | Trades |
|---|---:|---:|---:|---:|
| ETH-USDT, 17,520 bars (2 years) | **+113.61%** ($2,136.07) | 8.89% | 2.20 | 50 |
| ETH-USDT, 1,500 bars (latest) | **0.00%** ($1,000) | 0.00% | 0.00 | 0 (the 2 old RangeMr knife losses are gone) |
| SOL-USDT, 17,520 bars | -9.87% | 13.50% | -0.58 | 51 (5 RangeMr) |
| BTC-USDT, 17,520 bars | -4.93% | 10.67% | -0.54 | 41 (18 RangeMr) |
| ETH + SOL + BTC, 17,520 bars (`pairs[]`, equal-weight) | **+31.85%** ($1,318.50) | 4.75% | 1.58 | 142 |

Notes:
- Portfolio per-pair returns differ slightly from single-pair runs because capital is split ($333.33/pair) and the fixed per-leg gas / economic gate is applied on that smaller notional.
- WFO `POST /api/v4/wfo {"pair":"ETH-USDT","bars":4380}` completes with `totalFolds: 2` and a 1,440-point `oosEquityCurve`; both recent OOS folds had 0 trades under the stricter filters, so `dsr` is 0.0.

Recent strategy fixes (see `v4_regime.rs`, `v4_strategy.rs`, `v4_sizing.rs`, `v4_wfo.rs`, `v4_live.rs`):
- Regime filter: 2-bar offensive dwell; `VolExpansion` only on bearish context (`close < open || close < EMA168`); RangeMr floor requires `close >= 0.97 * EMA480`.
- Strategy: RangeMr entry floor 0.97, shield mult 0.95, and Regime Shield exit only in `BearShield` (not `VolExpansion`).
- Sizing: drawdown heat decay `exp(-8 * DD)`.
- WFO: 4D Sobol now tunes `targetVolPct`, `trailActivateBps`, `slAtrMult`, `chandelierAtrMult`; default `bars` 4380, minimum 3500; `V4_TREND_RIDER` profile wired to `v4_2_trend_rider()`.
- Multi-pair APR/Sharpe now computed from the post-warmup equity curve with daily (24-bar) Sharpe.

## Multi-Asset Rotation (Crypto + Tech) — spec rotation-spec.md

- Presets: CRYPTO_TECH_CORE (3 Crypto + 8 Tech), CRYPTO_TECH_EXPANDED (3 + 12), CRYPTO_4H_TREND_ONLY (3 Crypto, DONCHIAN_4H).
- API: GET /api/v4/portfolio/presets, POST /api/v4/portfolio/evaluate-basket, POST /api/v4/backtest (camelCase + snake_case aliases; allocationMode=rotation, preset=CRYPTO_TECH_CORE, strategyPreset=ROTATION_1D, rebalanceDays=7, topK=3, bufferK=2, cryptoMaxSlots=1, techMaxSlots=3, portfolioTargetVol=0.22).
- Verified V4.2 Adaptive Rotation 5-year (2021-12-20 -> 2026-12-18, OKX + Yahoo daily, 10 bps/side): **+331.63%** ($4,316.33), APR 35.22%, MaxDD **15.66%**, Sharpe **1.527**, 335 legs / 126 rebalances, yearly 2022 -7.08% / 2023 +129.00% / 2024 +69.16% / 2025 +18.48% / 2026 +1.21%. RS 4 khung, breadth_scale, min_weight_delta 5%, drift thật; đã xóa dd_budget_scale/halt 23%.
- DD brake: dd_scale (start 15%, k=4, floor 0.35) x dd_budget_scale (ramp to 0 at effective halt 23% = buffer under hard cap 25%) => halt to 100% cash with 7-day trend-recovery re-arm (max 365d).
- Dashboard: Pair Selection Advisor banner + 3 preset chips + sector badges/counts, debounce 300ms evaluate-basket; Playwright real-browser verified 0 console errors / 0 bad responses / RSS 54.7MB; screenshot screenshots/web-11-advisor.png.
- Live safety: min pool liquidity $250k + max impact 50 bps (fail-closed Solana buy), protective exit slippage escalation 50->100->200 bps, LOW_GAS_BALANCE <0.02 SOL, stale feed (crypto >36h, tech >5d), default MODE=PAPER when unset.

## Retired legacy strategies (removed from user-facing UI/API)

- Only ROTATION_1D and DONCHIAN_4H remain selectable/valid. Old strategies V2/V3/V4_AUTO/V4_TREND_RIDER/TREND_UP/RANGE_MR/TREND_ONLY/HYBRID/GRID are removed from Dashboard (Backtest + Live Config), Launcher, and rejected by public API with HTTP 400/410 `strategy_retired`.
- Runtime always normalizes STRATEGY_VERSION to V4; old .env/SQLite values are migrated on load.

Default backtest fill model: pool fee 5 bps, base slippage 2 bps, vol slip 0.03, impact k 15 bps, stop penetration ×0.10, max slippage 50 bps, gas per leg $0.05 (Arbitrum) / $0.01 (Solana).

## How to run / test

```bash
# Workspace root
cargo test -p engine            # unit tests for strategy/backtest/indicators
cargo test -p api               # API + handler tests
cargo test -p api backtest -- --nocapture
```

API (local dashboard token from `.env`):
```bash
POST http://127.0.0.1:8787/api/v4/backtest
Authorization: Bearer <DASHBOARD_AUTH_TOKEN>
Content-Type: application/json
{"pair":"ETH-USDT","bars":1500,"initialCapitalUsd":1000,"targetVolPct":18,"kellyFraction":0.35}
```
Multi-pair: send `"pairs":["ETH-USDT","SOL-USDT"]` (or more pairs). Response:
- top-level `metrics/equityCurve/regimeAttribution/trades` = equal-weight combined portfolio (capital split evenly; trades carry `"pair"`)
- `pairResults[]` = per-pair metrics breakdown
- `mode`: `"single"` | `"portfolio"`.

## Notes for the reviewer

- V4 entry/exit is long-only spot; `BEAR_SHIELD` / Cash Shield holds USDT instead of shorting.
- `V4_AUTO` uses `V4StrategyConfig::default()`; the `V4_TREND_RIDER` profile selects `V4StrategyConfig::v4_2_trend_rider()` in `v4_live.rs::configure_strategy_for_profile`.
- Multi-pair backtest in `v4_live.rs` currently runs each pair with the same strategy engine on its own candles and aggregates equity equal-weight into a portfolio curve; it does not yet run the cross-sectional `v4_portfolio::compute_rotation_plan` allocation loop. Worth deciding whether live rotation should be simulated too.
- Check for: lookahead bias (features on closed bars), fee/slippage model realism, stop logic/penetration, sizing math, threshold fit on 2024-2026 data.
- The current local `.env` still runs `STRATEGY_VERSION=V3`; the web backtest screen always calls the V4 backtest engine.
