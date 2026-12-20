//! V4 Multi-Pair Cross-Sectional Rotation & Volatility-Parity Portfolio Engine.
//!
//! Pure `f64`, zero external crates, O(N log N) per tick (N <= ~20 pairs):
//! - Cross-Sectional Relative Strength `RS = 0.25*(r14 + r30 + r63 + r126)` (legacy fallback
//!   `0.2*r7d + 0.3*r14d + 0.5*r30d` when `ret_63d == 0.0 && ret_126d == 0.0`).
//! - Mandatory Cash Shield eligibility: `close_1d > ema50_1d`, `rs > min_rs_threshold`,
//!   feed not stale, and `ann_vol_20d > 0`.
//! - Sector caps (default `Crypto=1`, `Tech=3`, `Other=1`), hysteresis buffer (`top_k + buffer_k`),
//!   inverse-volatility parity weights capped at `max_pair_weight`, portfolio vol-targeting
//!   (`portfolio_target_vol = 0.28`), smooth drawdown brake (`dd_brake_start = 15%`,
//!   `k = 3.0`, floor `0.40`), and adaptive `breadth_scale` (`breadth_full_threshold = 0.50`,
//!   `breadth_floor = 0.40`). `max_portfolio_dd = 25%` only emits a `PORTFOLIO_DD_LIMIT` alert;
//!   it never halts or forces cash.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub use crate::v4_basket::{classify_asset_sector, AssetSector};
use crate::v4_regime::V4Regime;

/// Default sector slot caps used when a key is missing from `PortfolioConfig::sector_caps`.
pub fn default_sector_cap(sector: AssetSector) -> usize {
    match sector {
        AssetSector::Crypto => 1,
        AssetSector::Tech => 3,
        AssetSector::Other => 1,
    }
}

