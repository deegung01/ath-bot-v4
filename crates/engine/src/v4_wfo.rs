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
