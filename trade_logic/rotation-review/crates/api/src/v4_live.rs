//! V4 REST API Handlers (Feature #13):
//! - `GET  /api/v4/signal?pair=&network=`
//! - `GET  /api/v4/portfolio`
//! - `GET  /api/v4/portfolio/presets` (3 preset Crypto+Tech, mặc định `CRYPTO_TECH_CORE`, không GLD/SLV)
//! - `POST /api/v4/portfolio/evaluate-basket` (Pair Selection Advisor)
//! - `POST /api/v4/backtest` (100..=17520 bars; chỉ `ROTATION_1D` (mặc định) | `DONCHIAN_4H`;
//!   mọi chiến lược V4 1H cũ trả 400 `strategy_retired`). V4.2 mặc định rotation: rebalance 14 ngày,
//!   portfolio target vol 0.28, DD brake k=3.0/floor=0.40, `minWeightDelta=0.05`.
//! - `POST /api/v4/wfo` (410 Gone `strategy_retired` — WFO chỉ dành cho V4 1H cũ đã xóa)
//! - `GET  /api/v4/wfo/{job_id}` (đọc trạng thái job cũ nếu có)
//! - `GET  /api/orders?pair=&limit=` (with `txHashShort`, `explorerUrl`, top-level `explorer`)

use std::collections::{BTreeMap, BTreeSet};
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
use engine::v4_backtest::{
    V4BacktestMetrics, V4BacktestResult, V4EquityPoint, V4RegimeAttribution,
};
use engine::v4_basket::{
    default_portfolio_preset, evaluate_basket, portfolio_presets, AssetSector,
    PRESET_CRYPTO_TECH_CORE,
};
use engine::v4_features::{CandleBar, V4_WARMUP_BARS};
use engine::v4_donchian::{
    resample_4h_to_daily_series, run_donchian_4h_backtest, Donchian4HConfig, DONCHIAN_WARMUP_BARS,
};
use engine::v4_rotation::{
    align_daily_series, run_rotation_backtest, AlignedDailyMatrix, RotationBacktestConfig,
    RotationBacktestResult, RotationSeries, ROTATION_WARMUP_DAYS,
};
use engine::v4_sizing::V4SizingConfig;
use engine::v4_strategy::{V4Strategy, V4StrategyConfig};
use engine::v4_wfo::V4WfoResult;

use crate::app::{
    bad_gateway, bad_request, blocking, ok_json, require_token, server_error, serve_cached,
    ActiveWfoJob, AppState,
};
use crate::feeds::{self, normalize_trading_pair, DailySeries};
use crate::v4_worker::{V4PairWorkerState, DEFAULT_INITIAL_EQUITY_USD};

const MIN_BACKTEST_BARS: usize = 100;
const MAX_BACKTEST_BARS: usize = 17_520;

/// Trần số mã trong một rổ backtest rotation (spec cho phép 20–30 mã; chặn trên để bảo RAM/API).
const ROTATION_MAX_SYMBOLS: usize = 40;
/// Số nến 1D tối đa (~5 năm UTC).
const ROTATION_MAX_DAILY_BARS: usize = 1_825;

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
    let conn_opt = if db_path.is_file() {
        let conn = db::open_file(&db_path).map_err(|e| format!("DB_OPEN: {e}"))?;
        let _ = db::migrate(&conn);
        Some(conn)
    } else {
        None
    };

    let active_net = rt.network_enum().as_str();
    let (active_pair, _, _) = normalize_trading_pair(&rt.trading_pair);
    let summary = crate::v4_worker::compute_live_portfolio_summary(
        state,
        conn_opt.as_ref(),
        active_net,
        active_pair,
        None,
    )?;

    Ok(json!({
        "network": active_net,
        "mode": state.config.mode.as_str(),
        "equityUsd": summary.portfolio_equity_usd,
        "peakEquityUsd": summary.portfolio_peak_equity_usd,
        "drawdownPct": summary.drawdown_pct,
        "cashUsd": summary.cash_usd,
        "deployedUsd": summary.deployed_usd,
        "totalPnlUsd": summary.total_pnl_usd,
        "totalPnlPct": summary.total_pnl_pct,
        "pairs": summary.pairs_json,
        "rotationPlan": summary.rotation_plan,
    }))
}

// ───────────────────────────── GET /api/v4/portfolio/presets ─────────────────────────────

/// Cấu hình mặc định mà Advisor gợi ý cho mọi rổ (spec §2.3: luôn gợi ý `top_k = 3`,
/// `crypto_max_slots = 1`, `tech_max_slots = 3`; V4.2 lấy rebalance/target vol/`minWeightDelta`
/// trực tiếp từ preset mặc định `CRYPTO_TECH_CORE` trong `v4_basket` để không lệch engine).
fn suggested_rotation_config_json() -> Value {
    let preset = default_portfolio_preset();
    json!({
        "topK": preset.top_k,
        "bufferK": preset.buffer_k,
        "cryptoMaxSlots": preset.sector_caps.get(&AssetSector::Crypto).copied().unwrap_or(1),
        "techMaxSlots": preset.sector_caps.get(&AssetSector::Tech).copied().unwrap_or(3),
        "rebalanceDays": preset.rebalance_days,
        "portfolioTargetVol": preset.portfolio_target_vol,
        "minWeightDelta": preset.min_weight_delta,
    })
}

pub(crate) fn portfolio_presets_payload() -> Value {
    json!({
        "default": PRESET_CRYPTO_TECH_CORE,
        "presets": portfolio_presets(),
        "suggestedConfig": suggested_rotation_config_json(),
    })
}

/// `GET /api/v4/portfolio/presets` — 3 preset cài sẵn (KHÔNG GLD/SLV), mặc định `CRYPTO_TECH_CORE`.
pub async fn v4_portfolio_presets_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }
    ok_json(portfolio_presets_payload())
}

// ───────────────────────── POST /api/v4/portfolio/evaluate-basket ─────────────────────────

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EvaluateBasketRequest {
    /// Danh sách cặp/mã người dùng đang chọn (cặp DEX `BTC-USDT`, ticker trần `NVDA`, tokenized `NVDAX-USDT`).
    #[serde(default)]
    pub pairs: Vec<String>,
}

pub(crate) fn evaluate_basket_payload(pairs: &[String]) -> Value {
    let evaluation = evaluate_basket(pairs);
    let mut value = serde_json::to_value(&evaluation).unwrap_or_else(|_| json!({}));
    if let Some(obj) = value.as_object_mut() {
        obj.insert(
            "suggestedConfig".to_string(),
            suggested_rotation_config_json(),
        );
    }
    value
}

/// `POST /api/v4/portfolio/evaluate-basket` — Pair Selection Advisor (spec §2.2): chấm điểm cấu trúc
/// rổ (`optimal` | `warning` | `unbalanced`) bằng logic engine, kèm cấu hình gợi ý.
pub async fn v4_portfolio_evaluate_basket_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(req): Json<EvaluateBasketRequest>,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }
    ok_json(evaluate_basket_payload(&req.pairs))
}

// ───────────────────────────── POST /api/v4/backtest ─────────────────────────────

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BacktestRequest {
    pub pair: Option<String>,
    /// Nhiều cặp cùng lúc (portfolio equal-weight, chia vốn đều). Nếu có thì ưu tiên hơn `pair`.
    #[serde(default, alias = "pairs")]
    pub pairs: Option<Vec<String>>,
    pub bars: Option<usize>,
    #[serde(alias = "initial_capital_usd")]
    pub initial_capital_usd: Option<f64>,
    #[serde(alias = "target_vol_pct")]
    pub target_vol_pct: Option<f64>,
    #[serde(alias = "kelly_fraction")]
    pub kelly_fraction: Option<f64>,
    pub profile: Option<String>,
    /// Multi-asset rotation (spec §4.2). `preset` = id rổ cài sẵn; khi `pairs` rỗng thì resolve từ preset.
    pub preset: Option<String>,
    /// `"equal_weight" | "rotation"` (mặc định `"rotation"` — spec §4.2).
    #[serde(alias = "allocation_mode")]
    pub allocation_mode: Option<String>,
    /// `"ROTATION_1D" | "DONCHIAN_4H"` (tên chiến lược cũ trả 400 `strategy_retired`).
    #[serde(alias = "strategy_preset")]
    pub strategy_preset: Option<String>,
    #[serde(alias = "rebalance_days")]
    pub rebalance_days: Option<usize>,
    #[serde(alias = "top_k")]
    pub top_k: Option<usize>,
    #[serde(alias = "buffer_k")]
    pub buffer_k: Option<usize>,
    #[serde(alias = "crypto_max_slots")]
    pub crypto_max_slots: Option<usize>,
    #[serde(alias = "tech_max_slots")]
    pub tech_max_slots: Option<usize>,
    #[serde(alias = "portfolio_target_vol")]
    pub portfolio_target_vol: Option<f64>,
    /// V4.2 vùng đệm rebalance (mặc định `0.05`, hợp lệ `0.0..=0.5`): bỏ qua điều chỉnh tỷ trọng
    /// dương khi `|target - current| <= minWeightDelta`; lệnh thoát về 0 luôn thực thi ngay.
    #[serde(alias = "min_weight_delta")]
    pub min_weight_delta: Option<f64>,
    /// Trần drawdown danh mục (mặc định 0.25); V4.2 chỉ phát cảnh báo `PORTFOLIO_DD_LIMIT`,
    /// KHÔNG halt / bán sạch về cash (`breadth_scale` + `dd_scale` tự co giãn tỷ trọng).
    #[serde(alias = "max_portfolio_dd")]
    pub max_portfolio_dd: Option<f64>,
}

/// Thông báo cố định khi client gửi chiến lược cũ đã bị xóa khỏi API.
pub(crate) const STRATEGY_RETIRED_MESSAGE: &str =
    "Chiến lược cũ đã bị xóa — dùng ROTATION_1D hoặc DONCHIAN_4H";

/// Các tên chiến lược cũ đã bị xóa (không còn được public API phục vụ).
fn is_retired_strategy_name(raw: &str) -> bool {
    matches!(
        raw.trim().to_ascii_uppercase().as_str(),
        "V4_AUTO"
            | "V4_TREND_RIDER"
            | "TREND_RIDER"
            | "TREND_UP"
            | "TREND_ONLY"
            | "RANGE_MR"
            | "HYBRID"
            | "GRID"
            | "V2"
            | "V3"
    )
}

/// 400 `strategy_retired` — giữ format `{error, detail}` của `bad_request` và thêm `message`.
pub(crate) fn strategy_retired_response() -> Response {
    (
        StatusCode::BAD_REQUEST,
        Json(json!({
            "error": "strategy_retired",
            "message": STRATEGY_RETIRED_MESSAGE,
            "detail": STRATEGY_RETIRED_MESSAGE,
        })),
    )
        .into_response()
}

/// 410 Gone `strategy_retired` cho route chiến lược cũ đã xóa (WFO, V3 signal/backtest).
pub(crate) fn strategy_retired_gone_response() -> Response {
    (
        StatusCode::GONE,
        Json(json!({
            "error": "strategy_retired",
            "message": STRATEGY_RETIRED_MESSAGE,
            "detail": STRATEGY_RETIRED_MESSAGE,
        })),
    )
        .into_response()
}

/// Chặn sớm mọi request gửi tên chiến lược cũ qua `profile` hoặc `strategyPreset`.
fn reject_retired_strategy_fields(req: &BacktestRequest) -> Result<(), Response> {
    for raw in [req.profile.as_deref(), req.strategy_preset.as_deref()]
        .into_iter()
        .flatten()
    {
        if is_retired_strategy_name(raw) {
            return Err(strategy_retired_response());
        }
    }
    Ok(())
}

/// Một request backtest rotation 1D đa tài sản đã chuẩn hoá (spec §4.2).
#[derive(Debug, Clone)]
struct RotationRequestPlan {
    /// Symbol nguyên văn người gửi (để hiện lại trong `pairs` và log lỗi).
    pairs: Vec<String>,
    preset_id: Option<String>,
    allocation_mode: String,
    strategy_preset: String,
    bars: usize,
    cfg: RotationBacktestConfig,
}

