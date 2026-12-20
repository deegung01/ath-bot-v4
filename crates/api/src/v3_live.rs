//! `GET /api/v3/signal` & `GET /api/v3/backtest` — route V3 legacy đã ngừng phục vụ công khai.
//!
//! Chiến lược V3 cũ đã bị xóa khỏi API; mọi request đã xác thực nhận 410 `strategy_retired`.
//! Signal/backtest canonical dùng `GET /api/v4/signal` và `POST /api/v4/backtest`.

use axum::extract::{Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use engine::chain::{resolve_rpc_endpoints, rpc_host_only};
use engine::v3_engine::{
    compute_v3_indicators, evaluate_v3_bar, run_v3_backtest, Candle1H, V3Action, V3Config,
    V3State, V3_WARMUP_CANDLES_1H,
};
use serde::Deserialize;
use serde_json::{json, Value};

use crate::app::{ok_json, require_token, AppState};
use crate::supabase::SupabaseConfig;

#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct BacktestQuery {
    pub bars: Option<String>,
    pub equity: Option<String>,
    #[serde(rename = "capitalMode")]
    pub capital_mode: Option<String>,
    pub pair: Option<String>,
    #[serde(rename = "strategyProfile")]
    pub strategy_profile: Option<String>,
}

fn rpc_hosts_sanitized(state: &AppState) -> Vec<String> {
    if let Some(ref fo) = state.failover {
        return fo
            .telemetry()
            .endpoints
            .into_iter()
            .map(|ep| ep.host)
            .filter(|h| !h.is_empty())
            .collect();
    }
    resolve_rpc_endpoints(&state.env)
        .into_iter()
        .map(|ep| rpc_host_only(&ep.url))
        .filter(|h| !h.is_empty())
        .collect()
}

pub async fn v3_signal_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(reject) = require_token(&state, &headers) {
        return reject;
    }
    crate::v4_live::strategy_retired_gone_response()
}

