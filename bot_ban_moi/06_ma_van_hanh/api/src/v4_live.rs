//! V4 REST API Handlers (Feature #13):
//! - `GET  /api/v4/signal?pair=&network=`
//! - `GET  /api/v4/portfolio`
//! - `POST /api/v4/backtest` (100..=17520 bars, profiles `V4_AUTO | TREND_UP | RANGE_MR`)
//! - `POST /api/v4/wfo` (202 Accepted or 409 Conflict `wfo_already_running`, max 2 threads)
//! - `GET  /api/v4/wfo/{job_id}`
//! - `GET  /api/orders?pair=&limit=` (with `txHashShort`, `explorerUrl`, top-level `explorer`)

use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;

use axum::{
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use serde_json::{json, Value};

use engine::config::Network;
use engine::db;
use engine::v4_backtest::{run_v4_backtest, V4BacktestConfig, V4BacktestResult};
use engine::v4_features::{CandleBar, V4_WARMUP_BARS};
use engine::v4_sizing::V4SizingConfig;
use engine::v4_strategy::{V4Strategy, V4StrategyConfig};
use engine::v4_wfo::{run_v4_wfo_with_progress, V4WfoConfig, V4WfoResult, WFO_MAX_THREADS};

use crate::app::{
    bad_gateway, bad_request, blocking, ok_json, require_token, server_error, serve_cached,
    ActiveWfoJob, AppState,
};
use crate::feeds::normalize_trading_pair;
use crate::v4_worker::{load_v4_portfolio_rows, V4PairWorkerState, DEFAULT_INITIAL_EQUITY_USD};

const MIN_BACKTEST_BARS: usize = 100;
const MAX_BACKTEST_BARS: usize = 17_520;

#[inline]
fn finite_opt(v: f64) -> Option<f64> {
    v.is_finite().then_some(v)
}

#[inline]
fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v
    } else {
        fallback
    }
}

fn short_tx_hash(h: &str) -> String {
    let trimmed = h.trim();
    if trimmed.len() <= 16 {
        trimmed.to_string()
    } else {
        format!("{}...{}", &trimmed[..6], &trimmed[trimmed.len() - 6..])
    }
}

fn explorer_base(network: &str) -> &'static str {
    if network.trim().eq_ignore_ascii_case("solana") {
        "https://solscan.io/tx/"
    } else {
        "https://arbiscan.io/tx/"
    }
}

fn explorer_tx_url(network: &str, hash: &str) -> String {
    format!("{}{}", explorer_base(network), hash.trim())
}

// ───────────────────────────── GET /api/v4/signal ─────────────────────────────

#[derive(Debug, Deserialize)]
pub struct SignalQuery {
    pub pair: Option<String>,
    pub network: Option<String>,
}

pub async fn v4_signal_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<SignalQuery>,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }
    let rt = state.runtime_v3.read().await.clone();
    let net_enum = match q.network.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(raw) => Network::parse(Some(raw), None),
        None => rt.network_enum(),
    };
    let pair_raw = q
        .pair
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&rt.trading_pair);
    let (canonical_pair, _, _) = normalize_trading_pair(pair_raw);
    let cache_key = format!("v4_signal:{}:{canonical_pair}", net_enum.as_str());

    let st = state.clone();
    serve_cached(&state, &state.cache.v4_signal, cache_key, move || async move {
        let now_ms = st.now_ms();
        let pair_owned = canonical_pair.to_string();
        match blocking("api_v4_signal", move || {
            build_v4_signal_payload(&st, net_enum, &pair_owned, &rt, now_ms)
        })
        .await
        {
            Ok(Ok(payload)) => Ok(payload),
            Ok(Err(e)) => Err(bad_gateway("v4_signal_error", e)),
            Err(e) => Err(server_error("v4_signal_join", e)),
        }
    })
    .await
}

