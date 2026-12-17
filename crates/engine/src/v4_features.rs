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