impl RotationRequestPlan {
    /// Echo cấu hình rotation (V4.2: kèm `minWeightDelta`, `breadthFullThreshold`, `breadthFloor`,
    /// `ddBrakeK`, `ddBrakeFloor`; giữ `maxPortfolioDd`/`ddHaltBudgetFrac` để tương thích client cũ).
    fn echo(&self) -> Value {
        let port_cfg = self.cfg.to_portfolio_config();
        json!({
            "topK": self.cfg.top_k,
            "bufferK": self.cfg.buffer_k,
            "rebalanceDays": self.cfg.rebalance_days,
            "cryptoMaxSlots": self.cfg.crypto_max_slots,
            "techMaxSlots": self.cfg.tech_max_slots,
            "otherMaxSlots": self.cfg.other_max_slots,
            "portfolioTargetVol": self.cfg.portfolio_target_vol,
            "minWeightDelta": self.cfg.min_weight_delta,
            "ddBrakeStart": self.cfg.dd_brake_start,
            "ddBrakeK": self.cfg.dd_brake_k,
            "ddBrakeFloor": self.cfg.dd_brake_floor,
            "breadthFullThreshold": port_cfg.breadth_full_threshold,
            "breadthFloor": port_cfg.breadth_floor,
            "maxPortfolioDd": self.cfg.max_portfolio_dd,
            "ddHaltBudgetFrac": self.cfg.dd_halt_budget_frac,
            "ddRearmConfirmDays": self.cfg.dd_rearm_confirm_days,
            "ddRearmMaxDays": self.cfg.dd_rearm_max_days,
            "costBpsPerSide": self.cfg.cost_bps_per_side,
        })
    }
}

/// Chuẩn hoá request thành plan backtest `ROTATION_1D` (mặc định) hoặc `DONCHIAN_4H`.
///
/// V4.2 defaults khi không preset: rebalance 14 ngày, target vol 0.28, DD brake k=3.0/floor=0.40,
/// `min_weight_delta=0.05`. Có preset thì ưu tiên giá trị preset từ `v4_basket` (request vẫn đè được).
///
/// Public API chỉ còn 2 chiến lược canonical; không có nhánh V4 1H legacy. Tên chiến lược cũ ở
/// `profile` hoặc `strategyPreset` trả 400 `strategy_retired`. Request không truyền
/// `profile`/`strategyPreset` mặc định chạy rotation 1D (kể cả single pair Crypto).
fn resolve_rotation_request(req: &BacktestRequest) -> Result<RotationRequestPlan, Response> {
    reject_retired_strategy_fields(req)?;
    let profile_canonical = match req
        .profile
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_uppercase)
    {
        Some(name) if matches!(name.as_str(), "ROTATION_1D" | "DONCHIAN_4H") => Some(name),
        Some(name) => {
            return Err(bad_request(
                "invalid_profile",
                format!("profile='{name}' không hợp lệ (chỉ ROTATION_1D hoặc DONCHIAN_4H)"),
            ))
        }
        None => None,
    };
    let preset_id = req
        .preset
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.to_ascii_uppercase());
    let presets = portfolio_presets();
    let preset = match preset_id.as_deref() {
        Some(id) => match presets.iter().find(|p| p.id == id) {
            Some(p) => Some(p.clone()),
            None => {
                return Err(bad_request(
                    "invalid_preset",
                    format!(
                        "preset='{id}' không tồn tại (hợp lệ: CRYPTO_TECH_CORE | CRYPTO_TECH_EXPANDED | CRYPTO_4H_TREND_ONLY)"
                    ),
                ))
            }
        },
        None => None,
    };

    let pairs: Vec<String> = req
        .pairs
        .as_ref()
        .filter(|v| !v.is_empty())
        .cloned()
        .unwrap_or_else(|| req.pair.iter().cloned().collect());
    // KHÔNG bỏ im lặng entry rỗng/lạ: mọi entry do người dùng gửi đều được kiểm tra ở dưới và từ chối 400.
    let mut deduped: Vec<String> = Vec::with_capacity(pairs.len());
    for pair in pairs {
        let key = pair.trim().to_ascii_uppercase();
        if !deduped.iter().any(|p| p.trim().to_ascii_uppercase() == key) {
            deduped.push(pair);
        }
    }
    let pairs = if deduped.is_empty() {
        preset.as_ref().map(|p| p.pairs.clone()).unwrap_or_default()
    } else {
        deduped
    };

    let normalize_lower = |raw: &str| raw.trim().to_ascii_lowercase();
    let mut allocation_mode = match req.allocation_mode.as_deref().map(normalize_lower) {
        Some(mode) if mode == "equal_weight" || mode == "rotation" => mode,
        Some(mode) => {
            return Err(bad_request(
                "invalid_allocation_mode",
                format!("allocationMode='{mode}' không hợp lệ (chỉ 'equal_weight' hoặc 'rotation')"),
            ))
        }
        None => preset
            .as_ref()
            .map(|p| p.allocation_mode.clone())
            .unwrap_or_else(|| "rotation".to_string()),
    };
    let strategy_preset = match req
        .strategy_preset
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_ascii_uppercase)
    {
        Some(name) if is_retired_strategy_name(&name) => {
            return Err(strategy_retired_response())
        }
        Some(name) if matches!(name.as_str(), "ROTATION_1D" | "DONCHIAN_4H") => name,
        Some(name) => {
            return Err(bad_request(
                "invalid_strategy_preset",
                format!("strategyPreset='{name}' không hợp lệ (chỉ ROTATION_1D | DONCHIAN_4H)"),
            ))
        }
        None => preset
            .as_ref()
            .map(|p| p.strategy_preset.clone())
            .or(profile_canonical)
            .unwrap_or_else(|| "ROTATION_1D".to_string()),
    };
    if strategy_preset == "DONCHIAN_4H" && req.allocation_mode.is_none() {
        // Donchian 4H là chiến lược Crypto EW (preset CRYPTO_4H_TREND_ONLY khai báo equal_weight).
        allocation_mode = "equal_weight".to_string();
    }

    let donchian = strategy_preset == "DONCHIAN_4H";

    if pairs.is_empty() {
        return Err(bad_request(
            "invalid_pair",
            "Cần chọn ít nhất một cặp/mã hợp lệ (hoặc một preset)",
        ));
    }
    if pairs.len() > ROTATION_MAX_SYMBOLS {
        return Err(bad_request(
            "too_many_pairs",
            format!("Rổ {} mã vượt trần {} (bảo vệ RAM Intel N6000 4GB và hạn mức API)", pairs.len(), ROTATION_MAX_SYMBOLS),
        ));
    }
    for pair in &pairs {
        match feeds::daily_symbol(pair) {
            Ok(ds) => {
                if donchian && ds.sector != AssetSector::Crypto {
                    return Err(bad_request(
                        "invalid_pair",
                        format!("DONCHIAN_4H chỉ hỗ trợ Crypto 24/7; '{pair}' không phải Crypto"),
                    ));
                }
            }
            Err(detail) => return Err(bad_request("invalid_pair", detail)),
        }
    }

    let sector_cap = |sector: AssetSector, fallback: usize| -> usize {
        preset
            .as_ref()
            .and_then(|p| p.sector_caps.get(&sector).copied())
            .unwrap_or(fallback)
    };
    let preset_u = |req_value: Option<usize>, preset_value: Option<usize>, fallback: usize| -> usize {
        req_value.or(preset_value).unwrap_or(fallback)
    };
    // Mọi mặc định V4.2 lấy từ `RotationBacktestConfig::default()` để API và engine không lệch nhau:
    // rebalance 14 ngày, target vol 0.28, dd_brake_k 3.0, dd_brake_floor 0.40, min_weight_delta 0.05.
    let defaults = RotationBacktestConfig::default();
    let target_vol = req
        .portfolio_target_vol
        .filter(|v| v.is_finite() && *v > 0.0)
        .or_else(|| preset.as_ref().map(|p| p.portfolio_target_vol))
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(defaults.portfolio_target_vol)
        .clamp(0.05, 1.0);
    let min_weight_delta = match req.min_weight_delta {
        Some(v) if !v.is_finite() || !(0.0..=0.5).contains(&v) => {
            return Err(bad_request(
                "invalid_min_weight_delta",
                format!("minWeightDelta={v} phải nằm trong 0.0..=0.5"),
            ));
        }
        Some(v) => v,
        None => preset
            .as_ref()
            .map(|p| p.min_weight_delta)
            .filter(|v| v.is_finite() && (0.0..=0.5).contains(v))
            .unwrap_or(defaults.min_weight_delta),
    };
    let cfg = RotationBacktestConfig {
        initial_capital_usd: req
            .initial_capital_usd
            .filter(|v| v.is_finite() && *v >= 10.0)
            .unwrap_or(DEFAULT_INITIAL_EQUITY_USD),
        warmup_days: ROTATION_WARMUP_DAYS,
        rebalance_days: preset_u(
            req.rebalance_days,
            preset.as_ref().map(|p| p.rebalance_days),
            defaults.rebalance_days,
        )
        .clamp(1, 90),
        top_k: preset_u(req.top_k, preset.as_ref().map(|p| p.top_k), defaults.top_k).clamp(1, 10),
        buffer_k: preset_u(req.buffer_k, preset.as_ref().map(|p| p.buffer_k), defaults.buffer_k)
            .clamp(0, 10),
        crypto_max_slots: req
            .crypto_max_slots
            .unwrap_or_else(|| sector_cap(AssetSector::Crypto, 1))
            .min(10),
        tech_max_slots: req
            .tech_max_slots
            .unwrap_or_else(|| sector_cap(AssetSector::Tech, 3))
            .min(10),
        other_max_slots: sector_cap(AssetSector::Other, 1).min(10),
        min_rs_threshold: 0.0,
        max_pair_weight: 0.40,
        max_total_exposure: 0.95,
        portfolio_target_vol: target_vol,
        dd_brake_start: defaults.dd_brake_start,
        dd_brake_k: defaults.dd_brake_k,
        dd_brake_floor: defaults.dd_brake_floor,
        max_portfolio_dd: req
            .max_portfolio_dd
            .filter(|v| v.is_finite())
            .unwrap_or(defaults.max_portfolio_dd)
            .clamp(0.05, 0.50),
        min_weight_delta,
        dd_halt_budget_frac: defaults.dd_halt_budget_frac,
        dd_rearm_confirm_days: defaults.dd_rearm_confirm_days,
        dd_rearm_max_days: defaults.dd_rearm_max_days,
        cost_bps_per_side: defaults.cost_bps_per_side,
    };
    let bars = req.bars.unwrap_or(ROTATION_MAX_DAILY_BARS).min(ROTATION_MAX_DAILY_BARS);

    Ok(RotationRequestPlan {
        pairs,
        preset_id,
        allocation_mode,
        strategy_preset,
        bars,
        cfg,
    })
}

/// Chỉ số buy-and-hold chia vốn đều trên lưới ngày chung (mốc gốc = `start_idx`).
fn equal_weight_buy_hold_index(matrix: &AlignedDailyMatrix, start_idx: usize, day_idx: usize) -> f64 {
    let mut sum = 0.0_f64;
    let mut count = 0usize;
    for sym in 0..matrix.symbols.len() {
        if let (Some(base), Some(now)) = (matrix.closes[start_idx][sym], matrix.closes[day_idx][sym]) {
            if base.is_finite() && base > 0.0 && now.is_finite() && now > 0.0 {
                sum += now / base;
                count += 1;
            }
        }
    }
    if count == 0 { 1.0 } else { sum / count as f64 }
}