fn build_v4_signal_payload(
    state: &AppState,
    network: Network,
    canonical_pair: &str,
    rt: &crate::app::V3RuntimeOverrides,
    now_ms: i64,
) -> Result<Value, String> {
    let cap_bps = state
        .env_f64("MAX_FEED_QUOTE_DEVIATION_BPS")
        .unwrap_or(100.0);
    let db_path = state.db_path();
    let net_str = network.as_str();
    let est_gas_usd = if network.is_solana() { 0.01 } else { 0.05 };
    let storage = if state.cloud_mode { "supabase" } else { "sqlite" };

    let mut notes = Vec::new();
    let candles_res = state.feeds.consensus_candles_cached(
        &db_path,
        net_str,
        canonical_pair,
        "1H",
        V4_WARMUP_BARS + 20,
        cap_bps,
        now_ms,
    );

    let pair_state = if db_path.is_file() {
        db::open_file(&db_path)
            .ok()
            .and_then(|c| {
                let _ = db::migrate(&c);
                crate::v4_worker::load_v4_pair_state_compat(&c, net_str, canonical_pair).ok()
            })
            .unwrap_or_default()
    } else {
        V4PairWorkerState::default()
    };

    let bars: Vec<CandleBar> = match candles_res {
        Ok(res) => {
            if res.degraded {
                notes.push(format!(
                    "feed: nến degraded (nguồn: {})",
                    res.sources.join(", ")
                ));
            }
            let mut v: Vec<CandleBar> = res
                .candles
                .into_iter()
                .filter(|c| c.close.is_finite() && c.close > 0.0 && c.open.is_finite() && c.open > 0.0)
                .map(|c| CandleBar {
                    ts_ms: c.ts_ms,
                    open: c.open,
                    high: c.high,
                    low: c.low,
                    close: c.close,
                    volume: c.volume,
                })
                .collect();
            v.sort_by_key(|b| b.ts_ms);
            v.dedup_by_key(|b| b.hour_index());
            v
        }
        Err(err) => {
            notes.push(format!("feed_unavailable: {err}"));
            Vec::new()
        }
    };

    let candles_loaded = bars.len();
    if candles_loaded < V4_WARMUP_BARS {
        notes.push(format!(
            "warmup: đang có {candles_loaded}/{V4_WARMUP_BARS} nến 1H"
        ));
        return Ok(json!({
            "pair": canonical_pair,
            "network": net_str,
            "timestampMs": now_ms,
            "strategyVersion": rt.normalized_strategy_version(),
            "regime": "BEAR_SHIELD",
            "regimeProbs": {
                "TREND_UP": 0.0,
                "RANGE_MR": 0.0,
                "VOL_EXPANSION": 0.0,
                "BEAR_SHIELD": 1.0,
            },
            "dwellBars": 0,
            "action": "NO_TRADE",
            "reason": "WARMUP_INSUFFICIENT",
            "indicators": {
                "close": bars.last().map(|b| b.close),
                "ema168": Value::Null,
                "ema480": Value::Null,
                "ema480Slope24h": Value::Null,
                "er24": Value::Null,
                "er168": Value::Null,
                "chop24": Value::Null,
                "adx14": Value::Null,
                "plusDi14": Value::Null,
                "minusDi14": Value::Null,
                "yzVol": Value::Null,
                "ewmaVol": Value::Null,
                "pVol505": Value::Null,
                "zTrend": Value::Null,
                "zPullback": Value::Null,
                "vRatio": Value::Null,
            },
            "sizing": {
                "targetVolPct": rt.target_vol_pct,
                "kellyFraction": rt.kelly_fraction,
                "volTargetMult": Value::Null,
                "kellyMult": Value::Null,
                "ddHeatMult": Value::Null,
                "peakEquityUsd": pair_state.peak_equity_usd,
                "drawdownPct": 0.0,
                "finalSizePct": Value::Null,
                "requiredTargetBps": Value::Null,
            },
            "levels": {
                "hardSlBps": Value::Null,
                "hardSlPrice": pair_state.position.map(|p| p.hard_sl_price),
                "chandelierStopPrice": pair_state.position.and_then(|p| p.chandelier_stop_price),
                "entryPrice": pair_state.position.map(|p| p.entry_price),
                "active": pair_state.position.is_some(),
                "pnlPct": Value::Null,
            },
            "candlesLoaded": candles_loaded,
            "warmupRequired": V4_WARMUP_BARS,
            "cloudMode": state.cloud_mode,
            "storage": storage,
            "estGasUsd": est_gas_usd,
            "maxGasUsd": rt.max_gas_usd,
            "maxSlippageBps": 50,
            "notes": notes,
        }));
    }

    let (strat_cfg, sizing_cfg) = configure_strategy_for_profile(
        Some(rt.strategy_profile.as_str()),
        rt.target_vol_pct,
        rt.kelly_fraction,
    );
    let max_slip = strat_cfg.max_slippage_bps;

    let mut strategy = V4Strategy::new(strat_cfg, sizing_cfg);
    for b in &bars[..bars.len() - 1] {
        let _ = strategy.step_bar(b, pair_state.equity_usd, est_gas_usd);
    }
    strategy.restore_account_state(
        pair_state.position,
        pair_state.kelly_stats,
        pair_state.peak_equity_usd,
        pair_state.cooldown_bars,
    );
    let last_bar = *bars.last().expect("checked >= V4_WARMUP_BARS");
    let eval = strategy.step_bar(&last_bar, pair_state.equity_usd, est_gas_usd);
    let mut snap = serde_json::to_value(strategy.to_signal_snapshot(canonical_pair, net_str, &eval))
        .map_err(|e| format!("V4_SIGNAL_SERIALIZE: {e}"))?;
    if let Some(obj) = snap.as_object_mut() {
        obj.insert("strategyVersion".to_string(), json!(rt.normalized_strategy_version()));
        obj.insert("candlesLoaded".to_string(), json!(candles_loaded));
        obj.insert("warmupRequired".to_string(), json!(V4_WARMUP_BARS));
        obj.insert("cloudMode".to_string(), json!(state.cloud_mode));
        obj.insert("storage".to_string(), json!(storage));
        obj.insert("estGasUsd".to_string(), json!(est_gas_usd));
        obj.insert("maxGasUsd".to_string(), json!(rt.max_gas_usd));
        obj.insert("maxSlippageBps".to_string(), json!(max_slip));
        obj.insert("notes".to_string(), json!(notes));
    }
    Ok(snap)
}

// ───────────────────────────── GET /api/v4/portfolio ─────────────────────────────

pub async fn v4_portfolio_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }
    let rt = state.runtime_v3.read().await.clone();
    let st = state.clone();
    match blocking("api_v4_portfolio", move || build_v4_portfolio_payload(&st, &rt)).await {
        Ok(Ok(payload)) => ok_json(payload),
        Ok(Err(e)) => server_error("v4_portfolio_error", e),
        Err(e) => server_error("v4_portfolio_join", e),
    }
}

pub(crate) fn build_v4_portfolio_payload(
    state: &AppState,
    rt: &crate::app::V3RuntimeOverrides,
) -> Result<Value, String> {
    let db_path = state.db_path();
    let rows = if db_path.is_file() {
        let conn = db::open_file(&db_path).map_err(|e| format!("DB_OPEN: {e}"))?;
        let _ = db::migrate(&conn);
        load_v4_portfolio_rows(&conn)?
    } else {
        Vec::new()
    };

    let active_net = rt.network_enum().as_str();
    let (active_pair, _, _) = normalize_trading_pair(&rt.trading_pair);
    let now_ms = state.now_ms();
    let cap_bps = state
        .env_f64("MAX_FEED_QUOTE_DEVIATION_BPS")
        .unwrap_or(100.0);

    let effective_rows = if rows.is_empty() {
        vec![(
            active_net.to_string(),
            active_pair.to_string(),
            V4PairWorkerState::default(),
        )]
    } else {
        rows
    };

    let mut total_equity = 0.0_f64;
    let mut total_initial = 0.0_f64;
    let mut total_peak = 0.0_f64;
    let mut total_deployed = 0.0_f64;
    let mut pairs_json = Vec::with_capacity(effective_rows.len());
    let mut snapshots = Vec::with_capacity(effective_rows.len());

    for (net, pair, ps) in &effective_rows {
        let mark_price = if ps.position.is_some() {
            state
                .feeds
                .pair_consensus_mid(pair, cap_bps, now_ms)
                .price
        } else {
            None
        };
        let (unrealized_usd, unrealized_pct, size_usd) = match (ps.position, mark_price) {
            (Some(pos), Some(mark)) if pos.entry_price > 0.0 => {
                let pct = (mark / pos.entry_price - 1.0) * 100.0;
                let usd = pos.notional_usd * (mark / pos.entry_price - 1.0);
                (Some(usd), Some(pct), Some(pos.notional_usd))
            }
            (Some(pos), None) => (None, None, Some(pos.notional_usd)),
            _ => (Some(0.0), Some(0.0), Some(0.0)),
        };

        let eq = ps.equity_usd.max(0.0) + unrealized_usd.unwrap_or(0.0);
        let init_eq = if ps.initial_equity_usd > 0.0 {
            ps.initial_equity_usd
        } else {
            DEFAULT_INITIAL_EQUITY_USD
        };
        total_equity += eq;
        total_initial += init_eq;
        total_peak += ps.peak_equity_usd.max(eq);
        total_deployed += size_usd.unwrap_or(0.0);

        snapshots.push(engine::v4_portfolio::PairSnapshot {
            pair: pair.clone(),
            network: net.clone(),
            r7d: 0.0,
            r14d: 0.0,
            r30d: 0.0,
            annualized_vol: 0.35,
            regime: ps
                .position
                .map(|p| p.entry_regime)
                .unwrap_or(engine::v4_regime::V4Regime::TrendUp),
            regime_prob: 0.70,
            is_open: ps.position.is_some(),
            current_notional_usd: size_usd.unwrap_or(0.0),
        });

        pairs_json.push(json!({
            "pair": pair,
            "network": net,
            "active": ps.position.is_some(),
            "regime": ps.position.map(|p| p.entry_regime),
            "entryPrice": ps.position.map(|p| p.entry_price),
            "markPrice": mark_price,
            "sizeUsd": size_usd,
            "hardSlPrice": ps.position.map(|p| p.hard_sl_price),
            "chandelierStopPrice": ps.position.and_then(|p| p.chandelier_stop_price),
            "unrealizedPnlUsd": unrealized_usd,
            "unrealizedPnlPct": unrealized_pct,
            "realizedPnlUsd": ps.equity_usd - init_eq,
            "tradesCount": ps.trades_count,
            "updatedMs": ps.last_updated_ms,
        }));
    }

    let rotation_plan = engine::v4_portfolio::compute_rotation_plan(
        &snapshots,
        total_equity,
        total_peak,
        &engine::v4_portfolio::PortfolioConfig::default(),
    );

    let drawdown_pct = if total_peak > 0.0 {
        ((total_peak - total_equity) / total_peak * 100.0).max(0.0)
    } else {
        0.0
    };
    let total_pnl_usd = total_equity - total_initial;
    let total_pnl_pct = if total_initial > 0.0 {
        total_pnl_usd / total_initial * 100.0
    } else {
        0.0
    };
    let cash_usd = (total_equity - total_deployed).max(0.0);

    Ok(json!({
        "network": active_net,
        "mode": state.config.mode.as_str(),
        "equityUsd": total_equity,
        "peakEquityUsd": total_peak,
        "drawdownPct": drawdown_pct,
        "cashUsd": cash_usd,
        "deployedUsd": total_deployed,
        "totalPnlUsd": total_pnl_usd,
        "totalPnlPct": total_pnl_pct,
        "pairs": pairs_json,
        "rotationPlan": rotation_plan,
    }))
}