#[allow(dead_code)]
fn build_v3_signal(state: &AppState) -> Value {
    let overrides = state.runtime_v3.blocking_read().clone();
    let mut cfg = V3Config::from_env(&state.env);
    overrides.apply_to_v3_config(&mut cfg);
    let cloud_mode = std::env::var("CLOUD_MODE")
        .map(|v| v.trim().eq_ignore_ascii_case("true") || v.trim() == "1")
        .unwrap_or(false);

    let (mut v3_state, storage, storage_note): (V3State, &'static str, Option<String>) =
        if let Some(sb) = SupabaseConfig::from_env_map(&state.env) {
            match sb.fetch_v3_state() {
                Ok(Some(st)) => (st, "supabase", None),
                Ok(None) => (
                    V3State::default(),
                    "supabase",
                    Some("chưa có hàng v3_state trên Supabase".to_string()),
                ),
                Err(e) => (V3State::default(), "supabase", Some(e)),
            }
        } else {
            let db_path = state.db_path();
            if db_path.exists() {
                match crate::store::open_read_only(&db_path) {
                    Ok(conn) => match engine::db::load_v3_state(&conn) {
                        Ok(st) => (st, "sqlite", None),
                        Err(e) => (V3State::default(), "sqlite", Some(e.to_string())),
                    },
                    Err(e) => (V3State::default(), "sqlite", Some(e)),
                }
            } else {
                (
                    V3State::default(),
                    "sqlite",
                    Some("chưa có file SQLite".to_string()),
                )
            }
        };

    let mut feed_note: Option<String> = None;
    let candles_1h: Vec<Candle1H> = match state
        .feeds
        .consensus_candles_for_pair(&overrides.trading_pair, "1H", V3_WARMUP_CANDLES_1H, 100.0)
    {
        Ok(res) => res
            .candles
            .into_iter()
            .map(|c| Candle1H {
                hour_index: (c.ts_ms.max(0) as u64) / 3_600_000,
                open: c.open,
                high: c.high,
                low: c.low,
                close: c.close,
            })
            .collect(),
        Err(e) => {
            feed_note = Some(e);
            Vec::new()
        }
    };

    let candles_loaded = candles_1h.len();
    let warmup_ready = candles_loaded >= V3_WARMUP_CANDLES_1H;

    let (indicators_json, signal_json, armor_json) =
        if let (Some(ind), Some(&last_bar)) = (compute_v3_indicators(&candles_1h), candles_1h.last()) {
            let mut preview_state = v3_state.clone();
            let est_gas_usd = crate::v3_worker::estimate_l2_gas_usd(state, last_bar.close);
            let equity_usd = v3_state.effective_equity_usd(1_000.0);
            let action = evaluate_v3_bar(
                &cfg,
                &mut preview_state,
                last_bar,
                ind,
                equity_usd,
                est_gas_usd,
            );

            let (action_str, reason_str, notional_usd, hard_sl_px, max_slip, rem_lock) =
                match action {
                    V3Action::Buy {
                        notional_usd,
                        hard_sl_px,
                        max_slippage_bps,
                    } => (
                        "BUY",
                        "PULLBACK_GREEN_CONFIRMED",
                        Some(notional_usd),
                        Some(hard_sl_px),
                        max_slippage_bps,
                        0,
                    ),
                    V3Action::Exit {
                        reason,
                        max_slippage_bps,
                    } => {
                        let r = reason.as_str();
                        ("EXIT", r, None, None, max_slippage_bps, 0)
                    }
                    V3Action::HoldPosition => (
                        "HOLD",
                        "HOLDING_POSITION",
                        None,
                        Some(v3_state.hard_sl_px),
                        cfg.max_slippage_bps.min(50),
                        0,
                    ),
                    V3Action::WaitCashShield(reason) => (
                        "NO_TRADE",
                        reason,
                        None,
                        None,
                        cfg.max_slippage_bps.min(50),
                        0,
                    ),
                    V3Action::CircuitBreakerLocked { remaining_hours } => (
                        "LOCKED",
                        "CIRCUIT_BREAKER_LOCKED",
                        None,
                        None,
                        cfg.max_slippage_bps.min(50),
                        remaining_hours,
                    ),
                };

            let slope_bps = if ind.ema20d_prev24 > 0.0 {
                (ind.ema20d - ind.ema20d_prev24) / ind.ema20d_prev24 * 10_000.0
            } else {
                0.0
            };
            let dist_ema7_bps = if ind.ema7d > 0.0 {
                (last_bar.close - ind.ema7d) / ind.ema7d * 10_000.0
            } else {
                0.0
            };
            let dist_ema20_bps = if ind.ema20d > 0.0 {
                (last_bar.close - ind.ema20d) / ind.ema20d * 10_000.0
            } else {
                0.0
            };
            let macro_up = last_bar.close > ind.ema20d
                && ind.ema7d > ind.ema20d
                && ind.ema20d > ind.ema20d_prev24;
            let bear_blocked = ind.minus_di14 > 1.25 * ind.plus_di14;
            let locked_rem = v3_state.locked_until_h.saturating_sub(last_bar.hour_index);
            let drawdown_pct = if preview_state.peak_equity_usd > 0.0 {
                ((preview_state.peak_equity_usd - equity_usd) / preview_state.peak_equity_usd * 100.0)
                    .max(0.0)
            } else {
                0.0
            };

            v3_state = preview_state;

            (
                json!({
                    "ema7d": ind.ema7d,
                    "ema20d": ind.ema20d,
                    "ema20dPrev24": ind.ema20d_prev24,
                    "ema20dSlopeBps": slope_bps,
                    "plusDi14": ind.plus_di14,
                    "minusDi14": ind.minus_di14,
                    "atr14Pct": ind.atr14_pct,
                    "closePx": last_bar.close,
                    "distEma7Bps": dist_ema7_bps,
                    "distEma20Bps": dist_ema20_bps,
                }),
                json!({
                    "action": action_str,
                    "reason": reason_str,
                    "notionalUsd": notional_usd,
                    "hardSlPx": hard_sl_px,
                    "maxSlippageBps": max_slip,
                    "remainingLockHours": rem_lock,
                }),
                json!({
                    "circuitBreakerOk": locked_rem == 0,
                    "consecSl": v3_state.consec_sl,
                    "maxConsecSl": cfg.max_consec_sl,
                    "lockedRemainingH": locked_rem,
                    "gasGuardOk": est_gas_usd <= cfg.max_gas_usd_per_tx,
                    "estGasUsd": est_gas_usd,
                    "maxGasUsd": cfg.max_gas_usd_per_tx,
                    "macroCashShieldUp": macro_up,
                    "bearImpulseBlocked": bear_blocked,
                    "pullbackReady": last_bar.low <= ind.ema7d * 1.006 && last_bar.close > last_bar.open,
                    "volatilityStormShield": ind.atr14_pct > 3.0,
                    "drawdownPct": drawdown_pct,
                    "peakEquityUsd": v3_state.peak_equity_usd,
                }),
            )
        } else {
            (
                Value::Null,
                json!({
                    "action": "NO_TRADE",
                    "reason": "WARMUP_INSUFFICIENT_505",
                    "notionalUsd": Value::Null,
                    "hardSlPx": Value::Null,
                    "maxSlippageBps": cfg.max_slippage_bps.min(50),
                    "remainingLockHours": 0,
                }),
                json!({
                    "circuitBreakerOk": true,
                    "consecSl": v3_state.consec_sl,
                    "maxConsecSl": cfg.max_consec_sl,
                    "lockedRemainingH": 0,
                    "gasGuardOk": true,
                    "estGasUsd": 0.008,
                    "maxGasUsd": cfg.max_gas_usd_per_tx,
                    "macroCashShieldUp": false,
                    "bearImpulseBlocked": false,
                    "pullbackReady": false,
                }),
            )
        };

    let notes: Vec<String> = [storage_note, feed_note].into_iter().flatten().collect();
    let eff_eq = v3_state.effective_equity_usd(1_000.0);
    let capital_mode_str = match cfg.capital_mode {
        engine::v3_engine::CapitalMode::Auto => "AUTO",
        engine::v3_engine::CapitalMode::Manual => "MANUAL",
    };
    let eff_size_pct = match cfg.capital_mode {
        engine::v3_engine::CapitalMode::Auto => {
            engine::v3_engine::adaptive_order_size_pct(eff_eq, v3_state.consec_sl) * 100.0
        }
        engine::v3_engine::CapitalMode::Manual => cfg.order_size_pct.clamp(0.05, 0.95) * 100.0,
    };
    let strategy_profile_str = cfg.strategy_profile.as_str();
    json!({
        "strategyVersion": "V3",
        "tradingPair": overrides.trading_pair,
        "strategyProfile": strategy_profile_str,
        "capitalMode": capital_mode_str,
        "capitalTier": engine::v3_engine::adaptive_capital_tier_label(eff_eq),
        "effectiveOrderSizePct": (eff_size_pct * 10.0).round() / 10.0,
        "storage": storage,
        "cloudMode": cloud_mode,
        "candlesLoaded": candles_loaded,
        "warmupRequired": V3_WARMUP_CANDLES_1H,
        "warmupReady": warmup_ready,
        "signal": signal_json,
        "indicators": indicators_json,
        "armor": armor_json,
        "state": v3_state,
        "rpcEndpoints": rpc_hosts_sanitized(state),
        "notes": notes,
    })
}

/// `GET /api/v3/backtest` — route V3 legacy đã ngừng phục vụ công khai (410 `strategy_retired`).
pub async fn v3_backtest_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(_query): Query<BacktestQuery>,
) -> Response {
    if let Some(reject) = require_token(&state, &headers) {
        return reject;
    }
    crate::v4_live::strategy_retired_gone_response()
}

