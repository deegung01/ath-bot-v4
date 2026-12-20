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