// ───────────────────────────── POST /api/v4/backtest ─────────────────────────────

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BacktestRequest {
    pub pair: Option<String>,
    pub bars: Option<usize>,
    pub initial_capital_usd: Option<f64>,
    pub target_vol_pct: Option<f64>,
    pub kelly_fraction: Option<f64>,
    pub profile: Option<String>,
}

fn configure_strategy_for_profile(
    profile_raw: Option<&str>,
    target_vol_pct: f64,
    kelly_fraction: f64,
) -> (V4StrategyConfig, V4SizingConfig) {
    let mut strat_cfg = V4StrategyConfig::default();
    let sizing_cfg = V4SizingConfig {
        target_vol: (target_vol_pct / 100.0).clamp(0.05, 0.60),
        kelly_fraction: kelly_fraction.clamp(0.05, 1.0),
        ..Default::default()
    };

    let prof = profile_raw
        .map(str::trim)
        .unwrap_or("V4_AUTO")
        .to_ascii_uppercase();
    match prof.as_str() {
        "TREND_UP" | "TREND_ONLY" => {
            // Effectively disable RangeMr entries so backtest isolates TrendUp
            strat_cfg.mr_chop_min = 999.0;
        }
        "RANGE_MR" => {
            // Effectively disable TrendUp entries so backtest isolates RangeMr
            strat_cfg.trend_z_trend_min = 999.0;
            strat_cfg.breakout_z_trend_min = 999.0;
        }
        _ => {}
    }
    (strat_cfg, sizing_cfg)
}

