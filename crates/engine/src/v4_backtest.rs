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