/// Dựng payload backtest rotation 1D tương thích dashboard (hàm THUẦN — test offline được).
fn build_rotation_backtest_response(
    result: &RotationBacktestResult,
    matrix: &AlignedDailyMatrix,
    plan: &RotationRequestPlan,
    symbols: &[String],
    candles_loaded: usize,
    degraded: bool,
    sources: BTreeSet<String>,
    notes: Vec<String>,
) -> Value {
    let m = &result.metrics;
    let warmup_ready = !result.equity_curve.is_empty();
    let start_idx = result
        .equity_curve
        .first()
        .and_then(|p| matrix.days_ms.iter().position(|day| *day == p.ts_ms));

    let curve: Vec<Value> = result
        .equity_curve
        .iter()
        .enumerate()
        .map(|(offset, point)| {
            let day_idx = start_idx.map(|start| start + offset);
            let aligned = day_idx
                .filter(|idx| matrix.days_ms.get(*idx) == Some(&point.ts_ms))
                .zip(start_idx);
            let buy_hold = aligned
                .map(|(day, start)| equal_weight_buy_hold_index(matrix, start, day))
                .unwrap_or(1.0)
                * m.initial_usd;
            json!({
                "ts": point.ts_ms,
                "v4EquityUsd": finite_or(point.equity_usd, m.initial_usd),
                "buyHoldEquityUsd": finite_or(buy_hold, m.initial_usd),
                "drawdownPct": finite_or(point.drawdown_pct, 0.0),
                "cashWeight": finite_or(point.cash_weight, 0.0),
            })
        })
        .collect();

    let trades: Vec<Value> = result
        .trades
        .iter()
        .map(|t| {
            json!({
                "ts": t.ts_ms,
                "entryTime": t.ts_ms,
                "time": t.ts_ms,
                "symbol": t.symbol,
                "pair": t.symbol,
                "side": t.side,
                "notionalUsd": finite_or(t.notional_usd, 0.0),
                "weightDelta": finite_or(t.weight_delta, 0.0),
                "costUsd": finite_or(t.cost_usd, 0.0),
                "feeUsd": finite_or(t.cost_usd, 0.0),
                "reason": t.reason,
            })
        })
        .collect();

    // Tóm tắt mỗi kỳ rebalance (không gộp chân PROTECTIVE_EXIT của Cash Shield hằng ngày).
    let mut rebalance_map: BTreeMap<i64, (usize, f64, f64)> = BTreeMap::new();
    for trade in &result.trades {
        if trade.reason == "PROTECTIVE_EXIT" {
            continue;
        }
        let entry = rebalance_map.entry(trade.ts_ms).or_insert((0, 0.0, 0.0));
        entry.0 += 1;
        entry.1 += trade.notional_usd;
        entry.2 += trade.cost_usd;
    }
    let rebalances: Vec<Value> = rebalance_map
        .into_iter()
        .map(|(ts, (trade_count, turnover, cost))| {
            json!({
                "ts": ts,
                "time": ts,
                "tradesCount": trade_count,
                "turnoverUsd": finite_or(turnover, 0.0),
                "costUsd": finite_or(cost, 0.0),
            })
        })
        .collect();

    let last_buy_hold = curve
        .last()
        .and_then(|p| p.get("buyHoldEquityUsd"))
        .and_then(Value::as_f64)
        .unwrap_or(m.initial_usd);
    let buy_hold_return_pct = if m.initial_usd > 0.0 {
        (last_buy_hold / m.initial_usd - 1.0) * 100.0
    } else {
        0.0
    };
    let calmar = if m.max_dd_pct > 1e-9 {
        m.apr_pct / m.max_dd_pct
    } else if m.apr_pct > 0.0 {
        99.99
    } else {
        0.0
    };
    let yearly_returns: Vec<Value> = result
        .yearly_returns
        .iter()
        .map(|(year, pct)| json!({"year": year, "returnPct": finite_or(*pct, 0.0)}))
        .collect();

    let mut all_notes = result.notes.clone();
    all_notes.extend(notes);
    let mut notes = all_notes;
    let is_donchian = plan.strategy_preset == "DONCHIAN_4H";
    let warmup_required = if is_donchian { DONCHIAN_WARMUP_BARS } else { ROTATION_WARMUP_DAYS };
    if !warmup_ready {
        if is_donchian {
            notes.push(format!(
                "warmup: cần hơn {DONCHIAN_WARMUP_BARS} nến 4H mỗi mã để Donchian/EMA/ATR sẵn sàng"
            ));
        } else {
            notes.push(format!(
                "warmup: cần hơn {ROTATION_WARMUP_DAYS} ngày UTC đồng bộ, đang có {} ngày",
                matrix.days_ms.len()
            ));
        }
    }

    json!({
        "mode": "rotation",
        "pair": format!("{} tài sản", symbols.len()),
        "pairs": plan.pairs,
        "symbols": symbols,
        "preset": plan.preset_id,
        "allocationMode": plan.allocation_mode,
        "strategyPreset": plan.strategy_preset,
        "timeframe": if is_donchian { "4H" } else { "1D" },
        "bars": plan.bars,
        "candlesLoaded": candles_loaded,
        "warmupRequired": warmup_required,
        "warmupReady": warmup_ready,
        "degraded": degraded,
        "sources": sources,
        "notes": notes,
        "alerts": result.alerts,
        "metrics": {
            "initialUsd": finite_or(m.initial_usd, 1_000.0),
            "finalUsd": finite_or(m.final_usd, 1_000.0),
            "totalReturnPct": finite_or(m.total_return_pct, 0.0),
            "aprPct": finite_or(m.apr_pct, 0.0),
            "maxDdPct": finite_or(m.max_dd_pct, 0.0),
            "calmar": finite_opt(calmar),
            "sharpe": finite_opt(m.sharpe),
            "profitFactor": Value::Null,
            "winRatePct": Value::Null,
            "tradesCount": m.trades_count,
            "avgHoldHours": Value::Null,
            "rebalanceCount": m.rebalance_count,
            "feesPaidUsd": finite_or(m.fees_paid_usd, 0.0),
            "buyHoldReturnPct": finite_or(buy_hold_return_pct, 0.0),
        },
        "equityCurve": curve,
        "regimeAttribution": [],
        "trades": trades,
        "rebalances": rebalances,
        "yearlyReturns": yearly_returns,
        "config": plan.echo(),
    })
}

/// Chạy backtest rotation 1D đa tài sản: tải nến 1D (Crypto OKX + Tech Yahoo, có cache SQLite) với
/// tối đa [`feeds::FETCH_MAX_CONCURRENCY`] kết nối song song + stagger 150–250ms qua helper dùng chung
/// [`feeds::run_bounded_staggered`] (có test riêng), rồi chạy engine rotation.
async fn run_rotation_backtest_request(state: AppState, plan: RotationRequestPlan) -> Response {
    let now_ms = state.now_ms();
    let db_path = state.db_path();
    let bars = plan.bars;
    let feeds = Arc::clone(&state.feeds);
    let fetched = feeds::run_bounded_staggered(
        plan.pairs.clone(),
        feeds::FETCH_MAX_CONCURRENCY,
        move |_, raw| {
            let feeds = Arc::clone(&feeds);
            let db_path = db_path.clone();
            tokio::task::spawn_blocking(move || feeds.daily_candles_cached(&db_path, &raw, bars, now_ms))
        },
    )
    .await;
    let handles = match fetched {
        Ok(handles) => handles,
        Err(err) => return server_error("v4_backtest_join", err),
    };

    let mut series: Vec<RotationSeries> = Vec::new();
    let mut symbols: Vec<String> = Vec::new();
    let mut sources: BTreeSet<String> = BTreeSet::new();
    let mut notes: Vec<String> = Vec::new();
    let mut degraded = false;
    let mut candles_loaded = 0usize;
    for (raw, outcome) in plan.pairs.iter().zip(handles) {
        // Việc nặng bị huỷ/panic ⇒ 500 như trước; lỗi MỖI mã (mạng) chỉ đánh dấu `degraded` + note.
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(err) => return server_error("v4_backtest_join", err.to_string()),
        };
        let ds: DailySeries = match outcome {
            Ok(ds) => ds,
            Err(err) => {
                degraded = true;
                notes.push(format!("{raw}: không tải được nến 1D ({err})"));
                continue;
            }
        };
        sources.insert(ds.source.to_string());
        if ds.degraded || ds.stale {
            degraded = true;
            if ds.stale {
                notes.push(format!("{raw}: dữ liệu 1D stale (Crypto > 36h / Tech > 5 ngày)"));
            }
        }
        notes.extend(ds.notes.iter().cloned());
        if ds.candles.is_empty() {
            degraded = true;
            notes.push(format!("{raw}: nguồn không trả nến 1D đã đóng"));
            continue;
        }
        candles_loaded = candles_loaded.max(ds.candles.len());
        symbols.push(ds.symbol.clone());
        series.push(RotationSeries {
            symbol: ds.symbol.clone(),
            candles: ds
                .candles
                .iter()
                .map(|c| CandleBar {
                    ts_ms: c.ts_ms,
                    open: c.open,
                    high: c.high,
                    low: c.low,
                    close: c.close,
                    volume: c.volume,
                })
                .collect(),
        });
    }
    if series.is_empty() {
        return bad_gateway(
            "rotation_feed_error",
            "không tải được nến 1D đã đóng cho mã nào trong rổ",
        );
    }

    match blocking("api_v4_rotation_backtest", move || {
        let result = run_rotation_backtest(&series, &plan.cfg);
        let matrix = align_daily_series(&series);
        build_rotation_backtest_response(
            &result,
            &matrix,
            &plan,
            &symbols,
            candles_loaded,
            degraded,
            sources,
            notes,
        )
    })
    .await
    {
        Ok(payload) => ok_json(payload),
        Err(err) => server_error("v4_backtest_join", err),
    }
}