#[allow(dead_code)]
pub fn build_v3_backtest(
    state: &AppState,
    bars: usize,
    equity: f64,
    capital_mode_override: Option<engine::v3_engine::CapitalMode>,
    pair_override: Option<String>,
    strategy_profile_override: Option<engine::v3_engine::StrategyProfile>,
) -> Value {
    let overrides = state.runtime_v3.blocking_read().clone();
    let mut cfg = V3Config::from_env(&state.env);
    overrides.apply_to_v3_config(&mut cfg);
    if let Some(mode) = capital_mode_override {
        cfg.capital_mode = mode;
    }
    if let Some(profile) = strategy_profile_override {
        cfg.strategy_profile = profile;
    }
    let pair = pair_override.unwrap_or(overrides.trading_pair);
    let cap_bps = state
        .env_f64("MAX_FEED_QUOTE_DEVIATION_BPS")
        .unwrap_or(100.0);

    let (candles_1h, sources, degraded, feed_note): (
        Vec<Candle1H>,
        Vec<&'static str>,
        bool,
        Option<String>,
    ) = match state.feeds.consensus_candles_for_pair(&pair, "1H", bars, cap_bps) {
        Ok(res) => {
            let mut mapped: Vec<Candle1H> = res
                .candles
                .into_iter()
                .map(|c| Candle1H {
                    hour_index: (c.ts_ms.max(0) as u64) / 3_600_000,
                    open: c.open,
                    high: c.high,
                    low: c.low,
                    close: c.close,
                })
                .collect();
            mapped.sort_by_key(|c| c.hour_index);
            mapped.dedup_by_key(|c| c.hour_index);
            (mapped, res.sources, res.degraded, None)
        }
        Err(err) => (Vec::new(), Vec::new(), true, Some(format!("feed: {err}"))),
    };

    let mut result = run_v3_backtest(&cfg, &candles_1h, equity, 0.008, 5.0);
    if let Some(note) = feed_note {
        result.notes.push(note);
    }
    let capital_mode_str = match cfg.capital_mode {
        engine::v3_engine::CapitalMode::Auto => "AUTO",
        engine::v3_engine::CapitalMode::Manual => "MANUAL",
    };

    let strategy_profile_str = cfg.strategy_profile.as_str();
    json!({
        "strategyVersion": "V3",
        "tradingPair": pair,
        "strategyProfile": strategy_profile_str,
        "capitalMode": capital_mode_str,
        "timeframe": "1H",
        "candlesLoaded": result.candles_loaded,
        "warmupRequired": result.warmup_required,
        "warmupReady": result.warmup_ready,
        "sources": sources,
        "degraded": degraded,
        "summary": result.summary,
        "equityCurve": result.equity_curve,
        "trades": result.trades,
        "notes": result.notes,
    })
}

/// `GET /api/market/scanner` — 24h multi-pair scanner (`ETH-USDT`, `BTC-USDT`, `SOL-USDT`) with 15s cache.
pub async fn market_scanner_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(reject) = require_token(&state, &headers) {
        return reject;
    }

    let active_pair = state.runtime_v3.read().await.trading_pair.clone();
    {
        let guard = state.cache.scanner.lock().await;
        if let Some((at, cached_key, value)) = guard.as_ref() {
            if *cached_key == active_pair && at.elapsed() < std::time::Duration::from_secs(15) {
                return ok_json(value.clone());
            }
        }
    }

    let state_clone = state.clone();
    let payload = crate::app::blocking("market-scanner", move || build_market_scanner(&state_clone))
        .await
        .unwrap_or_else(|e| json!({ "error": "market_scanner_join_err", "detail": e }));

    {
        let mut guard = state.cache.scanner.lock().await;
        *guard = Some((std::time::Instant::now(), active_pair, payload.clone()));
    }

    ok_json(payload)
}