fn format_v4_backtest_payload(
    res: &V4BacktestResult,
    timeframe: &str,
    candles_loaded: usize,
    degraded: bool,
    sources: &[&'static str],
    extra_notes: Vec<String>,
) -> Value {
    let m = &res.metrics;
    let trades: Vec<Value> = res
        .trades
        .iter()
        .map(|t| {
            json!({
                "entryTime": t.entry_ts,
                "exitTime": t.exit_ts,
                "entryPx": finite_or(t.entry_px, 0.0),
                "exitPx": finite_or(t.exit_px, 0.0),
                "notionalUsd": finite_or(t.notional_usd, 0.0),
                "feeUsd": finite_or(t.fee_usd, 0.0),
                "gasUsd": finite_or(t.gas_usd, 0.0),
                "netPnlUsd": finite_or(t.net_pnl_usd, 0.0),
                "pnlPct": finite_or(t.pnl_pct, 0.0),
                "regime": t.entry_regime,
                "reason": t.reason,
            })
        })
        .collect();

    let curve: Vec<Value> = res
        .equity_curve
        .iter()
        .map(|pt| {
            json!({
                "ts": pt.ts,
                "v4EquityUsd": finite_or(pt.v4_equity_usd, m.initial_usd),
                "buyHoldEquityUsd": finite_or(pt.buy_hold_equity_usd, m.initial_usd),
                "drawdownPct": finite_or(pt.drawdown_pct, 0.0),
            })
        })
        .collect();

    let attr: Vec<Value> = res
        .regime_attribution
        .iter()
        .map(|a| {
            json!({
                "regime": a.regime,
                "trades": a.trades,
                "winRatePct": finite_or(a.win_rate_pct, 0.0),
                "netPnlUsd": finite_or(a.net_pnl_usd, 0.0),
                "avgReturnPct": finite_or(a.avg_return_pct, 0.0),
            })
        })
        .collect();

    let mut notes = res.notes.clone();
    notes.extend(extra_notes);

    json!({
        "pair": res.pair,
        "bars": res.bars,
        "metrics": {
            "initialUsd": finite_or(m.initial_usd, 1_000.0),
            "finalUsd": finite_or(m.final_usd, 1_000.0),
            "totalReturnPct": finite_or(m.total_return_pct, 0.0),
            "aprPct": finite_or(m.apr_pct, 0.0),
            "maxDdPct": finite_or(m.max_dd_pct, 0.0),
            "calmar": finite_opt(m.calmar),
            "sharpe": finite_opt(m.sharpe),
            "profitFactor": finite_opt(m.profit_factor),
            "winRatePct": finite_or(m.win_rate_pct, 0.0),
            "tradesCount": m.trades_count,
            "avgHoldHours": finite_opt(m.avg_hold_hours),
            "feesPaidUsd": finite_or(m.fees_paid_usd, 0.0),
            "buyHoldReturnPct": finite_or(m.buy_hold_return_pct, 0.0),
        },
        "equityCurve": curve,
        "regimeAttribution": attr,
        "trades": trades,
        "timeframe": timeframe,
        "candlesLoaded": candles_loaded,
        "warmupRequired": res.warmup_required,
        "warmupReady": res.warmup_ready,
        "degraded": degraded,
        "sources": sources,
        "notes": notes,
    })
}

pub async fn v4_backtest_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<BacktestRequest>,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }
    let bars_want = req.bars.unwrap_or(1_500);
    if !(MIN_BACKTEST_BARS..=MAX_BACKTEST_BARS).contains(&bars_want) {
        return bad_request(
            "bad_backtest_bars",
            format!("bars={bars_want} phải nằm trong {MIN_BACKTEST_BARS}..={MAX_BACKTEST_BARS}"),
        );
    }

    let rt = state.runtime_v3.read().await.clone();
    let pair_raw = req
        .pair
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&rt.trading_pair);
    let (canonical_pair, _, _) = normalize_trading_pair(pair_raw);
    let initial_capital_usd = req
        .initial_capital_usd
        .filter(|v| v.is_finite() && *v >= 10.0)
        .unwrap_or(DEFAULT_INITIAL_EQUITY_USD);
    let target_vol_pct = req
        .target_vol_pct
        .filter(|v| v.is_finite())
        .unwrap_or(rt.target_vol_pct)
        .clamp(5.0, 60.0);
    let kelly_fraction = req
        .kelly_fraction
        .filter(|v| v.is_finite())
        .unwrap_or(rt.kelly_fraction)
        .clamp(0.05, 1.0);
    let profile = req.profile.clone();

    let st = state.clone();
    let pair_owned = canonical_pair.to_string();
    let net_str = rt.network_enum().as_str().to_string();
    let now_ms = state.now_ms();

    match blocking("api_v4_backtest", move || {
        let cap_bps = st.env_f64("MAX_FEED_QUOTE_DEVIATION_BPS").unwrap_or(100.0);
        let db_path = st.db_path();
        let consensus = st.feeds.consensus_candles_cached(
            &db_path,
            &net_str,
            &pair_owned,
            "1H",
            bars_want,
            cap_bps,
            now_ms,
        )?;
        let mut bars: Vec<CandleBar> = consensus
            .candles
            .into_iter()
            .filter(|c| c.close.is_finite() && c.close > 0.0 && c.open.is_finite() && c.open > 0.0)
            .map(|c| CandleBar {
                ts_ms: c.ts_ms,
                open: c.open,
                high: c.high,
                low: c.low,
                close: c.close,
                volume: c.volume,
            })
            .collect();
        bars.sort_by_key(|b| b.ts_ms);
        bars.dedup_by_key(|b| b.hour_index());

        let (strat_cfg, sizing_cfg) =
            configure_strategy_for_profile(profile.as_deref(), target_vol_pct, kelly_fraction);
        let bt_cfg = V4BacktestConfig {
            pair: pair_owned.clone(),
            initial_capital_usd,
            gas_per_leg_usd: if net_str == "solana" { 0.01 } else { 0.05 },
            ..V4BacktestConfig::default()
        };
        let res = run_v4_backtest(&bars, &bt_cfg, &strat_cfg, &sizing_cfg);
        let extra = if consensus.degraded {
            vec!["feed: dữ liệu nến ở trạng thái degraded".to_string()]
        } else {
            Vec::new()
        };
        Ok::<Value, String>(format_v4_backtest_payload(
            &res,
            "1H",
            bars.len(),
            consensus.degraded,
            &consensus.sources,
            extra,
        ))
    })
    .await
    {
        Ok(Ok(payload)) => ok_json(payload),
        Ok(Err(e)) => bad_gateway("v4_backtest_feed_error", e),
        Err(e) => server_error("v4_backtest_join", e),
    }
}

// ───────────────────────────── POST /api/v4/wfo & GET /api/v4/wfo/{job_id} ─────────────────────────────

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WfoStartRequest {
    pub pair: Option<String>,
    pub bars: Option<usize>,
}

fn format_wfo_result_json(res: &V4WfoResult) -> Value {
    let folds: Vec<Value> = res
        .folds
        .iter()
        .map(|f| {
            let mut best_params = serde_json::Map::new();
            best_params.insert("targetVolPct".to_string(), json!(f.selected_params.target_vol_pct));
            best_params.insert(
                "trailActivateBps".to_string(),
                json!(f.selected_params.trail_activate_bps),
            );
            best_params.insert("mrPbMax".to_string(), json!(f.selected_params.mr_pb_max));
            best_params.insert("mrAdxMax".to_string(), json!(f.selected_params.mr_adx_max));

            json!({
                "foldIndex": f.fold_index,
                "isStartTs": f.is_start_ts,
                "oosStartTs": f.oos_start_ts,
                "oosEndTs": f.oos_end_ts,
                "isSharpe": finite_opt(f.is_sharpe),
                "oosSharpe": finite_opt(f.oos_sharpe),
                "oosReturnPct": finite_or(f.oos_return_pct, 0.0),
                "oosMaxDdPct": finite_or(f.oos_max_dd_pct, 0.0),
                "tradesCount": f.oos_trades,
                "bestParams": best_params,
            })
        })
        .collect();

    let oos_curve: Vec<Value> = res
        .oos_equity_curve
        .iter()
        .map(|pt| {
            json!({
                "ts": pt.ts,
                "equityUsd": finite_or(pt.oos_equity_usd, 1_000.0),
                "drawdownPct": finite_or(pt.drawdown_pct, 0.0),
            })
        })
        .collect();

    json!({
        "dsr": finite_or(res.dsr, 0.0),
        "oosIsSharpe": finite_or(res.oos_is_sharpe, 0.0),
        "profitableFoldsPct": finite_or(res.profitable_folds_pct, 0.0),
        "maxFoldDdPct": finite_or(res.max_fold_dd_pct, 0.0),
        "totalFolds": res.total_folds,
        "folds": folds,
        "oosEquityCurve": oos_curve,
    })
}

struct WfoActiveResetGuard(Arc<std::sync::atomic::AtomicBool>);
impl Drop for WfoActiveResetGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