/// Default sector cap map: `Crypto => 1`, `Tech => 3`, `Other => 1`.
pub fn default_sector_caps() -> BTreeMap<AssetSector, usize> {
    let mut caps = BTreeMap::new();
    caps.insert(AssetSector::Crypto, default_sector_cap(AssetSector::Crypto));
    caps.insert(AssetSector::Tech, default_sector_cap(AssetSector::Tech));
    caps.insert(AssetSector::Other, default_sector_cap(AssetSector::Other));
    caps
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PairSnapshot {
    pub pair: String,
    pub network: String,
    /// Legacy fields kept for backward-compatible serialization/callers.
    pub r7d: f64,
    pub r14d: f64,
    pub r30d: f64,
    pub annualized_vol: f64,
    pub regime: V4Regime,
    pub regime_prob: f64,
    pub is_open: bool,
    pub current_notional_usd: f64,
    /// New multi-asset rotation fields.
    pub sector: AssetSector,
    pub close_1d: f64,
    pub ema50_1d: f64,
    pub ret_7d: f64,
    pub ret_14d: f64,
    pub ret_30d: f64,
    /// V4.2 4-timeframe momentum fields (serde default 0.0 keeps legacy payloads compatible).
    pub ret_63d: f64,
    pub ret_126d: f64,
    pub ann_vol_20d: f64,
    pub is_stale: bool,
}

impl Default for PairSnapshot {
    fn default() -> Self {
        Self {
            pair: String::new(),
            network: String::new(),
            r7d: 0.0,
            r14d: 0.0,
            r30d: 0.0,
            annualized_vol: 0.0,
            regime: V4Regime::TrendUp,
            regime_prob: 0.0,
            is_open: false,
            current_notional_usd: 0.0,
            sector: AssetSector::Other,
            close_1d: 0.0,
            ema50_1d: 0.0,
            ret_7d: 0.0,
            ret_14d: 0.0,
            ret_30d: 0.0,
            ret_63d: 0.0,
            ret_126d: 0.0,
            ann_vol_20d: 0.0,
            is_stale: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PortfolioConfig {
    pub top_k: usize,
    pub buffer_k: usize,
    pub rebalance_days: usize,
    pub min_rs_threshold: f64,
    pub max_pair_weight: f64,
    pub max_total_exposure: f64,
    pub portfolio_target_vol: f64,
    pub dd_brake_start: f64,
    pub dd_brake_k: f64,
    pub dd_brake_floor: f64,
    pub max_portfolio_dd: f64,
    /// V4.2 adaptive breadth scaling: breadth >= threshold ⇒ scale 1.0; below it scales down to
    /// `breadth_floor`.
    pub breadth_full_threshold: f64,
    pub breadth_floor: f64,
    /// V4.2 rebalance deadband: only rebalance a positive target weight when
    /// `|target - current| > min_weight_delta` (zero-target exits always execute).
    pub min_weight_delta: f64,
    /// Trường tương thích ngược (echo cấu hình API). V4.2 đã xóa hẳn tác động của
    /// `dd_budget_scale`; trường này không còn tham gia scale exposure.
    pub dd_halt_budget_frac: f64,
    pub sector_caps: BTreeMap<AssetSector, usize>,
}

impl Default for PortfolioConfig {
    fn default() -> Self {
        Self {
            top_k: 3,
            buffer_k: 2,
            rebalance_days: 14,
            min_rs_threshold: 0.0,
            max_pair_weight: 0.40,
            max_total_exposure: 0.95,
            portfolio_target_vol: 0.28,
            dd_brake_start: 0.15,
            dd_brake_k: 3.0,
            dd_brake_floor: 0.40,
            max_portfolio_dd: 0.25,
            breadth_full_threshold: 0.50,
            breadth_floor: 0.40,
            min_weight_delta: 0.05,
            dd_halt_budget_frac: 0.8,
            sector_caps: default_sector_caps(),
        }
    }
}

impl PortfolioConfig {
    /// Sector slot cap; missing key falls back to the built-in default (Crypto=1, Tech=3, Other=1).
    pub fn sector_cap(&self, sector: AssetSector) -> usize {
        self.sector_caps
            .get(&sector)
            .copied()
            .unwrap_or_else(|| default_sector_cap(sector))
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
    /// Volatility-target scaling factor in `[0.25, 1.0]`.
    #[serde(default)]
    pub vol_scale: f64,
    /// Drawdown-brake scaling factor in `[dd_brake_floor, 1.0]`.
    #[serde(default)]
    pub dd_scale: f64,
    /// Adaptive breadth scaling factor in `[breadth_floor, 1.0]`.
    #[serde(default)]
    pub breadth_scale: f64,
    /// Legacy field kept for backward-compatible serialization. V4.2 always sets this to `1.0`
    /// (the former `dd_budget_scale` penalty is removed).
    #[serde(default)]
    pub dd_budget_scale: f64,
    /// Residual USDC/USDT weight (`1 - total_target_exposure`).
    #[serde(default)]
    pub cash_weight: f64,
    /// Operational alerts such as `"PORTFOLIO_DD_LIMIT"`.
    #[serde(default)]
    pub alerts: Vec<String>,
}

fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

fn cfg_finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

/// Legacy-compatible entrypoint (no realized portfolio volatility supplied → `vol_scale = 1.0`).
pub fn compute_rotation_plan(
    snapshots: &[PairSnapshot],
    portfolio_equity: f64,
    portfolio_peak_equity: f64,
    cfg: &PortfolioConfig,
) -> PortfolioAllocationPlan {
    compute_rotation_plan_with_vol::<Option<f64>>(
        snapshots,
        portfolio_equity,
        portfolio_peak_equity,
        None,
        cfg,
    )
}

/// Full rotation plan with realized 20-day annualized portfolio volatility for vol-targeting.
///
/// `realized_portfolio_vol_20d` accepts either `f64` or `Option<f64>` (a non-finite / non-positive
/// value or `None` falls back to `vol_scale = 1.0`).
pub fn compute_rotation_plan_with_vol<V>(
    snapshots: &[PairSnapshot],
    portfolio_equity: f64,
    portfolio_peak_equity: f64,
    realized_portfolio_vol_20d: V,
    cfg: &PortfolioConfig,
) -> PortfolioAllocationPlan
where
    V: Into<Option<f64>>,
{
    let eq = finite_or(portfolio_equity, 0.0).max(0.0);
    let peak = finite_or(portfolio_peak_equity, eq).max(eq);
    let portfolio_dd = if peak > 0.0 {
        ((peak - eq) / peak).clamp(0.0, 1.0)
    } else {
        0.0
    };
    // V4.2: KHÔNG halt cứng về cash. `max_portfolio_dd` chỉ phát cảnh báo `PORTFOLIO_DD_LIMIT`;
    // exposure được thích nghi mượt bằng vol_scale × dd_scale × breadth_scale.
    let portfolio_dd_halted = false;
    let max_portfolio_dd = cfg_finite_or(cfg.max_portfolio_dd, 0.25).clamp(0.0, 1.0);
    let min_rs_threshold = cfg_finite_or(cfg.min_rs_threshold, 0.0);

    struct Scored<'a> {
        snap: &'a PairSnapshot,
        rs: f64,
        vol: f64,
        sector: AssetSector,
        eligible: bool,
        ineligible_reason: &'static str,
    }

    let mut items: Vec<Scored<'_>> = snapshots
        .iter()
        .map(|s| {
            // New fields win; fall back to legacy r7d/r14d/r30d only when all new fields are zero
            // and legacy fields carry data.
            let new_zero = s.ret_7d == 0.0 && s.ret_14d == 0.0 && s.ret_30d == 0.0;
            let legacy_nonzero = s.r7d != 0.0 || s.r14d != 0.0 || s.r30d != 0.0;
            let (r7, r14, r30) = if new_zero && legacy_nonzero {
                (
                    finite_or(s.r7d, 0.0),
                    finite_or(s.r14d, 0.0),
                    finite_or(s.r30d, 0.0),
                )
            } else {
                (
                    finite_or(s.ret_7d, 0.0),
                    finite_or(s.ret_14d, 0.0),
                    finite_or(s.ret_30d, 0.0),
                )
            };
            // V4.2 4-timeframe equally weighted RS; fall back to the legacy formula only when
            // legacy callers do not supply ret_63d / ret_126d.
            let r63 = finite_or(s.ret_63d, 0.0);
            let r126 = finite_or(s.ret_126d, 0.0);
            let rs = if s.ret_63d == 0.0 && s.ret_126d == 0.0 {
                0.2 * r7 + 0.3 * r14 + 0.5 * r30
            } else {
                0.25 * (r14 + r30 + r63 + r126)
            };

            let vol_new = finite_or(s.ann_vol_20d, 0.0);
            let vol_legacy = finite_or(s.annualized_vol, 0.0);
            let ann_vol = if vol_new > 0.0 {
                vol_new
            } else if vol_legacy > 0.0 {
                vol_legacy
            } else {
                0.0
            };

            let close = finite_or(s.close_1d, 0.0);
            let ema = finite_or(s.ema50_1d, 0.0);
            let trend_ok = close.is_finite() && ema.is_finite() && ema > 0.0 && close > ema;
            let vol_ok = ann_vol.is_finite() && ann_vol > 0.0;
            let rs_ok = rs.is_finite() && rs > min_rs_threshold;
            let not_stale = !s.is_stale;

            let (eligible, ineligible_reason) = if s.is_stale {
                (false, "STALE_DATA")
            } else if !trend_ok {
                (false, "CASH_SHIELD_BELOW_EMA50")
            } else if !vol_ok {
                (false, "INVALID_VOLATILITY")
            } else if !rs_ok {
                (false, "BELOW_RS_THRESHOLD")
            } else if not_stale {
                (true, "")
            } else {
                (false, "STALE_DATA")
            };

            let sector = s.sector;
            Scored {
                snap: s,
                rs,
                vol: ann_vol,
                sector,
                eligible,
                ineligible_reason,
            }
        })
        .collect();

    // Sort descending by RS; ties broken deterministically by pair name.
    items.sort_by(|a, b| {
        b.rs
            .partial_cmp(&a.rs)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.snap.pair.cmp(&b.snap.pair))
    });

    let max_keep_rank = cfg.top_k.saturating_add(cfg.buffer_k);
    let mut selected_flags = vec![false; items.len()];
    let mut reasons = vec![String::new(); items.len()];
    for (idx, item) in items.iter().enumerate() {
        if !item.eligible {
            reasons[idx] = item.ineligible_reason.to_string();
        }
    }
    let mut sector_used: BTreeMap<AssetSector, usize> = BTreeMap::new();
    let mut selected_count = 0usize;

    // Pass 1: keep existing positions within hysteresis buffer, respecting sector caps.
    for (idx, item) in items.iter().enumerate() {
        let rank = idx + 1;
        if !item.eligible || !item.snap.is_open {
            continue;
        }
        if rank > max_keep_rank || selected_count >= cfg.top_k {
            continue;
        }
        let cap = cfg.sector_cap(item.sector);
        let used = sector_used.get(&item.sector).copied().unwrap_or(0);
        if used >= cap {
            continue;
        }
        selected_flags[idx] = true;
        selected_count += 1;
        *sector_used.entry(item.sector).or_insert(0) += 1;
        reasons[idx] = "KEEP_HYSTERESIS_BUFFER".to_string();
    }

    // Pass 2: fill remaining top-K slots by RS subject to sector caps.
    for (idx, item) in items.iter().enumerate() {
        if selected_flags[idx] || !item.eligible {
            continue;
        }
        if selected_count >= cfg.top_k {
            reasons[idx] = "OUT_OF_TOP_K".to_string();
            continue;
        }
        let cap = cfg.sector_cap(item.sector);
        let used = sector_used.get(&item.sector).copied().unwrap_or(0);
        if used >= cap {
            reasons[idx] = "SECTOR_CAP_REACHED".to_string();
            continue;
        }
        selected_flags[idx] = true;
        selected_count += 1;
        *sector_used.entry(item.sector).or_insert(0) += 1;
        reasons[idx] = "SELECTED_TOP_K".to_string();
    }

    // Inverse-volatility parity weights across selected pairs:
    // normalize 1/max(vol, 0.08) to sum 1, then cap each at max_pair_weight.
    let mut raw_weights = vec![0.0; items.len()];
    let mut inv_vol_sum = 0.0;
    for (idx, item) in items.iter().enumerate() {
        if selected_flags[idx] {
            let vol = item.vol.max(0.08);
            let inv = 1.0 / vol;
            raw_weights[idx] = inv;
            inv_vol_sum += inv;
        }
    }

    let max_w = cfg_finite_or(cfg.max_pair_weight, 0.40).clamp(0.0, 1.0);
    let max_tot = cfg_finite_or(cfg.max_total_exposure, 0.95).clamp(0.0, 1.0);
    let target_vol = {
        let v = cfg_finite_or(cfg.portfolio_target_vol, 0.28);
        if v > 0.0 {
            v
        } else {
            0.28
        }
    };
    let vol_scale = match realized_portfolio_vol_20d.into() {
        Some(v) if v.is_finite() && v > 0.0 => (target_vol / v).clamp(0.30, 1.0),
        _ => 1.0,
    };
    let dd_brake_start = cfg_finite_or(cfg.dd_brake_start, 0.15).clamp(0.0, 1.0);
    let dd_brake_k = cfg_finite_or(cfg.dd_brake_k, 3.0).max(0.0);
    let dd_brake_floor = cfg_finite_or(cfg.dd_brake_floor, 0.40).clamp(0.0, 1.0);
    let dd_scale = if portfolio_dd <= dd_brake_start {
        1.0
    } else {
        (1.0 - dd_brake_k * (portfolio_dd - dd_brake_start)).max(dd_brake_floor)
    };
    let dd_scale = dd_scale.clamp(dd_brake_floor.min(1.0), 1.0);

    // V4.2 adaptive breadth scaling: market-wide participation of eligible assets.
    let total_assets = items.len().max(1) as f64;
    let eligible_count = items.iter().filter(|it| it.eligible).count() as f64;
    let breadth = eligible_count / total_assets;
    let breadth_full_threshold = cfg_finite_or(cfg.breadth_full_threshold, 0.50);
    let breadth_floor = cfg_finite_or(cfg.breadth_floor, 0.40).clamp(0.0, 1.0);
    let breadth_scale = (breadth / breadth_full_threshold.max(1e-6))
        .clamp(breadth_floor, 1.0);

    // V4.2: single exposure formula — NO dd_budget_scale coefficient.
    let total_scale = max_tot.min(vol_scale * dd_scale * breadth_scale);
    let dd_budget_scale = 1.0;

    let mut weights = vec![0.0; items.len()];
    if inv_vol_sum > 0.0 {
        for (idx, w_raw) in raw_weights.iter().enumerate() {
            if selected_flags[idx] {
                let base_w = (*w_raw / inv_vol_sum).min(max_w);
                weights[idx] = base_w * total_scale;
            }
        }
    }

    let total_target_exposure: f64 = weights.iter().sum();
    let cash_weight = (1.0 - total_target_exposure).clamp(0.0, 1.0);
    let mut alerts = Vec::new();
    if portfolio_dd >= max_portfolio_dd {
        // Cảnh báo hiển thị Dashboard; KHÔNG halt, KHÔNG zero target weights.
        alerts.push("PORTFOLIO_DD_LIMIT".to_string());
    }

    let allocations = items
        .iter()
        .enumerate()
        .map(|(idx, item)| {
            let w = weights[idx];
            let target_notional_usd = eq * w;
            PairAllocation {
                pair: item.snap.pair.clone(),
                network: item.snap.network.clone(),
                rank: idx + 1,
                score: if item.rs.is_finite() { item.rs } else { 0.0 },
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
        vol_scale,
        dd_scale,
        breadth_scale,
        dd_budget_scale,
        cash_weight,
        alerts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(
        pair: &str,
        r7: f64,
        r14: f64,
        r30: f64,
        vol: f64,
        regime: V4Regime,
        open: bool,
    ) -> PairSnapshot {
        let sector = classify_asset_sector(pair);
        let (close_1d, ema50_1d) = match regime {
            V4Regime::BearShield | V4Regime::VolExpansion => (80.0, 100.0),
            _ => (120.0, 100.0),
        };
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
            sector,
            close_1d,
            ema50_1d,
            ret_7d: r7,
            ret_14d: r14,
            ret_30d: r30,
            ret_63d: 0.0,
            ret_126d: 0.0,
            ann_vol_20d: vol,
            is_stale: false,
        }
    }

    fn snap_eligible(
        pair: &str,
        r7: f64,
        r14: f64,
        r30: f64,
        vol: f64,
        open: bool,
    ) -> PairSnapshot {
        snap(pair, r7, r14, r30, vol, V4Regime::TrendUp, open)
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
        // This legacy test checks ranking/inverse-vol capping with 3 selected crypto pairs:
        // raise the crypto sector cap explicitly to isolate the weight logic.
        let mut cfg = PortfolioConfig::default();
        cfg.sector_caps.insert(AssetSector::Crypto, 3);
        let plan = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &cfg);
        assert!(!plan.portfolio_dd_halted);
        assert!(plan.total_target_exposure <= 0.95 + 1e-9);
        let selected: Vec<_> = plan.allocations.iter().filter(|a| a.selected).collect();
        assert_eq!(selected.len(), 3);
        for a in &plan.allocations {
            assert!(
                a.target_weight <= 0.40 + 1e-9,
                "pair {} exceeded 40% cap: {}",
                a.pair,
                a.target_weight
            );
        }
        let link = plan.allocations.iter().find(|a| a.pair == "LINK-USDT").unwrap();
        assert!(!link.eligible);
        assert_eq!(link.target_weight, 0.0);
        assert_eq!(link.reason, "CASH_SHIELD_BELOW_EMA50");
        // Stablecoin remainder is tracked explicitly.
        assert!((plan.cash_weight - (1.0 - plan.total_target_exposure)).abs() < 1e-12);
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
    fn portfolio_dd_limit_emits_alert_without_halting_or_zeroing_weights() {
        let snaps = vec![
            snap("BTC-USDT", 0.08, 0.10, 0.15, 0.25, V4Regime::TrendUp, false),
            snap("ETH-USDT", 0.05, 0.06, 0.09, 0.35, V4Regime::TrendUp, false),
        ];
        // New default max_portfolio_dd = 25%: DD 26% emits an alert but V4.2 never halts.
        let plan = compute_rotation_plan(&snaps, 740.0, 1_000.0, &PortfolioConfig::default());
        assert!(!plan.portfolio_dd_halted, "V4.2 must never hard-halt the portfolio");
        assert!(plan.alerts.iter().any(|a| a == "PORTFOLIO_DD_LIMIT"));
        assert!(plan.total_target_exposure > 0.0, "DD limit must not force 100% cash");
        assert!(plan.allocations.iter().any(|a| a.selected && a.target_weight > 0.0));
        assert!(plan.allocations.iter().all(|a| a.reason != "PORTFOLIO_DD_LIMIT"));
        assert!((plan.dd_budget_scale - 1.0).abs() < 1e-12, "dd_budget_scale must be inert (1.0)");
        assert!(plan.allocations.iter().any(|a| a.target_notional_usd > 0.0));

        // Below 25% DD: no alert.
        let calm = compute_rotation_plan(&snaps, 800.0, 1_000.0, &PortfolioConfig::default());
        assert!(!calm.portfolio_dd_halted);
        assert!(!calm.alerts.iter().any(|a| a == "PORTFOLIO_DD_LIMIT"));
    }

    #[test]
    fn test_sector_caps_enforced() {
        // 3 Crypto top RS, but default crypto_max_slots = 1; remaining slots go to eligible Tech.
        let snaps = vec![
            snap_eligible("SOL-USDT", 0.12, 0.20, 0.35, 0.70, false),
            snap_eligible("BTC-USDT", 0.08, 0.12, 0.18, 0.30, false),
            snap_eligible("ETH-USDT", 0.06, 0.10, 0.14, 0.45, false),
            snap_eligible("NVDA", 0.03, 0.05, 0.08, 0.35, false),
            snap_eligible("MSFT", 0.02, 0.04, 0.06, 0.22, false),
            snap_eligible("AAPL", 0.01, 0.03, 0.05, 0.25, false),
        ];
        let plan = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &PortfolioConfig::default());
        let selected: Vec<_> = plan.allocations.iter().filter(|a| a.selected).collect();
        assert_eq!(selected.len(), 3, "plan must fill all top_k slots");
        let crypto_selected = selected
            .iter()
            .filter(|a| classify_asset_sector(&a.pair) == AssetSector::Crypto)
            .count();
        let tech_selected = selected
            .iter()
            .filter(|a| classify_asset_sector(&a.pair) == AssetSector::Tech)
            .count();
        assert_eq!(crypto_selected, 1, "crypto sector cap must allow at most 1");
        assert_eq!(tech_selected, 2, "remaining slots must be filled by eligible Tech");
        let sol = plan.allocations.iter().find(|a| a.pair == "SOL-USDT").unwrap();
        assert!(sol.selected, "highest-RS crypto must win the single crypto slot");
        for pair in ["BTC-USDT", "ETH-USDT"] {
            let a = plan.allocations.iter().find(|a| a.pair == pair).unwrap();
            assert!(!a.selected);
            assert!(a.eligible, "eligible but blocked by sector cap");
            assert_eq!(a.reason, "SECTOR_CAP_REACHED");
        }
    }

    #[test]
    fn test_cash_shield_all_cash() {
        let pairs = [
            "BTC-USDT", "ETH-USDT", "SOL-USDT", "NVDA", "GOOGL", "AAPL", "MSFT", "META",
            "AMZN", "AMD", "TSLA",
        ];
        let snaps: Vec<PairSnapshot> = pairs
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let mut s = snap_eligible(p, 0.05, 0.08, 0.12, 0.35, false);
                if i == 0 {
                    // Above EMA50 and positive RS but stale feed -> ineligible.
                    s.is_stale = true;
                    s.close_1d = 130.0;
                } else if i < 6 {
                    // Positive RS but below EMA50 -> Cash Shield.
                    s.close_1d = 90.0;
                    s.ema50_1d = 100.0;
                } else {
                    // Above EMA50 but negative RS -> min_rs_threshold filter.
                    s.ret_7d = -0.05;
                    s.ret_14d = -0.08;
                    s.ret_30d = -0.10;
                    s.r7d = -0.05;
                    s.r14d = -0.08;
                    s.r30d = -0.10;
                }
                s
            })
            .collect();
        let plan = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &PortfolioConfig::default());
        assert_eq!(plan.allocations.iter().filter(|a| a.selected).count(), 0);
        assert_eq!(plan.total_target_exposure, 0.0);
        assert!((plan.cash_weight - 1.0).abs() < 1e-12);
        assert!(plan.allocations.iter().all(|a| a.target_weight == 0.0 && a.target_notional_usd == 0.0));
        assert_eq!(
            plan.allocations.iter().find(|a| a.pair == "BTC-USDT").unwrap().reason,
            "STALE_DATA"
        );
    }

    #[test]
    fn test_hysteresis_buffer_reduces_churn() {
        // Four eligible Tech names (tech cap = 3). Held pair drops to rank 4 (<= top_k + buffer).
        let snaps = vec![
            snap_eligible("NVDA", 0.10, 0.15, 0.25, 0.35, false),
            snap_eligible("MSFT", 0.08, 0.12, 0.20, 0.25, false),
            snap_eligible("AAPL", 0.06, 0.10, 0.16, 0.28, false),
            snap_eligible("GOOGL", 0.04, 0.07, 0.11, 0.30, true),
        ];
        let plan = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &PortfolioConfig::default());
        let held = plan.allocations.iter().find(|a| a.pair == "GOOGL").unwrap();
        assert_eq!(held.rank, 4);
        assert!(held.selected, "rank-4 open position inside top_k+buffer must be kept");
        assert_eq!(held.reason, "KEEP_HYSTERESIS_BUFFER");
        assert_eq!(plan.allocations.iter().filter(|a| a.selected).count(), 3);

        // Without the open flag, rank 4 is not selected (same portfolio rebalances to top-3).
        let mut snaps_no_open = snaps.clone();
        for s in &mut snaps_no_open {
            s.is_open = false;
        }
        let plan2 = compute_rotation_plan(&snaps_no_open, 1_000.0, 1_000.0, &PortfolioConfig::default());
        let googl2 = plan2.allocations.iter().find(|a| a.pair == "GOOGL").unwrap();
        assert!(!googl2.selected);
    }

    #[test]
    fn test_dd_brake_scaling() {
        let snaps = vec![
            snap_eligible("NVDA", 0.10, 0.15, 0.25, 0.35, false),
            snap_eligible("MSFT", 0.08, 0.12, 0.20, 0.25, false),
        ];
        // current_dd = 0.20 => dd_scale = 1 - 3*(0.20 - 0.15) = 0.85 (k = 3.0).
        let plan = compute_rotation_plan(&snaps, 800.0, 1_000.0, &PortfolioConfig::default());
        assert!((plan.portfolio_dd - 0.20).abs() < 1e-12);
        assert!((plan.dd_scale - 0.85).abs() < 1e-12, "dd_scale={}", plan.dd_scale);
        assert!(!plan.portfolio_dd_halted);

        // At dd <= dd_brake_start, dd_scale = 1.0.
        let plan_ok = compute_rotation_plan(&snaps, 860.0, 1_000.0, &PortfolioConfig::default());
        assert!((plan_ok.portfolio_dd - 0.14).abs() < 1e-12);
        assert!((plan_ok.dd_scale - 1.0).abs() < 1e-12);

        // Deep drawdown never goes below dd_brake_floor = 0.40, and never halts to cash.
        let plan_deep = compute_rotation_plan(&snaps, 500.0, 1_000.0, &PortfolioConfig::default());
        assert!((plan_deep.portfolio_dd - 0.50).abs() < 1e-12);
        assert!((plan_deep.dd_scale - 0.40).abs() < 1e-12, "dd_scale={}", plan_deep.dd_scale);
        assert!(plan_deep.dd_scale >= 0.40 - 1e-12);
        assert!(!plan_deep.portfolio_dd_halted);
        assert!(plan_deep.total_target_exposure > 0.0);
    }

    #[test]
    fn vol_target_scales_exposure_and_respects_bounds() {
        let snaps = vec![
            snap_eligible("NVDA", 0.10, 0.15, 0.25, 0.35, false),
            snap_eligible("MSFT", 0.08, 0.12, 0.20, 0.25, false),
        ];
        // σ_port = 0.44 => vol_scale = 0.28 / 0.44 = 0.63636...
        let plan = compute_rotation_plan_with_vol(&snaps, 1_000.0, 1_000.0, Some(0.44), &PortfolioConfig::default());
        assert!((plan.vol_scale - 0.28 / 0.44).abs() < 1e-12, "vol_scale={}", plan.vol_scale);
        let base = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &PortfolioConfig::default());
        // Base uses total_scale = min(0.95, 1.0*1.0*1.0) = 0.95; with vol_scale applied it scales.
        let unscaled_sum = base.total_target_exposure / 0.95;
        assert!((plan.total_target_exposure - unscaled_sum * (0.28 / 0.44)).abs() < 1e-9);

        // Very high realized vol clamps vol_scale at 0.30; f64 arg also accepted.
        let plan_hi = compute_rotation_plan_with_vol(&snaps, 1_000.0, 1_000.0, 10.0, &PortfolioConfig::default());
        assert!((plan_hi.vol_scale - 0.30).abs() < 1e-12);

        // Very low realized vol caps vol_scale at 1.0 (never leveraged).
        let plan_lo = compute_rotation_plan_with_vol(&snaps, 1_000.0, 1_000.0, Some(0.01), &PortfolioConfig::default());
        assert!((plan_lo.vol_scale - 1.0).abs() < 1e-12);
    }

    #[test]
    fn breadth_scale_tracks_eligible_participation_and_clamps_to_floor() {
        // 5 assets, only 1 eligible => breadth = 0.20 => 0.20/0.50 = 0.40 floor.
        let weak = vec![
            snap_eligible("BTC-USDT", 0.05, 0.08, 0.12, 0.30, false),
            snap("ETH-USDT", -0.05, -0.08, -0.12, 0.30, V4Regime::BearShield, false),
            snap("SOL-USDT", -0.04, -0.06, -0.10, 0.50, V4Regime::BearShield, false),
            snap("NVDA", -0.03, -0.05, -0.09, 0.35, V4Regime::BearShield, false),
            snap("MSFT", -0.02, -0.04, -0.07, 0.25, V4Regime::BearShield, false),
        ];
        let plan_weak = compute_rotation_plan(&weak, 1_000.0, 1_000.0, &PortfolioConfig::default());
        assert!((plan_weak.breadth_scale - 0.40).abs() < 1e-12, "breadth_scale={}", plan_weak.breadth_scale);

        // 5 assets, 2 eligible => breadth = 0.40 => 0.40/0.50 = 0.80.
        let mut mid = weak.clone();
        mid[1] = snap_eligible("ETH-USDT", 0.04, 0.06, 0.09, 0.35, false);
        let plan_mid = compute_rotation_plan(&mid, 1_000.0, 1_000.0, &PortfolioConfig::default());
        assert!((plan_mid.breadth_scale - 0.80).abs() < 1e-12, "breadth_scale={}", plan_mid.breadth_scale);

        // 4 assets, 2 eligible => breadth = 0.50 => scale 1.0.
        let healthy = vec![
            snap_eligible("BTC-USDT", 0.05, 0.08, 0.12, 0.30, false),
            snap_eligible("NVDA", 0.06, 0.09, 0.14, 0.35, false),
            snap("ETH-USDT", -0.05, -0.08, -0.12, 0.30, V4Regime::BearShield, false),
            snap("MSFT", -0.04, -0.06, -0.10, 0.25, V4Regime::BearShield, false),
        ];
        let plan_healthy = compute_rotation_plan(&healthy, 1_000.0, 1_000.0, &PortfolioConfig::default());
        assert!((plan_healthy.breadth_scale - 1.0).abs() < 1e-12);

        // Exposure uses max_tot.min(vol_scale * dd_scale * breadth_scale): with max_pair_weight
        // lifted so weights fill the exposure budget, healthy = 0.95, mid = 0.80, weak = 0.40.
        let mut cfg = PortfolioConfig::default();
        cfg.max_pair_weight = 1.0;
        let plan_healthy_cfg = compute_rotation_plan(&healthy, 1_000.0, 1_000.0, &cfg);
        assert!((plan_healthy_cfg.total_target_exposure - 0.95).abs() < 1e-9);
        let plan_mid_cfg = compute_rotation_plan(&mid, 1_000.0, 1_000.0, &cfg);
        assert!((plan_mid_cfg.total_target_exposure - 0.80).abs() < 1e-9);
        let plan_weak_cfg = compute_rotation_plan(&weak, 1_000.0, 1_000.0, &cfg);
        assert!((plan_weak_cfg.total_target_exposure - 0.40).abs() < 1e-9);
    }

    #[test]
    fn rs_uses_four_timeframes_and_legacy_fallback() {
        // 4-timeframe RS = 0.25*(r14+r30+r63+r126).
        let mut a = snap_eligible("NVDA", 0.0, 0.10, 0.20, 0.30, false);
        a.ret_63d = 0.30;
        a.ret_126d = 0.40;
        let mut b = snap_eligible("MSFT", 0.0, 0.05, 0.10, 0.25, false);
        b.ret_63d = 0.15;
        b.ret_126d = 0.20;
        let plan = compute_rotation_plan(&[a, b], 1_000.0, 1_000.0, &PortfolioConfig::default());
        let nvda = plan.allocations.iter().find(|x| x.pair == "NVDA").unwrap();
        assert!((nvda.relative_strength - 0.25 * (0.10 + 0.20 + 0.30 + 0.40)).abs() < 1e-12);
        assert_eq!(nvda.rank, 1);

        // Legacy fallback when ret_63d == 0 && ret_126d == 0: 0.2*r7 + 0.3*r14 + 0.5*r30.
        let c = snap_eligible("NVDA", 0.10, 0.20, 0.30, 0.30, false);
        let plan_c = compute_rotation_plan(&[c], 1_000.0, 1_000.0, &PortfolioConfig::default());
        let nvda_c = &plan_c.allocations[0];
        assert!((nvda_c.relative_strength - (0.2 * 0.10 + 0.3 * 0.20 + 0.5 * 0.30)).abs() < 1e-12);
    }

    #[test]
    fn dd_limit_alerts_at_max_portfolio_dd_without_halting() {
        let snaps = vec![
            snap_eligible("NVDA", 0.10, 0.15, 0.25, 0.35, false),
            snap_eligible("MSFT", 0.08, 0.12, 0.20, 0.25, false),
        ];
        let cfg = PortfolioConfig::default();
        assert_eq!(cfg.rebalance_days, 14);
        assert!((cfg.portfolio_target_vol - 0.28).abs() < 1e-12);
        assert!((cfg.dd_brake_k - 3.0).abs() < 1e-12);
        assert!((cfg.dd_brake_floor - 0.40).abs() < 1e-12);
        assert!((cfg.breadth_full_threshold - 0.50).abs() < 1e-12);
        assert!((cfg.breadth_floor - 0.40).abs() < 1e-12);

        // dd = 0.20: dd_scale = 1 - 3*(0.20-0.15) = 0.85, no dd_budget_scale penalty.
        // breadth = 1.0 (2/2 eligible) => exposure = base * 0.85.
        let dd20 = compute_rotation_plan(&snaps, 800.0, 1_000.0, &cfg);
        assert!((dd20.dd_scale - 0.85).abs() < 1e-12);
        assert!((dd20.dd_budget_scale - 1.0).abs() < 1e-12);
        assert!(!dd20.portfolio_dd_halted);
        let base = compute_rotation_plan(&snaps, 1_000.0, 1_000.0, &cfg);
        // Per-pair cap applies before total_scale: base sum = 0.8 (2×0.40), scaled by 0.85/0.95.
        let expected = base.total_target_exposure / 0.95 * 0.85;
        assert!(
            (dd20.total_target_exposure - expected).abs() < 1e-9,
            "exposure {} vs expected {}",
            dd20.total_target_exposure,
            expected
        );

        // dd = 0.22 (< 25%): no alert, dd_scale = 1 - 3*(0.22-0.15) = 0.79.
        let dd22 = compute_rotation_plan(&snaps, 780.0, 1_000.0, &cfg);
        assert!(!dd22.portfolio_dd_halted);
        assert!((dd22.dd_scale - 0.79).abs() < 1e-12, "dd_scale={}", dd22.dd_scale);
        assert!(!dd22.alerts.iter().any(|a| a == "PORTFOLIO_DD_LIMIT"));

        // dd = 0.26 (>= 25%): alert emitted, portfolio still selected with positive weights.
        let mut open_snaps = snaps.clone();
        open_snaps[0].is_open = true;
        let alerted = compute_rotation_plan(&open_snaps, 740.0, 1_000.0, &cfg);
        assert!(!alerted.portfolio_dd_halted);
        assert!(alerted.alerts.iter().any(|a| a == "PORTFOLIO_DD_LIMIT"));
        assert!(alerted.total_target_exposure > 0.0);
        assert!(alerted.allocations.iter().any(|a| a.selected && a.target_weight > 0.0));
        assert!(alerted.allocations.iter().all(|a| a.target_weight > 0.0 || !a.eligible));

        // Custom tight max_portfolio_dd: alert triggers at max_portfolio_dd but never halts.
        let mut tight = PortfolioConfig::default();
        tight.max_portfolio_dd = 0.10;
        let tight_plan = compute_rotation_plan(&snaps, 890.0, 1_000.0, &tight);
        assert!(!tight_plan.portfolio_dd_halted);
        assert!(tight_plan.alerts.iter().any(|a| a == "PORTFOLIO_DD_LIMIT"));
        assert!(tight_plan.total_target_exposure > 0.0);
    }
}
