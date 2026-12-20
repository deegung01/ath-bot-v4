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
