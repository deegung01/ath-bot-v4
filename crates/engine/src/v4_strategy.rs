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