fn build_market_scanner(state: &AppState) -> Value {
    let rt = state.runtime_v3.blocking_read().clone();
    let active_pair = rt.trading_pair.clone();
    let net_str = rt.network_enum().as_str().to_string();
    let is_v4 = rt.normalized_strategy_version() == "V4";
    let cap_bps = state
        .env_f64("MAX_FEED_QUOTE_DEVIATION_BPS")
        .unwrap_or(100.0);
    let now_ms = state.now_ms();
    let db_path = state.db_path();

    let scan_pairs: Vec<String> = match crate::v4_worker::env_or_process(state, "ENABLED_PAIRS") {
        Some(raw) if !raw.trim().is_empty() => {
            crate::v4_worker::parse_enabled_pairs(state, &active_pair)
        }
        _ => ["ETH-USDT", "BTC-USDT", "SOL-USDT"]
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
    };

    let pairs: Vec<Value> = scan_pairs
        .iter()
        .map(|pair_str| {
            let pair = pair_str.as_str();
            let active = pair == active_pair;
            // Cặp xStock không phải active: chỉ đọc cache SQLite (không gọi GeckoTerminal)
            // để scanner không đốt hết quota 5 req/phút của /api/candles cặp đang chạy.
            let candle_res = if !active && crate::feeds::is_dex_only_pair(pair) {
                state
                    .feeds
                    .consensus_candles_cached_only(&db_path, &net_str, pair, "1H", 26, now_ms)
            } else {
                state
                    .feeds
                    .consensus_candles_cached(&db_path, &net_str, pair, "1H", 26, cap_bps, now_ms)
            };
            match candle_res {
                Ok(res) if !res.candles.is_empty() => {
                    let mut candles = res.candles;
                    candles.sort_by_key(|c| c.ts_ms);
                    candles.dedup_by_key(|c| c.ts_ms);
                    let last = candles.last().expect("non-empty");
                    let price_usd = last.close;
                    let change_24h_pct = if candles.len() >= 25 {
                        let prev24 = &candles[candles.len() - 25];
                        if prev24.close > 0.0 {
                            Some(((last.close - prev24.close) / prev24.close) * 100.0)
                        } else {
                            None
                        }
                    } else {
                        None
                    };
                    let window = &candles[candles.len().saturating_sub(24)..];
                    let high_24h = window.iter().map(|c| c.high).fold(f64::NEG_INFINITY, f64::max);
                    let low_24h = window.iter().map(|c| c.low).fold(f64::INFINITY, f64::min);
                    let sma24 = window.iter().map(|c| c.close).sum::<f64>() / (window.len() as f64);

                    // Read-only V4 regime classification when >= 505 matching bars exist in `candles_cache`
                    let cached_v4_bars = if is_v4 && db_path.is_file() {
                        let cache_key = format!("{net_str}:{pair}");
                        crate::store::open_read_only(&db_path)
                            .ok()
                            .and_then(|conn| {
                                engine::db::load_candles_cache(
                                    &conn,
                                    &cache_key,
                                    "1H",
                                    engine::v4_features::V4_WARMUP_BARS + 5,
                                )
                                .ok()
                            })
                            .filter(|rows| {
                                rows.len() >= engine::v4_features::V4_WARMUP_BARS
                                    && rows
                                        .last()
                                        .is_some_and(|r| (r.ts - last.ts_ms).abs() <= 7_200_000)
                            })
                    } else {
                        None
                    };

                    let regime = if let Some(rows) = cached_v4_bars {
                        let bars: Vec<engine::v4_features::CandleBar> = rows
                            .into_iter()
                            .map(|c| engine::v4_features::CandleBar {
                                ts_ms: c.ts,
                                open: c.open,
                                high: c.high,
                                low: c.low,
                                close: c.close,
                                volume: c.volume,
                            })
                            .collect();
                        let mut ft = engine::v4_features::V4FeatureTracker::new();
                        let mut rf = engine::v4_regime::V4RegimeFilter::new();
                        let mut last_reg = engine::v4_regime::V4Regime::BearShield;
                        for b in &bars {
                            let f = ft.step(b);
                            last_reg = rf.step(&f).regime;
                        }
                        match last_reg {
                            engine::v4_regime::V4Regime::TrendUp => "TREND_UP",
                            engine::v4_regime::V4Regime::RangeMr => "RANGE_MR",
                            engine::v4_regime::V4Regime::VolExpansion => "VOL_EXPANSION",
                            engine::v4_regime::V4Regime::BearShield => "BEAR_SHIELD",
                        }
                    } else if last.close > sma24 * 1.003 {
                        "UPTREND"
                    } else if last.close < sma24 * 0.997 {
                        "DOWNTREND"
                    } else {
                        "SIDEWAY"
                    };
                    json!({
                        "pair": pair,
                        "priceUsd": price_usd,
                        "change24hPct": change_24h_pct,
                        "high24h": if high_24h.is_finite() { Some(high_24h) } else { None },
                        "low24h": if low_24h.is_finite() { Some(low_24h) } else { None },
                        "regime": regime,
                        "active": active,
                    })
                }
                _ => {
                    // DEX-only pairs: 1 request DexScreener cho cả giá + %24h (không chạm GeckoTerminal).
                    let (price_usd, change_24h_pct) = if crate::feeds::is_dex_only_pair(pair) {
                        match state.feeds.dexscreener_snapshot_for_pair(pair) {
                            Some((px, ch)) => (Some(px), ch),
                            None => (None, None),
                        }
                    } else {
                        let mid_px = state
                            .feeds
                            .pair_consensus_mid(pair, cap_bps, now_ms)
                            .price
                            .filter(|p| p.is_finite() && *p > 0.0);
                        (mid_px, None)
                    };
                    json!({
                        "pair": pair,
                        "priceUsd": price_usd,
                        "change24hPct": change_24h_pct,
                        "high24h": Value::Null,
                        "low24h": Value::Null,
                        "regime": if is_v4 { "BEAR_SHIELD" } else { "SIDEWAY" },
                        "active": active,
                    })
                }
            }
        })
        .collect();

    json!({
        "generatedAtMs": now_ms,
        "activePair": active_pair,
        "pairs": pairs,
    })
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PaperResetRequest {
    pub initial_equity_usd: Option<f64>,
    pub pair: Option<String>,
}

/// `GET /api/execution/readiness` — live on-chain readiness checklist (ZERO secrets).
pub async fn execution_readiness_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(reject) = require_token(&state, &headers) {
        return reject;
    }
    let state_clone = state.clone();
    let payload = crate::app::blocking("execution-readiness", move || {
        let rt = state_clone.runtime_v3.blocking_read().clone();
        let net = rt.network_enum();
        let is_sol = net.is_solana();
        let mode = state_clone.config.mode.as_str().to_string();
        let execution_mode = state_clone
            .env_str("EXECUTION_MODE")
            .unwrap_or(state_clone.config.mode.as_str())
            .to_string();
        let network = net.as_str().to_string();

        let rpc_online = if is_sol {
            state_clone
                .solana_client
                .as_ref()
                .is_some_and(|c| c.get_slot().is_ok())
        } else {
            state_clone.reader.get_gas_price().is_ok()
        };
        let allowlist_loaded = if is_sol {
            state_clone.solana_allowlist.is_some()
        } else {
            crate::market::allowlist_of(&state_clone).is_ok()
        };
        let wallet_configured = state_clone
            .env_str("WALLET_ADDRESS")
            .is_some_and(|w| !w.trim().is_empty());
        let private_key_present = if is_sol {
            state_clone.env_str("SOLANA_PRIVATE_KEY").is_some()
                || state_clone.config.private_key_present
        } else {
            state_clone.config.private_key_present
        };
        let live_confirm_ok = state_clone
            .env_str("LIVE_CONFIRM")
            .is_some_and(|v| v.trim() == "CONFIRM_LIVE");
        let kill_switch_halted = state_clone.kill_switch().halted();

        let mut blockers: Vec<&'static str> = Vec::new();
        if mode != "LIVE" {
            blockers.push("MODE chưa đặt thành LIVE");
        }
        if !live_confirm_ok {
            blockers.push("LIVE_CONFIRM chưa đặt thành CONFIRM_LIVE");
        }
        if !private_key_present {
            blockers.push("PRIVATE_KEY chưa cấu hình");
        }
        if !wallet_configured {
            blockers.push("WALLET_ADDRESS chưa cấu hình");
        }
        if !allowlist_loaded {
            blockers.push("Allowlist chưa nạp hoặc không hợp lệ");
        }
        if !rpc_online {
            blockers.push("RPC đang offline hoặc quá thời gian chờ");
        }
        if kill_switch_halted {
            blockers.push("Kill Switch đang bật (HALT)");
        }
        let live_ready = blockers.is_empty();

        json!({
            "mode": mode,
            "executionMode": execution_mode,
            "network": network,
            "rpcOnline": rpc_online,
            "allowlistLoaded": allowlist_loaded,
            "walletConfigured": wallet_configured,
            "privateKeyPresent": private_key_present,
            "liveConfirmOk": live_confirm_ok,
            "killSwitchHalted": kill_switch_halted,
            "liveReady": live_ready,
            "blockers": blockers,
        })
    })
    .await
    .unwrap_or_else(|e| json!({ "error": "readiness_join_err", "detail": e }));

    ok_json(payload)
}

