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


---

# crates/engine/src/v4_strategy.rs

```rust
//! V4 Quantitative Strategy State Machine.
//!
//! Combines `V4FeatureTracker`, `V4RegimeFilter`, `compute_v4_sizing`, and adaptive
//! Hard SL (`[220, 480]` bps) + Chandelier trailing stop + Cash Shield defense.
//! Both live `v4_worker` (`step_bar`) and batch `v4_backtest`/`v4_wfo` (`step_snapshot`)
//! execute the exact same `step_snapshot` decision core, guaranteeing 100% zero-lookahead parity.

use serde::{Deserialize, Serialize};

use crate::v4_features::{CandleBar, V4FeatureTracker, V4Features};
use crate::v4_regime::{V4Regime, V4RegimeFilter, V4RegimeOutput, V4RegimeProbs};
use crate::v4_sizing::{compute_v4_sizing, V4KellyStats, V4SizingConfig, V4SizingInput, V4SizingOutput};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4StrategyConfig {
    pub sl_atr_mult: f64,
    pub hard_sl_min_bps: f64,
    pub hard_sl_max_bps: f64,
    pub trail_activate_bps: f64,
    pub chandelier_atr_mult: f64,
    pub trail_max_dist_bps: f64,
    pub trend_z_trend_min: f64,
    pub trend_pb_min: f64,
    pub trend_pb_max: f64,
    pub trend_di_ratio: f64,
    pub trend_v_ratio_min: f64,
    pub breakout_z_trend_min: f64,
    pub breakout_pb_max: f64,
    pub breakout_er24_min: f64,
    pub mr_chop_min: f64,
    pub mr_p_vol_max: f64,
    pub mr_pb_max: f64,
    pub mr_adx_max: f64,
    pub mr_ema480_floor_mult: f64,
    pub mr_shield_ema480_mult: f64,
    pub mr_tp_bps: f64,
    pub mr_sl_cap_bps: f64,
    pub mr_max_hold_bars: u32,
    pub tp_penetration_bps: f64,
    pub tp_cooldown_bars: u32,
    pub sl_cooldown_bars: u32,
    pub max_slippage_bps: u32,
}

impl Default for V4StrategyConfig {
    fn default() -> Self {
        Self {
            sl_atr_mult: 2.45,
            hard_sl_min_bps: 255.0,
            hard_sl_max_bps: 480.0,
            trail_activate_bps: 270.0,
            chandelier_atr_mult: 2.25,
            trail_max_dist_bps: 250.0,
            trend_z_trend_min: 0.05,
            trend_pb_min: -1.50,
            trend_pb_max: 0.30,
            trend_di_ratio: 0.90,
            trend_v_ratio_min: 0.35,
            breakout_z_trend_min: 0.06,
            breakout_pb_max: 0.70,
            breakout_er24_min: 0.25,
            mr_chop_min: 52.0,
            mr_p_vol_max: 0.76,
            mr_pb_max: -0.80,
            mr_adx_max: 31.0,
            mr_ema480_floor_mult: 0.97,
            mr_shield_ema480_mult: 0.95,
            mr_tp_bps: 225.0,
            mr_sl_cap_bps: 175.0,
            mr_max_hold_bars: 48,
            tp_penetration_bps: 10.0,
            tp_cooldown_bars: 3,
            sl_cooldown_bars: 10,
            max_slippage_bps: 50,
        }
    }
}

impl V4StrategyConfig {
    /// V4.2 4H Trend-Rider preset (validated on 2020-2026 multi-pair rotation backtest):
    /// wide Chandelier trailing stop (4.5x ATR, 6-12% room) to ride multi-week trends,
    /// pure trend-following + Cash Shield (mean-reversion disabled), lower turnover.
    pub fn v4_2_trend_rider() -> Self {
        Self {
            sl_atr_mult: 3.5,
            hard_sl_min_bps: 500.0,
            hard_sl_max_bps: 900.0,
            trail_activate_bps: 800.0,
            chandelier_atr_mult: 4.5,
            trail_max_dist_bps: 1200.0,
            mr_chop_min: 999.0,
            tp_cooldown_bars: 6,
            sl_cooldown_bars: 12,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum V4ExitReason {
    HardStopLoss,
    ChandelierStop,
    TakeProfit,
    RegimeShield,
    TimeStop,
}

impl V4ExitReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::HardStopLoss => "HARD_STOP_LOSS",
            Self::ChandelierStop => "CHANDELIER_STOP",
            Self::TakeProfit => "TAKE_PROFIT",
            Self::RegimeShield => "REGIME_SHIELD",
            Self::TimeStop => "TIME_STOP",
        }
    }

    pub const fn intent_type(self) -> &'static str {
        match self {
            Self::TakeProfit => "TARGET_EXIT",
            Self::ChandelierStop => "TRAIL_EXIT",
            Self::HardStopLoss | Self::RegimeShield | Self::TimeStop => "PROTECTIVE_EXIT",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4PositionState {
    pub entry_price: f64,
    pub peak_price: f64,
    pub hard_sl_bps: f64,
    pub hard_sl_price: f64,
    pub chandelier_stop_price: Option<f64>,
    pub tp_price: Option<f64>,
    pub notional_usd: f64,
    pub is_range_mr: bool,
    pub entry_regime: V4Regime,
    pub hold_bars: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "SCREAMING_SNAKE_CASE")]
pub enum V4Action {
    Buy {
        regime: V4Regime,
        notional_usd: f64,
        size_pct: f64,
        hard_sl_bps: f64,
        hard_sl_price: f64,
        planned_tp_bps: Option<f64>,
        tp_price: Option<f64>,
        is_range_mr: bool,
        max_slippage_bps: u32,
        reason: &'static str,
    },
    Exit {
        reason: V4ExitReason,
        intent_type: &'static str,
        reason_code: &'static str,
        trigger_price: f64,
        max_slippage_bps: u32,
    },
    HoldPosition {
        reason: &'static str,
    },
    WaitCashShield {
        reason: &'static str,
    },
    NoTrade {
        reason: &'static str,
    },
}

impl V4Action {
    pub const fn action_label(&self) -> &'static str {
        match self {
            Self::Buy { .. } => "BUY",
            Self::Exit { .. } => "EXIT",
            Self::HoldPosition { .. } => "HOLD",
            Self::WaitCashShield { .. } | Self::NoTrade { .. } => "NO_TRADE",
        }
    }

    pub const fn reason_label(&self) -> &'static str {
        match self {
            Self::Buy { reason, .. } => reason,
            Self::Exit { reason_code, .. } => reason_code,
            Self::HoldPosition { reason } => reason,
            Self::WaitCashShield { reason } => reason,
            Self::NoTrade { reason } => reason,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct V4BarSnapshot {
    pub bar: CandleBar,
    pub features: V4Features,
    pub regime: V4RegimeOutput,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4SignalIndicators {
    pub close: f64,
    pub ema168: f64,
    pub ema480: f64,
    pub ema480_slope24h: f64,
    pub er24: f64,
    pub er168: f64,
    pub chop24: f64,
    pub adx14: f64,
    pub plus_di14: f64,
    pub minus_di14: f64,
    pub yz_vol: f64,
    pub ewma_vol: f64,
    pub p_vol505: f64,
    pub z_trend: f64,
    pub z_pullback: f64,
    pub v_ratio: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4SignalSizing {
    pub target_vol_pct: f64,
    pub kelly_fraction: f64,
    pub vol_target_mult: f64,
    pub kelly_mult: f64,
    pub dd_heat_mult: f64,
    pub peak_equity_usd: f64,
    pub drawdown_pct: f64,
    pub final_size_pct: f64,
    pub required_target_bps: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4SignalLevels {
    pub hard_sl_bps: Option<f64>,
    pub hard_sl_price: Option<f64>,
    pub chandelier_stop_price: Option<f64>,
    pub entry_price: Option<f64>,
    pub active: bool,
    pub pnl_pct: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4SignalSnapshot {
    pub pair: String,
    pub network: String,
    pub timestamp_ms: i64,
    pub strategy_version: String,
    pub regime: V4Regime,
    pub regime_probs: V4RegimeProbs,
    pub dwell_bars: u32,
    pub action: String,
    pub reason: String,
    pub indicators: V4SignalIndicators,
    pub sizing: V4SignalSizing,
    pub levels: V4SignalLevels,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct V4BarEvaluation {
    pub action: V4Action,
    pub snapshot: V4BarSnapshot,
    pub sizing: V4SizingOutput,
}

#[derive(Debug, Clone)]
pub struct V4Strategy {
    pub strat_cfg: V4StrategyConfig,
    pub sizing_cfg: V4SizingConfig,
    feature_tracker: V4FeatureTracker,
    regime_filter: V4RegimeFilter,
    position: Option<V4PositionState>,
    kelly_stats: V4KellyStats,
    peak_equity_usd: f64,
    cooldown_bars: u32,
}

impl Default for V4Strategy {
    fn default() -> Self {
        Self::new(V4StrategyConfig::default(), V4SizingConfig::default())
    }
}

impl V4Strategy {
    pub fn new(strat_cfg: V4StrategyConfig, sizing_cfg: V4SizingConfig) -> Self {
        Self {
            strat_cfg,
            sizing_cfg,
            feature_tracker: V4FeatureTracker::new(),
            regime_filter: V4RegimeFilter::new(),
            position: None,
            kelly_stats: V4KellyStats::default(),
            peak_equity_usd: 0.0,
            cooldown_bars: 0,
        }
    }

    pub fn position(&self) -> Option<&V4PositionState> {
        self.position.as_ref()
    }

    pub fn kelly_stats(&self) -> V4KellyStats {
        self.kelly_stats
    }

    pub fn peak_equity_usd(&self) -> f64 {
        self.peak_equity_usd
    }

    pub fn cooldown_bars(&self) -> u32 {
        self.cooldown_bars
    }

    pub fn restore_account_state(
        &mut self,
        position: Option<V4PositionState>,
        kelly_stats: V4KellyStats,
        peak_equity_usd: f64,
        cooldown_bars: u32,
    ) {
        self.position = position;
        self.kelly_stats = kelly_stats;
        self.peak_equity_usd = if peak_equity_usd.is_finite() {
            peak_equity_usd.max(0.0)
        } else {
            0.0
        };
        self.cooldown_bars = cooldown_bars;
    }

    /// Precompute strictly causal `(features, regime)` snapshots once in `O(N)`.
    /// Identical bar-for-bar to calling `step_bar` sequentially.
    pub fn precompute_snapshots(bars: &[CandleBar]) -> Vec<V4BarSnapshot> {
        let mut ft = V4FeatureTracker::new();
        let mut rf = V4RegimeFilter::new();
        let mut out = Vec::with_capacity(bars.len());
        for bar in bars {
            let features = ft.step(bar);
            let regime = rf.step(&features);
            out.push(V4BarSnapshot {
                bar: *bar,
                features,
                regime,
            });
        }
        out
    }

    /// Incremental live/online evaluation of a single closed 1H bar.
    pub fn step_bar(
        &mut self,
        bar: &CandleBar,
        equity_usd: f64,
        gas_usd_per_leg: f64,
    ) -> V4BarEvaluation {
        let features = self.feature_tracker.step(bar);
        let regime = self.regime_filter.step(&features);
        let snap = V4BarSnapshot {
            bar: *bar,
            features,
            regime,
        };
        self.step_snapshot(&snap, equity_usd, gas_usd_per_leg)
    }

    /// Shared decision core used by both `step_bar` and WFO/batch evaluation.
    pub fn step_snapshot(
        &mut self,
        snap: &V4BarSnapshot,
        equity_usd: f64,
        gas_usd_per_leg: f64,
    ) -> V4BarEvaluation {
        let bar = &snap.bar;
        let f = &snap.features;
        let reg = snap.regime.regime;

        if equity_usd.is_finite() && equity_usd > self.peak_equity_usd {
            self.peak_equity_usd = equity_usd;
        }

        // Open position exit evaluation (conservative order, BEFORE updating peak_price)
        if let Some(mut pos) = self.position {
            let atr_frac = (f.atr_14_pct / 100.0).max(0.0);
            let gain_bps = if pos.entry_price > 0.0 {
                (pos.peak_price / pos.entry_price - 1.0) * 10_000.0
            } else {
                0.0
            };

            let trail_stop = if !pos.is_range_mr && gain_bps >= self.strat_cfg.trail_activate_bps {
                let raw_chand = pos.peak_price - self.strat_cfg.chandelier_atr_mult * atr_frac * pos.peak_price;
                let floor_chand = pos.peak_price * (1.0 - self.strat_cfg.trail_max_dist_bps / 10_000.0);
                let c_px = raw_chand.max(floor_chand);
                Some(match pos.chandelier_stop_price {
                    Some(prev_c) => prev_c.max(c_px),
                    None => c_px,
                })
            } else {
                pos.chandelier_stop_price
            };

            let eff_stop = match trail_stop {
                Some(c) => pos.hard_sl_price.max(c),
                None => pos.hard_sl_price,
            };

            // 1. Stop check first (worst-case intra-bar precedence)
            if bar.low <= eff_stop {
                let reason = match trail_stop {
                    Some(c) if c > pos.hard_sl_price => V4ExitReason::ChandelierStop,
                    _ => V4ExitReason::HardStopLoss,
                };
                self.position = Some(pos);
                let sizing = self.preview_sizing(f, equity_usd, gas_usd_per_leg, false);
                return V4BarEvaluation {
                    action: V4Action::Exit {
                        reason,
                        intent_type: reason.intent_type(),
                        reason_code: reason.as_str(),
                        trigger_price: eff_stop,
                        max_slippage_bps: self.strat_cfg.max_slippage_bps,
                    },
                    snapshot: *snap,
                    sizing,
                };
            }

            // 2. TakeProfit (RANGE_MR) with conservative penetration requirement
            if pos.is_range_mr {
                if let Some(tp_px) = pos.tp_price {
                    let pen_req = tp_px * (1.0 + self.strat_cfg.tp_penetration_bps / 10_000.0);
                    if bar.open >= tp_px || bar.high >= pen_req {
                        self.position = Some(pos);
                        let sizing = self.preview_sizing(f, equity_usd, gas_usd_per_leg, true);
                        return V4BarEvaluation {
                            action: V4Action::Exit {
                                reason: V4ExitReason::TakeProfit,
                                intent_type: V4ExitReason::TakeProfit.intent_type(),
                                reason_code: V4ExitReason::TakeProfit.as_str(),
                                trigger_price: tp_px,
                                max_slippage_bps: self.strat_cfg.max_slippage_bps,
                            },
                            snapshot: *snap,
                            sizing,
                        };
                    }
                }
            }

            // 3. Regime Shield exit (chỉ cắt khi rơi vào BearShield, không cắt nhầm lúc VolExpansion)
            if reg == V4Regime::BearShield
                && (!pos.is_range_mr || bar.close < f.ema_480 * self.strat_cfg.mr_shield_ema480_mult)
            {
                self.position = Some(pos);
                let sizing = self.preview_sizing(f, equity_usd, gas_usd_per_leg, pos.is_range_mr);
                return V4BarEvaluation {
                    action: V4Action::Exit {
                        reason: V4ExitReason::RegimeShield,
                        intent_type: V4ExitReason::RegimeShield.intent_type(),
                        reason_code: V4ExitReason::RegimeShield.as_str(),
                        trigger_price: bar.close,
                        max_slippage_bps: self.strat_cfg.max_slippage_bps,
                    },
                    snapshot: *snap,
                    sizing,
                };
            }

            // 4. Time Stop (RANGE_MR)
            if pos.is_range_mr && pos.hold_bars >= self.strat_cfg.mr_max_hold_bars {
                self.position = Some(pos);
                let sizing = self.preview_sizing(f, equity_usd, gas_usd_per_leg, true);
                return V4BarEvaluation {
                    action: V4Action::Exit {
                        reason: V4ExitReason::TimeStop,
                        intent_type: V4ExitReason::TimeStop.intent_type(),
                        reason_code: V4ExitReason::TimeStop.as_str(),
                        trigger_price: bar.close,
                        max_slippage_bps: self.strat_cfg.max_slippage_bps,
                    },
                    snapshot: *snap,
                    sizing,
                };
            }

            // 5. Hold & advance peak_price / trailing stop
            if bar.high.is_finite() && bar.high > 0.0 {
                pos.peak_price = pos.peak_price.max(bar.high);
            }
            pos.hold_bars = pos.hold_bars.saturating_add(1);
            let new_gain_bps = if pos.entry_price > 0.0 {
                (pos.peak_price / pos.entry_price - 1.0) * 10_000.0
            } else {
                0.0
            };
            if !pos.is_range_mr && new_gain_bps >= self.strat_cfg.trail_activate_bps {
                let raw_c = pos.peak_price - self.strat_cfg.chandelier_atr_mult * atr_frac * pos.peak_price;
                let floor_c = pos.peak_price * (1.0 - self.strat_cfg.trail_max_dist_bps / 10_000.0);
                let next_c = raw_c.max(floor_c);
                pos.chandelier_stop_price = Some(match pos.chandelier_stop_price {
                    Some(prev) => prev.max(next_c),
                    None => next_c,
                });
            }
            self.position = Some(pos);
            let sizing = self.preview_sizing(f, equity_usd, gas_usd_per_leg, pos.is_range_mr);
            return V4BarEvaluation {
                action: V4Action::HoldPosition {
                    reason: if pos.chandelier_stop_price.is_some() {
                        "TRAIL_ARMED_HOLD"
                    } else {
                        "POSITION_HOLD"
                    },
                },
                snapshot: *snap,
                sizing,
            };
        }

        // Flat evaluation
        let sizing_preview = self.preview_sizing(f, equity_usd, gas_usd_per_leg, reg == V4Regime::RangeMr);

        if !f.warmup_ready {
            return V4BarEvaluation {
                action: V4Action::NoTrade {
                    reason: "WARMUP_INSUFFICIENT",
                },
                snapshot: *snap,
                sizing: sizing_preview,
            };
        }

        if self.cooldown_bars > 0 {
            self.cooldown_bars -= 1;
            return V4BarEvaluation {
                action: V4Action::NoTrade {
                    reason: "COOLDOWN_ACTIVE",
                },
                snapshot: *snap,
                sizing: sizing_preview,
            };
        }

        match reg {
            V4Regime::VolExpansion => V4BarEvaluation {
                action: V4Action::WaitCashShield {
                    reason: "VOL_EXPANSION_SHIELD",
                },
                snapshot: *snap,
                sizing: sizing_preview,
            },
            V4Regime::BearShield => V4BarEvaluation {
                action: V4Action::WaitCashShield {
                    reason: "BEAR_SHIELD_ACTIVE",
                },
                snapshot: *snap,
                sizing: sizing_preview,
            },
            V4Regime::TrendUp => {
                let pullback_ok = f.z_pullback >= self.strat_cfg.trend_pb_min
                    && f.z_pullback <= self.strat_cfg.trend_pb_max;
                let htf_4h_pullback_ok = self.strat_cfg.breakout_z_trend_min < 5.0
                    && f.z_trend >= self.strat_cfg.breakout_z_trend_min
                    && f.adx_14 >= 24.0
                    && f.chop_24 <= 46.0
                    && f.ema_4h_fast > f.ema_4h_slow
                    && bar.low <= f.ema_4h_fast * 1.003
                    && f.z_pullback > self.strat_cfg.trend_pb_max
                    && f.z_pullback <= self.strat_cfg.breakout_pb_max;
                let bar_valid = bar.open.is_finite()
                    && bar.open > 0.0
                    && bar.high.is_finite()
                    && bar.high > 0.0
                    && bar.low.is_finite()
                    && bar.low > 0.0
                    && bar.close.is_finite()
                    && bar.close > 0.0;
                let cond = bar_valid
                    && f.z_trend >= self.strat_cfg.trend_z_trend_min
                    && (pullback_ok || htf_4h_pullback_ok)
                    && bar.close > bar.open
                    && f.plus_di_14 >= self.strat_cfg.trend_di_ratio * f.minus_di_14
                    && f.v_ratio >= self.strat_cfg.trend_v_ratio_min;

                if !cond {
                    return V4BarEvaluation {
                        action: V4Action::NoTrade {
                            reason: "WAIT_PULLBACK",
                        },
                        snapshot: *snap,
                        sizing: sizing_preview,
                    };
                }

                let sizing = compute_v4_sizing(
                    &self.sizing_cfg,
                    &V4SizingInput {
                        equity_usd,
                        peak_equity_usd: self.peak_equity_usd,
                        blended_vol: f.blended_vol,
                        gas_usd_per_leg,
                        planned_target_bps: self.strat_cfg.trail_activate_bps,
                        is_range_mr: false,
                        kelly: self.kelly_stats,
                    },
                );

                if !sizing.economically_valid {
                    return V4BarEvaluation {
                        action: V4Action::NoTrade {
                            reason: "INSUFFICIENT_ECONOMIC_EDGE",
                        },
                        snapshot: *snap,
                        sizing,
                    };
                }

                let hard_sl_bps = (self.strat_cfg.sl_atr_mult * f.atr_14_pct * 100.0)
                    .clamp(self.strat_cfg.hard_sl_min_bps, self.strat_cfg.hard_sl_max_bps);
                let hard_sl_price = bar.close * (1.0 - hard_sl_bps / 10_000.0);

                V4BarEvaluation {
                    action: V4Action::Buy {
                        regime: V4Regime::TrendUp,
                        notional_usd: sizing.notional_usd,
                        size_pct: sizing.final_size_pct,
                        hard_sl_bps,
                        hard_sl_price,
                        planned_tp_bps: None,
                        tp_price: None,
                        is_range_mr: false,
                        max_slippage_bps: self.strat_cfg.max_slippage_bps,
                        reason: "TREND_PULLBACK_ENTRY",
                    },
                    snapshot: *snap,
                    sizing,
                }
            }
            V4Regime::RangeMr => {
                let bar_valid = bar.open.is_finite()
                    && bar.open > 0.0
                    && bar.high.is_finite()
                    && bar.high > 0.0
                    && bar.low.is_finite()
                    && bar.low > 0.0
                    && bar.close.is_finite()
                    && bar.close > 0.0;
                let cond = bar_valid
                    && f.chop_24 >= self.strat_cfg.mr_chop_min
                    && f.p_vol_505 <= self.strat_cfg.mr_p_vol_max
                    && f.z_pullback <= self.strat_cfg.mr_pb_max
                    && bar.close > bar.open
                    && f.adx_14 <= self.strat_cfg.mr_adx_max
                    && bar.close >= f.ema_480 * self.strat_cfg.mr_ema480_floor_mult;

                if !cond {
                    return V4BarEvaluation {
                        action: V4Action::NoTrade {
                            reason: "WAIT_RANGE_SETUP",
                        },
                        snapshot: *snap,
                        sizing: sizing_preview,
                    };
                }

                let planned_tp_bps = self.strat_cfg.mr_tp_bps;

                let sizing = compute_v4_sizing(
                    &self.sizing_cfg,
                    &V4SizingInput {
                        equity_usd,
                        peak_equity_usd: self.peak_equity_usd,
                        blended_vol: f.blended_vol,
                        gas_usd_per_leg,
                        planned_target_bps: planned_tp_bps,
                        is_range_mr: true,
                        kelly: self.kelly_stats,
                    },
                );

                if !sizing.economically_valid {
                    return V4BarEvaluation {
                        action: V4Action::NoTrade {
                            reason: "INSUFFICIENT_ECONOMIC_EDGE",
                        },
                        snapshot: *snap,
                        sizing,
                    };
                }

                let sl_hi = self.strat_cfg.mr_sl_cap_bps.max(150.0);
                let sl_lo = self.strat_cfg.hard_sl_min_bps.min(sl_hi);
                let hard_sl_bps = (self.strat_cfg.sl_atr_mult * f.atr_14_pct * 100.0)
                    .clamp(sl_lo, sl_hi);
                let hard_sl_price = bar.close * (1.0 - hard_sl_bps / 10_000.0);
                let tp_price = bar.close * (1.0 + planned_tp_bps / 10_000.0);

                V4BarEvaluation {
                    action: V4Action::Buy {
                        regime: V4Regime::RangeMr,
                        notional_usd: sizing.notional_usd,
                        size_pct: sizing.final_size_pct,
                        hard_sl_bps,
                        hard_sl_price,
                        planned_tp_bps: Some(planned_tp_bps),
                        tp_price: Some(tp_price),
                        is_range_mr: true,
                        max_slippage_bps: self.strat_cfg.max_slippage_bps,
                        reason: "RANGE_MR_ENTRY",
                    },
                    snapshot: *snap,
                    sizing,
                }
            }
        }
    }

    fn preview_sizing(
        &self,
        f: &V4Features,
        equity_usd: f64,
        gas_usd_per_leg: f64,
        is_range_mr: bool,
    ) -> V4SizingOutput {
        compute_v4_sizing(
            &self.sizing_cfg,
            &V4SizingInput {
                equity_usd,
                peak_equity_usd: self.peak_equity_usd,
                blended_vol: f.blended_vol,
                gas_usd_per_leg,
                planned_target_bps: if is_range_mr {
                    self.strat_cfg.mr_tp_bps
                } else {
                    self.strat_cfg.trail_activate_bps
                },
                is_range_mr,
                kelly: self.kelly_stats,
            },
        )
    }

    /// Commit an open position ONLY after simulated or real execution fill confirms.
    pub fn confirm_buy(
        &mut self,
        entry_price: f64,
        notional_usd: f64,
        hard_sl_bps: f64,
        planned_tp_bps: Option<f64>,
        is_range_mr: bool,
        entry_regime: V4Regime,
    ) {
        let hard_sl_price = entry_price * (1.0 - hard_sl_bps / 10_000.0);
        let tp_price = planned_tp_bps.map(|bps| entry_price * (1.0 + bps / 10_000.0));
        self.position = Some(V4PositionState {
            entry_price,
            peak_price: entry_price,
            hard_sl_bps,
            hard_sl_price,
            chandelier_stop_price: None,
            tp_price,
            notional_usd,
            is_range_mr,
            entry_regime,
            hold_bars: 0,
        });
    }

    /// Commit position closure ONLY after simulated or real execution fill confirms.
    pub fn confirm_exit(&mut self, reason: V4ExitReason, net_ret_ratio: f64) {
        self.position = None;
        self.kelly_stats.record_trade(net_ret_ratio);
        self.cooldown_bars = if reason == V4ExitReason::TakeProfit || net_ret_ratio > 0.0 {
            self.strat_cfg.tp_cooldown_bars
        } else {
            self.strat_cfg.sl_cooldown_bars
        };
    }

    /// Build `/api/v4/signal`-compliant JSON payload from a `V4BarEvaluation`.
    pub fn to_signal_snapshot(
        &self,
        pair: &str,
        network: &str,
        eval: &V4BarEvaluation,
    ) -> V4SignalSnapshot {
        let f = &eval.snapshot.features;
        let reg = &eval.snapshot.regime;
        let s = &eval.sizing;

        let levels = if let Some(pos) = self.position {
            let pnl_pct = if pos.entry_price > 0.0 {
                (f.close / pos.entry_price - 1.0) * 100.0
            } else {
                0.0
            };
            V4SignalLevels {
                hard_sl_bps: Some(pos.hard_sl_bps),
                hard_sl_price: Some(pos.hard_sl_price),
                chandelier_stop_price: pos.chandelier_stop_price,
                entry_price: Some(pos.entry_price),
                active: true,
                pnl_pct: Some(pnl_pct),
            }
        } else if let V4Action::Buy {
            hard_sl_bps,
            hard_sl_price,
            ..
        } = eval.action
        {
            V4SignalLevels {
                hard_sl_bps: Some(hard_sl_bps),
                hard_sl_price: Some(hard_sl_price),
                chandelier_stop_price: None,
                entry_price: Some(f.close),
                active: false,
                pnl_pct: None,
            }
        } else {
            V4SignalLevels {
                hard_sl_bps: None,
                hard_sl_price: None,
                chandelier_stop_price: None,
                entry_price: None,
                active: false,
                pnl_pct: None,
            }
        };

        V4SignalSnapshot {
            pair: pair.to_string(),
            network: network.to_string(),
            timestamp_ms: f.ts_ms,
            strategy_version: "V4".to_string(),
            regime: reg.regime,
            regime_probs: reg.probs,
            dwell_bars: reg.dwell_bars,
            action: eval.action.action_label().to_string(),
            reason: eval.action.reason_label().to_string(),
            indicators: V4SignalIndicators {
                close: f.close,
                ema168: f.ema_168,
                ema480: f.ema_480,
                ema480_slope24h: f.ema_480_slope_24h,
                er24: f.er_24,
                er168: f.er_168,
                chop24: f.chop_24,
                adx14: f.adx_14,
                plus_di14: f.plus_di_14,
                minus_di14: f.minus_di_14,
                yz_vol: f.yz_vol,
                ewma_vol: f.ewma_vol,
                p_vol505: f.p_vol_505,
                z_trend: f.z_trend,
                z_pullback: f.z_pullback,
                v_ratio: f.v_ratio,
            },
            sizing: V4SignalSizing {
                target_vol_pct: s.target_vol_pct,
                kelly_fraction: s.kelly_fraction,
                vol_target_mult: s.vol_target_mult,
                kelly_mult: s.kelly_mult,
                dd_heat_mult: s.dd_heat_mult,
                peak_equity_usd: s.peak_equity_usd,
                drawdown_pct: s.drawdown_pct,
                final_size_pct: s.final_size_pct,
                required_target_bps: s.required_target_bps,
            },
            levels,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn failed_buy_does_not_mutate_position_active() {
        let mut strat = V4Strategy::default();
        assert!(strat.position().is_none());
        let f = V4Features {
            ts_ms: 1_762_012_800_000,
            open: 2000.0,
            high: 2015.0,
            low: 1995.0,
            close: 2010.0,
            volume: 1500.0,
            ema_168: 2020.0,
            ema_480: 1960.0,
            ema_480_slope_24h: 0.002,
            er_24: 0.35,
            er_168: 0.22,
            chop_24: 42.0,
            adx_14: 26.0,
            plus_di_14: 28.0,
            minus_di_14: 16.0,
            atr_14_pct: 1.0,
            yz_vol: 0.45,
            ewma_vol: 0.45,
            blended_vol: 0.45,
            p_vol_505: 0.40,
            z_trend: 0.80,
            z_pullback: -0.40,
            v_ratio: 1.2,
            ema_4h_fast: 2005.0,
            ema_4h_slow: 1980.0,
            ema_1d_20: 1970.0,
            ema_1d_20_prev: 1960.0,
            bars_seen: 600,
            warmup_ready: true,
        };
        let snap = V4BarSnapshot {
            bar: CandleBar {
                ts_ms: f.ts_ms,
                open: f.open,
                high: f.high,
                low: f.low,
                close: f.close,
                volume: f.volume,
            },
            features: f,
            regime: V4RegimeOutput {
                regime: V4Regime::TrendUp,
                probs: V4RegimeProbs::from_array([0.85, 0.05, 0.05, 0.05]),
                dwell_bars: 6,
                candidate: V4Regime::TrendUp,
                candidate_streak: 6,
            },
        };

        let eval = strat.step_snapshot(&snap, 1_000.0, 0.008);
        assert!(matches!(eval.action, V4Action::Buy { .. }));
        // Position MUST remain None until confirm_buy is called (fixes V3 active=true on failure bug)
        assert!(strat.position().is_none());

        if let V4Action::Buy {
            hard_sl_bps,
            notional_usd,
            planned_tp_bps,
            is_range_mr,
            regime,
            ..
        } = eval.action
        {
            strat.confirm_buy(2011.0, notional_usd, hard_sl_bps, planned_tp_bps, is_range_mr, regime);
            assert!(strat.position().is_some());
        }
    }
}

```


---

# crates/engine/src/v4_features.rs

```rust
//! V4 Feature Extractor — Causal 1H Indicators, Closed-UTC 4H/1D Resampling & Z-Scores.
//!
//! Strictly causal: every indicator at bar `t` depends ONLY on bars `0..=t`.
//! 4H and 1D higher-timeframe EMAs advance ONLY when a UTC bucket closes (`hour % 4 == 3` or
//! `hour % 24 == 23`, or when a feed gap advances past a prior bucket), guaranteeing zero
//! repainting and exact `step_bar` vs batch parity regardless of starting UTC hour offset.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::regime::Candle;
use crate::v4_vol::{V4VolOutput, V4VolTracker, V4_ANNUALIZATION_HOURS};

pub const V4_WARMUP_BARS: usize = 505;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CandleBar {
    #[serde(alias = "ts")]
    pub ts_ms: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

impl CandleBar {
    #[inline]
    pub fn hour_index(&self) -> i64 {
        self.ts_ms.div_euclid(3_600_000)
    }
}

impl From<Candle> for CandleBar {
    fn from(c: Candle) -> Self {
        Self {
            ts_ms: c.ts,
            open: c.open,
            high: c.high,
            low: c.low,
            close: c.close,
            volume: c.volume,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4Features {
    pub ts_ms: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
    pub ema_168: f64,
    pub ema_480: f64,
    pub ema_480_slope_24h: f64,
    pub er_24: f64,
    pub er_168: f64,
    pub chop_24: f64,
    pub adx_14: f64,
    pub plus_di_14: f64,
    pub minus_di_14: f64,
    pub atr_14_pct: f64,
    pub yz_vol: f64,
    pub ewma_vol: f64,
    pub blended_vol: f64,
    pub p_vol_505: f64,
    pub z_trend: f64,
    pub z_pullback: f64,
    pub v_ratio: f64,
    pub ema_4h_fast: f64,
    pub ema_4h_slow: f64,
    pub ema_1d_20: f64,
    pub ema_1d_20_prev: f64,
    pub bars_seen: usize,
    pub warmup_ready: bool,
}

#[derive(Debug, Clone)]
struct BucketState {
    bucket_id: i64,
    close: f64,
}

#[derive(Debug, Clone)]
struct UtcCloseResampler {
    bucket_hours: i64,
    active: Option<BucketState>,
}

impl UtcCloseResampler {
    fn new(bucket_hours: i64) -> Self {
        Self {
            bucket_hours,
            active: None,
        }
    }

    /// Push a 1H bar and invoke `on_close(closed_close)` whenever a UTC bucket finishes.
    /// Guarantees a bucket never updates EMAs intra-bucket, and handles feed gaps cleanly.
    fn push<F: FnMut(f64)>(&mut self, bar: &CandleBar, mut on_close: F) {
        let h = bar.hour_index();
        let bid = h.div_euclid(self.bucket_hours);

        if let Some(prev) = self.active.take() {
            if prev.bucket_id != bid {
                // Gap skipped the closing hour of the previous bucket: finalize it strictly now.
                on_close(prev.close);
                self.active = Some(BucketState {
                    bucket_id: bid,
                    close: bar.close,
                });
            } else {
                self.active = Some(BucketState {
                    bucket_id: bid,
                    close: bar.close,
                });
            }
        } else {
            self.active = Some(BucketState {
                bucket_id: bid,
                close: bar.close,
            });
        }

        if h.rem_euclid(self.bucket_hours) == self.bucket_hours - 1 {
            if let Some(done) = self.active.take() {
                on_close(done.close);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct V4FeatureTracker {
    bars_seen: usize,
    prev_close: Option<f64>,
    ema_168: f64,
    ema_480: f64,
    ema_480_hist: VecDeque<f64>,
    close_hist: VecDeque<f64>,
    abs_diff_hist: VecDeque<f64>,
    high_24: VecDeque<f64>,
    low_24: VecDeque<f64>,
    tr_24: VecDeque<f64>,
    // Wilder ATR/DI/ADX(14)
    wilder_tr_sum: f64,
    wilder_pdm_sum: f64,
    wilder_mdm_sum: f64,
    s_tr: f64,
    s_pdm: f64,
    s_mdm: f64,
    dx_init_sum: f64,
    dx_count: usize,
    adx_14: f64,
    prev_high: f64,
    prev_low: f64,
    // Volume EMA(24)
    vol_ema_24: f64,
    // Volatility
    vol_tracker: V4VolTracker,
    // Causal HTF resamplers
    resampler_4h: UtcCloseResampler,
    ema_4h_fast: f64,
    ema_4h_slow: f64,
    htf_4h_init: bool,
    resampler_1d: UtcCloseResampler,
    ema_1d_20: f64,
    ema_1d_20_prev: f64,
    htf_1d_init: bool,
}

impl Default for V4FeatureTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl V4FeatureTracker {
    pub fn new() -> Self {
        Self {
            bars_seen: 0,
            prev_close: None,
            ema_168: 0.0,
            ema_480: 0.0,
            ema_480_hist: VecDeque::with_capacity(26),
            close_hist: VecDeque::with_capacity(170),
            abs_diff_hist: VecDeque::with_capacity(169),
            high_24: VecDeque::with_capacity(25),
            low_24: VecDeque::with_capacity(25),
            tr_24: VecDeque::with_capacity(25),
            wilder_tr_sum: 0.0,
            wilder_pdm_sum: 0.0,
            wilder_mdm_sum: 0.0,
            s_tr: 0.0,
            s_pdm: 0.0,
            s_mdm: 0.0,
            dx_init_sum: 0.0,
            dx_count: 0,
            adx_14: 0.0,
            prev_high: 0.0,
            prev_low: 0.0,
            vol_ema_24: 0.0,
            vol_tracker: V4VolTracker::new(),
            resampler_4h: UtcCloseResampler::new(4),
            ema_4h_fast: 0.0,
            ema_4h_slow: 0.0,
            htf_4h_init: false,
            resampler_1d: UtcCloseResampler::new(24),
            ema_1d_20: 0.0,
            ema_1d_20_prev: 0.0,
            htf_1d_init: false,
        }
    }

    pub fn bars_seen(&self) -> usize {
        self.bars_seen
    }

    pub fn step(&mut self, bar: &CandleBar) -> V4Features {
        let close = if bar.close.is_finite() && bar.close > 0.0 {
            bar.close
        } else {
            self.prev_close.unwrap_or(1.0)
        };
        let high = if bar.high.is_finite() && bar.high > 0.0 {
            bar.high.max(close)
        } else {
            close
        };
        let low = if bar.low.is_finite() && bar.low > 0.0 {
            bar.low.min(close)
        } else {
            close
        };
        let open = if bar.open.is_finite() && bar.open > 0.0 {
            bar.open
        } else {
            close
        };
        let volume = if bar.volume.is_finite() && bar.volume >= 0.0 {
            bar.volume
        } else {
            0.0
        };

        let idx = self.bars_seen;
        if idx == 0 {
            self.ema_168 = close;
            self.ema_480 = close;
            self.vol_ema_24 = volume;
            self.ema_4h_fast = close;
            self.ema_4h_slow = close;
            self.ema_1d_20 = close;
            self.ema_1d_20_prev = close;
        } else {
            let a168 = 2.0 / 169.0;
            let a480 = 2.0 / 481.0;
            let av24 = 2.0 / 25.0;
            self.ema_168 = a168 * close + (1.0 - a168) * self.ema_168;
            self.ema_480 = a480 * close + (1.0 - a480) * self.ema_480;
            self.vol_ema_24 = av24 * volume + (1.0 - av24) * self.vol_ema_24;
        }

        if self.ema_480_hist.len() == 25 {
            self.ema_480_hist.pop_front();
        }
        self.ema_480_hist.push_back(self.ema_480);
        let ema_480_slope_24h = if self.ema_480_hist.len() == 25 {
            let prev24 = self.ema_480_hist[0];
            if prev24 > 0.0 {
                (self.ema_480 - prev24) / prev24
            } else {
                0.0
            }
        } else {
            0.0
        };

        // Efficiency Ratio & True Range
        let tr = if let Some(pc) = self.prev_close {
            let diff = (close - pc).abs();
            if self.abs_diff_hist.len() == 168 {
                self.abs_diff_hist.pop_front();
            }
            self.abs_diff_hist.push_back(diff);

            (high - low).max((high - pc).abs()).max((low - pc).abs())
        } else {
            high - low
        };

        if self.close_hist.len() == 169 {
            self.close_hist.pop_front();
        }
        self.close_hist.push_back(close);

        let er_24 = if self.close_hist.len() >= 25 && self.abs_diff_hist.len() >= 24 {
            let c_ago = self.close_hist[self.close_hist.len() - 25];
            let denom: f64 = self.abs_diff_hist.iter().rev().take(24).sum();
            if denom > 1e-12 {
                ((close - c_ago).abs() / denom).clamp(0.0, 1.0)
            } else {
                0.0
            }
        } else {
            0.0
        };

        let er_168 = if self.close_hist.len() >= 169 && self.abs_diff_hist.len() >= 168 {
            let c_ago = self.close_hist[0];
            let denom: f64 = self.abs_diff_hist.iter().sum();
            if denom > 1e-12 {
                ((close - c_ago).abs() / denom).clamp(0.0, 1.0)
            } else {
                0.0
            }
        } else {
            0.0
        };

        // Choppiness Index (24)
        if self.high_24.len() == 24 {
            self.high_24.pop_front();
            self.low_24.pop_front();
            self.tr_24.pop_front();
        }
        self.high_24.push_back(high);
        self.low_24.push_back(low);
        self.tr_24.push_back(tr);

        let chop_24 = if idx >= 24 && self.tr_24.len() == 24 {
            let max_h = self
                .high_24
                .iter()
                .copied()
                .fold(f64::NEG_INFINITY, f64::max);
            let min_l = self.low_24.iter().copied().fold(f64::INFINITY, f64::min);
            let range = max_h - min_l;
            let sum_tr: f64 = self.tr_24.iter().sum();
            if range > 1e-12 && sum_tr > 0.0 {
                (100.0 * (sum_tr / range).log10() / 24.0_f64.log10()).clamp(0.0, 100.0)
            } else {
                100.0
            }
        } else {
            50.0
        };

        // Wilder ATR(14) & ADX(14) / +DI / -DI
        let mut plus_di_14 = 0.0;
        let mut minus_di_14 = 0.0;
        let mut atr_14_pct = 0.0;

        if idx >= 1 {
            let up = high - self.prev_high;
            let dn = self.prev_low - low;
            let pdm = if up > dn && up > 0.0 { up } else { 0.0 };
            let mdm = if dn > up && dn > 0.0 { dn } else { 0.0 };

            if idx <= 14 {
                self.wilder_tr_sum += tr;
                self.wilder_pdm_sum += pdm;
                self.wilder_mdm_sum += mdm;
                if idx == 14 {
                    self.s_tr = self.wilder_tr_sum;
                    self.s_pdm = self.wilder_pdm_sum;
                    self.s_mdm = self.wilder_mdm_sum;
                }
            } else {
                self.s_tr = self.s_tr * (13.0 / 14.0) + tr;
                self.s_pdm = self.s_pdm * (13.0 / 14.0) + pdm;
                self.s_mdm = self.s_mdm * (13.0 / 14.0) + mdm;
            }

            if idx >= 14 && self.s_tr > 1e-12 {
                plus_di_14 = 100.0 * self.s_pdm / self.s_tr;
                minus_di_14 = 100.0 * self.s_mdm / self.s_tr;
                atr_14_pct = (self.s_tr / 14.0) / close * 100.0;

                let di_sum = plus_di_14 + minus_di_14;
                let dx = if di_sum > 1e-12 {
                    100.0 * (plus_di_14 - minus_di_14).abs() / di_sum
                } else {
                    0.0
                };
                self.dx_count += 1;
                if self.dx_count <= 14 {
                    self.dx_init_sum += dx;
                    if self.dx_count == 14 {
                        self.adx_14 = self.dx_init_sum / 14.0;
                    }
                } else {
                    self.adx_14 = (self.adx_14 * 13.0 + dx) / 14.0;
                }
            }
        }

        // Volatility (Yang-Zhang + EWMA)
        let vol_out: V4VolOutput = self.vol_tracker.step(open, high, low, close);

        // Causal HTF 4H / 1D EMA updates (only on closed UTC buckets)
        let san_bar = CandleBar {
            ts_ms: bar.ts_ms,
            open,
            high,
            low,
            close,
            volume,
        };
        let htf4_init = &mut self.htf_4h_init;
        let ema4h_f = &mut self.ema_4h_fast;
        let ema4h_s = &mut self.ema_4h_slow;
        self.resampler_4h.push(&san_bar, |c4| {
            if !*htf4_init {
                *htf4_init = true;
                *ema4h_f = c4;
                *ema4h_s = c4;
            } else {
                let af = 2.0 / 13.0;
                let aslow = 2.0 / 43.0;
                *ema4h_f = af * c4 + (1.0 - af) * *ema4h_f;
                *ema4h_s = aslow * c4 + (1.0 - aslow) * *ema4h_s;
            }
        });

        let htf1d_init = &mut self.htf_1d_init;
        let ema1d_cur = &mut self.ema_1d_20;
        let ema1d_prev = &mut self.ema_1d_20_prev;
        self.resampler_1d.push(&san_bar, |c1d| {
            if !*htf1d_init {
                *htf1d_init = true;
                *ema1d_cur = c1d;
                *ema1d_prev = c1d;
            } else {
                *ema1d_prev = *ema1d_cur;
                let a1d = 2.0 / 21.0;
                *ema1d_cur = a1d * c1d + (1.0 - a1d) * *ema1d_cur;
            }
        });

        // Vol-normalized Z-scores & Volume ratio
        let sigma_1h = (vol_out.blended_vol / V4_ANNUALIZATION_HOURS.sqrt()).max(1e-4);
        let z_trend = if self.ema_480 > 0.0 {
            (self.ema_168 - self.ema_480) / (self.ema_480 * sigma_1h * 168.0_f64.sqrt())
        } else {
            0.0
        };
        let z_pullback = if self.ema_168 > 0.0 {
            (close - self.ema_168) / (self.ema_168 * sigma_1h * 24.0_f64.sqrt())
        } else {
            0.0
        };
        let v_ratio = if self.vol_ema_24 > 1e-12 {
            volume / self.vol_ema_24
        } else {
            1.0
        };

        self.prev_close = Some(close);
        self.prev_high = high;
        self.prev_low = low;
        self.bars_seen += 1;

        V4Features {
            ts_ms: bar.ts_ms,
            open,
            high,
            low,
            close,
            volume,
            ema_168: self.ema_168,
            ema_480: self.ema_480,
            ema_480_slope_24h,
            er_24,
            er_168,
            chop_24,
            adx_14: self.adx_14,
            plus_di_14,
            minus_di_14,
            atr_14_pct,
            yz_vol: vol_out.yz_vol,
            ewma_vol: vol_out.ewma_vol,
            blended_vol: vol_out.blended_vol,
            p_vol_505: vol_out.p_vol_505,
            z_trend,
            z_pullback,
            v_ratio,
            ema_4h_fast: self.ema_4h_fast,
            ema_4h_slow: self.ema_4h_slow,
            ema_1d_20: self.ema_1d_20,
            ema_1d_20_prev: self.ema_1d_20_prev,
            bars_seen: self.bars_seen,
            warmup_ready: self.bars_seen >= V4_WARMUP_BARS,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_bar(hour_idx: i64, close: f64) -> CandleBar {
        CandleBar {
            ts_ms: hour_idx * 3_600_000,
            open: close * 0.999,
            high: close * 1.004,
            low: close * 0.996,
            close,
            volume: 1000.0,
        }
    }

    #[test]
    fn utc_bucket_resampler_updates_only_at_closed_utc_boundary_and_gap() {
        // Start at hour_index = 1 (hour_idx % 4 == 1, % 24 == 1, matching candles_2years_1h.json!)
        let mut tracker = V4FeatureTracker::new();
        let f1 = tracker.step(&mk_bar(1, 2000.0));
        assert!((f1.ema_4h_fast - 2000.0).abs() < 1e-12);
        // Hours 2 (rem=2): still intra-bucket -> 4H EMA unchanged
        let f2 = tracker.step(&mk_bar(2, 2100.0));
        assert!((f2.ema_4h_fast - 2000.0).abs() < 1e-12);
        // Hour 3 (rem=3): 4H bucket closes! First bucket initializes ema_4h_fast = 2200.0
        let f3 = tracker.step(&mk_bar(3, 2200.0));
        assert!((f3.ema_4h_fast - 2200.0).abs() < 1e-12);
        // Hours 4, 5, 6 (bucket 1 intra-bars): 4H EMA must NOT repaint before hour 7
        let f4 = tracker.step(&mk_bar(4, 2300.0));
        assert!((f4.ema_4h_fast - 2200.0).abs() < 1e-12);
        let f5 = tracker.step(&mk_bar(5, 2400.0));
        assert!((f5.ema_4h_fast - 2200.0).abs() < 1e-12);
        // Gap jump directly to hour 9 (bucket 2): bucket 1 (last close=2400.0) finalizes!
        let f9 = tracker.step(&mk_bar(9, 2500.0));
        let expected = (2.0 / 13.0) * 2400.0 + (11.0 / 13.0) * 2200.0;
        assert!(
            (f9.ema_4h_fast - expected).abs() < 1e-9,
            "expected {expected}, got {}",
            f9.ema_4h_fast
        );
    }

    #[test]
    fn feature_tracker_reaches_warmup_at_505_bars() {
        let mut tracker = V4FeatureTracker::new();
        for i in 0..505 {
            let f = tracker.step(&mk_bar(i, 2000.0 + (i as f64) * 0.5));
            if i < 504 {
                assert!(!f.warmup_ready);
            } else {
                assert!(f.warmup_ready);
                assert_eq!(f.bars_seen, 505);
                assert!(f.adx_14 > 0.0);
                assert!(f.chop_24 >= 0.0 && f.chop_24 <= 100.0);
            }
        }
    }
}

```


---

# crates/engine/src/v4_regime.rs

```rust
//! V4 Online Bayesian Regime Filter (`TREND_UP`, `RANGE_MR`, `VOL_EXPANSION`, `BEAR_SHIELD`).
//!
//! Uses a 4-state Gaussian-Logit observation model combined with a persistent Markov
//! transition matrix ($T_{ii} = 0.92$), 1-bar defensive override (`VOL_EXPANSION` / `BEAR_SHIELD`),
//! and $\ge 2$-bar offensive dwell hysteresis to eliminate binary flip-flopping.

use serde::{Deserialize, Serialize};

use crate::v4_features::V4Features;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum V4Regime {
    TrendUp = 0,
    RangeMr = 1,
    VolExpansion = 2,
    BearShield = 3,
}

impl V4Regime {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::TrendUp => "TREND_UP",
            Self::RangeMr => "RANGE_MR",
            Self::VolExpansion => "VOL_EXPANSION",
            Self::BearShield => "BEAR_SHIELD",
        }
    }

    pub const fn is_defensive(self) -> bool {
        matches!(self, Self::VolExpansion | Self::BearShield)
    }

    const fn from_idx(idx: usize) -> Self {
        match idx {
            0 => Self::TrendUp,
            1 => Self::RangeMr,
            2 => Self::VolExpansion,
            _ => Self::BearShield,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub struct V4RegimeProbs {
    pub trend_up: f64,
    pub range_mr: f64,
    pub vol_expansion: f64,
    pub bear_shield: f64,
}

impl V4RegimeProbs {
    pub fn from_array(p: [f64; 4]) -> Self {
        Self {
            trend_up: p[0],
            range_mr: p[1],
            vol_expansion: p[2],
            bear_shield: p[3],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4RegimeOutput {
    pub regime: V4Regime,
    pub probs: V4RegimeProbs,
    pub dwell_bars: u32,
    pub candidate: V4Regime,
    pub candidate_streak: u32,
}

const TRANSITION: [[f64; 4]; 4] = [
    [0.92, 0.04, 0.02, 0.02],
    [0.04, 0.92, 0.02, 0.02],
    [0.02, 0.03, 0.92, 0.03],
    [0.02, 0.04, 0.02, 0.92],
];

const REGIME_FILTER_WARMUP_BARS: usize = 400;
const OFFENSIVE_DWELL_BARS: u32 = 2;
const DEFENSIVE_OVERRIDE_PROB: f64 = 0.52;

#[derive(Debug, Clone)]
pub struct V4RegimeFilter {
    probs: [f64; 4],
    regime: V4Regime,
    dwell_bars: u32,
    candidate: V4Regime,
    candidate_streak: u32,
}

impl Default for V4RegimeFilter {
    fn default() -> Self {
        Self::new()
    }
}

impl V4RegimeFilter {
    pub fn new() -> Self {
        Self {
            probs: [0.10, 0.15, 0.10, 0.65],
            regime: V4Regime::BearShield,
            dwell_bars: 1,
            candidate: V4Regime::BearShield,
            candidate_streak: 0,
        }
    }

    pub fn step(&mut self, f: &V4Features) -> V4RegimeOutput {
        if f.bars_seen < REGIME_FILTER_WARMUP_BARS {
            self.dwell_bars = self.dwell_bars.saturating_add(1);
            return V4RegimeOutput {
                regime: self.regime,
                probs: V4RegimeProbs::from_array(self.probs),
                dwell_bars: self.dwell_bars,
                candidate: self.candidate,
                candidate_streak: self.candidate_streak,
            };
        }

        let delta_di = (f.plus_di_14 - f.minus_di_14) / 25.0;
        let down_bar = f.close < f.open;
        let down_range = if f.open > 0.0 && down_bar {
            (f.open - f.close) / f.open
        } else {
            0.0
        };
        let bearish_vol_ctx = down_bar || f.close < f.ema_168;

        let ind_c_gt_480 = if f.close > f.ema_480 { 0.7 } else { -0.8 };
        let ind_4h_up = if f.ema_4h_fast > f.ema_4h_slow {
            0.5
        } else {
            -0.4
        };
        let vol_pen = if bearish_vol_ctx {
            3.0 * (f.p_vol_505 - 0.85).max(0.0)
        } else {
            0.0
        };

        let l_trend = 1.6 * f.z_trend
            + 120.0 * f.ema_480_slope_24h
            + 0.8 * delta_di
            + ind_c_gt_480
            + ind_4h_up
            - vol_pen;

        // Khóa cửa hậu bắt dao rơi: chỉ cho phép RangeMr khi giá còn gần/trên EMA480
        let ind_range_floor = if f.close >= 0.97 * f.ema_480 {
            0.5
        } else {
            -1.8
        };
        let l_range = 1.3 * ((f.chop_24 - 50.0) / 8.0)
            + 0.9 * (1.0 - f.z_trend.abs() / 0.55).max(0.0)
            + 0.6 * (1.0 - (f.er_24 / 0.35).min(1.0))
            + ind_range_floor
            - 3.5 * (f.p_vol_505 - 0.78).max(0.0);

        // Chỉ kích hoạt VolExpansion phòng thủ khi biến động đi kèm áp lực bán
        let l_vol = if bearish_vol_ctx {
            6.0 * (f.p_vol_505 - 0.85)
                + 2.5 * (f.atr_14_pct - 1.8).max(0.0)
                + 60.0 * (down_range - 0.025).max(0.0)
                + 0.6 * (f.v_ratio - 2.2).max(0.0)
                - 0.2
        } else {
            -2.0
        };

        let ind_bear_c = if f.close < 0.99 * f.ema_480 { 0.9 } else { -0.6 };
        let ind_1d_dn = if f.ema_1d_20 < f.ema_1d_20_prev {
            0.5
        } else {
            -0.3
        };
        let l_bear = -1.7 * f.z_trend - 130.0 * f.ema_480_slope_24h - 0.9 * delta_di
            + ind_bear_c
            + ind_1d_dn;

        let logits = [l_trend, l_range, l_vol, l_bear];

        // Bayesian prediction + stabilized log-sum-exp update
        let mut log_post = [0.0_f64; 4];
        let mut max_lp = f64::NEG_INFINITY;
        for k in 0..4 {
            let mut prior_k = 0.0;
            for r in 0..4 {
                prior_k += self.probs[r] * TRANSITION[r][k];
            }
            let lp = prior_k.max(1e-9).ln() + logits[k];
            log_post[k] = lp;
            if lp > max_lp {
                max_lp = lp;
            }
        }

        let mut sum_exp = 0.0;
        let mut next_probs = [0.0_f64; 4];
        for k in 0..4 {
            let w = (log_post[k] - max_lp).exp();
            next_probs[k] = w;
            sum_exp += w;
        }
        if sum_exp > 0.0 && sum_exp.is_finite() {
            for p in &mut next_probs {
                *p /= sum_exp;
            }
            self.probs = next_probs;
        }

        let mut argmax_idx = 0usize;
        for k in 1..4 {
            if self.probs[k] > self.probs[argmax_idx] {
                argmax_idx = k;
            }
        }
        let m = V4Regime::from_idx(argmax_idx);
        let p_def = self.probs[2] + self.probs[3];

        // 1-bar defensive override
        if m.is_defensive() || p_def >= DEFENSIVE_OVERRIDE_PROB {
            let def_target = if self.probs[2] >= self.probs[3] {
                V4Regime::VolExpansion
            } else {
                V4Regime::BearShield
            };
            if self.regime == def_target {
                self.dwell_bars = self.dwell_bars.saturating_add(1);
            } else {
                self.regime = def_target;
                self.dwell_bars = 1;
            }
            self.candidate = def_target;
            self.candidate_streak = 0;
        } else {
            // Offensive candidate (>= 4-bar dwell hysteresis)
            if self.candidate == m {
                self.candidate_streak = self.candidate_streak.saturating_add(1);
            } else {
                self.candidate = m;
                self.candidate_streak = 1;
            }

            if self.regime == m {
                self.dwell_bars = self.dwell_bars.saturating_add(1);
            } else if self.regime.is_defensive() {
                if self.candidate_streak >= OFFENSIVE_DWELL_BARS {
                    self.regime = self.candidate;
                    self.dwell_bars = self.candidate_streak;
                } else {
                    self.dwell_bars = self.dwell_bars.saturating_add(1);
                }
            } else if self.dwell_bars >= OFFENSIVE_DWELL_BARS
                && self.candidate_streak >= OFFENSIVE_DWELL_BARS
            {
                self.regime = self.candidate;
                self.dwell_bars = self.candidate_streak;
            } else {
                self.dwell_bars = self.dwell_bars.saturating_add(1);
            }
        }

        V4RegimeOutput {
            regime: self.regime,
            probs: V4RegimeProbs::from_array(self.probs),
            dwell_bars: self.dwell_bars,
            candidate: self.candidate,
            candidate_streak: self.candidate_streak,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_features(bars_seen: usize) -> V4Features {
        V4Features {
            ts_ms: 1_762_012_800_000,
            open: 2000.0,
            high: 2010.0,
            low: 1995.0,
            close: 2008.0,
            volume: 1000.0,
            ema_168: 1990.0,
            ema_480: 1950.0,
            ema_480_slope_24h: 0.002,
            er_24: 0.40,
            er_168: 0.25,
            chop_24: 40.0,
            adx_14: 28.0,
            plus_di_14: 30.0,
            minus_di_14: 15.0,
            atr_14_pct: 0.8,
            yz_vol: 0.45,
            ewma_vol: 0.42,
            blended_vol: 0.44,
            p_vol_505: 0.35,
            z_trend: 0.9,
            z_pullback: 0.1,
            v_ratio: 1.0,
            ema_4h_fast: 2005.0,
            ema_4h_slow: 1980.0,
            ema_1d_20: 1970.0,
            ema_1d_20_prev: 1960.0,
            bars_seen,
            warmup_ready: bars_seen >= 505,
        }
    }

    #[test]
    fn regime_filter_requires_2_bar_offensive_dwell_and_1_bar_defensive_override() {
        let mut rf = V4RegimeFilter::new();
        let bull = base_features(505);

        // Bar 1 of bull evidence must stay in BearShield (2-bar offensive dwell)
        let out1 = rf.step(&bull);
        assert_eq!(out1.regime, V4Regime::BearShield, "bar 1 should not prematurely enter TrendUp");
        // Bar 2 transitions into TrendUp
        let out2 = rf.step(&bull);
        assert_eq!(out2.regime, V4Regime::TrendUp);
        assert!((out2.probs.trend_up + out2.probs.range_mr + out2.probs.vol_expansion + out2.probs.bear_shield - 1.0).abs() < 1e-9);

        // Single severe RED shock bar triggers immediate 1-bar defensive override
        let mut shock = bull;
        shock.open = 2000.0;
        shock.close = 1950.0; // nến đỏ mạnh dưới EMA168
        shock.p_vol_505 = 0.99;
        shock.atr_14_pct = 3.5;
        shock.high = 2200.0;
        shock.low = 1900.0;
        shock.v_ratio = 5.0;
        let mut shifted = false;
        for _ in 0..3 {
            let o = rf.step(&shock);
            if o.regime.is_defensive() {
                shifted = true;
                assert_eq!(o.dwell_bars, 1);
                break;
            }
        }
        assert!(shifted, "shock should rapidly trigger defensive override");
    }

    #[test]
    fn green_expansion_bar_does_not_trigger_vol_expansion() {
        let mut rf = V4RegimeFilter::new();
        // Warm up past regime filter warmup
        let mut bull = base_features(505);
        for _ in 0..4 {
            rf.step(&bull);
        }
        // Green breakout bar with high volatility/volume but no bearish pressure
        let mut green_shock = bull;
        green_shock.open = 2000.0;
        green_shock.close = 2070.0;
        green_shock.high = 2080.0;
        green_shock.low = 1995.0;
        green_shock.ema_168 = 1990.0;
        green_shock.p_vol_505 = 0.95;
        green_shock.atr_14_pct = 3.0;
        green_shock.v_ratio = 5.0;
        for _ in 0..5 {
            let out = rf.step(&green_shock);
            assert_ne!(
                out.regime,
                V4Regime::VolExpansion,
                "green expansion bar (close > open, close > ema168) must not trigger VolExpansion"
            );
        }
    }
}

```


---

# crates/engine/src/v4_vol.rs

```rust
//! V4 Volatility Estimator — Causal 24h Yang-Zhang + EWMA ($\lambda = 0.94$) & rolling $P_{vol,505}$.
//!
//! Purely incremental (`O(1)` updates + `<= 505` scan for percentile rank), zero lookahead,
//! zero heap growth after warmup.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

pub const V4_ANNUALIZATION_HOURS: f64 = 8760.0;
pub const V4_YZ_WINDOW: usize = 24;
pub const V4_EWMA_LAMBDA: f64 = 0.94;
pub const V4_PVOL_WINDOW: usize = 505;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4VolOutput {
    pub yz_vol: f64,
    pub ewma_vol: f64,
    pub blended_vol: f64,
    pub p_vol_505: f64,
    pub ready: bool,
}

#[derive(Debug, Clone)]
pub struct V4VolTracker {
    prev_close: Option<f64>,
    ewma_var: f64,
    ewma_seeded: bool,
    o_buf: VecDeque<f64>,
    c_buf: VecDeque<f64>,
    rs_buf: VecDeque<f64>,
    blend_hist: VecDeque<f64>,
}

impl Default for V4VolTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl V4VolTracker {
    pub fn new() -> Self {
        Self {
            prev_close: None,
            ewma_var: 0.0,
            ewma_seeded: false,
            o_buf: VecDeque::with_capacity(V4_YZ_WINDOW + 1),
            c_buf: VecDeque::with_capacity(V4_YZ_WINDOW + 1),
            rs_buf: VecDeque::with_capacity(V4_YZ_WINDOW + 1),
            blend_hist: VecDeque::with_capacity(V4_PVOL_WINDOW + 1),
        }
    }

    #[inline]
    fn safe_ln_ratio(num: f64, den: f64) -> f64 {
        if num > 0.0 && den > 0.0 && num.is_finite() && den.is_finite() {
            (num / den).ln()
        } else {
            0.0
        }
    }

    pub fn step(&mut self, open: f64, high: f64, low: f64, close: f64) -> V4VolOutput {
        if let Some(pc) = self.prev_close {
            let r_cc = Self::safe_ln_ratio(close, pc);
            if !self.ewma_seeded {
                self.ewma_seeded = true;
                self.ewma_var = r_cc * r_cc;
            } else {
                self.ewma_var =
                    V4_EWMA_LAMBDA * self.ewma_var + (1.0 - V4_EWMA_LAMBDA) * (r_cc * r_cc);
            }

            let o_j = Self::safe_ln_ratio(open, pc);
            let c_j = Self::safe_ln_ratio(close, open);
            let rs_j = Self::safe_ln_ratio(high, close) * Self::safe_ln_ratio(high, open)
                + Self::safe_ln_ratio(low, close) * Self::safe_ln_ratio(low, open);

            if self.o_buf.len() == V4_YZ_WINDOW {
                self.o_buf.pop_front();
                self.c_buf.pop_front();
                self.rs_buf.pop_front();
            }
            self.o_buf.push_back(o_j);
            self.c_buf.push_back(c_j);
            self.rs_buf.push_back(rs_j);
        }

        if close > 0.0 && close.is_finite() {
            self.prev_close = Some(close);
        }

        let ewma_vol = if self.ewma_seeded {
            (V4_ANNUALIZATION_HOURS * self.ewma_var.max(0.0)).sqrt()
        } else {
            0.0
        };

        if self.o_buf.len() < V4_YZ_WINDOW {
            return V4VolOutput {
                yz_vol: ewma_vol,
                ewma_vol,
                blended_vol: ewma_vol,
                p_vol_505: 0.5,
                ready: false,
            };
        }

        let n = V4_YZ_WINDOW as f64;
        let k_yz = 0.34 / (1.34 + (n + 1.0) / (n - 1.0));

        let mean_o = self.o_buf.iter().sum::<f64>() / n;
        let mean_c = self.c_buf.iter().sum::<f64>() / n;
        let var_o = self
            .o_buf
            .iter()
            .map(|&v| {
                let d = v - mean_o;
                d * d
            })
            .sum::<f64>()
            / (n - 1.0);
        let var_c = self
            .c_buf
            .iter()
            .map(|&v| {
                let d = v - mean_c;
                d * d
            })
            .sum::<f64>()
            / (n - 1.0);
        let var_rs = self.rs_buf.iter().sum::<f64>() / n;

        let var_yz = (var_o + k_yz * var_c + (1.0 - k_yz) * var_rs).max(0.0);
        let yz_vol = (V4_ANNUALIZATION_HOURS * var_yz).sqrt();
        let blended_vol = 0.65 * yz_vol + 0.35 * ewma_vol;

        if self.blend_hist.len() == V4_PVOL_WINDOW {
            self.blend_hist.pop_front();
        }
        self.blend_hist.push_back(blended_vol);

        let le_count = self
            .blend_hist
            .iter()
            .filter(|&&v| v <= blended_vol)
            .count();
        let p_vol_505 = (le_count as f64) / (self.blend_hist.len() as f64);

        V4VolOutput {
            yz_vol,
            ewma_vol,
            blended_vol,
            p_vol_505,
            ready: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vol_tracker_warmup_and_shock_percentile() {
        let mut vt = V4VolTracker::new();
        let mut price: f64 = 2000.0;
        for i in 0..100 {
            let delta = if i % 2 == 0 { 1.002 } else { 0.998 };
            let open = price;
            let close = price * delta;
            let high = open.max(close) * 1.001;
            let low = open.min(close) * 0.999;
            let out = vt.step(open, high, low, close);
            if i < 24 {
                assert!(!out.ready);
                assert!((out.p_vol_505 - 0.5).abs() < 1e-12);
            } else {
                assert!(out.ready);
                assert!(out.yz_vol.is_finite() && out.yz_vol > 0.0);
                assert!(out.ewma_vol.is_finite() && out.ewma_vol > 0.0);
                assert!((0.0..=1.0).contains(&out.p_vol_505));
            }
            price = close;
        }

        // Inject a sharp volatility spike -> percentile rank should jump near 1.0
        let spike = vt.step(price, price * 1.05, price * 0.92, price * 0.94);
        assert!(spike.ready);
        assert!(
            spike.p_vol_505 >= 0.95,
            "shock bar should sit at top percentile, got {}",
            spike.p_vol_505
        );
    }

    #[test]
    fn vol_tracker_handles_invalid_prices_without_nan() {
        let mut vt = V4VolTracker::new();
        for _ in 0..30 {
            let out = vt.step(0.0, -1.0, f64::NAN, 0.0);
            assert!(out.yz_vol.is_finite());
            assert!(out.ewma_vol.is_finite());
            assert!(out.blended_vol.is_finite());
            assert!(out.p_vol_505.is_finite());
        }
    }
}

```


---

# crates/engine/src/v4_sizing.rs

```rust
//! V4 Continuous Position Sizing & Economic Edge Gating.
//!
//! Eliminates all V3 discontinuities (`$100/$1k/$10k/$50k` equity cliffs, `vol_mult` kink,
//! `dd_ratio >= 0.10` peak erasure) by combining:
//! 1. Continuous Volatility Targeting ($\sigma_{target} = 0.185$)
//! 2. Bayesian-Shrunk Fractional Kelly ($\alpha_0 = 18, \beta_0 = 22, b_0 = 1.60, \lambda_K = 0.35, n_{shrink} = 40$, min position $5\%$)
//! 3. Smooth exponential Drawdown Heat-Decay $m_{dd}(DD_t) = \max(0.25, \exp(-8 \cdot DD_t))$
//! 4. Direct integration with `crate::economics::required_target_bps`.

use serde::{Deserialize, Serialize};

use crate::economics::{required_target_bps, RequiredTargetInput, RoundTripCostInput};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4SizingConfig {
    pub target_vol: f64,
    pub vol_duty_scale: f64,
    pub vol_mult_min: f64,
    pub vol_mult_max: f64,
    pub kelly_alpha_0: f64,
    pub kelly_beta_0: f64,
    pub kelly_b_0: f64,
    pub kelly_fraction: f64,
    pub kelly_payoff_shrink_n: f64,
    pub kelly_ref_sl: f64,
    pub dd_heat_k: f64,
    pub dd_heat_floor: f64,
    pub max_position_pct: f64,
    pub min_position_pct: f64,
    pub mr_size_scale: f64,
    pub min_order_usd: f64,
    pub entry_quote_cost_bps: f64,
    pub exit_cost_margin_bps: f64,
    pub cost_safety_mult: f64,
    pub min_net_profit_bps: f64,
    pub approvals_done: bool,
}

impl Default for V4SizingConfig {
    fn default() -> Self {
        Self {
            target_vol: 0.185,
            vol_duty_scale: 3.0,
            vol_mult_min: 0.40,
            vol_mult_max: 1.25,
            kelly_alpha_0: 18.0,
            kelly_beta_0: 22.0,
            kelly_b_0: 1.60,
            kelly_fraction: 0.35,
            kelly_payoff_shrink_n: 40.0,
            kelly_ref_sl: 0.035,
            dd_heat_k: 8.0,
            dd_heat_floor: 0.25,
            max_position_pct: 0.90,
            min_position_pct: 0.05,
            mr_size_scale: 0.60,
            min_order_usd: 10.0,
            entry_quote_cost_bps: 5.0,
            exit_cost_margin_bps: 10.0,
            cost_safety_mult: 1.5,
            min_net_profit_bps: 30.0,
            approvals_done: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4KellyStats {
    pub wins: u32,
    pub losses: u32,
    pub sum_win_ret: f64,
    pub sum_loss_ret: f64,
}

impl V4KellyStats {
    pub fn record_trade(&mut self, net_ret_ratio: f64) {
        if !net_ret_ratio.is_finite() {
            return;
        }
        if net_ret_ratio > 0.0 {
            self.wins = self.wins.saturating_add(1);
            self.sum_win_ret += net_ret_ratio;
        } else {
            self.losses = self.losses.saturating_add(1);
            self.sum_loss_ret += (-net_ret_ratio).max(1e-6);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct V4SizingInput {
    pub equity_usd: f64,
    pub peak_equity_usd: f64,
    pub blended_vol: f64,
    pub gas_usd_per_leg: f64,
    pub planned_target_bps: f64,
    pub is_range_mr: bool,
    pub kelly: V4KellyStats,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4SizingOutput {
    pub target_vol_pct: f64,
    pub kelly_fraction: f64,
    pub vol_target_mult: f64,
    pub kelly_mult: f64,
    pub dd_heat_mult: f64,
    pub peak_equity_usd: f64,
    pub drawdown_pct: f64,
    pub final_size_pct: f64,
    pub notional_usd: f64,
    pub required_target_bps: f64,
    pub economically_valid: bool,
}

pub fn compute_v4_sizing(cfg: &V4SizingConfig, inp: &V4SizingInput) -> V4SizingOutput {
    let equity = if inp.equity_usd.is_finite() && inp.equity_usd > 0.0 {
        inp.equity_usd
    } else {
        0.0
    };
    // True HWM: never resets downward
    let peak = if inp.peak_equity_usd.is_finite() && inp.peak_equity_usd > 0.0 {
        inp.peak_equity_usd.max(equity)
    } else {
        equity
    };
    let dd_ratio = if peak > 0.0 {
        ((peak - equity) / peak).max(0.0)
    } else {
        0.0
    };

    let vol_eff = if inp.blended_vol.is_finite() {
        inp.blended_vol.max(0.12)
    } else {
        0.60
    };
    let vol_target_mult = ((cfg.target_vol * cfg.vol_duty_scale) / vol_eff)
        .clamp(cfg.vol_mult_min, cfg.vol_mult_max);

    let w = inp.kelly.wins as f64;
    let l = inp.kelly.losses as f64;
    let n_trades = w + l;
    let p_post = (cfg.kelly_alpha_0 + w) / (cfg.kelly_alpha_0 + cfg.kelly_beta_0 + n_trades);
    let b_obs = if inp.kelly.wins > 0 && inp.kelly.losses > 0 {
        let avg_win = inp.kelly.sum_win_ret / w;
        let avg_loss = (inp.kelly.sum_loss_ret / l).max(1e-6);
        (avg_win / avg_loss).clamp(0.5, 3.0)
    } else {
        cfg.kelly_b_0
    };
    let b_post = (cfg.kelly_payoff_shrink_n * cfg.kelly_b_0 + n_trades * b_obs)
        / (cfg.kelly_payoff_shrink_n + n_trades);
    let f_star_post = (p_post - (1.0 - p_post) / b_post.max(0.1)).max(0.0);
    let kelly_mult = ((cfg.kelly_fraction * f_star_post) / cfg.kelly_ref_sl.max(1e-4))
        .clamp(0.45, 1.30);

    let dd_heat_mult = (-cfg.dd_heat_k * dd_ratio)
        .exp()
        .clamp(cfg.dd_heat_floor, 1.0);

    let mut final_size_pct = (vol_target_mult * kelly_mult * dd_heat_mult).min(cfg.max_position_pct);
    if inp.is_range_mr {
        final_size_pct *= cfg.mr_size_scale;
    }
    final_size_pct = final_size_pct.clamp(cfg.min_position_pct, cfg.max_position_pct);

    let inputs_valid = inp.equity_usd.is_finite()
        && inp.equity_usd > 0.0
        && inp.peak_equity_usd.is_finite()
        && inp.peak_equity_usd >= 0.0
        && inp.gas_usd_per_leg.is_finite()
        && inp.gas_usd_per_leg >= 0.0
        && inp.planned_target_bps.is_finite();

    if !inputs_valid {
        return V4SizingOutput {
            target_vol_pct: cfg.target_vol * 100.0,
            kelly_fraction: cfg.kelly_fraction,
            vol_target_mult,
            kelly_mult,
            dd_heat_mult,
            peak_equity_usd: peak,
            drawdown_pct: dd_ratio * 100.0,
            final_size_pct: 0.0,
            notional_usd: 0.0,
            required_target_bps: f64::INFINITY,
            economically_valid: false,
        };
    }

    let notional_usd = equity * final_size_pct;
    let gas_leg = inp.gas_usd_per_leg;
    let req_bps = required_target_bps(RequiredTargetInput {
        cost: RoundTripCostInput {
            entry_quote_cost_bps: cfg.entry_quote_cost_bps,
            exit_cost_margin_bps: cfg.exit_cost_margin_bps,
            gas_usd_entry: gas_leg,
            gas_usd_exit: gas_leg,
            notional_usd,
            setup_gas_usd: None,
            setup_amortize_cycles: None,
            approvals_done: Some(cfg.approvals_done),
        },
        cost_safety_mult: cfg.cost_safety_mult,
        min_net_profit_bps: cfg.min_net_profit_bps,
    });

    let economically_valid = notional_usd >= cfg.min_order_usd
        && req_bps.is_finite()
        && inp.planned_target_bps >= req_bps;

    V4SizingOutput {
        target_vol_pct: cfg.target_vol * 100.0,
        kelly_fraction: cfg.kelly_fraction,
        vol_target_mult,
        kelly_mult,
        dd_heat_mult,
        peak_equity_usd: peak,
        drawdown_pct: dd_ratio * 100.0,
        final_size_pct,
        notional_usd,
        required_target_bps: req_bps,
        economically_valid,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizing_is_smooth_and_respects_economics_gate() {
        let cfg = V4SizingConfig::default();
        let base = V4SizingInput {
            equity_usd: 1_000.0,
            peak_equity_usd: 1_000.0,
            blended_vol: 0.54,
            gas_usd_per_leg: 0.008,
            planned_target_bps: 260.0,
            is_range_mr: false,
            kelly: V4KellyStats::default(),
        };
        let out_1000 = compute_v4_sizing(&cfg, &base);
        let out_1001 = compute_v4_sizing(
            &cfg,
            &V4SizingInput {
                equity_usd: 1_001.0,
                peak_equity_usd: 1_001.0,
                ..base
            },
        );
        assert!(out_1000.economically_valid);
        assert!((out_1000.final_size_pct - out_1001.final_size_pct).abs() < 1e-6);

        // Drawdown heat-decay reduces size smoothly without resetting peak
        let out_dd = compute_v4_sizing(
            &cfg,
            &V4SizingInput {
                equity_usd: 940.0,
                peak_equity_usd: 1_000.0,
                ..base
            },
        );
        assert_eq!(out_dd.peak_equity_usd, 1_000.0);
        assert!((out_dd.drawdown_pct - 6.0).abs() < 1e-9);
        // exp(-8 * 0.06) ≈ 0.6188 at 6% drawdown
        let expected_heat = (-8.0_f64 * 0.06).exp();
        assert!((out_dd.dd_heat_mult - expected_heat).abs() < 1e-6);
        assert!(out_dd.dd_heat_mult > 0.55 && out_dd.dd_heat_mult < 0.70);
        assert!(out_dd.final_size_pct < out_1000.final_size_pct);

        // Tiny account where gas kills edge fails economics gate cleanly
        let out_tiny = compute_v4_sizing(
            &cfg,
            &V4SizingInput {
                equity_usd: 5.0,
                peak_equity_usd: 5.0,
                gas_usd_per_leg: 0.50,
                ..base
            },
        );
        assert!(!out_tiny.economically_valid);
    }
}

```


---

# crates/engine/src/v4_portfolio.rs

```rust
//! V4 Multi-Pair Cross-Sectional Rotation & Volatility-Parity Portfolio Engine.
//!
//! Pure `f64`, zero external crates, O(N log N) per tick (N <= ~20 pairs):
//! - Cross-Sectional Relative Strength `RS = 0.25*(r14 + r30 + r63 + r126)` (legacy fallback
//!   `0.2*r7d + 0.3*r14d + 0.5*r30d` when `ret_63d == 0.0 && ret_126d == 0.0`).
//! - Mandatory Cash Shield eligibility: `close_1d > ema50_1d`, `rs > min_rs_threshold`,
//!   feed not stale, and `ann_vol_20d > 0`.
//! - Sector caps (default `Crypto=1`, `Tech=3`, `Other=1`), hysteresis buffer (`top_k + buffer_k`),
//!   inverse-volatility parity weights capped at `max_pair_weight`, portfolio vol-targeting
//!   (`portfolio_target_vol = 0.28`), smooth drawdown brake (`dd_brake_start = 15%`,
//!   `k = 3.0`, floor `0.40`), and adaptive `breadth_scale` (`breadth_full_threshold = 0.50`,
//!   `breadth_floor = 0.40`). `max_portfolio_dd = 25%` only emits a `PORTFOLIO_DD_LIMIT` alert;
//!   it never halts or forces cash.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use crate::v4_basket::{classify_asset_sector, AssetSector};
use crate::v4_regime::V4Regime;

/// Default sector slot caps used when a key is missing from `PortfolioConfig::sector_caps`.
pub fn default_sector_cap(sector: AssetSector) -> usize {
    match sector {
        AssetSector::Crypto => 1,
        AssetSector::Tech => 3,
        AssetSector::Other => 1,
    }
}

/// Default sector cap map: `Crypto => 1`, `Tech => 3`, `Other => 1`.
pub fn default_sector_caps() -> BTreeMap<AssetSector, usize> {
    let mut caps = BTreeMap::new();
    caps.insert(AssetSector::Crypto, default_sector_cap(AssetSector::Crypto));
    caps.insert(AssetSector::Tech, default_sector_cap(AssetSector::Tech));
    caps.insert(AssetSector::Other, default_sector_cap(AssetSector::Other));
    caps
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PairSnapshot {
    pub pair: String,
    pub network: String,
    /// Legacy fields kept for backward-compatible serialization/callers.
    pub r7d: f64,
    pub r14d: f64,
    pub r30d: f64,
    pub annualized_vol: f64,
    pub regime: V4Regime,
    pub regime_prob: f64,
    pub is_open: bool,
    pub current_notional_usd: f64,
    /// New multi-asset rotation fields.
    pub sector: AssetSector,
    pub close_1d: f64,
    pub ema50_1d: f64,
    pub ret_7d: f64,
    pub ret_14d: f64,
    pub ret_30d: f64,
    /// V4.2 4-timeframe momentum fields (serde default 0.0 keeps legacy payloads compatible).
    pub ret_63d: f64,
    pub ret_126d: f64,
    pub ann_vol_20d: f64,
    pub is_stale: bool,
}

impl Default for PairSnapshot {
    fn default() -> Self {
        Self {
            pair: String::new(),
            network: String::new(),
            r7d: 0.0,
            r14d: 0.0,
            r30d: 0.0,
            annualized_vol: 0.0,
            regime: V4Regime::TrendUp,
            regime_prob: 0.0,
            is_open: false,
            current_notional_usd: 0.0,
            sector: AssetSector::Other,
            close_1d: 0.0,
            ema50_1d: 0.0,
            ret_7d: 0.0,
            ret_14d: 0.0,
            ret_30d: 0.0,
            ret_63d: 0.0,
            ret_126d: 0.0,
            ann_vol_20d: 0.0,
            is_stale: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PortfolioConfig {
    pub top_k: usize,
    pub buffer_k: usize,
    pub rebalance_days: usize,
    pub min_rs_threshold: f64,
    pub max_pair_weight: f64,
    pub max_total_exposure: f64,
    pub portfolio_target_vol: f64,
    pub dd_brake_start: f64,
    pub dd_brake_k: f64,
    pub dd_brake_floor: f64,
    pub max_portfolio_dd: f64,
    /// V4.2 adaptive breadth scaling: breadth >= threshold ⇒ scale 1.0; below it scales down to
    /// `breadth_floor`.
    pub breadth_full_threshold: f64,
    pub breadth_floor: f64,
    /// V4.2 rebalance deadband: only rebalance a positive target weight when
    /// `|target - current| > min_weight_delta` (zero-target exits always execute).
    pub min_weight_delta: f64,
    /// Trường tương thích ngược (echo cấu hình API). V4.2 đã xóa hẳn tác động của
    /// `dd_budget_scale`; trường này không còn tham gia scale exposure.
    pub dd_halt_budget_frac: f64,
    pub sector_caps: BTreeMap<AssetSector, usize>,
}

impl Default for PortfolioConfig {
    fn default() -> Self {
        Self {
            top_k: 3,
            buffer_k: 2,
            rebalance_days: 14,
            min_rs_threshold: 0.0,
            max_pair_weight: 0.40,
            max_total_exposure: 0.95,
            portfolio_target_vol: 0.28,
            dd_brake_start: 0.15,
            dd_brake_k: 3.0,
            dd_brake_floor: 0.40,
            max_portfolio_dd: 0.25,
            breadth_full_threshold: 0.50,
            breadth_floor: 0.40,
            min_weight_delta: 0.05,
            dd_halt_budget_frac: 0.8,
            sector_caps: default_sector_caps(),
        }
    }
}

impl PortfolioConfig {
    /// Sector slot cap; missing key falls back to the built-in default (Crypto=1, Tech=3, Other=1).
    pub fn sector_cap(&self, sector: AssetSector) -> usize {
        self.sector_caps
            .get(&sector)
            .copied()
            .unwrap_or_else(|| default_sector_cap(sector))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairAllocation {
    pub pair: String,
    pub network: String,
    pub rank: usize,
    pub score: f64,
    pub relative_strength: f64,
    pub eligible: bool,
    pub selected: bool,
    pub target_weight: f64,
    pub target_notional_usd: f64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioAllocationPlan {
    pub portfolio_equity_usd: f64,
    pub portfolio_peak_equity_usd: f64,
    pub portfolio_dd: f64,
    pub portfolio_dd_halted: bool,
    pub total_target_exposure: f64,
    pub allocations: Vec<PairAllocation>,
    /// Volatility-target scaling factor in `[0.25, 1.0]`.
    #[serde(default)]
    pub vol_scale: f64,
    /// Drawdown-brake scaling factor in `[dd_brake_floor, 1.0]`.
    #[serde(default)]
    pub dd_scale: f64,
    /// Adaptive breadth scaling factor in `[breadth_floor, 1.0]`.
    #[serde(default)]
    pub breadth_scale: f64,
    /// Legacy field kept for backward-compatible serialization. V4.2 always sets this to `1.0`
    /// (the former `dd_budget_scale` penalty is removed).
    #[serde(default)]
    pub dd_budget_scale: f64,
    /// Residual USDC/USDT weight (`1 - total_target_exposure`).
    #[serde(default)]
    pub cash_weight: f64,
    /// Operational alerts such as `"PORTFOLIO_DD_LIMIT"`.
    #[serde(default)]
    pub alerts: Vec<String>,
}

fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

fn cfg_finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

/// Legacy-compatible entrypoint (no realized portfolio volatility supplied → `vol_scale = 1.0`).
pub fn compute_rotation_plan(
    snapshots: &[PairSnapshot],
    portfolio_equity: f64,
    portfolio_peak_equity: f64,
    cfg: &PortfolioConfig,
) -> PortfolioAllocationPlan {
    compute_rotation_plan_with_vol::<Option<f64>>(
        snapshots,
        portfolio_equity,
        portfolio_peak_equity,
        None,
        cfg,
    )
}

/// Full rotation plan with realized 20-day annualized portfolio volatility for vol-targeting.
///
/// `realized_portfolio_vol_20d` accepts either `f64` or `Option<f64>` (a non-finite / non-positive
/// value or `None` falls back to `vol_scale = 1.0`).
pub fn compute_rotation_plan_with_vol<V>(
    snapshots: &[PairSnapshot],
    portfolio_equity: f64,
    portfolio_peak_equity: f64,
    realized_portfolio_vol_20d: V,
    cfg: &PortfolioConfig,
) -> PortfolioAllocationPlan
where
    V: Into<Option<f64>>,
{
    let eq = finite_or(portfolio_equity, 0.0).max(0.0);
    let peak = finite_or(portfolio_peak_equity, eq).max(eq);
    let portfolio_dd = if peak > 0.0 {
        ((peak - eq) / peak).clamp(0.0, 1.0)
    } else {
        0.0
    };
    // V4.2: KHÔNG halt cứng về cash. `max_portfolio_dd` chỉ phát cảnh báo `PORTFOLIO_DD_LIMIT`;
    // exposure được thích nghi mượt bằng vol_scale × dd_scale × breadth_scale.
    let portfolio_dd_halted = false;
    let max_portfolio_dd = cfg_finite_or(cfg.max_portfolio_dd, 0.25).clamp(0.0, 1.0);
    let min_rs_threshold = cfg_finite_or(cfg.min_rs_threshold, 0.0);

    struct Scored<'a> {
        snap: &'a PairSnapshot,
        rs: f64,
        vol: f64,
        sector: AssetSector,
        eligible: bool,
        ineligible_reason: &'static str,
    }

    let mut items: Vec<Scored<'_>> = snapshots
        .iter()
        .map(|s| {
            // New fields win; fall back to legacy r7d/r14d/r30d only when all new fields are zero
            // and legacy fields carry data.
            let new_zero = s.ret_7d == 0.0 && s.ret_14d == 0.0 && s.ret_30d == 0.0;
            let legacy_nonzero = s.r7d != 0.0 || s.r14d != 0.0 || s.r30d != 0.0;
            let (r7, r14, r30) = if new_zero && legacy_nonzero {
                (
                    finite_or(s.r7d, 0.0),
                    finite_or(s.r14d, 0.0),
                    finite_or(s.r30d, 0.0),
                )
            } else {
                (
                    finite_or(s.ret_7d, 0.0),
                    finite_or(s.ret_14d, 0.0),
                    finite_or(s.ret_30d, 0.0),
                )
            };
            // V4.2 4-timeframe equally weighted RS; fall back to the legacy formula only when
            // legacy callers do not supply ret_63d / ret_126d.
            let r63 = finite_or(s.ret_63d, 0.0);
            let r126 = finite_or(s.ret_126d, 0.0);
            let rs = if s.ret_63d == 0.0 && s.ret_126d == 0.0 {
                0.2 * r7 + 0.3 * r14 + 0.5 * r30
            } else {
                0.25 * (r14 + r30 + r63 + r126)
            };

            let vol_new = finite_or(s.ann_vol_20d, 0.0);
            let vol_legacy = finite_or(s.annualized_vol, 0.0);
            let ann_vol = if vol_new > 0.0 {
                vol_new
            } else if vol_legacy > 0.0 {
                vol_legacy
            } else {
                0.0
            };

            let close = finite_or(s.close_1d, 0.0);
            let ema = finite_or(s.ema50_1d, 0.0);
            let trend_ok = close.is_finite() && ema.is_finite() && ema > 0.0 && close > ema;
            let vol_ok = ann_vol.is_finite() && ann_vol > 0.0;
            let rs_ok = rs.is_finite() && rs > min_rs_threshold;
            let not_stale = !s.is_stale;

            let (eligible, ineligible_reason) = if s.is_stale {
                (false, "STALE_DATA")
            } else if !trend_ok {
                (false, "CASH_SHIELD_BELOW_EMA50")
            } else if !vol_ok {
                (false, "INVALID_VOLATILITY")
            } else if !rs_ok {
                (false, "BELOW_RS_THRESHOLD")
            } else if not_stale {
                (true, "")
            } else {
                (false, "STALE_DATA")
            };

            let sector = s.sector;
            Scored {
                snap: s,
                rs,
                vol: ann_vol,
                sector,
                eligible,
                ineligible_reason,
            }
        })
        .collect();

    // Sort descending by RS; ties broken deterministically by pair name.
    items.sort_by(|a, b| {
        b.rs
            .partial_cmp(&a.rs)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.snap.pair.cmp(&b.snap.pair))
    });

    let max_keep_rank = cfg.top_k.saturating_add(cfg.buffer_k);
    let mut selected_flags = vec![false; items.len()];
    let mut reasons = vec![String::new(); items.len()];
    for (idx, item) in items.iter().enumerate() {
        if !item.eligible {
            reasons[idx] = item.ineligible_reason.to_string();
        }
    }
    let mut sector_used: BTreeMap<AssetSector, usize> = BTreeMap::new();
    let mut selected_count = 0usize;

    // Pass 1: keep existing positions within hysteresis buffer, respecting sector caps.
    for (idx, item) in items.iter().enumerate() {
        let rank = idx + 1;
        if !item.eligible || !item.snap.is_open {
            continue;
        }
        if rank > max_keep_rank || selected_count >= cfg.top_k {
            continue;
        }
        let cap = cfg.sector_cap(item.sector);
        let used = sector_used.get(&item.sector).copied().unwrap_or(0);
        if used >= cap {
            continue;
        }
        selected_flags[idx] = true;
        selected_count += 1;
        *sector_used.entry(item.sector).or_insert(0) += 1;
        reasons[idx] = "KEEP_HYSTERESIS_BUFFER".to_string();
    }

    // Pass 2: fill remaining top-K slots by RS subject to sector caps.
    for (idx, item) in items.iter().enumerate() {
        if selected_flags[idx] || !item.eligible {
            continue;
        }
        if selected_count >= cfg.top_k {
            reasons[idx] = "OUT_OF_TOP_K".to_string();
            continue;
        }
        let cap = cfg.sector_cap(item.sector);
        let used = sector_used.get(&item.sector).copied().unwrap_or(0);
        if used >= cap {
            reasons[idx] = "SECTOR_CAP_REACHED".to_string();
            continue;
        }
        selected_flags[idx] = true;
        selected_count += 1;
        *sector_used.entry(item.sector).or_insert(0) += 1;
        reasons[idx] = "SELECTED_TOP_K".to_string();
    }

    // Inverse-volatility parity weights across selected pairs:
    // normalize 1/max(vol, 0.08) to sum 1, then cap each at max_pair_weight.
    let mut raw_weights = vec![0.0; items.len()];
    let mut inv_vol_sum = 0.0;
    for (idx, item) in items.iter().enumerate() {
        if selected_flags[idx] {
            let vol = item.vol.max(0.08);
            let inv = 1.0 / vol;
            raw_weights[idx] = inv;
            inv_vol_sum += inv;
        }
    }

    let max_w = cfg_finite_or(cfg.max_pair_weight, 0.40).clamp(0.0, 1.0);
    let max_tot = cfg_finite_or(cfg.max_total_exposure, 0.95).clamp(0.0, 1.0);
    let target_vol = {
        let v = cfg_finite_or(cfg.portfolio_target_vol, 0.28);
        if v > 0.0 {
            v
        } else {
            0.28
        }
    };
    let vol_scale = match realized_portfolio_vol_20d.into() {
        Some(v) if v.is_finite() && v > 0.0 => (target_vol / v).clamp(0.30, 1.0),
        _ => 1.0,
    };
    let dd_brake_start = cfg_finite_or(cfg.dd_brake_start, 0.15).clamp(0.0, 1.0);
    let dd_brake_k = cfg_finite_or(cfg.dd_brake_k, 3.0).max(0.0);
    let dd_brake_floor = cfg_finite_or(cfg.dd_brake_floor, 0.40).clamp(0.0, 1.0);
    let dd_scale = if portfolio_dd <= dd_brake_start {
        1.0
    } else {
        (1.0 - dd_brake_k * (portfolio_dd - dd_brake_start)).max(dd_brake_floor)
    };
    let dd_scale = dd_scale.clamp(dd_brake_floor.min(1.0), 1.0);

    // V4.2 adaptive breadth scaling: market-wide participation of eligible assets.
    let total_assets = items.len().max(1) as f64;
    let eligible_count = items.iter().filter(|it| it.eligible).count() as f64;
    let breadth = eligible_count / total_assets;
    let breadth_full_threshold = cfg_finite_or(cfg.breadth_full_threshold, 0.50);
    let breadth_floor = cfg_finite_or(cfg.breadth_floor, 0.40).clamp(0.0, 1.0);
    let breadth_scale = (breadth / breadth_full_threshold.max(1e-6))
        .clamp(breadth_floor, 1.0);

    // V4.2: single exposure formula — NO dd_budget_scale coefficient.
    let total_scale = max_tot.min(vol_scale * dd_scale * breadth_scale);
    let dd_budget_scale = 1.0;

    let mut weights = vec![0.0; items.len()];
    if inv_vol_sum > 0.0 {
        for (idx, w_raw) in raw_weights.iter().enumerate() {
            if selected_flags[idx] {
                let base_w = (*w_raw / inv_vol_sum).min(max_w);
                weights[idx] = base_w * total_scale;
            }
        }
    }

    let total_target_exposure: f64 = weights.iter().sum();
    let cash_weight = (1.0 - total_target_exposure).clamp(0.0, 1.0);
    let mut alerts = Vec::new();
    if portfolio_dd >= max_portfolio_dd {
        // Cảnh báo hiển thị Dashboard; KHÔNG halt, KHÔNG zero target weights.
        alerts.push("PORTFOLIO_DD_LIMIT".to_string());
    }

    let allocations = items
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            let w = weights[idx];
            let target_notional_usd = eq * w;
            PairAllocation {
                pair: item.snap.pair.clone(),
                network: item.snap.network.clone(),
                rank: idx + 1,
                score: if item.rs.is_finite() { item.rs } else { 0.0 },
                relative_strength: item.rs,
                eligible: item.eligible,
                selected: selected_flags[idx],
                target_weight: w,
                target_notional_usd,
                reason: reasons[idx].clone(),
            }
        })
        .collect();

    PortfolioAllocationPlan {
        portfolio_equity_usd: eq,
        portfolio_peak_equity_usd: peak,
        portfolio_dd,
        portfolio_dd_halted,
        total_target_exposure,
        allocations,
        vol_scale,
        dd_scale,
        breadth_scale,
        dd_budget_scale,
        cash_weight,
        alerts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(
        pair: &str,
        r7: f64,
        r14: f64,
        r30: f64,
        vol: f64,
        regime: V4Regime,
        open: bool,
    ) -> PairSnapshot {
        let sector = classify_asset_sector(pair);
        let (close_1d, ema50_1d) = match regime {
            V4Regime::BearShield | V4Regime::VolExpansion => (80.0, 100.0),
            _ => (120.0, 100.0),
        };
        PairSnapshot {
            pair: pair.to_string(),
            network: "Arbitrum One".to_string(),
            r7d: r7,
            r14d: r14,
            r30d: r30,
            annualized_vol: vol,
            regime,
            regime_prob: 0.80,
            is_open: open,
            current_notional_usd: if open { 300.0 } else { 0.0 },
            sector,
            close_1d,
            ema50_1d,
            ret_7d: r7,
            ret_14d: r14,
            ret_30d: r30,
            ret_63d: 0.0,
            ret_126d: 0.0,
            ann_vol_20d: vol,
            is_stale: false,
        }
    }

    fn snap_eligible(
        pair: &str,
        r7: f64,
        r14: f64,
        r30: f64,
        vol: f64,
        open: bool,
    ) -> PairSnapshot {
        snap(pair, r7, r14, r30, vol, V4Regime::TrendUp, open)
    }

    #[test]
    fn rotation_ranks_and_caps_inverse_vol_parity() {
        let snaps = vec![
            snap("ETH-USDT", 0.05, 0.08, 0.12, 0.40, V4Regime::TrendUp, false),
            snap("BTC-USDT", 0.04, 0.07, 0.10, 0.25, V4Regime::TrendUp, false),
            snap("SOL-USDT", 0.09, 0.14, 0.22, 0.70, V4Regime::TrendUp, false),
            snap("ARB-USDT", 0.01, 0.02, 0.03, 0.50, V4Regime::RangeMr, false),
            snap("LINK-USDT", -0.05, -0.08, -0.10, 0.55, V4Regime::BearShield, false),
        ];
        // This legacy test checks ranking/inverse-vol capping with 3 selected crypto pairs:
        // raise the crypto sector cap explicitly to isolate the weight logic.
        let mut cfg = PortfolioConfig::default();
        cfg.sector_caps.insert(AssetSector::Crypto, 3);
        let plan = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &cfg);
        assert!(!plan.portfolio_dd_halted);
        assert!(plan.total_target_exposure <= 0.95 + 1e-9);
        let selected: Vec<_> = plan.allocations.iter().filter(|a| a.selected).collect();
        assert_eq!(selected.len(), 3);
        for a in &plan.allocations {
            assert!(
                a.target_weight <= 0.40 + 1e-9,
                "pair {} exceeded 40% cap: {}",
                a.pair,
                a.target_weight
            );
        }
        let link = plan.allocations.iter().find(|a| a.pair == "LINK-USDT").unwrap();
        assert!(!link.eligible);
        assert_eq!(link.target_weight, 0.0);
        assert_eq!(link.reason, "CASH_SHIELD_BELOW_EMA50");
        // Stablecoin remainder is tracked explicitly.
        assert!((plan.cash_weight - (1.0 - plan.total_target_exposure)).abs() < 1e-12);
    }

    #[test]
    fn hysteresis_keeps_open_pair_within_buffer() {
        let snaps = vec![
            snap("BTC-USDT", 0.08, 0.10, 0.15, 0.25, V4Regime::TrendUp, false),
            snap("SOL-USDT", 0.07, 0.09, 0.14, 0.45, V4Regime::TrendUp, false),
            snap("ARB-USDT", 0.05, 0.06, 0.10, 0.40, V4Regime::TrendUp, false),
            snap("ETH-USDT", 0.04, 0.05, 0.08, 0.38, V4Regime::TrendUp, true), // rank 4 <= 3 + 2
        ];
        let plan = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &PortfolioConfig::default());
        let eth = plan.allocations.iter().find(|a| a.pair == "ETH-USDT").unwrap();
        assert!(eth.selected, "open ETH within buffer should stay selected");
        assert_eq!(eth.reason, "KEEP_HYSTERESIS_BUFFER");
    }

    #[test]
    fn portfolio_dd_limit_emits_alert_without_halting_or_zeroing_weights() {
        let snaps = vec![
            snap("BTC-USDT", 0.08, 0.10, 0.15, 0.25, V4Regime::TrendUp, false),
            snap("ETH-USDT", 0.05, 0.06, 0.09, 0.35, V4Regime::TrendUp, false),
        ];
        // New default max_portfolio_dd = 25%: DD 26% emits an alert but V4.2 never halts.
        let plan = compute_rotation_plan(&snaps, 740.0, 1_000.0, &PortfolioConfig::default());
        assert!(!plan.portfolio_dd_halted, "V4.2 must never hard-halt the portfolio");
        assert!(plan.alerts.iter().any(|a| a == "PORTFOLIO_DD_LIMIT"));
        assert!(plan.total_target_exposure > 0.0, "DD limit must not force 100% cash");
        assert!(plan.allocations.iter().any(|a| a.selected && a.target_weight > 0.0));
        assert!(plan.allocations.iter().all(|a| a.reason != "PORTFOLIO_DD_LIMIT"));
        assert!((plan.dd_budget_scale - 1.0).abs() < 1e-12, "dd_budget_scale must be inert (1.0)");
        assert!(plan.allocations.iter().any(|a| a.target_notional_usd > 0.0));

        // Below 25% DD: no alert.
        let calm = compute_rotation_plan(&snaps, 800.0, 1_000.0, &PortfolioConfig::default());
        assert!(!calm.portfolio_dd_halted);
        assert!(!calm.alerts.iter().any(|a| a == "PORTFOLIO_DD_LIMIT"));
    }

    #[test]
    fn test_sector_caps_enforced() {
        // 3 Crypto top RS, but default crypto_max_slots = 1; remaining slots go to eligible Tech.
        let snaps = vec![
            snap_eligible("SOL-USDT", 0.12, 0.20, 0.35, 0.70, false),
            snap_eligible("BTC-USDT", 0.08, 0.12, 0.18, 0.30, false),
            snap_eligible("ETH-USDT", 0.06, 0.10, 0.14, 0.45, false),
            snap_eligible("NVDA", 0.03, 0.05, 0.08, 0.35, false),
            snap_eligible("MSFT", 0.02, 0.04, 0.06, 0.22, false),
            snap_eligible("AAPL", 0.01, 0.03, 0.05, 0.25, false),
        ];
        let plan = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &PortfolioConfig::default());
        let selected: Vec<_> = plan.allocations.iter().filter(|a| a.selected).collect();
        assert_eq!(selected.len(), 3, "plan must fill all top_k slots");
        let crypto_selected = selected
            .iter()
            .filter(|a| classify_asset_sector(&a.pair) == AssetSector::Crypto)
            .count();
        let tech_selected = selected
            .iter()
            .filter(|a| classify_asset_sector(&a.pair) == AssetSector::Tech)
            .count();
        assert_eq!(crypto_selected, 1, "crypto sector cap must allow at most 1");
        assert_eq!(tech_selected, 2, "remaining slots must be filled by eligible Tech");
        let sol = plan.allocations.iter().find(|a| a.pair == "SOL-USDT").unwrap();
        assert!(sol.selected, "highest-RS crypto must win the single crypto slot");
        for pair in ["BTC-USDT", "ETH-USDT"] {
            let a = plan.allocations.iter().find(|a| a.pair == pair).unwrap();
            assert!(!a.selected);
            assert!(a.eligible, "eligible but blocked by sector cap");
            assert_eq!(a.reason, "SECTOR_CAP_REACHED");
        }
    }

    #[test]
    fn test_cash_shield_all_cash() {
        let pairs = [
            "BTC-USDT", "ETH-USDT", "SOL-USDT", "NVDA", "GOOGL", "AAPL", "MSFT", "META",
            "AMZN", "AMD", "TSLA",
        ];
        let snaps: Vec<PairSnapshot> = pairs
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut s = snap_eligible(p, 0.05, 0.08, 0.12, 0.35, false);
                if i == 0 {
                    // Above EMA50 and positive RS but stale feed -> ineligible.
                    s.is_stale = true;
                    s.close_1d = 130.0;
                } else if i < 6 {
                    // Positive RS but below EMA50 -> Cash Shield.
                    s.close_1d = 90.0;
                    s.ema50_1d = 100.0;
                } else {
                    // Above EMA50 but negative RS -> min_rs_threshold filter.
                    s.ret_7d = -0.05;
                    s.ret_14d = -0.08;
                    s.ret_30d = -0.10;
                    s.r7d = -0.05;
                    s.r14d = -0.08;
                    s.r30d = -0.10;
                }
                s
            })
            .collect();
        let plan = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &PortfolioConfig::default());
        assert_eq!(plan.allocations.iter().filter(|a| a.selected).count(), 0);
        assert_eq!(plan.total_target_exposure, 0.0);
        assert!((plan.cash_weight - 1.0).abs() < 1e-12);
        assert!(plan.allocations.iter().all(|a| a.target_weight == 0.0 && a.target_notional_usd == 0.0));
        assert_eq!(
            plan.allocations.iter().find(|a| a.pair == "BTC-USDT").unwrap().reason,
            "STALE_DATA"
        );
    }

    #[test]
    fn test_hysteresis_buffer_reduces_churn() {
        // Four eligible Tech names (tech cap = 3). Held pair drops to rank 4 (<= top_k + buffer).
        let snaps = vec![
            snap_eligible("NVDA", 0.10, 0.15, 0.25, 0.35, false),
            snap_eligible("MSFT", 0.08, 0.12, 0.20, 0.25, false),
            snap_eligible("AAPL", 0.06, 0.10, 0.16, 0.28, false),
            snap_eligible("GOOGL", 0.04, 0.07, 0.11, 0.30, true),
        ];
        let plan = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &PortfolioConfig::default());
        let held = plan.allocations.iter().find(|a| a.pair == "GOOGL").unwrap();
        assert_eq!(held.rank, 4);
        assert!(held.selected, "rank-4 open position inside top_k+buffer must be kept");
        assert_eq!(held.reason, "KEEP_HYSTERESIS_BUFFER");
        assert_eq!(plan.allocations.iter().filter(|a| a.selected).count(), 3);

        // Without the open flag, rank 4 is not selected (same portfolio rebalances to top-3).
        let mut snaps_no_open = snaps.clone();
        for s in &mut snaps_no_open {
            s.is_open = false;
        }
        let plan2 = compute_rotation_plan(&snaps_no_open, 1_000.0, 1_000.0, &PortfolioConfig::default());
        let googl2 = plan2.allocations.iter().find(|a| a.pair == "GOOGL").unwrap();
        assert!(!googl2.selected);
    }

    #[test]
    fn test_dd_brake_scaling() {
        let snaps = vec![
            snap_eligible("NVDA", 0.10, 0.15, 0.25, 0.35, false),
            snap_eligible("MSFT", 0.08, 0.12, 0.20, 0.25, false),
        ];
        // current_dd = 0.20 => dd_scale = 1 - 3*(0.20 - 0.15) = 0.85 (k = 3.0).
        let plan = compute_rotation_plan(&snaps, 800.0, 1_000.0, &PortfolioConfig::default());
        assert!((plan.portfolio_dd - 0.20).abs() < 1e-12);
        assert!((plan.dd_scale - 0.85).abs() < 1e-12, "dd_scale={}", plan.dd_scale);
        assert!(!plan.portfolio_dd_halted);

        // At dd <= dd_brake_start, dd_scale = 1.0.
        let plan_ok = compute_rotation_plan(&snaps, 860.0, 1_000.0, &PortfolioConfig::default());
        assert!((plan_ok.portfolio_dd - 0.14).abs() < 1e-12);
        assert!((plan_ok.dd_scale - 1.0).abs() < 1e-12);

        // Deep drawdown never goes below dd_brake_floor = 0.40, and never halts to cash.
        let plan_deep = compute_rotation_plan(&snaps, 500.0, 1_000.0, &PortfolioConfig::default());
        assert!((plan_deep.portfolio_dd - 0.50).abs() < 1e-12);
        assert!((plan_deep.dd_scale - 0.40).abs() < 1e-12, "dd_scale={}", plan_deep.dd_scale);
        assert!(plan_deep.dd_scale >= 0.40 - 1e-12);
        assert!(!plan_deep.portfolio_dd_halted);
        assert!(plan_deep.total_target_exposure > 0.0);
    }

    #[test]
    fn vol_target_scales_exposure_and_respects_bounds() {
        let snaps = vec![
            snap_eligible("NVDA", 0.10, 0.15, 0.25, 0.35, false),
            snap_eligible("MSFT", 0.08, 0.12, 0.20, 0.25, false),
        ];
        // σ_port = 0.44 => vol_scale = 0.28 / 0.44 = 0.63636...
        let plan = compute_rotation_plan_with_vol(&snaps, 1_000.0, 1_000.0, Some(0.44), &PortfolioConfig::default());
        assert!((plan.vol_scale - 0.28 / 0.44).abs() < 1e-12, "vol_scale={}", plan.vol_scale);
        let base = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &PortfolioConfig::default());
        // Base uses total_scale = min(0.95, 1.0*1.0*1.0) = 0.95; with vol_scale applied it scales.
        let unscaled_sum = base.total_target_exposure / 0.95;
        assert!((plan.total_target_exposure - unscaled_sum * (0.28 / 0.44)).abs() < 1e-9);

        // Very high realized vol clamps vol_scale at 0.30; f64 arg also accepted.
        let plan_hi = compute_rotation_plan_with_vol(&snaps, 1_000.0, 1_000.0, 10.0, &PortfolioConfig::default());
        assert!((plan_hi.vol_scale - 0.30).abs() < 1e-12);

        // Very low realized vol caps vol_scale at 1.0 (never leveraged).
        let plan_lo = compute_rotation_plan_with_vol(&snaps, 1_000.0, 1_000.0, Some(0.01), &PortfolioConfig::default());
        assert!((plan_lo.vol_scale - 1.0).abs() < 1e-12);
    }

    #[test]
    fn breadth_scale_tracks_eligible_participation_and_clamps_to_floor() {
        // 5 assets, only 1 eligible => breadth = 0.20 => 0.20/0.50 = 0.40 floor.
        let weak = vec![
            snap_eligible("BTC-USDT", 0.05, 0.08, 0.12, 0.30, false),
            snap("ETH-USDT", -0.05, -0.08, -0.12, 0.30, V4Regime::BearShield, false),
            snap("SOL-USDT", -0.04, -0.06, -0.10, 0.50, V4Regime::BearShield, false),
            snap("NVDA", -0.03, -0.05, -0.09, 0.35, V4Regime::BearShield, false),
            snap("MSFT", -0.02, -0.04, -0.07, 0.25, V4Regime::BearShield, false),
        ];
        let plan_weak = compute_rotation_plan(&weak, 1_000.0, 1_000.0, &PortfolioConfig::default());
        assert!((plan_weak.breadth_scale - 0.40).abs() < 1e-12, "breadth_scale={}", plan_weak.breadth_scale);

        // 5 assets, 2 eligible => breadth = 0.40 => 0.40/0.50 = 0.80.
        let mut mid = weak.clone();
        mid[1] = snap_eligible("ETH-USDT", 0.04, 0.06, 0.09, 0.35, false);
        let plan_mid = compute_rotation_plan(&mid, 1_000.0, 1_000.0, &PortfolioConfig::default());
        assert!((plan_mid.breadth_scale - 0.80).abs() < 1e-12, "breadth_scale={}", plan_mid.breadth_scale);

        // 4 assets, 2 eligible => breadth = 0.50 => scale 1.0.
        let healthy = vec![
            snap_eligible("BTC-USDT", 0.05, 0.08, 0.12, 0.30, false),
            snap_eligible("NVDA", 0.06, 0.09, 0.14, 0.35, false),
            snap("ETH-USDT", -0.05, -0.08, -0.12, 0.30, V4Regime::BearShield, false),
            snap("MSFT", -0.04, -0.06, -0.10, 0.25, V4Regime::BearShield, false),
        ];
        let plan_healthy = compute_rotation_plan(&healthy, 1_000.0, 1_000.0, &PortfolioConfig::default());
        assert!((plan_healthy.breadth_scale - 1.0).abs() < 1e-12);

        // Exposure uses max_tot.min(vol_scale * dd_scale * breadth_scale): with max_pair_weight
        // lifted so weights fill the exposure budget, healthy = 0.95, mid = 0.80, weak = 0.40.
        let mut cfg = PortfolioConfig::default();
        cfg.max_pair_weight = 1.0;
        let plan_healthy_cfg = compute_rotation_plan(&healthy, 1_000.0, 1_000.0, &cfg);
        assert!((plan_healthy_cfg.total_target_exposure - 0.95).abs() < 1e-9);
        let plan_mid_cfg = compute_rotation_plan(&mid, 1_000.0, 1_000.0, &cfg);
        assert!((plan_mid_cfg.total_target_exposure - 0.80).abs() < 1e-9);
        let plan_weak_cfg = compute_rotation_plan(&weak, 1_000.0, 1_000.0, &cfg);
        assert!((plan_weak_cfg.total_target_exposure - 0.40).abs() < 1e-9);
    }

    #[test]
    fn rs_uses_four_timeframes_and_legacy_fallback() {
        // 4-timeframe RS = 0.25*(r14+r30+r63+r126).
        let mut a = snap_eligible("NVDA", 0.0, 0.10, 0.20, 0.30, false);
        a.ret_63d = 0.30;
        a.ret_126d = 0.40;
        let mut b = snap_eligible("MSFT", 0.0, 0.05, 0.10, 0.25, false);
        b.ret_63d = 0.15;
        b.ret_126d = 0.20;
        let plan = compute_rotation_plan(&[a, b], 1_000.0, 1_000.0, &PortfolioConfig::default());
        let nvda = plan.allocations.iter().find(|x| x.pair == "NVDA").unwrap();
        assert!((nvda.relative_strength - 0.25 * (0.10 + 0.20 + 0.30 + 0.40)).abs() < 1e-12);
        assert_eq!(nvda.rank, 1);

        // Legacy fallback when ret_63d == 0 && ret_126d == 0: 0.2*r7 + 0.3*r14 + 0.5*r30.
        let c = snap_eligible("NVDA", 0.10, 0.20, 0.30, 0.30, false);
        let plan_c = compute_rotation_plan(&[c], 1_000.0, 1_000.0, &PortfolioConfig::default());
        let nvda_c = &plan_c.allocations[0];
        assert!((nvda_c.relative_strength - (0.2 * 0.10 + 0.3 * 0.20 + 0.5 * 0.30)).abs() < 1e-12);
    }

    #[test]
    fn dd_limit_alerts_at_max_portfolio_dd_without_halting() {
        let snaps = vec![
            snap_eligible("NVDA", 0.10, 0.15, 0.25, 0.35, false),
            snap_eligible("MSFT", 0.08, 0.12, 0.20, 0.25, false),
        ];
        let cfg = PortfolioConfig::default();
        assert_eq!(cfg.rebalance_days, 14);
        assert!((cfg.portfolio_target_vol - 0.28).abs() < 1e-12);
        assert!((cfg.dd_brake_k - 3.0).abs() < 1e-12);
        assert!((cfg.dd_brake_floor - 0.40).abs() < 1e-12);
        assert!((cfg.breadth_full_threshold - 0.50).abs() < 1e-12);
        assert!((cfg.breadth_floor - 0.40).abs() < 1e-12);

        // dd = 0.20: dd_scale = 1 - 3*(0.20-0.15) = 0.85, no dd_budget_scale penalty.
        // breadth = 1.0 (2/2 eligible) => exposure = base * 0.85.
        let dd20 = compute_rotation_plan(&snaps, 800.0, 1_000.0, &cfg);
        assert!((dd20.dd_scale - 0.85).abs() < 1e-12);
        assert!((dd20.dd_budget_scale - 1.0).abs() < 1e-12);
        assert!(!dd20.portfolio_dd_halted);
        let base = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &cfg);
        // Per-pair cap applies before total_scale: base sum = 0.8 (2×0.40), scaled by 0.85/0.95.
        let expected = base.total_target_exposure / 0.95 * 0.85;
        assert!(
            (dd20.total_target_exposure - expected).abs() < 1e-9,
            "exposure {} vs expected {}",
            dd20.total_target_exposure,
            expected
        );

        // dd = 0.22 (< 25%): no alert, dd_scale = 1 - 3*(0.22-0.15) = 0.79.
        let dd22 = compute_rotation_plan(&snaps, 780.0, 1_000.0, &cfg);
        assert!(!dd22.portfolio_dd_halted);
        assert!((dd22.dd_scale - 0.79).abs() < 1e-12, "dd_scale={}", dd22.dd_scale);
        assert!(!dd22.alerts.iter().any(|a| a == "PORTFOLIO_DD_LIMIT"));

        // dd = 0.26 (>= 25%): alert emitted, portfolio still selected with positive weights.
        let mut open_snaps = snaps.clone();
        open_snaps[0].is_open = true;
        let alerted = compute_rotation_plan(&open_snaps, 740.0, 1_000.0, &cfg);
        assert!(!alerted.portfolio_dd_halted);
        assert!(alerted.alerts.iter().any(|a| a == "PORTFOLIO_DD_LIMIT"));
        assert!(alerted.total_target_exposure > 0.0);
        assert!(alerted.allocations.iter().any(|a| a.selected && a.target_weight > 0.0));
        assert!(alerted.allocations.iter().all(|a| a.target_weight > 0.0 || !a.eligible));

        // Custom tight max_portfolio_dd: alert triggers at max_portfolio_dd but never halts.
        let mut tight = PortfolioConfig::default();
        tight.max_portfolio_dd = 0.10;
        let tight_plan = compute_rotation_plan(&snaps, 890.0, 1_000.0, &tight);
        assert!(!tight_plan.portfolio_dd_halted);
        assert!(tight_plan.alerts.iter().any(|a| a == "PORTFOLIO_DD_LIMIT"));
        assert!(tight_plan.total_target_exposure > 0.0);
    }
}

```


---

# crates/engine/src/v4_basket.rs

```rust
//! Multi-Asset Basket Advisor & Preset Rổ Giao Dịch (Crypto + Tech).
//!
//! - Phân loại mã theo [`AssetSector`] (`Crypto` / `Tech` / `Other`) từ symbol hoặc cặp giao dịch.
//! - Preset cài sẵn (tuyệt đối không chứa `GLD`/`SLV`): `CRYPTO_TECH_CORE`, `CRYPTO_TECH_EXPANDED`,
//!   `CRYPTO_4H_TREND_ONLY`.
//! - [`evaluate_basket`] chấm điểm cấu trúc rổ (`optimal` / `warning` / `unbalanced`) và trả
//!   recommendations có `code` / `level` / `message` rõ ràng để API & UI hiển thị Advisor Banner.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Nhóm tài sản dùng cho sector caps và Advisor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AssetSector {
    Crypto,
    Tech,
    #[default]
    Other,
}

impl AssetSector {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Crypto => "crypto",
            Self::Tech => "tech",
            Self::Other => "other",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "crypto" => Some(Self::Crypto),
            "tech" => Some(Self::Tech),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

/// Danh sách mã cổ phiếu công nghệ (và tokenized stock tương ứng, ví dụ `NVDAX`).
pub const TECH_TICKERS: &[&str] = &[
    "NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA", "AVGO", "NFLX",
    "ORCL", "PLTR", "CRM", "TSM", "QCOM",
];

/// Các mã không được khuyến nghị (vàng/bạc) — luôn rơi vào `Other` dù có hậu tố quote.
const NON_RECOMMENDED_COMMODITY_TICKERS: &[&str] = &["GLD", "SLV"];

/// Mã pre-IPO tokenized (SpaceX, Anthropic) — người dùng có thể thêm thủ công nhưng mặc định là
/// nhóm thử nghiệm `Other`, không bị đếm nhầm thành Crypto.
const PRE_IPO_TICKERS: &[&str] = &["SPCX", "ANT"];

fn is_tech_base(base: &str) -> bool {
    if TECH_TICKERS.contains(&base) {
        return true;
    }
    // Tokenized stock trên Solana DEX: NVDAX, TSLAX, AAPLX, MSFTX, GOOGLX, AMZNX, METAX.
    if let Some(stripped) = base.strip_suffix('X') {
        if !stripped.is_empty() && TECH_TICKERS.contains(&stripped) {
            return true;
        }
    }
    false
}

fn is_commodity_base(base: &str) -> bool {
    if NON_RECOMMENDED_COMMODITY_TICKERS.contains(&base) {
        return true;
    }
    if let Some(stripped) = base.strip_suffix('X') {
        return !stripped.is_empty() && NON_RECOMMENDED_COMMODITY_TICKERS.contains(&stripped);
    }
    false
}

/// Phân loại symbol/cặp giao dịch thành `Crypto` / `Tech` / `Other`.
///
/// Nhận cả dạng trần (`NVDA`, `NVDAX`), dạng cặp (`BTC-USDT`, `NVDAX-USDT`, `SOL/USDC`) và cả
/// khóa có tiền tố network (`solana:NVDAX-USDT`).
pub fn classify_asset_sector(symbol_or_pair: &str) -> AssetSector {
    let raw = symbol_or_pair.trim();
    if raw.is_empty() {
        return AssetSector::Other;
    }
    // Bỏ tiền tố network nếu có (`solana:SOL-USDT`).
    let without_net = raw.rsplit(':').next().unwrap_or(raw).trim();
    if without_net.is_empty() {
        return AssetSector::Other;
    }
    let upper = without_net.to_ascii_uppercase().replace('/', "-");
    let (base, quote) = match upper.rsplit_once('-') {
        Some((b, q)) => (b, Some(q)),
        None => (upper.as_str(), None),
    };
    if is_tech_base(base) {
        return AssetSector::Tech;
    }
    if is_commodity_base(base) {
        return AssetSector::Other;
    }
    if PRE_IPO_TICKERS.contains(&base) {
        return AssetSector::Other;
    }
    if matches!(quote, Some("USDT") | Some("USDC") | Some("USD")) {
        return AssetSector::Crypto;
    }
    AssetSector::Other
}

/// Bộ đếm số mã theo từng nhóm.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BasketCounts {
    pub crypto: usize,
    pub tech: usize,
    pub other: usize,
    pub total: usize,
}

/// Một thông báo khuyến nghị có mã ổn định cho UI/tests (`code`), mức (`level`) và nội dung.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BasketRecommendation {
    pub code: String,
    pub level: String,
    pub message: String,
}

impl BasketRecommendation {
    fn new(code: &str, level: &str, message: impl Into<String>) -> Self {
        Self {
            code: code.to_string(),
            level: level.to_string(),
            message: message.into(),
        }
    }
}

/// Kết quả `POST /api/v4/portfolio/evaluate-basket`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BasketEvaluation {
    pub counts: BasketCounts,
    /// `"optimal" | "warning" | "unbalanced"`
    pub score: String,
    pub recommendations: Vec<BasketRecommendation>,
}

/// Đánh giá cấu trúc rổ cặp người dùng đang chọn theo bộ rule của Pair Selection Advisor.
pub fn evaluate_basket<S: AsRef<str>>(pairs: &[S]) -> BasketEvaluation {
    let mut counts = BasketCounts::default();
    for p in pairs {
        let s = p.as_ref().trim();
        if s.is_empty() {
            continue;
        }
        match classify_asset_sector(s) {
            AssetSector::Crypto => counts.crypto += 1,
            AssetSector::Tech => counts.tech += 1,
            AssetSector::Other => counts.other += 1,
        }
        counts.total += 1;
    }

    let mut recommendations: Vec<BasketRecommendation> = Vec::new();

    if counts.crypto > 4 {
        recommendations.push(BasketRecommendation::new(
            "TOO_MANY_CRYPTO",
            "warning",
            format!(
                "Bạn đang chọn {} mã Crypto. Crypto thường biến động rất đồng bộ (cùng tăng/cùng sập theo BTC), chọn nhiều altcoin không giúp đa dạng hóa mà tăng rủi ro và tải API. Khuyến nghị chỉ giữ 2–3 mã đại diện như BTC-USDT, ETH-USDT, SOL-USDT và đặt trần `crypto_max_slots = 1`.",
                counts.crypto
            ),
        ));
    }

    if counts.tech > 0 && counts.tech < 5 {
        recommendations.push(BasketRecommendation::new(
            "TOO_FEW_TECH",
            "warning",
            format!(
                "Nhóm công nghệ hiện chỉ có {} mã. Cổ phiếu công nghệ không phải lúc nào cũng chạy chung xu hướng như Crypto; nên chọn 6–8+ mã (ví dụ NVDA, GOOGL, AAPL, MSFT, META, AMZN, AMD, TSLA) để bot luôn có mã dẫn sóng để xoay vòng.",
                counts.tech
            ),
        ));
    }

    if counts.tech == 0 && counts.crypto >= 2 {
        recommendations.push(BasketRecommendation::new(
            "CRYPTO_ONLY",
            "info",
            "Rổ hiện chỉ có Crypto (tương quan nội bộ cao). Có thể thêm 6–8 mã cổ phiếu công nghệ để giảm phụ thuộc vào chu kỳ Crypto, hoặc chuyển sang preset `CRYPTO_4H_TREND_ONLY`.",
        ));
    }

    if counts.total > 20 {
        recommendations.push(BasketRecommendation::new(
            "BASKET_TOO_LARGE",
            "warning",
            format!(
                "Rổ {} mã sẽ tăng thời gian tải nến và dùng nhiều RAM trên Intel N6000 (4GB RAM). Khuyến nghị giữ 10–15 mã và luôn giữ `top_k = 3..4` để không pha loãng vốn.",
                counts.total
            ),
        ));
    }

    let balanced = (2..=3).contains(&counts.crypto) && counts.tech >= 6;
    if balanced {
        recommendations.push(BasketRecommendation::new(
            "BALANCED_BASKET",
            "optimal",
            "Cấu trúc rổ cân bằng: ít Crypto lõi (tránh đồng pha) kết hợp nhiều mã Tech phân hóa.",
        ));
    }

    let has_warning = recommendations.iter().any(|r| r.level == "warning");
    let score = if counts.total == 0 {
        "unbalanced"
    } else if has_warning {
        "warning"
    } else if balanced {
        "optimal"
    } else {
        "unbalanced"
    };

    BasketEvaluation {
        counts,
        score: score.to_string(),
        recommendations,
    }
}

pub const PRESET_CRYPTO_TECH_CORE: &str = "CRYPTO_TECH_CORE";
pub const PRESET_CRYPTO_TECH_EXPANDED: &str = "CRYPTO_TECH_EXPANDED";
pub const PRESET_CRYPTO_4H_TREND_ONLY: &str = "CRYPTO_4H_TREND_ONLY";

/// Preset rổ cặp cài sẵn trả về cho `GET /api/v4/portfolio/presets`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioPreset {
    pub id: String,
    pub name: String,
    pub pairs: Vec<String>,
    pub allocation_mode: String,
    pub strategy_preset: String,
    pub rebalance_days: usize,
    pub top_k: usize,
    pub buffer_k: usize,
    pub sector_caps: BTreeMap<AssetSector, usize>,
    pub portfolio_target_vol: f64,
    /// V4.2 rebalance deadband (default `0.05`).
    #[serde(default = "default_preset_min_weight_delta")]
    pub min_weight_delta: f64,
    pub summary: String,
    pub recommended: bool,
}

fn default_preset_min_weight_delta() -> f64 {
    0.05
}

fn sector_caps(crypto: usize, tech: usize, other: usize) -> BTreeMap<AssetSector, usize> {
    let mut caps = BTreeMap::new();
    caps.insert(AssetSector::Crypto, crypto);
    caps.insert(AssetSector::Tech, tech);
    caps.insert(AssetSector::Other, other);
    caps
}

fn pairs(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_string()).collect()
}

impl PortfolioPreset {
    /// Chuyển preset thành [`crate::v4_portfolio::PortfolioConfig`] để engine dùng trực tiếp.
    pub fn to_portfolio_config(&self) -> crate::v4_portfolio::PortfolioConfig {
        let mut cfg = crate::v4_portfolio::PortfolioConfig::default();
        cfg.top_k = self.top_k;
        cfg.buffer_k = self.buffer_k;
        cfg.rebalance_days = self.rebalance_days;
        cfg.portfolio_target_vol = self.portfolio_target_vol;
        cfg.min_weight_delta = self.min_weight_delta;
        cfg.sector_caps = self.sector_caps.clone();
        cfg
    }
}

/// Danh sách preset (mặc định khuyến nghị đứng đầu: `CRYPTO_TECH_CORE`).
/// Không preset nào chứa `GLD`/`SLV`.
pub fn portfolio_presets() -> Vec<PortfolioPreset> {
    let crypto_core = ["BTC-USDT", "ETH-USDT", "SOL-USDT"];
    let tech_core = [
        "NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA",
    ];
    let mut core_pairs: Vec<&str> = Vec::with_capacity(11);
    core_pairs.extend_from_slice(&crypto_core);
    core_pairs.extend_from_slice(&tech_core);

    let tech_expanded = [
        "NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA", "AVGO", "NFLX",
        "PLTR", "TSM",
    ];
    let mut expanded_pairs: Vec<&str> = Vec::with_capacity(15);
    expanded_pairs.extend_from_slice(&crypto_core);
    expanded_pairs.extend_from_slice(&tech_expanded);

    vec![
        PortfolioPreset {
            id: PRESET_CRYPTO_TECH_CORE.to_string(),
            name: "Khuyến nghị: 3 Crypto + 8 Tech".to_string(),
            pairs: pairs(&core_pairs),
            allocation_mode: "rotation".to_string(),
            strategy_preset: "ROTATION_1D".to_string(),
            rebalance_days: 14,
            top_k: 3,
            buffer_k: 2,
            sector_caps: sector_caps(1, 3, 1),
            portfolio_target_vol: 0.28,
            min_weight_delta: 0.05,
            summary: "3 Crypto lõi + 8 Tech phân hóa — tối ưu xoay vòng, tránh rủi ro đồng pha altcoin.".to_string(),
            recommended: true,
        },
        PortfolioPreset {
            id: PRESET_CRYPTO_TECH_EXPANDED.to_string(),
            name: "Mở rộng: 3 Crypto + 12 Tech".to_string(),
            pairs: pairs(&expanded_pairs),
            allocation_mode: "rotation".to_string(),
            strategy_preset: "ROTATION_1D".to_string(),
            rebalance_days: 7,
            top_k: 3,
            buffer_k: 2,
            sector_caps: sector_caps(1, 3, 1),
            portfolio_target_vol: 0.22,
            min_weight_delta: 0.05,
            summary: "3 Crypto lõi + 12 Tech phân hóa — mở rộng cơ hội xoay vòng khi người dùng muốn quét 15 mã.".to_string(),
            recommended: false,
        },
        PortfolioPreset {
            id: PRESET_CRYPTO_4H_TREND_ONLY.to_string(),
            name: "Chỉ Crypto (4H Trend)".to_string(),
            pairs: pairs(&crypto_core),
            allocation_mode: "equal_weight".to_string(),
            strategy_preset: "DONCHIAN_4H".to_string(),
            rebalance_days: 7,
            top_k: 3,
            buffer_k: 2,
            sector_caps: sector_caps(3, 0, 0),
            portfolio_target_vol: 0.22,
            min_weight_delta: 0.05,
            summary: "Chỉ 3 Crypto lõi với chiến lược Donchian 4H — không cần feed cổ phiếu.".to_string(),
            recommended: false,
        },
    ]
}

/// Preset mặc định khuyến nghị (`CRYPTO_TECH_CORE`).
pub fn default_portfolio_preset() -> PortfolioPreset {
    portfolio_presets()
        .into_iter()
        .find(|p| p.id == PRESET_CRYPTO_TECH_CORE)
        .expect("CRYPTO_TECH_CORE preset must exist")
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORE_CRYPTO: [&str; 3] = ["BTC-USDT", "ETH-USDT", "SOL-USDT"];
    const CORE_TECH: [&str; 8] = [
        "NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA",
    ];

    #[test]
    fn classify_asset_sector_handles_pairs_tickers_and_tokenized_stocks() {
        for p in ["BTC-USDT", "ETH-USDT", "SOL-USDT", "BNB-USDT", "XRP-USDC", "SUI-USD", "LINK/USDT"] {
            assert_eq!(classify_asset_sector(p), AssetSector::Crypto, "{p}");
        }
        for p in ["NVDA", "NVDAX-USDT", "TSLAX-USDT", "AAPLX-USDT", "GOOGLX-USDT", "AVGO", "TSM", "solana:MSFTX-USDT"] {
            assert_eq!(classify_asset_sector(p), AssetSector::Tech, "{p}");
        }
        for p in ["GLD", "SLV", "GLDX-USDT", "SLV-USDC", "SPCX", "SPCX-USDT", "ANT-USDT", "", "UNKNOWN"] {
            assert_eq!(classify_asset_sector(p), AssetSector::Other, "{p}");
        }
    }

    #[test]
    fn presets_have_no_gold_or_silver_and_core_is_default() {
        let presets = portfolio_presets();
        assert_eq!(presets.len(), 3);
        assert_eq!(presets[0].id, PRESET_CRYPTO_TECH_CORE);
        assert!(presets[0].recommended);
        assert_eq!(default_portfolio_preset().id, PRESET_CRYPTO_TECH_CORE);

        for preset in &presets {
            for p in &preset.pairs {
                let upper = p.to_ascii_uppercase();
                assert!(!upper.contains("GLD"), "{} contains GLD: {p}", preset.id);
                assert!(!upper.contains("SLV"), "{} contains SLV: {p}", preset.id);
                assert_ne!(classify_asset_sector(p), AssetSector::Other, "{} contains Other: {p}", preset.id);
            }
        }

        let core = &presets[0];
        assert_eq!(core.pairs.len(), 11);
        assert_eq!(core.allocation_mode, "rotation");
        assert_eq!(core.rebalance_days, 14);
        assert_eq!(core.top_k, 3);
        assert_eq!(core.buffer_k, 2);
        assert_eq!(core.sector_caps.get(&AssetSector::Crypto), Some(&1));
        assert_eq!(core.sector_caps.get(&AssetSector::Tech), Some(&3));
        assert_eq!(core.sector_caps.get(&AssetSector::Other), Some(&1));
        assert!((core.portfolio_target_vol - 0.28).abs() < 1e-12);
        assert!((core.min_weight_delta - 0.05).abs() < 1e-12);
        let core_cfg = core.to_portfolio_config();
        assert_eq!(core_cfg.rebalance_days, 14);
        assert!((core_cfg.portfolio_target_vol - 0.28).abs() < 1e-12);
        assert!((core_cfg.min_weight_delta - 0.05).abs() < 1e-12);
        assert_eq!(
            core.summary,
            "3 Crypto lõi + 8 Tech phân hóa — tối ưu xoay vòng, tránh rủi ro đồng pha altcoin."
        );

        let expanded = &presets[1];
        assert_eq!(expanded.id, PRESET_CRYPTO_TECH_EXPANDED);
        assert_eq!(expanded.pairs.len(), 15);
        assert_eq!(expanded.top_k, 3);
        assert_eq!(expanded.buffer_k, 2);
        assert_eq!(expanded.sector_caps.get(&AssetSector::Crypto), Some(&1));
        assert_eq!(expanded.sector_caps.get(&AssetSector::Tech), Some(&3));

        let trend = &presets[2];
        assert_eq!(trend.id, PRESET_CRYPTO_4H_TREND_ONLY);
        assert_eq!(trend.pairs, vec!["BTC-USDT", "ETH-USDT", "SOL-USDT"]);
        assert_eq!(trend.strategy_preset, "DONCHIAN_4H");

        // `sector_caps` phải serialize thành object JSON khóa snake_case.
        let json = serde_json::to_value(core).unwrap();
        assert_eq!(json["sectorCaps"]["crypto"], 1);
        assert_eq!(json["sectorCaps"]["tech"], 3);
        assert_eq!(json["sectorCaps"]["other"], 1);
    }

    #[test]
    fn test_basket_advisor_rules() {
        let mut balanced: Vec<String> = Vec::new();
        balanced.extend(CORE_CRYPTO.iter().map(|s| s.to_string()));
        balanced.extend(CORE_TECH.iter().map(|s| s.to_string()));
        let eval = evaluate_basket(&balanced);
        assert_eq!(eval.counts.crypto, 3);
        assert_eq!(eval.counts.tech, 8);
        assert_eq!(eval.counts.other, 0);
        assert_eq!(eval.counts.total, 11);
        assert_eq!(eval.score, "optimal");
        assert_eq!(eval.recommendations.len(), 1);
        assert_eq!(eval.recommendations[0].level, "optimal");
        assert_eq!(eval.recommendations[0].code, "BALANCED_BASKET");
        // Không có GLD/SLV trong preset hay khuyến nghị.
        for preset in portfolio_presets() {
            assert!(preset.pairs.iter().all(|p| !p.contains("GLD") && !p.contains("SLV")));
        }
        for rec in &eval.recommendations {
            assert!(!rec.message.contains("GLD") && !rec.message.contains("SLV"));
        }

        // 7 Crypto + 2 Tech -> đúng 2 cảnh báo warning (quá nhiều crypto + thiếu tech).
        let mut risky: Vec<String> = vec![
            "BTC-USDT", "ETH-USDT", "SOL-USDT", "BNB-USDT", "XRP-USDT", "LINK-USDT", "AVAX-USDT",
            "NVDA", "AAPL",
        ]
        .into_iter()
        .map(|s| s.to_string())
        .collect();
        let eval = evaluate_basket(&risky);
        assert_eq!(eval.counts.crypto, 7);
        assert_eq!(eval.counts.tech, 2);
        assert_eq!(eval.counts.total, 9);
        assert_eq!(eval.score, "warning");
        let warnings: Vec<_> = eval.recommendations.iter().filter(|r| r.level == "warning").collect();
        assert_eq!(warnings.len(), 2, "7 Crypto + 2 Tech must yield exactly 2 warnings");
        assert!(warnings.iter().any(|r| r.code == "TOO_MANY_CRYPTO"));
        assert!(warnings.iter().any(|r| r.code == "TOO_FEW_TECH"));

        // Crypto-only -> info, không phải optimal.
        let crypto_only: Vec<&str> = vec!["BTC-USDT", "ETH-USDT", "SOL-USDT"];
        let eval = evaluate_basket(&crypto_only);
        assert_eq!(eval.score, "unbalanced");
        assert!(eval.recommendations.iter().any(|r| r.code == "CRYPTO_ONLY" && r.level == "info"));
        assert!(eval.recommendations.iter().all(|r| r.level != "optimal"));

        // Rổ quá lớn (>20) -> warning dù có cấu trúc cân bằng.
        risky.clear();
        risky.extend(CORE_CRYPTO.iter().map(|s| s.to_string()));
        risky.extend(CORE_TECH.iter().map(|s| s.to_string()));
        for extra in ["AVGO", "NFLX", "PLTR", "TSM", "ORCL", "CRM", "QCOM", "NVDAX-USDT", "AAPLX-USDT", "GOOGLX-USDT"] {
            risky.push(extra.to_string());
        }
        assert_eq!(risky.len(), 21);
        let eval = evaluate_basket(&risky);
        assert_eq!(eval.counts.total, 21);
        assert_eq!(eval.score, "warning");
        assert!(eval.recommendations.iter().any(|r| r.code == "BASKET_TOO_LARGE"));

        // Empty -> unbalanced, không panic.
        let empty: Vec<String> = Vec::new();
        let eval = evaluate_basket(&empty);
        assert_eq!(eval.counts.total, 0);
        assert_eq!(eval.score, "unbalanced");
    }
}

```


---

# crates/engine/src/v4_rotation.rs

```rust
//! Pure 1D UTC Multi-Asset Rotation Backtest Engine (Crypto + Tech, Long-Only Spot).
//!
//! - Aligns daily UTC candles across symbols on a shared calendar grid, forward-filling weekends /
//!   market holidays while flagging `is_market_open` and `is_stale`.
//! - Computes causal indicators per day from closes up to that day only: EMA50, 7/14/30/63/126-day
//!   returns (graceful warmup from the first available close), and 20-day annualized volatility
//!   (`sqrt(365)`).
//! - Rebalances every `rebalance_days` (default 14) using [`crate::v4_portfolio::compute_rotation_plan_with_vol`]
//!   (Cash Shield, sector caps, hysteresis, inverse-vol parity, vol-targeting, DD brake,
//!   breadth scale), with a `min_weight_delta` deadband and a daily Cash Shield exit check between
//!   rebalance days. `max_portfolio_dd` only emits a `PORTFOLIO_DD_LIMIT` alert (no halt).
//! - Marks positions to market with buy-and-hold drift (weights drift with realized prices).
//! - Charges `cost_bps_per_side` (default 10 bps = 5 bps fee + 5 bps slippage) on each buy/sell leg.
//! - Reports portfolio metrics (`finalUsd`, `totalReturnPct`, `aprPct`, `maxDdPct`, `sharpe`,
//!   `tradesCount`, `rebalanceCount`), daily equity curve, and calendar-year UTC returns.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::v4_basket::{classify_asset_sector, AssetSector};
use crate::v4_features::CandleBar;
use crate::v4_portfolio::{compute_rotation_plan_with_vol, PairSnapshot, PortfolioConfig};
use crate::v4_regime::V4Regime;

pub const DAY_MS: i64 = 86_400_000;
pub const ROTATION_WARMUP_DAYS: usize = 55;
pub const ROTATION_DEFAULT_REBALANCE_DAYS: usize = 14;
pub const ROTATION_DEFAULT_COST_BPS_PER_SIDE: f64 = 10.0;
/// Legacy constant retained for backward-compatible imports; V4.2 removed DD-budget halting.
pub const DD_HALT_BUDGET_SCALE_EPS: f64 = 0.05;
/// Mốc ngày lịch cho lịch rebalance tuần: `(day_index - anchor) % rebalance_days == 0`.
/// 1970-01-01 là Thứ 5 ⇒ 0=Thứ 5, 1=Thứ 6, 2=Thứ 7, 3=Chủ nhật, 4=Thứ 2, 5=Thứ 3, 6=Thứ 4.
/// Chọn Thứ 4 (giữa tuần, ngày giao dịch của cả crypto lẫn chứng khoán Mỹ) — lịch cố định theo
/// ngày lịch nên kết quả không phụ thuộc thứ của ngày đầu cửa sổ dữ liệu, và không rơi vào cuối tuần.
pub const REBALANCE_ANCHOR_DAY: i64 = 6;

/// Daily UTC candle series for one symbol. Timestamps may be in seconds or milliseconds; both are
/// normalized to the UTC day start.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RotationSeries {
    pub symbol: String,
    pub candles: Vec<CandleBar>,
}

/// Shared calendar matrix: `[day][symbol]`.
#[derive(Debug, Clone, Default)]
pub struct AlignedDailyMatrix {
    pub symbols: Vec<String>,
    pub sectors: Vec<AssetSector>,
    /// UTC day-start timestamps in milliseconds.
    pub days_ms: Vec<i64>,
    /// Forward-filled close (`None` before the symbol's first candle).
    pub closes: Vec<Vec<Option<f64>>>,
    /// `true` when the symbol has a real candle on that UTC day (false on weekends/holidays).
    pub is_market_open: Vec<Vec<bool>>,
    /// `true` when the symbol has no fresh data: Crypto gap > 36h (>=2 daily bars),
    /// Tech/Other gap > 5 calendar days.
    pub is_stale: Vec<Vec<bool>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RotationBacktestConfig {
    pub initial_capital_usd: f64,
    pub warmup_days: usize,
    pub rebalance_days: usize,
    pub top_k: usize,
    pub buffer_k: usize,
    pub crypto_max_slots: usize,
    pub tech_max_slots: usize,
    pub other_max_slots: usize,
    pub min_rs_threshold: f64,
    pub max_pair_weight: f64,
    pub max_total_exposure: f64,
    pub portfolio_target_vol: f64,
    pub dd_brake_start: f64,
    pub dd_brake_k: f64,
    pub dd_brake_floor: f64,
    /// V4.2: threshold only emits a `PORTFOLIO_DD_LIMIT` alert; no halt / cash flatten.
    pub max_portfolio_dd: f64,
    /// V4.2 rebalance deadband: skip positive-target rebalances with `|target - current| <= delta`;
    /// zero-target exits always execute.
    #[serde(default = "default_min_weight_delta")]
    pub min_weight_delta: f64,
    /// Legacy field retained for API backward compatibility; no effect in V4.2.
    pub dd_halt_budget_frac: f64,
    /// Legacy field retained for API backward compatibility; V4.2 never halts / re-arms.
    pub dd_rearm_confirm_days: usize,
    /// Legacy field retained for API backward compatibility; V4.2 never halts / re-arms.
    pub dd_rearm_max_days: usize,
    pub cost_bps_per_side: f64,
}

fn default_min_weight_delta() -> f64 {
    0.05
}

impl Default for RotationBacktestConfig {
    fn default() -> Self {
        Self {
            initial_capital_usd: 1_000.0,
            warmup_days: ROTATION_WARMUP_DAYS,
            rebalance_days: ROTATION_DEFAULT_REBALANCE_DAYS,
            top_k: 3,
            buffer_k: 2,
            crypto_max_slots: 1,
            tech_max_slots: 3,
            other_max_slots: 1,
            min_rs_threshold: 0.0,
            max_pair_weight: 0.40,
            max_total_exposure: 0.95,
            portfolio_target_vol: 0.28,
            dd_brake_start: 0.15,
            dd_brake_k: 3.0,
            dd_brake_floor: 0.40,
            max_portfolio_dd: 0.25,
            min_weight_delta: default_min_weight_delta(),
            dd_halt_budget_frac: 0.8,
            dd_rearm_confirm_days: 7,
            dd_rearm_max_days: 365,
            cost_bps_per_side: ROTATION_DEFAULT_COST_BPS_PER_SIDE,
        }
    }
}

impl RotationBacktestConfig {
    /// Build the per-rebalance [`PortfolioConfig`] matching this backtest configuration.
    pub fn to_portfolio_config(&self) -> PortfolioConfig {
        let mut sector_caps = BTreeMap::new();
        sector_caps.insert(AssetSector::Crypto, self.crypto_max_slots);
        sector_caps.insert(AssetSector::Tech, self.tech_max_slots);
        sector_caps.insert(AssetSector::Other, self.other_max_slots);
        let defaults = PortfolioConfig::default();
        PortfolioConfig {
            top_k: self.top_k,
            buffer_k: self.buffer_k,
            rebalance_days: self.rebalance_days,
            min_rs_threshold: self.min_rs_threshold,
            max_pair_weight: self.max_pair_weight,
            max_total_exposure: self.max_total_exposure,
            portfolio_target_vol: self.portfolio_target_vol,
            dd_brake_start: self.dd_brake_start,
            dd_brake_k: self.dd_brake_k,
            dd_brake_floor: self.dd_brake_floor,
            max_portfolio_dd: self.max_portfolio_dd,
            breadth_full_threshold: defaults.breadth_full_threshold,
            breadth_floor: defaults.breadth_floor,
            min_weight_delta: self.min_weight_delta,
            dd_halt_budget_frac: self.dd_halt_budget_frac,
            sector_caps,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RotationBacktestMetrics {
    pub initial_usd: f64,
    pub final_usd: f64,
    pub total_return_pct: f64,
    /// Annualized return using a 365-day UTC calendar year.
    pub apr_pct: f64,
    pub max_dd_pct: f64,
    /// Daily equity-return Sharpe annualized with `sqrt(365)`.
    pub sharpe: f64,
    pub trades_count: usize,
    pub rebalance_count: usize,
    pub fees_paid_usd: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RotationEquityPoint {
    pub ts_ms: i64,
    pub equity_usd: f64,
    pub drawdown_pct: f64,
    pub cash_weight: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RotationTrade {
    pub ts_ms: i64,
    pub symbol: String,
    /// `"BUY"` | `"SELL"`
    pub side: String,
    pub notional_usd: f64,
    pub weight_delta: f64,
    pub cost_usd: f64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RotationBacktestResult {
    pub metrics: RotationBacktestMetrics,
    pub equity_curve: Vec<RotationEquityPoint>,
    /// Calendar-year UTC return percentages keyed by `"YYYY"` (e.g. `"2022": -19.3`).
    pub yearly_returns: BTreeMap<String, f64>,
    pub trades: Vec<RotationTrade>,
    /// Sự kiện vận hành (`YYYY-MM-DD PORTFOLIO_DD_LIMIT ...`).
    #[serde(default)]
    pub alerts: Vec<String>,
    pub notes: Vec<String>,
}

fn normalize_ts_ms(ts: i64) -> i64 {
    // Seconds since epoch for 1970..~5138 map below 1e11; milliseconds are ~1.6e12 today.
    if ts.abs() < 100_000_000_000 {
        ts.saturating_mul(1_000)
    } else {
        ts
    }
}

fn day_start_ms(ts_ms: i64) -> i64 {
    ts_ms.div_euclid(DAY_MS) * DAY_MS
}

fn utc_day_index(ts_ms: i64) -> i64 {
    ts_ms.div_euclid(DAY_MS)
}

/// Convert UTC days since 1970-01-01 to calendar year (Howard Hinnant civil-from-days).
fn utc_year_from_day(day: i64) -> i32 {
    let z = day + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    year as i32
}

/// Convert a UTC day-start timestamp (ms) to `"YYYY-MM-DD"` for readable alerts/notes.
fn utc_date_string(ts_ms: i64) -> String {
    let z = utc_day_index(ts_ms) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}-{m:02}-{d:02}")
}

fn is_stale_gap(sector: AssetSector, gap_days: i64) -> bool {
    match sector {
        // Crypto stale when feed older than 36h: with daily bars a 2-day gap is >= 48h.
        AssetSector::Crypto => gap_days >= 2,
        // Tech / Other stale when feed older than 5 calendar days.
        AssetSector::Tech | AssetSector::Other => gap_days > 5,
    }
}

/// Align daily candles across symbols on a UTC calendar grid with weekend/holiday forward-fill.
pub fn align_daily_series(series: &[RotationSeries]) -> AlignedDailyMatrix {
    struct Prepared {
        symbol: String,
        by_day: BTreeMap<i64, f64>,
    }

    let mut prepared: Vec<Prepared> = Vec::new();
    for rs in series {
        let symbol = rs.symbol.trim().to_ascii_uppercase();
        if symbol.is_empty() {
            continue;
        }
        let idx = match prepared.iter().position(|p| p.symbol == symbol) {
            Some(i) => i,
            None => {
                prepared.push(Prepared {
                    symbol: symbol.clone(),
                    by_day: BTreeMap::new(),
                });
                prepared.len() - 1
            }
        };
        for c in &rs.candles {
            if !c.close.is_finite() || c.close <= 0.0 {
                continue;
            }
            let day = utc_day_index(normalize_ts_ms(c.ts_ms));
            prepared[idx].by_day.insert(day, c.close);
        }
    }

    let min_day = prepared
        .iter()
        .filter_map(|p| p.by_day.keys().next().copied())
        .min();
    let max_day = prepared
        .iter()
        .filter_map(|p| p.by_day.keys().next_back().copied())
        .max();
    let (Some(min_day), Some(max_day)) = (min_day, max_day) else {
        return AlignedDailyMatrix::default();
    };
    if max_day < min_day {
        return AlignedDailyMatrix::default();
    }

    let n_sym = prepared.len();
    let n_days = (max_day - min_day + 1) as usize;
    let mut symbols = Vec::with_capacity(n_sym);
    let mut sectors = Vec::with_capacity(n_sym);
    let mut days_ms = Vec::with_capacity(n_days);
    for d in 0..n_days {
        days_ms.push((min_day + d as i64) * DAY_MS);
    }
    let mut closes: Vec<Vec<Option<f64>>> = vec![vec![None; n_sym]; n_days];
    let mut is_market_open: Vec<Vec<bool>> = vec![vec![false; n_sym]; n_days];
    let mut is_stale: Vec<Vec<bool>> = vec![vec![false; n_sym]; n_days];

    for (s_idx, p) in prepared.iter().enumerate() {
        symbols.push(p.symbol.clone());
        let sector = classify_asset_sector(&p.symbol);
        sectors.push(sector);
        let mut last_close: Option<f64> = None;
        let mut last_real_day: Option<i64> = None;
        for d in 0..n_days {
            let day = min_day + d as i64;
            if let Some(px) = p.by_day.get(&day).copied() {
                last_close = Some(px);
                last_real_day = Some(day);
                closes[d][s_idx] = Some(px);
                is_market_open[d][s_idx] = true;
                is_stale[d][s_idx] = false;
            } else if let Some(px) = last_close {
                closes[d][s_idx] = Some(px);
                is_market_open[d][s_idx] = false;
                let gap = day - last_real_day.unwrap_or(day);
                is_stale[d][s_idx] = is_stale_gap(sector, gap);
            } else {
                closes[d][s_idx] = None;
                is_market_open[d][s_idx] = false;
                is_stale[d][s_idx] = true;
            }
        }
    }

    AlignedDailyMatrix {
        symbols,
        sectors,
        days_ms,
        closes,
        is_market_open,
        is_stale,
    }
}

#[derive(Debug, Clone, Copy, Default)]
struct DayIndicators {
    close: f64,
    ema50: f64,
    ret7: f64,
    ret14: f64,
    ret30: f64,
    ret63: f64,
    ret126: f64,
    vol20: f64,
}

/// Lookback return with graceful warmup: uses the first available close when `d < w`
/// (`idx0 = d.saturating_sub(w)`), so backtests still start at `t = warmup_days`.
fn ret_lookback(closes: &[Vec<Option<f64>>], d: usize, s: usize, w: usize, px: f64) -> f64 {
    let idx0 = d.saturating_sub(w);
    match closes[idx0][s] {
        Some(p0) if p0 > 0.0 => px / p0 - 1.0,
        _ => 0.0,
    }
}

fn compute_indicators(matrix: &AlignedDailyMatrix) -> Vec<Vec<DayIndicators>> {
    let n_days = matrix.days_ms.len();
    let n_sym = matrix.symbols.len();
    let mut out = vec![vec![DayIndicators::default(); n_days]; n_sym];
    if n_days == 0 {
        return out;
    }
    let alpha = 2.0 / 51.0; // EMA50
    let ann_sqrt = 365.0_f64.sqrt();

    for s in 0..n_sym {
        let mut ema = 0.0_f64;
        let mut ema_init = false;
        let mut log_rets: Vec<Option<f64>> = vec![None; n_days];
        for d in 0..n_days {
            let Some(px) = matrix.closes[d][s] else {
                continue;
            };
            if !ema_init {
                ema = px;
                ema_init = true;
            } else {
                ema = alpha * px + (1.0 - alpha) * ema;
            }
            if d > 0 {
                if let Some(prev) = matrix.closes[d - 1][s] {
                    if prev > 0.0 && px > 0.0 {
                        log_rets[d] = Some((px / prev).ln());
                    }
                }
            }
            let mut ind = DayIndicators {
                close: px,
                ema50: ema,
                ..DayIndicators::default()
            };
            if d >= 7 {
                if let Some(p7) = matrix.closes[d - 7][s] {
                    if p7 > 0.0 {
                        ind.ret7 = px / p7 - 1.0;
                    }
                }
            }
            ind.ret14 = ret_lookback(&matrix.closes, d, s, 14, px);
            ind.ret30 = ret_lookback(&matrix.closes, d, s, 30, px);
            ind.ret63 = ret_lookback(&matrix.closes, d, s, 63, px);
            ind.ret126 = ret_lookback(&matrix.closes, d, s, 126, px);
            if d >= 20 {
                let window = &log_rets[d - 19..=d];
                if window.iter().all(|r| r.is_some()) {
                    let vals: Vec<f64> = window.iter().filter_map(|r| *r).collect();
                    let n = vals.len() as f64;
                    let mean = vals.iter().sum::<f64>() / n;
                    let var = if vals.len() > 1 {
                        vals.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0)
                    } else {
                        0.0
                    };
                    if var.is_finite() && var >= 0.0 {
                        ind.vol20 = var.sqrt() * ann_sqrt;
                    }
                }
            }
            out[s][d] = ind;
        }
    }
    out
}

fn realized_portfolio_vol_20d(returns: &[f64]) -> Option<f64> {
    let n = returns.len().min(20);
    if n < 5 {
        return None;
    }
    let window = &returns[returns.len() - n..];
    let nf = n as f64;
    let mean = window.iter().sum::<f64>() / nf;
    let var = window
        .iter()
        .map(|r| (r - mean).powi(2))
        .sum::<f64>()
        / (nf - 1.0);
    if !var.is_finite() || var <= 0.0 {
        return None;
    }
    let vol = var.sqrt() * 365.0_f64.sqrt();
    if vol.is_finite() && vol > 0.0 {
        Some(vol)
    } else {
        None
    }
}

fn compute_sharpe(series: &[f64]) -> f64 {
    if series.len() < 3 {
        return 0.0;
    }
    let returns: Vec<f64> = series
        .windows(2)
        .map(|w| {
            if w[0] > 0.0 {
                w[1] / w[0] - 1.0
            } else {
                0.0
            }
        })
        .collect();
    let n = returns.len() as f64;
    if n < 2.0 {
        return 0.0;
    }
    let mean = returns.iter().sum::<f64>() / n;
    let var = returns
        .iter()
        .map(|r| (r - mean).powi(2))
        .sum::<f64>()
        / (n - 1.0);
    if !var.is_finite() || var <= 1e-18 {
        return 0.0;
    }
    (mean / var.sqrt()) * 365.0_f64.sqrt()
}

#[allow(clippy::too_many_arguments)]
fn apply_weight_changes(
    ts_ms: i64,
    matrix: &AlignedDailyMatrix,
    weights: &mut [f64],
    target_w: &[f64],
    reasons: &[String],
    equity: &mut f64,
    cost_rate: f64,
    min_weight_delta: f64,
    fees_paid: &mut f64,
    trades_count: &mut usize,
    trades: &mut Vec<RotationTrade>,
) {
    for i in 0..weights.len() {
        let target = target_w[i];
        let current = weights[i];
        // V4.2 deadband: full exits (target == 0) always execute immediately; positive targets
        // only trade when the weight delta strictly exceeds `min_weight_delta`.
        if target == 0.0 {
            if current > 1e-9 {
                let delta = -current;
                let notional = delta.abs() * (*equity).max(0.0);
                let cost = notional * cost_rate;
                *equity = (*equity - cost).max(0.0);
                *fees_paid += cost;
                *trades_count += 1;
                trades.push(RotationTrade {
                    ts_ms,
                    symbol: matrix.symbols[i].clone(),
                    side: "SELL".to_string(),
                    notional_usd: notional,
                    weight_delta: delta,
                    cost_usd: cost,
                    reason: reasons.get(i).cloned().unwrap_or_default(),
                });
            }
            weights[i] = 0.0;
            continue;
        }
        let delta = target - current;
        if delta.abs() <= min_weight_delta {
            // Keep the drifted weight unchanged: no trade, no fee.
            continue;
        }
        let notional = delta.abs() * (*equity).max(0.0);
        let cost = notional * cost_rate;
        *equity = (*equity - cost).max(0.0);
        *fees_paid += cost;
        *trades_count += 1;
        trades.push(RotationTrade {
            ts_ms,
            symbol: matrix.symbols[i].clone(),
            side: if delta > 0.0 { "BUY".to_string() } else { "SELL".to_string() },
            notional_usd: notional,
            weight_delta: delta,
            cost_usd: cost,
            reason: reasons.get(i).cloned().unwrap_or_default(),
        });
        weights[i] = target;
    }
}

/// Buy-and-hold drift mark-to-market: weights drift with realized close-to-close price moves and
/// cash (`1 - sum(weights)`) stays constant.
fn mark_to_market_drift(
    closes_prev: &[Option<f64>],
    closes_now: &[Option<f64>],
    weights: &mut [f64],
    equity: &mut f64,
    returns_history: &mut Vec<f64>,
    prev_eq_after_trades: f64,
) {
    let n_sym = weights.len();
    let sum_w: f64 = weights.iter().sum();
    let cash_w = (1.0 - sum_w).max(0.0);
    let mut new_vals = vec![0.0_f64; n_sym];
    let mut total_factor = cash_w;
    for i in 0..n_sym {
        let v = if weights[i] > 1e-12 {
            match (closes_prev[i], closes_now[i]) {
                (Some(p_prev), Some(p_now)) if p_prev > 0.0 => weights[i] * (p_now / p_prev),
                _ => weights[i],
            }
        } else {
            weights[i]
        };
        new_vals[i] = v;
        total_factor += v;
    }
    let new_eq = (*equity * total_factor).max(0.0);
    if total_factor > 1e-12 {
        for i in 0..n_sym {
            weights[i] = new_vals[i] / total_factor;
        }
    }
    if prev_eq_after_trades > 0.0 {
        returns_history.push(new_eq / prev_eq_after_trades - 1.0);
    }
    *equity = new_eq;
}

/// Run the pure 1D UTC multi-asset rotation backtest.
pub fn run_rotation_backtest(
    series: &[RotationSeries],
    cfg: &RotationBacktestConfig,
) -> RotationBacktestResult {
    let matrix = align_daily_series(series);
    let initial_capital = {
        let v = cfg.initial_capital_usd;
        if v.is_finite() && v >= 10.0 {
            v
        } else {
            1_000.0
        }
    };
    let cost_rate = {
        let bps = cfg.cost_bps_per_side;
        if bps.is_finite() && bps >= 0.0 {
            bps / 10_000.0
        } else {
            ROTATION_DEFAULT_COST_BPS_PER_SIDE / 10_000.0
        }
    };

    let n_days = matrix.days_ms.len();
    let n_sym = matrix.symbols.len();
    let warmup_days = cfg.warmup_days;
    if n_days <= warmup_days || n_sym == 0 {
        let notes = vec![format!(
            "Insufficient aligned daily history: {} days across {} symbols; warmup requires > {} days.",
            n_days, n_sym, warmup_days
        )];
        return RotationBacktestResult {
            metrics: RotationBacktestMetrics {
                initial_usd: initial_capital,
                final_usd: initial_capital,
                total_return_pct: 0.0,
                apr_pct: 0.0,
                max_dd_pct: 0.0,
                sharpe: 0.0,
                trades_count: 0,
                rebalance_count: 0,
                fees_paid_usd: 0.0,
            },
            equity_curve: Vec::new(),
            yearly_returns: BTreeMap::new(),
            trades: Vec::new(),
            alerts: Vec::new(),
            notes,
        };
    }

    let indicators = compute_indicators(&matrix);
    let port_cfg = cfg.to_portfolio_config();
    let rebalance_days = cfg.rebalance_days.max(1);
    let start_idx = warmup_days;
    // Ngày giao dịch hợp lệ để rebalance: rổ có mã Tech thì phải là ngày có nến THẬT cho ít nhất một
    // mã Tech (không giao dịch cổ phiếu theo giá forward-fill cuối tuần/ngày lễ — spec §4.1); rổ
    // crypto-only (24/7) thì mọi ngày đều hợp lệ.
    let has_tech = matrix.sectors.iter().any(|s| *s == AssetSector::Tech);
    let day_market_open: Vec<bool> = (0..n_days)
        .map(|t| {
            if !has_tech {
                true
            } else {
                (0..n_sym).any(|i| {
                    matrix.sectors[i] == AssetSector::Tech && matrix.is_market_open[t][i]
                })
            }
        })
        .collect();
    // Lịch rebalance neo theo NGÀY LỊCH (mốc [`REBALANCE_ANCHOR_DAY`] = Thứ 4 UTC) thay vì đếm từ
    // ngày đầu cửa sổ dữ liệu: kết quả backtest không phụ thuộc thứ của ngày bắt đầu, và kỳ rơi vào
    // cuối tuần/ngày lễ được dời sang ngày giao dịch kế tiếp.
    let mut rebalance_pending = false;
    // V4.2: `max_portfolio_dd` only emits a `PORTFOLIO_DD_LIMIT` alert on each crossing; the
    // portfolio is never halted or flattened to cash.
    let max_portfolio_dd = {
        let v = port_cfg.max_portfolio_dd;
        if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.25
        }
    };
    let min_weight_delta = if cfg.min_weight_delta.is_finite() {
        cfg.min_weight_delta.max(0.0)
    } else {
        default_min_weight_delta()
    };

    let mut equity = initial_capital;
    let mut peak = initial_capital;
    let mut weights = vec![0.0_f64; n_sym];
    let mut returns_history: Vec<f64> = Vec::new();
    let mut prev_eq_after_trades = initial_capital;
    let mut equity_curve: Vec<RotationEquityPoint> = Vec::with_capacity(n_days - start_idx);
    let mut trades: Vec<RotationTrade> = Vec::new();
    let mut fees_paid = 0.0_f64;
    let mut trades_count = 0usize;
    let mut rebalance_count = 0usize;
    let mut dd_limit_active = false;
    let mut alerts: Vec<String> = Vec::new();

    for t in start_idx..n_days {
        let ts_ms = matrix.days_ms[t];

        // Buy-and-hold drift mark-to-market from close(t-1) to close(t).
        if t > start_idx {
            mark_to_market_drift(
                &matrix.closes[t - 1],
                &matrix.closes[t],
                &mut weights,
                &mut equity,
                &mut returns_history,
                prev_eq_after_trades,
            );
        }
        if equity > peak {
            peak = equity;
        }
        let dd_now = if peak > 0.0 {
            ((peak - equity) / peak).clamp(0.0, 1.0)
        } else {
            0.0
        };

        // V4.2: DD limit is an alert only (one alert per crossing). No halt, no sell to cash.
        if dd_now >= max_portfolio_dd {
            if !dd_limit_active {
                dd_limit_active = true;
                alerts.push(format!(
                    "{} PORTFOLIO_DD_LIMIT dd={:.2}% — cảnh báo (không halt, không bán về cash; breadth_scale/dd_scale tự co giãn tỷ trọng)",
                    utc_date_string(ts_ms),
                    dd_now * 100.0
                ));
            }
        } else {
            dd_limit_active = false;
        }

        let day_index = utc_day_index(ts_ms);
        if (day_index - REBALANCE_ANCHOR_DAY).rem_euclid(rebalance_days as i64) == 0 {
            rebalance_pending = true;
        }
        let is_rebalance = rebalance_pending && day_market_open[t];
        if is_rebalance {
            rebalance_pending = false;
            rebalance_count += 1;
            let realized_vol = realized_portfolio_vol_20d(&returns_history);
            let snapshots: Vec<PairSnapshot> = (0..n_sym)
                .map(|i| {
                    let ind = indicators[i][t];
                    let px = matrix.closes[t][i].unwrap_or(0.0);
                    let regime = if px > 0.0 && ind.ema50 > 0.0 && px > ind.ema50 {
                        V4Regime::TrendUp
                    } else {
                        V4Regime::BearShield
                    };
                    PairSnapshot {
                        pair: matrix.symbols[i].clone(),
                        network: String::new(),
                        r7d: ind.ret7,
                        r14d: ind.ret14,
                        r30d: ind.ret30,
                        annualized_vol: ind.vol20,
                        regime,
                        regime_prob: 1.0,
                        is_open: weights[i] > 1e-9,
                        current_notional_usd: weights[i].max(0.0) * equity,
                        sector: matrix.sectors[i],
                        close_1d: px,
                        ema50_1d: ind.ema50,
                        ret_7d: ind.ret7,
                        ret_14d: ind.ret14,
                        ret_30d: ind.ret30,
                        ret_63d: ind.ret63,
                        ret_126d: ind.ret126,
                        ann_vol_20d: ind.vol20,
                        is_stale: matrix.is_stale[t][i],
                    }
                })
                .collect();

            let plan =
                compute_rotation_plan_with_vol(&snapshots, equity, peak, realized_vol, &port_cfg);

            let mut target_w = vec![0.0_f64; n_sym];
            let mut reasons: Vec<String> = vec![String::new(); n_sym];
            for alloc in &plan.allocations {
                if let Some(i) = matrix.symbols.iter().position(|s| s == &alloc.pair) {
                    target_w[i] = alloc.target_weight;
                    reasons[i] = alloc.reason.clone();
                }
            }
            apply_weight_changes(
                ts_ms,
                &matrix,
                &mut weights,
                &target_w,
                &reasons,
                &mut equity,
                cost_rate,
                min_weight_delta,
                &mut fees_paid,
                &mut trades_count,
                &mut trades,
            );
        } else {
            // Daily Cash Shield: exit held positions that broke EMA50 or have stale/invalid data.
            for i in 0..n_sym {
                if weights[i] <= 1e-12 {
                    continue;
                }
                let ind = indicators[i][t];
                let px = matrix.closes[t][i].unwrap_or(0.0);
                let broken = matrix.is_stale[t][i]
                    || px <= 0.0
                    || ind.ema50 <= 0.0
                    || px <= ind.ema50
                    || ind.vol20 <= 0.0;
                if broken {
                    let notional = weights[i] * equity.max(0.0);
                    let cost = notional * cost_rate;
                    equity = (equity - cost).max(0.0);
                    fees_paid += cost;
                    trades_count += 1;
                    trades.push(RotationTrade {
                        ts_ms,
                        symbol: matrix.symbols[i].clone(),
                        side: "SELL".to_string(),
                        notional_usd: notional,
                        weight_delta: -weights[i],
                        cost_usd: cost,
                        reason: "PROTECTIVE_EXIT".to_string(),
                    });
                    weights[i] = 0.0;
                }
            }
        }

        let drawdown_pct = if peak > 0.0 {
            ((peak - equity) / peak * 100.0).max(0.0)
        } else {
            0.0
        };
        let cash_weight = (1.0 - weights.iter().sum::<f64>()).clamp(0.0, 1.0);
        equity_curve.push(RotationEquityPoint {
            ts_ms,
            equity_usd: equity,
            drawdown_pct,
            cash_weight,
        });
        prev_eq_after_trades = equity;
    }

    let final_usd = equity_curve
        .last()
        .map(|p| p.equity_usd)
        .unwrap_or(initial_capital);
    let total_return_pct = if initial_capital > 0.0 {
        (final_usd / initial_capital - 1.0) * 100.0
    } else {
        0.0
    };
    let span_ms = match (equity_curve.first(), equity_curve.last()) {
        (Some(first), Some(last)) if equity_curve.len() >= 2 => {
            (last.ts_ms - first.ts_ms).max(0) as f64
        }
        _ => 0.0,
    };
    let years = span_ms / (DAY_MS as f64 * 365.0);
    let apr_pct = if years > 0.0 && final_usd > 0.0 && initial_capital > 0.0 {
        ((final_usd / initial_capital).powf(1.0 / years) - 1.0) * 100.0
    } else {
        0.0
    };
    let max_dd_pct = equity_curve
        .iter()
        .map(|p| p.drawdown_pct)
        .fold(0.0_f64, f64::max);

    let mut sharpe_series = Vec::with_capacity(equity_curve.len() + 1);
    sharpe_series.push(initial_capital);
    for p in &equity_curve {
        sharpe_series.push(p.equity_usd);
    }
    let sharpe = compute_sharpe(&sharpe_series);

    let mut year_end: BTreeMap<i32, f64> = BTreeMap::new();
    for p in &equity_curve {
        let year = utc_year_from_day(utc_day_index(p.ts_ms));
        year_end.insert(year, p.equity_usd);
    }
    let mut yearly_returns: BTreeMap<String, f64> = BTreeMap::new();
    let mut prev = initial_capital;
    for (year, eq) in year_end {
        if prev > 0.0 {
            yearly_returns.insert(year.to_string(), (eq / prev - 1.0) * 100.0);
        }
        prev = eq;
    }

    let notes = vec![
        "Zero-lookahead daily UTC rotation: signals use closes up to day t, weights applied at UTC close; costs 10 bps per side (fee + slippage).".to_string(),
        "Non-market days are forward-filled (is_market_open=false) and never trigger new orders.".to_string(),
        format!(
            "V4.2 adaptive rotation: RS = 0.25*(r14+r30+r63+r126); exposure = w_i × min(max_total_exposure, vol_scale × dd_scale × breadth_scale) với vol_scale clamp [0.30,1.00], dd_scale (brake_start={:.0}%, k={:.1}, floor={:.2}), breadth_scale (full={:.0}%, floor={:.2}); rebalance mỗi {} ngày + vùng đệm min_weight_delta={:.2} (target=0 luôn thoát ngay); mark-to-market drift theo giá thực; portfolio_dd >= max_portfolio_dd={:.2}% chỉ phát cảnh báo PORTFOLIO_DD_LIMIT (không halt, không bán về cash).",
            port_cfg.dd_brake_start * 100.0,
            port_cfg.dd_brake_k,
            port_cfg.dd_brake_floor,
            port_cfg.breadth_full_threshold * 100.0,
            port_cfg.breadth_floor * 100.0,
            rebalance_days,
            min_weight_delta,
            max_portfolio_dd * 100.0
        ),
    ];

    RotationBacktestResult {
        metrics: RotationBacktestMetrics {
            initial_usd: initial_capital,
            final_usd,
            total_return_pct,
            apr_pct,
            max_dd_pct,
            sharpe,
            trades_count,
            rebalance_count,
            fees_paid_usd: fees_paid,
        },
        equity_curve,
        yearly_returns,
        trades,
        alerts,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day_ms(year: i32, month: u32, day: u32) -> i64 {
        // Small civil-to-days helper for test fixtures (Howard Hinnant days-from-civil).
        let y = year as i64 - if month <= 2 { 1 } else { 0 };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = month as i64 + if month > 2 { -3 } else { 9 };
        let doy = (153 * mp + 2) / 5 + day as i64 - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        days * DAY_MS
    }

    fn bar(ts_ms: i64, close: f64) -> CandleBar {
        CandleBar {
            ts_ms,
            open: close,
            high: close,
            low: close,
            close,
            volume: 1_000.0,
        }
    }

    #[test]
    fn utc_year_helper_matches_known_dates() {
        assert_eq!(utc_year_from_day(utc_day_index(day_ms(1970, 1, 1))), 1970);
        assert_eq!(utc_year_from_day(utc_day_index(day_ms(2022, 1, 1))), 2022);
        assert_eq!(utc_year_from_day(utc_day_index(day_ms(2024, 12, 31))), 2024);
        assert_eq!(utc_year_from_day(utc_day_index(day_ms(2026, 12, 18))), 2026);
    }

    #[test]
    fn align_forward_fills_weekends_and_marks_market_closed() {
        // Crypto has every day; Tech only weekdays (Fri 2024-01-05 -> Mon 2024-01-08).
        let mut crypto = Vec::new();
        let mut tech = Vec::new();
        for d in 1..=10 {
            crypto.push(bar(day_ms(2024, 1, d), 100.0 + d as f64));
            if !matches!(d, 6 | 7) {
                tech.push(bar(day_ms(2024, 1, d), 200.0 + d as f64));
            }
        }
        let matrix = align_daily_series(&[
            RotationSeries { symbol: "BTC-USDT".to_string(), candles: crypto },
            RotationSeries { symbol: "NVDA".to_string(), candles: tech },
        ]);
        assert_eq!(matrix.days_ms.len(), 10);
        assert_eq!(matrix.sectors, vec![AssetSector::Crypto, AssetSector::Tech]);
        let jan6 = matrix
            .days_ms
            .iter()
            .position(|ts| *ts == day_ms(2024, 1, 6))
            .unwrap();
        let jan7 = jan6 + 1;
        let jan5 = jan6 - 1;
        let jan8 = jan6 + 2;
        // Jan 6/7: NVDA forward-filled at Jan 5 close, is_market_open=false, not stale.
        assert_eq!(matrix.closes[jan5][1], Some(205.0));
        assert_eq!(matrix.closes[jan6][1], Some(205.0));
        assert_eq!(matrix.closes[jan7][1], Some(205.0));
        assert!(!matrix.is_market_open[jan6][1]);
        assert!(!matrix.is_market_open[jan7][1]);
        assert!(!matrix.is_stale[jan6][1]);
        assert!(!matrix.is_stale[jan7][1]);
        // Crypto open every day.
        assert!(matrix.is_market_open[jan6][0]);
        assert!(matrix.is_market_open[jan7][0]);
        // Monday real candle.
        assert_eq!(matrix.closes[jan8][1], Some(208.0));
        assert!(matrix.is_market_open[jan8][1]);
    }

    #[test]
    fn align_marks_stale_after_gap_thresholds() {
        // A fully-populated ETH series extends the shared calendar through Jan 8; BTC stops after
        // Jan 1 (crypto gap >= 2 days -> stale), NVDA stops after Jan 1 (tech stale after > 5 days).
        let crypto = vec![bar(day_ms(2024, 1, 1), 100.0)];
        let tech = vec![bar(day_ms(2024, 1, 1), 100.0)];
        let eth: Vec<CandleBar> = (1..=8)
            .map(|d| bar(day_ms(2024, 1, d), 200.0 + d as f64))
            .collect();
        let matrix = align_daily_series(&[
            RotationSeries { symbol: "BTC-USDT".to_string(), candles: crypto },
            RotationSeries { symbol: "NVDA".to_string(), candles: tech },
            RotationSeries { symbol: "ETH-USDT".to_string(), candles: eth },
        ]);
        assert_eq!(matrix.days_ms.len(), 8);
        // day index 1 (Jan 2): crypto gap 1 day (<36h) not stale; tech gap 1 not stale.
        assert!(!matrix.is_stale[1][0]);
        assert!(!matrix.is_stale[1][1]);
        // day index 2 (Jan 3): crypto gap 2 days (>=48h) stale; tech still fine.
        assert!(matrix.is_stale[2][0]);
        assert!(!matrix.is_stale[2][1]);
        // day index 5 (Jan 6, gap 5 days): tech not stale yet.
        assert!(!matrix.is_stale[5][1]);
        // day index 6 (Jan 7, gap 6 days > 5): tech stale.
        assert!(matrix.is_stale[6][1]);
        // Forward-filled closes remain available while stale.
        assert_eq!(matrix.closes[6][0], Some(100.0));
        assert_eq!(matrix.closes[6][1], Some(100.0));
        // ETH is open and fresh every day.
        assert!(!matrix.is_stale[6][2]);
        assert!(matrix.is_market_open[6][2]);
    }

    #[test]
    fn rotation_backtest_runs_trend_with_costs_and_yearly_returns() {
        // 2 Crypto + 3 Tech trending up over ~220 days in 2022-2023.
        let start = day_ms(2022, 1, 1);
        let days = 220i64;
        let mut series = Vec::new();
        let specs: [(&str, f64, f64, f64); 5] = [
            ("BTC-USDT", 100.0, 0.006, 0.30),
            ("ETH-USDT", 80.0, 0.007, 0.45),
            ("NVDA", 50.0, 0.008, 0.35),
            ("MSFT", 120.0, 0.004, 0.22),
            ("AAPL", 90.0, 0.003, 0.25),
        ];
        for (idx, (sym, p0, drift, vol)) in specs.iter().enumerate() {
            let mut candles = Vec::new();
            for d in 0..days {
                // Deterministic mild oscillation to create positive 20d vol without randomness.
                let osc = 0.02 * vol * ((d as f64) * 0.7 + idx as f64).sin();
                let px = p0 * (1.0 + drift).powf(d as f64) * (1.0 + osc);
                let ts = start + d * DAY_MS;
                // Tech skips Sat/Sun (1970-01-01 = Thursday => day%7 2=Sat, 3=Sun) to exercise
                // forward-fill; Crypto trades every day.
                let day_of_week = utc_day_index(ts).rem_euclid(7);
                if idx >= 2 && (day_of_week == 2 || day_of_week == 3) {
                    continue;
                }
                candles.push(bar(ts, px));
            }
            series.push(RotationSeries { symbol: (*sym).to_string(), candles });
        }
        let cfg = RotationBacktestConfig::default();
        let res = run_rotation_backtest(&series, &cfg);
        assert_eq!(res.equity_curve.len(), days as usize - cfg.warmup_days);
        assert!(res.metrics.final_usd.is_finite());
        assert!(res.metrics.final_usd > res.metrics.initial_usd, "uptrend should grow equity");
        assert!(res.metrics.total_return_pct > 0.0);
        assert!(res.metrics.apr_pct.is_finite());
        assert!(res.metrics.max_dd_pct >= 0.0 && res.metrics.max_dd_pct < 100.0);
        assert!(res.metrics.sharpe.is_finite());
        assert!(res.metrics.rebalance_count > 0);
        // Lịch rebalance neo theo ngày lịch (`REBALANCE_ANCHOR_DAY`, mỗi `rebalance_days` = 14)
        // sau warmup và chỉ trên ngày thị trường mở (có nến Tech thật — bỏ cuối tuần) ⇒ đếm đúng lịch.
        let expected_rebalances = (cfg.warmup_days..days as usize)
            .filter(|&t| {
                let day_idx = utc_day_index(start + t as i64 * DAY_MS);
                (day_idx - REBALANCE_ANCHOR_DAY).rem_euclid(cfg.rebalance_days as i64) == 0
                    && !matches!(day_idx.rem_euclid(7), 2 | 3)
            })
            .count();
        assert_eq!(res.metrics.rebalance_count, expected_rebalances);
        assert!(expected_rebalances > 5, "expected regular biweekly rebalances");
        assert!(res.metrics.trades_count > 0);
        assert!(res.metrics.fees_paid_usd > 0.0);
        assert!(!res.yearly_returns.is_empty());
        assert!(res.yearly_returns.contains_key("2022"));
        // Equity curve timestamps are ascending UTC day starts.
        for pair in res.equity_curve.windows(2) {
            assert!(pair[1].ts_ms > pair[0].ts_ms);
            assert_eq!(pair[1].ts_ms % DAY_MS, 0);
        }
        // Trades are only for symbols in the basket and carry a reason.
        for t in &res.trades {
            assert!(specs.iter().any(|(s, ..)| *s == t.symbol));
            assert!(t.notional_usd >= 0.0 && t.cost_usd >= 0.0);
            assert!(!t.reason.is_empty());
        }
    }

    #[test]
    fn rotation_backtest_goes_to_cash_shield_and_flat_history_is_safe() {
        // Declining series: close below EMA50 -> cash shield, low exposure, positive cash weight.
        let start = day_ms(2023, 1, 1);
        let days = 140i64;
        let mut series = Vec::new();
        for (sym, p0) in [("BTC-USDT", 100.0), ("NVDA", 80.0)] {
            let candles = (0..days)
                .map(|d| bar(start + d * DAY_MS, p0 * 0.99_f64.powf(d as f64)))
                .collect();
            series.push(RotationSeries { symbol: sym.to_string(), candles });
        }
        let res = run_rotation_backtest(&series, &RotationBacktestConfig::default());
        let last = res.equity_curve.last().expect("curve");
        assert!(last.cash_weight > 0.99, "declining market should sit in cash shield");
        assert!(res.metrics.max_dd_pct < 5.0, "cash shield should limit drawdown: {}", res.metrics.max_dd_pct);

        // Too short history returns empty curve without panic.
        let short = vec![RotationSeries {
            symbol: "BTC-USDT".to_string(),
            candles: vec![bar(start, 100.0), bar(start + DAY_MS, 101.0)],
        }];
        let short_res = run_rotation_backtest(&short, &RotationBacktestConfig::default());
        assert!(short_res.equity_curve.is_empty());
        assert_eq!(short_res.metrics.final_usd, 1_000.0);
        assert!(!short_res.notes.is_empty());
    }

    #[test]
    fn utc_date_string_formats_known_dates() {
        assert_eq!(utc_date_string(day_ms(1970, 1, 1)), "1970-01-01");
        assert_eq!(utc_date_string(day_ms(2022, 11, 8)), "2022-11-08");
        assert_eq!(utc_date_string(day_ms(2026, 12, 17)), "2026-12-17");
    }

    #[test]
    fn dd_limit_emits_alert_without_halting_or_flattening() {
        // Rổ 3 Crypto + 8 Tech dao động biên độ lớn quanh xu hướng giảm (whipsaw) rồi hồi phục:
        // V4.2 chỉ phát cảnh báo PORTFOLIO_DD_LIMIT khi DD vượt trần, KHÔNG halt, KHÔNG bán về cash.
        let start = day_ms(2022, 1, 1);
        let days = 330i64;
        let cryptos = ["BTC-USDT", "ETH-USDT", "SOL-USDT"];
        let techs = ["NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA"];
        let price_of = |d: i64, idx: usize| -> f64 {
            let phase = idx as f64 * 0.5;
            if d < 230 {
                100.0
                    * (-0.002_f64 * d as f64).exp()
                    * (1.0 + 0.18 * (0.20 * d as f64 + phase).sin())
                    * (1.0 + 0.004 * (1.1 * d as f64 + idx as f64).sin())
            } else {
                let base = 100.0
                    * (-0.002_f64 * 230.0).exp()
                    * (1.0 + 0.18 * (0.20 * 230.0 + phase).sin())
                    * (1.0 + 0.004 * (1.1 * 230.0 + idx as f64).sin());
                base * 1.01_f64.powf((d - 230) as f64)
                    * (1.0 + 0.01 * (0.9 * d as f64 + idx as f64).sin())
            }
        };
        let mut series = Vec::new();
        for (idx, sym) in cryptos.iter().enumerate() {
            let candles = (0..days)
                .map(|d| bar(start + d * DAY_MS, price_of(d, idx)))
                .collect();
            series.push(RotationSeries { symbol: (*sym).to_string(), candles });
        }
        for (j, sym) in techs.iter().enumerate() {
            let candles = (0..days)
                .filter_map(|d| {
                    let ts = start + d * DAY_MS;
                    // Tech chỉ có nến ngày làm việc (1970-01-01 = Thứ 5 ⇒ 2=Thứ 7, 3=Chủ nhật).
                    if matches!(utc_day_index(ts).rem_euclid(7), 2 | 3) {
                        return None;
                    }
                    Some(bar(ts, price_of(d, 3 + j)))
                })
                .collect();
            series.push(RotationSeries { symbol: (*sym).to_string(), candles });
        }
        // Dùng trần DD chặt (10% < dd_brake_start) để kiểm tra cảnh báo trên chuỗi synthetic.
        let cfg = RotationBacktestConfig {
            max_portfolio_dd: 0.10,
            ..RotationBacktestConfig::default()
        };
        let res = run_rotation_backtest(&series, &cfg);

        let alerts: Vec<&String> = res
            .alerts
            .iter()
            .filter(|a| a.contains("PORTFOLIO_DD_LIMIT"))
            .collect();
        assert!(!alerts.is_empty(), "phải phát cảnh báo DD limit, alerts={:?}", res.alerts);
        assert!(
            res.alerts.iter().all(|a| !a.contains("DD_REARM")),
            "V4.2 không còn re-arm halt: {:?}",
            res.alerts
        );
        assert!(
            res.trades.iter().all(|t| t.reason != "PORTFOLIO_DD_LIMIT"),
            "V4.2 không bán về cash khi chạm DD limit"
        );
        // Danh mục tiếp tục giao dịch sau cảnh báo và giữ vốn dương.
        assert!(res.metrics.final_usd > 0.0, "vốn cuối phải dương: {}", res.metrics.final_usd);
        assert!(res.trades.iter().any(|t| t.side == "BUY"));
        assert!(res.notes.iter().any(|n| n.contains("PORTFOLIO_DD_LIMIT") && n.contains("không halt")));
    }

    #[test]
    fn ret_lookback_and_indicators_have_graceful_warmup() {
        // Close grows 1% per day; at d=55, ret126/ret63 fall back to index 0 (saturating_sub).
        let days = 60usize;
        let closes: Vec<Vec<Option<f64>>> = (0..days)
            .map(|d| vec![Some(100.0 * 1.01_f64.powi(d as i32))])
            .collect();
        assert!((ret_lookback(&closes, 55, 0, 126, closes[55][0].unwrap()) - (1.01_f64.powi(55) - 1.0)).abs() < 1e-9);
        assert!((ret_lookback(&closes, 55, 0, 63, closes[55][0].unwrap()) - (1.01_f64.powi(55) - 1.0)).abs() < 1e-9);
        assert!((ret_lookback(&closes, 55, 0, 30, closes[55][0].unwrap()) - (1.01_f64.powi(30) - 1.0)).abs() < 1e-9);
        assert!((ret_lookback(&closes, 55, 0, 14, closes[55][0].unwrap()) - (1.01_f64.powi(14) - 1.0)).abs() < 1e-9);

        // compute_indicators populates ret63/ret126 and starts at warmup day 55.
        let start = day_ms(2023, 1, 1);
        let series = vec![RotationSeries {
            symbol: "BTC-USDT".to_string(),
            candles: (0..days).map(|d| bar(start + d as i64 * DAY_MS, 100.0 * 1.01_f64.powi(d as i32))).collect(),
        }];
        let matrix = align_daily_series(&series);
        let ind = compute_indicators(&matrix);
        let at55 = ind[0][55];
        assert!(at55.ret126 > 0.0 && at55.ret63 > 0.0 && at55.ret30 > 0.0 && at55.ret14 > 0.0);
        assert!((at55.ret126 - (1.01_f64.powi(55) - 1.0)).abs() < 1e-9);
        assert!((at55.ret63 - (1.01_f64.powi(55) - 1.0)).abs() < 1e-9);
    }

    #[test]
    fn min_weight_delta_skips_small_rebalance_but_always_exits_zero_target() {
        let matrix = AlignedDailyMatrix {
            symbols: vec!["A".to_string(), "B".to_string(), "C".to_string()],
            ..AlignedDailyMatrix::default()
        };
        let mut weights = vec![0.50, 0.30, 0.20];
        let mut equity = 1_000.0;
        let mut fees = 0.0;
        let mut trades_count = 0usize;
        let mut trades = Vec::new();
        // A: +3% (<= 0.05) skipped; B: -3% skipped; C: target 0 => always exits (SELL + fee).
        let target = vec![0.53, 0.27, 0.0];
        let reasons = vec!["SELECTED_TOP_K".to_string(); 3];
        apply_weight_changes(
            0,
            &matrix,
            &mut weights,
            &target,
            &reasons,
            &mut equity,
            0.0005,
            0.05,
            &mut fees,
            &mut trades_count,
            &mut trades,
        );
        assert_eq!(weights[0], 0.50, "3% adjustment must be skipped");
        assert_eq!(weights[1], 0.30, "3% adjustment must be skipped");
        assert_eq!(weights[2], 0.0, "zero target must always exit");
        assert_eq!(trades_count, 1);
        assert_eq!(trades.len(), 1);
        assert_eq!(trades[0].symbol, "C");
        assert_eq!(trades[0].side, "SELL");
        assert!(fees > 0.0);
        assert!((equity - (1_000.0 - 0.20 * 1_000.0 * 0.0005)).abs() < 1e-9);

        // Delta > 0.05 executes and updates weights; buy fee charged.
        trades.clear();
        let mut weights2 = vec![0.50, 0.30, 0.0];
        let mut equity2 = 1_000.0;
        let mut fees2 = 0.0;
        let mut count2 = 0usize;
        let target2 = vec![0.60, 0.30, 0.10];
        apply_weight_changes(
            0,
            &matrix,
            &mut weights2,
            &target2,
            &reasons,
            &mut equity2,
            0.0005,
            0.05,
            &mut fees2,
            &mut count2,
            &mut trades,
        );
        assert_eq!(weights2, vec![0.60, 0.30, 0.10]);
        assert_eq!(count2, 2, "A (+10%) and C (+10%) execute; B unchanged");
        assert_eq!(trades.iter().filter(|t| t.side == "BUY").count(), 2);
    }

    #[test]
    fn drift_mark_to_market_updates_weights_with_price_moves() {
        // weights 0.5/0.5, no cash: A +10%, B -10% => equity factor 1.0, weights drift to 0.55/0.45.
        let mut weights = vec![0.5, 0.5];
        let mut equity = 100.0;
        let mut returns = Vec::new();
        mark_to_market_drift(
            &[Some(100.0), Some(100.0)],
            &[Some(110.0), Some(90.0)],
            &mut weights,
            &mut equity,
            &mut returns,
            100.0,
        );
        assert!((equity - 100.0).abs() < 1e-9);
        assert!((weights[0] - 0.55).abs() < 1e-12, "w0={}", weights[0]);
        assert!((weights[1] - 0.45).abs() < 1e-12, "w1={}", weights[1]);
        assert!((returns[0] - 0.0).abs() < 1e-12);

        // weights 0.4/0.4 + 0.2 cash: A +10% => total_factor = 0.2 + 0.44 + 0.4 = 1.04.
        let mut weights = vec![0.4, 0.4];
        let mut equity = 100.0;
        let mut returns = Vec::new();
        mark_to_market_drift(
            &[Some(100.0), Some(100.0)],
            &[Some(110.0), Some(100.0)],
            &mut weights,
            &mut equity,
            &mut returns,
            100.0,
        );
        assert!((equity - 104.0).abs() < 1e-9, "equity={equity}");
        assert!((weights[0] - 0.44 / 1.04).abs() < 1e-12);
        assert!((weights[1] - 0.40 / 1.04).abs() < 1e-12);
        assert!((returns[0] - 0.04).abs() < 1e-12);
    }

    #[test]
    fn rotation_backtest_defaults_match_v42() {
        let cfg = RotationBacktestConfig::default();
        assert_eq!(cfg.rebalance_days, 14);
        assert!((cfg.portfolio_target_vol - 0.28).abs() < 1e-12);
        assert!((cfg.dd_brake_k - 3.0).abs() < 1e-12);
        assert!((cfg.dd_brake_floor - 0.40).abs() < 1e-12);
        assert!((cfg.min_weight_delta - 0.05).abs() < 1e-12);
        let port = cfg.to_portfolio_config();
        assert!((port.breadth_full_threshold - 0.50).abs() < 1e-12);
        assert!((port.breadth_floor - 0.40).abs() < 1e-12);
        assert!((port.min_weight_delta - 0.05).abs() < 1e-12);
    }

    #[test]
    fn rebalance_never_executes_on_weekend_forward_filled_prices() {
        // Rổ Crypto + Tech: kỳ rebalance rơi vào cuối tuần phải được dời sang ngày giao dịch kế tiếp
        // ⇒ không có lệnh rebalance nào cho mã Tech vào Thứ 7/Chủ nhật.
        let start = day_ms(2022, 1, 1);
        let days = 200i64;
        let mut crypto = Vec::new();
        let mut tech = Vec::new();
        for d in 0..days {
            let ts = start + d * DAY_MS;
            let dow = utc_day_index(ts).rem_euclid(7);
            let px = 100.0 * 1.004_f64.powf(d as f64) * (1.0 + 0.01 * (d as f64 * 0.8).sin());
            crypto.push(bar(ts, px));
            if !matches!(dow, 2 | 3) {
                tech.push(bar(ts, px * 0.5));
            }
        }
        let series = vec![
            RotationSeries { symbol: "BTC-USDT".to_string(), candles: crypto },
            RotationSeries { symbol: "NVDA".to_string(), candles: tech },
        ];
        let res = run_rotation_backtest(&series, &RotationBacktestConfig::default());
        assert!(res.trades.iter().any(|t| t.symbol == "NVDA"), "phải có giao dịch NVDA");
        for trade in &res.trades {
            if trade.symbol != "NVDA" || trade.reason == "PROTECTIVE_EXIT" {
                continue;
            }
            let dow = utc_day_index(trade.ts_ms).rem_euclid(7);
            assert!(
                !matches!(dow, 2 | 3),
                "không được rebalance NVDA cuối tuần theo giá forward-fill: ts={} reason={}",
                trade.ts_ms,
                trade.reason
            );
        }
    }
}

```


---

# crates/engine/src/v4_donchian.rs

```rust
//! Donchian 4H trend backtest (Crypto-only, equal-weight) — spec §2.2 / §4.2.
//!
//! Optional `DONCHIAN_4H` mode behind the `CRYPTO_4H_TREND_ONLY` preset:
//! - Entry: close breaks above the highest high of the prior `entry_lookback` (30) 4H bars
//!   while `EMA(fast=24) > EMA(slow=72)`.
//! - Exit: close breaks below the lowest low of the prior `exit_lookback` (15) 4H bars, or
//!   trailing ATR stop (`entry_low − 3.5 × ATR14`, ratcheted up with the peak close).
//! - Equal-weight capital split across the symbols; `cost_bps_per_side` (default 10 bps) on every leg.
//! - Zero-lookahead: signals at bar `i` use only bars `<= i` (Donchian channels exclude the current
//!   bar via `..i`), orders fill at that bar's close (or stop price/open on gap).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::v4_features::CandleBar;
use crate::v4_rotation::{
    RotationBacktestMetrics, RotationBacktestResult, RotationEquityPoint, RotationSeries,
    RotationTrade, DAY_MS,
};

pub const DONCHIAN_ENTRY_LOOKBACK: usize = 30;
pub const DONCHIAN_EXIT_LOOKBACK: usize = 15;
pub const DONCHIAN_EMA_FAST: usize = 24;
pub const DONCHIAN_EMA_SLOW: usize = 72;
pub const DONCHIAN_ATR_PERIOD: usize = 14;
pub const DONCHIAN_ATR_MULT: f64 = 3.5;
pub const DONCHIAN_DEFAULT_COST_BPS_PER_SIDE: f64 = 10.0;
/// Số nến 4H warmup tối thiểu trước khi được vào lệnh (đủ EMA72 + Donchian30 + ATR14).
pub const DONCHIAN_WARMUP_BARS: usize = 100;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Donchian4HConfig {
    pub initial_capital_usd: f64,
    pub entry_lookback: usize,
    pub exit_lookback: usize,
    pub ema_fast: usize,
    pub ema_slow: usize,
    pub atr_period: usize,
    pub atr_mult: f64,
    pub cost_bps_per_side: f64,
    pub warmup_bars: usize,
}

impl Default for Donchian4HConfig {
    fn default() -> Self {
        Self {
            initial_capital_usd: 1_000.0,
            entry_lookback: DONCHIAN_ENTRY_LOOKBACK,
            exit_lookback: DONCHIAN_EXIT_LOOKBACK,
            ema_fast: DONCHIAN_EMA_FAST,
            ema_slow: DONCHIAN_EMA_SLOW,
            atr_period: DONCHIAN_ATR_PERIOD,
            atr_mult: DONCHIAN_ATR_MULT,
            cost_bps_per_side: DONCHIAN_DEFAULT_COST_BPS_PER_SIDE,
            warmup_bars: DONCHIAN_WARMUP_BARS,
        }
    }
}

fn utc_year_from_day(day: i64) -> i32 {
    let z = day + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = mp + if mp < 10 { 3 } else { -9 };
    (y + if m <= 2 { 1 } else { 0 }) as i32
}

fn normalize_ts_ms(ts: i64) -> i64 {
    if ts.abs() < 100_000_000_000 {
        ts.saturating_mul(1_000)
    } else {
        ts
    }
}

fn ema_series(closes: &[f64], period: usize) -> Vec<f64> {
    let alpha = 2.0 / (period.max(1) as f64 + 1.0);
    let mut out = vec![0.0_f64; closes.len()];
    let mut ema = 0.0_f64;
    let mut init = false;
    for (i, px) in closes.iter().enumerate() {
        if !init {
            ema = *px;
            init = true;
        } else {
            ema = alpha * *px + (1.0 - alpha) * ema;
        }
        out[i] = ema;
    }
    out
}

fn atr_series(bars: &[CandleBar], period: usize) -> Vec<f64> {
    let p = period.max(1);
    let mut out = vec![0.0_f64; bars.len()];
    let mut trs = Vec::with_capacity(bars.len());
    for (i, b) in bars.iter().enumerate() {
        let prev_close = if i > 0 { bars[i - 1].close } else { b.close };
        let tr = (b.high - b.low)
            .max((b.high - prev_close).abs())
            .max((b.low - prev_close).abs());
        trs.push(tr.max(0.0));
        if i + 1 >= p {
            let sum: f64 = trs[i + 1 - p..=i].iter().sum();
            out[i] = sum / p as f64;
        }
    }
    out
}

/// Prior-bar Donchian channel bounds (excluding current bar `i`): `(highest high, lowest low)`.
fn donchian_bounds(bars: &[CandleBar], lookback: usize, i: usize) -> Option<(f64, f64)> {
    let lb = lookback.max(1);
    if i < lb {
        return None;
    }
    let slice = &bars[i - lb..i];
    let hi = slice.iter().map(|b| b.high).fold(f64::NEG_INFINITY, f64::max);
    let lo = slice.iter().map(|b| b.low).fold(f64::INFINITY, f64::min);
    (hi.is_finite() && lo.is_finite()).then_some((hi, lo))
}

/// Resample 4H series to UTC daily closes (last 4H close of each UTC day) so the shared rotation
/// response builder can compute buy & hold + calendar-year metrics.
pub fn resample_4h_to_daily_series(series: &[RotationSeries]) -> Vec<RotationSeries> {
    series
        .iter()
        .map(|rs| {
            let mut by_day: BTreeMap<i64, f64> = BTreeMap::new();
            for c in &rs.candles {
                if !c.close.is_finite() || c.close <= 0.0 {
                    continue;
                }
                let ts = normalize_ts_ms(c.ts_ms);
                let day = ts.div_euclid(DAY_MS) * DAY_MS;
                by_day.insert(day, c.close);
            }
            let candles = by_day
                .into_iter()
                .map(|(ts_ms, close)| CandleBar {
                    ts_ms,
                    open: close,
                    high: close,
                    low: close,
                    close,
                    volume: 0.0,
                })
                .collect();
            RotationSeries {
                symbol: rs.symbol.clone(),
                candles,
            }
        })
        .collect()
}

struct SymResult {
    /// `ts -> (equity, cash)` at every 4H bar.
    points: BTreeMap<i64, (f64, f64)>,
    start_ts: Option<i64>,
    trades: Vec<RotationTrade>,
    fees_paid: f64,
}

fn run_symbol(symbol: &str, bars: &[CandleBar], capital: f64, cost_rate: f64, cfg: &Donchian4HConfig) -> SymResult {
    if bars.is_empty() {
        return SymResult {
            points: BTreeMap::new(),
            start_ts: None,
            trades: Vec::new(),
            fees_paid: 0.0,
        };
    }
    let closes: Vec<f64> = bars.iter().map(|b| b.close).collect();
    let fast = ema_series(&closes, cfg.ema_fast);
    let slow = ema_series(&closes, cfg.ema_slow);
    let atr = atr_series(bars, cfg.atr_period);
    let warmup = cfg.warmup_bars.max(cfg.ema_slow).max(cfg.atr_period);

    let mut cash = capital.max(0.0);
    let mut qty = 0.0_f64;
    let mut peak_close = 0.0_f64;
    let mut stop_price = 0.0_f64;
    let mut points: BTreeMap<i64, (f64, f64)> = BTreeMap::new();
    let mut trades: Vec<RotationTrade> = Vec::new();
    let mut fees_paid = 0.0_f64;

    for i in 0..bars.len() {
        let bar = &bars[i];
        let ts = bar.ts_ms;
        let close = bar.close;

        // 1) Exit checks use only information available through bar i-1 (stop), or close(i) (Donchian).
        if qty > 0.0 {
            let mut exited = false;
            if bar.low <= stop_price && stop_price > 0.0 {
                let fill = if bar.open < stop_price { bar.open } else { stop_price };
                let notional = qty * fill;
                let fee = notional * cost_rate;
                let proceeds = (notional - fee).max(0.0);
                cash = proceeds;
                qty = 0.0;
                fees_paid += fee;
                trades.push(RotationTrade {
                    ts_ms: ts,
                    symbol: symbol.to_string(),
                    side: "SELL".to_string(),
                    notional_usd: notional,
                    weight_delta: 0.0,
                    cost_usd: fee,
                    reason: "ATR_STOP".to_string(),
                });
                exited = true;
            }
            if !exited {
                if let Some((_, lo)) = donchian_bounds(bars, cfg.exit_lookback, i) {
                    if close < lo {
                        let notional = qty * close;
                        let fee = notional * cost_rate;
                        cash = (notional - fee).max(0.0);
                        qty = 0.0;
                        fees_paid += fee;
                        trades.push(RotationTrade {
                            ts_ms: ts,
                            symbol: symbol.to_string(),
                            side: "SELL".to_string(),
                            notional_usd: notional,
                            weight_delta: 0.0,
                            cost_usd: fee,
                            reason: "DONCHIAN_EXIT".to_string(),
                        });
                        exited = true;
                    }
                }
            }
            if !exited {
                peak_close = peak_close.max(close);
                let ratchet = peak_close - cfg.atr_mult * atr[i];
                if ratchet.is_finite() {
                    stop_price = stop_price.max(ratchet);
                }
            }
        }

        // 2) Entry: breakout above prior 30-bar high with EMA24 > EMA72, executed at close(i).
        if qty <= 1e-12 && i >= warmup && atr[i].is_finite() && atr[i] > 0.0 && fast[i] > slow[i] {
            if let Some((hi, _)) = donchian_bounds(bars, cfg.entry_lookback, i) {
                if close > hi && cash > 0.0 {
                    let notional = cash;
                    let fee = notional * cost_rate;
                    let net = (notional - fee).max(0.0);
                    qty = net / close;
                    cash = 0.0;
                    peak_close = close;
                    stop_price = close - cfg.atr_mult * atr[i];
                    fees_paid += fee;
                    trades.push(RotationTrade {
                        ts_ms: ts,
                        symbol: symbol.to_string(),
                        side: "BUY".to_string(),
                        notional_usd: notional,
                        weight_delta: 0.0,
                        cost_usd: fee,
                        reason: "DONCHIAN_ENTRY".to_string(),
                    });
                }
            }
        }

        let equity = (cash + qty * close).max(0.0);
        points.insert(ts, (equity, cash));
    }

    let start_ts = if bars.len() > warmup {
        Some(bars[warmup].ts_ms)
    } else {
        None
    };
    SymResult {
        points,
        start_ts,
        trades,
        fees_paid,
    }
}

/// Run the pure 4H Donchian (30/15) + EMA (24/72) + ATR (3.5) Crypto EW backtest.
pub fn run_donchian_4h_backtest(
    series: &[RotationSeries],
    cfg: &Donchian4HConfig,
) -> RotationBacktestResult {
    let initial_capital = {
        let v = cfg.initial_capital_usd;
        if v.is_finite() && v >= 10.0 { v } else { 1_000.0 }
    };
    let cost_rate = {
        let bps = cfg.cost_bps_per_side;
        if bps.is_finite() && bps >= 0.0 {
            bps / 10_000.0
        } else {
            DONCHIAN_DEFAULT_COST_BPS_PER_SIDE / 10_000.0
        }
    };

    let mut prepared: Vec<(String, Vec<CandleBar>)> = Vec::new();
    for rs in series {
        let symbol = rs.symbol.trim().to_ascii_uppercase();
        if symbol.is_empty() {
            continue;
        }
        let mut bars: Vec<CandleBar> = rs
            .candles
            .iter()
            .filter(|c| {
                c.close.is_finite()
                    && c.close > 0.0
                    && c.open.is_finite()
                    && c.open > 0.0
                    && c.high.is_finite()
                    && c.low.is_finite()
                    && c.low <= c.high
            })
            .map(|c| CandleBar {
                ts_ms: normalize_ts_ms(c.ts_ms),
                ..*c
            })
            .collect();
        bars.sort_by_key(|b| b.ts_ms);
        bars.dedup_by_key(|b| b.ts_ms);
        if !bars.is_empty() {
            prepared.push((symbol, bars));
        }
    }
    if prepared.is_empty() {
        return RotationBacktestResult {
            metrics: RotationBacktestMetrics {
                initial_usd: initial_capital,
                final_usd: initial_capital,
                total_return_pct: 0.0,
                apr_pct: 0.0,
                max_dd_pct: 0.0,
                sharpe: 0.0,
                trades_count: 0,
                rebalance_count: 0,
                fees_paid_usd: 0.0,
            },
            equity_curve: Vec::new(),
            yearly_returns: BTreeMap::new(),
            trades: Vec::new(),
            alerts: Vec::new(),
            notes: vec!["DONCHIAN_4H: không có chuỗi nến 4H hợp lệ.".to_string()],
        };
    }

    let n_sym = prepared.len();
    let per_symbol_capital = initial_capital / n_sym as f64;
    let mut runs: Vec<SymResult> = prepared
        .iter()
        .map(|(sym, bars)| run_symbol(sym, bars, per_symbol_capital, cost_rate, cfg))
        .collect();    let starts: Vec<i64> = runs.iter().filter_map(|r| r.start_ts).collect();
    let global_start_ts = starts.iter().copied().max();
    let Some(global_start_ts) = global_start_ts else {
        return RotationBacktestResult {
            metrics: RotationBacktestMetrics {
                initial_usd: initial_capital,
                final_usd: initial_capital,
                total_return_pct: 0.0,
                apr_pct: 0.0,
                max_dd_pct: 0.0,
                sharpe: 0.0,
                trades_count: 0,
                rebalance_count: 0,
                fees_paid_usd: 0.0,
            },
            equity_curve: Vec::new(),
            yearly_returns: BTreeMap::new(),
            trades: Vec::new(),
            alerts: Vec::new(),
            notes: vec![format!(
                "DONCHIAN_4H: cần > {} nến 4H mỗi mã để warmup; dữ liệu hiện có chưa đủ.",
                cfg.warmup_bars.max(cfg.ema_slow)
            )],
        };
    };

    // Union timeline of all 4H timestamps >= warmup start across symbols.
    let mut ts_set: BTreeMap<i64, ()> = BTreeMap::new();
    for r in &runs {
        for ts in r.points.keys() {
            if *ts >= global_start_ts {
                ts_set.insert(*ts, ());
            }
        }
    }
    let all_ts: Vec<i64> = ts_set.into_keys().collect();

    let mut last_eq: Vec<f64> = vec![per_symbol_capital; n_sym];
    let mut last_cash: Vec<f64> = vec![per_symbol_capital; n_sym];
    let mut peak = initial_capital;
    let mut max_dd = 0.0_f64;
    let mut first_ts: Option<i64> = None;
    let mut last_ts: Option<i64> = None;
    let mut daily: Vec<RotationEquityPoint> = Vec::new();
    let mut last_day: Option<i64> = None;

    for ts in all_ts {
        for (i, r) in runs.iter().enumerate() {
            if let Some((eq, cash)) = r.points.get(&ts) {
                last_eq[i] = *eq;
                last_cash[i] = *cash;
            }
        }
        let total_eq: f64 = last_eq.iter().sum();
        let total_cash: f64 = last_cash.iter().sum();
        if total_eq > peak {
            peak = total_eq;
        }
        let dd = if peak > 0.0 {
            ((peak - total_eq) / peak * 100.0).max(0.0)
        } else {
            0.0
        };
        if dd > max_dd {
            max_dd = dd;
        }
        first_ts.get_or_insert(ts);
        last_ts = Some(ts);
        let day = ts.div_euclid(DAY_MS) * DAY_MS;
        let point = RotationEquityPoint {
            ts_ms: day,
            equity_usd: total_eq,
            drawdown_pct: dd,
            cash_weight: if total_eq > 0.0 {
                (total_cash / total_eq).clamp(0.0, 1.0)
            } else {
                1.0
            },
        };
        if last_day == Some(day) {
            if let Some(slot) = daily.last_mut() {
                *slot = point;
            }
        } else {
            last_day = Some(day);
            daily.push(point);
        }
    }

    let final_usd = daily
        .last()
        .map(|p| p.equity_usd)
        .unwrap_or(initial_capital);
    let total_return_pct = if initial_capital > 0.0 {
        (final_usd / initial_capital - 1.0) * 100.0
    } else {
        0.0
    };
    let first_ts = first_ts.unwrap_or(global_start_ts);
    let last_ts = last_ts.unwrap_or(first_ts);
    let years = (last_ts.saturating_sub(first_ts) as f64 / (365.0 * DAY_MS as f64)).max(0.0);
    let apr_pct = if years > 0.0 && final_usd > 0.0 && initial_capital > 0.0 {
        ((final_usd / initial_capital).powf(1.0 / years) - 1.0) * 100.0
    } else {
        0.0
    };

    // Daily close returns → annualized Sharpe (sqrt(365)).
    let daily_closes: Vec<f64> = daily.iter().map(|p| p.equity_usd).collect();
    let sharpe = if daily_closes.len() >= 3 {
        let rets: Vec<f64> = daily_closes
            .windows(2)
            .filter(|w| w[0] > 0.0 && w[1] > 0.0)
            .map(|w| w[1] / w[0] - 1.0)
            .collect();
        if rets.len() >= 2 {
            let n = rets.len() as f64;
            let mean = rets.iter().sum::<f64>() / n;
            let var = rets.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (n - 1.0);
            let sd = var.max(0.0).sqrt();
            if sd > 1e-12 { mean / sd * 365.0_f64.sqrt() } else { 0.0 }
        } else {
            0.0
        }
    } else {
        0.0
    };

    // Yearly returns from daily equity end-of-year closes.
    let mut year_end: BTreeMap<i32, f64> = BTreeMap::new();
    for p in &daily {
        let year = utc_year_from_day(p.ts_ms.div_euclid(DAY_MS));
        year_end.insert(year, p.equity_usd);
    }
    let mut yearly_returns: BTreeMap<String, f64> = BTreeMap::new();
    let mut prev = initial_capital;
    for (year, eq) in year_end {
        if prev > 0.0 {
            yearly_returns.insert(year.to_string(), (eq / prev - 1.0) * 100.0);
        }
        prev = eq;
    }

    let mut trades: Vec<RotationTrade> = Vec::new();
    let mut fees_paid = 0.0_f64;
    let mut entry_days: BTreeMap<i64, ()> = BTreeMap::new();
    for r in &mut runs {
        fees_paid += r.fees_paid;
        for t in &r.trades {
            if t.side == "BUY" {
                entry_days.insert(t.ts_ms.div_euclid(DAY_MS), ());
            }
        }
        trades.append(&mut r.trades);
    }
    trades.sort_by_key(|t| t.ts_ms);
    let trades_count = trades.len();
    let rebalance_count = entry_days.len();

    let notes = vec![
        format!(
            "DONCHIAN_4H: Donchian breakout {} (exit {}), EMA {}/{} trend filter, ATR{} × {:.1} trailing stop; equal-weight {} Crypto symbols, costs {:.0} bps/side.",
            cfg.entry_lookback,
            cfg.exit_lookback,
            cfg.ema_fast,
            cfg.ema_slow,
            cfg.atr_period,
            cfg.atr_mult,
            n_sym,
            cfg.cost_bps_per_side
        ),
        "Signals evaluated on closed 4H bars (prior-bar channels exclude current bar); fills at close or stop price.".to_string(),
    ];

    RotationBacktestResult {
        metrics: RotationBacktestMetrics {
            initial_usd: initial_capital,
            final_usd,
            total_return_pct,
            apr_pct,
            max_dd_pct: max_dd,
            sharpe,
            trades_count,
            rebalance_count,
            fees_paid_usd: fees_paid,
        },
        equity_curve: daily,
        yearly_returns,
        trades,
        alerts: Vec::new(),
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bar(ts_ms: i64, close: f64) -> CandleBar {
        CandleBar {
            ts_ms,
            open: close,
            high: close * 1.001,
            low: close * 0.999,
            close,
            volume: 1_000.0,
        }
    }

    #[test]
    fn donchian_enters_uptrend_exits_downtrend_and_reports_metrics() {
        let step = 4 * 3_600_000_i64;
        let start = 1_700_000_000_000_i64.div_euclid(DAY_MS) * DAY_MS;
        let mut candles = Vec::new();
        for i in 0..600i64 {
            let px = if i < 420 {
                100.0 * (1.0 + 0.004_f64).powf(i as f64)
            } else {
                100.0 * (1.0 + 0.004_f64).powf(420.0) * (1.0 - 0.006_f64).powf((i - 420) as f64)
            };
            candles.push(bar(start + i * step, px));
        }
        let series = vec![RotationSeries {
            symbol: "BTC-USDT".to_string(),
            candles,
        }];
        let res = run_donchian_4h_backtest(&series, &Donchian4HConfig::default());
        assert!(!res.equity_curve.is_empty());
        assert!(res.trades.iter().any(|t| t.reason == "DONCHIAN_ENTRY"));
        assert!(res.trades.iter().any(|t| t.side == "SELL"));
        assert!(res.metrics.initial_usd == 1_000.0);
        assert!(res.metrics.final_usd > 0.0);
        assert!(res.metrics.fees_paid_usd > 0.0);
        let daily = resample_4h_to_daily_series(&series);
        assert!(!daily[0].candles.is_empty());
    }

    #[test]
    fn donchian_short_history_returns_empty_curve_without_panic() {
        let series = vec![RotationSeries {
            symbol: "BTC-USDT".to_string(),
            candles: vec![bar(0, 100.0), bar(4 * 3_600_000, 101.0)],
        }];
        let res = run_donchian_4h_backtest(&series, &Donchian4HConfig::default());
        assert!(res.equity_curve.is_empty());
        assert_eq!(res.metrics.final_usd, 1_000.0);
    }
}

```


---

# crates/engine/src/v4_backtest.rs

```rust
//! V4 Realistic Backtester — Dynamic Slippage, Sqrt Impact, Intra-Bar Stop Precedence & Attribution.
//!
//! Fixes all V3 backtester flaws:
//! - Realistic dynamic slippage = `base_slip + vol_slip_mult * range_bps + impact_k * sqrt(Q / bar_liq)`
//! - Worst-case intra-bar stop precedence (HardSL / Chandelier evaluated BEFORE TakeProfit and BEFORE updating peak_price)
//! - Stop penetration & gap-down adverse slippage (never optimistic `bar.open.min(stop)`)
//! - Conservative TakeProfit penetration requirement (no positive gap windfall)
//! - L1+L2 gas default computed via `crate::gas::swap_cost_usd`
//! - True monotonic HWM peak equity tracking (no 10% DD peak reset)
//! - Full `PROJECT.md` §3 `/api/v4/backtest` metrics, underwater drawdown curve, and 4-regime attribution.

use serde::{Deserialize, Serialize};

use crate::gas::{swap_cost_usd, QUOTE_GAS_ESTIMATE_0P05};
use crate::v4_features::{CandleBar, V4_WARMUP_BARS};
use crate::v4_regime::V4Regime;
use crate::v4_sizing::V4SizingConfig;
use crate::v4_strategy::{V4Action, V4BarSnapshot, V4ExitReason, V4Strategy, V4StrategyConfig};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4BacktestConfig {
    pub pair: String,
    pub initial_capital_usd: f64,
    pub pool_fee_bps: f64,
    pub base_slip_bps: f64,
    pub vol_slip_mult: f64,
    pub impact_k_bps: f64,
    pub min_bar_liquidity_usd: f64,
    pub stop_penetration_mult: f64,
    pub gas_per_leg_usd: f64,
    pub max_slippage_bps: f64,
}

impl Default for V4BacktestConfig {
    fn default() -> Self {
        // Arbitrum One realistic L2 + L1 gas estimate from `crate::gas`
        let default_gas = swap_cost_usd(
            QUOTE_GAS_ESTIMATE_0P05,
            20_000_000,
            2_700.0,
            None,
            Some(10_000_000),
            None,
        );
        Self {
            pair: "ETH-USDT".to_string(),
            initial_capital_usd: 1_000.0,
            pool_fee_bps: 5.0,
            base_slip_bps: 2.0,
            vol_slip_mult: 0.03,
            impact_k_bps: 15.0,
            min_bar_liquidity_usd: 250_000.0,
            stop_penetration_mult: 0.10,
            gas_per_leg_usd: default_gas,
            max_slippage_bps: 50.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4BacktestMetrics {
    pub initial_usd: f64,
    pub final_usd: f64,
    pub total_return_pct: f64,
    pub apr_pct: f64,
    pub max_dd_pct: f64,
    pub calmar: f64,
    pub sharpe: f64,
    pub profit_factor: f64,
    pub win_rate_pct: f64,
    pub trades_count: usize,
    pub avg_hold_hours: f64,
    pub fees_paid_usd: f64,
    pub buy_hold_return_pct: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4EquityPoint {
    pub ts: i64,
    pub v4_equity_usd: f64,
    pub buy_hold_equity_usd: f64,
    pub drawdown_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4RegimeAttribution {
    pub regime: String,
    pub trades: usize,
    pub win_rate_pct: f64,
    pub net_pnl_usd: f64,
    pub avg_return_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4BacktestTrade {
    pub entry_ts: i64,
    pub exit_ts: i64,
    pub entry_regime: String,
    pub entry_px: f64,
    pub exit_px: f64,
    pub notional_usd: f64,
    pub fee_usd: f64,
    pub slippage_usd: f64,
    pub gas_usd: f64,
    pub net_pnl_usd: f64,
    pub pnl_pct: f64,
    pub hold_hours: f64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4BacktestResult {
    pub pair: String,
    pub bars: usize,
    pub warmup_required: usize,
    pub warmup_ready: bool,
    pub metrics: V4BacktestMetrics,
    pub equity_curve: Vec<V4EquityPoint>,
    pub regime_attribution: Vec<V4RegimeAttribution>,
    pub trades: Vec<V4BacktestTrade>,
    pub notes: Vec<String>,
}

#[derive(Debug, Clone, Copy)]
pub struct V4EntryFill {
    pub entry_px: f64,
    pub slip_bps: f64,
    pub entry_fee_usd: f64,
    pub entry_slip_usd: f64,
}

#[derive(Debug, Clone, Copy)]
pub struct V4ExitFill {
    pub exit_px: f64,
    pub slip_bps: f64,
    pub exit_fee_usd: f64,
    pub exit_slip_usd: f64,
}

#[derive(Debug, Clone)]
pub struct V4FillModel<'a> {
    pub cfg: &'a V4BacktestConfig,
}

impl<'a> V4FillModel<'a> {
    pub fn new(cfg: &'a V4BacktestConfig) -> Self {
        Self { cfg }
    }

    #[inline]
    pub fn range_bps(bar: &CandleBar) -> f64 {
        if bar.close.is_finite()
            && bar.close > 0.0
            && bar.high.is_finite()
            && bar.low.is_finite()
        {
            ((bar.high - bar.low).max(0.0) / bar.close) * 10_000.0
        } else {
            0.0
        }
    }

    #[inline]
    pub fn dynamic_slip_bps(&self, bar: &CandleBar, notional_usd: f64) -> f64 {
        let range_bps = Self::range_bps(bar);
        let vol = if bar.volume.is_finite() && bar.volume >= 0.0 {
            bar.volume
        } else {
            0.0
        };
        let close = if bar.close.is_finite() && bar.close > 0.0 {
            bar.close
        } else {
            0.0
        };
        let liq_usd = (vol * close).max(self.cfg.min_bar_liquidity_usd).max(1.0);
        let safe_notional = if notional_usd.is_finite() && notional_usd > 0.0 {
            notional_usd
        } else {
            0.0
        };
        let impact_bps = self.cfg.impact_k_bps * (safe_notional / liq_usd).sqrt();
        (self.cfg.base_slip_bps + self.cfg.vol_slip_mult * range_bps + impact_bps)
            .min(self.cfg.max_slippage_bps)
            .max(0.0)
    }

    pub fn fill_entry(&self, bar: &CandleBar, notional_usd: f64) -> V4EntryFill {
        let slip_bps = self.dynamic_slip_bps(bar, notional_usd);
        let entry_px = bar.close * (1.0 + slip_bps / 10_000.0);
        let entry_fee_usd = notional_usd * self.cfg.pool_fee_bps / 10_000.0;
        let entry_slip_usd = notional_usd * (slip_bps / 10_000.0);
        V4EntryFill {
            entry_px,
            slip_bps,
            entry_fee_usd,
            entry_slip_usd,
        }
    }

    pub fn fill_exit(
        &self,
        bar: &CandleBar,
        entry_px: f64,
        notional_usd: f64,
        reason: V4ExitReason,
        trigger_price: f64,
    ) -> V4ExitFill {
        let range_bps = Self::range_bps(bar);
        let est_exit_notional = if entry_px > 0.0 {
            notional_usd * (trigger_price / entry_px)
        } else {
            notional_usd
        };

        let (anchor_px, slip_bps, clamp_low) = match reason {
            V4ExitReason::HardStopLoss | V4ExitReason::ChandelierStop => {
                if bar.open <= trigger_price {
                    let pen_bps = if trigger_price > 0.0 {
                        (0.25 * ((trigger_price - bar.low).max(0.0) / trigger_price) * 10_000.0)
                            .min(35.0)
                    } else {
                        0.0
                    };
                    let total_slip =
                        self.cfg.base_slip_bps + self.cfg.vol_slip_mult * range_bps + pen_bps;
                    (bar.open, total_slip, true)
                } else {
                    let pen_bps = if trigger_price > 0.0 {
                        (self.cfg.stop_penetration_mult
                            * ((trigger_price - bar.low).max(0.0) / trigger_price)
                            * 10_000.0)
                            .min(35.0)
                    } else {
                        0.0
                    };
                    let total_slip =
                        self.cfg.base_slip_bps + self.cfg.vol_slip_mult * range_bps + pen_bps;
                    (trigger_price, total_slip, true)
                }
            }
            V4ExitReason::TakeProfit => (trigger_price, self.cfg.base_slip_bps, false),
            V4ExitReason::RegimeShield | V4ExitReason::TimeStop => {
                let s = self.dynamic_slip_bps(bar, est_exit_notional);
                (bar.close, s, false)
            }
        };

        let raw_exit_px = anchor_px * (1.0 - slip_bps / 10_000.0);
        let exit_px = if clamp_low {
            raw_exit_px.max(bar.low).max(1e-9)
        } else {
            raw_exit_px.max(1e-9)
        };
        let exit_notional = if entry_px > 0.0 {
            notional_usd * (exit_px / entry_px)
        } else {
            notional_usd
        };
        let exit_fee_usd = exit_notional * self.cfg.pool_fee_bps / 10_000.0;
        let exit_slip_usd = if anchor_px > 0.0 {
            exit_notional * ((anchor_px - exit_px) / anchor_px).max(0.0)
        } else {
            0.0
        };

        V4ExitFill {
            exit_px,
            slip_bps,
            exit_fee_usd,
            exit_slip_usd,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct OpenTrade {
    entry_ts: i64,
    entry_bar_idx: usize,
    entry_regime: V4Regime,
    entry_px: f64,
    notional_usd: f64,
    entry_fee_usd: f64,
    entry_slip_usd: f64,
}

/// Run full V4 backtest on 1H bars by precomputing causal snapshots once.
pub fn run_v4_backtest(
    bars: &[CandleBar],
    cfg: &V4BacktestConfig,
    strat_cfg: &V4StrategyConfig,
    sizing_cfg: &V4SizingConfig,
) -> V4BacktestResult {
    let snapshots = V4Strategy::precompute_snapshots(bars);
    run_v4_backtest_with_snapshots(&snapshots, cfg, strat_cfg, sizing_cfg)
}

#[inline]
fn sanitize_initial_capital(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(10.0, 1_000_000.0)
    } else {
        1_000.0
    }
}

#[inline]
fn bar_has_valid_ohlc(bar: &CandleBar) -> bool {
    bar.open.is_finite()
        && bar.open > 0.0
        && bar.high.is_finite()
        && bar.high > 0.0
        && bar.low.is_finite()
        && bar.low > 0.0
        && bar.close.is_finite()
        && bar.close > 0.0
}

#[inline]
fn sanitize_exit_bar(bar: &CandleBar, fallback_close: f64) -> CandleBar {
    let c = if bar.close.is_finite() && bar.close > 0.0 {
        bar.close
    } else {
        fallback_close
    };
    let o = if bar.open.is_finite() && bar.open > 0.0 {
        bar.open
    } else {
        c
    };
    let h = if bar.high.is_finite() && bar.high > 0.0 {
        bar.high.max(c)
    } else {
        c
    };
    let l = if bar.low.is_finite() && bar.low > 0.0 {
        bar.low.min(c)
    } else {
        c
    };
    let v = if bar.volume.is_finite() && bar.volume >= 0.0 {
        bar.volume
    } else {
        0.0
    };
    CandleBar {
        ts_ms: bar.ts_ms,
        open: o,
        high: h,
        low: l,
        close: c,
        volume: v,
    }
}

/// Online bar-by-bar backtest using `V4Strategy::step_bar` directly (zero precomputation).
/// Guaranteed bit-for-bit identical to `run_v4_backtest`.
pub fn run_v4_backtest_online(
    bars: &[CandleBar],
    cfg: &V4BacktestConfig,
    strat_cfg: &V4StrategyConfig,
    sizing_cfg: &V4SizingConfig,
) -> V4BacktestResult {
    let init_eq = sanitize_initial_capital(cfg.initial_capital_usd);
    let fill_model = V4FillModel::new(cfg);
    let mut strat = V4Strategy::new(*strat_cfg, *sizing_cfg);

    run_v4_backtest_driver(
        bars.len(),
        &mut strat,
        |i| bars[i],
        |st, i, eq, gas| st.step_bar(&bars[i], eq, gas),
        &fill_model,
        cfg,
        init_eq,
    )
}

/// Run full V4 backtest using precomputed `V4BarSnapshot` slice (shared fast path with WFO).
pub fn run_v4_backtest_with_snapshots(
    snapshots: &[V4BarSnapshot],
    cfg: &V4BacktestConfig,
    strat_cfg: &V4StrategyConfig,
    sizing_cfg: &V4SizingConfig,
) -> V4BacktestResult {
    let init_eq = sanitize_initial_capital(cfg.initial_capital_usd);
    let fill_model = V4FillModel::new(cfg);
    let mut strat = V4Strategy::new(*strat_cfg, *sizing_cfg);

    run_v4_backtest_driver(
        snapshots.len(),
        &mut strat,
        |i| snapshots[i].bar,
        |st, i, eq, gas| st.step_snapshot(&snapshots[i], eq, gas),
        &fill_model,
        cfg,
        init_eq,
    )
}

#[allow(clippy::too_many_arguments)]
fn run_v4_backtest_driver<FBar, FStep>(
    n_bars: usize,
    strat: &mut V4Strategy,
    get_bar: FBar,
    mut step_fn: FStep,
    fill_model: &V4FillModel<'_>,
    cfg: &V4BacktestConfig,
    init_eq: f64,
) -> V4BacktestResult
where
    FBar: Fn(usize) -> CandleBar,
    FStep: FnMut(&mut V4Strategy, usize, f64, f64) -> crate::v4_strategy::V4BarEvaluation,
{
    let mut realized_equity = init_eq;
    let mut peak_equity = init_eq;
    let mut max_dd_pct = 0.0_f64;
    let mut fees_paid_usd = 0.0_f64;
    let mut open_trade: Option<OpenTrade> = None;
    let mut trades: Vec<V4BacktestTrade> = Vec::new();
    let mut equity_curve: Vec<V4EquityPoint> = Vec::with_capacity(n_bars);
    let mut notes: Vec<String> = Vec::new();

    let safe_gas_leg = if cfg.gas_per_leg_usd.is_finite() && cfg.gas_per_leg_usd >= 0.0 {
        cfg.gas_per_leg_usd
    } else {
        0.0
    };
    let mut first_valid_close: Option<f64> = None;
    let mut last_valid_close: Option<f64> = None;

    for i in 0..n_bars {
        let bar = get_bar(i);
        let valid_close = if bar.close.is_finite() && bar.close > 0.0 {
            Some(bar.close)
        } else {
            None
        };
        if let Some(c) = valid_close {
            if first_valid_close.is_none() {
                first_valid_close = Some(c);
            }
            last_valid_close = Some(c);
        }
        let bh_close = valid_close.or(last_valid_close);
        let buy_hold_equity_usd = match (first_valid_close, bh_close) {
            (Some(fc), Some(c)) if fc > 0.0 => init_eq * (c / fc),
            _ => init_eq,
        };

        // Current MTM equity entering bar evaluation
        let pre_mtm_eq = match open_trade {
            Some(t) if t.entry_px > 0.0 => {
                let mtm_close = bh_close.unwrap_or(t.entry_px);
                (realized_equity
                    + t.notional_usd * (mtm_close / t.entry_px - 1.0)
                    - t.entry_fee_usd
                    - safe_gas_leg)
                    .max(0.0)
            }
            _ => realized_equity,
        };

        let eval = step_fn(strat, i, pre_mtm_eq, cfg.gas_per_leg_usd);
        match eval.action {
            V4Action::Buy {
                regime,
                notional_usd,
                hard_sl_bps,
                planned_tp_bps,
                is_range_mr,
                ..
            } => {
                if open_trade.is_none()
                    && notional_usd.is_finite()
                    && notional_usd > 0.0
                    && bar_has_valid_ohlc(&bar)
                {
                    let fill = fill_model.fill_entry(&bar, notional_usd);
                    strat.confirm_buy(
                        fill.entry_px,
                        notional_usd,
                        hard_sl_bps,
                        planned_tp_bps,
                        is_range_mr,
                        regime,
                    );
                    open_trade = Some(OpenTrade {
                        entry_ts: bar.ts_ms,
                        entry_bar_idx: i,
                        entry_regime: regime,
                        entry_px: fill.entry_px,
                        notional_usd,
                        entry_fee_usd: fill.entry_fee_usd,
                        entry_slip_usd: fill.entry_slip_usd,
                    });
                }
            }
            V4Action::Exit {
                reason,
                trigger_price,
                ..
            } => {
                if let Some(t) = open_trade.take() {
                    let fallback_px = bh_close.unwrap_or(t.entry_px);
                    let exit_bar = sanitize_exit_bar(&bar, fallback_px);
                    let safe_trigger = if trigger_price.is_finite() && trigger_price > 0.0 {
                        trigger_price
                    } else {
                        fallback_px
                    };
                    let exit_fill = fill_model.fill_exit(
                        &exit_bar,
                        t.entry_px,
                        t.notional_usd,
                        reason,
                        safe_trigger,
                    );
                    let exit_notional = if t.entry_px > 0.0 {
                        t.notional_usd * (exit_fill.exit_px / t.entry_px)
                    } else {
                        t.notional_usd
                    };
                    let fee_usd = t.entry_fee_usd + exit_fill.exit_fee_usd;
                    let gas_usd = 2.0 * safe_gas_leg;
                    let slippage_usd = t.entry_slip_usd + exit_fill.exit_slip_usd;
                    let net_pnl_usd = (exit_notional - t.notional_usd) - fee_usd - gas_usd;
                    let net_ret_ratio = if t.notional_usd > 0.0 {
                        net_pnl_usd / t.notional_usd
                    } else {
                        0.0
                    };
                    realized_equity = (realized_equity + net_pnl_usd).max(0.0);
                    fees_paid_usd += fee_usd + gas_usd;
                    strat.confirm_exit(reason, net_ret_ratio);

                    trades.push(V4BacktestTrade {
                        entry_ts: t.entry_ts,
                        exit_ts: bar.ts_ms,
                        entry_regime: t.entry_regime.as_str().to_string(),
                        entry_px: t.entry_px,
                        exit_px: exit_fill.exit_px,
                        notional_usd: t.notional_usd,
                        fee_usd,
                        slippage_usd,
                        gas_usd,
                        net_pnl_usd,
                        pnl_pct: net_ret_ratio * 100.0,
                        hold_hours: (i.saturating_sub(t.entry_bar_idx)) as f64,
                        reason: reason.as_str().to_string(),
                    });
                }
            }
            V4Action::HoldPosition { .. }
            | V4Action::WaitCashShield { .. }
            | V4Action::NoTrade { .. } => {}
        }

        let v4_equity_usd = match open_trade {
            Some(t) if t.entry_px > 0.0 => {
                let mtm_close = bh_close.unwrap_or(t.entry_px);
                (realized_equity
                    + t.notional_usd * (mtm_close / t.entry_px - 1.0)
                    - t.entry_fee_usd
                    - safe_gas_leg)
                    .max(0.0)
            }
            _ => realized_equity,
        };

        if v4_equity_usd > peak_equity {
            peak_equity = v4_equity_usd;
        }
        let drawdown_pct = if peak_equity > 0.0 {
            ((peak_equity - v4_equity_usd) / peak_equity * 100.0).max(0.0)
        } else {
            0.0
        };
        if i + 1 >= V4_WARMUP_BARS && drawdown_pct > max_dd_pct {
            max_dd_pct = drawdown_pct;
        }

        equity_curve.push(V4EquityPoint {
            ts: bar.ts_ms,
            v4_equity_usd,
            buy_hold_equity_usd,
            drawdown_pct,
        });
    }

    if open_trade.is_some() {
        notes.push(
            "An open V4 position remains active at the end of the backtest window (marked to market at last close)."
                .to_string(),
        );
    }

    let final_usd = equity_curve
        .last()
        .map(|p| p.v4_equity_usd)
        .unwrap_or(init_eq);
    let buy_hold_final_usd = equity_curve
        .last()
        .map(|p| p.buy_hold_equity_usd)
        .unwrap_or(init_eq);
    let total_return_pct = (final_usd / init_eq - 1.0) * 100.0;
    let buy_hold_return_pct = (buy_hold_final_usd / init_eq - 1.0) * 100.0;

    let tradeable_bars = if n_bars > V4_WARMUP_BARS {
        n_bars - V4_WARMUP_BARS
    } else {
        n_bars
    };
    let years = tradeable_bars as f64 / 8760.0;
    let apr_pct = if years >= (1.0 / 365.0) && final_usd > 0.0 {
        ((final_usd / init_eq).powf(1.0 / years) - 1.0) * 100.0
    } else {
        0.0
    };

    let calmar = if max_dd_pct > 1e-6 {
        apr_pct / max_dd_pct
    } else if apr_pct > 0.0 {
        99.99
    } else {
        0.0
    };

    // Daily Sharpe on post-warmup non-overlapping 24-bar chunks
    let start_eq_idx = V4_WARMUP_BARS.saturating_sub(1).min(equity_curve.len());
    let sharpe = compute_daily_sharpe_from_curve(&equity_curve[start_eq_idx..]);

    let trades_count = trades.len();
    let wins = trades.iter().filter(|t| t.net_pnl_usd > 0.0).count();
    let win_rate_pct = if trades_count > 0 {
        wins as f64 / trades_count as f64 * 100.0
    } else {
        0.0
    };
    let gross_profit: f64 = trades
        .iter()
        .filter(|t| t.net_pnl_usd > 0.0)
        .map(|t| t.net_pnl_usd)
        .sum();
    let gross_loss: f64 = trades
        .iter()
        .filter(|t| t.net_pnl_usd < 0.0)
        .map(|t| -t.net_pnl_usd)
        .sum();
    let profit_factor = if gross_loss > 0.0 {
        gross_profit / gross_loss
    } else if gross_profit > 0.0 {
        999.99
    } else {
        0.0
    };
    let avg_hold_hours = if trades_count > 0 {
        trades.iter().map(|t| t.hold_hours).sum::<f64>() / trades_count as f64
    } else {
        0.0
    };

    let regime_attribution = build_regime_attribution(&trades);

    V4BacktestResult {
        pair: cfg.pair.clone(),
        bars: n_bars,
        warmup_required: V4_WARMUP_BARS,
        warmup_ready: n_bars >= V4_WARMUP_BARS,
        metrics: V4BacktestMetrics {
            initial_usd: init_eq,
            final_usd,
            total_return_pct,
            apr_pct,
            max_dd_pct,
            calmar,
            sharpe,
            profit_factor,
            win_rate_pct,
            trades_count,
            avg_hold_hours,
            fees_paid_usd,
            buy_hold_return_pct,
        },
        equity_curve,
        regime_attribution,
        trades,
        notes,
    }
}

fn build_regime_attribution(trades: &[V4BacktestTrade]) -> Vec<V4RegimeAttribution> {
    let regimes = [
        V4Regime::TrendUp,
        V4Regime::RangeMr,
        V4Regime::VolExpansion,
        V4Regime::BearShield,
    ];
    regimes
        .iter()
        .map(|r| {
            let label = r.as_str();
            let matching: Vec<&V4BacktestTrade> =
                trades.iter().filter(|t| t.entry_regime == label).collect();
            let count = matching.len();
            let wins = matching.iter().filter(|t| t.net_pnl_usd > 0.0).count();
            let net_pnl_usd: f64 = matching.iter().map(|t| t.net_pnl_usd).sum();
            let avg_return_pct = if count > 0 {
                matching.iter().map(|t| t.pnl_pct).sum::<f64>() / count as f64
            } else {
                0.0
            };
            V4RegimeAttribution {
                regime: label.to_string(),
                trades: count,
                win_rate_pct: if count > 0 {
                    wins as f64 / count as f64 * 100.0
                } else {
                    0.0
                },
                net_pnl_usd,
                avg_return_pct,
            }
        })
        .collect()
}

pub(crate) fn compute_daily_sharpe_from_curve(curve: &[V4EquityPoint]) -> f64 {
    if curve.len() < 48 {
        return 0.0;
    }
    let mut daily_rets = Vec::with_capacity(curve.len() / 24 + 1);
    let mut prev_eq = curve[0].v4_equity_usd;
    let mut idx = 24;
    while idx < curve.len() {
        let eq = curve[idx].v4_equity_usd;
        if prev_eq > 0.0 {
            daily_rets.push(eq / prev_eq - 1.0);
        }
        prev_eq = eq;
        idx += 24;
    }
    annualized_sharpe(&daily_rets)
}

pub(crate) fn annualized_sharpe(daily_rets: &[f64]) -> f64 {
    let n = daily_rets.len();
    if n < 2 {
        return 0.0;
    }
    let mean = daily_rets.iter().sum::<f64>() / (n as f64);
    let var = daily_rets
        .iter()
        .map(|&r| {
            let d = r - mean;
            d * d
        })
        .sum::<f64>()
        / ((n - 1) as f64);
    let sd = var.sqrt();
    if sd <= 1e-12 {
        0.0
    } else {
        (mean / sd) * 365.0_f64.sqrt()
    }
}

#[derive(Debug, Clone)]
pub(crate) struct WindowSimOutcome {
    pub daily_sharpe: f64,
    pub annualized_sharpe: f64,
    pub max_dd_pct: f64,
    pub return_pct: f64,
    pub trades_count: usize,
    pub equity_factors: Vec<f64>,
}

/// Zero-bloat window runner for WFO IS/OOS folds over precomputed snapshots.
/// Always starts flat with `equity_factor = 1.0` and closes any open position at `end_idx - 1`
/// so IS/OOS fold boundaries never leak open positions across purge gaps.
#[allow(clippy::too_many_arguments)]
pub(crate) fn run_v4_window(
    snapshots: &[V4BarSnapshot],
    start_idx: usize,
    end_idx: usize,
    initial_capital_usd: f64,
    cfg: &V4BacktestConfig,
    strat_cfg: &V4StrategyConfig,
    sizing_cfg: &V4SizingConfig,
    record_equity_factors: bool,
    scratch_daily: &mut Vec<f64>,
) -> WindowSimOutcome {
    let initial_capital_usd = sanitize_initial_capital(initial_capital_usd);
    let safe_gas_leg = if cfg.gas_per_leg_usd.is_finite() && cfg.gas_per_leg_usd >= 0.0 {
        cfg.gas_per_leg_usd
    } else {
        0.0
    };
    let fill_model = V4FillModel::new(cfg);
    let mut strat = V4Strategy::new(*strat_cfg, *sizing_cfg);
    let mut realized_equity = initial_capital_usd;
    let mut peak_equity = initial_capital_usd;
    let mut max_dd_pct = 0.0_f64;
    let mut open_trade: Option<OpenTrade> = None;
    let mut trades_count = 0usize;
    let mut last_valid_close: Option<f64> = None;

    scratch_daily.clear();
    let mut equity_factors = if record_equity_factors {
        Vec::with_capacity(end_idx.saturating_sub(start_idx))
    } else {
        Vec::new()
    };

    let mut day_anchor_eq = initial_capital_usd;
    let mut bars_in_day = 0usize;

    for (rel_i, i) in (start_idx..end_idx).enumerate() {
        let snap = &snapshots[i];
        let bar = &snap.bar;
        let valid_close = if bar.close.is_finite() && bar.close > 0.0 {
            last_valid_close = Some(bar.close);
            Some(bar.close)
        } else {
            last_valid_close
        };

        let pre_mtm_eq = match open_trade {
            Some(t) if t.entry_px > 0.0 => {
                let mtm_close = valid_close.unwrap_or(t.entry_px);
                (realized_equity
                    + t.notional_usd * (mtm_close / t.entry_px - 1.0)
                    - t.entry_fee_usd
                    - safe_gas_leg)
                    .max(0.0)
            }
            _ => realized_equity,
        };

        let eval = strat.step_snapshot(snap, pre_mtm_eq, cfg.gas_per_leg_usd);
        match eval.action {
            V4Action::Buy {
                regime,
                notional_usd,
                hard_sl_bps,
                planned_tp_bps,
                is_range_mr,
                ..
            } => {
                // Force flat in final bar of window so no unclosed position carries past fold end
                if open_trade.is_none()
                    && i + 1 < end_idx
                    && notional_usd.is_finite()
                    && notional_usd > 0.0
                    && bar_has_valid_ohlc(bar)
                {
                    let fill = fill_model.fill_entry(bar, notional_usd);
                    strat.confirm_buy(
                        fill.entry_px,
                        notional_usd,
                        hard_sl_bps,
                        planned_tp_bps,
                        is_range_mr,
                        regime,
                    );
                    open_trade = Some(OpenTrade {
                        entry_ts: bar.ts_ms,
                        entry_bar_idx: i,
                        entry_regime: regime,
                        entry_px: fill.entry_px,
                        notional_usd,
                        entry_fee_usd: fill.entry_fee_usd,
                        entry_slip_usd: fill.entry_slip_usd,
                    });
                }
            }
            V4Action::Exit {
                reason,
                trigger_price,
                ..
            } => {
                if let Some(t) = open_trade.take() {
                    let fallback_px = valid_close.unwrap_or(t.entry_px);
                    let exit_bar = sanitize_exit_bar(bar, fallback_px);
                    let safe_trigger = if trigger_price.is_finite() && trigger_price > 0.0 {
                        trigger_price
                    } else {
                        fallback_px
                    };
                    let exit_fill = fill_model.fill_exit(
                        &exit_bar,
                        t.entry_px,
                        t.notional_usd,
                        reason,
                        safe_trigger,
                    );
                    let exit_notional = if t.entry_px > 0.0 {
                        t.notional_usd * (exit_fill.exit_px / t.entry_px)
                    } else {
                        t.notional_usd
                    };
                    let fee_usd = t.entry_fee_usd + exit_fill.exit_fee_usd;
                    let gas_usd = 2.0 * safe_gas_leg;
                    let net_pnl_usd = (exit_notional - t.notional_usd) - fee_usd - gas_usd;
                    let net_ret = if t.notional_usd > 0.0 {
                        net_pnl_usd / t.notional_usd
                    } else {
                        0.0
                    };
                    realized_equity = (realized_equity + net_pnl_usd).max(0.0);
                    strat.confirm_exit(reason, net_ret);
                    trades_count += 1;
                }
            }
            V4Action::HoldPosition { .. }
            | V4Action::WaitCashShield { .. }
            | V4Action::NoTrade { .. } => {}
        }

        // If at the final bar of the window and still holding, close cleanly at bar.close
        if i + 1 == end_idx {
            if let Some(t) = open_trade.take() {
                let fallback_px = valid_close.unwrap_or(t.entry_px);
                let exit_bar = sanitize_exit_bar(bar, fallback_px);
                let exit_fill = fill_model.fill_exit(
                    &exit_bar,
                    t.entry_px,
                    t.notional_usd,
                    V4ExitReason::RegimeShield,
                    exit_bar.close,
                );
                let exit_notional = if t.entry_px > 0.0 {
                    t.notional_usd * (exit_fill.exit_px / t.entry_px)
                } else {
                    t.notional_usd
                };
                let fee_usd = t.entry_fee_usd + exit_fill.exit_fee_usd;
                let gas_usd = 2.0 * safe_gas_leg;
                let net_pnl_usd = (exit_notional - t.notional_usd) - fee_usd - gas_usd;
                realized_equity = (realized_equity + net_pnl_usd).max(0.0);
                trades_count += 1;
            }
        }

        let eq = match open_trade {
            Some(t) if t.entry_px > 0.0 => {
                let mtm_close = valid_close.unwrap_or(t.entry_px);
                (realized_equity
                    + t.notional_usd * (mtm_close / t.entry_px - 1.0)
                    - t.entry_fee_usd
                    - safe_gas_leg)
                    .max(0.0)
            }
            _ => realized_equity,
        };

        if eq > peak_equity {
            peak_equity = eq;
        }
        if peak_equity > 0.0 {
            let dd = (peak_equity - eq) / peak_equity * 100.0;
            if dd > max_dd_pct {
                max_dd_pct = dd;
            }
        }

        if record_equity_factors {
            equity_factors.push(eq / initial_capital_usd);
        }

        bars_in_day += 1;
        if bars_in_day == 24 || rel_i + 1 == end_idx - start_idx {
            if day_anchor_eq > 0.0 && bars_in_day == 24 {
                scratch_daily.push(eq / day_anchor_eq - 1.0);
                day_anchor_eq = eq;
            }
            bars_in_day = 0;
        }
    }

    let final_eq = equity_factors
        .last()
        .map(|f| f * initial_capital_usd)
        .unwrap_or(realized_equity);
    let return_pct = (final_eq / initial_capital_usd - 1.0) * 100.0;

    let ann_sharpe = annualized_sharpe(scratch_daily);
    let daily_sharpe = ann_sharpe / 365.0_f64.sqrt();

    WindowSimOutcome {
        daily_sharpe,
        annualized_sharpe: ann_sharpe,
        max_dd_pct,
        return_pct,
        trades_count,
        equity_factors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_model_enforces_stop_precedence_and_accounting_invariant() {
        let cfg = V4BacktestConfig::default();
        let fm = V4FillModel::new(&cfg);
        let bar = CandleBar {
            ts_ms: 1_762_012_800_000,
            open: 2000.0,
            high: 2050.0,
            low: 1920.0,
            close: 1980.0,
            volume: 1000.0,
        };

        let entry = fm.fill_entry(&bar, 500.0);
        assert!(entry.entry_px > bar.close);

        // Intra-bar stop pierce fills strictly worse than eff_stop
        let eff_stop = 1950.0;
        let stop_fill = fm.fill_exit(&bar, entry.entry_px, 500.0, V4ExitReason::HardStopLoss, eff_stop);
        assert!(
            stop_fill.exit_px < eff_stop && stop_fill.exit_px >= bar.low,
            "stop fill {} should be in [low={}, eff_stop={})",
            stop_fill.exit_px,
            bar.low,
            eff_stop
        );

        let exit_notional = 500.0 * (stop_fill.exit_px / entry.entry_px);
        let gross = exit_notional - 500.0;
        let fees = entry.entry_fee_usd + stop_fill.exit_fee_usd;
        let gas = 2.0 * cfg.gas_per_leg_usd;
        let net = gross - fees - gas;
        assert!((gross - net - fees - gas).abs() < 1e-12);
    }
}

```


---

# crates/engine/src/v4_wfo.rs

```rust
//! V4 Rolling Purged Walk-Forward Optimization (WFO) & Deflated Sharpe Ratio (DSR).
//!
//! Hardware-bounded for Intel N6000 / 4GB RAM:
//! - Max `WFO_MAX_THREADS = 2` via `std::thread::scope` + `AtomicUsize` (zero `rayon` dependency)
//! - Deterministic 4D Sobol low-discrepancy sampler (`N = 32 <= 36` trials)
//! - Precomputed causal `O(N)` snapshots shared read-only across threads (`< 5 MB` heap)
//! - Purged `48h` gap between IS (`2160h`) and OOS (`720h`) folds
//! - Bailey & López de Prado (2014) DSR on stitched daily OOS returns using pure-Rust Acklam
//!   inverse normal CDF & Abramowitz-Stegun normal CDF.

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::v4_backtest::{annualized_sharpe, run_v4_window, V4BacktestConfig};
use crate::v4_features::{CandleBar, V4_WARMUP_BARS};
use crate::v4_sizing::V4SizingConfig;
use crate::v4_strategy::{V4BarSnapshot, V4Strategy, V4StrategyConfig};

pub const WFO_IS_BARS: usize = 2160;
pub const WFO_PURGE_BARS: usize = 48;
pub const WFO_OOS_BARS: usize = 720;
pub const WFO_STEP_BARS: usize = 720;
pub const WFO_MAX_TRIALS: usize = 32;
pub const WFO_MAX_THREADS: usize = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4WfoConfig {
    pub is_bars: usize,
    pub purge_bars: usize,
    pub oos_bars: usize,
    pub step_bars: usize,
    pub num_trials: usize,
    pub max_threads: usize,
    pub initial_capital_usd: f64,
}

impl Default for V4WfoConfig {
    fn default() -> Self {
        Self {
            is_bars: WFO_IS_BARS,
            purge_bars: WFO_PURGE_BARS,
            oos_bars: WFO_OOS_BARS,
            step_bars: WFO_STEP_BARS,
            num_trials: WFO_MAX_TRIALS,
            max_threads: WFO_MAX_THREADS,
            initial_capital_usd: 1_000.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4WfoTrialParams {
    pub target_vol_pct: f64,
    pub trail_activate_bps: f64,
    pub sl_atr_mult: f64,
    pub chandelier_atr_mult: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4WfoFold {
    pub fold_index: usize,
    pub is_start_ts: i64,
    pub is_end_ts: i64,
    pub oos_start_ts: i64,
    pub oos_end_ts: i64,
    pub selected_params: V4WfoTrialParams,
    pub is_sharpe: f64,
    pub oos_sharpe: f64,
    pub oos_return_pct: f64,
    pub oos_max_dd_pct: f64,
    pub oos_trades: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4WfoEquityPoint {
    pub ts: i64,
    pub oos_equity_usd: f64,
    pub drawdown_pct: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4WfoResult {
    pub dsr: f64,
    pub oos_is_sharpe: f64,
    pub profitable_folds_pct: f64,
    pub max_fold_dd_pct: f64,
    pub total_folds: usize,
    pub num_trials: usize,
    pub threads_used: usize,
    pub elapsed_ms: u64,
    pub oos_total_sharpe: f64,
    pub folds: Vec<V4WfoFold>,
    pub oos_equity_curve: Vec<V4WfoEquityPoint>,
}

/// Pure-Rust Normal CDF $\Phi(z)$ via Abramowitz & Stegun 7.1.26 (`|err| < 1.5e-7`).
pub fn norm_cdf(z: f64) -> f64 {
    if z.is_nan() {
        return f64::NAN;
    }
    if !z.is_finite() {
        return if z.is_sign_positive() { 1.0 } else { 0.0 };
    }
    let x = z / std::f64::consts::SQRT_2;
    let sign = if x < 0.0 { -1.0 } else { 1.0 };
    let ax = x.abs();
    let t = 1.0 / (1.0 + 0.3275911 * ax);
    let y = 1.0
        - (((((1.061405429 * t - 1.453152027) * t) + 1.421413741) * t - 0.284496736) * t
            + 0.254829592)
            * t
            * (-ax * ax).exp();
    0.5 * (1.0 + sign * y)
}

/// Pure-Rust Inverse Normal CDF $\Phi^{-1}(p)$ via Acklam rational approximation (`|err| < 2.6e-9`).
pub fn norm_ppf(p: f64) -> f64 {
    if p.is_nan() {
        return f64::NAN;
    }
    if p <= 0.0 {
        return f64::NEG_INFINITY;
    }
    if p >= 1.0 {
        return f64::INFINITY;
    }
    const A: [f64; 6] = [
        -3.969683028665376e+01,
        2.209460984245205e+02,
        -2.759285104469687e+02,
        1.383577518672690e+02,
        -3.066479806614716e+01,
        2.506628277459239e+00,
    ];
    const B: [f64; 5] = [
        -5.447609879822406e+01,
        1.615858368580409e+02,
        -1.556989798598866e+02,
        6.680131188771972e+01,
        -1.328068155288572e+01,
    ];
    const C: [f64; 6] = [
        -7.784894002430293e-03,
        -3.223964580411365e-01,
        -2.400758277161838e+00,
        -2.549732539343734e+00,
        4.374664141464968e+00,
        2.938163982698783e+00,
    ];
    const D: [f64; 4] = [
        7.784695709041462e-03,
        3.224671290700398e-01,
        2.445134137142996e+00,
        3.754408661907416e+00,
    ];

    const P_LOW: f64 = 0.02425;
    const P_HIGH: f64 = 1.0 - P_LOW;

    if p < P_LOW {
        let q = (-2.0 * p.ln()).sqrt();
        (((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    } else if p <= P_HIGH {
        let q = p - 0.5;
        let r = q * q;
        (((((A[0] * r + A[1]) * r + A[2]) * r + A[3]) * r + A[4]) * r + A[5]) * q
            / (((((B[0] * r + B[1]) * r + B[2]) * r + B[3]) * r + B[4]) * r + 1.0)
    } else {
        let q = (-2.0 * (1.0 - p).ln()).sqrt();
        -(((((C[0] * q + C[1]) * q + C[2]) * q + C[3]) * q + C[4]) * q + C[5])
            / ((((D[0] * q + D[1]) * q + D[2]) * q + D[3]) * q + 1.0)
    }
}

/// Deterministic 4D Sobol low-discrepancy point in `[0, 1)^4`.
/// `idx == 0` yields `(0.5, 0.5, 0.5, 0.5)` (default baseline prior);
/// `idx >= 1` yields Gray-code Sobol points using standard primitive polynomials.
pub fn sobol_4d(idx: usize) -> [f64; 4] {
    if idx == 0 {
        return [0.5, 0.5, 0.5, 0.5];
    }
    // Direction numbers for dims 0..3 (dim 0: v_k = 1<<(31-k), dim 1: x+1 m=[1], dim 2: x^2+x+1 m=[1,3], dim 3: x^3+x+1 m=[1,1,5])
    let mut dirs = [[0u32; 32]; 4];
    for k in 0..32 {
        dirs[0][k] = 1u32 << (31 - k);
    }
    // Dim 1: deg 1, poly = 0 (coeffs [1]), m = [1]
    dirs[1][0] = 1u32 << 31;
    for k in 1..32 {
        dirs[1][k] = dirs[1][k - 1] ^ (dirs[1][k - 1] >> 1);
    }
    // Dim 2: deg 2, poly = 1 (x^2 + x + 1), m = [1, 3]
    dirs[2][0] = 1u32 << 31;
    dirs[2][1] = 3u32 << 30;
    for k in 2..32 {
        dirs[2][k] = dirs[2][k - 2] ^ (dirs[2][k - 2] >> 2) ^ dirs[2][k - 1];
    }
    // Dim 3: deg 3, poly = 1 (x^3 + x + 1), m = [1, 1, 5]
    dirs[3][0] = 1u32 << 31;
    dirs[3][1] = 1u32 << 30;
    dirs[3][2] = 5u32 << 29;
    for k in 3..32 {
        dirs[3][k] = dirs[3][k - 3] ^ (dirs[3][k - 3] >> 3) ^ dirs[3][k - 2];
    }

    let mut out = [0.0_f64; 4];
    let g = (idx as u32) ^ ((idx as u32) >> 1);
    for d in 0..4 {
        let mut x = 0u32;
        let mut mask = g;
        let mut bit = 0usize;
        while mask != 0 && bit < 32 {
            if (mask & 1) != 0 {
                x ^= dirs[d][bit];
            }
            mask >>= 1;
            bit += 1;
        }
        out[d] = (x as f64) / 4_294_967_296.0;
    }
    out
}

pub fn build_sobol_trials(num_trials: usize) -> Vec<V4WfoTrialParams> {
    let n = num_trials.clamp(1, 36);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let u = sobol_4d(i);
        out.push(V4WfoTrialParams {
            target_vol_pct: 15.0 + 7.0 * u[0],          // [15.0, 22.0], center 18.5
            trail_activate_bps: 220.0 + 200.0 * u[1],   // [220.0, 420.0], center 320.0
            sl_atr_mult: 2.2 + 1.2 * u[2],              // [2.2, 3.4], center 2.8
            chandelier_atr_mult: 2.0 + 1.6 * u[3],      // [2.0, 3.6], center 2.8
        });
    }
    out
}

/// Compute Bailey & López de Prado (2014) Deflated Sharpe Ratio on daily OOS returns.
/// Uses **total** (non-excess) sample kurtosis $\hat{\gamma}_4$.
pub fn compute_deflated_sharpe_ratio(
    daily_oos_returns: &[f64],
    trial_is_daily_sharpes: &[f64],
    num_trials: usize,
) -> f64 {
    let t = daily_oos_returns.len();
    if t < 3 || daily_oos_returns.iter().any(|r| !r.is_finite()) {
        return 0.0;
    }
    let n_trials = num_trials.max(1);
    let tf = t as f64;
    let mean = daily_oos_returns.iter().sum::<f64>() / tf;
    let sum_sq: f64 = daily_oos_returns
        .iter()
        .map(|&r| {
            let d = r - mean;
            d * d
        })
        .sum();
    let var_sample = sum_sq / (tf - 1.0);
    let sd_sample = var_sample.sqrt();
    if !sd_sample.is_finite() || sd_sample <= 1e-12 {
        return 0.0;
    }
    let sr_hat = mean / sd_sample;

    let var_pop = (sum_sq / tf).max(1e-24);
    let sd_pop = var_pop.sqrt();
    let gamma3 = daily_oos_returns
        .iter()
        .map(|&r| ((r - mean) / sd_pop).powi(3))
        .sum::<f64>()
        / tf;
    let gamma4 = daily_oos_returns
        .iter()
        .map(|&r| ((r - mean) / sd_pop).powi(4))
        .sum::<f64>()
        / tf;

    if n_trials > 1 && trial_is_daily_sharpes.iter().any(|s| !s.is_finite()) {
        return 0.0;
    }
    let sr0 = if n_trials <= 1 || trial_is_daily_sharpes.len() < 2 {
        0.0
    } else {
        let m_sr = trial_is_daily_sharpes.iter().sum::<f64>() / (trial_is_daily_sharpes.len() as f64);
        let v_sr = trial_is_daily_sharpes
            .iter()
            .map(|&s| {
                let d = s - m_sr;
                d * d
            })
            .sum::<f64>()
            / ((trial_is_daily_sharpes.len() - 1) as f64);
        if !v_sr.is_finite() {
            0.0
        } else {
            const EULER_GAMMA: f64 = 0.5772156649015329;
            let p1 = (1.0 - 1.0 / (n_trials as f64)).clamp(1e-9, 1.0 - 1e-9);
            let p2 = (1.0 - 1.0 / ((n_trials as f64) * std::f64::consts::E)).clamp(1e-9, 1.0 - 1e-9);
            let e_max_z = (1.0 - EULER_GAMMA) * norm_ppf(p1) + EULER_GAMMA * norm_ppf(p2);
            v_sr.max(0.0).sqrt() * e_max_z
        }
    };

    let denom_sq = (1.0 - gamma3 * sr_hat + ((gamma4 - 1.0) / 4.0) * sr_hat * sr_hat).max(1e-12);
    let z_dsr = ((sr_hat - sr0) * (tf - 1.0).sqrt()) / denom_sq.sqrt();
    if z_dsr.is_nan() {
        return 0.0;
    }
    norm_cdf(z_dsr).clamp(0.0, 1.0)
}

#[derive(Debug, Clone)]
struct FoldWindow {
    fold_index: usize,
    is_start: usize,
    is_end: usize,
    oos_start: usize,
    oos_end: usize,
}

#[derive(Debug, Clone)]
struct FoldOutcome {
    fold: V4WfoFold,
    trial_is_daily_sharpes: Vec<f64>,
    oos_daily_returns: Vec<f64>,
    oos_equity_factors: Vec<f64>,
}

pub fn run_v4_wfo(
    bars: &[CandleBar],
    wfo_cfg: &V4WfoConfig,
    bt_cfg: &V4BacktestConfig,
    base_strat_cfg: &V4StrategyConfig,
    base_sizing_cfg: &V4SizingConfig,
) -> V4WfoResult {
    run_v4_wfo_with_progress(bars, wfo_cfg, bt_cfg, base_strat_cfg, base_sizing_cfg, None)
}

pub fn run_v4_wfo_with_progress(
    bars: &[CandleBar],
    wfo_cfg: &V4WfoConfig,
    bt_cfg: &V4BacktestConfig,
    base_strat_cfg: &V4StrategyConfig,
    base_sizing_cfg: &V4SizingConfig,
    progress_pct: Option<&Arc<AtomicUsize>>,
) -> V4WfoResult {
    let t0 = Instant::now();
    if let Some(p) = progress_pct {
        p.store(5, Ordering::Relaxed);
    }

    let num_trials = wfo_cfg.num_trials.clamp(1, 36);
    let threads_used = wfo_cfg.max_threads.clamp(1, WFO_MAX_THREADS);

    if wfo_cfg.is_bars == 0 || wfo_cfg.oos_bars == 0 {
        if let Some(p) = progress_pct {
            p.store(100, Ordering::Relaxed);
        }
        return V4WfoResult {
            dsr: 0.0,
            oos_is_sharpe: 0.0,
            profitable_folds_pct: 0.0,
            max_fold_dd_pct: 0.0,
            total_folds: 0,
            num_trials,
            threads_used,
            elapsed_ms: t0.elapsed().as_millis() as u64,
            oos_total_sharpe: 0.0,
            folds: Vec::new(),
            oos_equity_curve: Vec::new(),
        };
    }

    let snapshots: Vec<V4BarSnapshot> = V4Strategy::precompute_snapshots(bars);
    let trials = build_sobol_trials(num_trials);
    let init_cap = if wfo_cfg.initial_capital_usd.is_finite() {
        wfo_cfg.initial_capital_usd.clamp(10.0, 1_000_000.0)
    } else {
        1_000.0
    };
    let fold_span = wfo_cfg
        .is_bars
        .saturating_add(wfo_cfg.purge_bars)
        .saturating_add(wfo_cfg.oos_bars);

    let warmup_offset = if bars.len() >= V4_WARMUP_BARS.saturating_add(fold_span) {
        V4_WARMUP_BARS
    } else {
        0
    };

    let mut windows = Vec::new();
    let mut cursor = warmup_offset;
    let mut fold_idx = 0usize;
    while cursor.saturating_add(fold_span) <= snapshots.len() {
        let is_start = cursor;
        let is_end = is_start + wfo_cfg.is_bars;
        let oos_start = is_end + wfo_cfg.purge_bars;
        let oos_end = oos_start + wfo_cfg.oos_bars;
        windows.push(FoldWindow {
            fold_index: fold_idx,
            is_start,
            is_end,
            oos_start,
            oos_end,
        });
        fold_idx += 1;
        cursor = cursor.saturating_add(wfo_cfg.step_bars.max(1));
    }

    if windows.is_empty() {
        if let Some(p) = progress_pct {
            p.store(100, Ordering::Relaxed);
        }
        return V4WfoResult {
            dsr: 0.0,
            oos_is_sharpe: 0.0,
            profitable_folds_pct: 0.0,
            max_fold_dd_pct: 0.0,
            total_folds: 0,
            num_trials,
            threads_used,
            elapsed_ms: t0.elapsed().as_millis() as u64,
            oos_total_sharpe: 0.0,
            folds: Vec::new(),
            oos_equity_curve: Vec::new(),
        };
    }

    let total_folds = windows.len();
    let next_fold = AtomicUsize::new(0);
    let done_folds = AtomicUsize::new(0);
    let mut slot_results: Vec<Option<FoldOutcome>> = vec![None; total_folds];

    // Bounded worker pool (<= 2 threads) sharing &snapshots read-only
    let snapshots_ref: &[V4BarSnapshot] = &snapshots;
    let trials_ref: &[V4WfoTrialParams] = &trials;
    let chunk_slots: Vec<std::sync::Mutex<Option<FoldOutcome>>> =
        (0..total_folds).map(|_| std::sync::Mutex::new(None)).collect();

    std::thread::scope(|scope| {
        for _ in 0..threads_used {
            scope.spawn(|| {
                let mut scratch_daily = Vec::with_capacity(128);
                loop {
                    let f_i = next_fold.fetch_add(1, Ordering::Relaxed);
                    if f_i >= total_folds {
                        break;
                    }
                    let w = &windows[f_i];
                    let outcome = evaluate_fold(
                        snapshots_ref,
                        w,
                        trials_ref,
                        init_cap,
                        bt_cfg,
                        base_strat_cfg,
                        base_sizing_cfg,
                        &mut scratch_daily,
                    );
                    if let Ok(mut g) = chunk_slots[f_i].lock() {
                        *g = Some(outcome);
                    }
                    let done = done_folds.fetch_add(1, Ordering::Relaxed) + 1;
                    if let Some(p) = progress_pct {
                        let pct = 10 + (done * 85) / total_folds;
                        p.store(pct.min(95), Ordering::Relaxed);
                    }
                }
            });
        }
    });

    for (i, mtx) in chunk_slots.into_iter().enumerate() {
        slot_results[i] = mtx.into_inner().ok().flatten();
    }

    let mut folds = Vec::with_capacity(total_folds);
    let mut all_oos_daily_rets = Vec::new();
    let mut mean_trial_is_daily_sharpes = vec![0.0_f64; num_trials];
    let mut oos_equity_curve = Vec::new();
    let mut stitched_eq = init_cap;
    let mut stitched_peak = stitched_eq;
    let mut sum_is_sharpe = 0.0_f64;
    let mut sum_oos_sharpe = 0.0_f64;
    let mut profitable_folds = 0usize;
    let mut max_fold_dd_pct = 0.0_f64;

    for (f_idx, opt) in slot_results.into_iter().enumerate() {
        let out = opt.expect("every WFO fold must be evaluated");
        for (t_i, &sr) in out.trial_is_daily_sharpes.iter().enumerate() {
            mean_trial_is_daily_sharpes[t_i] += sr / (total_folds as f64);
        }
        sum_is_sharpe += out.fold.is_sharpe;
        sum_oos_sharpe += out.fold.oos_sharpe;
        if out.fold.oos_return_pct > 0.0 {
            profitable_folds += 1;
        }
        if out.fold.oos_max_dd_pct > max_fold_dd_pct {
            max_fold_dd_pct = out.fold.oos_max_dd_pct;
        }
        all_oos_daily_rets.extend_from_slice(&out.oos_daily_returns);

        let w = &windows[f_idx];
        let base_eq = stitched_eq;
        for (rel_j, &factor) in out.oos_equity_factors.iter().enumerate() {
            let eq = base_eq * factor;
            if eq > stitched_peak {
                stitched_peak = eq;
            }
            let dd_pct = if stitched_peak > 0.0 {
                ((stitched_peak - eq) / stitched_peak * 100.0).max(0.0)
            } else {
                0.0
            };
            oos_equity_curve.push(V4WfoEquityPoint {
                ts: snapshots[w.oos_start + rel_j].bar.ts_ms,
                oos_equity_usd: eq,
                drawdown_pct: dd_pct,
            });
            stitched_eq = eq;
        }
        folds.push(out.fold);
    }

    let dsr = compute_deflated_sharpe_ratio(
        &all_oos_daily_rets,
        &mean_trial_is_daily_sharpes,
        num_trials,
    );
    let oos_total_sharpe = annualized_sharpe(&all_oos_daily_rets);
    let mean_is_sharpe = sum_is_sharpe / (total_folds as f64);
    let mean_oos_sharpe = sum_oos_sharpe / (total_folds as f64);
    let oos_is_sharpe = if mean_is_sharpe > 1e-9 {
        oos_total_sharpe / mean_is_sharpe
    } else if oos_total_sharpe > 0.0 {
        1.0
    } else {
        mean_oos_sharpe
    };

    let profitable_folds_pct = (profitable_folds as f64 / total_folds as f64) * 100.0;

    if let Some(p) = progress_pct {
        p.store(100, Ordering::Relaxed);
    }

    V4WfoResult {
        dsr,
        oos_is_sharpe,
        profitable_folds_pct,
        max_fold_dd_pct,
        total_folds,
        num_trials,
        threads_used,
        elapsed_ms: t0.elapsed().as_millis() as u64,
        oos_total_sharpe,
        folds,
        oos_equity_curve,
    }
}

#[allow(clippy::too_many_arguments)]
fn evaluate_fold(
    snapshots: &[V4BarSnapshot],
    w: &FoldWindow,
    trials: &[V4WfoTrialParams],
    initial_capital_usd: f64,
    bt_cfg: &V4BacktestConfig,
    base_strat_cfg: &V4StrategyConfig,
    base_sizing_cfg: &V4SizingConfig,
    scratch_daily: &mut Vec<f64>,
) -> FoldOutcome {
    let mut best_idx = 0usize;
    let mut best_score = f64::NEG_INFINITY;
    let mut best_is_sharpe = 0.0_f64;
    let mut found_valid = false;
    let mut trial_is_daily_sharpes = Vec::with_capacity(trials.len());

    for (t_idx, p) in trials.iter().enumerate() {
        let mut s_cfg = *base_strat_cfg;
        s_cfg.trail_activate_bps = p.trail_activate_bps;
        s_cfg.sl_atr_mult = p.sl_atr_mult;
        s_cfg.chandelier_atr_mult = p.chandelier_atr_mult;

        let mut z_cfg = *base_sizing_cfg;
        z_cfg.target_vol = p.target_vol_pct / 100.0;

        let is_out = run_v4_window(
            snapshots,
            w.is_start,
            w.is_end,
            initial_capital_usd,
            bt_cfg,
            &s_cfg,
            &z_cfg,
            false,
            scratch_daily,
        );
        trial_is_daily_sharpes.push(is_out.daily_sharpe);

        if is_out.trades_count >= 3 && is_out.max_dd_pct <= 8.0 {
            let score = is_out.annualized_sharpe - 0.5 * (is_out.max_dd_pct - 5.0).max(0.0);
            if !found_valid || score > best_score {
                found_valid = true;
                best_score = score;
                best_idx = t_idx;
                best_is_sharpe = is_out.annualized_sharpe;
            }
        }
    }

    if !found_valid {
        best_idx = 0;
        let p = trials[0];
        let mut s_cfg = *base_strat_cfg;
        s_cfg.trail_activate_bps = p.trail_activate_bps;
        s_cfg.sl_atr_mult = p.sl_atr_mult;
        s_cfg.chandelier_atr_mult = p.chandelier_atr_mult;
        let mut z_cfg = *base_sizing_cfg;
        z_cfg.target_vol = p.target_vol_pct / 100.0;
        let is_out = run_v4_window(
            snapshots,
            w.is_start,
            w.is_end,
            initial_capital_usd,
            bt_cfg,
            &s_cfg,
            &z_cfg,
            false,
            scratch_daily,
        );
        best_is_sharpe = is_out.annualized_sharpe;
    }

    let sel = trials[best_idx];
    let mut sel_s_cfg = *base_strat_cfg;
    sel_s_cfg.trail_activate_bps = sel.trail_activate_bps;
    sel_s_cfg.sl_atr_mult = sel.sl_atr_mult;
    sel_s_cfg.chandelier_atr_mult = sel.chandelier_atr_mult;
    let mut sel_z_cfg = *base_sizing_cfg;
    sel_z_cfg.target_vol = sel.target_vol_pct / 100.0;

    let oos_out = run_v4_window(
        snapshots,
        w.oos_start,
        w.oos_end,
        initial_capital_usd,
        bt_cfg,
        &sel_s_cfg,
        &sel_z_cfg,
        true,
        scratch_daily,
    );

    FoldOutcome {
        fold: V4WfoFold {
            fold_index: w.fold_index,
            is_start_ts: snapshots[w.is_start].bar.ts_ms,
            is_end_ts: snapshots[w.is_end - 1].bar.ts_ms,
            oos_start_ts: snapshots[w.oos_start].bar.ts_ms,
            oos_end_ts: snapshots[w.oos_end - 1].bar.ts_ms,
            selected_params: sel,
            is_sharpe: best_is_sharpe,
            oos_sharpe: oos_out.annualized_sharpe,
            oos_return_pct: oos_out.return_pct,
            oos_max_dd_pct: oos_out.max_dd_pct,
            oos_trades: oos_out.trades_count,
        },
        trial_is_daily_sharpes,
        oos_daily_returns: scratch_daily.clone(),
        oos_equity_factors: oos_out.equity_factors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normal_cdf_and_acklam_ppf_invert_accurately() {
        for z in [-3.5, -2.0, -1.64485362695, -0.5, 0.0, 0.5, 1.64485362695, 2.5, 3.5] {
            let p = norm_cdf(z);
            let z_back = norm_ppf(p);
            assert!(
                (z_back - z).abs() < 1e-4,
                "z={z} -> p={p} -> z_back={z_back}"
            );
        }
        for p in [0.001, 0.01, 0.025, 0.1, 0.5, 0.9, 0.975, 0.99, 0.999] {
            let z = norm_ppf(p);
            let p_back = norm_cdf(z);
            assert!((p_back - p).abs() < 1e-6, "p={p} -> z={z} -> p_back={p_back}");
        }
    }

    #[test]
    fn dsr_penalizes_multiple_testing_and_negative_skew() {
        // Realistic daily strategy returns (~0.10 daily Sharpe => non-saturated DSR)
        let rets: Vec<f64> = (0..300)
            .map(|i| if i % 2 == 0 { -0.009 } else { 0.011 })
            .collect();
        let trials_sr: Vec<f64> = (0..32).map(|i| 0.02 + (i as f64) * 0.002).collect();

        let dsr_1 = compute_deflated_sharpe_ratio(&rets, &trials_sr[..1], 1);
        let dsr_32 = compute_deflated_sharpe_ratio(&rets, &trials_sr, 32);
        assert!(dsr_1 > dsr_32, "multiple trials must deflate DSR: {dsr_1} vs {dsr_32}");
        assert!(dsr_32 > 0.70 && dsr_32 < 1.0, "moderate daily returns yield intermediate DSR: {dsr_32}");

        // Negative skew with fat left tail lowers DSR vs symmetric
        let mut skewed_rets = rets.clone();
        skewed_rets[10] = -0.06;
        skewed_rets[50] = -0.06;
        let dsr_skew = compute_deflated_sharpe_ratio(&skewed_rets, &trials_sr, 32);
        assert!(dsr_skew < dsr_32, "left-tail shock should reduce DSR: {dsr_skew} vs {dsr_32}");
    }

    #[test]
    fn sobol_4d_stays_in_unit_hypercube_and_is_deterministic() {
        let pts = build_sobol_trials(32);
        assert_eq!(pts.len(), 32);
        assert!((pts[0].target_vol_pct - 18.5).abs() < 1e-12);
        assert!((pts[0].trail_activate_bps - 320.0).abs() < 1e-12);
        assert!((pts[0].sl_atr_mult - 2.8).abs() < 1e-12);
        assert!((pts[0].chandelier_atr_mult - 2.8).abs() < 1e-12);
        for p in &pts {
            assert!((15.0..=22.0).contains(&p.target_vol_pct));
            assert!((220.0..=420.0).contains(&p.trail_activate_bps));
            assert!((2.2..=3.4).contains(&p.sl_atr_mult));
            assert!((2.0..=3.6).contains(&p.chandelier_atr_mult));
        }
        assert_eq!(pts, build_sobol_trials(32));
    }
}

```


---

# crates/engine/src/economics.rs

```rust
//! Kinh tế học giao dịch §61 (ECONOMICS GATE) + §63 (GAS COST) + §59 (APPROVAL ECONOMICS).
//!
//! **Port NGUYÊN** từ `argx/src/strategy/economics.ts`. Hàm THUẦN, không I/O: mọi phụ thuộc
//! (quote, giá gas, ETH/USD) truyền vào qua tham số, để tầng chiến lược test được mọi nhánh không cần mạng.
//!
//! ## Luật sở hữu chi phí (§61/§62 — KHÔNG bao giờ đếm hai lần)
//! - phí pool + price impact + lệch feed/pool: đến từ QUOTE, gói sẵn trong `entry_quote_cost_bps`;
//! - gas: chỉ đến từ mô hình gas (§63) qua `gas_usd_entry` / `gas_usd_exit`;
//! - **slippage: là tham số BẢO VỆ, KHÔNG phải chi phí (§65)** — module cố ý **KHÔNG có** trường
//!   slippage trong BẤT KỲ struct đầu vào nào, nên không tồn tại đường nào để trừ nó như một khoản chi phí.
//!   (Bản TS chứng minh điều này bằng cách nhét thêm `slippageBps` vào đầu vào và khẳng định kết quả
//!   KHÔNG đổi; ở Rust điều đó mạnh hơn: không có trường thì không thể nhét — và test "5 số hạng đúng
//!   một lần" vẫn ghim con số.)
//!
//! Tương thích số học với bản TS: cùng thứ tự phép tính như `requiredTargetBps` trong
//! `argx/src/engine/pipeline.ts` ⇒ cùng kết quả; bộ số nghiệm thu nằm ở `argx/tests/strategy.economics.test.ts`
//! (khoá bằng `toBeCloseTo(…, 10)`) và được port lại trong `#[cfg(test)]` bên dưới.

/// §59: approval gas ước tính một lần (USD) — giá trị mặc định của bản đang chạy, giữ nguyên để không đổi hành vi.
pub const DEFAULT_SETUP_GAS_USD: f64 = 0.05;

/// §59/§169: `SETUP_AMORTIZATION_TRADES` — số kỳ phân bổ chi phí approve một lần (B10: hết magic `10`).
pub const DEFAULT_SETUP_AMORTIZE_CYCLES: f64 = 10.0;

/// §63: `expectedGasUsd = gasUnits × (baseFee + priorityFee) × ETHUSD(feed)`.
///
/// §63 nói gas là **đơn vị nguyên** (units/wei); trường từ chain là số nguyên lớn ⇒ dùng
/// [`gas_cost_usd_raw`] cho `u128` (tương đương `Number(bigint)` của bản TS: cùng một phép đổi IEEE-754).
pub fn gas_cost_usd(gas_units: f64, gas_price_wei: f64, eth_usd: f64) -> f64 {
    (gas_units * gas_price_wei / 1e18) * eth_usd
}

/// Như [`gas_cost_usd`] nhưng nhận số nguyên lớn (dạng dữ liệu thật từ chain / `QuoterV2.gasEstimate`).
pub fn gas_cost_usd_raw(gas_units: u128, gas_price_wei: u128, eth_usd: f64) -> f64 {
    gas_cost_usd(gas_units as f64, gas_price_wei as f64, eth_usd)
}

/// §61: `gasBps(tx) = expectedGasUsd / notionalUsd × 1e4`.
///
/// `notional <= 0` ⇒ `+∞`, KHÔNG chia 0 im lặng: không có giao dịch notional 0 nào hợp lệ
/// (bước 9 của pipeline §128 cũng dùng đúng quy ước này cho `gasCostBps`).
pub fn gas_bps_of_notional(gas_usd: f64, notional_usd: f64) -> f64 {
    if notional_usd > 0.0 {
        (gas_usd / notional_usd) * 1e4
    } else {
        f64::INFINITY
    }
}

/// §59: `setupBps = approvalGasUsd / SETUP_AMORTIZATION_TRADES / notionalUsd × 1e4`.
///
/// Khi đã có đủ 2 approval, tầng gọi truyền `approvals_done: Some(true)` cho [`round_trip_cost_bps`]
/// ⇒ `setupBps = 0` ("0 once both approvals exist"). `notional <= 0` hoặc số kỳ ≤ 0 ⇒ 0
/// (không có gì để phân bổ; không chia 0 im lặng).
pub fn setup_bps_of_notional(setup_gas_usd: f64, amortize_trades: f64, notional_usd: f64) -> f64 {
    if notional_usd > 0.0 && amortize_trades > 0.0 {
        (setup_gas_usd / amortize_trades / notional_usd) * 1e4
    } else {
        0.0
    }
}

/// Đầu vào [`round_trip_cost_bps`] — đúng các số hạng §61, mỗi thứ đúng MỘT nguồn (không double-count).
///
/// CỐ Ý **không có** trường slippage (§65 — tham số bảo vệ, không phải chi phí).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoundTripCostInput {
    /// Chi phí phía VÀO (bps), LẤY TỪ QUOTE (§61: `(quotedExecPrice − mid)/mid × 1e4`); đã gồm phí pool +
    /// price impact + lệch feed/pool — tầng gọi KHÔNG cộng thêm các khoản đó lần nữa.
    pub entry_quote_cost_bps: f64,
    /// `EXIT_COST_MARGIN_BPS` (§61): ước lượng phía RA khi chưa có quote thật.
    pub exit_cost_margin_bps: f64,
    /// `expectedGasUsd` (§63) của chiều vào — dùng [`gas_cost_usd`]/[`gas_cost_usd_raw`] để quy đổi.
    pub gas_usd_entry: f64,
    /// `expectedGasUsd` (§63) của chiều ra. Pipeline tính gas MỘT lần: truyền cùng giá trị cho cả hai chiều.
    pub gas_usd_exit: f64,
    pub notional_usd: f64,
    /// §59: chi phí setup (approve) một lần, USD; `None` ⇒ [`DEFAULT_SETUP_GAS_USD`] (B10 — hết magic 0.05).
    pub setup_gas_usd: Option<f64>,
    /// §59: số kỳ amortize; `None` ⇒ [`DEFAULT_SETUP_AMORTIZE_CYCLES`] (B10 — hết magic 10).
    pub setup_amortize_cycles: Option<f64>,
    /// `Some(true)` khi đã có đủ 2 approval ⇒ `setupBps = 0` (§59).
    pub approvals_done: Option<bool>,
}

impl RoundTripCostInput {
    /// Đầu vào với các trường tuỳ chọn để mặc định (tiện cho tầng gọi).
    pub fn new(
        entry_quote_cost_bps: f64,
        exit_cost_margin_bps: f64,
        gas_usd_entry: f64,
        gas_usd_exit: f64,
        notional_usd: f64,
    ) -> Self {
        Self {
            entry_quote_cost_bps,
            exit_cost_margin_bps,
            gas_usd_entry,
            gas_usd_exit,
            notional_usd,
            setup_gas_usd: None,
            setup_amortize_cycles: None,
            approvals_done: None,
        }
    }
}

/// §61: `roundTripCostBps = entryQuoteCostBps + exitQuoteCostBps + gasBps(entry) + gasBps(exit) + setupBps`
/// với `exitQuoteCostBps = entryQuoteCostBps + EXIT_COST_MARGIN_BPS`.
///
/// Đúng 5 số hạng, mỗi số hạng một lần (§62).
pub fn round_trip_cost_bps(input: RoundTripCostInput) -> f64 {
    let exit = input.entry_quote_cost_bps + input.exit_cost_margin_bps;
    let gas_entry = gas_bps_of_notional(input.gas_usd_entry, input.notional_usd);
    let gas_exit = gas_bps_of_notional(input.gas_usd_exit, input.notional_usd);
    let setup = if input.approvals_done.unwrap_or(false) {
        0.0
    } else {
        setup_bps_of_notional(
            input.setup_gas_usd.unwrap_or(DEFAULT_SETUP_GAS_USD),
            input
                .setup_amortize_cycles
                .unwrap_or(DEFAULT_SETUP_AMORTIZE_CYCLES),
            input.notional_usd,
        )
    };
    input.entry_quote_cost_bps + exit + gas_entry + gas_exit + setup
}

/// §61: `requiredTargetBps = roundTripCostBps × COST_SAFETY_MULT + MIN_NET_PROFIT_BPS`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RequiredTargetInput {
    pub cost: RoundTripCostInput,
    pub cost_safety_mult: f64,
    pub min_net_profit_bps: f64,
}

/// Ngưỡng lợi nhuận tối thiểu (bps) mà `plannedTargetBps` (biên độ lưới) phải đạt được thì ENTRY mới hợp lệ.
///
/// Ở vốn micro, sàn chi phí này chi phối: lưới rộng ra và giao dịch thưa đi — đúng hành vi §61 mong muốn.
pub fn required_target_bps(input: RequiredTargetInput) -> f64 {
    round_trip_cost_bps(input.cost) * input.cost_safety_mult + input.min_net_profit_bps
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Số đo §61 (probe read-only 2026-10-06 trên Arbitrum, QuoterV2, KHÔNG gửi giao dịch).
    const ETH_USD: f64 = 2714.0;
    const GAS_PRICE_WEI: u128 = 20_000_000; // 0,02 gwei

    /// Quote giả định đúng hình dạng QuoteResult; số gas lấy từ probe §61.
    #[derive(Clone, Copy)]
    struct LegacyQuote {
        price_impact_bps: f64,
        fee: f64,
        gas_estimate: u128,
    }

    #[derive(Clone, Copy)]
    struct LegacyCfg {
        exit_cost_margin_bps: f64,
        cost_safety_mult: f64,
        min_net_profit_bps: f64,
    }

    /// Bản SAO NGUYÊN VĂN công thức đang chạy trong `src/engine/pipeline.ts` (hàm `requiredTargetBps`,
    /// khoảng dòng 337-346) — chỉ dùng làm MỐC PIN trong test.
    fn legacy_required_target_bps(
        q: LegacyQuote,
        notional_usd: f64,
        cfg: LegacyCfg,
        gas_bps_override: Option<f64>,
    ) -> f64 {
        let entry = q.price_impact_bps + (q.fee / 100.0) / 2.0;
        let exit = entry + cfg.exit_cost_margin_bps;
        let gas_bps = gas_bps_override.unwrap_or_else(|| {
            (q.gas_estimate as f64 * GAS_PRICE_WEI as f64 / 1e18 * ETH_USD) / notional_usd * 10000.0
        });
        let setup = if notional_usd > 0.0 {
            (0.05 / 10.0 / notional_usd) * 10000.0
        } else {
            0.0
        };
        let rt = entry + exit + 2.0 * gas_bps + setup;
        rt * cfg.cost_safety_mult + cfg.min_net_profit_bps
    }

    /// Gọi module MỚI quanh cùng đầu vào.
    fn new_required_target_bps(
        q: LegacyQuote,
        notional_usd: f64,
        cfg: LegacyCfg,
        gas_usd_override: Option<f64>,
    ) -> f64 {
        let gas_usd = gas_usd_override
            .unwrap_or_else(|| gas_cost_usd_raw(q.gas_estimate, GAS_PRICE_WEI, ETH_USD));
        required_target_bps(RequiredTargetInput {
            cost: RoundTripCostInput {
                entry_quote_cost_bps: q.price_impact_bps + (q.fee / 100.0) / 2.0,
                exit_cost_margin_bps: cfg.exit_cost_margin_bps,
                gas_usd_entry: gas_usd,
                gas_usd_exit: gas_usd,
                notional_usd,
                setup_gas_usd: Some(0.05), // B10: hằng số cũ 0.05 / 10 nay là tham số tường minh
                setup_amortize_cycles: Some(10.0),
                approvals_done: None,
            },
            cost_safety_mult: cfg.cost_safety_mult,
            min_net_profit_bps: cfg.min_net_profit_bps,
        })
    }

    const Q_005: LegacyQuote = LegacyQuote {
        price_impact_bps: 2.5,
        fee: 500.0,
        gas_estimate: 96318,
    };
    const Q_001: LegacyQuote = LegacyQuote {
        price_impact_bps: 4.8,
        fee: 100.0,
        gas_estimate: 158722,
    };
    const CFG: LegacyCfg = LegacyCfg {
        exit_cost_margin_bps: 10.0,
        cost_safety_mult: 1.5,
        min_net_profit_bps: 30.0,
    };
    const NOTIONALS: [f64; 5] = [3.54, 3.7, 23.5, 25.0, 100.0];

    /// Đầu vào dùng chung cho các test quan hệ (quote đo C7: pool 0,05%, gas 94150, ETH $2714).
    fn base_rt() -> RoundTripCostInput {
        let gas = gas_cost_usd_raw(94150, 20_000_000, ETH_USD);
        RoundTripCostInput::new(6.2, 10.0, gas, gas, 3.7)
    }

    fn close_to(a: f64, b: f64, digits: i32) {
        assert!(
            (a - b).abs() <= 0.5 * 10f64.powi(-digits),
            "{a} != {b} (quá 10^-{digits})"
        );
    }

    #[test]
    fn gas_cost_usd_khop_so_do_61() {
        let usd = gas_cost_usd(96318.0, 20_000_000.0, ETH_USD);
        close_to(usd, 0.0052, 4); // §61: "0.0052 USD per swap"
        close_to(usd, 0.00522814104, 10);
        // số nguyên (dạng dữ liệu thật từ chain) và number phải cho CÙNG kết quả
        assert_eq!(gas_cost_usd_raw(96318, GAS_PRICE_WEI, ETH_USD), usd);
    }

    #[test]
    fn gas_bps_va_notional_khong_chia_0_im_lang() {
        let g = gas_cost_usd(96318.0, 20_000_000.0, ETH_USD);
        close_to(gas_bps_of_notional(g, 3.54), 14.76876, 10);
        assert_eq!(gas_bps_of_notional(0.01, 0.0), f64::INFINITY);
        assert_eq!(gas_bps_of_notional(0.01, -1.0), f64::INFINITY);
    }

    #[test]
    fn setup_bps_theo_so_ky_va_chot_chong_chia_0() {
        close_to(
            setup_bps_of_notional(0.05, 10.0, 3.54),
            14.124293785310734,
            10,
        );
        assert_eq!(setup_bps_of_notional(0.05, 10.0, 0.0), 0.0);
        assert_eq!(setup_bps_of_notional(0.05, 0.0, 3.54), 0.0);
    }

    /// §62 "mỗi khoản một chủ": kết quả ĐÚNG BẰNG tổng 5 số hạng viết tay, mỗi khoản đúng MỘT lần.
    ///
    /// Đây cũng là chốt §65: nếu ai thêm slippage (hay bất cứ khoản nào) vào công thức thì tổng tay
    /// KHÔNG còn khớp ⇒ test ĐỎ.
    #[test]
    fn round_trip_moi_so_hang_dung_mot_lan() {
        let input = base_rt();
        let gas_bps = (input.gas_usd_entry / 3.7) * 1e4;
        let setup_bps = (0.05 / 10.0 / 3.7) * 1e4;
        let expected = 6.2 + (6.2 + 10.0) + gas_bps + gas_bps + setup_bps;
        close_to(round_trip_cost_bps(input), expected, 10);
    }

    /// PIN §61: KẾT QUẢ Y HỆT công thức đang chạy trong pipeline.ts (2 quote × 5 notional).
    #[test]
    fn pin_ket_qua_y_het_cong_thuc_pipeline() {
        for q in [Q_005, Q_001] {
            for n in NOTIONALS {
                close_to(
                    new_required_target_bps(q, n, CFG, None),
                    legacy_required_target_bps(q, n, CFG, None),
                    10,
                );
            }
        }
    }

    /// PIN đường ghi đè gasBps (pipeline bước 9 → 15: gas tính MỘT lần rồi truyền xuống).
    #[test]
    fn pin_duong_ghi_de_gas_bps() {
        let n = 23.5;
        let override_bps = 40.0;
        let gas_usd = (override_bps * n) / 1e4;
        close_to(
            new_required_target_bps(Q_005, n, CFG, Some(gas_usd)),
            legacy_required_target_bps(Q_005, n, CFG, Some(override_bps)),
            10,
        );
    }

    /// Khớp CỠ SỐ với ví dụ ĐO của §61: ~3,54 USD → ~126 bps; ~23,50 USD → ~70 bps.
    #[test]
    fn khop_co_so_vi_du_do_cua_61() {
        let at354 = new_required_target_bps(Q_005, 3.54, CFG, None);
        assert!(
            (at354 - 126.0).abs() < 2.0,
            "3,54 USD → {at354} (kỳ vọng ~125,49)"
        );
        let at2350 = new_required_target_bps(Q_005, 23.5, CFG, None);
        assert!(
            (at2350 - 70.0).abs() < 1.0,
            "23,5 USD → {at2350} (kỳ vọng ~69,87)"
        );
    }

    #[test]
    fn required_target_bps_bang_round_trip_nhan_he_so_cong_san() {
        let rt = round_trip_cost_bps(base_rt());
        close_to(
            required_target_bps(RequiredTargetInput {
                cost: base_rt(),
                cost_safety_mult: 1.0,
                min_net_profit_bps: 0.0,
            }),
            rt,
            10,
        );
        close_to(
            required_target_bps(RequiredTargetInput {
                cost: base_rt(),
                cost_safety_mult: 2.0,
                min_net_profit_bps: 7.0,
            }),
            rt * 2.0 + 7.0,
            10,
        );
    }

    #[test]
    fn approvals_done_thi_so_hang_setup_bien_mat() {
        let with_setup = round_trip_cost_bps(base_rt());
        let without_setup = round_trip_cost_bps(RoundTripCostInput {
            approvals_done: Some(true),
            ..base_rt()
        });
        let setup = setup_bps_of_notional(
            DEFAULT_SETUP_GAS_USD,
            DEFAULT_SETUP_AMORTIZE_CYCLES,
            base_rt().notional_usd,
        );
        close_to(with_setup - without_setup, setup, 10);
    }

    #[test]
    fn b10_tham_so_tuong_minh_giu_nguyen_hanh_vi_cu() {
        assert_eq!(DEFAULT_SETUP_GAS_USD, 0.05);
        assert_eq!(DEFAULT_SETUP_AMORTIZE_CYCLES, 10.0);
        let rt_default = round_trip_cost_bps(base_rt());
        let rt_explicit = round_trip_cost_bps(RoundTripCostInput {
            setup_gas_usd: Some(0.05),
            setup_amortize_cycles: Some(10.0),
            ..base_rt()
        });
        assert_eq!(rt_default, rt_explicit);
        let n = base_rt().notional_usd;
        let rt_double_gas = round_trip_cost_bps(RoundTripCostInput {
            setup_gas_usd: Some(0.1),
            ..base_rt()
        });
        close_to(
            rt_double_gas - rt_default,
            ((0.1 - 0.05) / 10.0 / n) * 1e4,
            10,
        );
        let rt_half_amort = round_trip_cost_bps(RoundTripCostInput {
            setup_amortize_cycles: Some(20.0),
            ..base_rt()
        });
        close_to(
            rt_default - rt_half_amort,
            (0.05 / 10.0 / n - 0.05 / 20.0 / n) * 1e4,
            10,
        );
    }
}

```


---

# crates/engine/src/v3_engine.rs

```rust
//! ATH BOT V3 — Regime-Adaptive Trend-Pullback + Cash Shield engine.
//!
//! Replaces V2 (ATR Mean-Reversion) with:
//! - EMA(168) [7d] & EMA(480) [20d] + 24h EMA20d slope
//! - Wilder +DI(14) & -DI(14)
//! - 3 Armor Layers:
//!   1. Circuit Breaker (2 consecutive Hard SLs -> 72h lock; >4% 1H vol shock -> 24h lock)
//!   2. L2 Gas Spike Guard (est_gas_usd > $0.025)
//!   3. Macro Cash Shield (100% USDT outside confirmed uptrends + Bear-Impulse block)
//! - Trailing Stop (+4.0% activation, -3.0% trail from peak) + Hard SL (-3.5%)
//! - Hard slippage ceiling clamped at <= 50 bps

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Minimum closed 1H candles required for EMA(480) + 24h slope + current bar.
pub const V3_WARMUP_CANDLES_1H: usize = 505;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Candle1H {
    pub hour_index: u64, // Unix timestamp / 3600
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct V3Indicators {
    pub ema7d: f64,
    pub ema20d: f64,
    pub ema20d_prev24: f64,
    pub plus_di14: f64,
    pub minus_di14: f64,
    #[serde(default)]
    pub atr14_pct: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum CapitalMode {
    Auto,
    Manual,
}

impl Default for CapitalMode {
    fn default() -> Self {
        Self::Auto
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum StrategyProfile {
    Hybrid,
    TrendOnly,
    RangeMr,
    Grid,
}

impl StrategyProfile {
    pub fn from_str(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_uppercase().as_str() {
            "HYBRID" => Some(Self::Hybrid),
            "TREND_ONLY" => Some(Self::TrendOnly),
            "RANGE_MR" => Some(Self::RangeMr),
            "GRID" | "SPOT_GRID" => Some(Self::Grid),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hybrid => "HYBRID",
            Self::TrendOnly => "TREND_ONLY",
            Self::RangeMr => "RANGE_MR",
            Self::Grid => "GRID",
        }
    }
}

impl Default for StrategyProfile {
    fn default() -> Self {
        Self::Hybrid
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct V3Config {
    pub strategy_profile: StrategyProfile, // Hybrid (Trend + safe sideway Range) or TrendOnly
    pub capital_mode: CapitalMode,   // Auto (adaptive) or Manual (fixed order_size_pct)
    pub order_size_pct: f64,         // 0.95
    pub hard_sl_bps: f64,            // 350.0 (-3.5%)
    pub trail_activate_bps: f64,     // 400.0 (+4.0%)
    pub trail_distance_bps: f64,     // 300.0 (-3.0% from peak)
    pub max_slippage_bps: u32,       // Hard ceiling: 50 bps
    pub max_consec_sl: u32,          // 2 consecutive SLs -> 72h lock
    pub circuit_breaker_lock_h: u64, // 72
    pub sl_cooldown_h: u64,          // 24
    pub tp_cooldown_h: u64,          // 6
    pub vol_shock_max_pct: f64,      // 0.04 (4.0%)
    pub max_gas_usd_per_tx: f64,     // 0.025
}

impl Default for V3Config {
    fn default() -> Self {
        Self {
            strategy_profile: StrategyProfile::Hybrid,
            capital_mode: CapitalMode::Auto,
            order_size_pct: 0.95,
            hard_sl_bps: 350.0,
            trail_activate_bps: 400.0,
            trail_distance_bps: 300.0,
            max_slippage_bps: 50,
            max_consec_sl: 2,
            circuit_breaker_lock_h: 72,
            sl_cooldown_h: 24,
            tp_cooldown_h: 6,
            vol_shock_max_pct: 0.04,
            max_gas_usd_per_tx: 0.025,
        }
    }
}

impl V3Config {
    /// Parse V3 configuration from `.env` key-value map, preserving defaults and clamping slippage <= 50 bps.
    pub fn from_env(map: &BTreeMap<String, String>) -> Self {
        let mut cfg = Self::default();
        let parse_f64 = |k: &str, default: f64| -> f64 {
            map.get(k)
                .and_then(|v| v.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .unwrap_or(default)
        };
        let parse_u64 = |k: &str, default: u64| -> u64 {
            map.get(k)
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(default)
        };
        let parse_u32 = |k: &str, default: u32| -> u32 {
            map.get(k)
                .and_then(|v| v.trim().parse::<u32>().ok())
                .unwrap_or(default)
        };

        if let Some(sp) = map.get("V3_STRATEGY_PROFILE") {
            if let Some(parsed) = StrategyProfile::from_str(sp) {
                cfg.strategy_profile = parsed;
            }
        }
        if let Some(cm) = map.get("V3_CAPITAL_MODE") {
            cfg.capital_mode = if cm.trim().eq_ignore_ascii_case("MANUAL") {
                CapitalMode::Manual
            } else {
                CapitalMode::Auto
            };
        }
        cfg.order_size_pct = parse_f64("V3_ORDER_SIZE_PCT", cfg.order_size_pct);
        cfg.hard_sl_bps = parse_f64("V3_HARD_SL_BPS", cfg.hard_sl_bps);
        cfg.trail_activate_bps = parse_f64("V3_TRAIL_ACTIVATE_BPS", cfg.trail_activate_bps);
        cfg.trail_distance_bps = parse_f64("V3_TRAIL_DISTANCE_BPS", cfg.trail_distance_bps);
        cfg.max_slippage_bps = parse_u32("MAX_SLIPPAGE_BPS", cfg.max_slippage_bps).min(50);
        cfg.max_consec_sl = parse_u32("CIRCUIT_BREAKER_SL_STREAK", cfg.max_consec_sl);
        cfg.circuit_breaker_lock_h = parse_u64("CIRCUIT_BREAKER_LOCK_H", cfg.circuit_breaker_lock_h);
        cfg.sl_cooldown_h = parse_u64("V3_SL_COOLDOWN_H", cfg.sl_cooldown_h);
        cfg.tp_cooldown_h = parse_u64("V3_TP_COOLDOWN_H", cfg.tp_cooldown_h);
        if let Some(pct_raw) = map.get("VOL_SHOCK_MAX_1H_PCT").and_then(|v| v.trim().parse::<f64>().ok()) {
            if pct_raw.is_finite() && pct_raw > 0.0 {
                cfg.vol_shock_max_pct = if pct_raw > 1.0 { pct_raw / 100.0 } else { pct_raw };
            }
        }
        cfg.max_gas_usd_per_tx = parse_f64("MAX_GAS_USD_PER_TX", cfg.max_gas_usd_per_tx);
        cfg
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct V3State {
    pub active: bool,
    pub entry_px: f64,
    pub peak_px: f64,
    pub hard_sl_px: f64,
    pub consec_sl: u32,
    pub locked_until_h: u64,
    pub cooldown_until_h: u64,
    #[serde(default)]
    pub last_bar_h: u64,
    #[serde(default)]
    pub equity_usd: f64,
    #[serde(default)]
    pub entry_notional_usd: f64,
    #[serde(default)]
    pub open_cycle_id: Option<String>,
    #[serde(default)]
    pub is_range_trade: bool,
    #[serde(default)]
    pub peak_equity_usd: f64,
}

impl V3State {
    /// Returns persisted `equity_usd` if finite and positive, else `default_equity`.
    pub fn effective_equity_usd(&self, default_equity: f64) -> f64 {
        if self.equity_usd.is_finite() && self.equity_usd > 0.0 {
            self.equity_usd
        } else {
            default_equity
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ExitReason {
    HardStopLoss,
    TrailingStop,
    TakeProfit,
    MacroTrendBreak,
}

impl ExitReason {
    pub fn as_str(self) -> &'static str {
        match self {
            ExitReason::HardStopLoss => "HARD_STOP_LOSS",
            ExitReason::TrailingStop => "TRAILING_STOP",
            ExitReason::TakeProfit => "TAKE_PROFIT",
            ExitReason::MacroTrendBreak => "MACRO_TREND_BREAK",
        }
    }
}

/// Range-trade take-profit multiplier (single source of truth for engine + backtest + live worker).
pub fn range_tp_mult(profile: StrategyProfile) -> f64 {
    if profile == StrategyProfile::Grid {
        1.024
    } else {
        1.025
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum V3Action {
    Buy {
        notional_usd: f64,
        hard_sl_px: f64,
        max_slippage_bps: u32,
    },
    Exit {
        reason: ExitReason,
        max_slippage_bps: u32,
    },
    HoldPosition,
    WaitCashShield(&'static str),
    CircuitBreakerLocked {
        remaining_hours: u64,
    },
}

pub fn ema_series(values: &[f64], period: usize) -> Vec<f64> {
    if values.is_empty() {
        return vec![];
    }
    let mut out = vec![0.0; values.len()];
    let k = 2.0 / (period as f64 + 1.0);
    out[0] = values[0];
    for i in 1..values.len() {
        out[i] = values[i] * k + out[i - 1] * (1.0 - k);
    }
    out
}

/// Requires at least 505 closed 1H candles (oldest -> newest).
pub fn compute_v3_indicators(candles: &[Candle1H]) -> Option<V3Indicators> {
    let n = candles.len();
    if n < V3_WARMUP_CANDLES_1H {
        return None;
    }
    let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
    let ema7 = ema_series(&closes, 168);
    let ema20 = ema_series(&closes, 480);

    let mut tr = vec![0.0; n];
    let mut pdm = vec![0.0; n];
    let mut mdm = vec![0.0; n];
    for i in 1..n {
        let h = candles[i].high;
        let l = candles[i].low;
        let pc = candles[i - 1].close;
        tr[i] = (h - l).max((h - pc).abs()).max((l - pc).abs());
        let up = h - candles[i - 1].high;
        let dn = candles[i - 1].low - l;
        pdm[i] = if up > dn && up > 0.0 { up } else { 0.0 };
        mdm[i] = if dn > up && dn > 0.0 { dn } else { 0.0 };
    }

    let mut s_tr: f64 = tr[1..=14].iter().sum();
    let mut s_pdm: f64 = pdm[1..=14].iter().sum();
    let mut s_mdm: f64 = mdm[1..=14].iter().sum();
    for i in 15..n {
        s_tr = s_tr - s_tr / 14.0 + tr[i];
        s_pdm = s_pdm - s_pdm / 14.0 + pdm[i];
        s_mdm = s_mdm - s_mdm / 14.0 + mdm[i];
    }

    let plus_di14 = if s_tr > 0.0 { 100.0 * s_pdm / s_tr } else { 0.0 };
    let minus_di14 = if s_tr > 0.0 { 100.0 * s_mdm / s_tr } else { 0.0 };
    let last_close = candles[n - 1].close;
    let atr14_pct = if last_close > 0.0 {
        ((s_tr / 14.0) / last_close) * 100.0
    } else {
        0.0
    };

    Some(V3Indicators {
        ema7d: ema7[n - 1],
        ema20d: ema20[n - 1],
        ema20d_prev24: ema20[n - 1 - 24],
        plus_di14,
        minus_di14,
        atr14_pct,
    })
}

fn compute_ema_and_indicators(
    candles: &[Candle1H],
) -> (Vec<f64>, Vec<f64>, Vec<Option<V3Indicators>>) {
    let n = candles.len();
    if n == 0 {
        return (vec![], vec![], vec![]);
    }
    let closes: Vec<f64> = candles.iter().map(|c| c.close).collect();
    let ema7 = ema_series(&closes, 168);
    let ema20 = ema_series(&closes, 480);
    let mut out = vec![None; n];
    if n < V3_WARMUP_CANDLES_1H {
        return (ema7, ema20, out);
    }

    let mut s_tr = 0.0;
    let mut s_pdm = 0.0;
    let mut s_mdm = 0.0;

    for i in 1..n {
        let h = candles[i].high;
        let l = candles[i].low;
        let pc = candles[i - 1].close;
        let tr_i = (h - l).max((h - pc).abs()).max((l - pc).abs());
        let up = h - candles[i - 1].high;
        let dn = candles[i - 1].low - l;
        let pdm_i = if up > dn && up > 0.0 { up } else { 0.0 };
        let mdm_i = if dn > up && dn > 0.0 { dn } else { 0.0 };

        if i <= 14 {
            s_tr += tr_i;
            s_pdm += pdm_i;
            s_mdm += mdm_i;
        } else {
            s_tr = s_tr - s_tr / 14.0 + tr_i;
            s_pdm = s_pdm - s_pdm / 14.0 + pdm_i;
            s_mdm = s_mdm - s_mdm / 14.0 + mdm_i;
        }

        if i >= V3_WARMUP_CANDLES_1H - 1 {
            let plus_di14 = if s_tr > 0.0 { 100.0 * s_pdm / s_tr } else { 0.0 };
            let minus_di14 = if s_tr > 0.0 { 100.0 * s_mdm / s_tr } else { 0.0 };
            let c_i = candles[i].close;
            let atr14_pct = if c_i > 0.0 {
                ((s_tr / 14.0) / c_i) * 100.0
            } else {
                0.0
            };
            out[i] = Some(V3Indicators {
                ema7d: ema7[i],
                ema20d: ema20[i],
                ema20d_prev24: ema20[i - 24],
                plus_di14,
                minus_di14,
                atr14_pct,
            });
        }
    }

    (ema7, ema20, out)
}

/// Single-pass `O(N)` indicator series equivalent to calling `compute_v3_indicators(&candles[..=i])`
/// for each bar `i`. Elements at `i < V3_WARMUP_CANDLES_1H - 1` (504) are `None`.
pub fn compute_v3_indicators_series(candles: &[Candle1H]) -> Vec<Option<V3Indicators>> {
    compute_ema_and_indicators(candles).2
}

pub fn adaptive_capital_tier_label(equity_usd: f64) -> &'static str {
    if equity_usd < 100.0 {
        "MICRO"
    } else if equity_usd < 1_000.0 {
        "SMALL"
    } else if equity_usd < 10_000.0 {
        "MEDIUM"
    } else if equity_usd < 50_000.0 {
        "LARGE"
    } else {
        "WHALE"
    }
}

/// Adaptive position sizing tier by equity + defensive de-risking after a Hard Stop Loss.
pub fn adaptive_order_size_pct(equity_usd: f64, consec_sl: u32) -> f64 {
    let base = if equity_usd < 100.0 {
        0.90
    } else if equity_usd < 1_000.0 {
        0.75
    } else if equity_usd < 10_000.0 {
        0.60
    } else if equity_usd < 50_000.0 {
        0.40
    } else {
        0.25
    };
    if consec_sl >= 1 {
        base * 0.65
    } else {
        base
    }
}

pub fn evaluate_v3_bar(
    cfg: &V3Config,
    st: &mut V3State,
    bar: Candle1H,
    ind: V3Indicators,
    equity_usd: f64,
    est_gas_usd: f64,
) -> V3Action {
    let safe_slip = cfg.max_slippage_bps.min(50);

    // Track peak equity for portfolio drawdown armor
    if equity_usd.is_finite() && equity_usd > st.peak_equity_usd {
        st.peak_equity_usd = equity_usd;
    }

    let flash_crash_drop = if bar.open > 0.0 {
        (bar.open - bar.close) / bar.open
    } else {
        0.0
    };

    // 1. Open position management (never blocked by entry locks)
    // Conservative intra-bar order: check stop against prior peak first, then advance peak if survived.
    if st.active {
        if st.is_range_trade {
            if bar.low <= st.hard_sl_px {
                st.active = false;
                st.is_range_trade = false;
                st.consec_sl += 1;
                if st.consec_sl >= cfg.max_consec_sl {
                    st.locked_until_h = bar.hour_index + cfg.circuit_breaker_lock_h;
                    st.consec_sl = 0;
                } else {
                    st.cooldown_until_h = bar.hour_index + cfg.sl_cooldown_h;
                }
                return V3Action::Exit {
                    reason: ExitReason::HardStopLoss,
                    max_slippage_bps: safe_slip,
                };
            }
            let tp_mult = range_tp_mult(cfg.strategy_profile);
            if bar.high >= st.entry_px * tp_mult {
                st.active = false;
                st.is_range_trade = false;
                st.consec_sl = 0;
                st.cooldown_until_h = bar.hour_index + cfg.tp_cooldown_h;
                return V3Action::Exit {
                    reason: ExitReason::TakeProfit,
                    max_slippage_bps: safe_slip,
                };
            }
            let crash_mult = if cfg.strategy_profile == StrategyProfile::Grid {
                0.95
            } else {
                0.96
            };
            if bar.close < ind.ema20d * crash_mult || flash_crash_drop > cfg.vol_shock_max_pct {
                st.active = false;
                st.is_range_trade = false;
                if flash_crash_drop > cfg.vol_shock_max_pct {
                    st.locked_until_h = bar.hour_index + 24;
                } else {
                    st.cooldown_until_h = bar.hour_index + cfg.sl_cooldown_h;
                }
                return V3Action::Exit {
                    reason: ExitReason::MacroTrendBreak,
                    max_slippage_bps: safe_slip,
                };
            }
            if bar.high > st.peak_px {
                st.peak_px = bar.high;
            }
            return V3Action::HoldPosition;
        }

        let trail_active =
            st.peak_px >= st.entry_px * (1.0 + cfg.trail_activate_bps / 10_000.0);
        let eff_stop = if trail_active {
            st.hard_sl_px
                .max(st.peak_px * (1.0 - cfg.trail_distance_bps / 10_000.0))
        } else {
            st.hard_sl_px
        };

        if bar.low <= eff_stop {
            let reason = if trail_active {
                ExitReason::TrailingStop
            } else {
                ExitReason::HardStopLoss
            };
            st.active = false;
            st.is_range_trade = false;
            if reason == ExitReason::HardStopLoss {
                st.consec_sl += 1;
                if st.consec_sl >= cfg.max_consec_sl {
                    st.locked_until_h = bar.hour_index + cfg.circuit_breaker_lock_h;
                    st.consec_sl = 0;
                } else {
                    st.cooldown_until_h = bar.hour_index + cfg.sl_cooldown_h;
                }
            } else {
                st.consec_sl = 0;
                st.cooldown_until_h = bar.hour_index + cfg.tp_cooldown_h;
            }
            return V3Action::Exit {
                reason,
                max_slippage_bps: safe_slip,
            };
        }

        if bar.close < ind.ema20d * 0.985 || flash_crash_drop > cfg.vol_shock_max_pct {
            st.active = false;
            st.is_range_trade = false;
            if flash_crash_drop > cfg.vol_shock_max_pct {
                st.locked_until_h = bar.hour_index + 24;
            } else {
                st.cooldown_until_h = bar.hour_index + cfg.sl_cooldown_h;
            }
            return V3Action::Exit {
                reason: ExitReason::MacroTrendBreak,
                max_slippage_bps: safe_slip,
            };
        }
        if bar.high > st.peak_px {
            st.peak_px = bar.high;
        }
        return V3Action::HoldPosition;
    }

    // 2. Armor Layer 1: Circuit Breaker, Volatility Shock (>4% 1H range), & Drawdown Guard
    if bar.hour_index < st.locked_until_h {
        return V3Action::CircuitBreakerLocked {
            remaining_hours: st.locked_until_h - bar.hour_index,
        };
    }
    let range_pct = if bar.open > 0.0 {
        (bar.high - bar.low) / bar.open
    } else {
        0.0
    };
    if range_pct > cfg.vol_shock_max_pct {
        st.locked_until_h = bar.hour_index + 24;
        return V3Action::CircuitBreakerLocked {
            remaining_hours: 24,
        };
    }
    if bar.hour_index < st.cooldown_until_h {
        return V3Action::WaitCashShield("COOLDOWN_ACTIVE");
    }
    if est_gas_usd > cfg.max_gas_usd_per_tx {
        return V3Action::WaitCashShield("GAS_SPIKE_GUARD");
    }
    if ind.atr14_pct > 3.0 {
        return V3Action::WaitCashShield("VOLATILITY_STORM_SHIELD");
    }

    // Portfolio drawdown armor: in Auto mode, halve size at >6% DD, pause 48h at >10% DD
    let dd_mult = if cfg.capital_mode == CapitalMode::Auto && st.peak_equity_usd > 0.0 {
        let dd_ratio = (st.peak_equity_usd - equity_usd) / st.peak_equity_usd;
        if dd_ratio >= 0.10 {
            st.locked_until_h = bar.hour_index + 48;
            st.peak_equity_usd = equity_usd;
            return V3Action::CircuitBreakerLocked {
                remaining_hours: 48,
            };
        } else if dd_ratio >= 0.06 {
            0.50
        } else {
            1.0
        }
    } else {
        1.0
    };

    // Volatility-targeted sizing multiplier in Auto mode
    let vol_mult = if cfg.capital_mode == CapitalMode::Auto && ind.atr14_pct > 1.2 {
        (1.2 / ind.atr14_pct).clamp(0.45, 1.0)
    } else {
        1.0
    };

    // 3. Armor Layer 3: Grid Mode or Macro Cash Shield
    if cfg.strategy_profile == StrategyProfile::Grid {
        // Never catch falling knives: block if macro is trending down or bearish impulse dominates
        let macro_falling = ind.ema20d < ind.ema20d_prev24 * 0.996;
        if macro_falling
            || ind.minus_di14 > 1.35 * ind.plus_di14
            || bar.close < ind.ema20d * 0.96
        {
            return V3Action::WaitCashShield("MACRO_CASH_SHIELD_USDT");
        }
        if bar.low <= ind.ema7d * 0.988 && bar.close > bar.open && bar.close >= ind.ema7d * 0.975
        {
            let size_pct =
                adaptive_order_size_pct(equity_usd, st.consec_sl) * 0.60 * dd_mult * vol_mult;
            let notional = equity_usd * size_pct;
            if notional < 1.0 {
                return V3Action::WaitCashShield("EQUITY_TOO_LOW");
            }
            let hard_sl_px = bar.close * 0.965;
            st.active = true;
            st.is_range_trade = true;
            st.entry_px = bar.close;
            st.peak_px = bar.close;
            st.hard_sl_px = hard_sl_px;
            return V3Action::Buy {
                notional_usd: notional,
                hard_sl_px,
                max_slippage_bps: safe_slip,
            };
        }
        return V3Action::WaitCashShield("WAIT_GRID_LEVEL");
    }

    let macro_up = bar.close > ind.ema20d
        && ind.ema7d > ind.ema20d
        && ind.ema20d > ind.ema20d_prev24;
    if !macro_up {
        if matches!(
            cfg.strategy_profile,
            StrategyProfile::Hybrid | StrategyProfile::RangeMr
        ) {
            let safe_sideway = ind.ema20d >= ind.ema20d_prev24 * 0.997
                && bar.close >= ind.ema20d * 0.975
                && ind.minus_di14 <= 1.15 * ind.plus_di14;
            let oversold_bounce = bar.low <= ind.ema7d * 0.988 && bar.close > bar.open;
            if safe_sideway && oversold_bounce {
                let size_pct = match cfg.capital_mode {
                    CapitalMode::Auto => {
                        adaptive_order_size_pct(equity_usd, st.consec_sl) * dd_mult * vol_mult
                    }
                    CapitalMode::Manual => cfg.order_size_pct.clamp(0.05, 0.95),
                };
                let notional = equity_usd * size_pct * 0.50;
                if notional < 1.0 {
                    return V3Action::WaitCashShield("EQUITY_TOO_LOW");
                }
                let hard_sl_px = bar.close * 0.98;
                st.active = true;
                st.is_range_trade = true;
                st.entry_px = bar.close;
                st.peak_px = bar.close;
                st.hard_sl_px = hard_sl_px;
                return V3Action::Buy {
                    notional_usd: notional,
                    hard_sl_px,
                    max_slippage_bps: safe_slip,
                };
            }
        }
        return V3Action::WaitCashShield("MACRO_CASH_SHIELD_USDT");
    }
    if ind.minus_di14 > 1.25 * ind.plus_di14 {
        return V3Action::WaitCashShield("BEAR_IMPULSE_BLOCKED");
    }

    // 4. Pullback + Green Reversal Candle
    if !(bar.low <= ind.ema7d * 1.006 && bar.close > bar.open) {
        return V3Action::WaitCashShield("WAIT_PULLBACK_GREEN");
    }

    let size_pct = match cfg.capital_mode {
        CapitalMode::Auto => adaptive_order_size_pct(equity_usd, st.consec_sl) * dd_mult * vol_mult,
        CapitalMode::Manual => cfg.order_size_pct.clamp(0.05, 0.95),
    };
    let notional = equity_usd * size_pct;
    if notional < 1.0 {
        return V3Action::WaitCashShield("EQUITY_TOO_LOW");
    }

    let eff_hard_sl_bps = if cfg.capital_mode == CapitalMode::Auto
        && ind.atr14_pct > 0.0
        && (cfg.hard_sl_bps - 350.0).abs() < 1e-6
    {
        (ind.atr14_pct * 100.0 * 2.5).clamp(220.0, cfg.hard_sl_bps)
    } else {
        cfg.hard_sl_bps
    };
    let hard_sl_px = bar.close * (1.0 - eff_hard_sl_bps / 10_000.0);
    st.active = true;
    st.is_range_trade = false;
    st.entry_px = bar.close;
    st.peak_px = bar.close;
    st.hard_sl_px = hard_sl_px;

    V3Action::Buy {
        notional_usd: notional,
        hard_sl_px,
        max_slippage_bps: safe_slip,
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V3BacktestSummary {
    pub initial_equity_usd: f64,
    pub final_equity_usd: f64,
    pub buy_hold_final_usd: f64,
    pub return_pct: f64,
    pub buy_hold_return_pct: f64,
    pub win_rate_pct: f64,
    pub max_drawdown_pct: f64,
    pub profit_factor: f64,
    pub total_trades: usize,
    pub wins: usize,
    pub losses: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V3EquityPoint {
    pub time: u64,
    pub close: f64,
    pub ema168: f64,
    pub ema480: f64,
    pub hard_sl_px: Option<f64>,
    pub trail_stop_px: Option<f64>,
    pub v3_equity_usd: f64,
    pub buy_hold_equity_usd: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V3BacktestTrade {
    pub entry_time: u64,
    pub exit_time: u64,
    pub entry_px: f64,
    pub exit_px: f64,
    pub notional_usd: f64,
    pub fee_usd: f64,
    pub gas_usd: f64,
    pub net_pnl_usd: f64,
    pub pnl_pct: f64,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V3BacktestResult {
    pub candles_loaded: usize,
    pub warmup_required: usize,
    pub warmup_ready: bool,
    pub summary: V3BacktestSummary,
    pub equity_curve: Vec<V3EquityPoint>,
    pub trades: Vec<V3BacktestTrade>,
    pub notes: Vec<String>,
}

struct OpenBacktestTrade {
    entry_time: u64,
    entry_px: f64,
    notional_usd: f64,
    entry_fee_usd: f64,
    entry_gas_usd: f64,
}

/// Pure single-pass V3 historical backtest over closed 1H candles (oldest -> newest).
pub fn run_v3_backtest(
    cfg: &V3Config,
    candles: &[Candle1H],
    initial_equity_usd: f64,
    est_gas_usd: f64,
    fee_bps: f64,
) -> V3BacktestResult {
    let init_eq = if initial_equity_usd.is_finite() && initial_equity_usd > 0.0 {
        initial_equity_usd
    } else {
        1_000.0
    };
    let gas = if est_gas_usd.is_finite() && est_gas_usd >= 0.0 {
        est_gas_usd
    } else {
        0.0
    };
    let fee_rate = if fee_bps.is_finite() && fee_bps >= 0.0 {
        fee_bps / 10_000.0
    } else {
        0.0
    };

    let candles_loaded = candles.len();
    let warmup_ready = candles_loaded >= V3_WARMUP_CANDLES_1H;
    let mut notes = Vec::new();

    if candles_loaded == 0 {
        notes.push("No closed 1H candles available for backtest.".to_string());
        return V3BacktestResult {
            candles_loaded: 0,
            warmup_required: V3_WARMUP_CANDLES_1H,
            warmup_ready: false,
            summary: V3BacktestSummary {
                initial_equity_usd: init_eq,
                final_equity_usd: init_eq,
                buy_hold_final_usd: init_eq,
                return_pct: 0.0,
                buy_hold_return_pct: 0.0,
                win_rate_pct: 0.0,
                max_drawdown_pct: 0.0,
                profit_factor: 0.0,
                total_trades: 0,
                wins: 0,
                losses: 0,
            },
            equity_curve: Vec::new(),
            trades: Vec::new(),
            notes,
        };
    }

    if !warmup_ready {
        notes.push(format!(
            "Insufficient closed 1H candles ({candles_loaded} < {} warmup bars): showing ETH Buy & Hold baseline only.",
            V3_WARMUP_CANDLES_1H
        ));
    }

    let (ema168, ema480, ind_series) = compute_ema_and_indicators(candles);
    let base_close = candles
        .first()
        .map(|c| c.close)
        .filter(|c| c.is_finite() && *c > 0.0);

    let mut st = V3State::default();
    let mut realized_equity = init_eq;
    let mut open_trade: Option<OpenBacktestTrade> = None;
    let mut equity_curve = Vec::with_capacity(candles_loaded);
    let mut trades = Vec::new();
    let mut peak_equity = init_eq;
    let mut max_drawdown_pct = 0.0_f64;

    for (i, &bar) in candles.iter().enumerate() {
        let buy_hold_equity_usd = match base_close {
            Some(b) if bar.close.is_finite() => (init_eq * (bar.close / b)).max(0.0),
            _ => init_eq,
        };

        if let Some(ind) = ind_series[i] {
            let prev_peak = st.peak_px;
            let prev_entry = st.entry_px;

            match evaluate_v3_bar(cfg, &mut st, bar, ind, realized_equity, gas) {
                V3Action::Buy { notional_usd, .. } => {
                    open_trade = Some(OpenBacktestTrade {
                        entry_time: bar.hour_index * 3600,
                        entry_px: bar.close,
                        notional_usd,
                        entry_fee_usd: notional_usd * fee_rate,
                        entry_gas_usd: gas,
                    });
                }
                V3Action::Exit { reason, .. } => {
                    if let Some(t) = open_trade.take() {
                        let exit_px = match reason {
                            ExitReason::HardStopLoss | ExitReason::TrailingStop => {
                                let peak = prev_peak.max(bar.high);
                                let trail_active = peak
                                    >= prev_entry * (1.0 + cfg.trail_activate_bps / 10_000.0);
                                let eff_stop = if trail_active {
                                    st.hard_sl_px
                                        .max(peak * (1.0 - cfg.trail_distance_bps / 10_000.0))
                                } else {
                                    st.hard_sl_px
                                };
                                bar.open.min(eff_stop).max(0.0)
                            }
                            ExitReason::TakeProfit => {
                                let tp_px = prev_entry * range_tp_mult(cfg.strategy_profile);
                                bar.open.max(tp_px)
                            }
                            ExitReason::MacroTrendBreak => bar.close,
                        };

                        let exit_notional = if t.entry_px > 0.0 {
                            t.notional_usd * (exit_px / t.entry_px)
                        } else {
                            0.0
                        };
                        let exit_fee_usd = exit_notional * fee_rate;
                        let fee_usd = t.entry_fee_usd + exit_fee_usd;
                        let gas_usd = t.entry_gas_usd + gas;
                        let net_pnl_usd = (exit_notional - t.notional_usd) - fee_usd - gas_usd;
                        let pnl_pct = if t.notional_usd > 0.0 {
                            net_pnl_usd / t.notional_usd * 100.0
                        } else {
                            0.0
                        };
                        realized_equity = (realized_equity + net_pnl_usd).max(0.0);

                        trades.push(V3BacktestTrade {
                            entry_time: t.entry_time,
                            exit_time: bar.hour_index * 3600,
                            entry_px: t.entry_px,
                            exit_px,
                            notional_usd: t.notional_usd,
                            fee_usd,
                            gas_usd,
                            net_pnl_usd,
                            pnl_pct,
                            reason: reason.as_str().to_string(),
                        });
                    }
                }
                V3Action::HoldPosition
                | V3Action::WaitCashShield(_)
                | V3Action::CircuitBreakerLocked { .. } => {}
            }
        }

        let v3_equity_usd = match &open_trade {
            Some(t) if t.entry_px > 0.0 => (realized_equity
                + t.notional_usd * (bar.close / t.entry_px - 1.0)
                - t.entry_fee_usd
                - t.entry_gas_usd)
                .max(0.0),
            _ => realized_equity,
        };

        let (hard_sl_px, trail_stop_px) = if st.active {
            let trail_active =
                st.peak_px >= st.entry_px * (1.0 + cfg.trail_activate_bps / 10_000.0);
            let trail_px = if trail_active {
                Some(
                    st.hard_sl_px
                        .max(st.peak_px * (1.0 - cfg.trail_distance_bps / 10_000.0)),
                )
            } else {
                None
            };
            (Some(st.hard_sl_px), trail_px)
        } else {
            (None, None)
        };

        if v3_equity_usd > peak_equity {
            peak_equity = v3_equity_usd;
        }
        if peak_equity > 0.0 {
            let dd = (peak_equity - v3_equity_usd) / peak_equity * 100.0;
            if dd > max_drawdown_pct {
                max_drawdown_pct = dd;
            }
        }

        equity_curve.push(V3EquityPoint {
            time: bar.hour_index * 3600,
            close: bar.close,
            ema168: ema168[i],
            ema480: ema480[i],
            hard_sl_px,
            trail_stop_px,
            v3_equity_usd,
            buy_hold_equity_usd,
        });
    }

    if open_trade.is_some() {
        notes.push(
            "An open V3 position remains active at the end of the backtest window (marked to market at last close)."
                .to_string(),
        );
    }

    let final_equity_usd = equity_curve
        .last()
        .map(|p| p.v3_equity_usd)
        .unwrap_or(init_eq);
    let buy_hold_final_usd = equity_curve
        .last()
        .map(|p| p.buy_hold_equity_usd)
        .unwrap_or(init_eq);
    let return_pct = (final_equity_usd - init_eq) / init_eq * 100.0;
    let buy_hold_return_pct = (buy_hold_final_usd - init_eq) / init_eq * 100.0;

    let total_trades = trades.len();
    let wins = trades.iter().filter(|t| t.net_pnl_usd > 0.0).count();
    let losses = trades.iter().filter(|t| t.net_pnl_usd <= 0.0).count();
    let win_rate_pct = if total_trades > 0 {
        wins as f64 / total_trades as f64 * 100.0
    } else {
        0.0
    };

    let gross_profit: f64 = trades
        .iter()
        .filter(|t| t.net_pnl_usd > 0.0)
        .map(|t| t.net_pnl_usd)
        .sum();
    let gross_loss: f64 = trades
        .iter()
        .filter(|t| t.net_pnl_usd < 0.0)
        .map(|t| -t.net_pnl_usd)
        .sum();
    let profit_factor = if gross_loss > 0.0 {
        gross_profit / gross_loss
    } else if gross_profit > 0.0 {
        notes.push("Profit factor capped at 999.99 (0 losing trades in window).".to_string());
        999.99
    } else {
        0.0
    };

    V3BacktestResult {
        candles_loaded,
        warmup_required: V3_WARMUP_CANDLES_1H,
        warmup_ready,
        summary: V3BacktestSummary {
            initial_equity_usd: init_eq,
            final_equity_usd,
            buy_hold_final_usd,
            return_pct,
            buy_hold_return_pct,
            win_rate_pct,
            max_drawdown_pct,
            profit_factor,
            total_trades,
            wins,
            losses,
        },
        equity_curve,
        trades,
        notes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::{load_v3_state, migrate, open_in_memory, save_v3_state};

    fn uptrend_indicators() -> V3Indicators {
        V3Indicators {
            ema7d: 2_010.0,
            ema20d: 1_900.0,
            ema20d_prev24: 1_880.0,
            plus_di14: 28.0,
            minus_di14: 15.0,
            atr14_pct: 0.8,
        }
    }

    fn pullback_green_bar(hour_index: u64, close: f64) -> Candle1H {
        Candle1H {
            hour_index,
            open: close - 10.0,
            high: close + 5.0,
            low: 2_015.0, // <= 2010 * 1.006 = 2022.06
            close,
        }
    }

    #[test]
    fn test_cash_shield_blocks_downtrend() {
        let cfg = V3Config::default();
        let mut st = V3State::default();
        let ind = V3Indicators {
            ema7d: 1_620.0,
            ema20d: 1_750.0,
            ema20d_prev24: 1_780.0,
            plus_di14: 12.0,
            minus_di14: 30.0,
            atr14_pct: 0.8,
        };
        let bar = Candle1H {
            hour_index: 1000,
            open: 1_530.0,
            high: 1_550.0,
            low: 1_520.0,
            close: 1_543.91,
        };
        let action = evaluate_v3_bar(&cfg, &mut st, bar, ind, 1_000.0, 0.005);
        assert_eq!(action, V3Action::WaitCashShield("MACRO_CASH_SHIELD_USDT"));
        assert!(!st.active);
    }

    #[test]
    fn test_buy_on_uptrend_pullback_green() {
        let mut cfg = V3Config::default();
        cfg.capital_mode = CapitalMode::Manual;
        let mut st = V3State::default();
        let ind = uptrend_indicators();
        let bar = pullback_green_bar(1000, 2_020.0);
        let action = evaluate_v3_bar(&cfg, &mut st, bar, ind, 1_000.0, 0.005);
        match action {
            V3Action::Buy {
                notional_usd,
                hard_sl_px,
                max_slippage_bps,
            } => {
                assert!((notional_usd - 950.0).abs() < 1e-6);
                assert!((hard_sl_px - 2_020.0 * 0.965).abs() < 1e-6);
                assert!(max_slippage_bps <= 50);
            }
            other => panic!("Expected Buy, got {other:?}"),
        }
        assert!(st.active);
    }

    #[test]
    fn test_trailing_stop_rides_wave() {
        let cfg = V3Config::default();
        let mut st = V3State {
            active: true,
            entry_px: 2_000.0,
            peak_px: 2_000.0,
            hard_sl_px: 2_000.0 * 0.965,
            ..Default::default()
        };
        let ind = V3Indicators {
            ema7d: 2_050.0,
            ema20d: 1_900.0,
            ema20d_prev24: 1_880.0,
            plus_di14: 30.0,
            minus_di14: 12.0,
            atr14_pct: 0.8,
        };

        // Price surges to $2,200 (+10% -> activates trailing stop at +4%)
        let bar_peak = Candle1H {
            hour_index: 1001,
            open: 2_150.0,
            high: 2_200.0,
            low: 2_145.0,
            close: 2_180.0,
        };
        assert_eq!(
            evaluate_v3_bar(&cfg, &mut st, bar_peak, ind, 1_000.0, 0.005),
            V3Action::HoldPosition
        );
        assert!((st.peak_px - 2_200.0).abs() < 1e-6);

        // Price retraces to $2,130 (-3.18% from peak -> triggers trailing stop at 2200 * 0.97 = 2134)
        let bar_retrace = Candle1H {
            hour_index: 1002,
            open: 2_175.0,
            high: 2_180.0,
            low: 2_130.0,
            close: 2_132.0,
        };
        assert_eq!(
            evaluate_v3_bar(&cfg, &mut st, bar_retrace, ind, 1_000.0, 0.005),
            V3Action::Exit {
                reason: ExitReason::TrailingStop,
                max_slippage_bps: 50,
            }
        );
        assert!(!st.active);
        assert_eq!(st.consec_sl, 0);
    }

    #[test]
    fn test_two_consecutive_sl_triggers_72h_lock() {
        let cfg = V3Config::default();
        let ind = uptrend_indicators();
        let mut st = V3State {
            active: true,
            entry_px: 2_000.0,
            peak_px: 2_000.0,
            hard_sl_px: 1_930.0,
            ..Default::default()
        };

        // First HardStopLoss at hour 1000
        let sl1 = Candle1H {
            hour_index: 1000,
            open: 1_960.0,
            high: 1_965.0,
            low: 1_925.0,
            close: 1_935.0,
        };
        assert_eq!(
            evaluate_v3_bar(&cfg, &mut st, sl1, ind, 1_000.0, 0.005),
            V3Action::Exit {
                reason: ExitReason::HardStopLoss,
                max_slippage_bps: 50,
            }
        );
        assert_eq!(st.consec_sl, 1);

        // Re-enter after cooldown and hit second HardStopLoss at hour 1030
        st.active = true;
        st.entry_px = 2_000.0;
        st.peak_px = 2_000.0;
        st.hard_sl_px = 1_930.0;

        let sl2 = Candle1H {
            hour_index: 1030,
            open: 1_960.0,
            high: 1_965.0,
            low: 1_920.0,
            close: 1_930.0,
        };
        assert_eq!(
            evaluate_v3_bar(&cfg, &mut st, sl2, ind, 1_000.0, 0.005),
            V3Action::Exit {
                reason: ExitReason::HardStopLoss,
                max_slippage_bps: 50,
            }
        );
        assert_eq!(st.locked_until_h, 1030 + 72);

        // Any buy attempt during next 72h returns CircuitBreakerLocked
        let buy_try = pullback_green_bar(1050, 2_020.0);
        assert_eq!(
            evaluate_v3_bar(&cfg, &mut st, buy_try, ind, 1_000.0, 0.005),
            V3Action::CircuitBreakerLocked {
                remaining_hours: (1030 + 72) - 1050,
            }
        );
    }

    #[test]
    fn test_vol_shock_candle_locks_24h() {
        let cfg = V3Config::default();
        let mut st = V3State::default();
        let ind = uptrend_indicators();
        // (high - low) / open == (2100 - 2000) / 2000 == 0.05 (5% > 4%)
        let bar = Candle1H {
            hour_index: 2000,
            open: 2_000.0,
            high: 2_100.0,
            low: 2_000.0,
            close: 2_020.0,
        };
        assert_eq!(
            evaluate_v3_bar(&cfg, &mut st, bar, ind, 1_000.0, 0.005),
            V3Action::CircuitBreakerLocked {
                remaining_hours: 24,
            }
        );
        assert_eq!(st.locked_until_h, 2024);
    }

    #[test]
    fn test_slippage_clamped_to_50_bps() {
        let mut cfg = V3Config::default();
        cfg.max_slippage_bps = 150;

        let mut st = V3State::default();
        let ind = uptrend_indicators();
        let buy_bar = pullback_green_bar(3000, 2_020.0);
        match evaluate_v3_bar(&cfg, &mut st, buy_bar, ind, 1_000.0, 0.005) {
            V3Action::Buy {
                max_slippage_bps, ..
            } => assert_eq!(max_slippage_bps, 50),
            other => panic!("Expected Buy, got {other:?}"),
        }

        let exit_bar = Candle1H {
            hour_index: 3001,
            open: 1_960.0,
            high: 1_965.0,
            low: 1_920.0,
            close: 1_930.0,
        };
        match evaluate_v3_bar(&cfg, &mut st, exit_bar, ind, 1_000.0, 0.005) {
            V3Action::Exit {
                max_slippage_bps, ..
            } => assert_eq!(max_slippage_bps, 50),
            other => panic!("Expected Exit, got {other:?}"),
        }
    }

    #[test]
    fn test_v3_state_db_persistence() {
        let conn = open_in_memory().expect("open_in_memory");
        migrate(&conn).expect("migrate");

        assert_eq!(load_v3_state(&conn).expect("default load"), V3State::default());

        let saved = V3State {
            active: true,
            entry_px: 2_020.5,
            peak_px: 2_150.0,
            hard_sl_px: 1_949.7825,
            consec_sl: 1,
            locked_until_h: 500_072,
            cooldown_until_h: 500_024,
            ..Default::default()
        };
        save_v3_state(&conn, &saved, 1_700_000_000_000).expect("save_v3_state");
        let loaded = load_v3_state(&conn).expect("load_v3_state");
        assert_eq!(loaded, saved);
    }

    #[test]
    fn test_v3_state_legacy_json_deserializes() {
        let legacy_json = r#"{
            "active": true,
            "entry_px": 2500.0,
            "peak_px": 2610.0,
            "hard_sl_px": 2412.5,
            "consec_sl": 1,
            "locked_until_h": 0,
            "cooldown_until_h": 490000
        }"#;
        let st: V3State = serde_json::from_str(legacy_json).expect("legacy 7-field json");
        assert!(st.active);
        assert_eq!(st.last_bar_h, 0);
        assert_eq!(st.equity_usd, 0.0);
        assert_eq!(st.entry_notional_usd, 0.0);
        assert_eq!(st.open_cycle_id, None);
        assert!((st.effective_equity_usd(1_000.0) - 1_000.0).abs() < 1e-9);

        let st_positive = V3State {
            equity_usd: 1_234.5,
            ..st
        };
        assert!((st_positive.effective_equity_usd(1_000.0) - 1_234.5).abs() < 1e-9);
    }

    #[test]
    fn test_indicators_series_matches_single_bar() {
        let mut candles = Vec::with_capacity(550);
        for i in 0..550usize {
            let base = 1_800.0 + i as f64 * 1.15 + ((i % 7) as f64 - 3.0) * 2.5;
            candles.push(Candle1H {
                hour_index: 480_000 + i as u64,
                open: base - 2.0,
                high: base + 6.0,
                low: base - 5.0,
                close: base,
            });
        }

        let series = compute_v3_indicators_series(&candles);
        assert_eq!(series.len(), candles.len());
        assert!(series[..V3_WARMUP_CANDLES_1H - 1].iter().all(Option::is_none));

        for i in (V3_WARMUP_CANDLES_1H - 1)..candles.len() {
            let single = compute_v3_indicators(&candles[..=i]).expect("single bar >= 505");
            let batch = series[i].expect("series >= 505");
            assert!((batch.ema7d - single.ema7d).abs() < 1e-12, "bar {i} ema7d");
            assert!((batch.ema20d - single.ema20d).abs() < 1e-12, "bar {i} ema20d");
            assert!(
                (batch.ema20d_prev24 - single.ema20d_prev24).abs() < 1e-12,
                "bar {i} ema20d_prev24"
            );
            assert!(
                (batch.plus_di14 - single.plus_di14).abs() < 1e-12,
                "bar {i} plus_di14"
            );
            assert!(
                (batch.minus_di14 - single.minus_di14).abs() < 1e-12,
                "bar {i} minus_di14"
            );
        }
    }

    #[test]
    fn test_backtest_under_505_bars_returns_buy_hold_and_note() {
        let cfg = V3Config::default();
        let candles: Vec<Candle1H> = (0..200usize)
            .map(|i| {
                let c = 2_000.0 + i as f64 * 2.0;
                Candle1H {
                    hour_index: 480_000 + i as u64,
                    open: c - 1.0,
                    high: c + 2.0,
                    low: c - 2.0,
                    close: c,
                }
            })
            .collect();

        let res = run_v3_backtest(&cfg, &candles, 1_000.0, 0.008, 5.0);
        assert_eq!(res.candles_loaded, 200);
        assert_eq!(res.warmup_required, 505);
        assert!(!res.warmup_ready);
        assert!(res.trades.is_empty());
        assert_eq!(res.equity_curve.len(), 200);
        assert!(res
            .equity_curve
            .iter()
            .all(|p| (p.v3_equity_usd - 1_000.0).abs() < 1e-9));
        assert!(res.summary.buy_hold_final_usd > 1_000.0);
        assert_eq!(res.summary.profit_factor, 0.0);
        assert_eq!(res.summary.max_drawdown_pct, 0.0);
        assert!(!res.notes.is_empty());
    }

    #[test]
    fn test_backtest_uptrend_pullback_trailing_win_and_zero_loss_pf() {
        let cfg = V3Config::default();
        let mut candles = Vec::with_capacity(560);
        // 510 warmup bars: gentle uptrend then steady +0.5/bar so ema7d > ema20d > ema20d_prev24
        // while keeping +DI14 strong and low slightly above ema7d*1.006 until the pullback bar.
        let mut c = 2_000.0;
        for i in 0..510usize {
            let step = if i < 498 { 0.15 } else { 0.50 };
            if i > 0 {
                c += step;
            }
            candles.push(Candle1H {
                hour_index: 480_000 + i as u64,
                open: c - 0.5,
                high: c + 1.0,
                low: c + 0.1,
                close: c,
            });
        }
        let last_c = candles.last().unwrap().close;
        // Bar 510: green pullback touching ema7d*1.006 without triggering Bear-Impulse (-DI <= 1.25 * +DI)
        candles.push(Candle1H {
            hour_index: 480_510,
            open: last_c - 2.0,
            high: last_c + 3.0,
            low: last_c - 4.8,
            close: last_c + 1.5,
        });
        // Bars 511..=516: rally +8% -> activates trailing stop (+4%) and pushes peak
        let entry_c = candles.last().unwrap().close;
        for step in 1..=6usize {
            let c = entry_c * (1.0 + step as f64 * 0.015);
            candles.push(Candle1H {
                hour_index: 480_510 + step as u64,
                open: c - 5.0,
                high: c + 5.0,
                low: c - 6.0,
                close: c,
            });
        }
        // Bar 517: retrace > 3% from peak -> triggers TrailingStop exit
        let peak_c = candles.last().unwrap().high;
        let stop_hit = peak_c * 0.965;
        candles.push(Candle1H {
            hour_index: 480_517,
            open: peak_c - 10.0,
            high: peak_c - 5.0,
            low: stop_hit,
            close: stop_hit + 5.0,
        });

        let res = run_v3_backtest(&cfg, &candles, 1_000.0, 0.008, 5.0);
        assert!(res.warmup_ready);
        assert_eq!(res.summary.total_trades, 1, "notes: {:?}", res.notes);
        assert_eq!(res.summary.wins, 1);
        assert_eq!(res.summary.losses, 0);
        assert_eq!(res.trades[0].reason, "TRAILING_STOP");
        assert!(res.trades[0].fee_usd > 0.0);
        assert!(res.trades[0].gas_usd > 0.0);
        assert!(res.trades[0].net_pnl_usd > 0.0);
        assert_eq!(res.summary.profit_factor, 999.99);
        assert!(res.summary.profit_factor.is_finite());
        let expected_ret = (res.summary.final_equity_usd - 1_000.0) / 1_000.0 * 100.0;
        assert!((res.summary.return_pct - expected_ret).abs() < 1e-9);
        // Verify camelCase serialization matches Contract #1
        let json_val = serde_json::to_value(&res).expect("serialize backtest");
        assert!(json_val["summary"]["winRatePct"].is_number());
        assert!(json_val["equityCurve"][0]["buyHoldEquityUsd"].is_number());
        assert!(json_val["trades"][0]["netPnlUsd"].is_number());
    }

    #[test]
    fn test_adaptive_capital_mode_tiers_and_sl_derisking() {
        assert!((adaptive_order_size_pct(50.0, 0) - 0.90).abs() < 1e-9);
        assert!((adaptive_order_size_pct(500.0, 0) - 0.75).abs() < 1e-9);
        assert!((adaptive_order_size_pct(5_000.0, 0) - 0.60).abs() < 1e-9);
        assert!((adaptive_order_size_pct(25_000.0, 0) - 0.40).abs() < 1e-9);
        assert!((adaptive_order_size_pct(100_000.0, 0) - 0.25).abs() < 1e-9);
        assert!((adaptive_order_size_pct(5_000.0, 1) - 0.60 * 0.65).abs() < 1e-9);

        let mut env_manual = BTreeMap::new();
        env_manual.insert("V3_CAPITAL_MODE".to_string(), "MANUAL".to_string());
        env_manual.insert("V3_ORDER_SIZE_PCT".to_string(), "0.50".to_string());
        let cfg_manual = V3Config::from_env(&env_manual);
        assert_eq!(cfg_manual.capital_mode, CapitalMode::Manual);
        assert!((cfg_manual.order_size_pct - 0.50).abs() < 1e-9);

        let cfg_auto = V3Config::from_env(&BTreeMap::new());
        assert_eq!(cfg_auto.capital_mode, CapitalMode::Auto);
    }

    #[test]
    fn test_hybrid_vs_trend_only_sideway_scalp_and_downtrend_shield() {
        let ind = V3Indicators {
            ema7d: 2_000.0,
            ema20d: 2_020.0,
            ema20d_prev24: 2_022.0, // !macro_up (sideway/mild pullback)
            plus_di14: 20.0,
            minus_di14: 22.0, // <= 1.25 * plus_di14
            atr14_pct: 0.8,
        };
        let sideway_bounce = Candle1H {
            hour_index: 1000,
            open: 1_960.0,
            high: 1_985.0,
            low: 1_955.0, // <= 2000 * 0.985 = 1970
            close: 1_980.0, // >= 2020 * 0.965 = 1949.3 and close > open
        };

        // TrendOnly blocks sideway entry
        let mut cfg_trend = V3Config::default();
        cfg_trend.strategy_profile = StrategyProfile::TrendOnly;
        let mut st_trend = V3State::default();
        assert_eq!(
            evaluate_v3_bar(&cfg_trend, &mut st_trend, sideway_bounce, ind, 1_000.0, 0.005),
            V3Action::WaitCashShield("MACRO_CASH_SHIELD_USDT")
        );

        // Hybrid enters 50% size Range scalp with 2% hard SL
        let mut cfg_hybrid = V3Config::default();
        cfg_hybrid.strategy_profile = StrategyProfile::Hybrid;
        cfg_hybrid.capital_mode = CapitalMode::Manual;
        cfg_hybrid.order_size_pct = 0.80;
        let mut st_hybrid = V3State::default();
        match evaluate_v3_bar(&cfg_hybrid, &mut st_hybrid, sideway_bounce, ind, 1_000.0, 0.005) {
            V3Action::Buy {
                notional_usd,
                hard_sl_px,
                ..
            } => {
                assert!((notional_usd - 400.0).abs() < 1e-6);
                assert!((hard_sl_px - 1_980.0 * 0.98).abs() < 1e-6);
            }
            other => panic!("expected Hybrid Buy, got {other:?}"),
        }
        assert!(st_hybrid.is_range_trade);

        // Range trade holds through mild sideway (0.975 * ema20d) and takes profit at +2.5%
        let hold_bar = Candle1H {
            hour_index: 1001,
            open: 1_975.0,
            high: 1_995.0,
            low: 1_960.0,
            close: 1_970.0, // 0.975 * 2020 = 1969.5 (> 0.955 * ema20d)
        };
        assert_eq!(
            evaluate_v3_bar(&cfg_hybrid, &mut st_hybrid, hold_bar, ind, 1_000.0, 0.005),
            V3Action::HoldPosition
        );
        let tp_bar = Candle1H {
            hour_index: 1002,
            open: 1_975.0,
            high: 1_980.0 * 1.03,
            low: 1_970.0,
            close: 2_030.0,
        };
        assert!(matches!(
            evaluate_v3_bar(&cfg_hybrid, &mut st_hybrid, tp_bar, ind, 1_000.0, 0.005),
            V3Action::Exit {
                reason: ExitReason::TakeProfit,
                ..
            }
        ));
        assert!(!st_hybrid.is_range_trade);

        // Deep downtrend (close < ema20d * 0.965) stays 100% Cash Shield even in Hybrid
        let deep_drop = Candle1H {
            hour_index: 1001,
            open: 1_900.0,
            high: 1_925.0,
            low: 1_890.0,
            close: 1_920.0, // < 2020 * 0.965 = 1949.3
        };
        let mut st_deep = V3State::default();
        assert_eq!(
            evaluate_v3_bar(&cfg_hybrid, &mut st_deep, deep_drop, ind, 1_000.0, 0.005),
            V3Action::WaitCashShield("MACRO_CASH_SHIELD_USDT")
        );
    }

    #[test]
    fn test_grid_strategy_profile_entry_tp_and_crash_guard() {
        let mut cfg = V3Config::default();
        cfg.strategy_profile = StrategyProfile::Grid;
        assert_eq!(StrategyProfile::from_str("GRID"), Some(StrategyProfile::Grid));
        assert_eq!(StrategyProfile::from_str("SPOT_GRID"), Some(StrategyProfile::Grid));
        assert_eq!(StrategyProfile::from_str("RANGE_MR"), Some(StrategyProfile::RangeMr));
        assert_eq!(StrategyProfile::Grid.as_str(), "GRID");
        assert_eq!(StrategyProfile::RangeMr.as_str(), "RANGE_MR");

        let ind = V3Indicators {
            ema7d: 2_000.0,
            ema20d: 2_020.0,
            ema20d_prev24: 2_020.0,
            plus_di14: 20.0,
            minus_di14: 22.0,
            atr14_pct: 0.8,
        };
        let entry_bar = Candle1H {
            hour_index: 1000,
            open: 1_960.0,
            high: 1_985.0,
            low: 1_955.0, // <= 2000 * 0.985 = 1970
            close: 1_980.0,
        };
        let mut st = V3State::default();
        match evaluate_v3_bar(&cfg, &mut st, entry_bar, ind, 1_000.0, 0.005) {
            V3Action::Buy {
                notional_usd,
                hard_sl_px,
                ..
            } => {
                // 60% of adaptive_order_size_pct(1000, 0) = 0.60 * 0.60 * 1000 = 360
                assert!((notional_usd - 360.0).abs() < 1e-6);
                assert!((hard_sl_px - 1_980.0 * 0.965).abs() < 1e-6);
            }
            other => panic!("expected Grid Buy, got {other:?}"),
        }

        // +2.4% take profit triggers exit
        let tp_bar = Candle1H {
            hour_index: 1001,
            open: 1_985.0,
            high: 1_980.0 * 1.025,
            low: 1_980.0,
            close: 2_028.0,
        };
        assert_eq!(
            evaluate_v3_bar(&cfg, &mut st, tp_bar, ind, 1_000.0, 0.005),
            V3Action::Exit {
                reason: ExitReason::TakeProfit,
                max_slippage_bps: 50,
            }
        );
        assert!(!st.active);

        // Crash guard blocks entry when close < ema20d * 0.92
        let crash_bar = Candle1H {
            hour_index: 1002,
            open: 1_850.0,
            high: 1_860.0,
            low: 1_820.0,
            close: 1_840.0, // < 2020 * 0.92 = 1858.4
        };
        let mut st_crash = V3State::default();
        assert_eq!(
            evaluate_v3_bar(&cfg, &mut st_crash, crash_bar, ind, 1_000.0, 0.005),
            V3Action::WaitCashShield("MACRO_CASH_SHIELD_USDT")
        );
    }

    #[test]
    #[ignore = "requires legacy fixtures 04_du_lieu/candles_year_1h.json + candles_2years_1h.json (not present in V5 workspace)"]
    fn test_grid_backtest_on_historical_1h_fixtures() {
        #[derive(serde::Deserialize)]
        struct FixtureFile {
            candles: Vec<FixtureBar>,
        }
        #[derive(serde::Deserialize)]
        struct FixtureBar {
            ts: u64,
            open: f64,
            high: f64,
            low: f64,
            close: f64,
        }

        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../04_du_lieu");
        for name in ["candles_year_1h.json", "candles_2years_1h.json"] {
            let path = base.join(name);
            let raw = match std::fs::read_to_string(&path) {
                Ok(raw) => raw,
                Err(_) => {
                    eprintln!("skip {name}: legacy 04_du_lieu fixture not present in V5 workspace");
                    continue;
                }
            };
            let parsed: FixtureFile = serde_json::from_str(&raw).expect("fixture valid json");
            let candles: Vec<Candle1H> = parsed
                .candles
                .into_iter()
                .map(|c| Candle1H {
                    hour_index: c.ts / 3_600_000,
                    open: c.open,
                    high: c.high,
                    low: c.low,
                    close: c.close,
                })
                .collect();

            for prof in [StrategyProfile::Hybrid, StrategyProfile::TrendOnly, StrategyProfile::Grid] {
                let mut cfg = V3Config::default();
                cfg.strategy_profile = prof;
                let res = run_v3_backtest(&cfg, &candles, 1_000.0, 0.008, 5.0);
                let years = (candles.len().saturating_sub(V3_WARMUP_CANDLES_1H) as f64) / 8760.0;
                let apr_pct = if years > 0.0 && res.summary.final_equity_usd > 0.0 {
                    ((res.summary.final_equity_usd / 1_000.0).powf(1.0 / years) - 1.0) * 100.0
                } else {
                    0.0
                };
                println!(
                    "[1H-AUDIT] {name} {prof:?}: bars={} trades={} WR={:.1}% PF={:.2} MaxDD={:.2}% Ret={:.2}% APR={:.2}% (BuyHold={:.2}%)",
                    candles.len(),
                    res.summary.total_trades,
                    res.summary.win_rate_pct,
                    res.summary.profit_factor,
                    res.summary.max_drawdown_pct,
                    res.summary.return_pct,
                    apr_pct,
                    res.summary.buy_hold_return_pct
                );
                assert!(res.warmup_ready, "{name} {prof:?} warmup should be ready");
                assert!(res.summary.total_trades > 0, "{name} {prof:?} should execute trades");
                assert!(res.summary.final_equity_usd.is_finite(), "{name} {prof:?} equity finite");
                assert!(
                    res.summary.return_pct > 0.0,
                    "{name} {prof:?} should be profitable, got {:.2}%",
                    res.summary.return_pct
                );
                assert!(
                    res.summary.max_drawdown_pct < 15.0,
                    "{name} {prof:?} max drawdown should stay bounded (<15%), got {:.2}%",
                    res.summary.max_drawdown_pct
                );
            }
        }
    }
}

```


---

# crates/api/src/v4_live.rs

```rust
//! V4 REST API Handlers (Feature #13):
//! - `GET  /api/v4/signal?pair=&network=`
//! - `GET  /api/v4/portfolio`
//! - `GET  /api/v4/portfolio/presets` (3 preset Crypto+Tech, mặc định `CRYPTO_TECH_CORE`, không GLD/SLV)
//! - `POST /api/v4/portfolio/evaluate-basket` (Pair Selection Advisor)
//! - `POST /api/v4/backtest` (100..=17520 bars; chỉ `ROTATION_1D` (mặc định) | `DONCHIAN_4H`;
//!   mọi chiến lược V4 1H cũ trả 400 `strategy_retired`). V4.2 mặc định rotation: rebalance 14 ngày,
//!   portfolio target vol 0.28, DD brake k=3.0/floor=0.40, `minWeightDelta=0.05`.
//! - `POST /api/v4/wfo` (410 Gone `strategy_retired` — WFO chỉ dành cho V4 1H cũ đã xóa)
//! - `GET  /api/v4/wfo/{job_id}` (đọc trạng thái job cũ nếu có)
//! - `GET  /api/orders?pair=&limit=` (with `txHashShort`, `explorerUrl`, top-level `explorer`)

use std::collections::{BTreeMap, BTreeSet};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

use engine::config::Network;
use engine::db;
use engine::v4_backtest::{
    V4BacktestMetrics, V4BacktestResult, V4EquityPoint, V4RegimeAttribution,
};
use engine::v4_basket::{
    default_portfolio_preset, evaluate_basket, portfolio_presets, AssetSector,
    PRESET_CRYPTO_TECH_CORE,
};
use engine::v4_features::{CandleBar, V4_WARMUP_BARS};
use engine::v4_donchian::{
    resample_4h_to_daily_series, run_donchian_4h_backtest, Donchian4HConfig, DONCHIAN_WARMUP_BARS,
};
use engine::v4_rotation::{
    align_daily_series, run_rotation_backtest, AlignedDailyMatrix, RotationBacktestConfig,
    RotationBacktestResult, RotationSeries, ROTATION_WARMUP_DAYS,
};
use engine::v4_sizing::V4SizingConfig;
use engine::v4_strategy::{V4Strategy, V4StrategyConfig};
use engine::v4_wfo::V4WfoResult;

use crate::app::{
    bad_gateway, bad_request, blocking, ok_json, require_token, server_error, serve_cached,
    ActiveWfoJob, AppState,
};
use crate::feeds::{self, normalize_trading_pair, DailySeries};
use crate::v4_worker::{V4PairWorkerState, DEFAULT_INITIAL_EQUITY_USD};

const MIN_BACKTEST_BARS: usize = 100;
const MAX_BACKTEST_BARS: usize = 17_520;

/// Trần số mã trong một rổ backtest rotation (spec cho phép 20–30 mã; chặn trên để bảo RAM/API).
const ROTATION_MAX_SYMBOLS: usize = 40;
/// Số nến 1D tối đa (~5 năm UTC).
const ROTATION_MAX_DAILY_BARS: usize = 1_825;

#[inline]
fn finite_opt(v: f64) -> Option<f64> {
    v.is_finite().then_some(v)
}

#[inline]
fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

fn short_tx_hash(h: &str) -> String {
    let trimmed = h.trim();
    if trimmed.len() <= 16 {
        trimmed.to_string()
    } else {
        format!("{}...{}", &trimmed[..6], &trimmed[trimmed.len() - 6..])
    }
}

fn explorer_base(network: &str) -> &'static str {
    if network.trim().eq_ignore_ascii_case("solana") {
        "https://solscan.io/tx/"
    } else {
        "https://arbiscan.io/tx/"
    }
}

fn explorer_tx_url(network: &str, hash: &str) -> String {
    format!("{}{}", explorer_base(network), hash.trim())
}

// ───────────────────────────── GET /api/v4/signal ─────────────────────────────

#[derive(Debug, Deserialize)]
pub struct SignalQuery {
    pub pair: Option<String>,
    pub network: Option<String>,
}

pub async fn v4_signal_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<SignalQuery>,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }
    let rt = state.runtime_v3.read().await.clone();
    let net_enum = match q.network.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Network::parse(Some(raw), None),
        None => rt.network_enum(),
    };
    let pair_raw = q
        .pair
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&rt.trading_pair);
    let (canonical_pair, _, _) = normalize_trading_pair(pair_raw);
    let cache_key = format!("v4_signal:{}:{canonical_pair}", net_enum.as_str());

    let st = state.clone();
    serve_cached(&state, &state.cache.v4_signal, cache_key, move || async move {
        let now_ms = st.now_ms();
        let pair_owned = canonical_pair.to_string();
        match blocking("api_v4_signal", move || {
            build_v4_signal_payload(&st, net_enum, &pair_owned, &rt, now_ms)
        })
        .await
        {
            Ok(Ok(payload)) => Ok(payload),
            Ok(Err(e)) => Err(bad_gateway("v4_signal_error", e)),
            Err(e) => Err(server_error("v4_signal_join", e)),
        }
    })
    .await
}

fn build_v4_signal_payload(
    state: &AppState,
    network: Network,
    canonical_pair: &str,
    rt: &crate::app::V3RuntimeOverrides,
    now_ms: i64,
) -> Result<Value, String> {
    let cap_bps = state
        .env_f64("MAX_FEED_QUOTE_DEVIATION_BPS")
        .unwrap_or(100.0);
    let db_path = state.db_path();
    let net_str = network.as_str();
    let est_gas_usd = if network.is_solana() { 0.01 } else { 0.05 };
    let storage = if state.cloud_mode { "supabase" } else { "sqlite" };

    let mut notes = Vec::new();
    let candles_res = state.feeds.consensus_candles_cached(
        &db_path,
        net_str,
        canonical_pair,
        "1H",
        V4_WARMUP_BARS + 20,
        cap_bps,
        now_ms,
    );

    let pair_state = if db_path.is_file() {
        db::open_file(&db_path)
            .ok()
            .and_then(|c| {
                let _ = db::migrate(&c);
                crate::v4_worker::load_v4_pair_state_compat(&c, net_str, canonical_pair).ok()
            })
            .unwrap_or_default()
    } else {
        V4PairWorkerState::default()
    };

    let bars: Vec<CandleBar> = match candles_res {
        Ok(res) => {
            if res.degraded {
                notes.push(format!(
                    "feed: nến degraded (nguồn: {})",
                    res.sources.join(", ")
                ));
            }
            let mut v: Vec<CandleBar> = res
                .candles
                .into_iter()
                .filter(|c| c.close.is_finite() && c.close > 0.0 && c.open.is_finite() && c.open > 0.0)
                .map(|c| CandleBar {
                    ts_ms: c.ts_ms,
                    open: c.open,
                    high: c.high,
                    low: c.low,
                    close: c.close,
                    volume: c.volume,
                })
                .collect();
            v.sort_by_key(|b| b.ts_ms);
            v.dedup_by_key(|b| b.hour_index());
            v
        }
        Err(err) => {
            notes.push(format!("feed_unavailable: {err}"));
            Vec::new()
        }
    };

    let candles_loaded = bars.len();
    if candles_loaded < V4_WARMUP_BARS {
        notes.push(format!(
            "warmup: đang có {candles_loaded}/{V4_WARMUP_BARS} nến 1H"
        ));
        return Ok(json!({
            "pair": canonical_pair,
            "network": net_str,
            "timestampMs": now_ms,
            "strategyVersion": rt.normalized_strategy_version(),
            "regime": "BEAR_SHIELD",
            "regimeProbs": {
                "TREND_UP": 0.0,
                "RANGE_MR": 0.0,
                "VOL_EXPANSION": 0.0,
                "BEAR_SHIELD": 1.0,
            },
            "dwellBars": 0,
            "action": "NO_TRADE",
            "reason": "WARMUP_INSUFFICIENT",
            "indicators": {
                "close": bars.last().map(|b| b.close),
                "ema168": Value::Null,
                "ema480": Value::Null,
                "ema480Slope24h": Value::Null,
                "er24": Value::Null,
                "er168": Value::Null,
                "chop24": Value::Null,
                "adx14": Value::Null,
                "plusDi14": Value::Null,
                "minusDi14": Value::Null,
                "yzVol": Value::Null,
                "ewmaVol": Value::Null,
                "pVol505": Value::Null,
                "zTrend": Value::Null,
                "zPullback": Value::Null,
                "vRatio": Value::Null,
            },
            "sizing": {
                "targetVolPct": rt.target_vol_pct,
                "kellyFraction": rt.kelly_fraction,
                "volTargetMult": Value::Null,
                "kellyMult": Value::Null,
                "ddHeatMult": Value::Null,
                "peakEquityUsd": pair_state.peak_equity_usd,
                "drawdownPct": 0.0,
                "finalSizePct": Value::Null,
                "requiredTargetBps": Value::Null,
            },
            "levels": {
                "hardSlBps": Value::Null,
                "hardSlPrice": pair_state.position.map(|p| p.hard_sl_price),
                "chandelierStopPrice": pair_state.position.and_then(|p| p.chandelier_stop_price),
                "entryPrice": pair_state.position.map(|p| p.entry_price),
                "active": pair_state.position.is_some(),
                "pnlPct": Value::Null,
            },
            "candlesLoaded": candles_loaded,
            "warmupRequired": V4_WARMUP_BARS,
            "cloudMode": state.cloud_mode,
            "storage": storage,
            "estGasUsd": est_gas_usd,
            "maxGasUsd": rt.max_gas_usd,
            "maxSlippageBps": 50,
            "notes": notes,
        }));
    }

    let (strat_cfg, sizing_cfg) = configure_strategy_for_profile(
        Some(rt.strategy_profile.as_str()),
        rt.target_vol_pct,
        rt.kelly_fraction,
    );
    let max_slip = strat_cfg.max_slippage_bps;

    let mut strategy = V4Strategy::new(strat_cfg, sizing_cfg);
    for b in &bars[..bars.len() - 1] {
        let _ = strategy.step_bar(b, pair_state.equity_usd, est_gas_usd);
    }
    strategy.restore_account_state(
        pair_state.position,
        pair_state.kelly_stats,
        pair_state.peak_equity_usd,
        pair_state.cooldown_bars,
    );
    let last_bar = *bars.last().expect("checked >= V4_WARMUP_BARS");
    let eval = strategy.step_bar(&last_bar, pair_state.equity_usd, est_gas_usd);
    let mut snap = serde_json::to_value(strategy.to_signal_snapshot(canonical_pair, net_str, &eval))
        .map_err(|e| format!("V4_SIGNAL_SERIALIZE: {e}"))?;
    if let Some(obj) = snap.as_object_mut() {
        obj.insert("strategyVersion".to_string(), json!(rt.normalized_strategy_version()));
        obj.insert("candlesLoaded".to_string(), json!(candles_loaded));
        obj.insert("warmupRequired".to_string(), json!(V4_WARMUP_BARS));
        obj.insert("cloudMode".to_string(), json!(state.cloud_mode));
        obj.insert("storage".to_string(), json!(storage));
        obj.insert("estGasUsd".to_string(), json!(est_gas_usd));
        obj.insert("maxGasUsd".to_string(), json!(rt.max_gas_usd));
        obj.insert("maxSlippageBps".to_string(), json!(max_slip));
        obj.insert("notes".to_string(), json!(notes));
    }
    Ok(snap)
}

// ───────────────────────────── GET /api/v4/portfolio ─────────────────────────────

pub async fn v4_portfolio_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }
    let rt = state.runtime_v3.read().await.clone();
    let st = state.clone();
    match blocking("api_v4_portfolio", move || build_v4_portfolio_payload(&st, &rt)).await {
        Ok(Ok(payload)) => ok_json(payload),
        Ok(Err(e)) => server_error("v4_portfolio_error", e),
        Err(e) => server_error("v4_portfolio_join", e),
    }
}

pub(crate) fn build_v4_portfolio_payload(
    state: &AppState,
    rt: &crate::app::V3RuntimeOverrides,
) -> Result<Value, String> {
    let db_path = state.db_path();
    let conn_opt = if db_path.is_file() {
        let conn = db::open_file(&db_path).map_err(|e| format!("DB_OPEN: {e}"))?;
        let _ = db::migrate(&conn);
        Some(conn)
    } else {
        None
    };

    let active_net = rt.network_enum().as_str();
    let (active_pair, _, _) = normalize_trading_pair(&rt.trading_pair);
    let summary = crate::v4_worker::compute_live_portfolio_summary(
        state,
        conn_opt.as_ref(),
        active_net,
        active_pair,
        None,
    )?;

    Ok(json!({
        "network": active_net,
        "mode": state.config.mode.as_str(),
        "equityUsd": summary.portfolio_equity_usd,
        "peakEquityUsd": summary.portfolio_peak_equity_usd,
        "drawdownPct": summary.drawdown_pct,
        "cashUsd": summary.cash_usd,
        "deployedUsd": summary.deployed_usd,
        "totalPnlUsd": summary.total_pnl_usd,
        "totalPnlPct": summary.total_pnl_pct,
        "pairs": summary.pairs_json,
        "rotationPlan": summary.rotation_plan,
    }))
}

// ───────────────────────────── GET /api/v4/portfolio/presets ─────────────────────────────

/// Cấu hình mặc định mà Advisor gợi ý cho mọi rổ (spec §2.3: luôn gợi ý `top_k = 3`,
/// `crypto_max_slots = 1`, `tech_max_slots = 3`; V4.2 lấy rebalance/target vol/`minWeightDelta`
/// trực tiếp từ preset mặc định `CRYPTO_TECH_CORE` trong `v4_basket` để không lệch engine).
fn suggested_rotation_config_json() -> Value {
    let preset = default_portfolio_preset();
    json!({
        "topK": preset.top_k,
        "bufferK": preset.buffer_k,
        "cryptoMaxSlots": preset.sector_caps.get(&AssetSector::Crypto).copied().unwrap_or(1),
        "techMaxSlots": preset.sector_caps.get(&AssetSector::Tech).copied().unwrap_or(3),
        "rebalanceDays": preset.rebalance_days,
        "portfolioTargetVol": preset.portfolio_target_vol,
        "minWeightDelta": preset.min_weight_delta,
    })
}

pub(crate) fn portfolio_presets_payload() -> Value {
    json!({
        "default": PRESET_CRYPTO_TECH_CORE,
        "presets": portfolio_presets(),
        "suggestedConfig": suggested_rotation_config_json(),
    })
}

/// `GET /api/v4/portfolio/presets` — 3 preset cài sẵn (KHÔNG GLD/SLV), mặc định `CRYPTO_TECH_CORE`.
pub async fn v4_portfolio_presets_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }
    ok_json(portfolio_presets_payload())
}

// ───────────────────────── POST /api/v4/portfolio/evaluate-basket ─────────────────────────

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluateBasketRequest {
    /// Danh sách cặp/mã người dùng đang chọn (cặp DEX `BTC-USDT`, ticker trần `NVDA`, tokenized `NVDAX-USDT`).
    #[serde(default)]
    pub pairs: Vec<String>,
}

pub(crate) fn evaluate_basket_payload(pairs: &[String]) -> Value {
    let evaluation = evaluate_basket(pairs);
    let mut value = serde_json::to_value(&evaluation).unwrap_or_else(|_| json!({}));
    if let Some(obj) = value.as_object_mut() {
        obj.insert(
            "suggestedConfig".to_string(),
            suggested_rotation_config_json(),
        );
    }
    value
}

/// `POST /api/v4/portfolio/evaluate-basket` — Pair Selection Advisor (spec §2.2): chấm điểm cấu trúc
/// rổ (`optimal` | `warning` | `unbalanced`) bằng logic engine, kèm cấu hình gợi ý.
pub async fn v4_portfolio_evaluate_basket_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<EvaluateBasketRequest>,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }
    ok_json(evaluate_basket_payload(&req.pairs))
}

// ───────────────────────────── POST /api/v4/backtest ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BacktestRequest {
    pub pair: Option<String>,
    /// Nhiều cặp cùng lúc (portfolio equal-weight, chia vốn đều). Nếu có thì ưu tiên hơn `pair`.
    #[serde(default, alias = "pairs")]
    pub pairs: Option<Vec<String>>,
    pub bars: Option<usize>,
    #[serde(alias = "initial_capital_usd")]
    pub initial_capital_usd: Option<f64>,
    #[serde(alias = "target_vol_pct")]
    pub target_vol_pct: Option<f64>,
    #[serde(alias = "kelly_fraction")]
    pub kelly_fraction: Option<f64>,
    pub profile: Option<String>,
    /// Multi-asset rotation (spec §4.2). `preset` = id rổ cài sẵn; khi `pairs` rỗng thì resolve từ preset.
    pub preset: Option<String>,
    /// `"equal_weight" | "rotation"` (mặc định `"rotation"` — spec §4.2).
    #[serde(alias = "allocation_mode")]
    pub allocation_mode: Option<String>,
    /// `"ROTATION_1D" | "DONCHIAN_4H"` (tên chiến lược cũ trả 400 `strategy_retired`).
    #[serde(alias = "strategy_preset")]
    pub strategy_preset: Option<String>,
    #[serde(alias = "rebalance_days")]
    pub rebalance_days: Option<usize>,
    #[serde(alias = "top_k")]
    pub top_k: Option<usize>,
    #[serde(alias = "buffer_k")]
    pub buffer_k: Option<usize>,
    #[serde(alias = "crypto_max_slots")]
    pub crypto_max_slots: Option<usize>,
    #[serde(alias = "tech_max_slots")]
    pub tech_max_slots: Option<usize>,
    #[serde(alias = "portfolio_target_vol")]
    pub portfolio_target_vol: Option<f64>,
    /// V4.2 vùng đệm rebalance (mặc định `0.05`, hợp lệ `0.0..=0.5`): bỏ qua điều chỉnh tỷ trọng
    /// dương khi `|target - current| <= minWeightDelta`; lệnh thoát về 0 luôn thực thi ngay.
    #[serde(alias = "min_weight_delta")]
    pub min_weight_delta: Option<f64>,
    /// Trần drawdown danh mục (mặc định 0.25); V4.2 chỉ phát cảnh báo `PORTFOLIO_DD_LIMIT`,
    /// KHÔNG halt / bán sạch về cash (`breadth_scale` + `dd_scale` tự co giãn tỷ trọng).
    #[serde(alias = "max_portfolio_dd")]
    pub max_portfolio_dd: Option<f64>,
}

/// Thông báo cố định khi client gửi chiến lược cũ đã bị xóa khỏi API.
pub(crate) const STRATEGY_RETIRED_MESSAGE: &str =
    "Chiến lược cũ đã bị xóa — dùng ROTATION_1D hoặc DONCHIAN_4H";

/// Các tên chiến lược cũ đã bị xóa (không còn được public API phục vụ).
fn is_retired_strategy_name(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_uppercase().as_str(),
        "V4_AUTO"
            | "V4_TREND_RIDER"
            | "TREND_RIDER"
            | "TREND_UP"
            | "TREND_ONLY"
            | "RANGE_MR"
            | "HYBRID"
            | "GRID"
            | "V2"
            | "V3"
    )
}

/// 400 `strategy_retired` — giữ format `{error, detail}` của `bad_request` và thêm `message`.
pub(crate) fn strategy_retired_response() -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({
            "error": "strategy_retired",
            "message": STRATEGY_RETIRED_MESSAGE,
            "detail": STRATEGY_RETIRED_MESSAGE,
        })),
    )
        .into_response()
}

/// 410 Gone `strategy_retired` cho route chiến lược cũ đã xóa (WFO, V3 signal/backtest).
pub(crate) fn strategy_retired_gone_response() -> Response {
    (
        StatusCode::GONE,
        Json(json!({
            "error": "strategy_retired",
            "message": STRATEGY_RETIRED_MESSAGE,
            "detail": STRATEGY_RETIRED_MESSAGE,
        })),
    )
        .into_response()
}

/// Chặn sớm mọi request gửi tên chiến lược cũ qua `profile` hoặc `strategyPreset`.
fn reject_retired_strategy_fields(req: &BacktestRequest) -> Result<(), Response> {
    for raw in [req.profile.as_deref(), req.strategy_preset.as_deref()]
        .into_iter()
        .flatten()
    {
        if is_retired_strategy_name(raw) {
            return Err(strategy_retired_response());
        }
    }
    Ok(())
}

/// Một request backtest rotation 1D đa tài sản đã chuẩn hoá (spec §4.2).
#[derive(Debug, Clone)]
struct RotationRequestPlan {
    /// Symbol nguyên văn người gửi (để hiện lại trong `pairs` và log lỗi).
    pairs: Vec<String>,
    preset_id: Option<String>,
    allocation_mode: String,
    strategy_preset: String,
    bars: usize,
    cfg: RotationBacktestConfig,
}

impl RotationRequestPlan {
    /// Echo cấu hình rotation (V4.2: kèm `minWeightDelta`, `breadthFullThreshold`, `breadthFloor`,
    /// `ddBrakeK`, `ddBrakeFloor`; giữ `maxPortfolioDd`/`ddHaltBudgetFrac` để tương thích client cũ).
    fn echo(&self) -> Value {
        let port_cfg = self.cfg.to_portfolio_config();
        json!({
            "topK": self.cfg.top_k,
            "bufferK": self.cfg.buffer_k,
            "rebalanceDays": self.cfg.rebalance_days,
            "cryptoMaxSlots": self.cfg.crypto_max_slots,
            "techMaxSlots": self.cfg.tech_max_slots,
            "otherMaxSlots": self.cfg.other_max_slots,
            "portfolioTargetVol": self.cfg.portfolio_target_vol,
            "minWeightDelta": self.cfg.min_weight_delta,
            "ddBrakeStart": self.cfg.dd_brake_start,
            "ddBrakeK": self.cfg.dd_brake_k,
            "ddBrakeFloor": self.cfg.dd_brake_floor,
            "breadthFullThreshold": port_cfg.breadth_full_threshold,
            "breadthFloor": port_cfg.breadth_floor,
            "maxPortfolioDd": self.cfg.max_portfolio_dd,
            "ddHaltBudgetFrac": self.cfg.dd_halt_budget_frac,
            "ddRearmConfirmDays": self.cfg.dd_rearm_confirm_days,
            "ddRearmMaxDays": self.cfg.dd_rearm_max_days,
            "costBpsPerSide": self.cfg.cost_bps_per_side,
        })
    }
}

/// Chuẩn hoá request thành plan backtest `ROTATION_1D` (mặc định) hoặc `DONCHIAN_4H`.
///
/// V4.2 defaults khi không preset: rebalance 14 ngày, target vol 0.28, DD brake k=3.0/floor=0.40,
/// `min_weight_delta=0.05`. Có preset thì ưu tiên giá trị preset từ `v4_basket` (request vẫn đè được).
///
/// Public API chỉ còn 2 chiến lược canonical; không có nhánh V4 1H legacy. Tên chiến lược cũ ở
/// `profile` hoặc `strategyPreset` trả 400 `strategy_retired`. Request không truyền
/// `profile`/`strategyPreset` mặc định chạy rotation 1D (kể cả single pair Crypto).
fn resolve_rotation_request(req: &BacktestRequest) -> Result<RotationRequestPlan, Response> {
    reject_retired_strategy_fields(req)?;
    let profile_canonical = match req
        .profile
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_uppercase)
    {
        Some(name) if matches!(name.as_str(), "ROTATION_1D" | "DONCHIAN_4H") => Some(name),
        Some(name) => {
            return Err(bad_request(
                "invalid_profile",
                format!("profile='{name}' không hợp lệ (chỉ ROTATION_1D hoặc DONCHIAN_4H)"),
            ))
        }
        None => None,
    };
    let preset_id = req
        .preset
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_uppercase());
    let presets = portfolio_presets();
    let preset = match preset_id.as_deref() {
        Some(id) => match presets.iter().find(|p| p.id == id) {
            Some(p) => Some(p.clone()),
            None => {
                return Err(bad_request(
                    "invalid_preset",
                    format!(
                        "preset='{id}' không tồn tại (hợp lệ: CRYPTO_TECH_CORE | CRYPTO_TECH_EXPANDED | CRYPTO_4H_TREND_ONLY)"
                    ),
                ))
            }
        },
        None => None,
    };

    let pairs: Vec<String> = req
        .pairs
        .as_ref()
        .filter(|v| !v.is_empty())
        .cloned()
        .unwrap_or_else(|| req.pair.iter().cloned().collect());
    // KHÔNG bỏ im lặng entry rỗng/lạ: mọi entry do người dùng gửi đều được kiểm tra ở dưới và từ chối 400.
    let mut deduped: Vec<String> = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let key = pair.trim().to_ascii_uppercase();
        if !deduped.iter().any(|p| p.trim().to_ascii_uppercase() == key) {
            deduped.push(pair);
        }
    }
    let pairs = if deduped.is_empty() {
        preset.as_ref().map(|p| p.pairs.clone()).unwrap_or_default()
    } else {
        deduped
    };

    let normalize_lower = |raw: &str| raw.trim().to_ascii_lowercase();
    let mut allocation_mode = match req.allocation_mode.as_deref().map(normalize_lower) {
        Some(mode) if mode == "equal_weight" || mode == "rotation" => mode,
        Some(mode) => {
            return Err(bad_request(
                "invalid_allocation_mode",
                format!("allocationMode='{mode}' không hợp lệ (chỉ 'equal_weight' hoặc 'rotation')"),
            ))
        }
        None => preset
            .as_ref()
            .map(|p| p.allocation_mode.clone())
            .unwrap_or_else(|| "rotation".to_string()),
    };
    let strategy_preset = match req
        .strategy_preset
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_uppercase)
    {
        Some(name) if is_retired_strategy_name(&name) => {
            return Err(strategy_retired_response())
        }
        Some(name) if matches!(name.as_str(), "ROTATION_1D" | "DONCHIAN_4H") => name,
        Some(name) => {
            return Err(bad_request(
                "invalid_strategy_preset",
                format!("strategyPreset='{name}' không hợp lệ (chỉ ROTATION_1D | DONCHIAN_4H)"),
            ))
        }
        None => preset
            .as_ref()
            .map(|p| p.strategy_preset.clone())
            .or(profile_canonical)
            .unwrap_or_else(|| "ROTATION_1D".to_string()),
    };
    if strategy_preset == "DONCHIAN_4H" && req.allocation_mode.is_none() {
        // Donchian 4H là chiến lược Crypto EW (preset CRYPTO_4H_TREND_ONLY khai báo equal_weight).
        allocation_mode = "equal_weight".to_string();
    }

    let donchian = strategy_preset == "DONCHIAN_4H";

    if pairs.is_empty() {
        return Err(bad_request(
            "invalid_pair",
            "Cần chọn ít nhất một cặp/mã hợp lệ (hoặc một preset)",
        ));
    }
    if pairs.len() > ROTATION_MAX_SYMBOLS {
        return Err(bad_request(
            "too_many_pairs",
            format!("Rổ {} mã vượt trần {} (bảo vệ RAM Intel N6000 4GB và hạn mức API)", pairs.len(), ROTATION_MAX_SYMBOLS),
        ));
    }
    for pair in &pairs {
        match feeds::daily_symbol(pair) {
            Ok(ds) => {
                if donchian && ds.sector != AssetSector::Crypto {
                    return Err(bad_request(
                        "invalid_pair",
                        format!("DONCHIAN_4H chỉ hỗ trợ Crypto 24/7; '{pair}' không phải Crypto"),
                    ));
                }
            }
            Err(detail) => return Err(bad_request("invalid_pair", detail)),
        }
    }

    let sector_cap = |sector: AssetSector, fallback: usize| -> usize {
        preset
            .as_ref()
            .and_then(|p| p.sector_caps.get(&sector).copied())
            .unwrap_or(fallback)
    };
    let preset_u = |req_value: Option<usize>, preset_value: Option<usize>, fallback: usize| -> usize {
        req_value.or(preset_value).unwrap_or(fallback)
    };
    // Mọi mặc định V4.2 lấy từ `RotationBacktestConfig::default()` để API và engine không lệch nhau:
    // rebalance 14 ngày, target vol 0.28, dd_brake_k 3.0, dd_brake_floor 0.40, min_weight_delta 0.05.
    let defaults = RotationBacktestConfig::default();
    let target_vol = req
        .portfolio_target_vol
        .filter(|v| v.is_finite() && *v > 0.0)
        .or_else(|| preset.as_ref().map(|p| p.portfolio_target_vol))
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(defaults.portfolio_target_vol)
        .clamp(0.05, 1.0);
    let min_weight_delta = match req.min_weight_delta {
        Some(v) if !v.is_finite() || !(0.0..=0.5).contains(&v) => {
            return Err(bad_request(
                "invalid_min_weight_delta",
                format!("minWeightDelta={v} phải nằm trong 0.0..=0.5"),
            ));
        }
        Some(v) => v,
        None => preset
            .as_ref()
            .map(|p| p.min_weight_delta)
            .filter(|v| v.is_finite() && (0.0..=0.5).contains(v))
            .unwrap_or(defaults.min_weight_delta),
    };
    let cfg = RotationBacktestConfig {
        initial_capital_usd: req
            .initial_capital_usd
            .filter(|v| v.is_finite() && *v >= 10.0)
            .unwrap_or(DEFAULT_INITIAL_EQUITY_USD),
        warmup_days: ROTATION_WARMUP_DAYS,
        rebalance_days: preset_u(
            req.rebalance_days,
            preset.as_ref().map(|p| p.rebalance_days),
            defaults.rebalance_days,
        )
        .clamp(1, 90),
        top_k: preset_u(req.top_k, preset.as_ref().map(|p| p.top_k), defaults.top_k).clamp(1, 10),
        buffer_k: preset_u(req.buffer_k, preset.as_ref().map(|p| p.buffer_k), defaults.buffer_k)
            .clamp(0, 10),
        crypto_max_slots: req
            .crypto_max_slots
            .unwrap_or_else(|| sector_cap(AssetSector::Crypto, 1))
            .min(10),
        tech_max_slots: req
            .tech_max_slots
            .unwrap_or_else(|| sector_cap(AssetSector::Tech, 3))
            .min(10),
        other_max_slots: sector_cap(AssetSector::Other, 1).min(10),
        min_rs_threshold: 0.0,
        max_pair_weight: 0.40,
        max_total_exposure: 0.95,
        portfolio_target_vol: target_vol,
        dd_brake_start: defaults.dd_brake_start,
        dd_brake_k: defaults.dd_brake_k,
        dd_brake_floor: defaults.dd_brake_floor,
        max_portfolio_dd: req
            .max_portfolio_dd
            .filter(|v| v.is_finite())
            .unwrap_or(defaults.max_portfolio_dd)
            .clamp(0.05, 0.50),
        min_weight_delta,
        dd_halt_budget_frac: defaults.dd_halt_budget_frac,
        dd_rearm_confirm_days: defaults.dd_rearm_confirm_days,
        dd_rearm_max_days: defaults.dd_rearm_max_days,
        cost_bps_per_side: defaults.cost_bps_per_side,
    };
    let bars = req.bars.unwrap_or(ROTATION_MAX_DAILY_BARS).min(ROTATION_MAX_DAILY_BARS);

    Ok(RotationRequestPlan {
        pairs,
        preset_id,
        allocation_mode,
        strategy_preset,
        bars,
        cfg,
    })
}

/// Chỉ số buy-and-hold chia vốn đều trên lưới ngày chung (mốc gốc = `start_idx`).
fn equal_weight_buy_hold_index(matrix: &AlignedDailyMatrix, start_idx: usize, day_idx: usize) -> f64 {
    let mut sum = 0.0_f64;
    let mut count = 0usize;
    for sym in 0..matrix.symbols.len() {
        if let (Some(base), Some(now)) = (matrix.closes[start_idx][sym], matrix.closes[day_idx][sym]) {
            if base.is_finite() && base > 0.0 && now.is_finite() && now > 0.0 {
                sum += now / base;
                count += 1;
            }
        }
    }
    if count == 0 { 1.0 } else { sum / count as f64 }
}

/// Dựng payload backtest rotation 1D tương thích dashboard (hàm THUẦN — test offline được).
fn build_rotation_backtest_response(
    result: &RotationBacktestResult,
    matrix: &AlignedDailyMatrix,
    plan: &RotationRequestPlan,
    symbols: &[String],
    candles_loaded: usize,
    degraded: bool,
    sources: BTreeSet<String>,
    notes: Vec<String>,
) -> Value {
    let m = &result.metrics;
    let warmup_ready = !result.equity_curve.is_empty();
    let start_idx = result
        .equity_curve
        .first()
        .and_then(|p| matrix.days_ms.iter().position(|day| *day == p.ts_ms));

    let curve: Vec<Value> = result
        .equity_curve
        .iter()
        .enumerate()
        .map(|(offset, point)| {
            let day_idx = start_idx.map(|start| start + offset);
            let aligned = day_idx
                .filter(|idx| matrix.days_ms.get(*idx) == Some(&point.ts_ms))
                .zip(start_idx);
            let buy_hold = aligned
                .map(|(day, start)| equal_weight_buy_hold_index(matrix, start, day))
                .unwrap_or(1.0)
                * m.initial_usd;
            json!({
                "ts": point.ts_ms,
                "v4EquityUsd": finite_or(point.equity_usd, m.initial_usd),
                "buyHoldEquityUsd": finite_or(buy_hold, m.initial_usd),
                "drawdownPct": finite_or(point.drawdown_pct, 0.0),
                "cashWeight": finite_or(point.cash_weight, 0.0),
            })
        })
        .collect();

    let trades: Vec<Value> = result
        .trades
        .iter()
        .map(|t| {
            json!({
                "ts": t.ts_ms,
                "entryTime": t.ts_ms,
                "time": t.ts_ms,
                "symbol": t.symbol,
                "pair": t.symbol,
                "side": t.side,
                "notionalUsd": finite_or(t.notional_usd, 0.0),
                "weightDelta": finite_or(t.weight_delta, 0.0),
                "costUsd": finite_or(t.cost_usd, 0.0),
                "feeUsd": finite_or(t.cost_usd, 0.0),
                "reason": t.reason,
            })
        })
        .collect();

    // Tóm tắt mỗi kỳ rebalance (không gộp chân PROTECTIVE_EXIT của Cash Shield hằng ngày).
    let mut rebalance_map: BTreeMap<i64, (usize, f64, f64)> = BTreeMap::new();
    for trade in &result.trades {
        if trade.reason == "PROTECTIVE_EXIT" {
            continue;
        }
        let entry = rebalance_map.entry(trade.ts_ms).or_insert((0, 0.0, 0.0));
        entry.0 += 1;
        entry.1 += trade.notional_usd;
        entry.2 += trade.cost_usd;
    }
    let rebalances: Vec<Value> = rebalance_map
        .into_iter()
        .map(|(ts, (trade_count, turnover, cost))| {
            json!({
                "ts": ts,
                "time": ts,
                "tradesCount": trade_count,
                "turnoverUsd": finite_or(turnover, 0.0),
                "costUsd": finite_or(cost, 0.0),
            })
        })
        .collect();

    let last_buy_hold = curve
        .last()
        .and_then(|p| p.get("buyHoldEquityUsd"))
        .and_then(Value::as_f64)
        .unwrap_or(m.initial_usd);
    let buy_hold_return_pct = if m.initial_usd > 0.0 {
        (last_buy_hold / m.initial_usd - 1.0) * 100.0
    } else {
        0.0
    };
    let calmar = if m.max_dd_pct > 1e-9 {
        m.apr_pct / m.max_dd_pct
    } else if m.apr_pct > 0.0 {
        99.99
    } else {
        0.0
    };
    let yearly_returns: Vec<Value> = result
        .yearly_returns
        .iter()
        .map(|(year, pct)| json!({"year": year, "returnPct": finite_or(*pct, 0.0)}))
        .collect();

    let mut all_notes = result.notes.clone();
    all_notes.extend(notes);
    let mut notes = all_notes;
    let is_donchian = plan.strategy_preset == "DONCHIAN_4H";
    let warmup_required = if is_donchian { DONCHIAN_WARMUP_BARS } else { ROTATION_WARMUP_DAYS };
    if !warmup_ready {
        if is_donchian {
            notes.push(format!(
                "warmup: cần hơn {DONCHIAN_WARMUP_BARS} nến 4H mỗi mã để Donchian/EMA/ATR sẵn sàng"
            ));
        } else {
            notes.push(format!(
                "warmup: cần hơn {ROTATION_WARMUP_DAYS} ngày UTC đồng bộ, đang có {} ngày",
                matrix.days_ms.len()
            ));
        }
    }

    json!({
        "mode": "rotation",
        "pair": format!("{} tài sản", symbols.len()),
        "pairs": plan.pairs,
        "symbols": symbols,
        "preset": plan.preset_id,
        "allocationMode": plan.allocation_mode,
        "strategyPreset": plan.strategy_preset,
        "timeframe": if is_donchian { "4H" } else { "1D" },
        "bars": plan.bars,
        "candlesLoaded": candles_loaded,
        "warmupRequired": warmup_required,
        "warmupReady": warmup_ready,
        "degraded": degraded,
        "sources": sources,
        "notes": notes,
        "alerts": result.alerts,
        "metrics": {
            "initialUsd": finite_or(m.initial_usd, 1_000.0),
            "finalUsd": finite_or(m.final_usd, 1_000.0),
            "totalReturnPct": finite_or(m.total_return_pct, 0.0),
            "aprPct": finite_or(m.apr_pct, 0.0),
            "maxDdPct": finite_or(m.max_dd_pct, 0.0),
            "calmar": finite_opt(calmar),
            "sharpe": finite_opt(m.sharpe),
            "profitFactor": Value::Null,
            "winRatePct": Value::Null,
            "tradesCount": m.trades_count,
            "avgHoldHours": Value::Null,
            "rebalanceCount": m.rebalance_count,
            "feesPaidUsd": finite_or(m.fees_paid_usd, 0.0),
            "buyHoldReturnPct": finite_or(buy_hold_return_pct, 0.0),
        },
        "equityCurve": curve,
        "regimeAttribution": [],
        "trades": trades,
        "rebalances": rebalances,
        "yearlyReturns": yearly_returns,
        "config": plan.echo(),
    })
}

/// Chạy backtest rotation 1D đa tài sản: tải nến 1D (Crypto OKX + Tech Yahoo, có cache SQLite) với
/// tối đa [`feeds::FETCH_MAX_CONCURRENCY`] kết nối song song + stagger 150–250ms qua helper dùng chung
/// [`feeds::run_bounded_staggered`] (có test riêng), rồi chạy engine rotation.
async fn run_rotation_backtest_request(state: AppState, plan: RotationRequestPlan) -> Response {
    let now_ms = state.now_ms();
    let db_path = state.db_path();
    let bars = plan.bars;
    let feeds = Arc::clone(&state.feeds);
    let fetched = feeds::run_bounded_staggered(
        plan.pairs.clone(),
        feeds::FETCH_MAX_CONCURRENCY,
        move |_, raw| {
            let feeds = Arc::clone(&feeds);
            let db_path = db_path.clone();
            tokio::task::spawn_blocking(move || feeds.daily_candles_cached(&db_path, &raw, bars, now_ms))
        },
    )
    .await;
    let handles = match fetched {
        Ok(handles) => handles,
        Err(err) => return server_error("v4_backtest_join", err),
    };

    let mut series: Vec<RotationSeries> = Vec::new();
    let mut symbols: Vec<String> = Vec::new();
    let mut sources: BTreeSet<String> = BTreeSet::new();
    let mut notes: Vec<String> = Vec::new();
    let mut degraded = false;
    let mut candles_loaded = 0usize;
    for (raw, outcome) in plan.pairs.iter().zip(handles) {
        // Việc nặng bị huỷ/panic ⇒ 500 như trước; lỗi MỖI mã (mạng) chỉ đánh dấu `degraded` + note.
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(err) => return server_error("v4_backtest_join", err.to_string()),
        };
        let ds: DailySeries = match outcome {
            Ok(ds) => ds,
            Err(err) => {
                degraded = true;
                notes.push(format!("{raw}: không tải được nến 1D ({err})"));
                continue;
            }
        };
        sources.insert(ds.source.to_string());
        if ds.degraded || ds.stale {
            degraded = true;
            if ds.stale {
                notes.push(format!("{raw}: dữ liệu 1D stale (Crypto > 36h / Tech > 5 ngày)"));
            }
        }
        notes.extend(ds.notes.iter().cloned());
        if ds.candles.is_empty() {
            degraded = true;
            notes.push(format!("{raw}: nguồn không trả nến 1D đã đóng"));
            continue;
        }
        candles_loaded = candles_loaded.max(ds.candles.len());
        symbols.push(ds.symbol.clone());
        series.push(RotationSeries {
            symbol: ds.symbol.clone(),
            candles: ds
                .candles
                .iter()
                .map(|c| CandleBar {
                    ts_ms: c.ts_ms,
                    open: c.open,
                    high: c.high,
                    low: c.low,
                    close: c.close,
                    volume: c.volume,
                })
                .collect(),
        });
    }
    if series.is_empty() {
        return bad_gateway(
            "rotation_feed_error",
            "không tải được nến 1D đã đóng cho mã nào trong rổ",
        );
    }

    match blocking("api_v4_rotation_backtest", move || {
        let result = run_rotation_backtest(&series, &plan.cfg);
        let matrix = align_daily_series(&series);
        build_rotation_backtest_response(
            &result,
            &matrix,
            &plan,
            &symbols,
            candles_loaded,
            degraded,
            sources,
            notes,
        )
    })
    .await
    {
        Ok(payload) => ok_json(payload),
        Err(err) => server_error("v4_backtest_join", err),
    }
}

/// Chạy backtest Donchian 4H (Crypto-only, Crypto EW) cho preset `CRYPTO_4H_TREND_ONLY` / request
/// `strategyPreset = "DONCHIAN_4H"` (spec §2.2/§4.2). Nến 4H lấy từ OKX (fallback Kraken) qua cache
/// SQLite, tải song song giới hạn [`feeds::FETCH_MAX_CONCURRENCY`] + stagger như rotation 1D.
async fn run_donchian_4h_backtest_request(state: AppState, plan: RotationRequestPlan) -> Response {
    let now_ms = state.now_ms();
    let db_path = state.db_path();
    // `bars` của request là số ngày (UI chọn 365..1825 ngày); 1 ngày = 6 nến 4H.
    let bars_4h = plan.bars.saturating_mul(6).clamp(100, 12_000);
    let feeds = Arc::clone(&state.feeds);
    let fetched = feeds::run_bounded_staggered(
        plan.pairs.clone(),
        feeds::FETCH_MAX_CONCURRENCY,
        move |_, raw| {
            let feeds = Arc::clone(&feeds);
            let db_path = db_path.clone();
            tokio::task::spawn_blocking(move || -> Result<(String, Vec<feeds::Candle>, Vec<String>, bool), String> {
                let res = feeds.consensus_candles_cached(
                    &db_path,
                    "donchian_backtest",
                    &raw,
                    "4H",
                    bars_4h,
                    100.0,
                    now_ms,
                )?;
                Ok((
                    raw,
                    res.candles,
                    res.sources.iter().map(|s| s.to_string()).collect(),
                    res.degraded,
                ))
            })
        },
    )
    .await;
    let handles = match fetched {
        Ok(handles) => handles,
        Err(err) => return server_error("v4_backtest_join", err),
    };

    let mut series: Vec<RotationSeries> = Vec::new();
    let mut symbols: Vec<String> = Vec::new();
    let mut sources: BTreeSet<String> = BTreeSet::new();
    let mut notes: Vec<String> = Vec::new();
    let mut degraded = false;
    let mut candles_loaded = 0usize;
    for (raw, outcome) in plan.pairs.iter().zip(handles) {
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(err) => return server_error("v4_backtest_join", err.to_string()),
        };
        let (_, candles, pair_sources, pair_degraded) = match outcome {
            Ok(v) => v,
            Err(err) => {
                degraded = true;
                notes.push(format!("{raw}: không tải được nến 4H ({err})"));
                continue;
            }
        };
        for s in pair_sources {
            sources.insert(s);
        }
        if pair_degraded {
            degraded = true;
            notes.push(format!("{raw}: dữ liệu 4H degraded (chỉ 1 nguồn)"));
        }
        if candles.is_empty() {
            degraded = true;
            notes.push(format!("{raw}: nguồn không trả nến 4H đã đóng"));
            continue;
        }
        candles_loaded = candles_loaded.max(candles.len());
        let symbol = feeds::daily_symbol(raw)
            .map(|ds| ds.symbol)
            .unwrap_or_else(|_| raw.trim().to_ascii_uppercase());
        symbols.push(symbol.clone());
        series.push(RotationSeries {
            symbol,
            candles: candles
                .iter()
                .map(|c| CandleBar {
                    ts_ms: c.ts_ms,
                    open: c.open,
                    high: c.high,
                    low: c.low,
                    close: c.close,
                    volume: c.volume,
                })
                .collect(),
        });
    }
    if series.is_empty() {
        return bad_gateway(
            "donchian_feed_error",
            "không tải được nến 4H đã đóng cho mã Crypto nào trong rổ",
        );
    }

    match blocking("api_v4_donchian_backtest", move || {
        let cfg = Donchian4HConfig {
            initial_capital_usd: plan.cfg.initial_capital_usd,
            cost_bps_per_side: plan.cfg.cost_bps_per_side,
            ..Default::default()
        };
        let result = run_donchian_4h_backtest(&series, &cfg);
        let daily_series = resample_4h_to_daily_series(&series);
        let matrix = align_daily_series(&daily_series);
        build_rotation_backtest_response(
            &result,
            &matrix,
            &plan,
            &symbols,
            candles_loaded,
            degraded,
            sources,
            notes,
        )
    })
    .await
    {
        Ok(payload) => ok_json(payload),
        Err(err) => server_error("v4_backtest_join", err),
    }
}

fn configure_strategy_for_profile(
    profile_raw: Option<&str>,
    target_vol_pct: f64,
    kelly_fraction: f64,
) -> (V4StrategyConfig, V4SizingConfig) {
    let mut strat_cfg = V4StrategyConfig::default();
    let sizing_cfg = V4SizingConfig {
        target_vol: (target_vol_pct / 100.0).clamp(0.05, 0.60),
        kelly_fraction: kelly_fraction.clamp(0.05, 1.0),
        ..Default::default()
    };

    let prof = profile_raw
        .map(str::trim)
        .unwrap_or("V4_AUTO")
        .to_ascii_uppercase();
    match prof.as_str() {
        "V4_TREND_RIDER" | "TREND_RIDER" => {
            strat_cfg = V4StrategyConfig::v4_2_trend_rider();
        }
        "TREND_UP" | "TREND_ONLY" => {
            // Effectively disable RangeMr entries so backtest isolates TrendUp
            strat_cfg.mr_chop_min = 999.0;
        }
        "RANGE_MR" => {
            // Effectively disable TrendUp entries so backtest isolates RangeMr
            strat_cfg.trend_z_trend_min = 999.0;
            strat_cfg.breakout_z_trend_min = 999.0;
        }
        _ => {}
    }
    (strat_cfg, sizing_cfg)
}

fn format_v4_backtest_payload(
    res: &V4BacktestResult,
    timeframe: &str,
    candles_loaded: usize,
    degraded: bool,
    sources: &[&'static str],
    extra_notes: Vec<String>,
) -> Value {
    let m = &res.metrics;
    let trades: Vec<Value> = res
        .trades
        .iter()
        .map(|t| {
            json!({
                "entryTime": t.entry_ts,
                "exitTime": t.exit_ts,
                "entryPx": finite_or(t.entry_px, 0.0),
                "exitPx": finite_or(t.exit_px, 0.0),
                "notionalUsd": finite_or(t.notional_usd, 0.0),
                "feeUsd": finite_or(t.fee_usd, 0.0),
                "gasUsd": finite_or(t.gas_usd, 0.0),
                "netPnlUsd": finite_or(t.net_pnl_usd, 0.0),
                "pnlPct": finite_or(t.pnl_pct, 0.0),
                "regime": t.entry_regime,
                "reason": t.reason,
            })
        })
        .collect();

    let curve: Vec<Value> = res
        .equity_curve
        .iter()
        .map(|pt| {
            json!({
                "ts": pt.ts,
                "v4EquityUsd": finite_or(pt.v4_equity_usd, m.initial_usd),
                "buyHoldEquityUsd": finite_or(pt.buy_hold_equity_usd, m.initial_usd),
                "drawdownPct": finite_or(pt.drawdown_pct, 0.0),
            })
        })
        .collect();

    let attr: Vec<Value> = res
        .regime_attribution
        .iter()
        .map(|a| {
            json!({
                "regime": a.regime,
                "trades": a.trades,
                "winRatePct": finite_or(a.win_rate_pct, 0.0),
                "netPnlUsd": finite_or(a.net_pnl_usd, 0.0),
                "avgReturnPct": finite_or(a.avg_return_pct, 0.0),
            })
        })
        .collect();

    let mut notes = res.notes.clone();
    notes.extend(extra_notes);

    json!({
        "pair": res.pair,
        "bars": res.bars,
        "metrics": {
            "initialUsd": finite_or(m.initial_usd, 1_000.0),
            "finalUsd": finite_or(m.final_usd, 1_000.0),
            "totalReturnPct": finite_or(m.total_return_pct, 0.0),
            "aprPct": finite_or(m.apr_pct, 0.0),
            "maxDdPct": finite_or(m.max_dd_pct, 0.0),
            "calmar": finite_opt(m.calmar),
            "sharpe": finite_opt(m.sharpe),
            "profitFactor": finite_opt(m.profit_factor),
            "winRatePct": finite_or(m.win_rate_pct, 0.0),
            "tradesCount": m.trades_count,
            "avgHoldHours": finite_opt(m.avg_hold_hours),
            "feesPaidUsd": finite_or(m.fees_paid_usd, 0.0),
            "buyHoldReturnPct": finite_or(m.buy_hold_return_pct, 0.0),
        },
        "equityCurve": curve,
        "regimeAttribution": attr,
        "trades": trades,
        "timeframe": timeframe,
        "candlesLoaded": candles_loaded,
        "warmupRequired": res.warmup_required,
        "warmupReady": res.warmup_ready,
        "degraded": degraded,
        "sources": sources,
        "notes": notes,
    })
}

#[derive(Debug)]
struct PairBacktestRun {
    pair: String,
    res: V4BacktestResult,
    bars_loaded: usize,
    sources: Vec<String>,
    degraded: bool,
    extra_notes: Vec<String>,
}

fn aggregate_portfolio_result(runs: &[PairBacktestRun], bars_want: usize) -> V4BacktestResult {
    if runs.len() == 1 {
        let r = &runs[0];
        let mut res = r.res.clone();
        if r.degraded {
            res.notes.push("feed: dữ liệu nến ở trạng thái degraded".to_string());
        }
        return res;
    }
    let initial: f64 = runs.iter().map(|r| r.res.metrics.initial_usd).sum();
    let final_usd: f64 = runs.iter().map(|r| r.res.metrics.final_usd).sum();
    let fees: f64 = runs.iter().map(|r| r.res.metrics.fees_paid_usd).sum();

    // Align all per-pair equity curves on the union of timestamps (carry-forward missing points).
    let mut all_ts: BTreeSet<i64> = BTreeSet::new();
    for r in runs {
        for pt in &r.res.equity_curve {
            all_ts.insert(pt.ts);
        }
    }
    let mut idx = vec![0usize; runs.len()];
    let mut cur_v4: Vec<f64> = runs.iter().map(|r| r.res.metrics.initial_usd).collect();
    let mut cur_bh: Vec<f64> = runs.iter().map(|r| r.res.metrics.initial_usd).collect();
    let mut curve: Vec<V4EquityPoint> = Vec::with_capacity(all_ts.len());
    let mut peak = initial.max(0.0);
    let mut max_dd = 0.0_f64;
    for ts in all_ts {
        for (i, r) in runs.iter().enumerate() {
            let c = &r.res.equity_curve;
            while idx[i] < c.len() && c[idx[i]].ts <= ts {
                cur_v4[i] = finite_or(c[idx[i]].v4_equity_usd, cur_v4[i]);
                cur_bh[i] = finite_or(c[idx[i]].buy_hold_equity_usd, cur_bh[i]);
                idx[i] += 1;
            }
        }
        let v4: f64 = cur_v4.iter().sum();
        let bh: f64 = cur_bh.iter().sum();
        if v4 > peak {
            peak = v4;
        }
        let dd = if peak > 0.0 { ((peak - v4) / peak * 100.0).max(0.0) } else { 0.0 };
        if dd > max_dd {
            max_dd = dd;
        }
        curve.push(V4EquityPoint {
            ts,
            v4_equity_usd: v4,
            buy_hold_equity_usd: bh,
            drawdown_pct: dd,
        });
    }
    let last_bh = curve
        .last()
        .map(|p| p.buy_hold_equity_usd)
        .unwrap_or(initial);
    let total_return_pct = if initial > 0.0 { (final_usd - initial) / initial * 100.0 } else { 0.0 };
    let buy_hold_return_pct = if initial > 0.0 { (last_bh - initial) / initial * 100.0 } else { 0.0 };
    let warmup_required = runs.iter().map(|r| r.res.warmup_required).max().unwrap_or(V4_WARMUP_BARS);
    let warmup_ready = runs.iter().all(|r| r.res.warmup_ready);
    // Bỏ phần warmup đầu curve trước khi tính APR/Sharpe (đồng nhất với backtest đơn cặp).
    let post_warmup_idx = warmup_required.saturating_sub(1).min(curve.len());
    let post_warmup = &curve[post_warmup_idx..];
    let first_ts = post_warmup.first().map(|p| p.ts).unwrap_or(0);
    let last_ts = post_warmup.last().map(|p| p.ts).unwrap_or(0);
    let hours = ((last_ts - first_ts) as f64 / 3_600_000.0).max(0.0);
    let years = hours / 8_760.0;
    let apr_pct = if initial > 0.0 && final_usd > 0.0 && years >= (1.0 / 365.0) {
        ((final_usd / initial).powf(1.0 / years) - 1.0) * 100.0
    } else {
        0.0
    };
    let apr_pct = if apr_pct.is_finite() { apr_pct.clamp(-100.0, 10_000.0) } else { 0.0 };
    let calmar = if max_dd > 1e-6 {
        apr_pct / max_dd
    } else if apr_pct > 0.0 {
        99.99
    } else {
        0.0
    };

    // Daily Sharpe on post-warmup non-overlapping 24-bar chunks, annualized sqrt(365) — giống v4_backtest.rs.
    let mut daily_rets: Vec<f64> = Vec::new();
    if post_warmup.len() >= 48 {
        let mut prev_eq = post_warmup[0].v4_equity_usd;
        let mut idx = 24usize;
        while idx < post_warmup.len() {
            let eq = post_warmup[idx].v4_equity_usd;
            if prev_eq > 0.0 {
                daily_rets.push(eq / prev_eq - 1.0);
            }
            prev_eq = eq;
            idx += 24;
        }
    }
    let sharpe = if daily_rets.len() >= 2 {
        let mean = daily_rets.iter().sum::<f64>() / daily_rets.len() as f64;
        let var = daily_rets.iter().map(|r| (r - mean).powi(2)).sum::<f64>()
            / (daily_rets.len() - 1) as f64;
        let sd = var.sqrt();
        if sd > 1e-12 { mean / sd * 365.0_f64.sqrt() } else { 0.0 }
    } else {
        0.0
    };

    let trades_count: usize = runs.iter().map(|r| r.res.trades.len()).sum();
    let wins: usize = runs
        .iter()
        .flat_map(|r| r.res.trades.iter())
        .filter(|t| t.net_pnl_usd > 0.0)
        .count();
    let win_rate_pct = if trades_count > 0 { wins as f64 / trades_count as f64 * 100.0 } else { 0.0 };
    let gross_profit: f64 = runs
        .iter()
        .flat_map(|r| r.res.trades.iter())
        .filter(|t| t.net_pnl_usd > 0.0)
        .map(|t| t.net_pnl_usd)
        .sum();
    let gross_loss: f64 = runs
        .iter()
        .flat_map(|r| r.res.trades.iter())
        .filter(|t| t.net_pnl_usd < 0.0)
        .map(|t| -t.net_pnl_usd)
        .sum();
    let profit_factor = if gross_loss > 0.0 { gross_profit / gross_loss } else { 0.0 };
    let total_hold: f64 = runs
        .iter()
        .flat_map(|r| r.res.trades.iter())
        .map(|t| t.hold_hours)
        .sum();
    let avg_hold_hours = if trades_count > 0 { total_hold / trades_count as f64 } else { 0.0 };

    // Combine regime attribution from all runs' trades.
    struct RegAgg { trades: usize, wins: usize, net: f64, sum_pct: f64 }
    let mut reg_map: BTreeMap<String, RegAgg> = BTreeMap::new();
    for r in runs {
        for t in &r.res.trades {
            let e = reg_map.entry(t.entry_regime.clone()).or_insert(RegAgg { trades: 0, wins: 0, net: 0.0, sum_pct: 0.0 });
            e.trades += 1;
            if t.net_pnl_usd > 0.0 { e.wins += 1; }
            e.net += t.net_pnl_usd;
            e.sum_pct += t.pnl_pct;
        }
    }
    let regime_attribution: Vec<V4RegimeAttribution> = reg_map
        .into_iter()
        .map(|(regime, a)| V4RegimeAttribution {
            regime,
            trades: a.trades,
            win_rate_pct: if a.trades > 0 { a.wins as f64 / a.trades as f64 * 100.0 } else { 0.0 },
            net_pnl_usd: a.net,
            avg_return_pct: if a.trades > 0 { a.sum_pct / a.trades as f64 } else { 0.0 },
        })
        .collect();

    let mut notes = vec![format!(
        "Portfolio equal-weight: {} cặp, mỗi cặp nhận ${:.2} vốn ban đầu (tổng ${:.2}); đường vốn gộp theo mốc thời gian chung.",
        runs.len(),
        initial / runs.len() as f64,
        initial
    )];
    for r in runs {
        for n in &r.res.notes {
            notes.push(format!("[{}] {}", r.pair, n));
        }
        if r.degraded {
            notes.push(format!("[{}] feed: dữ liệu nến degraded", r.pair));
        }
    }

    V4BacktestResult {
        pair: format!("{} cặp", runs.len()),
        bars: bars_want,
        warmup_required,
        warmup_ready,
        metrics: V4BacktestMetrics {
            initial_usd: initial,
            final_usd,
            total_return_pct,
            apr_pct,
            max_dd_pct: max_dd,
            calmar,
            sharpe,
            profit_factor,
            win_rate_pct,
            trades_count,
            avg_hold_hours,
            fees_paid_usd: fees,
            buy_hold_return_pct,
        },
        equity_curve: curve,
        regime_attribution,
        trades: Vec::new(),
        notes,
    }
}

fn build_backtest_response(runs: &[PairBacktestRun], bars_want: usize) -> Value {
    let agg = aggregate_portfolio_result(runs, bars_want);
    let is_portfolio = runs.len() > 1;
    // Combined trades with pair labels, sorted by entry time.
    let mut combined_trades: Vec<Value> = Vec::new();
    for r in runs {
        for t in &r.res.trades {
            combined_trades.push(json!({
                "pair": r.pair,
                "entryTime": t.entry_ts,
                "exitTime": t.exit_ts,
                "entryPx": finite_or(t.entry_px, 0.0),
                "exitPx": finite_or(t.exit_px, 0.0),
                "notionalUsd": finite_or(t.notional_usd, 0.0),
                "feeUsd": finite_or(t.fee_usd, 0.0),
                "gasUsd": finite_or(t.gas_usd, 0.0),
                "netPnlUsd": finite_or(t.net_pnl_usd, 0.0),
                "pnlPct": finite_or(t.pnl_pct, 0.0),
                "regime": t.entry_regime,
                "reason": t.reason,
            }));
        }
    }
    combined_trades.sort_by_key(|v| v.get("entryTime").and_then(Value::as_i64).unwrap_or(0));
    let curve: Vec<Value> = agg
        .equity_curve
        .iter()
        .map(|pt| {
            json!({
                "ts": pt.ts,
                "v4EquityUsd": finite_or(pt.v4_equity_usd, agg.metrics.initial_usd),
                "buyHoldEquityUsd": finite_or(pt.buy_hold_equity_usd, agg.metrics.initial_usd),
                "drawdownPct": finite_or(pt.drawdown_pct, 0.0),
            })
        })
        .collect();
    let attr: Vec<Value> = agg
        .regime_attribution
        .iter()
        .map(|a| {
            json!({
                "regime": a.regime,
                "trades": a.trades,
                "winRatePct": finite_or(a.win_rate_pct, 0.0),
                "netPnlUsd": finite_or(a.net_pnl_usd, 0.0),
                "avgReturnPct": finite_or(a.avg_return_pct, 0.0),
            })
        })
        .collect();
    let pair_results: Vec<Value> = runs
        .iter()
        .map(|r| {
            let m = &r.res.metrics;
            json!({
                "pair": r.pair,
                "bars": r.res.bars,
                "warmupReady": r.res.warmup_ready,
                "warmupRequired": r.res.warmup_required,
                "degraded": r.degraded,
                "sources": r.sources,
                "metrics": {
                    "initialUsd": finite_or(m.initial_usd, 1_000.0),
                    "finalUsd": finite_or(m.final_usd, 1_000.0),
                    "totalReturnPct": finite_or(m.total_return_pct, 0.0),
                    "aprPct": finite_or(m.apr_pct, 0.0),
                    "maxDdPct": finite_or(m.max_dd_pct, 0.0),
                    "calmar": finite_opt(m.calmar),
                    "sharpe": finite_opt(m.sharpe),
                    "profitFactor": finite_opt(m.profit_factor),
                    "winRatePct": finite_or(m.win_rate_pct, 0.0),
                    "tradesCount": m.trades_count,
                    "avgHoldHours": finite_opt(m.avg_hold_hours),
                    "feesPaidUsd": finite_or(m.fees_paid_usd, 0.0),
                    "buyHoldReturnPct": finite_or(m.buy_hold_return_pct, 0.0),
                },
            })
        })
        .collect();
    let all_sources: Vec<String> = {
        let mut set = BTreeSet::new();
        for r in runs {
            for s in &r.sources {
                set.insert(s.clone());
            }
        }
        set.into_iter().collect()
    };
    let max_loaded = runs.iter().map(|r| r.bars_loaded).max().unwrap_or(0);
    let degraded = runs.iter().any(|r| r.degraded);
    let m = &agg.metrics;
    json!({
        "mode": if is_portfolio { "portfolio" } else { "single" },
        "pair": agg.pair,
        "pairs": runs.iter().map(|r| r.pair.clone()).collect::<Vec<_>>(),
        "bars": agg.bars,
        "metrics": {
            "initialUsd": finite_or(m.initial_usd, 1_000.0),
            "finalUsd": finite_or(m.final_usd, 1_000.0),
            "totalReturnPct": finite_or(m.total_return_pct, 0.0),
            "aprPct": finite_or(m.apr_pct, 0.0),
            "maxDdPct": finite_or(m.max_dd_pct, 0.0),
            "calmar": finite_opt(m.calmar),
            "sharpe": finite_opt(m.sharpe),
            "profitFactor": finite_opt(m.profit_factor),
            "winRatePct": finite_or(m.win_rate_pct, 0.0),
            "tradesCount": m.trades_count,
            "avgHoldHours": finite_opt(m.avg_hold_hours),
            "feesPaidUsd": finite_or(m.fees_paid_usd, 0.0),
            "buyHoldReturnPct": finite_or(m.buy_hold_return_pct, 0.0),
        },
        "equityCurve": curve,
        "regimeAttribution": attr,
        "trades": combined_trades,
        "pairResults": pair_results,
        "timeframe": "1H",
        "candlesLoaded": max_loaded,
        "warmupRequired": agg.warmup_required,
        "warmupReady": agg.warmup_ready,
        "degraded": degraded,
        "sources": all_sources,
        "notes": agg.notes,
    })
}

pub async fn v4_backtest_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<BacktestRequest>,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }
    // Chặn sớm chiến lược cũ để request cũ luôn nhận 400 `strategy_retired`.
    if let Err(response) = reject_retired_strategy_fields(&req) {
        return response;
    }
    let bars_want = req.bars.unwrap_or(1_500);
    if !(MIN_BACKTEST_BARS..=MAX_BACKTEST_BARS).contains(&bars_want) {
        return bad_request(
            "bad_backtest_bars",
            format!("bars={bars_want} phải nằm trong {MIN_BACKTEST_BARS}..={MAX_BACKTEST_BARS}"),
        );
    }

    // Public API chỉ còn rotation 1D (mặc định) và Donchian 4H; không còn đường V4 1H legacy.
    let plan = match resolve_rotation_request(&req) {
        Ok(plan) => plan,
        Err(response) => return response,
    };
    if plan.strategy_preset == "DONCHIAN_4H" {
        return run_donchian_4h_backtest_request(state, plan).await;
    }
    run_rotation_backtest_request(state, plan).await
}

// ───────────────────────────── POST /api/v4/wfo & GET /api/v4/wfo/{job_id} ─────────────────────────────

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WfoStartRequest {
    pub pair: Option<String>,
    pub bars: Option<usize>,
}

fn format_wfo_result_json(res: &V4WfoResult) -> Value {
    let folds: Vec<Value> = res
        .folds
        .iter()
        .map(|f| {
            let mut best_params = serde_json::Map::new();
            best_params.insert("targetVolPct".to_string(), json!(f.selected_params.target_vol_pct));
            best_params.insert(
                "trailActivateBps".to_string(),
                json!(f.selected_params.trail_activate_bps),
            );
            best_params.insert("slAtrMult".to_string(), json!(f.selected_params.sl_atr_mult));
            best_params.insert("chandelierAtrMult".to_string(), json!(f.selected_params.chandelier_atr_mult));

            json!({
                "foldIndex": f.fold_index,
                "isStartTs": f.is_start_ts,
                "oosStartTs": f.oos_start_ts,
                "oosEndTs": f.oos_end_ts,
                "isSharpe": finite_opt(f.is_sharpe),
                "oosSharpe": finite_opt(f.oos_sharpe),
                "oosReturnPct": finite_or(f.oos_return_pct, 0.0),
                "oosMaxDdPct": finite_or(f.oos_max_dd_pct, 0.0),
                "tradesCount": f.oos_trades,
                "bestParams": best_params,
            })
        })
        .collect();

    let oos_curve: Vec<Value> = res
        .oos_equity_curve
        .iter()
        .map(|pt| {
            json!({
                "ts": pt.ts,
                "equityUsd": finite_or(pt.oos_equity_usd, 1_000.0),
                "drawdownPct": finite_or(pt.drawdown_pct, 0.0),
            })
        })
        .collect();

    json!({
        "dsr": finite_or(res.dsr, 0.0),
        "oosIsSharpe": finite_or(res.oos_is_sharpe, 0.0),
        "profitableFoldsPct": finite_or(res.profitable_folds_pct, 0.0),
        "maxFoldDdPct": finite_or(res.max_fold_dd_pct, 0.0),
        "totalFolds": res.total_folds,
        "folds": folds,
        "oosEquityCurve": oos_curve,
    })
}

pub async fn v4_wfo_start_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(_req): Json<WfoStartRequest>,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }
    // WFO chỉ chạy trên engine V4 1H cũ (đã xóa khỏi sản phẩm) — từ chối rõ ràng.
    strategy_retired_gone_response()
}

pub async fn v4_wfo_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(job_id): Path<String>,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }

    let now_ms = state.now_ms();
    {
        let guard = state.wfo_job.read().await;
        if let Some(ref job) = *guard {
            if job.job_id == job_id {
                let elapsed_ms = if job.status == "RUNNING" {
                    now_ms.saturating_sub(job.started_ms)
                } else {
                    job.updated_ms.saturating_sub(job.started_ms)
                };
                return ok_json(json!({
                    "jobId": job.job_id,
                    "pair": job.pair,
                    "status": job.status,
                    "progressPct": job.progress_pct.load(Ordering::Acquire).min(100),
                    "elapsedMs": elapsed_ms,
                    "result": job.result,
                    "error": job.error,
                }));
            }
        }
    }

    let db_path = state.db_path();
    let jid = job_id.clone();
    match blocking("wfo_get_run", move || -> Result<Option<db::WfoRunRow>, String> {
        if !db_path.is_file() {
            return Ok(None);
        }
        let conn = db::open_file(&db_path).map_err(|e| format!("DB_OPEN: {e}"))?;
        let _ = db::migrate(&conn);
        db::get_wfo_run(&conn, &jid).map_err(|e| format!("DB_WFO_GET: {e}"))
    })
    .await
    {
        Ok(Ok(Some(row))) => {
            let parsed_res: Option<Value> = row
                .result_json
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok());
            let pct = if row.status == "COMPLETED" { 100 } else { 0 };
            ok_json(json!({
                "jobId": row.job_id,
                "status": row.status,
                "progressPct": pct,
                "elapsedMs": row.updated_ms.saturating_sub(row.created_ms),
                "result": parsed_res,
                "error": row.error,
            }))
        }
        Ok(Ok(None)) => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "not_found",
                "detail": format!("Không tìm thấy WFO job `{job_id}`"),
            })),
        )
            .into_response(),
        Ok(Err(e)) | Err(e) => server_error("wfo_status_error", e),
    }
}

// ───────────────────────────── GET /api/orders ─────────────────────────────

#[derive(Debug, Deserialize)]
pub struct OrdersQuery {
    pub pair: Option<String>,
    pub network: Option<String>,
    pub limit: Option<usize>,
}

pub async fn orders_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<OrdersQuery>,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }

    let rt = state.runtime_v3.read().await.clone();
    let default_net = rt.network_enum().as_str().to_string();
    let net_filter = q
        .network
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| Network::parse(Some(s), None).as_str().to_string());
    let pair_filter = q
        .pair
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| normalize_trading_pair(s).0.to_string());
    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let db_path = state.db_path();

    match blocking("api_orders", move || -> Result<Value, String> {
        let rows = if db_path.is_file() {
            let conn = db::open_file(&db_path).map_err(|e| format!("DB_OPEN: {e}"))?;
            let _ = db::migrate(&conn);
            db::list_orders(&conn, pair_filter.as_deref(), limit)
                .map_err(|e| format!("DB_LIST_ORDERS: {e}"))?
                .into_iter()
                .filter(|r| {
                    net_filter
                        .as_deref()
                        .is_none_or(|n| r.network.eq_ignore_ascii_case(n))
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };

        let top_net = net_filter
            .as_deref()
            .or_else(|| rows.first().map(|r| r.network.as_str()))
            .unwrap_or(&default_net);
        let top_explorer = explorer_base(top_net);

        let enriched: Vec<Value> = rows
            .into_iter()
            .map(|r| {
                let tx_short = r.tx_hash.as_deref().map(short_tx_hash);
                let exp_url = r
                    .tx_hash
                    .as_deref()
                    .map(|h| explorer_tx_url(&r.network, h));
                json!({
                    "id": r.id,
                    "clientOrderId": r.client_order_id,
                    "network": r.network,
                    "pair": r.pair,
                    "side": r.side,
                    "status": r.status,
                    "amountIn": r.amount_in,
                    "minAmountOut": r.min_amount_out,
                    "amountOut": r.amount_out,
                    "txHash": r.tx_hash,
                    "txHashShort": tx_short,
                    "explorerUrl": exp_url,
                    "feeTier": r.fee_tier,
                    "nonce": r.nonce,
                    "lastValidBlockHeight": r.last_valid_block_height,
                    "errorCode": r.error_code,
                    "errorMessage": r.error_message,
                    "createdMs": r.created_ms,
                    "updatedMs": r.updated_ms,
                })
            })
            .collect();

        Ok(json!({
            "orders": enriched,
            "explorer": top_explorer,
        }))
    })
    .await
    {
        Ok(Ok(payload)) => ok_json(payload),
        Ok(Err(e)) => server_error("orders_db_error", e),
        Err(e) => server_error("orders_join_error", e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::{header, Request as HttpRequest};
    use tower::ServiceExt;

    use crate::app::{router, test_support::state_with_env};

    async fn authed_req(
        app: axum::Router,
        method: &str,
        uri: &str,
        token: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut builder = HttpRequest::builder()
            .method(method)
            .uri(uri)
            .header(header::AUTHORIZATION, format!("Bearer {token}"));
        let req_body = if let Some(v) = body {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(v.to_string())
        } else {
            Body::empty()
        };
        let resp = app.oneshot(builder.body(req_body).unwrap()).await.unwrap();
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 2 * 1024 * 1024).await.unwrap();
        let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, json)
    }

    #[test]
    fn backtest_and_wfo_dtos_match_dashboard_types_and_sanitize_non_finite() {
        let bt = V4BacktestResult {
            pair: "SOL-USDT".to_string(),
            bars: 600,
            warmup_required: 505,
            warmup_ready: true,
            metrics: engine::v4_backtest::V4BacktestMetrics {
                initial_usd: 1000.0,
                final_usd: 1120.0,
                total_return_pct: 12.0,
                apr_pct: 24.0,
                max_dd_pct: 3.5,
                calmar: f64::INFINITY,
                sharpe: 1.85,
                profit_factor: f64::NAN,
                win_rate_pct: 66.7,
                trades_count: 1,
                avg_hold_hours: 14.0,
                fees_paid_usd: 1.2,
                buy_hold_return_pct: 8.0,
            },
            equity_curve: vec![engine::v4_backtest::V4EquityPoint {
                ts: 1_700_000_000_000,
                v4_equity_usd: 1120.0,
                buy_hold_equity_usd: 1080.0,
                drawdown_pct: 0.0,
            }],
            regime_attribution: vec![engine::v4_backtest::V4RegimeAttribution {
                regime: "TREND_UP".to_string(),
                trades: 1,
                win_rate_pct: 100.0,
                net_pnl_usd: 120.0,
                avg_return_pct: 12.0,
            }],
            trades: vec![engine::v4_backtest::V4BacktestTrade {
                entry_ts: 1_700_000_000_000,
                exit_ts: 1_700_050_400_000,
                entry_regime: "TREND_UP".to_string(),
                entry_px: 100.0,
                exit_px: 112.0,
                notional_usd: 500.0,
                fee_usd: 1.2,
                slippage_usd: 0.3,
                gas_usd: 0.01,
                net_pnl_usd: 120.0,
                pnl_pct: 12.0,
                hold_hours: 14.0,
                reason: "TAKE_PROFIT".to_string(),
            }],
            notes: vec![],
        };

        let bt_json = format_v4_backtest_payload(&bt, "1H", 600, false, &["okx"], vec![]);
        assert!(bt_json["metrics"]["calmar"].is_null());
        assert!(bt_json["metrics"]["profitFactor"].is_null());
        assert_eq!(bt_json["metrics"]["sharpe"], 1.85);
        assert_eq!(bt_json["trades"][0]["entryTime"], 1_700_000_000_000_i64);
        assert_eq!(bt_json["trades"][0]["exitTime"], 1_700_050_400_000_i64);
        assert_eq!(bt_json["trades"][0]["regime"], "TREND_UP");
        assert_eq!(bt_json["trades"][0]["gasUsd"], 0.01);

        let wfo = V4WfoResult {
            dsr: 0.91,
            oos_is_sharpe: 0.85,
            profitable_folds_pct: 75.0,
            max_fold_dd_pct: 4.2,
            total_folds: 1,
            num_trials: 16,
            threads_used: 2,
            elapsed_ms: 120,
            oos_total_sharpe: 1.4,
            folds: vec![engine::v4_wfo::V4WfoFold {
                fold_index: 0,
                is_start_ts: 1000,
                is_end_ts: 2000,
                oos_start_ts: 2100,
                oos_end_ts: 3000,
                selected_params: engine::v4_wfo::V4WfoTrialParams {
                    target_vol_pct: 18.5,
                    trail_activate_bps: 320.0,
                    sl_atr_mult: 2.8,
                    chandelier_atr_mult: 2.8,
                },
                is_sharpe: 1.5,
                oos_sharpe: 1.2,
                oos_return_pct: 8.4,
                oos_max_dd_pct: 4.2,
                oos_trades: 9,
            }],
            oos_equity_curve: vec![engine::v4_wfo::V4WfoEquityPoint {
                ts: 2500,
                oos_equity_usd: 1084.0,
                drawdown_pct: 1.2,
            }],
        };
        let wfo_json = format_wfo_result_json(&wfo);
        assert_eq!(wfo_json["folds"][0]["tradesCount"], 9);
        assert_eq!(wfo_json["folds"][0]["bestParams"]["targetVolPct"], 18.5);
        assert_eq!(wfo_json["oosEquityCurve"][0]["equityUsd"], 1084.0);
    }

    #[tokio::test]
    async fn wfo_409_conflict_guard_and_orders_solscan_enrichment() {
        let dir = std::env::temp_dir().join(format!("ath-v4-live-http-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let env_text = format!(
            "MODE=PAPER\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=tok-v4-live\r\nDATA_DIR={}\r\nHALT_FILE={}\r\n",
            dir.join("data").display(),
            dir.join("data").join("HALT").display()
        );
        let state = state_with_env(&env_text);

        // Seed orders across Arbitrum and Solana
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        db::insert_order(
            &conn,
            &db::OrderRow {
                id: "ord-sol-1".to_string(),
                client_order_id: "cid-sol-1".to_string(),
                network: "solana".to_string(),
                pair: "SOL-USDT".to_string(),
                side: "BUY".to_string(),
                status: "RECONCILED".to_string(),
                amount_in: "100000000".to_string(),
                min_amount_out: "500000000".to_string(),
                amount_out: Some("500000000".to_string()),
                tx_hash: Some("5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW".to_string()),
                fee_tier: None,
                nonce: None,
                last_valid_block_height: Some(280_000_100),
                error_code: None,
                error_message: None,
                created_ms: 2_000,
                updated_ms: 2_000,
            },
        )
        .unwrap();

        // /api/orders returns Solscan explorerUrl & txHashShort
        let app = router(state.clone());
        let (st, ord_json) = authed_req(app, "GET", "/api/orders?pair=SOL-USDT", "tok-v4-live", None).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(ord_json["explorer"], "https://solscan.io/tx/");
        assert!(ord_json["orders"][0]["explorerUrl"]
            .as_str()
            .unwrap()
            .starts_with("https://solscan.io/tx/"));
        assert!(ord_json["orders"][0]["txHashShort"]
            .as_str()
            .unwrap()
            .contains("..."));

        // /api/v4/portfolio returns synthesized/live portfolio JSON
        let (st_p, port_json) =
            authed_req(router(state.clone()), "GET", "/api/v4/portfolio", "tok-v4-live", None).await;
        assert_eq!(st_p, StatusCode::OK);
        assert!(port_json["equityUsd"].as_f64().is_some());

        // POST /api/v4/wfo luôn 410 strategy_retired (WFO V4 1H cũ đã xóa), kể cả khi có job cũ active.
        state.wfo_active.store(true, Ordering::SeqCst);
        {
            let mut lock = state.wfo_job.write().await;
            *lock = Some(ActiveWfoJob {
                job_id: "wfo-active-99".to_string(),
                pair: "ETH-USDT".to_string(),
                status: "RUNNING".to_string(),
                progress_pct: Arc::new(AtomicUsize::new(42)),
                started_ms: 1000,
                updated_ms: 1000,
                result: None,
                error: None,
            });
        }
        let (st_410, body_410) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/wfo",
            "tok-v4-live",
            Some(json!({"pair": "ETH-USDT", "bars": 4380})),
        )
        .await;
        assert_eq!(st_410, StatusCode::GONE);
        assert_eq!(body_410["error"], "strategy_retired");
        assert_eq!(body_410["message"], STRATEGY_RETIRED_MESSAGE);

        // GET /api/v4/wfo/{job_id} reads live progress (job cũ vẫn đọc được)
        let (st_wfo, body_wfo) = authed_req(
            router(state.clone()),
            "GET",
            "/api/v4/wfo/wfo-active-99",
            "tok-v4-live",
            None,
        )
        .await;
        assert_eq!(st_wfo, StatusCode::OK);
        assert_eq!(body_wfo["progressPct"], 42);
        assert_eq!(body_wfo["status"], "RUNNING");

        // Backtest validates bars bounds (100..=17520)
        let (st_bad, bad_bars) = authed_req(
            router(state),
            "POST",
            "/api/v4/backtest",
            "tok-v4-live",
            Some(json!({"pair": "SOL-USDT", "bars": 99})),
        )
        .await;
        assert_eq!(st_bad, StatusCode::BAD_REQUEST);
        assert_eq!(bad_bars["error"], "bad_backtest_bars");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn v4_signal_backtest_profiles_and_async_wfo_completion_with_auth() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let dir = std::env::temp_dir().join(format!("ath-v4-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let hour_ms = 3_600_000_i64;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let last_ts = ((now_ms / hour_ms) - 1) * hour_ms;
        let total = 3_600i64;
        let base_ts = last_ts - (total - 1) * hour_ms;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = std::thread::spawn(move || {
            loop {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let target = req.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("/");
                if target == "/__stop" {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }
                let body = if target.starts_with("/api/v5/market/candles")
                    || target.starts_with("/api/v5/market/history-candles")
                {
                    let after_ts = target
                        .split("after=")
                        .nth(1)
                        .and_then(|s| s.split('&').next())
                        .and_then(|s| s.parse::<i64>().ok());
                    let max_idx = match after_ts {
                        Some(a) => ((a - base_ts) / hour_ms - 1).clamp(-1, total - 1),
                        None => total - 1,
                    };
                    let mut rows = Vec::new();
                    if max_idx >= 0 {
                        let cnt = 300.min(max_idx + 1);
                        for j in 0..cnt {
                            let idx = max_idx - j;
                            let ts = base_ts + idx * hour_ms;
                            let px = 150.0 + (idx as f64) * 0.05 + ((idx % 12) as f64 - 6.0) * 0.4;
                            rows.push(json!([ts.to_string(), format!("{px:.4}"), format!("{:.4}", px + 1.0), format!("{:.4}", px - 1.0), format!("{px:.4}"), "100", "0", "0", "1"]));
                        }
                    }
                    json!({"code": "0", "msg": "", "data": rows}).to_string()
                } else {
                    json!({"error": ["down"]}).to_string()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let env_text = format!(
            "MODE=PAPER\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=tok-e2e\r\nDATA_DIR={}\r\nHALT_FILE={}\r\nOKX_API_BASE=http://{addr}\r\nKRAKEN_API_BASE=http://{addr}\r\n",
            dir.join("data").display(),
            dir.join("data").join("HALT").display()
        );
        let state = state_with_env(&env_text);

        // Auth guard on all new V4 routes
        for (method, path) in [
            ("GET", "/api/v4/signal"),
            ("GET", "/api/v4/portfolio"),
            ("GET", "/api/orders"),
            ("GET", "/api/config/runtime"),
        ] {
            let resp = router(state.clone())
                .oneshot(HttpRequest::builder().method(method).uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{method} {path} must 401 without token");
        }

        // GET /api/v4/signal returns real V4 regime & indicators
        let (st_sig, sig) = authed_req(
            router(state.clone()),
            "GET",
            "/api/v4/signal?pair=SOL-USDT&network=solana",
            "tok-e2e",
            None,
        )
        .await;
        assert_eq!(st_sig, StatusCode::OK);
        assert_eq!(sig["pair"], "SOL-USDT");
        assert_eq!(sig["network"], "solana");
        assert_eq!(sig["warmupRequired"], 505);
        assert!(sig["indicators"]["ema480"].as_f64().is_some());

        // Public backtest đã gỡ chiến lược V4 1H cũ: profile/strategyPreset cũ ⇒ 400 strategy_retired.
        for retired in [
            "V4_AUTO",
            "V4_TREND_RIDER",
            "TREND_UP",
            "TREND_ONLY",
            "RANGE_MR",
            "HYBRID",
            "GRID",
            "V2",
            "V3",
        ] {
            for body in [
                json!({"pair": "SOL-USDT", "bars": 1600, "profile": retired}),
                json!({"pair": "SOL-USDT", "bars": 1600, "strategyPreset": retired}),
                json!({"pair": "SOL-USDT", "bars": 1600, "strategy_preset": retired}),
            ] {
                let (st_bt, bt) = authed_req(
                    router(state.clone()),
                    "POST",
                    "/api/v4/backtest",
                    "tok-e2e",
                    Some(body),
                )
                .await;
                assert_eq!(st_bt, StatusCode::BAD_REQUEST, "retired={retired}");
                assert_eq!(bt["error"], "strategy_retired");
                assert_eq!(bt["message"], STRATEGY_RETIRED_MESSAGE);
            }
        }

        // POST /api/v4/wfo luôn 410 strategy_retired (WFO chỉ cho V4 1H cũ đã xóa).
        for body in [
            json!({"pair": "SOL-USDT", "bars": 1600}),
            json!({"pair": "SOL-USDT", "bars": 3500}),
        ] {
            let (st_wfo, wfo_body) = authed_req(
                router(state.clone()),
                "POST",
                "/api/v4/wfo",
                "tok-e2e",
                Some(body),
            )
            .await;
            assert_eq!(st_wfo, StatusCode::GONE);
            assert_eq!(wfo_body["error"], "strategy_retired");
            assert_eq!(wfo_body["message"], STRATEGY_RETIRED_MESSAGE);
        }

        if let Ok(mut s) = std::net::TcpStream::connect(addr) {
            let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        let _ = srv.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn minor_iter2_fixes_status_solana_is_eoa_null_and_default_target_vol_and_signal_profile() {
        let env_text = "MODE=PAPER\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=tok-minor\r\nNETWORK=solana\r\nCHAIN_ID=solana-mainnet\r\nOKX_API_BASE=http://127.0.0.1:9\r\nKRAKEN_API_BASE=http://127.0.0.1:9\r\n";
        let state = state_with_env(env_text);
        let rt = state.runtime_v3.read().await.clone();
        assert!((rt.target_vol_pct - 18.0).abs() < 1e-9);

        let (st, status_json) = authed_req(
            router(state),
            "GET",
            "/api/status?network=solana",
            "tok-minor",
            None,
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        assert!(status_json["wallet"]["address"].is_null());
        assert!(
            status_json["wallet"]["isEoa"].is_null(),
            "wallet.isEoa must be null when Solana WALLET_ADDRESS is unset"
        );

        let (cfg_trend, _) = configure_strategy_for_profile(Some("TREND_ONLY"), 18.0, 0.35);
        assert!(cfg_trend.mr_chop_min > 500.0);
        let (cfg_mr, _) = configure_strategy_for_profile(Some("RANGE_MR"), 18.0, 0.35);
        assert!(cfg_mr.trend_z_trend_min > 500.0);
    }

    // ───────────────────── Multi-asset rotation: presets / advisor / backtest 1D ─────────────────────

    #[test]
    fn portfolio_presets_default_core_no_gold_silver_and_full_shape() {
        let body = portfolio_presets_payload();
        assert_eq!(body["default"], "CRYPTO_TECH_CORE");
        let presets = body["presets"].as_array().expect("presets array");
        assert_eq!(presets.len(), 3);
        let ids: Vec<&str> = presets
            .iter()
            .map(|p| p["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            vec!["CRYPTO_TECH_CORE", "CRYPTO_TECH_EXPANDED", "CRYPTO_4H_TREND_ONLY"]
        );
        let core = &presets[0];
        assert_eq!(core["recommended"], true);
        assert_eq!(core["allocationMode"], "rotation");
        assert_eq!(core["strategyPreset"], "ROTATION_1D");
        assert_eq!(core["rebalanceDays"], 14);
        assert_eq!(core["topK"], 3);
        assert_eq!(core["bufferK"], 2);
        assert_eq!(core["sectorCaps"]["crypto"], 1);
        assert_eq!(core["sectorCaps"]["tech"], 3);
        assert_eq!(core["sectorCaps"]["other"], 1);
        assert!((core["portfolioTargetVol"].as_f64().unwrap() - 0.28).abs() < 1e-12);
        assert!((core["minWeightDelta"].as_f64().unwrap() - 0.05).abs() < 1e-12);
        let core_pairs = core["pairs"].as_array().unwrap();
        assert_eq!(core_pairs.len(), 11, "3 Crypto + 8 Tech");
        for pair in ["BTC-USDT", "ETH-USDT", "SOL-USDT", "NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA"] {
            assert!(core_pairs.iter().any(|p| p == pair), "core missing {pair}");
        }
        assert_eq!(presets[1]["pairs"].as_array().unwrap().len(), 15, "3 Crypto + 12 Tech");
        assert_eq!(presets[2]["pairs"].as_array().unwrap().len(), 3, "3 Crypto");
        assert_eq!(presets[2]["strategyPreset"], "DONCHIAN_4H");
        assert_eq!(body["suggestedConfig"]["topK"], 3);
        assert_eq!(body["suggestedConfig"]["cryptoMaxSlots"], 1);
        assert_eq!(body["suggestedConfig"]["techMaxSlots"], 3);
        assert_eq!(body["suggestedConfig"]["rebalanceDays"], 14);
        assert!((body["suggestedConfig"]["portfolioTargetVol"].as_f64().unwrap() - 0.28).abs() < 1e-12);
        assert!((body["suggestedConfig"]["minWeightDelta"].as_f64().unwrap() - 0.05).abs() < 1e-12);
        // Tuyệt đối không Vàng/Bạc trong bất kỳ preset nào.
        let text = body.to_string().to_ascii_uppercase();
        assert!(!text.contains("GLD"), "preset chứa GLD");
        assert!(!text.contains("SLV"), "preset chứa SLV");
    }

    #[test]
    fn evaluate_basket_payload_optimal_warning_and_suggested_config() {
        let mut balanced: Vec<String> = vec![]
            .into_iter()
            .chain(["BTC-USDT", "ETH-USDT", "SOL-USDT"])
            .chain(["NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA"])
            .map(String::from)
            .collect();
        let optimal = evaluate_basket_payload(&balanced);
        assert_eq!(optimal["counts"]["crypto"], 3);
        assert_eq!(optimal["counts"]["tech"], 8);
        assert_eq!(optimal["counts"]["other"], 0);
        assert_eq!(optimal["counts"]["total"], 11);
        assert_eq!(optimal["score"], "optimal");
        assert_eq!(optimal["suggestedConfig"]["topK"], 3);
        assert_eq!(optimal["suggestedConfig"]["bufferK"], 2);
        assert_eq!(optimal["suggestedConfig"]["cryptoMaxSlots"], 1);
        assert_eq!(optimal["suggestedConfig"]["techMaxSlots"], 3);
        assert_eq!(optimal["suggestedConfig"]["rebalanceDays"], 14);
        assert!((optimal["suggestedConfig"]["portfolioTargetVol"].as_f64().unwrap() - 0.28).abs() < 1e-12);
        assert!((optimal["suggestedConfig"]["minWeightDelta"].as_f64().unwrap() - 0.05).abs() < 1e-12);

        // 7 Crypto + 2 Tech ⇒ đúng 2 cảnh báo (quá nhiều Crypto đồng pha + thiếu Tech phân hóa).
        let risky: Vec<String> = [
            "BTC-USDT", "ETH-USDT", "SOL-USDT", "BNB-USDT", "XRP-USDT", "LINK-USDT", "AVAX-USDT",
            "NVDA", "AAPL",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let warning = evaluate_basket_payload(&risky);
        assert_eq!(warning["counts"]["crypto"], 7);
        assert_eq!(warning["counts"]["tech"], 2);
        assert_eq!(warning["score"], "warning");
        let warnings: Vec<_> = warning["recommendations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["level"] == "warning")
            .collect();
        assert_eq!(warnings.len(), 2, "7 Crypto + 2 Tech must yield exactly 2 warnings");
        let codes: Vec<&str> = warnings.iter().map(|r| r["code"].as_str().unwrap()).collect();
        assert!(codes.contains(&"TOO_MANY_CRYPTO"));
        assert!(codes.contains(&"TOO_FEW_TECH"));
        for rec in warning["recommendations"].as_array().unwrap() {
            assert!(rec["code"].is_string() && rec["level"].is_string() && rec["message"].is_string());
        }

        // Rỗng ⇒ unbalanced, không panic.
        let empty = evaluate_basket_payload(&[]);
        assert_eq!(empty["counts"]["total"], 0);
        assert_eq!(empty["score"], "unbalanced");
        balanced.clear();
        assert!(!evaluate_basket_payload(&balanced).to_string().contains("GLD"));
    }

    #[test]
    fn resolve_rotation_request_routes_preset_and_rejects_invalid() {
        let base = BacktestRequest {
            pair: None,
            pairs: None,
            bars: None,
            initial_capital_usd: None,
            target_vol_pct: None,
            kelly_fraction: None,
            profile: None,
            preset: None,
            allocation_mode: None,
            strategy_preset: None,
            rebalance_days: None,
            top_k: None,
            buffer_k: None,
            crypto_max_slots: None,
            tech_max_slots: None,
            portfolio_target_vol: None,
            min_weight_delta: None,
            max_portfolio_dd: None,
        };

        // Không preset/explicit ⇒ mặc định rotation 1D; single pair Crypto cũng đi rotation 1D.
        let mut single = base.clone();
        single.pair = Some("SOL-USDT".to_string());
        let base_plan = resolve_rotation_request(&single).expect("mặc định phải là rotation 1D");
        assert_eq!(base_plan.strategy_preset, "ROTATION_1D");
        assert_eq!(base_plan.allocation_mode, "rotation");
        assert_eq!(base_plan.pairs, vec!["SOL-USDT"]);
        assert_eq!(base_plan.bars, ROTATION_MAX_DAILY_BARS);

        // Preset + pairs rỗng ⇒ resolve 11 mã từ preset, cấu hình mặc định spec, bars = 5 năm.
        let mut preset_req = base.clone();
        preset_req.preset = Some("crypto_tech_core".to_string());
        let plan = resolve_rotation_request(&preset_req).expect("rotation plan");
        assert_eq!(plan.pairs.len(), 11);
        assert_eq!(plan.preset_id.as_deref(), Some("CRYPTO_TECH_CORE"));
        assert_eq!(plan.strategy_preset, "ROTATION_1D");
        assert_eq!(plan.allocation_mode, "rotation");
        assert_eq!(plan.bars, ROTATION_MAX_DAILY_BARS);
        assert_eq!(plan.cfg.top_k, 3);
        assert_eq!(plan.cfg.buffer_k, 2);
        assert_eq!(plan.cfg.rebalance_days, 14);
        assert_eq!(plan.cfg.crypto_max_slots, 1);
        assert_eq!(plan.cfg.tech_max_slots, 3);
        assert_eq!(plan.cfg.warmup_days, ROTATION_WARMUP_DAYS);
        assert!((plan.cfg.portfolio_target_vol - 0.28).abs() < 1e-12);
        assert!((plan.cfg.dd_brake_start - 0.15).abs() < 1e-12);
        assert!((plan.cfg.dd_brake_k - 3.0).abs() < 1e-12);
        assert!((plan.cfg.dd_brake_floor - 0.40).abs() < 1e-12);
        assert!((plan.cfg.min_weight_delta - 0.05).abs() < 1e-12);
        assert!((plan.cfg.max_portfolio_dd - 0.25).abs() < 1e-12);
        assert!((plan.cfg.dd_halt_budget_frac - 0.8).abs() < 1e-12);
        assert_eq!(plan.cfg.dd_rearm_confirm_days, 7);
        assert_eq!(plan.cfg.dd_rearm_max_days, 365);
        // Preset CRYPTO_TECH_CORE không truyền params ⇒ đúng defaults V4.2 của engine.
        let engine_defaults = RotationBacktestConfig::default();
        assert_eq!(plan.cfg.rebalance_days, engine_defaults.rebalance_days);
        assert!((plan.cfg.portfolio_target_vol - engine_defaults.portfolio_target_vol).abs() < 1e-12);
        assert!((plan.cfg.dd_brake_k - engine_defaults.dd_brake_k).abs() < 1e-12);
        assert!((plan.cfg.dd_brake_floor - engine_defaults.dd_brake_floor).abs() < 1e-12);
        assert!((plan.cfg.min_weight_delta - engine_defaults.min_weight_delta).abs() < 1e-12);
        let echo = plan.echo();
        assert_eq!(echo["rebalanceDays"], 14);
        assert!((echo["portfolioTargetVol"].as_f64().unwrap() - 0.28).abs() < 1e-12);
        assert!((echo["minWeightDelta"].as_f64().unwrap() - 0.05).abs() < 1e-12);
        assert!((echo["ddBrakeK"].as_f64().unwrap() - 3.0).abs() < 1e-12);
        assert!((echo["ddBrakeFloor"].as_f64().unwrap() - 0.40).abs() < 1e-12);
        assert!((echo["breadthFullThreshold"].as_f64().unwrap() - 0.50).abs() < 1e-12);
        assert!((echo["breadthFloor"].as_f64().unwrap() - 0.40).abs() < 1e-12);
        assert!((echo["maxPortfolioDd"].as_f64().unwrap() - 0.25).abs() < 1e-12);
        assert!((echo["ddHaltBudgetFrac"].as_f64().unwrap() - 0.8).abs() < 1e-12);
        assert!(!plan.pairs.iter().any(|p| p.contains("GLD") || p.contains("SLV")));

        // Request đè tham số preset (kể cả min_weight_delta snake_case).
        let mut override_req = base.clone();
        override_req.preset = Some("CRYPTO_TECH_EXPANDED".to_string());
        override_req.top_k = Some(4);
        override_req.rebalance_days = Some(14);
        override_req.crypto_max_slots = Some(2);
        override_req.portfolio_target_vol = Some(0.30);
        override_req.min_weight_delta = Some(0.10);
        override_req.max_portfolio_dd = Some(0.30);
        override_req.bars = Some(600);
        let plan = resolve_rotation_request(&override_req).unwrap();
        assert_eq!(plan.pairs.len(), 15);
        assert_eq!(plan.cfg.top_k, 4);
        assert_eq!(plan.cfg.rebalance_days, 14);
        assert_eq!(plan.cfg.crypto_max_slots, 2);
        assert_eq!(plan.cfg.tech_max_slots, 3);
        assert!((plan.cfg.portfolio_target_vol - 0.30).abs() < 1e-12);
        assert!((plan.cfg.min_weight_delta - 0.10).abs() < 1e-12);
        assert!((plan.cfg.max_portfolio_dd - 0.30).abs() < 1e-12);
        assert_eq!(plan.bars, 600);

        // Explicit rotation không cần preset; symbol Tech trần + tokenized được chấp nhận.
        let mut explicit = base.clone();
        explicit.allocation_mode = Some("ROTATION".to_string());
        explicit.pairs = Some(vec!["solana:NVDAX-USDT".to_string(), "BTC-USDT".to_string(), "BTC-USDT".to_string()]);
        let plan = resolve_rotation_request(&explicit).unwrap();
        assert_eq!(plan.pairs.len(), 2, "trùng lặp phải được loại");
        assert_eq!(plan.allocation_mode, "rotation");

        // allocation_mode bỏ trống ⇒ mặc định rotation (spec §4.2) cho mọi kích thước rổ, không còn
        // đường V4 1H legacy kể cả < 4 cặp.
        let mut four = base.clone();
        four.pairs = Some(vec!["BTC-USDT".to_string(), "ETH-USDT".to_string(), "SOL-USDT".to_string(), "NVDA".to_string()]);
        let four_plan = resolve_rotation_request(&four)
            .expect(">= 4 cặp + allocationMode bỏ trống ⇒ rotation theo spec");
        assert_eq!(four_plan.allocation_mode, "rotation");
        assert_eq!(four_plan.strategy_preset, "ROTATION_1D");
        four.preset = Some("CRYPTO_TECH_CORE".to_string());
        assert_eq!(
            resolve_rotation_request(&four).unwrap().strategy_preset,
            "ROTATION_1D"
        );
        let mut three = base.clone();
        three.pairs = Some(vec!["BTC-USDT".to_string(), "ETH-USDT".to_string(), "SOL-USDT".to_string()]);
        let three_plan = resolve_rotation_request(&three).expect("< 4 cặp không preset vẫn rotation 1D");
        assert_eq!(three_plan.strategy_preset, "ROTATION_1D");
        assert_eq!(three_plan.allocation_mode, "rotation");
        assert_eq!(three_plan.pairs.len(), 3);

        // snake_case theo đúng spec §4.2 phải được deserialize (alias), không bị bỏ qua im lặng.
        let parsed: BacktestRequest = serde_json::from_value(json!({
            "pairs": ["BTC-USDT", "ETH-USDT", "SOL-USDT", "NVDA"],
            "allocation_mode": "rotation",
            "strategy_preset": "ROTATION_1D",
            "rebalance_days": 14,
            "top_k": 4,
            "buffer_k": 3,
            "crypto_max_slots": 2,
            "tech_max_slots": 4,
            "portfolio_target_vol": 0.30,
            "min_weight_delta": 0.08,
            "max_portfolio_dd": 0.28,
            "initial_capital_usd": 5000.0
        }))
        .expect("snake_case payload");
        assert_eq!(parsed.allocation_mode.as_deref(), Some("rotation"));
        assert_eq!(parsed.strategy_preset.as_deref(), Some("ROTATION_1D"));
        assert_eq!(parsed.rebalance_days, Some(14));
        assert_eq!(parsed.top_k, Some(4));
        assert_eq!(parsed.buffer_k, Some(3));
        assert_eq!(parsed.crypto_max_slots, Some(2));
        assert_eq!(parsed.tech_max_slots, Some(4));
        assert_eq!(parsed.portfolio_target_vol, Some(0.30));
        assert_eq!(parsed.min_weight_delta, Some(0.08));
        assert_eq!(parsed.max_portfolio_dd, Some(0.28));
        assert_eq!(parsed.initial_capital_usd, Some(5000.0));
        let snake_plan = resolve_rotation_request(&parsed).unwrap();
        assert_eq!(snake_plan.cfg.top_k, 4);
        assert_eq!(snake_plan.cfg.rebalance_days, 14);
        assert_eq!(snake_plan.cfg.crypto_max_slots, 2);
        assert_eq!(snake_plan.cfg.tech_max_slots, 4);
        assert!((snake_plan.cfg.portfolio_target_vol - 0.30).abs() < 1e-12);
        assert!((snake_plan.cfg.min_weight_delta - 0.08).abs() < 1e-12);
        assert!((snake_plan.cfg.max_portfolio_dd - 0.28).abs() < 1e-12);
        assert_eq!(snake_plan.cfg.initial_capital_usd, 5000.0);

        // camelCase `minWeightDelta` (mặc định serde của BacktestRequest) cũng phải được đọc.
        let parsed_camel: BacktestRequest = serde_json::from_value(json!({
            "pair": "BTC-USDT",
            "minWeightDelta": 0.07
        }))
        .expect("camelCase minWeightDelta");
        assert_eq!(parsed_camel.min_weight_delta, Some(0.07));
        let camel_plan = resolve_rotation_request(&parsed_camel).unwrap();
        assert!((camel_plan.cfg.min_weight_delta - 0.07).abs() < 1e-12);
        // Biên hợp lệ 0.0 và 0.5 được chấp nhận; ngoài khoảng ⇒ 400.
        for valid in [0.0_f64, 0.5] {
            let mut ok = base.clone();
            ok.pair = Some("BTC-USDT".to_string());
            ok.min_weight_delta = Some(valid);
            let p = resolve_rotation_request(&ok).expect("biên 0..=0.5 hợp lệ");
            assert!((p.cfg.min_weight_delta - valid).abs() < 1e-12);
        }
        for invalid in [-0.01_f64, 0.51, 2.0] {
            let mut bad_delta = base.clone();
            bad_delta.pair = Some("BTC-USDT".to_string());
            bad_delta.min_weight_delta = Some(invalid);
            assert_eq!(
                resolve_rotation_request(&bad_delta).unwrap_err().status(),
                StatusCode::BAD_REQUEST,
                "minWeightDelta={invalid} phải bị từ chối"
            );
        }

        // Từ chối rõ ràng.
        let mut bad = base.clone();
        bad.preset = Some("NOPE".to_string());
        assert_eq!(resolve_rotation_request(&bad).unwrap_err().status(), StatusCode::BAD_REQUEST);
        let mut bad_mode = base.clone();
        bad_mode.allocation_mode = Some("rotationx".to_string());
        assert_eq!(resolve_rotation_request(&bad_mode).unwrap_err().status(), StatusCode::BAD_REQUEST);
        let mut bad_strategy = base.clone();
        bad_strategy.strategy_preset = Some("MARTINGALE".to_string());
        assert_eq!(resolve_rotation_request(&bad_strategy).unwrap_err().status(), StatusCode::BAD_REQUEST);
        for retired in [
            "V4_AUTO",
            "V4_TREND_RIDER",
            "TREND_UP",
            "TREND_ONLY",
            "RANGE_MR",
            "HYBRID",
            "GRID",
            "V2",
            "V3",
        ] {
            let mut by_preset = base.clone();
            by_preset.strategy_preset = Some(retired.to_string());
            assert_eq!(
                resolve_rotation_request(&by_preset).unwrap_err().status(),
                StatusCode::BAD_REQUEST,
                "strategyPreset={retired}"
            );
            let mut by_profile = base.clone();
            by_profile.profile = Some(retired.to_string());
            assert_eq!(
                resolve_rotation_request(&by_profile).unwrap_err().status(),
                StatusCode::BAD_REQUEST,
                "profile={retired}"
            );
        }
        let mut canonical_profile = base.clone();
        canonical_profile.pair = Some("SOL-USDT".to_string());
        canonical_profile.profile = Some("ROTATION_1D".to_string());
        assert_eq!(
            resolve_rotation_request(&canonical_profile).unwrap().strategy_preset,
            "ROTATION_1D"
        );
        let mut bad_pair = base.clone();
        bad_pair.allocation_mode = Some("rotation".to_string());
        bad_pair.pairs = Some(vec!["BTC-USDT".to_string(), "   ".to_string()]);
        assert_eq!(resolve_rotation_request(&bad_pair).unwrap_err().status(), StatusCode::BAD_REQUEST);
        let mut empty_symbol = base.clone();
        empty_symbol.allocation_mode = Some("rotation".to_string());
        empty_symbol.pairs = Some(vec!["BTC USDT".to_string()]);
        assert_eq!(resolve_rotation_request(&empty_symbol).unwrap_err().status(), StatusCode::BAD_REQUEST);
        let mut too_many = base.clone();
        too_many.allocation_mode = Some("rotation".to_string());
        too_many.pairs = Some((0..=ROTATION_MAX_SYMBOLS).map(|i| format!("SYM{i}")).collect());
        assert_eq!(resolve_rotation_request(&too_many).unwrap_err().status(), StatusCode::BAD_REQUEST);
        // Preset chỉ Crypto (DONCHIAN_4H) resolve thành plan Donchian 4H (Crypto EW); mã Tech bị từ chối.
        let mut donchian = base.clone();
        donchian.preset = Some("CRYPTO_4H_TREND_ONLY".to_string());
        let donchian_plan = resolve_rotation_request(&donchian)
            .expect("DONCHIAN_4H phải có plan thay vì 400");
        assert_eq!(donchian_plan.strategy_preset, "DONCHIAN_4H");
        assert_eq!(donchian_plan.allocation_mode, "equal_weight");
        assert_eq!(donchian_plan.pairs, vec!["BTC-USDT", "ETH-USDT", "SOL-USDT"]);
        let mut donchian_tech = donchian.clone();
        donchian_tech.pairs = Some(vec!["BTC-USDT".to_string(), "NVDA".to_string()]);
        assert_eq!(
            resolve_rotation_request(&donchian_tech).unwrap_err().status(),
            StatusCode::BAD_REQUEST
        );
    }

    #[test]
    fn build_rotation_backtest_response_from_offline_series_does_not_panic() {
        let start = 1_704_067_200_000_i64; // 2024-01-01 00:00 UTC
        let days = 400i64;
        let specs: [(&str, f64, f64); 5] = [
            ("BTC-USDT", 100.0, 0.0012),
            ("ETH-USDT", 80.0, 0.0010),
            ("SOL-USDT", 60.0, 0.0008),
            ("NVDA", 50.0, 0.0011),
            ("MSFT", 120.0, 0.0005),
        ];
        let mut series = Vec::new();
        for (idx, (symbol, p0, drift)) in specs.iter().enumerate() {
            let mut candles = Vec::new();
            for d in 0..days {
                let osc = 0.02 * ((d as f64) * 0.7 + idx as f64).sin();
                let px = p0 * (1.0 + drift).powf(d as f64) * (1.0 + osc);
                let ts = start + d * crate::feeds::DAY_MS;
                // Tech bỏ cuối tuần (1970-01-01 = Thứ 5 ⇒ day%7: 2=Thứ 7, 3=Chủ nhật).
                let dow = (ts / crate::feeds::DAY_MS).rem_euclid(7);
                if idx >= 3 && matches!(dow, 2 | 3) {
                    continue;
                }
                candles.push(CandleBar {
                    ts_ms: ts,
                    open: px,
                    high: px * 1.01,
                    low: px * 0.99,
                    close: px,
                    volume: 1_000.0,
                });
            }
            series.push(RotationSeries { symbol: (*symbol).to_string(), candles });
        }
        let mut cfg = RotationBacktestConfig::default();
        cfg.initial_capital_usd = 1_000.0;
        let plan = RotationRequestPlan {
            pairs: specs.iter().map(|(s, ..)| (*s).to_string()).collect(),
            preset_id: Some("CRYPTO_TECH_CORE".to_string()),
            allocation_mode: "rotation".to_string(),
            strategy_preset: "ROTATION_1D".to_string(),
            bars: 400,
            cfg: cfg.clone(),
        };
        let result = run_rotation_backtest(&series, &cfg);
        let matrix = align_daily_series(&series);
        let symbols: Vec<String> = series.iter().map(|s| s.symbol.clone()).collect();
        let body = build_rotation_backtest_response(
            &result,
            &matrix,
            &plan,
            &symbols,
            400,
            false,
            BTreeSet::from(["okx".to_string(), "yahoo".to_string()]),
            Vec::new(),
        );

        assert_eq!(body["mode"], "rotation");
        assert_eq!(body["timeframe"], "1D");
        assert_eq!(body["warmupRequired"], ROTATION_WARMUP_DAYS);
        assert_eq!(body["warmupReady"], true);
        assert_eq!(body["bars"], 400);
        assert_eq!(body["pair"], "5 tài sản");
        assert_eq!(body["pairs"].as_array().unwrap().len(), 5);
        assert_eq!(body["symbols"].as_array().unwrap().len(), 5);
        assert_eq!(body["preset"], "CRYPTO_TECH_CORE");
        assert_eq!(body["allocationMode"], "rotation");
        assert_eq!(body["strategyPreset"], "ROTATION_1D");
        assert_eq!(body["degraded"], false);
        let m = &body["metrics"];
        assert_eq!(m["initialUsd"], 1_000.0);
        assert!(m["finalUsd"].as_f64().is_some());
        assert!(m["totalReturnPct"].as_f64().is_some());
        assert!(m["aprPct"].as_f64().is_some());
        assert!(m["maxDdPct"].as_f64().unwrap() >= 0.0 && m["maxDdPct"].as_f64().unwrap() < 100.0);
        assert!(m["sharpe"].as_f64().is_some());
        assert!(m["profitFactor"].is_null() && m["winRatePct"].is_null() && m["avgHoldHours"].is_null());
        assert!(m["feesPaidUsd"].as_f64().unwrap() > 0.0);
        assert!(m["buyHoldReturnPct"].as_f64().is_some());
        assert!(m["rebalanceCount"].as_u64().unwrap() > 0);
        let curve = body["equityCurve"].as_array().unwrap();
        assert_eq!(curve.len(), (days as usize) - ROTATION_WARMUP_DAYS);
        for point in curve {
            assert_eq!(point["ts"].as_i64().unwrap() % crate::feeds::DAY_MS, 0);
            assert!(point["v4EquityUsd"].as_f64().is_some());
            assert!(point["buyHoldEquityUsd"].as_f64().is_some());
            assert!(point["drawdownPct"].as_f64().is_some());
        }
        let yearly = body["yearlyReturns"].as_array().unwrap();
        assert!(!yearly.is_empty());
        assert!(yearly.iter().all(|y| y["year"].is_string() && y["returnPct"].as_f64().is_some()));
        assert!(body["trades"].as_array().unwrap().iter().all(|t| t["symbol"].is_string() && t["side"].is_string()));
        assert!(!body["rebalances"].as_array().unwrap().is_empty());
        assert!(body["alerts"].is_array(), "payload rotation phải có alerts (V4.2 chỉ cảnh báo PORTFOLIO_DD_LIMIT)");
        assert_eq!(body["config"]["cryptoMaxSlots"], 1);
        assert_eq!(body["config"]["techMaxSlots"], 3);
        assert_eq!(body["config"]["rebalanceDays"], 14);
        assert!((body["config"]["portfolioTargetVol"].as_f64().unwrap() - 0.28).abs() < 1e-12);
        assert!((body["config"]["minWeightDelta"].as_f64().unwrap() - 0.05).abs() < 1e-12);
        assert!((body["config"]["ddBrakeK"].as_f64().unwrap() - 3.0).abs() < 1e-12);
        assert!((body["config"]["ddBrakeFloor"].as_f64().unwrap() - 0.40).abs() < 1e-12);
        assert!((body["config"]["breadthFullThreshold"].as_f64().unwrap() - 0.50).abs() < 1e-12);
        assert!((body["config"]["breadthFloor"].as_f64().unwrap() - 0.40).abs() < 1e-12);
        assert_eq!(body["config"]["maxPortfolioDd"], 0.25);
        assert_eq!(body["config"]["ddHaltBudgetFrac"], 0.8);

        // Lịch sử quá ngắn ⇒ warmupReady=false + note, metrics về 0 thay vì panic.
        let short = vec![RotationSeries {
            symbol: "BTC-USDT".to_string(),
            candles: vec![
                CandleBar { ts_ms: start, open: 1.0, high: 1.0, low: 1.0, close: 1.0, volume: 1.0 },
                CandleBar { ts_ms: start + crate::feeds::DAY_MS, open: 1.0, high: 1.0, low: 1.0, close: 1.0, volume: 1.0 },
            ],
        }];
        let short_result = run_rotation_backtest(&short, &RotationBacktestConfig::default());
        let short_matrix = align_daily_series(&short);
        let short_body = build_rotation_backtest_response(
            &short_result,
            &short_matrix,
            &plan,
            &["BTC-USDT".to_string()],
            2,
            true,
            BTreeSet::new(),
            Vec::new(),
        );
        assert_eq!(short_body["warmupReady"], false);
        assert_eq!(short_body["degraded"], true);
        assert_eq!(short_body["equityCurve"].as_array().unwrap().len(), 0);
        assert!(short_body["notes"].as_array().unwrap().iter().any(|n| n.as_str().unwrap().contains("warmup")));
    }

    /// Mock feed 1D: OKX `1Dutc` (newest → oldest, phân trang `after`) + Yahoo chart (ngày làm việc).
    /// Trả về `(base_url, request_log, join_handle, first_day_ms, last_day_ms)`.
    fn spawn_rotation_mock_feeds(
        days: i64,
    ) -> (
        String,
        Arc<std::sync::Mutex<Vec<String>>>,
        std::thread::JoinHandle<()>,
        i64,
        i64,
    ) {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        let day_ms = crate::feeds::DAY_MS;
        let system_now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let last_day = crate::feeds::utc_day_start_ms(system_now_ms) - day_ms;
        let first_day = last_day - (days - 1) * day_ms;

        let symbol_index = |raw: &str| -> Option<usize> {
            match raw {
                "BTC-USDT" => Some(0),
                "ETH-USDT" => Some(1),
                "SOL-USDT" => Some(2),
                "NVDA" => Some(3),
                "GOOGL" => Some(4),
                "AAPL" => Some(5),
                "MSFT" => Some(6),
                "META" => Some(7),
                "AMZN" => Some(8),
                "AMD" => Some(9),
                "TSLA" => Some(10),
                _ => None,
            }
        };
        let price = |idx: usize, i: i64| -> f64 {
            let p0 = [100.0, 80.0, 50.0, 120.0, 90.0, 200.0, 60.0, 30.0, 250.0, 70.0, 40.0][idx];
            let drift = 0.0015 - 0.0001 * idx as f64;
            let osc = 0.03 * ((i as f64) * 0.7 + idx as f64).sin() + 0.015 * ((i as f64) * 0.23).cos();
            p0 * (1.0 + drift).powf(i as f64) * (1.0 + osc)
        };
        let query = |target: &str, key: &str| -> Option<String> {
            target
                .split('?')
                .nth(1)?
                .split('&')
                .find(|kv| kv.starts_with(&format!("{key}=")))
                .and_then(|kv| kv.split_once('='))
                .map(|(_, v)| v.to_string())
        };

        let handle = std::thread::spawn(move || {
            loop {
                let Ok((mut stream, _)) = listener.accept() else { break };
                let mut raw = Vec::new();
                let mut buf = [0u8; 4_096];
                let head = loop {
                    match stream.read(&mut buf) {
                        Ok(0) => break String::new(),
                        Ok(n) => {
                            raw.extend_from_slice(&buf[..n]);
                            let text = String::from_utf8_lossy(&raw).to_string();
                            if text.contains("\r\n\r\n") || raw.len() > 16_384 {
                                break text;
                            }
                        }
                        Err(_) => break String::new(),
                    }
                };
                let target = head
                    .lines()
                    .next()
                    .unwrap_or("")
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .to_string();
                log.lock().unwrap().push(head.clone());

                let (status, body) = if target.starts_with("/__stop") {
                    let resp = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
                    let _ = stream.write_all(resp.as_bytes());
                    break;
                } else if target.starts_with("/api/v5/market/candles")
                    || target.starts_with("/api/v5/market/history-candles")
                {
                    let inst = query(&target, "instId").unwrap_or_default();
                    let after = query(&target, "after").and_then(|v| v.parse::<i64>().ok());
                    let limit = query(&target, "limit")
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(300)
                        .min(300);
                    let rows: Vec<Value> = match symbol_index(&inst) {
                        Some(idx) => {
                            let mut rows: Vec<Value> = (0..days)
                                .rev()
                                .map(|i| {
                                    let ts = first_day + i * day_ms;
                                    let px = price(idx, i);
                                    json!([
                                        ts.to_string(), format!("{px:.6}"), format!("{:.6}", px * 1.01),
                                        format!("{:.6}", px * 0.99), format!("{px:.6}"), "100", "0", "0", "1"
                                    ])
                                })
                                .filter(|row| {
                                    let ts = row[0].as_str().unwrap().parse::<i64>().unwrap();
                                    after.is_none_or(|a| ts < a)
                                })
                                .collect();
                            rows.truncate(limit);
                            rows
                        }
                        None => Vec::new(),
                    };
                    ("200 OK", json!({"code": "0", "msg": "", "data": rows}).to_string())
                } else if let Some(rest) = target.strip_prefix("/v8/finance/chart/") {
                    let ticker = rest.split('?').next().unwrap_or("").to_string();
                    let period1 = query(&target, "period1").and_then(|v| v.parse::<i64>().ok());
                    let (mut ts, mut open, mut high, mut low, mut close, mut volume) =
                        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
                    if let Some(idx) = symbol_index(&ticker) {
                        for i in 0..days {
                            let day = first_day + i * day_ms;
                            if !crate::feeds::is_us_equity_market_day(day) {
                                continue;
                            }
                            if period1.is_some_and(|p1| day / 1_000 < p1) {
                                continue;
                            }
                            let px = price(idx, i);
                            ts.push((day / 1_000 + 52_200).to_string());
                            open.push(json!(px));
                            high.push(json!(px * 1.01));
                            low.push(json!(px * 0.99));
                            close.push(json!(px));
                            volume.push(json!(1_000.0));
                        }
                    }
                    if ts.is_empty() {
                        (
                            "200 OK",
                            json!({"chart": {"result": null, "error": {"code": "Not Found", "description": "No data found, symbol may be delisted"}}}).to_string(),
                        )
                    } else {
                        (
                            "200 OK",
                            json!({"chart": {"result": [{"meta": {"symbol": ticker}, "timestamp": ts,
                                "indicators": {"quote": [{"open": open, "high": high, "low": low, "close": close, "volume": volume}]}}],
                                "error": null}}).to_string(),
                        )
                    }
                } else {
                    ("404 Not Found", json!({"error": "unknown"}).to_string())
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        (
            addr.to_string(),
            requests,
            handle,
            first_day,
            last_day,
        )
    }

    #[tokio::test]
    async fn rotation_backtest_endpoint_loads_okx_and_yahoo_daily_with_cache_and_auth() {
        use std::io::Write;

        let dir = std::env::temp_dir().join(format!("ath-v4-rotation-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(dir.join("data"));

        let days = 420i64;
        let (addr, requests, srv, first_day, last_day) = spawn_rotation_mock_feeds(days);

        let env_text = format!(
            "MODE=PAPER\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=tok-rotation\r\nDATA_DIR={}\r\nHALT_FILE={}\r\nOKX_API_BASE=http://{addr}\r\nKRAKEN_API_BASE=http://{addr}\r\nYAHOO_API_BASE=http://{addr}\r\n",
            dir.join("data").display(),
            dir.join("data").join("HALT").display()
        );
        let mut state = state_with_env(&env_text);
        let env_map = state.env.clone();
        state.feeds = Arc::new(crate::feeds::Feeds::from_env_map(&env_map).unwrap());

        // RĂNG: mọi route mới phải 401 khi thiếu token (không được rò dữ liệu feed/cache).
        for (method, path, body) in [
            ("GET", "/api/v4/portfolio/presets", None),
            ("POST", "/api/v4/portfolio/evaluate-basket", Some(json!({"pairs": ["NVDA"]}))),
            ("POST", "/api/v4/backtest", Some(json!({"preset": "CRYPTO_TECH_CORE", "allocationMode": "rotation"}))),
        ] {
            let mut builder = HttpRequest::builder().method(method).uri(path);
            let req_body = if let Some(v) = body {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(v.to_string())
            } else {
                Body::empty()
            };
            let resp = router(state.clone())
                .oneshot(builder.body(req_body).unwrap())
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{method} {path} must 401 without token");
        }

        // GET presets qua HTTP.
        let (st_presets, presets) = authed_req(
            router(state.clone()),
            "GET",
            "/api/v4/portfolio/presets",
            "tok-rotation",
            None,
        )
        .await;
        assert_eq!(st_presets, StatusCode::OK);
        assert_eq!(presets["default"], "CRYPTO_TECH_CORE");
        assert_eq!(presets["presets"].as_array().unwrap().len(), 3);

        // POST evaluate-basket qua HTTP: 3 Crypto + 8 Tech ⇒ optimal.
        let (st_eval, eval) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/portfolio/evaluate-basket",
            "tok-rotation",
            Some(json!({"pairs": [
                "BTC-USDT", "ETH-USDT", "SOL-USDT", "NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA"
            ]})),
        )
        .await;
        assert_eq!(st_eval, StatusCode::OK);
        assert_eq!(eval["score"], "optimal");
        assert_eq!(eval["counts"]["total"], 11);
        assert_eq!(eval["suggestedConfig"]["cryptoMaxSlots"], 1);

        // Từ chối symbol rỗng / preset lạ / preset chưa hỗ trợ — KHÔNG chạm mạng.
        let before = requests.lock().unwrap().len();
        let (st_bad, bad) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"allocationMode": "rotation", "pairs": ["BTC-USDT", "  "]})),
        )
        .await;
        assert_eq!(st_bad, StatusCode::BAD_REQUEST);
        assert_eq!(bad["error"], "invalid_pair");
        let (st_preset, preset_err) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"preset": "NOPE"})),
        )
        .await;
        assert_eq!(st_preset, StatusCode::BAD_REQUEST);
        assert_eq!(preset_err["error"], "invalid_preset");
        // Donchian 4H chỉ nhận Crypto: mã Tech bị từ chối 400 trước khi gọi feed.
        let (st_donchian_tech, donchian_tech_err) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"preset": "CRYPTO_4H_TREND_ONLY", "pairs": ["BTC-USDT", "NVDA"]})),
        )
        .await;
        assert_eq!(st_donchian_tech, StatusCode::BAD_REQUEST);
        assert_eq!(donchian_tech_err["error"], "invalid_pair");
        // Chiến lược cũ qua profile/strategyPreset ⇒ 400 strategy_retired, không chạm mạng.
        for retired in [
            "V4_AUTO",
            "V4_TREND_RIDER",
            "TREND_UP",
            "TREND_ONLY",
            "RANGE_MR",
            "HYBRID",
            "GRID",
            "V2",
            "V3",
        ] {
            for body in [
                json!({"pair": "SOL-USDT", "profile": retired}),
                json!({"pair": "SOL-USDT", "strategyPreset": retired}),
                json!({"pair": "SOL-USDT", "strategy_preset": retired}),
            ] {
                let (st_ret, ret) = authed_req(
                    router(state.clone()),
                    "POST",
                    "/api/v4/backtest",
                    "tok-rotation",
                    Some(body),
                )
                .await;
                assert_eq!(st_ret, StatusCode::BAD_REQUEST, "retired={retired}");
                assert_eq!(ret["error"], "strategy_retired");
                assert_eq!(ret["message"], STRATEGY_RETIRED_MESSAGE);
            }
        }
        assert_eq!(requests.lock().unwrap().len(), before, "request bị từ chối không được gọi feed");

        // Rotation 1D: preset CRYPTO_TECH_CORE, 11 mã (3 OKX + 8 Yahoo), giới hạn 3 kết nối + stagger.
        let (st_bt, bt) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"preset": "CRYPTO_TECH_CORE", "allocationMode": "rotation", "bars": days})),
        )
        .await;
        assert_eq!(st_bt, StatusCode::OK, "{bt}");
        assert_eq!(bt["mode"], "rotation");
        assert_eq!(bt["timeframe"], "1D");
        assert_eq!(bt["preset"], "CRYPTO_TECH_CORE");
        assert_eq!(bt["allocationMode"], "rotation");
        assert_eq!(bt["strategyPreset"], "ROTATION_1D");
        assert_eq!(bt["pairs"].as_array().unwrap().len(), 11);
        assert_eq!(bt["symbols"].as_array().unwrap().len(), 11);
        assert_eq!(bt["warmupRequired"], ROTATION_WARMUP_DAYS);
        assert_eq!(bt["warmupReady"], true);
        assert_eq!(bt["bars"], days);
        assert_eq!(bt["degraded"], false);
        let sources: Vec<&str> = bt["sources"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
        assert!(sources.contains(&"okx") && sources.contains(&"yahoo"), "sources={sources:?}");
        assert_eq!(bt["metrics"]["initialUsd"], 1_000.0);
        assert!(bt["metrics"]["finalUsd"].as_f64().is_some());
        assert!(bt["metrics"]["aprPct"].as_f64().is_some());
        assert!(bt["metrics"]["sharpe"].as_f64().is_some());
        assert!(bt["metrics"]["maxDdPct"].as_f64().unwrap() < 100.0);
        assert_eq!(bt["equityCurve"].as_array().unwrap().len(), (days as usize) - ROTATION_WARMUP_DAYS);
        assert!(!bt["yearlyReturns"].as_array().unwrap().is_empty());
        assert!(!bt["rebalances"].as_array().unwrap().is_empty());
        assert_eq!(bt["config"]["topK"], 3);
        assert_eq!(bt["config"]["cryptoMaxSlots"], 1);
        assert_eq!(bt["config"]["techMaxSlots"], 3);
        // Preset CRYPTO_TECH_CORE không truyền params ⇒ config echo đúng defaults V4.2.
        assert_eq!(bt["config"]["rebalanceDays"], 14);
        assert!((bt["config"]["portfolioTargetVol"].as_f64().unwrap() - 0.28).abs() < 1e-12);
        assert!((bt["config"]["minWeightDelta"].as_f64().unwrap() - 0.05).abs() < 1e-12);
        assert!((bt["config"]["ddBrakeK"].as_f64().unwrap() - 3.0).abs() < 1e-12);
        assert!((bt["config"]["ddBrakeFloor"].as_f64().unwrap() - 0.40).abs() < 1e-12);
        assert!((bt["config"]["breadthFullThreshold"].as_f64().unwrap() - 0.50).abs() < 1e-12);
        assert!((bt["config"]["breadthFloor"].as_f64().unwrap() - 0.40).abs() < 1e-12);
        assert!((bt["config"]["maxPortfolioDd"].as_f64().unwrap() - 0.25).abs() < 1e-12);
        assert!((bt["config"]["ddHaltBudgetFrac"].as_f64().unwrap() - 0.8).abs() < 1e-12);
        assert!(bt["alerts"].is_array());
        assert!(!bt.to_string().to_ascii_uppercase().contains("GLD"));

        // 3 Crypto × 3 trang OKX (300 + 100 + 20, history-candles giới hạn 100/trang) + 8 Yahoo × 1 request.
        {
            let log = requests.lock().unwrap();
            let okx = log.iter().filter(|r| r.contains("/api/v5/market/")).count();
            let yahoo = log.iter().filter(|r| r.contains("/v8/finance/chart/")).count();
            assert_eq!(okx, 9, "OKX requests");
            assert_eq!(yahoo, 8, "Yahoo requests");
            assert!(log.iter().all(|r| r.to_ascii_lowercase().contains("user-agent:")));
            assert!(log
                .iter()
                .filter(|r| r.contains("/v8/finance/chart/"))
                .all(|r| r.contains("range=5y&interval=1d")));
            assert!(log
                .iter()
                .filter(|r| r.contains("history-candles"))
                .all(|r| r.contains("limit=100&after=")));
        }

        // Cache SQLite đã được ghi (roundtrip) và lần gọi sau là warm: 0 HTTP call thêm.
        {
            let conn = db::open_file(&state.db_path()).unwrap();
            assert_eq!(db::count_daily_candles_cache(&conn, "BTC-USDT").unwrap(), days as usize);
            let nvda_days = (0..days)
                .filter(|i| crate::feeds::is_us_equity_market_day(first_day + i * crate::feeds::DAY_MS))
                .count();
            assert_eq!(db::count_daily_candles_cache(&conn, "NVDA").unwrap(), nvda_days);
            let tail = db::load_daily_candles_cache(&conn, "BTC-USDT", 1).unwrap();
            assert_eq!(tail[0].ts, last_day);
        }
        let requests_after_first = requests.lock().unwrap().len();
        let (st_warm, warm) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"preset": "CRYPTO_TECH_CORE", "allocationMode": "rotation", "bars": days})),
        )
        .await;
        assert_eq!(st_warm, StatusCode::OK, "{warm}");
        assert_eq!(warm["degraded"], false);
        assert_eq!(warm["sources"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect::<Vec<_>>(), vec!["sqlite_cache"]);
        assert_eq!(requests.lock().unwrap().len(), requests_after_first, "warm call must not hit the network");

        // Request không truyền profile/strategyPreset/allocationMode: single pair Crypto mặc định rotation 1D.
        let requests_before_single = requests.lock().unwrap().len();
        let (st_single, single) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"pair": "BTC-USDT", "bars": days})),
        )
        .await;
        assert_eq!(st_single, StatusCode::OK, "{single}");
        assert_eq!(single["mode"], "rotation");
        assert_eq!(single["timeframe"], "1D");
        assert_eq!(single["strategyPreset"], "ROTATION_1D");
        assert_eq!(single["allocationMode"], "rotation");
        assert_eq!(single["pairs"], json!(["BTC-USDT"]));
        assert!(single["metrics"]["finalUsd"].as_f64().is_some());
        assert_eq!(
            requests.lock().unwrap().len(),
            requests_before_single,
            "single-pair rotation warm cache must not hit the network"
        );

        // Preset CRYPTO_4H_TREND_ONLY chạy thật backtester DONCHIAN_4H (nến 4H OKX, Crypto EW).
        let (st_don, don) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"preset": "CRYPTO_4H_TREND_ONLY", "strategyPreset": "DONCHIAN_4H", "bars": 200})),
        )
        .await;
        assert_eq!(st_don, StatusCode::OK, "{don}");
        assert_eq!(don["mode"], "rotation");
        assert_eq!(don["timeframe"], "4H");
        assert_eq!(don["preset"], "CRYPTO_4H_TREND_ONLY");
        assert_eq!(don["allocationMode"], "equal_weight");
        assert_eq!(don["strategyPreset"], "DONCHIAN_4H");
        assert_eq!(don["pairs"].as_array().unwrap().len(), 3);
        assert_eq!(don["warmupRequired"], DONCHIAN_WARMUP_BARS);
        assert_eq!(don["warmupReady"], true);
        assert!(don["equityCurve"].as_array().unwrap().len() > 0);
        assert_eq!(don["config"]["costBpsPerSide"], 10.0);

        if let Ok(mut stream) = std::net::TcpStream::connect(addr) {
            let _ = stream.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        let _ = srv.join();
        let _ = std::fs::remove_dir_all(&dir);
    }
}

```