/// Chạy backtest Donchian 4H (Crypto-only, Crypto EW) cho preset `CRYPTO_4H_TREND_ONLY` / request
/// `strategyPreset = "DONCHIAN_4H"` (spec §2.2/§4.2). Nến 4H lấy từ OKX (fallback Kraken) qua cache
/// SQLite, tải song song giới hạn [`feeds::FETCH_MAX_CONCURRENCY`] + stagger như rotation 1D.
async fn run_donchian_4h_backtest_request(state: AppState, plan: RotationRequestPlan) -> Response {
    let now_ms = state.now_ms();
    let db_path = state.db_path();
    // `bars` của request là số ngày (UI chọn 365..1825 ngày); 1 ngày = 6 nến 4H.
    let bars_4h = plan.bars.saturating_mul(6).clamp(100, 12_000);
    let feeds = Arc::clone(&state.feeds);
    let fetched = feeds::run_bounded_staggered(
        plan.pairs.clone(),
        feeds::FETCH_MAX_CONCURRENCY,
        move |_, raw| {
            let feeds = Arc::clone(&feeds);
            let db_path = db_path.clone();
            tokio::task::spawn_blocking(move || -> Result<(String, Vec<feeds::Candle>, Vec<String>, bool), String> {
                let res = feeds.consensus_candles_cached(
                    &db_path,
                    "donchian_backtest",
                    &raw,
                    "4H",
                    bars_4h,
                    100.0,
                    now_ms,
                )?;
                Ok((
                    raw,
                    res.candles,
                    res.sources.iter().map(|s| s.to_string()).collect(),
                    res.degraded,
                ))
            })
        },
    )
    .await;
    let handles = match fetched {
        Ok(handles) => handles,
        Err(err) => return server_error("v4_backtest_join", err),
    };

    let mut series: Vec<RotationSeries> = Vec::new();
    let mut symbols: Vec<String> = Vec::new();
    let mut sources: BTreeSet<String> = BTreeSet::new();
    let mut notes: Vec<String> = Vec::new();
    let mut degraded = false;
    let mut candles_loaded = 0usize;
    for (raw, outcome) in plan.pairs.iter().zip(handles) {
        let outcome = match outcome {
            Ok(outcome) => outcome,
            Err(err) => return server_error("v4_backtest_join", err.to_string()),
        };
        let (_, candles, pair_sources, pair_degraded) = match outcome {
            Ok(v) => v,
            Err(err) => {
                degraded = true;
                notes.push(format!("{raw}: không tải được nến 4H ({err})"));
                continue;
            }
        };
        for s in pair_sources {
            sources.insert(s);
        }
        if pair_degraded {
            degraded = true;
            notes.push(format!("{raw}: dữ liệu 4H degraded (chỉ 1 nguồn)"));
        }
        if candles.is_empty() {
            degraded = true;
            notes.push(format!("{raw}: nguồn không trả nến 4H đã đóng"));
            continue;
        }
        candles_loaded = candles_loaded.max(candles.len());
        let symbol = feeds::daily_symbol(raw)
            .map(|ds| ds.symbol)
            .unwrap_or_else(|_| raw.trim().to_ascii_uppercase());
        symbols.push(symbol.clone());
        series.push(RotationSeries {
            symbol,
            candles: candles
                .iter()
                .map(|c| CandleBar {
                    ts_ms: c.ts_ms,
                    open: c.open,
                    high: c.high,
                    low: c.low,
                    close: c.close,
                    volume: c.volume,
                })
                .collect(),
        });
    }
    if series.is_empty() {
        return bad_gateway(
            "donchian_feed_error",
            "không tải được nến 4H đã đóng cho mã Crypto nào trong rổ",
        );
    }

    match blocking("api_v4_donchian_backtest", move || {
        let cfg = Donchian4HConfig {
            initial_capital_usd: plan.cfg.initial_capital_usd,
            cost_bps_per_side: plan.cfg.cost_bps_per_side,
            ..Default::default()
        };
        let result = run_donchian_4h_backtest(&series, &cfg);
        let daily_series = resample_4h_to_daily_series(&series);
        let matrix = align_daily_series(&daily_series);
        build_rotation_backtest_response(
            &result,
            &matrix,
            &plan,
            &symbols,
            candles_loaded,
            degraded,
            sources,
            notes,
        )
    })
    .await
    {
        Ok(payload) => ok_json(payload),
        Err(err) => server_error("v4_backtest_join", err),
    }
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
        "V4_TREND_RIDER" | "TREND_RIDER" => {
            strat_cfg = V4StrategyConfig::v4_2_trend_rider();
        }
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

#[derive(Debug)]
struct PairBacktestRun {
    pair: String,
    res: V4BacktestResult,
    bars_loaded: usize,
    sources: Vec<String>,
    degraded: bool,
    extra_notes: Vec<String>,
}

fn aggregate_portfolio_result(runs: &[PairBacktestRun], bars_want: usize) -> V4BacktestResult {
    if runs.len() == 1 {
        let r = &runs[0];
        let mut res = r.res.clone();
        if r.degraded {
            res.notes.push("feed: dữ liệu nến ở trạng thái degraded".to_string());
        }
        return res;
    }
    let initial: f64 = runs.iter().map(|r| r.res.metrics.initial_usd).sum();
    let final_usd: f64 = runs.iter().map(|r| r.res.metrics.final_usd).sum();
    let fees: f64 = runs.iter().map(|r| r.res.metrics.fees_paid_usd).sum();

    // Align all per-pair equity curves on the union of timestamps (carry-forward missing points).
    let mut all_ts: BTreeSet<i64> = BTreeSet::new();
    for r in runs {
        for pt in &r.res.equity_curve {
            all_ts.insert(pt.ts);
        }
    }
    let mut idx = vec![0usize; runs.len()];
    let mut cur_v4: Vec<f64> = runs.iter().map(|r| r.res.metrics.initial_usd).collect();
    let mut cur_bh: Vec<f64> = runs.iter().map(|r| r.res.metrics.initial_usd).collect();
    let mut curve: Vec<V4EquityPoint> = Vec::with_capacity(all_ts.len());
    let mut peak = initial.max(0.0);
    let mut max_dd = 0.0_f64;
    for ts in all_ts {
        for (i, r) in runs.iter().enumerate() {
            let c = &r.res.equity_curve;
            while idx[i] < c.len() && c[idx[i]].ts <= ts {
                cur_v4[i] = finite_or(c[idx[i]].v4_equity_usd, cur_v4[i]);
                cur_bh[i] = finite_or(c[idx[i]].buy_hold_equity_usd, cur_bh[i]);
                idx[i] += 1;
            }
        }
        let v4: f64 = cur_v4.iter().sum();
        let bh: f64 = cur_bh.iter().sum();
        if v4 > peak {
            peak = v4;
        }
        let dd = if peak > 0.0 { ((peak - v4) / peak * 100.0).max(0.0) } else { 0.0 };
        if dd > max_dd {
            max_dd = dd;
        }
        curve.push(V4EquityPoint {
            ts,
            v4_equity_usd: v4,
            buy_hold_equity_usd: bh,
            drawdown_pct: dd,
        });
    }
    let last_bh = curve
        .last()
        .map(|p| p.buy_hold_equity_usd)
        .unwrap_or(initial);
    let total_return_pct = if initial > 0.0 { (final_usd - initial) / initial * 100.0 } else { 0.0 };
    let buy_hold_return_pct = if initial > 0.0 { (last_bh - initial) / initial * 100.0 } else { 0.0 };
    let warmup_required = runs.iter().map(|r| r.res.warmup_required).max().unwrap_or(V4_WARMUP_BARS);
    let warmup_ready = runs.iter().all(|r| r.res.warmup_ready);
    // Bỏ phần warmup đầu curve trước khi tính APR/Sharpe (đồng nhất với backtest đơn cặp).
    let post_warmup_idx = warmup_required.saturating_sub(1).min(curve.len());
    let post_warmup = &curve[post_warmup_idx..];
    let first_ts = post_warmup.first().map(|p| p.ts).unwrap_or(0);
    let last_ts = post_warmup.last().map(|p| p.ts).unwrap_or(0);
    let hours = ((last_ts - first_ts) as f64 / 3_600_000.0).max(0.0);
    let years = hours / 8_760.0;
    let apr_pct = if initial > 0.0 && final_usd > 0.0 && years >= (1.0 / 365.0) {
        ((final_usd / initial).powf(1.0 / years) - 1.0) * 100.0
    } else {
        0.0
    };
    let apr_pct = if apr_pct.is_finite() { apr_pct.clamp(-100.0, 10_000.0) } else { 0.0 };
    let calmar = if max_dd > 1e-6 {
        apr_pct / max_dd
    } else if apr_pct > 0.0 {
        99.99
    } else {
        0.0
    };

    // Daily Sharpe on post-warmup non-overlapping 24-bar chunks, annualized sqrt(365) — giống v4_backtest.rs.
    let mut daily_rets: Vec<f64> = Vec::new();
    if post_warmup.len() >= 48 {
        let mut prev_eq = post_warmup[0].v4_equity_usd;
        let mut idx = 24usize;
        while idx < post_warmup.len() {
            let eq = post_warmup[idx].v4_equity_usd;
            if prev_eq > 0.0 {
                daily_rets.push(eq / prev_eq - 1.0);
            }
            prev_eq = eq;
            idx += 24;
        }
    }
    let sharpe = if daily_rets.len() >= 2 {
        let mean = daily_rets.iter().sum::<f64>() / daily_rets.len() as f64;
        let var = daily_rets.iter().map(|r| (r - mean).powi(2)).sum::<f64>()
            / (daily_rets.len() - 1) as f64;
        let sd = var.sqrt();
        if sd > 1e-12 { mean / sd * 365.0_f64.sqrt() } else { 0.0 }
    } else {
        0.0
    };

    let trades_count: usize = runs.iter().map(|r| r.res.trades.len()).sum();
    let wins: usize = runs
        .iter()
        .flat_map(|r| r.res.trades.iter())
        .filter(|t| t.net_pnl_usd > 0.0)
        .count();
    let win_rate_pct = if trades_count > 0 { wins as f64 / trades_count as f64 * 100.0 } else { 0.0 };
    let gross_profit: f64 = runs
        .iter()
        .flat_map(|r| r.res.trades.iter())
        .filter(|t| t.net_pnl_usd > 0.0)
        .map(|t| t.net_pnl_usd)
        .sum();
    let gross_loss: f64 = runs
        .iter()
        .flat_map(|r| r.res.trades.iter())
        .filter(|t| t.net_pnl_usd < 0.0)
        .map(|t| -t.net_pnl_usd)
        .sum();
    let profit_factor = if gross_loss > 0.0 { gross_profit / gross_loss } else { 0.0 };
    let total_hold: f64 = runs
        .iter()
        .flat_map(|r| r.res.trades.iter())
        .map(|t| t.hold_hours)
        .sum();
    let avg_hold_hours = if trades_count > 0 { total_hold / trades_count as f64 } else { 0.0 };

    // Combine regime attribution from all runs' trades.
    struct RegAgg { trades: usize, wins: usize, net: f64, sum_pct: f64 }
    let mut reg_map: BTreeMap<String, RegAgg> = BTreeMap::new();
    for r in runs {
        for t in &r.res.trades {
            let e = reg_map.entry(t.entry_regime.clone()).or_insert(RegAgg { trades: 0, wins: 0, net: 0.0, sum_pct: 0.0 });
            e.trades += 1;
            if t.net_pnl_usd > 0.0 { e.wins += 1; }
            e.net += t.net_pnl_usd;
            e.sum_pct += t.pnl_pct;
        }
    }
    let regime_attribution: Vec<V4RegimeAttribution> = reg_map
        .into_iter()
        .map(|(regime, a)| V4RegimeAttribution {
            regime,
            trades: a.trades,
            win_rate_pct: if a.trades > 0 { a.wins as f64 / a.trades as f64 * 100.0 } else { 0.0 },
            net_pnl_usd: a.net,
            avg_return_pct: if a.trades > 0 { a.sum_pct / a.trades as f64 } else { 0.0 },
        })
        .collect();

    let mut notes = vec![format!(
        "Portfolio equal-weight: {} cặp, mỗi cặp nhận ${:.2} vốn ban đầu (tổng ${:.2}); đường vốn gộp theo mốc thời gian chung.",
        runs.len(),
        initial / runs.len() as f64,
        initial
    )];
    for r in runs {
        for n in &r.res.notes {
            notes.push(format!("[{}] {}", r.pair, n));
        }
        if r.degraded {
            notes.push(format!("[{}] feed: dữ liệu nến degraded", r.pair));
        }
    }

    V4BacktestResult {
        pair: format!("{} cặp", runs.len()),
        bars: bars_want,
        warmup_required,
        warmup_ready,
        metrics: V4BacktestMetrics {
            initial_usd: initial,
            final_usd,
            total_return_pct,
            apr_pct,
            max_dd_pct: max_dd,
            calmar,
            sharpe,
            profit_factor,
            win_rate_pct,
            trades_count,
            avg_hold_hours,
            fees_paid_usd: fees,
            buy_hold_return_pct,
        },
        equity_curve: curve,
        regime_attribution,
        trades: Vec::new(),
        notes,
    }
}

fn build_backtest_response(runs: &[PairBacktestRun], bars_want: usize) -> Value {
    let agg = aggregate_portfolio_result(runs, bars_want);
    let is_portfolio = runs.len() > 1;
    // Combined trades with pair labels, sorted by entry time.
    let mut combined_trades: Vec<Value> = Vec::new();
    for r in runs {
        for t in &r.res.trades {
            combined_trades.push(json!({
                "pair": r.pair,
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
            }));
        }
    }
    combined_trades.sort_by_key(|v| v.get("entryTime").and_then(Value::as_i64).unwrap_or(0));
    let curve: Vec<Value> = agg
        .equity_curve
        .iter()
        .map(|pt| {
            json!({
                "ts": pt.ts,
                "v4EquityUsd": finite_or(pt.v4_equity_usd, agg.metrics.initial_usd),
                "buyHoldEquityUsd": finite_or(pt.buy_hold_equity_usd, agg.metrics.initial_usd),
                "drawdownPct": finite_or(pt.drawdown_pct, 0.0),
            })
        })
        .collect();
    let attr: Vec<Value> = agg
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
    let pair_results: Vec<Value> = runs
        .iter()
        .map(|r| {
            let m = &r.res.metrics;
            json!({
                "pair": r.pair,
                "bars": r.res.bars,
                "warmupReady": r.res.warmup_ready,
                "warmupRequired": r.res.warmup_required,
                "degraded": r.degraded,
                "sources": r.sources,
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
            })
        })
        .collect();
    let all_sources: Vec<String> = {
        let mut set = BTreeSet::new();
        for r in runs {
            for s in &r.sources {
                set.insert(s.clone());
            }
        }
        set.into_iter().collect()
    };
    let max_loaded = runs.iter().map(|r| r.bars_loaded).max().unwrap_or(0);
    let degraded = runs.iter().any(|r| r.degraded);
    let m = &agg.metrics;
    json!({
        "mode": if is_portfolio { "portfolio" } else { "single" },
        "pair": agg.pair,
        "pairs": runs.iter().map(|r| r.pair.clone()).collect::<Vec<_>>(),
        "bars": agg.bars,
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
        "trades": combined_trades,
        "pairResults": pair_results,
        "timeframe": "1H",
        "candlesLoaded": max_loaded,
        "warmupRequired": agg.warmup_required,
        "warmupReady": agg.warmup_ready,
        "degraded": degraded,
        "sources": all_sources,
        "notes": agg.notes,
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
    // Chặn sớm chiến lược cũ để request cũ luôn nhận 400 `strategy_retired`.
    if let Err(response) = reject_retired_strategy_fields(&req) {
        return response;
    }
    let bars_want = req.bars.unwrap_or(1_500);
    if !(MIN_BACKTEST_BARS..=MAX_BACKTEST_BARS).contains(&bars_want) {
        return bad_request(
            "bad_backtest_bars",
            format!("bars={bars_want} phải nằm trong {MIN_BACKTEST_BARS}..={MAX_BACKTEST_BARS}"),
        );
    }

    // Public API chỉ còn rotation 1D (mặc định) và Donchian 4H; không còn đường V4 1H legacy.
    let plan = match resolve_rotation_request(&req) {
        Ok(plan) => plan,
        Err(response) => return response,
    };
    if plan.strategy_preset == "DONCHIAN_4H" {
        return run_donchian_4h_backtest_request(state, plan).await;
    }
    run_rotation_backtest_request(state, plan).await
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
            best_params.insert("slAtrMult".to_string(), json!(f.selected_params.sl_atr_mult));
            best_params.insert("chandelierAtrMult".to_string(), json!(f.selected_params.chandelier_atr_mult));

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

pub async fn v4_wfo_start_handler(
    State(state): State<AppState>,
    headers: HeaderMap,
    Json(_req): Json<WfoStartRequest>,
) -> Response {
    if let Some(err) = require_token(&state, &headers) {
        return err;
    }
    // WFO chỉ chạy trên engine V4 1H cũ (đã xóa khỏi sản phẩm) — từ chối rõ ràng.
    strategy_retired_gone_response()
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
                    trail_activate_bps: 320.0,
                    sl_atr_mult: 2.8,
                    chandelier_atr_mult: 2.8,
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

        // POST /api/v4/wfo luôn 410 strategy_retired (WFO V4 1H cũ đã xóa), kể cả khi có job cũ active.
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
        let (st_410, body_410) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/wfo",
            "tok-v4-live",
            Some(json!({"pair": "ETH-USDT", "bars": 4380})),
        )
        .await;
        assert_eq!(st_410, StatusCode::GONE);
        assert_eq!(body_410["error"], "strategy_retired");
        assert_eq!(body_410["message"], STRATEGY_RETIRED_MESSAGE);

        // GET /api/v4/wfo/{job_id} reads live progress (job cũ vẫn đọc được)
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
        let (st_bad, bad_bars) = authed_req(
            router(state),
            "POST",
            "/api/v4/backtest",
            "tok-v4-live",
            Some(json!({"pair": "SOL-USDT", "bars": 99})),
        )
        .await;
        assert_eq!(st_bad, StatusCode::BAD_REQUEST);
        assert_eq!(bad_bars["error"], "bad_backtest_bars");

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
        let total = 3_600i64;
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

        // Public backtest đã gỡ chiến lược V4 1H cũ: profile/strategyPreset cũ ⇒ 400 strategy_retired.
        for retired in [
            "V4_AUTO",
            "V4_TREND_RIDER",
            "TREND_UP",
            "TREND_ONLY",
            "RANGE_MR",
            "HYBRID",
            "GRID",
            "V2",
            "V3",
        ] {
            for body in [
                json!({"pair": "SOL-USDT", "bars": 1600, "profile": retired}),
                json!({"pair": "SOL-USDT", "bars": 1600, "strategyPreset": retired}),
                json!({"pair": "SOL-USDT", "bars": 1600, "strategy_preset": retired}),
            ] {
                let (st_bt, bt) = authed_req(
                    router(state.clone()),
                    "POST",
                    "/api/v4/backtest",
                    "tok-e2e",
                    Some(body),
                )
                .await;
                assert_eq!(st_bt, StatusCode::BAD_REQUEST, "retired={retired}");
                assert_eq!(bt["error"], "strategy_retired");
                assert_eq!(bt["message"], STRATEGY_RETIRED_MESSAGE);
            }
        }

        // POST /api/v4/wfo luôn 410 strategy_retired (WFO chỉ cho V4 1H cũ đã xóa).
        for body in [
            json!({"pair": "SOL-USDT", "bars": 1600}),
            json!({"pair": "SOL-USDT", "bars": 3500}),
        ] {
            let (st_wfo, wfo_body) = authed_req(
                router(state.clone()),
                "POST",
                "/api/v4/wfo",
                "tok-e2e",
                Some(body),
            )
            .await;
            assert_eq!(st_wfo, StatusCode::GONE);
            assert_eq!(wfo_body["error"], "strategy_retired");
            assert_eq!(wfo_body["message"], STRATEGY_RETIRED_MESSAGE);
        }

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

    // ───────────────────── Multi-asset rotation: presets / advisor / backtest 1D ─────────────────────

    #[test]
    fn portfolio_presets_default_core_no_gold_silver_and_full_shape() {
        let body = portfolio_presets_payload();
        assert_eq!(body["default"], "CRYPTO_TECH_CORE");
        let presets = body["presets"].as_array().expect("presets array");
        assert_eq!(presets.len(), 3);
        let ids: Vec<&str> = presets
            .iter()
            .map(|p| p["id"].as_str().unwrap())
            .collect();
        assert_eq!(
            ids,
            vec!["CRYPTO_TECH_CORE", "CRYPTO_TECH_EXPANDED", "CRYPTO_4H_TREND_ONLY"]
        );
        let core = &presets[0];
        assert_eq!(core["recommended"], true);
        assert_eq!(core["allocationMode"], "rotation");
        assert_eq!(core["strategyPreset"], "ROTATION_1D");
        assert_eq!(core["rebalanceDays"], 14);
        assert_eq!(core["topK"], 3);
        assert_eq!(core["bufferK"], 2);
        assert_eq!(core["sectorCaps"]["crypto"], 1);
        assert_eq!(core["sectorCaps"]["tech"], 3);
        assert_eq!(core["sectorCaps"]["other"], 1);
        assert!((core["portfolioTargetVol"].as_f64().unwrap() - 0.28).abs() < 1e-12);
        assert!((core["minWeightDelta"].as_f64().unwrap() - 0.05).abs() < 1e-12);
        let core_pairs = core["pairs"].as_array().unwrap();
        assert_eq!(core_pairs.len(), 11, "3 Crypto + 8 Tech");
        for pair in ["BTC-USDT", "ETH-USDT", "SOL-USDT", "NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA"] {
            assert!(core_pairs.iter().any(|p| p == pair), "core missing {pair}");
        }
        assert_eq!(presets[1]["pairs"].as_array().unwrap().len(), 15, "3 Crypto + 12 Tech");
        assert_eq!(presets[2]["pairs"].as_array().unwrap().len(), 3, "3 Crypto");
        assert_eq!(presets[2]["strategyPreset"], "DONCHIAN_4H");
        assert_eq!(body["suggestedConfig"]["topK"], 3);
        assert_eq!(body["suggestedConfig"]["cryptoMaxSlots"], 1);
        assert_eq!(body["suggestedConfig"]["techMaxSlots"], 3);
        assert_eq!(body["suggestedConfig"]["rebalanceDays"], 14);
        assert!((body["suggestedConfig"]["portfolioTargetVol"].as_f64().unwrap() - 0.28).abs() < 1e-12);
        assert!((body["suggestedConfig"]["minWeightDelta"].as_f64().unwrap() - 0.05).abs() < 1e-12);
        // Tuyệt đối không Vàng/Bạc trong bất kỳ preset nào.
        let text = body.to_string().to_ascii_uppercase();
        assert!(!text.contains("GLD"), "preset chứa GLD");
        assert!(!text.contains("SLV"), "preset chứa SLV");
    }

    #[test]
    fn evaluate_basket_payload_optimal_warning_and_suggested_config() {
        let mut balanced: Vec<String> = vec![]
            .into_iter()
            .chain(["BTC-USDT", "ETH-USDT", "SOL-USDT"])
            .chain(["NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA"])
            .map(String::from)
            .collect();
        let optimal = evaluate_basket_payload(&balanced);
        assert_eq!(optimal["counts"]["crypto"], 3);
        assert_eq!(optimal["counts"]["tech"], 8);
        assert_eq!(optimal["counts"]["other"], 0);
        assert_eq!(optimal["counts"]["total"], 11);
        assert_eq!(optimal["score"], "optimal");
        assert_eq!(optimal["suggestedConfig"]["topK"], 3);
        assert_eq!(optimal["suggestedConfig"]["bufferK"], 2);
        assert_eq!(optimal["suggestedConfig"]["cryptoMaxSlots"], 1);
        assert_eq!(optimal["suggestedConfig"]["techMaxSlots"], 3);
        assert_eq!(optimal["suggestedConfig"]["rebalanceDays"], 14);
        assert!((optimal["suggestedConfig"]["portfolioTargetVol"].as_f64().unwrap() - 0.28).abs() < 1e-12);
        assert!((optimal["suggestedConfig"]["minWeightDelta"].as_f64().unwrap() - 0.05).abs() < 1e-12);

        // 7 Crypto + 2 Tech ⇒ đúng 2 cảnh báo (quá nhiều Crypto đồng pha + thiếu Tech phân hóa).
        let risky: Vec<String> = [
            "BTC-USDT", "ETH-USDT", "SOL-USDT", "BNB-USDT", "XRP-USDT", "LINK-USDT", "AVAX-USDT",
            "NVDA", "AAPL",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let warning = evaluate_basket_payload(&risky);
        assert_eq!(warning["counts"]["crypto"], 7);
        assert_eq!(warning["counts"]["tech"], 2);
        assert_eq!(warning["score"], "warning");
        let warnings: Vec<_> = warning["recommendations"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["level"] == "warning")
            .collect();
        assert_eq!(warnings.len(), 2, "7 Crypto + 2 Tech must yield exactly 2 warnings");
        let codes: Vec<&str> = warnings.iter().map(|r| r["code"].as_str().unwrap()).collect();
        assert!(codes.contains(&"TOO_MANY_CRYPTO"));
        assert!(codes.contains(&"TOO_FEW_TECH"));
        for rec in warning["recommendations"].as_array().unwrap() {
            assert!(rec["code"].is_string() && rec["level"].is_string() && rec["message"].is_string());
        }

        // Rỗng ⇒ unbalanced, không panic.
        let empty = evaluate_basket_payload(&[]);
        assert_eq!(empty["counts"]["total"], 0);
        assert_eq!(empty["score"], "unbalanced");
        balanced.clear();
        assert!(!evaluate_basket_payload(&balanced).to_string().contains("GLD"));
    }

    #[test]
    fn resolve_rotation_request_routes_preset_and_rejects_invalid() {
        let base = BacktestRequest {
            pair: None,
            pairs: None,
            bars: None,
            initial_capital_usd: None,
            target_vol_pct: None,
            kelly_fraction: None,
            profile: None,
            preset: None,
            allocation_mode: None,
            strategy_preset: None,
            rebalance_days: None,
            top_k: None,
            buffer_k: None,
            crypto_max_slots: None,
            tech_max_slots: None,
            portfolio_target_vol: None,
            min_weight_delta: None,
            max_portfolio_dd: None,
        };

        // Không preset/explicit ⇒ mặc định rotation 1D; single pair Crypto cũng đi rotation 1D.
        let mut single = base.clone();
        single.pair = Some("SOL-USDT".to_string());
        let base_plan = resolve_rotation_request(&single).expect("mặc định phải là rotation 1D");
        assert_eq!(base_plan.strategy_preset, "ROTATION_1D");
        assert_eq!(base_plan.allocation_mode, "rotation");
        assert_eq!(base_plan.pairs, vec!["SOL-USDT"]);
        assert_eq!(base_plan.bars, ROTATION_MAX_DAILY_BARS);

        // Preset + pairs rỗng ⇒ resolve 11 mã từ preset, cấu hình mặc định spec, bars = 5 năm.
        let mut preset_req = base.clone();
        preset_req.preset = Some("crypto_tech_core".to_string());
        let plan = resolve_rotation_request(&preset_req).expect("rotation plan");
        assert_eq!(plan.pairs.len(), 11);
        assert_eq!(plan.preset_id.as_deref(), Some("CRYPTO_TECH_CORE"));
        assert_eq!(plan.strategy_preset, "ROTATION_1D");
        assert_eq!(plan.allocation_mode, "rotation");
        assert_eq!(plan.bars, ROTATION_MAX_DAILY_BARS);
        assert_eq!(plan.cfg.top_k, 3);
        assert_eq!(plan.cfg.buffer_k, 2);
        assert_eq!(plan.cfg.rebalance_days, 14);
        assert_eq!(plan.cfg.crypto_max_slots, 1);
        assert_eq!(plan.cfg.tech_max_slots, 3);
        assert_eq!(plan.cfg.warmup_days, ROTATION_WARMUP_DAYS);
        assert!((plan.cfg.portfolio_target_vol - 0.28).abs() < 1e-12);
        assert!((plan.cfg.dd_brake_start - 0.15).abs() < 1e-12);
        assert!((plan.cfg.dd_brake_k - 3.0).abs() < 1e-12);
        assert!((plan.cfg.dd_brake_floor - 0.40).abs() < 1e-12);
        assert!((plan.cfg.min_weight_delta - 0.05).abs() < 1e-12);
        assert!((plan.cfg.max_portfolio_dd - 0.25).abs() < 1e-12);
        assert!((plan.cfg.dd_halt_budget_frac - 0.8).abs() < 1e-12);
        assert_eq!(plan.cfg.dd_rearm_confirm_days, 7);
        assert_eq!(plan.cfg.dd_rearm_max_days, 365);
        // Preset CRYPTO_TECH_CORE không truyền params ⇒ đúng defaults V4.2 của engine.
        let engine_defaults = RotationBacktestConfig::default();
        assert_eq!(plan.cfg.rebalance_days, engine_defaults.rebalance_days);
        assert!((plan.cfg.portfolio_target_vol - engine_defaults.portfolio_target_vol).abs() < 1e-12);
        assert!((plan.cfg.dd_brake_k - engine_defaults.dd_brake_k).abs() < 1e-12);
        assert!((plan.cfg.dd_brake_floor - engine_defaults.dd_brake_floor).abs() < 1e-12);
        assert!((plan.cfg.min_weight_delta - engine_defaults.min_weight_delta).abs() < 1e-12);
        let echo = plan.echo();
        assert_eq!(echo["rebalanceDays"], 14);
        assert!((echo["portfolioTargetVol"].as_f64().unwrap() - 0.28).abs() < 1e-12);
        assert!((echo["minWeightDelta"].as_f64().unwrap() - 0.05).abs() < 1e-12);
        assert!((echo["ddBrakeK"].as_f64().unwrap() - 3.0).abs() < 1e-12);
        assert!((echo["ddBrakeFloor"].as_f64().unwrap() - 0.40).abs() < 1e-12);
        assert!((echo["breadthFullThreshold"].as_f64().unwrap() - 0.50).abs() < 1e-12);
        assert!((echo["breadthFloor"].as_f64().unwrap() - 0.40).abs() < 1e-12);
        assert!((echo["maxPortfolioDd"].as_f64().unwrap() - 0.25).abs() < 1e-12);
        assert!((echo["ddHaltBudgetFrac"].as_f64().unwrap() - 0.8).abs() < 1e-12);
        assert!(!plan.pairs.iter().any(|p| p.contains("GLD") || p.contains("SLV")));

        // Request đè tham số preset (kể cả min_weight_delta snake_case).
        let mut override_req = base.clone();
        override_req.preset = Some("CRYPTO_TECH_EXPANDED".to_string());
        override_req.top_k = Some(4);
        override_req.rebalance_days = Some(14);
        override_req.crypto_max_slots = Some(2);
        override_req.portfolio_target_vol = Some(0.30);
        override_req.min_weight_delta = Some(0.10);
        override_req.max_portfolio_dd = Some(0.30);
        override_req.bars = Some(600);
        let plan = resolve_rotation_request(&override_req).unwrap();
        assert_eq!(plan.pairs.len(), 15);
        assert_eq!(plan.cfg.top_k, 4);
        assert_eq!(plan.cfg.rebalance_days, 14);
        assert_eq!(plan.cfg.crypto_max_slots, 2);
        assert_eq!(plan.cfg.tech_max_slots, 3);
        assert!((plan.cfg.portfolio_target_vol - 0.30).abs() < 1e-12);
        assert!((plan.cfg.min_weight_delta - 0.10).abs() < 1e-12);
        assert!((plan.cfg.max_portfolio_dd - 0.30).abs() < 1e-12);
        assert_eq!(plan.bars, 600);

        // Explicit rotation không cần preset; symbol Tech trần + tokenized được chấp nhận.
        let mut explicit = base.clone();
        explicit.allocation_mode = Some("ROTATION".to_string());
        explicit.pairs = Some(vec!["solana:NVDAX-USDT".to_string(), "BTC-USDT".to_string(), "BTC-USDT".to_string()]);
        let plan = resolve_rotation_request(&explicit).unwrap();
        assert_eq!(plan.pairs.len(), 2, "trùng lặp phải được loại");
        assert_eq!(plan.allocation_mode, "rotation");

        // allocation_mode bỏ trống ⇒ mặc định rotation (spec §4.2) cho mọi kích thước rổ, không còn
        // đường V4 1H legacy kể cả < 4 cặp.
        let mut four = base.clone();
        four.pairs = Some(vec!["BTC-USDT".to_string(), "ETH-USDT".to_string(), "SOL-USDT".to_string(), "NVDA".to_string()]);
        let four_plan = resolve_rotation_request(&four)
            .expect(">= 4 cặp + allocationMode bỏ trống ⇒ rotation theo spec");
        assert_eq!(four_plan.allocation_mode, "rotation");
        assert_eq!(four_plan.strategy_preset, "ROTATION_1D");
        four.preset = Some("CRYPTO_TECH_CORE".to_string());
        assert_eq!(
            resolve_rotation_request(&four).unwrap().strategy_preset,
            "ROTATION_1D"
        );
        let mut three = base.clone();
        three.pairs = Some(vec!["BTC-USDT".to_string(), "ETH-USDT".to_string(), "SOL-USDT".to_string()]);
        let three_plan = resolve_rotation_request(&three).expect("< 4 cặp không preset vẫn rotation 1D");
        assert_eq!(three_plan.strategy_preset, "ROTATION_1D");
        assert_eq!(three_plan.allocation_mode, "rotation");
        assert_eq!(three_plan.pairs.len(), 3);

        // snake_case theo đúng spec §4.2 phải được deserialize (alias), không bị bỏ qua im lặng.
        let parsed: BacktestRequest = serde_json::from_value(json!({
            "pairs": ["BTC-USDT", "ETH-USDT", "SOL-USDT", "NVDA"],
            "allocation_mode": "rotation",
            "strategy_preset": "ROTATION_1D",
            "rebalance_days": 14,
            "top_k": 4,
            "buffer_k": 3,
            "crypto_max_slots": 2,
            "tech_max_slots": 4,
            "portfolio_target_vol": 0.30,
            "min_weight_delta": 0.08,
            "max_portfolio_dd": 0.28,
            "initial_capital_usd": 5000.0
        }))
        .expect("snake_case payload");
        assert_eq!(parsed.allocation_mode.as_deref(), Some("rotation"));
        assert_eq!(parsed.strategy_preset.as_deref(), Some("ROTATION_1D"));
        assert_eq!(parsed.rebalance_days, Some(14));
        assert_eq!(parsed.top_k, Some(4));
        assert_eq!(parsed.buffer_k, Some(3));
        assert_eq!(parsed.crypto_max_slots, Some(2));
        assert_eq!(parsed.tech_max_slots, Some(4));
        assert_eq!(parsed.portfolio_target_vol, Some(0.30));
        assert_eq!(parsed.min_weight_delta, Some(0.08));
        assert_eq!(parsed.max_portfolio_dd, Some(0.28));
        assert_eq!(parsed.initial_capital_usd, Some(5000.0));
        let snake_plan = resolve_rotation_request(&parsed).unwrap();
        assert_eq!(snake_plan.cfg.top_k, 4);
        assert_eq!(snake_plan.cfg.rebalance_days, 14);
        assert_eq!(snake_plan.cfg.crypto_max_slots, 2);
        assert_eq!(snake_plan.cfg.tech_max_slots, 4);
        assert!((snake_plan.cfg.portfolio_target_vol - 0.30).abs() < 1e-12);
        assert!((snake_plan.cfg.min_weight_delta - 0.08).abs() < 1e-12);
        assert!((snake_plan.cfg.max_portfolio_dd - 0.28).abs() < 1e-12);
        assert_eq!(snake_plan.cfg.initial_capital_usd, 5000.0);

        // camelCase `minWeightDelta` (mặc định serde của BacktestRequest) cũng phải được đọc.
        let parsed_camel: BacktestRequest = serde_json::from_value(json!({
            "pair": "BTC-USDT",
            "minWeightDelta": 0.07
        }))
        .expect("camelCase minWeightDelta");
        assert_eq!(parsed_camel.min_weight_delta, Some(0.07));
        let camel_plan = resolve_rotation_request(&parsed_camel).unwrap();
        assert!((camel_plan.cfg.min_weight_delta - 0.07).abs() < 1e-12);
        // Biên hợp lệ 0.0 và 0.5 được chấp nhận; ngoài khoảng ⇒ 400.
        for valid in [0.0_f64, 0.5] {
            let mut ok = base.clone();
            ok.pair = Some("BTC-USDT".to_string());
            ok.min_weight_delta = Some(valid);
            let p = resolve_rotation_request(&ok).expect("biên 0..=0.5 hợp lệ");
            assert!((p.cfg.min_weight_delta - valid).abs() < 1e-12);
        }
        for invalid in [-0.01_f64, 0.51, 2.0] {
            let mut bad_delta = base.clone();
            bad_delta.pair = Some("BTC-USDT".to_string());
            bad_delta.min_weight_delta = Some(invalid);
            assert_eq!(
                resolve_rotation_request(&bad_delta).unwrap_err().status(),
                StatusCode::BAD_REQUEST,
                "minWeightDelta={invalid} phải bị từ chối"
            );
        }

        // Từ chối rõ ràng.
        let mut bad = base.clone();
        bad.preset = Some("NOPE".to_string());
        assert_eq!(resolve_rotation_request(&bad).unwrap_err().status(), StatusCode::BAD_REQUEST);
        let mut bad_mode = base.clone();
        bad_mode.allocation_mode = Some("rotationx".to_string());
        assert_eq!(resolve_rotation_request(&bad_mode).unwrap_err().status(), StatusCode::BAD_REQUEST);
        let mut bad_strategy = base.clone();
        bad_strategy.strategy_preset = Some("MARTINGALE".to_string());
        assert_eq!(resolve_rotation_request(&bad_strategy).unwrap_err().status(), StatusCode::BAD_REQUEST);
        for retired in [
            "V4_AUTO",
            "V4_TREND_RIDER",
            "TREND_UP",
            "TREND_ONLY",
            "RANGE_MR",
            "HYBRID",
            "GRID",
            "V2",
            "V3",
        ] {
            let mut by_preset = base.clone();
            by_preset.strategy_preset = Some(retired.to_string());
            assert_eq!(
                resolve_rotation_request(&by_preset).unwrap_err().status(),
                StatusCode::BAD_REQUEST,
                "strategyPreset={retired}"
            );
            let mut by_profile = base.clone();
            by_profile.profile = Some(retired.to_string());
            assert_eq!(
                resolve_rotation_request(&by_profile).unwrap_err().status(),
                StatusCode::BAD_REQUEST,
                "profile={retired}"
            );
        }
        let mut canonical_profile = base.clone();
        canonical_profile.pair = Some("SOL-USDT".to_string());
        canonical_profile.profile = Some("ROTATION_1D".to_string());
        assert_eq!(
            resolve_rotation_request(&canonical_profile).unwrap().strategy_preset,
            "ROTATION_1D"
        );
        let mut bad_pair = base.clone();
        bad_pair.allocation_mode = Some("rotation".to_string());
        bad_pair.pairs = Some(vec!["BTC-USDT".to_string(), "   ".to_string()]);
        assert_eq!(resolve_rotation_request(&bad_pair).unwrap_err().status(), StatusCode::BAD_REQUEST);
        let mut empty_symbol = base.clone();
        empty_symbol.allocation_mode = Some("rotation".to_string());
        empty_symbol.pairs = Some(vec!["BTC USDT".to_string()]);
        assert_eq!(resolve_rotation_request(&empty_symbol).unwrap_err().status(), StatusCode::BAD_REQUEST);
        let mut too_many = base.clone();
        too_many.allocation_mode = Some("rotation".to_string());
        too_many.pairs = Some((0..=ROTATION_MAX_SYMBOLS).map(|i| format!("SYM{i}")).collect());
        assert_eq!(resolve_rotation_request(&too_many).unwrap_err().status(), StatusCode::BAD_REQUEST);
        // Preset chỉ Crypto (DONCHIAN_4H) resolve thành plan Donchian 4H (Crypto EW); mã Tech bị từ chối.
        let mut donchian = base.clone();
        donchian.preset = Some("CRYPTO_4H_TREND_ONLY".to_string());
        let donchian_plan = resolve_rotation_request(&donchian)
            .expect("DONCHIAN_4H phải có plan thay vì 400");
        assert_eq!(donchian_plan.strategy_preset, "DONCHIAN_4H");
        assert_eq!(donchian_plan.allocation_mode, "equal_weight");
        assert_eq!(donchian_plan.pairs, vec!["BTC-USDT", "ETH-USDT", "SOL-USDT"]);
        let mut donchian_tech = donchian.clone();
        donchian_tech.pairs = Some(vec!["BTC-USDT".to_string(), "NVDA".to_string()]);
        assert_eq!(
            resolve_rotation_request(&donchian_tech).unwrap_err().status(),
            StatusCode::BAD_REQUEST
        );
    }

    #[test]
    fn build_rotation_backtest_response_from_offline_series_does_not_panic() {
        let start = 1_704_067_200_000_i64; // 2024-01-01 00:00 UTC
        let days = 400i64;
        let specs: [(&str, f64, f64); 5] = [
            ("BTC-USDT", 100.0, 0.0012),
            ("ETH-USDT", 80.0, 0.0010),
            ("SOL-USDT", 60.0, 0.0008),
            ("NVDA", 50.0, 0.0011),
            ("MSFT", 120.0, 0.0005),
        ];
        let mut series = Vec::new();
        for (idx, (symbol, p0, drift)) in specs.iter().enumerate() {
            let mut candles = Vec::new();
            for d in 0..days {
                let osc = 0.02 * ((d as f64) * 0.7 + idx as f64).sin();
                let px = p0 * (1.0 + drift).powf(d as f64) * (1.0 + osc);
                let ts = start + d * crate::feeds::DAY_MS;
                // Tech bỏ cuối tuần (1970-01-01 = Thứ 5 ⇒ day%7: 2=Thứ 7, 3=Chủ nhật).
                let dow = (ts / crate::feeds::DAY_MS).rem_euclid(7);
                if idx >= 3 && matches!(dow, 2 | 3) {
                    continue;
                }
                candles.push(CandleBar {
                    ts_ms: ts,
                    open: px,
                    high: px * 1.01,
                    low: px * 0.99,
                    close: px,
                    volume: 1_000.0,
                });
            }
            series.push(RotationSeries { symbol: (*symbol).to_string(), candles });
        }
        let mut cfg = RotationBacktestConfig::default();
        cfg.initial_capital_usd = 1_000.0;
        let plan = RotationRequestPlan {
            pairs: specs.iter().map(|(s, ..)| (*s).to_string()).collect(),
            preset_id: Some("CRYPTO_TECH_CORE".to_string()),
            allocation_mode: "rotation".to_string(),
            strategy_preset: "ROTATION_1D".to_string(),
            bars: 400,
            cfg: cfg.clone(),
        };
        let result = run_rotation_backtest(&series, &cfg);
        let matrix = align_daily_series(&series);
        let symbols: Vec<String> = series.iter().map(|s| s.symbol.clone()).collect();
        let body = build_rotation_backtest_response(
            &result,
            &matrix,
            &plan,
            &symbols,
            400,
            false,
            BTreeSet::from(["okx".to_string(), "yahoo".to_string()]),
            Vec::new(),
        );

        assert_eq!(body["mode"], "rotation");
        assert_eq!(body["timeframe"], "1D");
        assert_eq!(body["warmupRequired"], ROTATION_WARMUP_DAYS);
        assert_eq!(body["warmupReady"], true);
        assert_eq!(body["bars"], 400);
        assert_eq!(body["pair"], "5 tài sản");
        assert_eq!(body["pairs"].as_array().unwrap().len(), 5);
        assert_eq!(body["symbols"].as_array().unwrap().len(), 5);
        assert_eq!(body["preset"], "CRYPTO_TECH_CORE");
        assert_eq!(body["allocationMode"], "rotation");
        assert_eq!(body["strategyPreset"], "ROTATION_1D");
        assert_eq!(body["degraded"], false);
        let m = &body["metrics"];
        assert_eq!(m["initialUsd"], 1_000.0);
        assert!(m["finalUsd"].as_f64().is_some());
        assert!(m["totalReturnPct"].as_f64().is_some());
        assert!(m["aprPct"].as_f64().is_some());
        assert!(m["maxDdPct"].as_f64().unwrap() >= 0.0 && m["maxDdPct"].as_f64().unwrap() < 100.0);
        assert!(m["sharpe"].as_f64().is_some());
        assert!(m["profitFactor"].is_null() && m["winRatePct"].is_null() && m["avgHoldHours"].is_null());
        assert!(m["feesPaidUsd"].as_f64().unwrap() > 0.0);
        assert!(m["buyHoldReturnPct"].as_f64().is_some());
        assert!(m["rebalanceCount"].as_u64().unwrap() > 0);
        let curve = body["equityCurve"].as_array().unwrap();
        assert_eq!(curve.len(), (days as usize) - ROTATION_WARMUP_DAYS);
        for point in curve {
            assert_eq!(point["ts"].as_i64().unwrap() % crate::feeds::DAY_MS, 0);
            assert!(point["v4EquityUsd"].as_f64().is_some());
            assert!(point["buyHoldEquityUsd"].as_f64().is_some());
            assert!(point["drawdownPct"].as_f64().is_some());
        }
        let yearly = body["yearlyReturns"].as_array().unwrap();
        assert!(!yearly.is_empty());
        assert!(yearly.iter().all(|y| y["year"].is_string() && y["returnPct"].as_f64().is_some()));
        assert!(body["trades"].as_array().unwrap().iter().all(|t| t["symbol"].is_string() && t["side"].is_string()));
        assert!(!body["rebalances"].as_array().unwrap().is_empty());
        assert!(body["alerts"].is_array(), "payload rotation phải có alerts (V4.2 chỉ cảnh báo PORTFOLIO_DD_LIMIT)");
        assert_eq!(body["config"]["cryptoMaxSlots"], 1);
        assert_eq!(body["config"]["techMaxSlots"], 3);
        assert_eq!(body["config"]["rebalanceDays"], 14);
        assert!((body["config"]["portfolioTargetVol"].as_f64().unwrap() - 0.28).abs() < 1e-12);
        assert!((body["config"]["minWeightDelta"].as_f64().unwrap() - 0.05).abs() < 1e-12);
        assert!((body["config"]["ddBrakeK"].as_f64().unwrap() - 3.0).abs() < 1e-12);
        assert!((body["config"]["ddBrakeFloor"].as_f64().unwrap() - 0.40).abs() < 1e-12);
        assert!((body["config"]["breadthFullThreshold"].as_f64().unwrap() - 0.50).abs() < 1e-12);
        assert!((body["config"]["breadthFloor"].as_f64().unwrap() - 0.40).abs() < 1e-12);
        assert_eq!(body["config"]["maxPortfolioDd"], 0.25);
        assert_eq!(body["config"]["ddHaltBudgetFrac"], 0.8);

        // Lịch sử quá ngắn ⇒ warmupReady=false + note, metrics về 0 thay vì panic.
        let short = vec![RotationSeries {
            symbol: "BTC-USDT".to_string(),
            candles: vec![
                CandleBar { ts_ms: start, open: 1.0, high: 1.0, low: 1.0, close: 1.0, volume: 1.0 },
                CandleBar { ts_ms: start + crate::feeds::DAY_MS, open: 1.0, high: 1.0, low: 1.0, close: 1.0, volume: 1.0 },
            ],
        }];
        let short_result = run_rotation_backtest(&short, &RotationBacktestConfig::default());
        let short_matrix = align_daily_series(&short);
        let short_body = build_rotation_backtest_response(
            &short_result,
            &short_matrix,
            &plan,
            &["BTC-USDT".to_string()],
            2,
            true,
            BTreeSet::new(),
            Vec::new(),
        );
        assert_eq!(short_body["warmupReady"], false);
        assert_eq!(short_body["degraded"], true);
        assert_eq!(short_body["equityCurve"].as_array().unwrap().len(), 0);
        assert!(short_body["notes"].as_array().unwrap().iter().any(|n| n.as_str().unwrap().contains("warmup")));
    }

    /// Mock feed 1D: OKX `1Dutc` (newest → oldest, phân trang `after`) + Yahoo chart (ngày làm việc).
    /// Trả về `(base_url, request_log, join_handle, first_day_ms, last_day_ms)`.
    fn spawn_rotation_mock_feeds(
        days: i64,
    ) -> (
        String,
        Arc<std::sync::Mutex<Vec<String>>>,
        std::thread::JoinHandle<()>,
        i64,
        i64,
    ) {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let requests = Arc::new(std::sync::Mutex::new(Vec::new()));
        let log = Arc::clone(&requests);
        let day_ms = crate::feeds::DAY_MS;
        let system_now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let last_day = crate::feeds::utc_day_start_ms(system_now_ms) - day_ms;
        let first_day = last_day - (days - 1) * day_ms;

        let symbol_index = |raw: &str| -> Option<usize> {
            match raw {
                "BTC-USDT" => Some(0),
                "ETH-USDT" => Some(1),
                "SOL-USDT" => Some(2),
                "NVDA" => Some(3),
                "GOOGL" => Some(4),
                "AAPL" => Some(5),
                "MSFT" => Some(6),
                "META" => Some(7),
                "AMZN" => Some(8),
                "AMD" => Some(9),
                "TSLA" => Some(10),
                _ => None,
            }
        };
        let price = |idx: usize, i: i64| -> f64 {
            let p0 = [100.0, 80.0, 50.0, 120.0, 90.0, 200.0, 60.0, 30.0, 250.0, 70.0, 40.0][idx];
            let drift = 0.0015 - 0.0001 * idx as f64;
            let osc = 0.03 * ((i as f64) * 0.7 + idx as f64).sin() + 0.015 * ((i as f64) * 0.23).cos();
            p0 * (1.0 + drift).powf(i as f64) * (1.0 + osc)
        };
        let query = |target: &str, key: &str| -> Option<String> {
            target
                .split('?')
                .nth(1)?
                .split('&')
                .find(|kv| kv.starts_with(&format!("{key}=")))
                .and_then(|kv| kv.split_once('='))
                .map(|(_, v)| v.to_string())
        };

        let handle = std::thread::spawn(move || {
            loop {
                let Ok((mut stream, _)) = listener.accept() else { break };
                let mut raw = Vec::new();
                let mut buf = [0u8; 4_096];
                let head = loop {
                    match stream.read(&mut buf) {
                        Ok(0) => break String::new(),
                        Ok(n) => {
                            raw.extend_from_slice(&buf[..n]);
                            let text = String::from_utf8_lossy(&raw).to_string();
                            if text.contains("\r\n\r\n") || raw.len() > 16_384 {
                                break text;
                            }
                        }
                        Err(_) => break String::new(),
                    }
                };
                let target = head
                    .lines()
                    .next()
                    .unwrap_or("")
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/")
                    .to_string();
                log.lock().unwrap().push(head.clone());

                let (status, body) = if target.starts_with("/__stop") {
                    let resp = "HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok";
                    let _ = stream.write_all(resp.as_bytes());
                    break;
                } else if target.starts_with("/api/v5/market/candles")
                    || target.starts_with("/api/v5/market/history-candles")
                {
                    let inst = query(&target, "instId").unwrap_or_default();
                    let after = query(&target, "after").and_then(|v| v.parse::<i64>().ok());
                    let limit = query(&target, "limit")
                        .and_then(|v| v.parse::<usize>().ok())
                        .unwrap_or(300)
                        .min(300);
                    let rows: Vec<Value> = match symbol_index(&inst) {
                        Some(idx) => {
                            let mut rows: Vec<Value> = (0..days)
                                .rev()
                                .map(|i| {
                                    let ts = first_day + i * day_ms;
                                    let px = price(idx, i);
                                    json!([
                                        ts.to_string(), format!("{px:.6}"), format!("{:.6}", px * 1.01),
                                        format!("{:.6}", px * 0.99), format!("{px:.6}"), "100", "0", "0", "1"
                                    ])
                                })
                                .filter(|row| {
                                    let ts = row[0].as_str().unwrap().parse::<i64>().unwrap();
                                    after.is_none_or(|a| ts < a)
                                })
                                .collect();
                            rows.truncate(limit);
                            rows
                        }
                        None => Vec::new(),
                    };
                    ("200 OK", json!({"code": "0", "msg": "", "data": rows}).to_string())
                } else if let Some(rest) = target.strip_prefix("/v8/finance/chart/") {
                    let ticker = rest.split('?').next().unwrap_or("").to_string();
                    let period1 = query(&target, "period1").and_then(|v| v.parse::<i64>().ok());
                    let (mut ts, mut open, mut high, mut low, mut close, mut volume) =
                        (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
                    if let Some(idx) = symbol_index(&ticker) {
                        for i in 0..days {
                            let day = first_day + i * day_ms;
                            if !crate::feeds::is_us_equity_market_day(day) {
                                continue;
                            }
                            if period1.is_some_and(|p1| day / 1_000 < p1) {
                                continue;
                            }
                            let px = price(idx, i);
                            ts.push((day / 1_000 + 52_200).to_string());
                            open.push(json!(px));
                            high.push(json!(px * 1.01));
                            low.push(json!(px * 0.99));
                            close.push(json!(px));
                            volume.push(json!(1_000.0));
                        }
                    }
                    if ts.is_empty() {
                        (
                            "200 OK",
                            json!({"chart": {"result": null, "error": {"code": "Not Found", "description": "No data found, symbol may be delisted"}}}).to_string(),
                        )
                    } else {
                        (
                            "200 OK",
                            json!({"chart": {"result": [{"meta": {"symbol": ticker}, "timestamp": ts,
                                "indicators": {"quote": [{"open": open, "high": high, "low": low, "close": close, "volume": volume}]}}],
                                "error": null}}).to_string(),
                        )
                    }
                } else {
                    ("404 Not Found", json!({"error": "unknown"}).to_string())
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        (
            addr.to_string(),
            requests,
            handle,
            first_day,
            last_day,
        )
    }

    #[tokio::test]
    async fn rotation_backtest_endpoint_loads_okx_and_yahoo_daily_with_cache_and_auth() {
        use std::io::Write;

        let dir = std::env::temp_dir().join(format!("ath-v4-rotation-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::create_dir_all(dir.join("data"));

        let days = 420i64;
        let (addr, requests, srv, first_day, last_day) = spawn_rotation_mock_feeds(days);

        let env_text = format!(
            "MODE=PAPER\r\nDASHBOARD_HOST=127.0.0.1\r\nDASHBOARD_PORT=8787\r\nDASHBOARD_AUTH_TOKEN=tok-rotation\r\nDATA_DIR={}\r\nHALT_FILE={}\r\nOKX_API_BASE=http://{addr}\r\nKRAKEN_API_BASE=http://{addr}\r\nYAHOO_API_BASE=http://{addr}\r\n",
            dir.join("data").display(),
            dir.join("data").join("HALT").display()
        );
        let mut state = state_with_env(&env_text);
        let env_map = state.env.clone();
        state.feeds = Arc::new(crate::feeds::Feeds::from_env_map(&env_map).unwrap());

        // RĂNG: mọi route mới phải 401 khi thiếu token (không được rò dữ liệu feed/cache).
        for (method, path, body) in [
            ("GET", "/api/v4/portfolio/presets", None),
            ("POST", "/api/v4/portfolio/evaluate-basket", Some(json!({"pairs": ["NVDA"]}))),
            ("POST", "/api/v4/backtest", Some(json!({"preset": "CRYPTO_TECH_CORE", "allocationMode": "rotation"}))),
        ] {
            let mut builder = HttpRequest::builder().method(method).uri(path);
            let req_body = if let Some(v) = body {
                builder = builder.header(header::CONTENT_TYPE, "application/json");
                Body::from(v.to_string())
            } else {
                Body::empty()
            };
            let resp = router(state.clone())
                .oneshot(builder.body(req_body).unwrap())
                .await
                .unwrap();
            assert_eq!(resp.status(), StatusCode::UNAUTHORIZED, "{method} {path} must 401 without token");
        }

        // GET presets qua HTTP.
        let (st_presets, presets) = authed_req(
            router(state.clone()),
            "GET",
            "/api/v4/portfolio/presets",
            "tok-rotation",
            None,
        )
        .await;
        assert_eq!(st_presets, StatusCode::OK);
        assert_eq!(presets["default"], "CRYPTO_TECH_CORE");
        assert_eq!(presets["presets"].as_array().unwrap().len(), 3);

        // POST evaluate-basket qua HTTP: 3 Crypto + 8 Tech ⇒ optimal.
        let (st_eval, eval) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/portfolio/evaluate-basket",
            "tok-rotation",
            Some(json!({"pairs": [
                "BTC-USDT", "ETH-USDT", "SOL-USDT", "NVDA", "GOOGL", "AAPL", "MSFT", "META", "AMZN", "AMD", "TSLA"
            ]})),
        )
        .await;
        assert_eq!(st_eval, StatusCode::OK);
        assert_eq!(eval["score"], "optimal");
        assert_eq!(eval["counts"]["total"], 11);
        assert_eq!(eval["suggestedConfig"]["cryptoMaxSlots"], 1);

        // Từ chối symbol rỗng / preset lạ / preset chưa hỗ trợ — KHÔNG chạm mạng.
        let before = requests.lock().unwrap().len();
        let (st_bad, bad) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"allocationMode": "rotation", "pairs": ["BTC-USDT", "  "]})),
        )
        .await;
        assert_eq!(st_bad, StatusCode::BAD_REQUEST);
        assert_eq!(bad["error"], "invalid_pair");
        let (st_preset, preset_err) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"preset": "NOPE"})),
        )
        .await;
        assert_eq!(st_preset, StatusCode::BAD_REQUEST);
        assert_eq!(preset_err["error"], "invalid_preset");
        // Donchian 4H chỉ nhận Crypto: mã Tech bị từ chối 400 trước khi gọi feed.
        let (st_donchian_tech, donchian_tech_err) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"preset": "CRYPTO_4H_TREND_ONLY", "pairs": ["BTC-USDT", "NVDA"]})),
        )
        .await;
        assert_eq!(st_donchian_tech, StatusCode::BAD_REQUEST);
        assert_eq!(donchian_tech_err["error"], "invalid_pair");
        // Chiến lược cũ qua profile/strategyPreset ⇒ 400 strategy_retired, không chạm mạng.
        for retired in [
            "V4_AUTO",
            "V4_TREND_RIDER",
            "TREND_UP",
            "TREND_ONLY",
            "RANGE_MR",
            "HYBRID",
            "GRID",
            "V2",
            "V3",
        ] {
            for body in [
                json!({"pair": "SOL-USDT", "profile": retired}),
                json!({"pair": "SOL-USDT", "strategyPreset": retired}),
                json!({"pair": "SOL-USDT", "strategy_preset": retired}),
            ] {
                let (st_ret, ret) = authed_req(
                    router(state.clone()),
                    "POST",
                    "/api/v4/backtest",
                    "tok-rotation",
                    Some(body),
                )
                .await;
                assert_eq!(st_ret, StatusCode::BAD_REQUEST, "retired={retired}");
                assert_eq!(ret["error"], "strategy_retired");
                assert_eq!(ret["message"], STRATEGY_RETIRED_MESSAGE);
            }
        }
        assert_eq!(requests.lock().unwrap().len(), before, "request bị từ chối không được gọi feed");

        // Rotation 1D: preset CRYPTO_TECH_CORE, 11 mã (3 OKX + 8 Yahoo), giới hạn 3 kết nối + stagger.
        let (st_bt, bt) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"preset": "CRYPTO_TECH_CORE", "allocationMode": "rotation", "bars": days})),
        )
        .await;
        assert_eq!(st_bt, StatusCode::OK, "{bt}");
        assert_eq!(bt["mode"], "rotation");
        assert_eq!(bt["timeframe"], "1D");
        assert_eq!(bt["preset"], "CRYPTO_TECH_CORE");
        assert_eq!(bt["allocationMode"], "rotation");
        assert_eq!(bt["strategyPreset"], "ROTATION_1D");
        assert_eq!(bt["pairs"].as_array().unwrap().len(), 11);
        assert_eq!(bt["symbols"].as_array().unwrap().len(), 11);
        assert_eq!(bt["warmupRequired"], ROTATION_WARMUP_DAYS);
        assert_eq!(bt["warmupReady"], true);
        assert_eq!(bt["bars"], days);
        assert_eq!(bt["degraded"], false);
        let sources: Vec<&str> = bt["sources"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect();
        assert!(sources.contains(&"okx") && sources.contains(&"yahoo"), "sources={sources:?}");
        assert_eq!(bt["metrics"]["initialUsd"], 1_000.0);
        assert!(bt["metrics"]["finalUsd"].as_f64().is_some());
        assert!(bt["metrics"]["aprPct"].as_f64().is_some());
        assert!(bt["metrics"]["sharpe"].as_f64().is_some());
        assert!(bt["metrics"]["maxDdPct"].as_f64().unwrap() < 100.0);
        assert_eq!(bt["equityCurve"].as_array().unwrap().len(), (days as usize) - ROTATION_WARMUP_DAYS);
        assert!(!bt["yearlyReturns"].as_array().unwrap().is_empty());
        assert!(!bt["rebalances"].as_array().unwrap().is_empty());
        assert_eq!(bt["config"]["topK"], 3);
        assert_eq!(bt["config"]["cryptoMaxSlots"], 1);
        assert_eq!(bt["config"]["techMaxSlots"], 3);
        // Preset CRYPTO_TECH_CORE không truyền params ⇒ config echo đúng defaults V4.2.
        assert_eq!(bt["config"]["rebalanceDays"], 14);
        assert!((bt["config"]["portfolioTargetVol"].as_f64().unwrap() - 0.28).abs() < 1e-12);
        assert!((bt["config"]["minWeightDelta"].as_f64().unwrap() - 0.05).abs() < 1e-12);
        assert!((bt["config"]["ddBrakeK"].as_f64().unwrap() - 3.0).abs() < 1e-12);
        assert!((bt["config"]["ddBrakeFloor"].as_f64().unwrap() - 0.40).abs() < 1e-12);
        assert!((bt["config"]["breadthFullThreshold"].as_f64().unwrap() - 0.50).abs() < 1e-12);
        assert!((bt["config"]["breadthFloor"].as_f64().unwrap() - 0.40).abs() < 1e-12);
        assert!((bt["config"]["maxPortfolioDd"].as_f64().unwrap() - 0.25).abs() < 1e-12);
        assert!((bt["config"]["ddHaltBudgetFrac"].as_f64().unwrap() - 0.8).abs() < 1e-12);
        assert!(bt["alerts"].is_array());
        assert!(!bt.to_string().to_ascii_uppercase().contains("GLD"));

        // 3 Crypto × 3 trang OKX (300 + 100 + 20, history-candles giới hạn 100/trang) + 8 Yahoo × 1 request.
        {
            let log = requests.lock().unwrap();
            let okx = log.iter().filter(|r| r.contains("/api/v5/market/")).count();
            let yahoo = log.iter().filter(|r| r.contains("/v8/finance/chart/")).count();
            assert_eq!(okx, 9, "OKX requests");
            assert_eq!(yahoo, 8, "Yahoo requests");
            assert!(log.iter().all(|r| r.to_ascii_lowercase().contains("user-agent:")));
            assert!(log
                .iter()
                .filter(|r| r.contains("/v8/finance/chart/"))
                .all(|r| r.contains("range=5y&interval=1d")));
            assert!(log
                .iter()
                .filter(|r| r.contains("history-candles"))
                .all(|r| r.contains("limit=100&after=")));
        }

        // Cache SQLite đã được ghi (roundtrip) và lần gọi sau là warm: 0 HTTP call thêm.
        {
            let conn = db::open_file(&state.db_path()).unwrap();
            assert_eq!(db::count_daily_candles_cache(&conn, "BTC-USDT").unwrap(), days as usize);
            let nvda_days = (0..days)
                .filter(|i| crate::feeds::is_us_equity_market_day(first_day + i * crate::feeds::DAY_MS))
                .count();
            assert_eq!(db::count_daily_candles_cache(&conn, "NVDA").unwrap(), nvda_days);
            let tail = db::load_daily_candles_cache(&conn, "BTC-USDT", 1).unwrap();
            assert_eq!(tail[0].ts, last_day);
        }
        let requests_after_first = requests.lock().unwrap().len();
        let (st_warm, warm) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"preset": "CRYPTO_TECH_CORE", "allocationMode": "rotation", "bars": days})),
        )
        .await;
        assert_eq!(st_warm, StatusCode::OK, "{warm}");
        assert_eq!(warm["degraded"], false);
        assert_eq!(warm["sources"].as_array().unwrap().iter().map(|s| s.as_str().unwrap()).collect::<Vec<_>>(), vec!["sqlite_cache"]);
        assert_eq!(requests.lock().unwrap().len(), requests_after_first, "warm call must not hit the network");

        // Request không truyền profile/strategyPreset/allocationMode: single pair Crypto mặc định rotation 1D.
        let requests_before_single = requests.lock().unwrap().len();
        let (st_single, single) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"pair": "BTC-USDT", "bars": days})),
        )
        .await;
        assert_eq!(st_single, StatusCode::OK, "{single}");
        assert_eq!(single["mode"], "rotation");
        assert_eq!(single["timeframe"], "1D");
        assert_eq!(single["strategyPreset"], "ROTATION_1D");
        assert_eq!(single["allocationMode"], "rotation");
        assert_eq!(single["pairs"], json!(["BTC-USDT"]));
        assert!(single["metrics"]["finalUsd"].as_f64().is_some());
        assert_eq!(
            requests.lock().unwrap().len(),
            requests_before_single,
            "single-pair rotation warm cache must not hit the network"
        );

        // Preset CRYPTO_4H_TREND_ONLY chạy thật backtester DONCHIAN_4H (nến 4H OKX, Crypto EW).
        let (st_don, don) = authed_req(
            router(state.clone()),
            "POST",
            "/api/v4/backtest",
            "tok-rotation",
            Some(json!({"preset": "CRYPTO_4H_TREND_ONLY", "strategyPreset": "DONCHIAN_4H", "bars": 200})),
        )
        .await;
        assert_eq!(st_don, StatusCode::OK, "{don}");
        assert_eq!(don["mode"], "rotation");
        assert_eq!(don["timeframe"], "4H");
        assert_eq!(don["preset"], "CRYPTO_4H_TREND_ONLY");
        assert_eq!(don["allocationMode"], "equal_weight");
        assert_eq!(don["strategyPreset"], "DONCHIAN_4H");
        assert_eq!(don["pairs"].as_array().unwrap().len(), 3);
        assert_eq!(don["warmupRequired"], DONCHIAN_WARMUP_BARS);
        assert_eq!(don["warmupReady"], true);
        assert!(don["equityCurve"].as_array().unwrap().len() > 0);
        assert_eq!(don["config"]["costBpsPerSide"], 10.0);

        if let Ok(mut stream) = std::net::TcpStream::connect(addr) {
            let _ = stream.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        let _ = srv.join();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