pub async fn v4_wfo_start_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<WfoStartRequest>,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }

    let bars_want = req.bars.unwrap_or(2_500);
    if !(MIN_BACKTEST_BARS..=MAX_BACKTEST_BARS).contains(&bars_want) {
        return bad_request(
            "bad_wfo_bars",
            format!("bars={bars_want} phải nằm trong {MIN_BACKTEST_BARS}..={MAX_BACKTEST_BARS}"),
        );
    }

    if state
        .wfo_active
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        let active_id = state
            .wfo_job
            .read()
            .await
            .as_ref()
            .map(|j| j.job_id.clone());
        return (
            StatusCode::CONFLICT,
            Json(json!({
                "error": "wfo_already_running",
                "detail": "Một tác vụ WFO khác đang chạy (giới hạn 1 job song song cho N6000 4GB RAM)",
                "activeJobId": active_id,
            })),
        )
            .into_response();
    }

    let guard = WfoActiveResetGuard(Arc::clone(&state.wfo_active));
    let rt = state.runtime_v3.read().await.clone();
    let pair_raw = req
        .pair
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&rt.trading_pair);
    let (canonical_pair, _, _) = normalize_trading_pair(pair_raw);
    let now_ms = state.now_ms();
    let job_id = format!(
        "wfo-{}-{now_ms}",
        canonical_pair.to_ascii_lowercase().replace('-', "")
    );
    let progress_pct = Arc::new(AtomicUsize::new(0));

    {
        let mut job_lock = state.wfo_job.write().await;
        *job_lock = Some(ActiveWfoJob {
            job_id: job_id.clone(),
            pair: canonical_pair.to_string(),
            status: "RUNNING".to_string(),
            progress_pct: Arc::clone(&progress_pct),
            started_ms: now_ms,
            updated_ms: now_ms,
            result: None,
            error: None,
        });
    }

    // Persist initial RUNNING row into SQLite `wfo_runs`
    let db_path = state.db_path();
    let params_json = json!({
        "pair": canonical_pair,
        "bars": bars_want,
        "maxThreads": WFO_MAX_THREADS,
    })
    .to_string();
    let job_row = db::WfoRunRow {
        job_id: job_id.clone(),
        pair: canonical_pair.to_string(),
        status: "RUNNING".to_string(),
        params_json,
        result_json: None,
        error: None,
        created_ms: now_ms,
        updated_ms: now_ms,
    };
    let db_path_init = db_path.clone();
    let _ = blocking("wfo_insert_run", move || {
        if let Some(parent) = db_path_init.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if let Ok(conn) = db::open_file(&db_path_init) {
            let _ = db::migrate(&conn);
            let _ = db::insert_wfo_run(&conn, &job_row);
        }
    })
    .await;

    let st = state.clone();
    let job_id_bg = job_id.clone();
    let pair_bg = canonical_pair.to_string();
    let net_bg = rt.network_enum().as_str().to_string();
    let target_vol_pct = rt.target_vol_pct;
    let kelly_fraction = rt.kelly_fraction;

    tokio::spawn(async move {
        let _active_guard = guard;
        let st_block = st.clone();
        let pair_block = pair_bg.clone();
        let prog_block = Arc::clone(&progress_pct);

        let res = blocking("v4_wfo_run", move || -> Result<Value, String> {
            let cap_bps = st_block
                .env_f64("MAX_FEED_QUOTE_DEVIATION_BPS")
                .unwrap_or(100.0);
            let db_p = st_block.db_path();
            let now = st_block.now_ms();
            let consensus = st_block.feeds.consensus_candles_cached(
                &db_p,
                &net_bg,
                &pair_block,
                "1H",
                bars_want,
                cap_bps,
                now,
            )?;
            let mut bars: Vec<CandleBar> = consensus
                .candles
                .into_iter()
                .filter(|c| {
                    c.close.is_finite() && c.close > 0.0 && c.open.is_finite() && c.open > 0.0
                })
                .map(|c| CandleBar {
                    ts_ms: c.ts_ms,
                    open: c.open,
                    high: c.high,
                    low: c.low,
                    close: c.close,
                    volume: c.volume,
                })
                .collect();
            bars.sort_by_key(|b| b.ts_ms);
            bars.dedup_by_key(|b| b.hour_index());

            let wfo_cfg = V4WfoConfig {
                max_threads: WFO_MAX_THREADS,
                ..V4WfoConfig::default()
            };
            let bt_cfg = V4BacktestConfig {
                pair: pair_block.clone(),
                gas_per_leg_usd: if net_bg == "solana" { 0.01 } else { 0.05 },
                ..V4BacktestConfig::default()
            };
            let strat_cfg = V4StrategyConfig::default();
            let sizing_cfg = V4SizingConfig {
                target_vol: (target_vol_pct / 100.0).clamp(0.05, 0.60),
                kelly_fraction: kelly_fraction.clamp(0.05, 1.0),
                ..Default::default()
            };

            let wfo_res = run_v4_wfo_with_progress(
                &bars,
                &wfo_cfg,
                &bt_cfg,
                &strat_cfg,
                &sizing_cfg,
                Some(&prog_block),
            );
            Ok(format_wfo_result_json(&wfo_res))
        })
        .await;

        let end_ms = st.now_ms();
        let (final_status, final_result, final_error) = match res {
            Ok(Ok(val)) => {
                progress_pct.store(100, Ordering::Release);
                ("COMPLETED".to_string(), Some(val), None)
            }
            Ok(Err(err)) => ("FAILED".to_string(), None, Some(err)),
            Err(join_err) => ("FAILED".to_string(), None, Some(join_err)),
        };

        {
            let mut job_lock = st.wfo_job.write().await;
            if let Some(ref mut active) = *job_lock {
                if active.job_id == job_id_bg {
                    active.status = final_status.clone();
                    active.updated_ms = end_ms;
                    active.result = final_result.clone();
                    active.error = final_error.clone();
                }
            }
        }

        let db_upd = st.db_path();
        let res_str = final_result.as_ref().and_then(|v| serde_json::to_string(v).ok());
        let err_str = final_error.clone();
        let st_str = final_status.clone();
        let jid_str = job_id_bg.clone();
        let _ = blocking("wfo_update_run", move || {
            if let Ok(conn) = db::open_file(&db_upd) {
                let _ = db::update_wfo_run(
                    &conn,
                    &jid_str,
                    &st_str,
                    res_str.as_deref(),
                    err_str.as_deref(),
                    end_ms,
                );
            }
        })
        .await;
    });

    (
        StatusCode::ACCEPTED,
        Json(json!({
            "jobId": job_id,
            "status": "RUNNING",
        })),
    )
        .into_response()
}

