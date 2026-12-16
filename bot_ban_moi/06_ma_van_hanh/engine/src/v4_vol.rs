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
