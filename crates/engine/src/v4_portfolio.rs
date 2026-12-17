//! V4 Multi-Pair Cross-Sectional Rotation & Volatility-Parity Portfolio Engine.
//!
//! Pure `f64`, zero external crates, O(N log N) per tick (N <= ~20 pairs):
//! - Cross-Sectional Relative Strength (`0.2 * r7d + 0.3 * r14d + 0.5 * r30d`, skip-1-bar).
//! - Regime-gated eligibility (`TrendUp` / `RangeMr`; Cash Shield in `BearShield` / `VolExpansion`).
//! - Inverse-volatility parity weights with single-pair cap (`<= 40%`), total exposure cap (`<= 95%`),
//!   hysteresis buffer (`top_k + buffer_k`), and portfolio-level drawdown halt (`>= 10%`).

use serde::{Deserialize, Serialize};

use crate::v4_regime::V4Regime;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairSnapshot {
    pub pair: String,
    pub network: String,
    pub r7d: f64,
    pub r14d: f64,
    pub r30d: f64,
    pub annualized_vol: f64,
    pub regime: V4Regime,
    pub regime_prob: f64,
    pub is_open: bool,
    pub current_notional_usd: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioConfig {
    pub top_k: usize,
    pub buffer_k: usize,
    pub max_pair_weight: f64,
    pub max_total_exposure: f64,
    pub max_portfolio_dd: f64,
}

impl Default for PortfolioConfig {
    fn default() -> Self {
        Self {
            top_k: 3,
            buffer_k: 2,
            max_pair_weight: 0.40,
            max_total_exposure: 0.95,
            max_portfolio_dd: 0.10,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairAllocation {
    pub pair: String,
    pub network: String,
    pub rank: usize,
    pub score: f64,
    pub relative_strength: f64,
    pub eligible: bool,
    pub selected: bool,
    pub target_weight: f64,
    pub target_notional_usd: f64,
    pub reason: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PortfolioAllocationPlan {
    pub portfolio_equity_usd: f64,
    pub portfolio_peak_equity_usd: f64,
    pub portfolio_dd: f64,
    pub portfolio_dd_halted: bool,
    pub total_target_exposure: f64,
    pub allocations: Vec<PairAllocation>,
}

fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

pub fn compute_rotation_plan(
    snapshots: &[PairSnapshot],
    portfolio_equity: f64,
    portfolio_peak_equity: f64,
    cfg: &PortfolioConfig,
) -> PortfolioAllocationPlan {
    let eq = finite_or(portfolio_equity, 0.0).max(0.0);
    let peak = finite_or(portfolio_peak_equity, eq).max(eq);
    let portfolio_dd = if peak > 0.0 {
        ((peak - eq) / peak).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let portfolio_dd_halted = portfolio_dd >= cfg.max_portfolio_dd;

    struct Scored<'a> {
        snap: &'a PairSnapshot,
        rs: f64,
        vol: f64,
        eligible: bool,
        score: f64,
    }

    let mut items: Vec<Scored<'_>> = snapshots
        .iter()
        .map(|s| {
            let r7 = finite_or(s.r7d, 0.0);
            let r14 = finite_or(s.r14d, 0.0);
            let r30 = finite_or(s.r30d, 0.0);
            let rs = 0.2 * r7 + 0.3 * r14 + 0.5 * r30;
            let vol = finite_or(s.annualized_vol, 0.20).max(0.10);
            let prob = finite_or(s.regime_prob, 0.0).clamp(0.0, 1.0);
            let eligible = matches!(s.regime, V4Regime::TrendUp | V4Regime::RangeMr);
            let score = if eligible {
                (rs / vol) * prob
            } else {
                f64::NEG_INFINITY
            };
            Scored {
                snap: s,
                rs,
                vol,
                eligible,
                score,
            }
        })
        .collect();

    // Sort descending by score; ineligible entries sink to bottom deterministically.
    items.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.snap.pair.cmp(&b.snap.pair))
    });

    let max_keep_rank = cfg.top_k.saturating_add(cfg.buffer_k);
    let mut selected_flags = vec![false; items.len()];
    let mut reasons = vec![String::new(); items.len()];
    let mut selected_count = 0usize;

    // Pass 1: Keep already-open positions inside hysteresis buffer (unless portfolio DD halted).
    for (idx, item) in items.iter().enumerate() {
        let rank = idx + 1;
        if !item.eligible {
            reasons[idx] = format!("CASH_SHIELD_{}", item.snap.regime.as_str());
            continue;
        }
        if item.snap.is_open && rank <= max_keep_rank && selected_count < cfg.top_k {
            selected_flags[idx] = true;
            selected_count += 1;
            reasons[idx] = if portfolio_dd_halted {
                "HOLD_OPEN_DD_HALT".to_string()
            } else {
                "KEEP_HYSTERESIS_BUFFER".to_string()
            };
        }
    }

    // Pass 2: Fill remaining top-K slots with highest-ranked eligible pairs (blocked if DD halted).
    for (idx, item) in items.iter().enumerate() {
        if selected_flags[idx] || !item.eligible {
            continue;
        }
        if portfolio_dd_halted {
            reasons[idx] = "PORTFOLIO_DD_HALT".to_string();
            continue;
        }
        if selected_count < cfg.top_k && item.rs > -0.05 {
            selected_flags[idx] = true;
            selected_count += 1;
            reasons[idx] = "SELECTED_TOP_K".to_string();
        } else if item.rs <= -0.05 {
            reasons[idx] = "NEGATIVE_MOMENTUM_FILTER".to_string();
        } else {
            reasons[idx] = "OUT_OF_TOP_K".to_string();
        }
    }

    // Inverse-volatility parity weights across selected pairs.
    let mut raw_weights = vec![0.0; items.len()];
    let mut inv_vol_sum = 0.0;
    for (idx, item) in items.iter().enumerate() {
        if selected_flags[idx] {
            let inv = 1.0 / item.vol;
            raw_weights[idx] = inv;
            inv_vol_sum += inv;
        }
    }

    let max_w = cfg.max_pair_weight.clamp(0.0, 1.0);
    let max_tot = cfg.max_total_exposure.clamp(0.0, 1.0);
    let mut weights = vec![0.0; items.len()];
    if inv_vol_sum > 0.0 {
        for (idx, w_raw) in raw_weights.iter().enumerate() {
            if selected_flags[idx] {
                weights[idx] = (*w_raw / inv_vol_sum).min(max_w);
            }
        }
        let sum_w: f64 = weights.iter().sum();
        if sum_w > max_tot && sum_w > 0.0 {
            let scale = max_tot / sum_w;
            for w in &mut weights {
                *w *= scale;
            }
        }
    }

    let total_target_exposure: f64 = weights.iter().sum();
    let allocations = items
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            let w = weights[idx];
            let target_notional_usd = if portfolio_dd_halted && !item.snap.is_open {
                0.0
            } else {
                eq * w
            };
            PairAllocation {
                pair: item.snap.pair.clone(),
                network: item.snap.network.clone(),
                rank: idx + 1,
                score: if item.score.is_finite() {
                    item.score
                } else {
                    0.0
                },
                relative_strength: item.rs,
                eligible: item.eligible,
                selected: selected_flags[idx],
                target_weight: w,
                target_notional_usd,
                reason: reasons[idx].clone(),
            }
        })
        .collect();

    PortfolioAllocationPlan {
        portfolio_equity_usd: eq,
        portfolio_peak_equity_usd: peak,
        portfolio_dd,
        portfolio_dd_halted,
        total_target_exposure,
        allocations,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(pair: &str, r7: f64, r14: f64, r30: f64, vol: f64, regime: V4Regime, open: bool) -> PairSnapshot {
        PairSnapshot {
            pair: pair.to_string(),
            network: "Arbitrum One".to_string(),
            r7d: r7,
            r14d: r14,
            r30d: r30,
            annualized_vol: vol,
            regime,
            regime_prob: 0.80,
            is_open: open,
            current_notional_usd: if open { 300.0 } else { 0.0 },
        }
    }

    #[test]
    fn rotation_ranks_and_caps_inverse_vol_parity() {
        let snaps = vec![
            snap("ETH-USDT", 0.05, 0.08, 0.12, 0.40, V4Regime::TrendUp, false),
            snap("BTC-USDT", 0.04, 0.07, 0.10, 0.25, V4Regime::TrendUp, false),
            snap("SOL-USDT", 0.09, 0.14, 0.22, 0.70, V4Regime::TrendUp, false),
            snap("ARB-USDT", 0.01, 0.02, 0.03, 0.50, V4Regime::RangeMr, false),
            snap("LINK-USDT", -0.05, -0.08, -0.10, 0.55, V4Regime::BearShield, false),
        ];
        let plan = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &PortfolioConfig::default());
        assert!(!plan.portfolio_dd_halted);
        assert!(plan.total_target_exposure <= 0.95 + 1e-9);
        let selected: Vec<_> = plan.allocations.iter().filter(|a| a.selected).collect();
        assert_eq!(selected.len(), 3);
        for a in &plan.allocations {
            assert!(a.target_weight <= 0.40 + 1e-9, "pair {} exceeded 40% cap: {}", a.pair, a.target_weight);
        }
        let link = plan.allocations.iter().find(|a| a.pair == "LINK-USDT").unwrap();
        assert!(!link.eligible);
        assert_eq!(link.target_weight, 0.0);
    }

    #[test]
    fn hysteresis_keeps_open_pair_within_buffer() {
        let snaps = vec![
            snap("BTC-USDT", 0.08, 0.10, 0.15, 0.25, V4Regime::TrendUp, false),
            snap("SOL-USDT", 0.07, 0.09, 0.14, 0.45, V4Regime::TrendUp, false),
            snap("ARB-USDT", 0.05, 0.06, 0.10, 0.40, V4Regime::TrendUp, false),
            snap("ETH-USDT", 0.04, 0.05, 0.08, 0.38, V4Regime::TrendUp, true), // rank 4 <= 3 + 2
        ];
        let plan = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &PortfolioConfig::default());
        let eth = plan.allocations.iter().find(|a| a.pair == "ETH-USDT").unwrap();
        assert!(eth.selected, "open ETH within buffer should stay selected");
        assert_eq!(eth.reason, "KEEP_HYSTERESIS_BUFFER");
    }

    #[test]
    fn portfolio_dd_halt_blocks_new_entries() {
        let snaps = vec![
            snap("BTC-USDT", 0.08, 0.10, 0.15, 0.25, V4Regime::TrendUp, false),
            snap("ETH-USDT", 0.05, 0.06, 0.09, 0.35, V4Regime::TrendUp, false),
        ];
        let plan = compute_rotation_plan(&snaps, 890.0, 1_000.0, &PortfolioConfig::default());
        assert!(plan.portfolio_dd_halted);
        assert_eq!(plan.total_target_exposure, 0.0);
        assert!(plan.allocations.iter().all(|a| !a.selected && a.target_notional_usd == 0.0));
    }
}