/// `POST /api/paper/reset` — reset Paper V4 & V3 state and summary (only allowed when MODE=PAPER).
pub async fn paper_reset_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    body: Option<axum::Json<PaperResetRequest>>,
) -> Response {
    if let Some(reject) = require_token(&state, &headers) {
        return reject;
    }
    let exec_live = state
        .env_str("EXECUTION_MODE")
        .is_some_and(|v| v.eq_ignore_ascii_case("LIVE"));
    if state.config.mode != engine::config::Mode::Paper || exec_live {
        return crate::app::bad_request(
            "not_paper_mode",
            "Chỉ được đặt lại vốn khi bot đang ở chế độ PAPER",
        );
    }

    let req = body.map(|b| b.0);
    let eq = req
        .as_ref()
        .and_then(|r| r.initial_equity_usd)
        .filter(|v| v.is_finite())
        .unwrap_or(1_000.0)
        .clamp(25.0, 1_000_000.0);
    let pair_override = req.and_then(|r| r.pair);

    let state_clone = state.clone();
    match crate::app::blocking("paper-reset", move || -> Result<Value, String> {
        let data_dir = state_clone.data_dir();
        std::fs::create_dir_all(&data_dir)
            .map_err(|e| format!("paper_reset_mkdir: {e}"))?;
        let conn = engine::db::open_file(&state_clone.db_path())
            .map_err(|e| format!("paper_reset_db_open: {e}"))?;
        engine::db::migrate(&conn).map_err(|e| format!("paper_reset_db_migrate: {e}"))?;

        let rt = state_clone.runtime_v3.blocking_read().clone();
        let net = rt.network_enum();
        let explicit_pair = pair_override
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let pair_raw = explicit_pair.unwrap_or(&rt.trading_pair);
        let (canonical_pair, _, _) = crate::feeds::normalize_trading_pair(pair_raw);
        let now_ms = state_clone.now_ms();

        // Persist reset epoch markers so background workers never resurrect pre-reset counts
        let max_ev_id: i64 = conn
            .query_row("SELECT COALESCE(MAX(id), 0) FROM events", [], |r| r.get(0))
            .unwrap_or(0);
        let _ = engine::db::set_runtime_config(
            &conn,
            "paper_reset_at_ms",
            &now_ms.to_string(),
            now_ms,
        );
        let _ = engine::db::set_runtime_config(
            &conn,
            "paper_reset_event_id",
            &max_ev_id.to_string(),
            now_ms,
        );

        let new_state = V3State {
            equity_usd: eq,
            ..V3State::default()
        };
        engine::db::save_v3_state(&conn, &new_state, now_ms)
            .map_err(|e| format!("paper_reset_save_state: {e}"))?;

        let new_v4_state = crate::v4_worker::V4PairWorkerState {
            equity_usd: eq,
            initial_equity_usd: eq,
            peak_equity_usd: eq,
            last_updated_ms: now_ms,
            last_action: "RESET".to_string(),
            last_reason: "PAPER_RESET".to_string(),
            ..Default::default()
        };

        if explicit_pair.is_some() {
            engine::db::save_pair_state(&conn, net.as_str(), canonical_pair, &new_v4_state, now_ms)
                .map_err(|e| format!("paper_reset_save_pair_state: {e}"))?;
            let cycle_prefix = format!("v4-{}-{canonical_pair}-%", net.as_str());
            let _ = conn.execute(
                "DELETE FROM trades WHERE mode = 'PAPER' AND cycle_id LIKE ?1",
                rusqlite::params![&cycle_prefix],
            );
            let _ = conn.execute(
                "UPDATE cycles SET state = 'RESET' WHERE state = 'OPEN' AND symbol = ?1",
                rusqlite::params![canonical_pair],
            );
            let _ = conn.execute(
                "DELETE FROM cycles WHERE cycle_id LIKE ?1 AND cycle_id NOT IN (SELECT DISTINCT cycle_id FROM trades WHERE cycle_id IS NOT NULL)",
                rusqlite::params![&cycle_prefix],
            );
            let _ = conn.execute(
                "DELETE FROM orders WHERE network = ?1 AND pair = ?2 AND tx_hash IS NULL AND status IN ('RECONCILED', 'CANCELLED', 'FAILED')",
                rusqlite::params![net.as_str(), canonical_pair],
            );
        } else {
            let _ = conn.execute("DELETE FROM pair_states", []);
            let _ = engine::db::set_runtime_config(
                &conn,
                "v4_portfolio_initial_equity_usd",
                &format!("{eq:.6}"),
                now_ms,
            );
            let _ = engine::db::set_runtime_config(
                &conn,
                crate::v4_worker::PORTFOLIO_PEAK_KEY,
                &format!("{eq:.6}"),
                now_ms,
            );
            // Reset DD-halt / re-arm + equity-history (vol-targeting) để chu kỳ paper mới bắt đầu sạch.
            let _ = engine::db::delete_runtime_config(&conn, crate::v4_worker::PORTFOLIO_EQUITY_HISTORY_KEY);
            let _ = engine::db::delete_runtime_config(&conn, crate::v4_worker::PORTFOLIO_DD_HALTED_SINCE_KEY);
            let _ = engine::db::delete_runtime_config(&conn, crate::v4_worker::PORTFOLIO_DD_REARM_STREAK_KEY);
            let _ = engine::db::delete_runtime_config(&conn, crate::v4_worker::PORTFOLIO_DD_REARM_LAST_DAY_KEY);
            engine::db::save_pair_state(&conn, net.as_str(), canonical_pair, &new_v4_state, now_ms)
                .map_err(|e| format!("paper_reset_save_pair_state: {e}"))?;
            let _ = conn.execute("DELETE FROM trades WHERE mode = 'PAPER'", []);
            let _ = conn.execute("UPDATE cycles SET state = 'RESET' WHERE state = 'OPEN'", []);
            let _ = conn.execute(
                "DELETE FROM cycles WHERE cycle_id NOT IN (SELECT DISTINCT cycle_id FROM trades WHERE cycle_id IS NOT NULL)",
                [],
            );
            let _ = conn.execute(
                "DELETE FROM orders WHERE tx_hash IS NULL AND status IN ('RECONCILED', 'CANCELLED', 'FAILED')",
                [],
            );
        }

        let summary = json!({
            "mode": "PAPER",
            "strategyVersion": rt.normalized_strategy_version(),
            "network": net.as_str(),
            "pair": canonical_pair,
            "initialEquityUsd": eq,
            "finalEquityUsd": eq,
            "trades": 0,
            "wins": 0,
            "losses": 0,
            "alerts": 0,
            "alertCodes": {},
            "decisions": {},
            "cyclesRun": 0,
            "wroteCycles": 0,
            "finishedAtMs": now_ms,
            "cycles": [],
        });
        let report_path = state_clone.report_path();
        if let Ok(text) = serde_json::to_string_pretty(&summary) {
            let tmp = report_path.with_extension("json.tmp");
            let _ = std::fs::write(&tmp, text.as_bytes())
                .and_then(|_| std::fs::rename(&tmp, &report_path));
        }

        let portfolio = crate::v4_live::build_v4_portfolio_payload(&state_clone, &rt)
            .unwrap_or_else(|_| json!({
                "network": net.as_str(),
                "mode": "PAPER",
                "equityUsd": eq,
                "peakEquityUsd": eq,
                "drawdownPct": 0.0,
                "cashUsd": eq,
                "deployedUsd": 0.0,
                "totalPnlUsd": 0.0,
                "totalPnlPct": 0.0,
                "pairs": [],
            }));

        Ok(json!({
            "ok": true,
            "pair": canonical_pair,
            "initialEquityUsd": eq,
            "state": new_state,
            "portfolio": portfolio,
        }))
    })
    .await
    {
        Ok(Ok(payload)) => {
            *state.cache.v3_signal.lock().await = None;
            *state.cache.v4_signal.lock().await = None;
            ok_json(payload)
        }
        Ok(Err(e)) => crate::app::bad_gateway("paper_reset_failed", e),
        Err(e) => crate::app::bad_gateway("paper_reset_join_err", e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::{router, test_support::test_state};
    use axum::body::{to_bytes, Body};
    use axum::http::{header, Request as HttpRequest, StatusCode};
    use serde_json::json;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::Arc;
    use tower::ServiceExt;

    fn spawn_mock_candle_server(candles: Vec<(i64, f64, f64, f64, f64)>) -> (String, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || {
            loop {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]);
                let first_line = req.lines().next().unwrap_or("");
                let target = first_line.split_whitespace().nth(1).unwrap_or("/");
                if target == "/__stop" {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }

                let after_ts = target
                    .split("after=")
                    .nth(1)
                    .and_then(|s| s.split('&').next())
                    .and_then(|s| s.parse::<i64>().ok());
                let limit = target
                    .split("limit=")
                    .nth(1)
                    .and_then(|s| s.split('&').next())
                    .and_then(|s| s.parse::<usize>().ok())
                    .unwrap_or(300)
                    .min(300);

                let body = if target.starts_with("/api/v5/market/candles")
                    || target.starts_with("/api/v5/market/history-candles")
                {
                    let mut rows: Vec<Value> = candles
                        .iter()
                        .filter(|(ts, ..)| after_ts.is_none_or(|a| *ts < a))
                        .map(|(ts, o, h, l, c)| {
                            json!([
                                ts.to_string(),
                                format!("{o:.4}"),
                                format!("{h:.4}"),
                                format!("{l:.4}"),
                                format!("{c:.4}"),
                                "120.0",
                                "0",
                                "0",
                                "1"
                            ])
                        })
                        .collect();
                    rows.reverse();
                    rows.truncate(limit);
                    json!({"code": "0", "msg": "", "data": rows}).to_string()
                } else if target.starts_with("/0/public/OHLC") {
                    let mut rows: Vec<Value> = candles
                        .iter()
                        .map(|(ts, o, h, l, c)| {
                            json!([ts / 1000, format!("{o:.4}"), format!("{h:.4}"), format!("{l:.4}"), format!("{c:.4}"), "0", "120.0", 1])
                        })
                        .collect();
                    if let Some(&(ts, _, _, _, c)) = candles.last() {
                        rows.push(json!([(ts / 1000) + 3600, format!("{c:.4}"), format!("{c:.4}"), format!("{c:.4}"), format!("{c:.4}"), "0", "0", 0]));
                    }
                    json!({"error": [], "result": {"ETHUSDT": rows}}).to_string()
                } else {
                    json!({"code": "0", "data": []}).to_string()
                };

                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        (format!("http://{addr}"), handle)
    }

    fn stop_mock_server(base_url: &str, handle: std::thread::JoinHandle<()>) {
        if let Some(addr) = base_url.strip_prefix("http://") {
            if let Ok(mut s) = std::net::TcpStream::connect(addr) {
                let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            }
        }
        let _ = handle.join();
    }

    async fn call_route(app: axum::Router, uri: &str, auth: Option<&str>) -> (StatusCode, Value) {
        let mut builder = HttpRequest::builder().uri(uri);
        if let Some(a) = auth {
            builder = builder.header(header::AUTHORIZATION, a);
        }
        let resp = app.oneshot(builder.body(Body::empty()).unwrap()).await.unwrap();
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 2 * 1024 * 1024).await.unwrap();
        let body: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, body)
    }

    #[tokio::test]
    async fn v3_and_telegram_routes_enforce_bearer_auth() {
        let mut state = test_state();
        let mut env = (*state.env).clone();
        env.insert("OKX_API_BASE".to_string(), "http://127.0.0.1:9".to_string());
        env.insert("KRAKEN_API_BASE".to_string(), "http://127.0.0.1:9".to_string());
        state.feeds = Arc::new(crate::feeds::Feeds::from_env_map(&env).unwrap());
        state.env = Arc::new(env);

        let app = router(state.clone());
        let bearer = format!("Bearer {}", state.token);
        for route in ["/api/telegram/status", "/api/v3/signal", "/api/v3/backtest"] {
            let (st_no, _) = call_route(app.clone(), route, None).await;
            assert_eq!(st_no, StatusCode::UNAUTHORIZED, "{route}");
            let (st_bad, _) = call_route(app.clone(), route, Some("Bearer wrong")).await;
            assert_eq!(st_bad, StatusCode::UNAUTHORIZED, "{route}");
            let (st_q, _) = call_route(app.clone(), &format!("{route}?token={}", state.token), None).await;
            assert_eq!(st_q, StatusCode::UNAUTHORIZED, "{route}");
        }
        let (st_ok, _) = call_route(app.clone(), "/api/telegram/status", Some(&bearer)).await;
        assert_eq!(st_ok, StatusCode::OK);
        for route in ["/api/v3/signal", "/api/v3/backtest"] {
            let (st_retired, body) = call_route(app.clone(), route, Some(&bearer)).await;
            assert_eq!(st_retired, StatusCode::GONE, "{route}");
            assert_eq!(body["error"], "strategy_retired", "{route}");
            assert_eq!(body["message"], crate::v4_live::STRATEGY_RETIRED_MESSAGE, "{route}");
        }
    }

    #[tokio::test]
    async fn v3_backtest_route_is_retired_with_strategy_retired() {
        let state = test_state();
        let app = router(state.clone());
        let bearer = format!("Bearer {}", state.token);

        let (status, body) = call_route(app, "/api/v3/backtest?bars=1000", Some(&bearer)).await;
        assert_eq!(status, StatusCode::GONE);
        assert_eq!(body["error"], "strategy_retired");
        assert_eq!(body["message"], crate::v4_live::STRATEGY_RETIRED_MESSAGE);
    }

    #[tokio::test]
    async fn v3_backtest_retired_for_all_legacy_strategy_profiles() {
        let state = test_state();
        let app = router(state.clone());
        let bearer = format!("Bearer {}", state.token);

        for profile in ["HYBRID", "TREND_ONLY", "RANGE_MR", "GRID"] {
            let uri = format!("/api/v3/backtest?bars=1000&strategyProfile={profile}");
            let (status, body) = call_route(app.clone(), &uri, Some(&bearer)).await;
            assert_eq!(status, StatusCode::GONE, "{profile}");
            assert_eq!(body["error"], "strategy_retired", "{profile}");
        }
    }

    #[tokio::test]
    async fn v3_backtest_retired_regardless_of_query_params() {
        let state = test_state();
        let app = router(state.clone());
        let bearer = format!("Bearer {}", state.token);

        for uri in [
            "/api/v3/backtest?bars=invalid",
            "/api/v3/backtest?bars=10",
            "/api/v3/backtest?bars=9999",
            "/api/v3/backtest?bars=600&equity=10000&capitalMode=AUTO",
            "/api/v3/backtest?bars=600&equity=5&capitalMode=MANUAL",
        ] {
            let (status, body) = call_route(app.clone(), uri, Some(&bearer)).await;
            assert_eq!(status, StatusCode::GONE, "{uri}");
            assert_eq!(body["error"], "strategy_retired", "{uri}");
        }
    }

    #[tokio::test]
    async fn market_scanner_enforces_auth_and_returns_three_pairs() {
        let candles: Vec<(i64, f64, f64, f64, f64)> = (0..26i64)
            .map(|i| {
                let c = 2_000.0 + i as f64 * 10.0;
                (1_760_000_000_000 + i * 3_600_000, c - 5.0, c + 8.0, c - 8.0, c)
            })
            .collect();
        let (base_url, handle) = spawn_mock_candle_server(candles);
        let dir = std::env::temp_dir().join(format!("ath-scanner-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let mut state = test_state();
        let mut env = (*state.env).clone();
        env.insert("OKX_API_BASE".to_string(), base_url.clone());
        env.insert("KRAKEN_API_BASE".to_string(), base_url.clone());
        env.insert("DATA_DIR".to_string(), dir.join("data").display().to_string());
        state.feeds = Arc::new(crate::feeds::Feeds::from_env_map(&env).unwrap());
        state.env = Arc::new(env);

        let app = router(state.clone());
        let (unauth_st, _) = call_route(app.clone(), "/api/market/scanner", None).await;
        assert_eq!(unauth_st, StatusCode::UNAUTHORIZED);

        let bearer = format!("Bearer {}", state.token);
        let (ok_st, body) = call_route(app, "/api/market/scanner", Some(&bearer)).await;
        assert_eq!(ok_st, StatusCode::OK);
        assert_eq!(body["activePair"], "ETH-USDT");
        let pairs = body["pairs"].as_array().unwrap();
        assert_eq!(pairs.len(), 3);
        assert_eq!(pairs[0]["pair"], "ETH-USDT");
        assert_eq!(pairs[0]["active"], json!(true));
        assert_eq!(pairs[0]["regime"], "UPTREND");
        assert!(pairs[0]["priceUsd"].as_f64().is_some());
        assert!(pairs[0]["change24hPct"].as_f64().is_some());
        assert_eq!(pairs[1]["pair"], "BTC-USDT");
        assert_eq!(pairs[1]["active"], json!(false));
        assert_eq!(pairs[2]["pair"], "SOL-USDT");

        stop_mock_server(&base_url, handle);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn execution_readiness_and_paper_reset_endpoints() {
        let dir = std::env::temp_dir().join(format!("ath-readiness-reset-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let mut state = test_state();
        let mut env = (*state.env).clone();
        env.insert("DATA_DIR".to_string(), dir.join("data").display().to_string());
        state.env = Arc::new(env);
        let bearer = format!("Bearer {}", state.token);
        let app = router(state.clone());

        // Readiness requires token
        let (st_no, _) = call_route(app.clone(), "/api/execution/readiness", None).await;
        assert_eq!(st_no, StatusCode::UNAUTHORIZED);

        // Readiness returns 200 with blockers (MODE=PAPER, no LIVE_CONFIRM, no PRIVATE_KEY, offline RPC)
        let (st_ok, body) = call_route(app.clone(), "/api/execution/readiness", Some(&bearer)).await;
        assert_eq!(st_ok, StatusCode::OK);
        assert_eq!(body["mode"], "PAPER");
        assert_eq!(body["liveReady"], json!(false));
        assert!(!body["blockers"].as_array().unwrap().is_empty());

        // Paper reset updates equity to 5000.0
        let reset_req = HttpRequest::builder()
            .method("POST")
            .uri("/api/paper/reset")
            .header(header::AUTHORIZATION, &bearer)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"initialEquityUsd":5000}"#))
            .unwrap();
        let reset_resp = app.oneshot(reset_req).await.unwrap();
        assert_eq!(reset_resp.status(), StatusCode::OK);
        let bytes = to_bytes(reset_resp.into_body(), 1024 * 1024).await.unwrap();
        let reset_body: Value = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(reset_body["ok"], json!(true));
        assert_eq!(reset_body["initialEquityUsd"], json!(5000.0));
        assert_eq!(reset_body["state"]["equity_usd"], json!(5000.0));
        assert_eq!(reset_body["pair"], "ETH-USDT");
        assert_eq!(reset_body["portfolio"]["equityUsd"], json!(5000.0));

        // Paper reset with explicit pair SOL-USDT persists isolated pair_states row
        let reset_sol = HttpRequest::builder()
            .method("POST")
            .uri("/api/paper/reset")
            .header(header::AUTHORIZATION, &bearer)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"pair":"SOL-USDT","initialEquityUsd":2500}"#))
            .unwrap();
        let sol_resp = router(state.clone()).oneshot(reset_sol).await.unwrap();
        assert_eq!(sol_resp.status(), StatusCode::OK);
        let sol_body: Value = serde_json::from_slice(&to_bytes(sol_resp.into_body(), 1024 * 1024).await.unwrap()).unwrap();
        assert_eq!(sol_body["pair"], "SOL-USDT");
        assert_eq!(sol_body["initialEquityUsd"], json!(2500.0));

        let conn = engine::db::open_file(&state.db_path()).unwrap();
        let ps: crate::v4_worker::V4PairWorkerState =
            engine::db::load_pair_state(&conn, "arbitrum", "SOL-USDT").unwrap();
        assert!((ps.equity_usd - 2500.0).abs() < 1e-9);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
