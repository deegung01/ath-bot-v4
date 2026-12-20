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
