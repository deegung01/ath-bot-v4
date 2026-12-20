//! Data-only compatibility types for the retired V3 strategy.
//!
//! Phase 4 removed the V3 strategy engine (`v3_engine.rs`) and worker (`v3_worker.rs`).
//! Only the persisted `V3State` shape and legacy `.env` runtime settings remain so old SQLite /
//! Supabase rows and `.env` files keep loading without ever running V3 strategy logic.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum CapitalMode {
    Auto,
    Manual,
}

impl Default for CapitalMode {
    fn default() -> Self {
        Self::Auto
    }
}

impl CapitalMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "AUTO",
            Self::Manual => "MANUAL",
        }
    }
}

/// Runtime settings parsed from legacy `.env` keys (`V3_*`, `MAX_SLIPPAGE_BPS`,
/// `CIRCUIT_BREAKER_*`, `MAX_GAS_USD_PER_TX`). Retained for backward-compatible config
/// display/loading only — no V3 strategy execution consumes these values.
#[derive(Debug, Clone)]
pub struct LegacyRuntimeConfig {
    pub capital_mode: CapitalMode,
    pub order_size_pct: f64,
    pub hard_sl_bps: f64,
    pub trail_activate_bps: f64,
    pub trail_distance_bps: f64,
    pub max_slippage_bps: u32,
    pub max_consec_sl: u32,
    pub circuit_breaker_lock_h: u64,
    pub max_gas_usd_per_tx: f64,
}

impl Default for LegacyRuntimeConfig {
    fn default() -> Self {
        Self {
            capital_mode: CapitalMode::Auto,
            order_size_pct: 0.95,
            hard_sl_bps: 350.0,
            trail_activate_bps: 400.0,
            trail_distance_bps: 300.0,
            max_slippage_bps: 50,
            max_consec_sl: 2,
            circuit_breaker_lock_h: 72,
            max_gas_usd_per_tx: 0.025,
        }
    }
}

impl LegacyRuntimeConfig {
    /// Parse legacy runtime keys from `.env`, preserving defaults and clamping slippage <= 50 bps.
    pub fn from_env(map: &BTreeMap<String, String>) -> Self {
        let mut cfg = Self::default();
        let parse_f64 = |k: &str, default: f64| -> f64 {
            map.get(k)
                .and_then(|v| v.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .unwrap_or(default)
        };
        let parse_u64 = |k: &str, default: u64| -> u64 {
            map.get(k)
                .and_then(|v| v.trim().parse::<u64>().ok())
                .unwrap_or(default)
        };
        let parse_u32 = |k: &str, default: u32| -> u32 {
            map.get(k)
                .and_then(|v| v.trim().parse::<u32>().ok())
                .unwrap_or(default)
        };

        if let Some(cm) = map.get("V3_CAPITAL_MODE") {
            cfg.capital_mode = if cm.trim().eq_ignore_ascii_case("MANUAL") {
                CapitalMode::Manual
            } else {
                CapitalMode::Auto
            };
        }
        cfg.order_size_pct = parse_f64("V3_ORDER_SIZE_PCT", cfg.order_size_pct);
        cfg.hard_sl_bps = parse_f64("V3_HARD_SL_BPS", cfg.hard_sl_bps);
        cfg.trail_activate_bps = parse_f64("V3_TRAIL_ACTIVATE_BPS", cfg.trail_activate_bps);
        cfg.trail_distance_bps = parse_f64("V3_TRAIL_DISTANCE_BPS", cfg.trail_distance_bps);
        cfg.max_slippage_bps = parse_u32("MAX_SLIPPAGE_BPS", cfg.max_slippage_bps).min(50);
        cfg.max_consec_sl = parse_u32("CIRCUIT_BREAKER_SL_STREAK", cfg.max_consec_sl);
        cfg.circuit_breaker_lock_h = parse_u64("CIRCUIT_BREAKER_LOCK_H", cfg.circuit_breaker_lock_h);
        cfg.max_gas_usd_per_tx = parse_f64("MAX_GAS_USD_PER_TX", cfg.max_gas_usd_per_tx);
        cfg
    }
}

/// Legacy V3 persisted state shape (SQLite `v3_state`, Supabase `public.v3_state`, `/api/status`
/// `v3State`). Kept verbatim for backward compatibility; never drives trading decisions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct V3State {
    pub active: bool,
    pub entry_px: f64,
    pub peak_px: f64,
    pub hard_sl_px: f64,
    pub consec_sl: u32,
    pub locked_until_h: u64,
    pub cooldown_until_h: u64,
    #[serde(default)]
    pub last_bar_h: u64,
    #[serde(default)]
    pub equity_usd: f64,
    #[serde(default)]
    pub entry_notional_usd: f64,
    #[serde(default)]
    pub open_cycle_id: Option<String>,
    #[serde(default)]
    pub is_range_trade: bool,
    #[serde(default)]
    pub peak_equity_usd: f64,
}

impl V3State {
    /// Returns persisted `equity_usd` if finite and positive, else `default_equity`.
    pub fn effective_equity_usd(&self, default_equity: f64) -> f64 {
        if self.equity_usd.is_finite() && self.equity_usd > 0.0 {
            self.equity_usd
        } else {
            default_equity
        }
    }
}

/// Legacy adaptive position sizing by equity + defensive de-risking after a hard stop.
/// Retained only for `/api/config/summary` backward-compatible display.
pub fn adaptive_order_size_pct(equity_usd: f64, consec_sl: u32) -> f64 {
    let base = if equity_usd < 100.0 {
        0.90
    } else if equity_usd < 1_000.0 {
        0.75
    } else if equity_usd < 10_000.0 {
        0.60
    } else if equity_usd < 50_000.0 {
        0.40
    } else {
        0.25
    };
    if consec_sl >= 1 {
        base * 0.65
    } else {
        base
    }
}
