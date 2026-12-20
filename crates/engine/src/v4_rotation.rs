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
use crate::v4_portfolio::{PairSnapshot, PortfolioConfig};
use crate::v4_regime::V4Regime;

/// V4.2 plan builder (single source of truth) — re-exported here so live worker and backtest
/// import the exact same function from `engine::v4_rotation`.
pub use crate::v4_portfolio::compute_rotation_plan_with_vol;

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

/// UTC day index (days since 1970-01-01). Shared with the live worker to evaluate the biweekly
/// rebalance calendar `(utc_day_index - REBALANCE_ANCHOR_DAY) % rebalance_days == 0`.
pub fn utc_day_index(ts_ms: i64) -> i64 {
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

impl AlignedDailyMatrix {
    /// Position of `symbol` in [`Self::symbols`] (case-insensitive, trimmed).
    pub fn symbol_index(&self, symbol: &str) -> Option<usize> {
        let target = symbol.trim();
        if target.is_empty() {
            return None;
        }
        self.symbols
            .iter()
            .position(|s| s.eq_ignore_ascii_case(target))
    }

    /// Index of the last aligned UTC day, or `None` for an empty matrix.
    pub fn last_day_index(&self) -> Option<usize> {
        self.days_ms.len().checked_sub(1)
    }
}

/// Indicator snapshot for `symbol` on a specific aligned day. Returns `None` when the symbol/day is
/// out of range or the symbol has no close yet (before its first candle).
pub fn indicator_at_day(
    matrix: &AlignedDailyMatrix,
    indicators: &[Vec<DayIndicators>],
    symbol: &str,
    day_index: usize,
) -> Option<DayIndicators> {
    let s = matrix.symbol_index(symbol)?;
    matrix.closes.get(day_index)?.get(s)?.as_ref()?;
    indicators.get(s)?.get(day_index).copied()
}

/// Indicator snapshot at the last aligned day for each symbol, in [`AlignedDailyMatrix::symbols`]
/// order (parallel vector of `Option<DayIndicators>`; `None` when empty or symbol has no close).
pub fn latest_indicators(
    matrix: &AlignedDailyMatrix,
    indicators: &[Vec<DayIndicators>],
) -> Vec<Option<DayIndicators>> {
    let Some(last_day) = matrix.last_day_index() else {
        return vec![None; matrix.symbols.len()];
    };
    (0..matrix.symbols.len())
        .map(|s| {
            matrix.closes.get(last_day)?.get(s)?.as_ref()?;
            indicators.get(s)?.get(last_day).copied()
        })
        .collect()
}

/// Per-symbol, per-day causal indicator snapshot. Layout is `[symbol][day]`, aligned with
/// [`AlignedDailyMatrix::symbols`] and [`AlignedDailyMatrix::days_ms`]. Missing days carry
/// `DayIndicators::default()`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct DayIndicators {
    pub close: f64,
    pub ema50: f64,
    pub ret7: f64,
    pub ret14: f64,
    pub ret30: f64,
    pub ret63: f64,
    pub ret126: f64,
    pub vol20: f64,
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

/// Compute causal indicators for every symbol/day of an aligned matrix:
/// EMA50, `ret7/14/30/63/126` (graceful warmup from the first available close), and
/// `vol20` (20-day annualized log-return volatility, `sqrt(365)`).
///
/// Shared by the backtest and the live V4.2 worker (Single Source of Truth).
pub fn compute_indicators(matrix: &AlignedDailyMatrix) -> Vec<Vec<DayIndicators>> {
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

/// Annualized 20-day realized volatility from a sequence of daily equity returns
/// (`None` when fewer than 5 returns or variance is zero). Shared with the live worker so
/// `realized_port_vol_20d` matches the backtest.
pub fn realized_portfolio_vol_20d(returns: &[f64]) -> Option<f64> {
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
    fn public_indicator_helpers_return_latest_and_day_values() {
        let start = day_ms(2024, 1, 1);
        let days = 140usize;
        let series = vec![
            RotationSeries {
                symbol: "BTC-USDT".to_string(),
                candles: (0..days)
                    .map(|d| bar(start + d as i64 * DAY_MS, 100.0 * 1.01_f64.powi(d as i32)))
                    .collect(),
            },
            RotationSeries {
                symbol: "NVDA".to_string(),
                // Bắt đầu muộn 5 ngày: ngày 0 chưa có close. Dao động nhẹ để vol20 > 0.
                candles: (5..days)
                    .map(|d| {
                        bar(
                            start + d as i64 * DAY_MS,
                            50.0 * 1.005_f64.powi(d as i32)
                                * (1.0 + 0.01 * (d as f64 * 0.9).sin()),
                        )
                    })
                    .collect(),
            },
        ];
        let matrix = align_daily_series(&series);
        assert_eq!(matrix.symbol_index("btc-usdt"), Some(0));
        assert_eq!(matrix.symbol_index("NVDA"), Some(1));
        assert_eq!(matrix.symbol_index("missing"), None);
        assert_eq!(matrix.last_day_index(), Some(days - 1));

        let ind = compute_indicators(&matrix);
        let nvda_last = indicator_at_day(&matrix, &ind, "NVDA", days - 1).expect("NVDA last");
        assert_eq!(nvda_last, ind[1][days - 1]);
        assert!(nvda_last.close > 0.0 && nvda_last.ema50 > 0.0);
        assert!(nvda_last.ret126 > 0.0 && nvda_last.ret63 > 0.0 && nvda_last.vol20 > 0.0);

        let btc_day0 = indicator_at_day(&matrix, &ind, "BTC-USDT", 0).expect("BTC day 0");
        assert_eq!(btc_day0.close, 100.0);
        assert!(indicator_at_day(&matrix, &ind, "NVDA", 0).is_none());
        assert!(indicator_at_day(&matrix, &ind, "BTC-USDT", days).is_none());
        assert!(indicator_at_day(&matrix, &ind, "missing", 0).is_none());

        let latest = latest_indicators(&matrix, &ind);
        assert_eq!(latest, vec![Some(ind[0][days - 1]), Some(nvda_last)]);

        // Ma trận rỗng: helper trả rỗng/None, không panic.
        let empty = AlignedDailyMatrix::default();
        assert_eq!(empty.last_day_index(), None);
        assert!(latest_indicators(&empty, &[]).is_empty());
        assert!(indicator_at_day(&empty, &[], "BTC-USDT", 0).is_none());
    }

    #[test]
    fn public_realized_vol_helper_matches_contract() {
        assert_eq!(realized_portfolio_vol_20d(&[0.01, -0.01, 0.01]), None);
        assert_eq!(realized_portfolio_vol_20d(&[0.0; 20]), None);
        let mut returns = Vec::new();
        for _ in 0..10 {
            returns.push(0.01);
            returns.push(-0.01);
        }
        let vol = realized_portfolio_vol_20d(&returns).expect("vol");
        assert!(vol.is_finite() && vol > 0.0);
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
