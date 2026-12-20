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