pub async fn v4_wfo_status_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Path(job_id): Path<String>,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }

    let now_ms = state.now_ms();
    {
        let guard = state.wfo_job.read().await;
        if let Some(ref job) = *guard {
            if job.job_id == job_id {
                let elapsed_ms = if job.status == "RUNNING" {
                    now_ms.saturating_sub(job.started_ms)
                } else {
                    job.updated_ms.saturating_sub(job.started_ms)
                };
                return ok_json(json!({
                    "jobId": job.job_id,
                    "pair": job.pair,
                    "status": job.status,
                    "progressPct": job.progress_pct.load(Ordering::Acquire).min(100),
                    "elapsedMs": elapsed_ms,
                    "result": job.result,
                    "error": job.error,
                }));
            }
        }
    }

    let db_path = state.db_path();
    let jid = job_id.clone();
    match blocking("wfo_get_run", move || -> Result<Option<db::WfoRunRow>, String> {
        if !db_path.is_file() {
            return Ok(None);
        }
        let conn = db::open_file(&db_path).map_err(|e| format!("DB_OPEN: {e}"))?;
        let _ = db::migrate(&conn);
        db::get_wfo_run(&conn, &jid).map_err(|e| format!("DB_WFO_GET: {e}"))
    })
    .await
    {
        Ok(Ok(Some(row))) => {
            let parsed_res: Option<Value> = row
                .result_json
                .as_deref()
                .and_then(|s| serde_json::from_str(s).ok());
            let pct = if row.status == "COMPLETED" { 100 } else { 0 };
            ok_json(json!({
                "jobId": row.job_id,
                "status": row.status,
                "progressPct": pct,
                "elapsedMs": row.updated_ms.saturating_sub(row.created_ms),
                "result": parsed_res,
                "error": row.error,
            }))
        }
        Ok(Ok(None)) => (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "not_found",
                "detail": format!("Không tìm thấy WFO job `{job_id}`"),
            })),
        )
            .into_response(),
        Ok(Err(e)) | Err(e) => server_error("wfo_status_error", e),
    }
}

// ───────────────────────────── GET /api/orders ─────────────────────────────

#[derive(Debug, Deserialize)]
pub struct OrdersQuery {
    pub pair: Option<String>,
    pub network: Option<String>,
    pub limit: Option<usize>,
}

pub async fn orders_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Query(q): Query<OrdersQuery>,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }

    let rt = state.runtime_v3.read().await.clone();
    let default_net = rt.network_enum().as_str().to_string();
    let net_filter = q
        .network
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| Network::parse(Some(s), None).as_str().to_string());
    let pair_filter = q
        .pair
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| normalize_trading_pair(s).0.to_string());
    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let db_path = state.db_path();

    match blocking("api_orders", move || -> Result<Value, String> {
        let rows = if db_path.is_file() {
            let conn = db::open_file(&db_path).map_err(|e| format!("DB_OPEN: {e}"))?;
            let _ = db::migrate(&conn);
            db::list_orders(&conn, pair_filter.as_deref(), limit)
                .map_err(|e| format!("DB_LIST_ORDERS: {e}"))?
                .into_iter()
                .filter(|r| {
                    net_filter
                        .as_deref()
                        .is_none_or(|n| r.network.eq_ignore_ascii_case(n))
                })
                .collect::<Vec<_>>()
        } else {
            Vec::new()
        };

        let top_net = net_filter
            .as_deref()
            .or_else(|| rows.first().map(|r| r.network.as_str()))
            .unwrap_or(&default_net);
        let top_explorer = explorer_base(top_net);

        let enriched: Vec<Value> = rows
            .into_iter()
            .map(|r| {
                let tx_short = r.tx_hash.as_deref().map(short_tx_hash);
                let exp_url = r
                    .tx_hash
                    .as_deref()
                    .map(|h| explorer_tx_url(&r.network, h));
                json!({
                    "id": r.id,
                    "clientOrderId": r.client_order_id,
                    "network": r.network,
                    "pair": r.pair,
                    "side": r.side,
                    "status": r.status,
                    "amountIn": r.amount_in,
                    "minAmountOut": r.min_amount_out,
                    "amountOut": r.amount_out,
                    "txHash": r.tx_hash,
                    "txHashShort": tx_short,
                    "explorerUrl": exp_url,
                    "feeTier": r.fee_tier,
                    "nonce": r.nonce,
                    "lastValidBlockHeight": r.last_valid_block_height,
                    "errorCode": r.error_code,
                    "errorMessage": r.error_message,
                    "createdMs": r.created_ms,
                    "updatedMs": r.updated_ms,
                })
            })
            .collect();

        Ok(json!({
            "orders": enriched,
            "explorer": top_explorer,
        }))
    })
    .await
    {
        Ok(Ok(payload)) => ok_json(payload),
        Ok(Err(e)) => server_error("orders_db_error", e),
        Err(e) => server_error("orders_join_error", e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::body::{to_bytes, Body};
    use axum::http::{header, Request as HttpRequest};
    use tower::ServiceExt;

    use crate::app::{router, test_support::state_with_env};

    async fn authed_req(
        app: axum::Router,
        method: &str,
        uri: &str,
        token: &str,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut builder = HttpRequest::builder()
            .method(method)
            .uri(uri)
            .header(header::AUTHORIZATION, format!("Bearer {token}"));
        let req_body = if let Some(v) = body {
            builder = builder.header(header::CONTENT_TYPE, "application/json");
            Body::from(v.to_string())
        } else {
            Body::empty()
        };
        let resp = app.oneshot(builder.body(req_body).unwrap()).await.unwrap();
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 2 * 1024 * 1024).await.unwrap();
        let json: Value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, json)
    }

    #[test]
    fn backtest_and_wfo_dtos_match_dashboard_types_and_sanitize_non_finite() {
        let bt = V4BacktestResult {
            pair: "SOL-USDT".to_string(),
            bars: 600,
            warmup_required: 505,
            warmup_ready: true,
            metrics: engine::v4_backtest::V4BacktestMetrics {
                initial_usd: 1000.0,
                final_usd: 1120.0,
                total_return_pct: 12.0,
                apr_pct: 24.0,
                max_dd_pct: 3.5,
                calmar: f64::INFINITY,
                sharpe: 1.85,
                profit_factor: f64::NAN,
                win_rate_pct: 66.7,
                trades_count: 1,
                avg_hold_hours: 14.0,
                fees_paid_usd: 1.2,
                buy_hold_return_pct: 8.0,
            },
            equity_curve: vec![engine::v4_backtest::V4EquityPoint {
                ts: 1_700_000_000_000,
                v4_equity_usd: 1120.0,
                buy_hold_equity_usd: 1080.0,
                drawdown_pct: 0.0,
            }],
            regime_attribution: vec![engine::v4_backtest::V4RegimeAttribution {
                regime: "TREND_UP".to_string(),
                trades: 1,
                win_rate_pct: 100.0,
                net_pnl_usd: 120.0,
                avg_return_pct: 12.0,
            }],
            trades: vec![engine::v4_backtest::V4BacktestTrade {
                entry_ts: 1_700_000_000_000,
                exit_ts: 1_700_050_400_000,
                entry_regime: "TREND_UP".to_string(),
                entry_px: 100.0,
                exit_px: 112.0,
                notional_usd: 500.0,
                fee_usd: 1.2,
                slippage_usd: 0.3,
                gas_usd: 0.01,
                net_pnl_usd: 120.0,
                pnl_pct: 12.0,
                hold_hours: 14.0,
                reason: "TAKE_PROFIT".to_string(),
            }],
            notes: vec![],
        };

        let bt_json = format_v4_backtest_payload(&bt, "1H", 600, false, &["okx"], vec![]);
        assert!(bt_json["metrics"]["calmar"].is_null());
        assert!(bt_json["metrics"]["profitFactor"].is_null());
        assert_eq!(bt_json["metrics"]["sharpe"], 1.85);
        assert_eq!(bt_json["trades"][0]["entryTime"], 1_700_000_000_000_i64);
        assert_eq!(bt_json["trades"][0]["exitTime"], 1_700_050_400_000_i64);
        assert_eq!(bt_json["trades"][0]["regime"], "TREND_UP");
        assert_eq!(bt_json["trades"][0]["gasUsd"], 0.01);

        let wfo = V4WfoResult {
            dsr: 0.91,
            oos_is_sharpe: 0.85,
            profitable_folds_pct: 75.0,
            max_fold_dd_pct: 4.2,
            total_folds: 1,
            num_trials: 16,
            threads_used: 2,
            elapsed_ms: 120,
            oos_total_sharpe: 1.4,
            folds: vec![engine::v4_wfo::V4WfoFold {
                fold_index: 0,
                is_start_ts: 1000,
                is_end_ts: 2000,
                oos_start_ts: 2100,
                oos_end_ts: 3000,
                selected_params: engine::v4_wfo::V4WfoTrialParams {
                    target_vol_pct: 18.5,
                    trail_activate_bps: 270.0,
                    mr_pb_max: -0.8,
                    mr_adx_max: 31.0,
                },
                is_sharpe: 1.5,
                oos_sharpe: 1.2,
                oos_return_pct: 8.4,
                oos_max_dd_pct: 4.2,
                oos_trades: 9,
            }],
            oos_equity_curve: vec![engine::v4_wfo::V4WfoEquityPoint {
                ts: 2500,
                oos_equity_usd: 1084.0,
                drawdown_pct: 1.2,
            }],
        };
        let wfo_json = format_wfo_result_json(&wfo);
        assert_eq!(wfo_json["folds"][0]["tradesCount"], 9);
        assert_eq!(wfo_json["folds"][0]["bestParams"]["targetVolPct"], 18.5);
        assert_eq!(wfo_json["oosEquityCurve"][0]["equityUsd"], 1084.0);
    }

    #[tokio::test]
    async fn wfo_409_conflict_guard_and_orders_solscan_enrichment() {
        let dir = std::env::temp_dir().join(format!("ath-v4-live-http-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let env_text = format!(
            "MODE=PAPER\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=tok-v4-live\r\nDATA_DIR={}\r\nHALT_FILE={}\r\n",
            dir.join("data").display(),
            dir.join("data").join("HALT").display()
        );
        let state = state_with_env(&env_text);

        // Seed orders across Arbitrum and Solana
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        db::insert_order(
            &conn,
            &db::OrderRow {
                id: "ord-sol-1".to_string(),
                client_order_id: "cid-sol-1".to_string(),
                network: "solana".to_string(),
                pair: "SOL-USDT".to_string(),
                side: "BUY".to_string(),
                status: "RECONCILED".to_string(),
                amount_in: "100000000".to_string(),
                min_amount_out: "500000000".to_string(),
                amount_out: Some("500000000".to_string()),
                tx_hash: Some("5VERv8NMvzbJMEkV8xnrLkEaWRtSz9CosKDYjCJjBRnbJLgp8uirBgmQpjKhoR4tjF3ZpRzrFmBV6UjKdiSZkQUW".to_string()),
                fee_tier: None,
                nonce: None,
                last_valid_block_height: Some(280_000_100),
                error_code: None,
                error_message: None,
                created_ms: 2_000,
                updated_ms: 2_000,
            },
        )
        .unwrap();

        // /api/orders returns Solscan explorerUrl & txHashShort
        let app = router(state.clone());
        let (st, ord_json) = authed_req(app, "GET", "/api/orders?pair=SOL-USDT", "tok-v4-live", None).await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(ord_json["explorer"], "https://solscan.io/tx/");
        assert!(ord_json["orders"][0]["explorerUrl"]
            .as_str()
            .unwrap()
            .starts_with("https://solscan.io/tx/"));
        assert!(ord_json["orders"][0]["txHashShort"]
            .as_str()
            .unwrap()
            .contains("..."));

        // /api/v4/portfolio returns synthesized/live portfolio JSON
        let (st_p, port_json) =
            authed_req(router(state.clone()), "GET", "/api/v4/portfolio", "tok-v4-live", None).await;
        assert_eq!(st_p, StatusCode::OK);
        assert!(port_json["equityUsd"].as_f64().is_some());

        // WFO 409 Conflict guard when wfo_active is true
        state.wfo_active.store(true, Ordering::SeqCst);
        {
            let mut lock = state.wfo_job.write().await;
            *lock = Some(ActiveWfoJob {
                job_id: "wfo-active-99".to_string(),
                pair: "ETH-USDT".to_string(),
                status: "RUNNING".to_string(),
                progress_pct: Arc::new(AtomicUsize::new(42)),
                started_ms: 1000,
                updated_ms: 1000,
                result: None,
                error: None,
            });
        }
        let (st_409, body_409) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/wfo",
            "tok-v4-live",
            Some(json!({"pair": "ETH-USDT", "bars": 2000})),
        )
        .await;
        assert_eq!(st_409, StatusCode::CONFLICT);
        assert_eq!(body_409["error"], "wfo_already_running");
        assert_eq!(body_409["activeJobId"], "wfo-active-99");

        // GET /api/v4/wfo/{job_id} reads live progress
        let (st_wfo, body_wfo) = authed_req(
            router(state.clone()),
            "GET",
            "/api/v4/wfo/wfo-active-99",
            "tok-v4-live",
            None,
        )
        .await;
        assert_eq!(st_wfo, StatusCode::OK);
        assert_eq!(body_wfo["progressPct"], 42);
        assert_eq!(body_wfo["status"], "RUNNING");

        // Backtest validates bars bounds (100..=17520)
        let (st_bad, _) = authed_req(
            router(state),
            "POST",
            "/api/v4/backtest",
            "tok-v4-live",
            Some(json!({"bars": 99})),
        )
        .await;
        assert_eq!(st_bad, StatusCode::BAD_REQUEST);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn v4_signal_backtest_profiles_and_async_wfo_completion_with_auth() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let dir = std::env::temp_dir().join(format!("ath-v4-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let hour_ms = 3_600_000_i64;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let last_ts = ((now_ms / hour_ms) - 1) * hour_ms;
        let total = 1_650i64;
        let base_ts = last_ts - (total - 1) * hour_ms;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = std::thread::spawn(move || {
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
                let target = req.lines().next().unwrap_or("").split_whitespace().nth(1).unwrap_or("/");
                if target == "/__stop" {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }
                let body = if target.starts_with("/api/v5/market/candles")
                    || target.starts_with("/api/v5/market/history-candles")
                {
                    let after_ts = target
                        .split("after=")
                        .nth(1)
                        .and_then(|s| s.split('&').next())
                        .and_then(|s| s.parse::<i64>().ok());
                    let max_idx = match after_ts {
                        Some(a) => ((a - base_ts) / hour_ms - 1).clamp(-1, total - 1),
                        None => total - 1,
                    };
                    let mut rows = Vec::new();
                    if max_idx >= 0 {
                        let cnt = 300.min(max_idx + 1);
                        for j in 0..cnt {
                            let idx = max_idx - j;
                            let ts = base_ts + idx * hour_ms;
                            let px = 150.0 + (idx as f64) * 0.05 + ((idx % 12) as f64 - 6.0) * 0.4;
                            rows.push(json!([ts.to_string(), format!("{px:.4}"), format!("{:.4}", px + 1.0), format!("{:.4}", px - 1.0), format!("{px:.4}"), "100", "0", "0", "1"]));
                        }
                    }
                    json!({"code": "0", "msg": "", "data": rows}).to_string()
                } else {
                    json!({"error": ["down"]}).to_string()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let env_text = format!(
            "MODE=PAPER\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=tok-e2e\r\nDATA_DIR={}\r\nHALT_FILE={}\r\nOKX_API_BASE=http://{addr}\r\nKRAKEN_API_BASE=http://{addr}\r\n",
            dir.join("data").display(),
            dir.join("data").join("HALT").display()
        );
        let state = state_with_env(&env_text);

        // Auth guard on all new V4 routes
        for (method, path) in [
            ("GET", "/api/v4/signal"),
            ("GET", "/api/v4/portfolio"),
            ("GET", "/api/orders"),
            ("GET", "/api/config/runtime"),
        ] {
            let resp = router(state.clone())
                .oneshot(HttpRequest::builder().method(method).uri(path).body(Body::empty()).unwrap())
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{method} {path} must 401 without token");
        }

        // GET /api/v4/signal returns real V4 regime & indicators
        let (st_sig, sig) = authed_req(
            router(state.clone()),
            "GET",
            "/api/v4/signal?pair=SOL-USDT&network=solana",
            "tok-e2e",
            None,
        )
        .await;
        assert_eq!(st_sig, StatusCode::OK);
        assert_eq!(sig["pair"], "SOL-USDT");
        assert_eq!(sig["network"], "solana");
        assert_eq!(sig["warmupRequired"], 505);
        assert!(sig["indicators"]["ema480"].as_f64().is_some());

        // POST /api/v4/backtest supports TREND_UP and RANGE_MR profiles up to 17520
        for profile in ["V4_AUTO", "TREND_UP", "RANGE_MR"] {
            let (st_bt, bt) = authed_req(
                router(state.clone()),
                "POST",
                "/api/v4/backtest",
                "tok-e2e",
                Some(json!({"pair": "SOL-USDT", "bars": 1600, "profile": profile})),
            )
            .await;
            assert_eq!(st_bt, StatusCode::OK);
            assert_eq!(bt["pair"], "SOL-USDT");
            assert_eq!(bt["warmupReady"], json!(true));
            assert!(bt["metrics"]["finalUsd"].as_f64().is_some());
        }

        // POST /api/v4/wfo -> 202 RUNNING, poll GET /api/v4/wfo/{job_id} -> COMPLETED
        let (st_start, wfo_start) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/wfo",
            "tok-e2e",
            Some(json!({"pair": "SOL-USDT", "bars": 1600})),
        )
        .await;
        assert_eq!(st_start, StatusCode::ACCEPTED);
        let job_id = wfo_start["jobId"].as_str().unwrap().to_string();

        let mut completed = false;
        for _ in 0..80 {
            let (st_poll, poll) = authed_req(
                router(state.clone()),
                "GET",
                &format!("/api/v4/wfo/{job_id}"),
                "tok-e2e",
                None,
            )
            .await;
            assert_eq!(st_poll, StatusCode::OK);
            if poll["status"] == "COMPLETED" {
                assert!(poll["result"]["folds"].is_array());
                assert!(poll["result"]["oosEquityCurve"].is_array());
                completed = true;
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        }
        assert!(completed, "WFO background job did not reach COMPLETED within timeout");

        if let Ok(mut s) = std::net::TcpStream::connect(addr) {
            let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        let _ = srv.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn minor_iter2_fixes_status_solana_is_eoa_null_and_default_target_vol_and_signal_profile() {
        let env_text = "MODE=PAPER\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=tok-minor\r\nNETWORK=solana\r\nCHAIN_ID=solana-mainnet\r\nOKX_API_BASE=http://127.0.0.1:9\r\nKRAKEN_API_BASE=http://127.0.0.1:9\r\n";
        let state = state_with_env(env_text);
        let rt = state.runtime_v3.read().await.clone();
        assert!((rt.target_vol_pct - 18.0).abs() < 1e-9);

        let (st, status_json) = authed_req(
            router(state),
            "GET",
            "/api/status?network=solana",
            "tok-minor",
            None,
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        assert!(status_json["wallet"]["address"].is_null());
        assert!(
            status_json["wallet"]["isEoa"].is_null(),
            "wallet.isEoa must be null when Solana WALLET_ADDRESS is unset"
        );

        let (cfg_trend, _) = configure_strategy_for_profile(Some("TREND_ONLY"), 18.0, 0.35);
        assert!(cfg_trend.mr_chop_min > 500.0);
        let (cfg_mr, _) = configure_strategy_for_profile(Some("RANGE_MR"), 18.0, 0.35);
        assert!(cfg_mr.trend_z_trend_min > 500.0);
    }
}
