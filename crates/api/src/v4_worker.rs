//! Autonomous V4 24/7 Worker (Unified Paper / DryRun / Live Arbitrum & Solana).
//!
//! Thay thế hoàn toàn mô hình V3 cũ khi `STRATEGY_VERSION != "V3"` (mặc định `"V4"`):
//! - Lưu trạng thái độc lập từng `(network, pair)` vào SQLite bảng `pair_states` (không va `v3_state WHERE id=1`).
//! - Chạy `RecoveryGate` (`recover_orders_on_startup` + `persist_recovery_gate`) mỗi lượt khởi động & mỗi tick:
//!   chặn `BUY` mới với `UNKNOWN_TX_STATE` nếu còn lệnh `UNKNOWN`/`BROADCAST`/`SIGNED` chưa đối soát.
//! - Warmup nhân quả `>= 505` nến 1H từ `feeds.consensus_candles_cached` -> `V4Strategy::restore_account_state` -> `step_bar`.
//! - Chỉ gọi `confirm_buy` / `confirm_exit` SAU KHI `ExecutionAdapter` xác nhận fill thật (lệnh `BUY` lỗi
//!   tuyệt đối không làm lật `position = Some(...)`).
//! - Ghi nguyên tử `HEARTBEAT_FILE` mỗi tick (`serviceRunning: true`) và `paper-summary.json` (tối đa 100 dòng).

use std::path::Path;
use std::time::Duration;

use alloy::primitives::Address;
use rusqlite::Connection;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use engine::breaker::BREAKER_IDLE;
use engine::chain::alloy_reader::AlloyRawSender;
use engine::chain::nonce::NonceLane;
use engine::chain::resolve_rpc_endpoints;
use engine::chain::signer::{make_signer, Signer};
use engine::chain::solana::{
    HttpSolanaTransport, SolanaChainClient, SolanaKeypair, SolanaTransport,
};
use engine::config::{Mode, Network};
use engine::db::{self, TradeRecord};
use engine::gates::IntentType;
use engine::recovery::{
    persist_recovery_gate, recover_orders_on_startup, OrderRecoveryReport, RecoveryCompliance,
    RecoveryKind, CODE_RECOVERY_BLOCKED,
};
use engine::v4_features::{CandleBar, V4_WARMUP_BARS};
use engine::v4_sizing::{V4KellyStats, V4SizingConfig};
use engine::v4_strategy::{
    V4Action, V4ExitReason, V4PositionState, V4Strategy, V4StrategyConfig,
};

use crate::app::AppState;
use crate::execution::{
    run_protective_exit_with_escalation, ArbitrumLiveContext, DexSafetyInput, ExecSide,
    ExecutionAdapter, ExecutionContext, OrderExecRequest, ProtectiveExitEscalation,
    SolanaLiveContext, V4OrderChainReader,
};
use crate::supabase::SupabaseConfig;

pub const DEFAULT_INITIAL_EQUITY_USD: f64 = 1_000.0;
const MAX_PAPER_SUMMARY_ROWS: usize = 100;
const FALLBACK_ARB_GAS_USD: f64 = 0.05;
const FALLBACK_SOL_GAS_USD: f64 = 0.01;

/// Số nến 1H/4H tối đa giữ trong RAM cho chiến lược intraday của MỖI cặp (spec §5.1 — N6000/4GB).
/// Warm-up V4 cần 505 nến ⇒ ngưỡng này chỉ chặn việc phình to trong tương lai, không cắt warm-up hiện tại.
pub const LIVE_INTRADAY_MAX_BARS: usize = 600;
/// Số close 1D tối đa giữ trong RAM cho rotation live của MỖI cặp (spec §5.1). Backtest 5 năm là luồng
/// khác (xem `v4_live::ROTATION_MAX_DAILY_BARS`), không bị giới hạn này chạm tới.
pub const LIVE_ROTATION_MAX_DAILY_BARS: usize = 200;
/// Số nến 1H đọc từ cache để suy ra close 1D cho rotation live: 54 ngày — đủ EMA50 ngày + lợi suất 30 ngày.
const LIVE_ROTATION_SOURCE_HOURLY_BARS: usize = 1_300;

/// Các khoá `runtime_config` cho rotation live: đỉnh vốn và equity history (vol-targeting).
pub(crate) const PORTFOLIO_PEAK_KEY: &str = "v4_portfolio_peak_equity_usd";
pub(crate) const PORTFOLIO_EQUITY_HISTORY_KEY: &str = "v4_portfolio_equity_history";
/// Khoá legacy (< V4.2) chỉ còn dùng để dọn dẹp khi paper reset; V4.2 không còn halt/re-arm DD.
pub(crate) const PORTFOLIO_DD_HALTED_SINCE_KEY: &str = "v4_portfolio_dd_halted_since_ms";
pub(crate) const PORTFOLIO_DD_REARM_STREAK_KEY: &str = "v4_portfolio_dd_rearm_streak";
pub(crate) const PORTFOLIO_DD_REARM_LAST_DAY_KEY: &str = "v4_portfolio_dd_rearm_last_day";
/// Số ngày tối đa giữ equity history trong RAM/JSON (spec §5.1: ring-buffer 200 ngày 1D).
const PORTFOLIO_EQUITY_HISTORY_MAX_DAYS: usize = 200;

/// Ngưỡng số dư SOL tối thiểu để MỞ vị thế mới trên Solana (spec §5.3: `0.02 SOL`).
pub const DEFAULT_MIN_SOL_GAS_BALANCE: f64 = 0.02;
/// 1 SOL = 10^8 lamports.
pub const LAMPORTS_PER_SOL: f64 = 1_000_000_000.0;
/// Khoá env override của ngưỡng gas (SOL).
pub const MIN_SOL_GAS_BALANCE_ENV: &str = "MIN_SOL_GAS_BALANCE";
/// Nhịp lặp lại cảnh báo `LOW_GAS_BALANCE` (event + Telegram) khi gas vẫn thấp — chống spam.
pub const LOW_GAS_ALERT_INTERVAL_MS: i64 = 3_600_000;
/// Khoá env khoảng nghỉ giữa hai lần thử thoát phòng vệ (mặc định 3 giây, spec §5.2).
pub const PROTECTIVE_EXIT_RETRY_INTERVAL_MS_ENV: &str = "PROTECTIVE_EXIT_RETRY_INTERVAL_MS";

/// Kết quả kiểm tra số dư SOL trả phí trước khi mở vị thế mới (spec §5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GasBalanceCheck {
    /// Đủ SOL (≥ ngưỡng) HOẶC cổng không áp dụng (không phải LIVE Solana / không có ví ký).
    Ok,
    /// Dưới ngưỡng ⇒ chặn mở vị thế mới + cảnh báo `LOW_GAS_BALANCE` (kèm số dư đọc được, lamports).
    Low { lamports: u64 },
    /// Không đọc được số dư (lỗi RPC) ⇒ không kết luận; tầng thực thi vẫn tự chặn fail-closed (`GAS_NOT_READY`).
    Unknown,
}

/// Phân loại số dư SOL: `None` = không đọc được. Đúng bằng ngưỡng vẫn là đủ (spec: "< 0.02 SOL" mới cảnh báo).
pub fn classify_sol_gas_balance(lamports: Option<u64>, min_lamports: u64) -> GasBalanceCheck {
    match lamports {
        Some(v) if v >= min_lamports => GasBalanceCheck::Ok,
        Some(v) => GasBalanceCheck::Low { lamports: v },
        None => GasBalanceCheck::Unknown,
    }
}

/// Ngưỡng gas (lamports) từ env, mặc định 0.02 SOL. Giá trị thiếu/lạ/≤ 0 ⇒ mặc định (không tắt được cổng).
pub fn min_sol_gas_lamports(get: impl Fn(&str) -> Option<String>) -> u64 {
    get(MIN_SOL_GAS_BALANCE_ENV)
        .and_then(|v| v.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| (v * LAMPORTS_PER_SOL).round() as u64)
        .unwrap_or((DEFAULT_MIN_SOL_GAS_BALANCE * LAMPORTS_PER_SOL) as u64)
}

/// Khoá `runtime_config` ghi lúc gần nhất phát cảnh báo `LOW_GAS_BALANCE` (ms) — để throttle.
pub const LOW_GAS_ALERT_AT_KEY: &str = "low_gas_alert_at_ms";

/// Đọc số dư SOL của ví ký TRƯỚC khi mở vị thế mới (spec §5.3). Chỉ áp cho LIVE trên Solana có ví — mọi
/// trường hợp khác (PAPER/DRY_RUN/Arbitrum/chưa có ngữ cảnh ký) trả `Ok` = không chặn.
fn sol_gas_balance_check<T: SolanaTransport>(
    state: &AppState,
    network: Network,
    exec_mode: Mode,
    exec_ctx: &ExecutionContext<'_, T>,
) -> GasBalanceCheck {
    if !network.is_solana() || exec_mode != Mode::Live {
        return GasBalanceCheck::Ok;
    }
    let Some(sol) = exec_ctx.sol.as_ref() else {
        return GasBalanceCheck::Ok;
    };
    let min = min_sol_gas_lamports(|key| env_or_process(state, key));
    classify_sol_gas_balance(
        sol.client
            .get_balance_lamports(&sol.keypair.pubkey_base58())
            .ok(),
        min,
    )
}

/// `true` nếu đã đến hạn phát cảnh báo gas thấp (mặc định 1 giờ/lần kể từ lần gần nhất).
fn low_gas_alert_due(conn: &Connection, now_ms: i64) -> bool {
    let last = db::get_runtime_config(conn, LOW_GAS_ALERT_AT_KEY)
        .ok()
        .flatten()
        .and_then(|r| serde_json::from_str::<i64>(&r.value_json).ok())
        .unwrap_or(0);
    now_ms.saturating_sub(last) >= LOW_GAS_ALERT_INTERVAL_MS
}

/// Dữ liệu + ngưỡng an toàn DEX đi kèm lệnh MUA (spec §5.2). Ngưỡng đọc từ env
/// (`MIN_POOL_LIQUIDITY_USD`, `MAX_PRICE_IMPACT_BPS`). Chỉ lệnh MUA LIVE trên Solana đọc thanh khoản
/// pool (DexScreener) — đọc không được ⇒ `None` ⇒ tầng thực thi từ chối `LOW_POOL_LIQUIDITY` (fail-closed).
fn dex_safety_for_buy(state: &AppState, network: Network, exec_mode: Mode, pair: &str) -> DexSafetyInput {
    let limits = DexSafetyInput::default().from_env_with(|key| {
        state
            .env_f64(key)
            .or_else(|| env_or_process(state, key).and_then(|v| v.trim().parse::<f64>().ok()))
    });
    if network.is_solana() && exec_mode == Mode::Live {
        DexSafetyInput {
            pool_liquidity_usd: state.feeds.solana_pool_liquidity_usd_for_pair(pair),
            ..limits
        }
    } else {
        limits
    }
}

/// Chính sách leo thang trượt giá cho lệnh thoát phòng vệ (spec §5.2): bậc thang 50 → 100 → 200 bps cố định,
/// chỉ khoảng nghỉ là cấu hình được (test rút ngắn về 0).
pub fn protective_exit_escalation_policy(get: impl Fn(&str) -> Option<String>) -> ProtectiveExitEscalation {
    let interval_ms = get(PROTECTIVE_EXIT_RETRY_INTERVAL_MS_ENV)
        .and_then(|v| v.trim().parse::<u64>().ok())
        .unwrap_or(3_000)
        .min(60_000);
    ProtectiveExitEscalation {
        interval: Duration::from_millis(interval_ms),
        ..ProtectiveExitEscalation::default()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum V4TickOutcome {
    Halted,
    RecoveryBlocked(String),
    /// Cặp không thuộc allowlist của mạng runtime — bỏ qua, không trade.
    PairNotAllowed(String),
    WarmupInsufficient(usize),
    AlreadyProcessed(u64),
    Evaluated {
        hour_index: u64,
        action: String,
        filled: bool,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct V4PairWorkerState {
    pub equity_usd: f64,
    pub initial_equity_usd: f64,
    pub peak_equity_usd: f64,
    pub position: Option<V4PositionState>,
    pub base_qty: f64,
    pub kelly_stats: V4KellyStats,
    pub cooldown_bars: u32,
    pub last_bar_h: u64,
    pub open_cycle_id: Option<String>,
    pub trades_count: u64,
    pub wins_count: u64,
    pub losses_count: u64,
    pub total_gas_usd: f64,
    pub last_action: String,
    pub last_reason: String,
    pub last_updated_ms: i64,
    #[serde(default)]
    pub last_regime: Option<engine::v4_regime::V4Regime>,
    #[serde(default)]
    pub last_regime_prob: Option<f64>,
    #[serde(default)]
    pub last_annualized_vol: Option<f64>,
}

impl Default for V4PairWorkerState {
    fn default() -> Self {
        Self {
            equity_usd: DEFAULT_INITIAL_EQUITY_USD,
            initial_equity_usd: DEFAULT_INITIAL_EQUITY_USD,
            peak_equity_usd: DEFAULT_INITIAL_EQUITY_USD,
            position: None,
            base_qty: 0.0,
            kelly_stats: V4KellyStats::default(),
            cooldown_bars: 0,
            last_bar_h: 0,
            open_cycle_id: None,
            trades_count: 0,
            wins_count: 0,
            losses_count: 0,
            total_gas_usd: 0.0,
            last_action: "INIT".to_string(),
            last_reason: "INITIALIZED".to_string(),
            last_updated_ms: 0,
            last_regime: None,
            last_regime_prob: None,
            last_annualized_vol: None,
        }
    }
}

pub fn env_or_process(state: &AppState, key: &str) -> Option<String> {
    state
        .env_str(key)
        .map(str::to_string)
        .or_else(|| {
            std::env::var(key)
                .ok()
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
        })
}

fn worker_interval_secs(state: &AppState) -> u64 {
    env_or_process(state, "V4_WORKER_INTERVAL_S")
        .or_else(|| env_or_process(state, "V3_WORKER_INTERVAL_S"))
        .and_then(|v| v.parse::<u64>().ok())
        .map(|s| s.max(1))
        .unwrap_or(60)
}

pub fn resolve_exec_mode(state: &AppState) -> Mode {
    let exec_env = env_or_process(state, "EXECUTION_MODE");
    if state.config.mode == Mode::Live
        || exec_env
            .as_deref()
            .is_some_and(|v| v.eq_ignore_ascii_case("LIVE"))
    {
        Mode::Live
    } else if state.config.mode == Mode::DryRun
        || exec_env
            .as_deref()
            .is_some_and(|v| v.eq_ignore_ascii_case("DRY_RUN"))
    {
        Mode::DryRun
    } else {
        Mode::Paper
    }
}

/// Parse `ENABLED_PAIRS` theo allowlist của mạng runtime: chuẩn hoá uppercase, loại trùng, bỏ qua
/// (không trade) cặp lạ hoặc cặp của mạng khác. Nếu rỗng sau khi lọc ⇒ fallback phải hợp lệ với mạng
/// (nếu `fallback_pair` cũng không hợp lệ thì dùng cặp mặc định của mạng).
pub fn parse_enabled_pairs_raw(
    raw: Option<&str>,
    fallback_pair: &str,
    network: &str,
) -> Vec<String> {
    let mut out = Vec::new();
    for part in raw.unwrap_or("").split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(canonical) = crate::app::canonical_pair_for_network(network, trimmed) {
            let s = canonical.to_string();
            if !out.contains(&s) {
                out.push(s);
            }
        }
    }
    if out.is_empty() {
        let fallback = crate::app::canonical_pair_for_network(network, fallback_pair)
            .unwrap_or_else(|_| crate::app::default_pair_for_network(network));
        out.push(fallback.to_string());
    } else if let Ok(fallback) = crate::app::canonical_pair_for_network(network, fallback_pair) {
        if !out.iter().any(|p| p == fallback) {
            // Cặp đang giao dịch (tradingPair) luôn nằm trong vòng xoay để lựa chọn người dùng có hiệu lực.
            out.insert(0, fallback.to_string());
        }
    }
    out
}

fn runtime_network_str(state: &AppState) -> String {
    if let Ok(rt) = state.runtime_v3.try_read() {
        return rt.network_enum().as_str().to_string();
    }
    engine::config::Network::parse(
        state.env.get("NETWORK").map(String::as_str),
        state.env.get("CHAIN_ID").map(String::as_str),
    )
    .as_str()
    .to_string()
}

pub fn parse_enabled_pairs(state: &AppState, fallback_pair: &str) -> Vec<String> {
    let raw = env_or_process(state, "ENABLED_PAIRS");
    let network = runtime_network_str(state);
    parse_enabled_pairs_raw(raw.as_deref(), fallback_pair, &network)
}

fn parse_enabled_pairs_for_network(
    state: &AppState,
    fallback_pair: &str,
    network: &str,
) -> Vec<String> {
    let raw = env_or_process(state, "ENABLED_PAIRS");
    parse_enabled_pairs_raw(raw.as_deref(), fallback_pair, network)
}

pub async fn run_strategy_tick_once(state: &AppState) -> Result<(), String> {
    let ver = state.runtime_v3.read().await.normalized_strategy_version();
    if ver == "V3" {
        match crate::v3_worker::run_v3_worker_tick(state).await {
            Ok(outcome) => {
                tracing::debug!(?outcome, "strategy tick (V3) completed");
                Ok(())
            }
            Err(err) => Err(format!("v3_worker tick failed: {err}")),
        }
    } else {
        match run_v4_worker_tick(state).await {
            Ok(outcome) => {
                tracing::debug!(?outcome, "strategy tick (V4) completed");
                Ok(())
            }
            Err(err) => Err(format!("v4_worker tick failed: {err}")),
        }
    }
}

/// Khởi động vòng chạy nền thống nhất, tự động chuyển đổi nóng `V4 <-> V3` theo `state.runtime_v3`.
pub fn spawn_strategy_worker(state: AppState) {
    tokio::spawn(async move {
        loop {
            let (ver, active_pair) = {
                let rt = state.runtime_v3.read().await;
                (rt.normalized_strategy_version(), rt.trading_pair.clone())
            };
            if ver == "V3" {
                if let Err(err) = run_strategy_tick_once(&state).await {
                    tracing::warn!(error = %err, "strategy_worker tick failed (will retry)");
                }
            } else {
                let pairs = parse_enabled_pairs(&state, &active_pair);
                for (index, pair) in pairs.into_iter().enumerate() {
                    // Spec §5.1 (live): các cặp được tải TUẦN TỰ (tối đa 1 kết nối đang bay của luồng
                    // này) và cách nhau 150–250ms ⇒ không dồn HTTP cùng lúc. Lỗi MỘT cặp chỉ được ghi
                    // log rồi bỏ qua — không làm đổ cả vòng lặp.
                    if index > 0 {
                        tokio::time::sleep(Duration::from_millis(
                            crate::feeds::fetch_stagger_ms(index),
                        ))
                        .await;
                    }
                    if let Err(err) = run_v4_worker_tick_for_pair(&state, &pair).await {
                        tracing::warn!(pair = %pair, error = %err, "v4_worker pair tick failed (will retry)");
                    }
                }
            }
            let interval_s = {
                let ver = state.runtime_v3.read().await.normalized_strategy_version();
                if ver == "V3" {
                    crate::v3_worker::worker_interval_secs(&state)
                } else {
                    worker_interval_secs(&state)
                }
            };
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_secs(interval_s)) => {}
                _ = state.worker_wakeup.notified() => {}
            }
        }
    });
}

/// Ghi nguyên tử file heartbeat (`<path>.tmp` -> rename) để `host::read_host_indicators`
/// luôn thấy tiến trình đang sống (`serviceRunning: true`).
pub fn write_heartbeat_atomic(path: &Path, payload: &Value) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent).map_err(|e| format!("heartbeat_mkdir: {e}"))?;
        }
    }
    let tmp_path = path.with_extension("json.tmp");
    let body = serde_json::to_string_pretty(payload).map_err(|e| format!("heartbeat_json: {e}"))?;
    std::fs::write(&tmp_path, body.as_bytes()).map_err(|e| format!("heartbeat_write_tmp: {e}"))?;
    std::fs::rename(&tmp_path, path).map_err(|e| format!("heartbeat_rename: {e}"))?;
    Ok(())
}

/// Ghi nguyên tử `paper-summary.json` giữ tối đa 100 dòng lịch sử chu kỳ gần nhất.
#[allow(clippy::too_many_arguments)]
pub fn write_v4_paper_summary_atomic(
    conn: &Connection,
    report_path: &Path,
    mode: Mode,
    network: Network,
    pair: &str,
    pair_state: &V4PairWorkerState,
    started_at_ms: i64,
    now_ms: i64,
    action_label: &str,
    reason_label: &str,
    intent_type: Option<&str>,
    cycle_id: Option<&str>,
    price: Option<f64>,
    tx_hash: Option<&str>,
) -> Result<(), String> {
    let reset_at_ms: i64 = db::get_runtime_config(conn, "paper_reset_at_ms")
        .ok()
        .flatten()
        .and_then(|r| serde_json::from_str::<i64>(&r.value_json).ok())
        .unwrap_or(0);
    let reset_event_id: i64 = db::get_runtime_config(conn, "paper_reset_event_id")
        .ok()
        .flatten()
        .and_then(|r| serde_json::from_str::<i64>(&r.value_json).ok())
        .unwrap_or(0);

    let existing_json: Option<Value> = std::fs::read_to_string(report_path)
        .ok()
        .and_then(|txt| serde_json::from_str::<Value>(&txt).ok());
    let mut cycles: Vec<Value> = existing_json
        .as_ref()
        .and_then(|v| v.get("cycles").and_then(Value::as_array).cloned())
        .unwrap_or_default();
    if reset_at_ms > 0 {
        cycles.retain(|c| c.get("atMs").and_then(Value::as_i64).unwrap_or(0) >= reset_at_ms);
    }

    cycles.push(json!({
        "atMs": now_ms,
        "cycleId": cycle_id,
        "network": network.as_str(),
        "pair": pair,
        "action": action_label,
        "reason": reason_label,
        "intentType": intent_type,
        "price": price,
        "equityUsd": pair_state.equity_usd,
        "txHash": tx_hash,
    }));
    if cycles.len() > MAX_PAPER_SUMMARY_ROWS {
        let drop_n = cycles.len() - MAX_PAPER_SUMMARY_ROWS;
        cycles.drain(0..drop_n);
    }

    let (trades, wins, losses): (i64, i64, i64) = conn
        .query_row(
            "SELECT \
               COUNT(*), \
               COALESCE(SUM(CASE WHEN realized_pnl_usd > 0 THEN 1 ELSE 0 END), 0), \
               COALESCE(SUM(CASE WHEN realized_pnl_usd <= 0 THEN 1 ELSE 0 END), 0) \
             FROM trades WHERE side = 'EXIT' AND at_ms >= ?1",
            rusqlite::params![reset_at_ms],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .unwrap_or((
            pair_state.trades_count as i64,
            pair_state.wins_count as i64,
            pair_state.losses_count as i64,
        ));

    let alerts: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM events WHERE event IN ('V4_EXIT', 'V4_BUY_REJECTED', 'RECOVERY_GATE', 'LOW_GAS_BALANCE', 'V4_EXIT_RETRY') AND id > ?1",
            rusqlite::params![reset_event_id],
            |r| r.get(0),
        )
        .unwrap_or(0);

    // Mã cảnh báo cho dashboard (`/api/alerts` → `codes`): trước đây luôn là `{}` ⇒ `LOW_GAS_BALANCE`,
    // `LOW_POOL_LIQUIDITY`, `STALE_DATA`… bị từ chối mà dashboard không thấy mã nào.
    let alert_codes: std::collections::BTreeMap<String, i64> = conn
        .prepare(
            "SELECT event, payload FROM events \
             WHERE id > ?1 AND event IN ('V4_BUY_REJECTED', 'LOW_GAS_BALANCE', 'V4_EXIT_RETRY') \
             ORDER BY id DESC LIMIT 500",
        )
        .and_then(|mut stmt| {
            let rows = stmt.query_map(rusqlite::params![reset_event_id], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
        })
        .map(|rows| alert_codes_from_events(&rows))
        .unwrap_or_default();

    let prev_finished = existing_json
        .as_ref()
        .and_then(|v| v.get("finishedAtMs").and_then(Value::as_i64))
        .unwrap_or(0);
    let mut decisions = if reset_at_ms > 0 && prev_finished < reset_at_ms {
        serde_json::Map::new()
    } else {
        existing_json
            .as_ref()
            .and_then(|v| v.get("decisions").and_then(Value::as_object).cloned())
            .unwrap_or_default()
    };
    let prev_count = decisions
        .get(action_label)
        .and_then(Value::as_i64)
        .unwrap_or(0);
    decisions.insert(action_label.to_string(), json!(prev_count + 1));

    let summary = json!({
        "strategyVersion": "V4",
        "mode": mode.as_str(),
        "network": network.as_str(),
        "pair": pair,
        "runId": format!("v4-worker-{started_at_ms}"),
        "startedAtMs": started_at_ms,
        "finishedAtMs": now_ms,
        "stoppedBy": Value::Null,
        "cyclesRun": cycles.len(),
        "decisions": decisions,
        "alerts": alerts,
        "alertCodes": alert_codes,
        "wroteCycles": cycles.len(),
        "initialEquityUsd": pair_state.initial_equity_usd,
        "finalEquityUsd": pair_state.equity_usd,
        "trades": trades,
        "wins": wins,
        "losses": losses,
        "cycles": cycles,
    });

    if let Some(parent) = report_path.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("summary_mkdir: {e}"))?;
    }
    let tmp_path = report_path.with_extension("json.tmp");
    let body = serde_json::to_string_pretty(&summary).map_err(|e| format!("summary_json: {e}"))?;
    std::fs::write(&tmp_path, body.as_bytes()).map_err(|e| format!("summary_write_tmp: {e}"))?;
    std::fs::rename(&tmp_path, report_path).map_err(|e| format!("summary_rename: {e}"))?;
    Ok(())
}

/// Đếm mã cảnh báo từ các dòng `events` (event, payload): `V4_BUY_REJECTED` lấy `code` trong payload,
/// sự kiện cảnh báo vận hành dùng chính tên sự kiện. Hàm THUẦN — payload hỏng được bỏ qua, không panic.
pub(crate) fn alert_codes_from_events(rows: &[(String, String)]) -> std::collections::BTreeMap<String, i64> {
    let mut out = std::collections::BTreeMap::new();
    for (event, payload) in rows {
        let code = serde_json::from_str::<Value>(payload)
            .ok()
            .and_then(|v| {
                v.get("code")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|c| !c.is_empty())
                    .map(str::to_string)
            })
            .unwrap_or_else(|| event.clone());
        *out.entry(code).or_insert(0) += 1;
    }
    out
}

/// Chạy `RecoveryGate` trên bảng `orders` và ghi nhận kết quả `RECOVERY_GATE` vào `events`.
pub fn run_v4_recovery_gate<T: SolanaTransport>(
    conn: &Connection,
    chain_reader: &V4OrderChainReader<'_, T>,
    now_ms: i64,
) -> Result<OrderRecoveryReport, String> {
    let report = recover_orders_on_startup(conn, chain_reader, now_ms, BREAKER_IDLE)
        .map_err(|e| format!("v4_recovery_fsm: {e}"))?;

    let kind = if !report.entry_allowed {
        if report.resolved > 0 {
            RecoveryKind::Mixed
        } else {
            RecoveryKind::UnknownTxState
        }
    } else if report.resolved > 0 {
        RecoveryKind::Filled
    } else {
        RecoveryKind::Nothing
    };

    let compliance = RecoveryCompliance {
        kind,
        plan: engine::recovery::recovery_plan(kind),
        actions: report
            .transitions
            .iter()
            .map(|t| format!("{} {}->{:?}", t.order_id, t.pair, t.to))
            .collect(),
        allow_entry: report.entry_allowed,
        allow_exits: report.entry_allowed,
        block_code: if report.entry_allowed {
            None
        } else {
            Some(CODE_RECOVERY_BLOCKED)
        },
    };
    let reconcile_clean = report.unresolved_order_ids.is_empty();
    persist_recovery_gate(
        conn,
        now_ms,
        &compliance,
        reconcile_clean,
        &report.unresolved_order_ids,
    )
    .map_err(|e| format!("persist_recovery_gate: {e}"))?;

    Ok(report)
}

fn sync_supabase_heartbeat(
    state: &AppState,
    sb: Option<&SupabaseConfig>,
    network: Network,
    status: &str,
    now_ms: i64,
) {
    let Some(sb_cfg) = sb else {
        return;
    };
    let deploy = if state.cloud_mode { "CLOUD" } else { "LOCAL" };
    let net = network.as_str();
    let instance_id = env_or_process(state, "BOT_INSTANCE_ID")
        .unwrap_or_else(|| format!("{}-{}", deploy.to_ascii_lowercase(), net));
    let name = env_or_process(state, "BOT_INSTANCE_NAME")
        .unwrap_or_else(|| format!("ATH V4 Bot ({deploy} · {net})"));
    let row = crate::supabase::BotInstanceRow {
        instance_id,
        license_key: None,
        name,
        deployment_mode: deploy.to_string(),
        network: net.to_string(),
        execution_mode: resolve_exec_mode(state).as_str().to_string(),
        last_heartbeat_ms: Some(now_ms),
        status: status.to_string(),
    };
    if let Err(err) = sb_cfg.upsert_bot_instance(&row) {
        tracing::warn!(error = %err, "v4_worker: supabase heartbeat sync failed");
    }
}

pub async fn run_v4_worker_tick(state: &AppState) -> Result<V4TickOutcome, String> {
    let active_pair = state.runtime_v3.read().await.trading_pair.clone();
    run_v4_worker_tick_for_pair(state, &active_pair).await
}

pub async fn run_v4_worker_tick_for_pair(
    state: &AppState,
    pair: &str,
) -> Result<V4TickOutcome, String> {
    let st = state.clone();
    let pair_owned = pair.to_string();
    let (outcome, alert_opt) = crate::app::blocking("v4_worker_tick", move || {
        run_v4_worker_tick_production_for(&st, Some(&pair_owned))
    })
    .await??;

    if let Some(msg) = alert_opt {
        crate::telegram::send_push_alert(state, &msg).await;
    }
    Ok(outcome)
}

fn run_v4_worker_tick_production_for(
    state: &AppState,
    pair_override: Option<&str>,
) -> Result<(V4TickOutcome, Option<String>), String> {
    let exec_mode = resolve_exec_mode(state);
    let rt = state.runtime_v3.blocking_read().clone();
    let network = rt.network_enum();

    if exec_mode != Mode::Live {
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        return run_v4_worker_tick_with_exec_for(
            state,
            state.solana_client.as_deref(),
            &mut ctx,
            pair_override,
        );
    }

    // Spec §5.3: LIVE chỉ được xác nhận bởi đúng một chuỗi (`LIVE_CONFIRM=CONFIRM_LIVE`) — một nguồn
    // sự thật duy nhất ở `engine::config`. Chưa xác nhận ⇒ KHÔNG dựng ngữ cảnh ký/phát (fail-closed).
    let live_confirmed = env_or_process(state, engine::config::LIVE_CONFIRM_ENV)
        .is_some_and(|v| v.trim() == engine::config::LIVE_CONFIRM_VALUE);
    if !live_confirmed {
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        return run_v4_worker_tick_with_exec_for(
            state,
            state.solana_client.as_deref(),
            &mut ctx,
            pair_override,
        );
    }

    match network {
        Network::Arbitrum => {
            let Some(ref arb_al) = state.arbitrum_allowlist else {
                let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
                return run_v4_worker_tick_with_exec_for(
                    state,
                    state.solana_client.as_deref(),
                    &mut ctx,
                    pair_override,
                );
            };
            let pk = env_or_process(state, "PRIVATE_KEY").unwrap_or_default();
            let mut effective_rpc_env = (*state.env).clone();
            for key in [
                "ARB_RPC_PRIMARY",
                "RPC_URL_PRIMARY",
                "ARB_RPC_FALLBACK_1",
                "RPC_URL_FALLBACK",
                "ARB_RPC_FALLBACK_2",
                "RPC_RECOVERY_COOLDOWN_MS",
            ] {
                if effective_rpc_env
                    .get(key)
                    .map(|v| v.trim().is_empty())
                    .unwrap_or(true)
                {
                    if let Some(val) = env_or_process(state, key) {
                        effective_rpc_env.insert(key.to_string(), val);
                    }
                }
            }
            let endpoints = resolve_rpc_endpoints(&effective_rpc_env);
            let active_label = state
                .failover
                .as_ref()
                .map(|f| f.telemetry().active_endpoint);
            let primary_rpc = active_label
                .as_deref()
                .and_then(|lbl| endpoints.iter().find(|ep| ep.label == lbl).cloned())
                .or_else(|| endpoints.into_iter().next());
            let signer_opt = if pk.is_empty() {
                None
            } else {
                make_signer(&pk).ok()
            };
            let sender_opt = primary_rpc
                .as_ref()
                .and_then(|ep| AlloyRawSender::new(&ep.url, "primary").ok());

            let wallet_matches = match (&signer_opt, env_or_process(state, "WALLET_ADDRESS")) {
                (Some(s), Some(w)) => w
                    .parse::<Address>()
                    .is_ok_and(|addr| addr == s.address()),
                _ => false,
            };

            if let (Some(signer), Some(sender)) = (
                signer_opt.filter(|_| wallet_matches),
                sender_opt,
            ) {
                let mut lane_guard = state
                    .arbitrum_nonce_lane
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let lane = lane_guard.get_or_insert_with(|| NonceLane::new(signer.address()));
                let cap_bps = state.env_f64("MAX_FEED_QUOTE_DEVIATION_BPS").unwrap_or(100.0);
                let eth_usd = state
                    .feeds
                    .pair_consensus_mid("ETH-USDT", cap_bps, state.now_ms())
                    .price
                    .unwrap_or(2_500.0);
                let gas_price = state
                    .reader
                    .get_gas_price()
                    .map(crate::market::u256_to_u128)
                    .unwrap_or(100_000_000);
                let mut ctx = ExecutionContext::<HttpSolanaTransport> {
                    arb: Some(ArbitrumLiveContext {
                        reader: state.reader.as_ref(),
                        signer: &signer,
                        sender: &sender,
                        nonce_lane: lane,
                        allowlist: arb_al.as_ref(),
                        factory: crate::market::V3_FACTORY_ADDRESS,
                        fee_tiers: vec![500, 3000],
                        eth_usd,
                        max_fee_per_gas: gas_price.saturating_mul(2).max(100_000_000),
                        max_priority_fee_per_gas: 10_000_000,
                        receipt_poll_attempts: 6,
                        receipt_poll_interval: Duration::from_millis(500),
                    }),
                    sol: None,
                };
                run_v4_worker_tick_with_exec_for(
                    state,
                    state.solana_client.as_deref(),
                    &mut ctx,
                    pair_override,
                )
            } else {
                let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
                run_v4_worker_tick_with_exec_for(
                    state,
                    state.solana_client.as_deref(),
                    &mut ctx,
                    pair_override,
                )
            }
        }
        Network::Solana => {
            let Some(ref sol_al) = state.solana_allowlist else {
                let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
                return run_v4_worker_tick_with_exec_for(
                    state,
                    state.solana_client.as_deref(),
                    &mut ctx,
                    pair_override,
                );
            };
            let Some(ref sol_client) = state.solana_client else {
                let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
                return run_v4_worker_tick_with_exec_for(
                    state,
                    state.solana_client.as_deref(),
                    &mut ctx,
                    pair_override,
                );
            };
            let kp_opt = env_or_process(state, "SOLANA_PRIVATE_KEY")
                .and_then(|raw| SolanaKeypair::from_str_secret(&raw).ok());
            let wallet_matches = match (&kp_opt, env_or_process(state, "WALLET_ADDRESS")) {
                (Some(kp), Some(w)) => kp.assert_matches_wallet(&w).is_ok(),
                _ => false,
            };
            let transport_opt = HttpSolanaTransport::new().ok();
            if let (Some(kp), Some(transport)) = (kp_opt.filter(|_| wallet_matches), transport_opt) {
                let cap_bps = state.env_f64("MAX_FEED_QUOTE_DEVIATION_BPS").unwrap_or(100.0);
                let sol_usd = state
                    .feeds
                    .pair_consensus_mid("SOL-USDT", cap_bps, state.now_ms())
                    .price
                    .unwrap_or(150.0);
                let jupiter_base_url = env_or_process(state, "SOLANA_JUPITER_URL")
                    .unwrap_or_else(|| "https://quote-api.jup.ag".to_string());
                let jito_url = env_or_process(state, "SOLANA_JITO_URL");
                let jito_tip = env_or_process(state, "SOLANA_JITO_TIP_LAMPORTS")
                    .and_then(|s| s.parse::<u64>().ok());
                let cu_price = env_or_process(state, "SOLANA_PRIORITY_FEE_MICRO_LAMPORTS")
                    .and_then(|s| s.parse::<u64>().ok());
                let mut ctx = ExecutionContext {
                    arb: None,
                    sol: Some(SolanaLiveContext {
                        client: sol_client.as_ref(),
                        transport: &transport,
                        keypair: &kp,
                        allowlist: sol_al.as_ref(),
                        jupiter_base_url,
                        jito_enabled: rt.solana_jito_enabled,
                        jito_url,
                        jito_tip_lamports: jito_tip,
                        cu_price_micro_lamports: cu_price,
                        sol_usd,
                        receipt_poll_attempts: 8,
                        receipt_poll_interval: Duration::from_millis(500),
                    }),
                };
                run_v4_worker_tick_with_exec_for(
                    state,
                    Some(sol_client.as_ref()),
                    &mut ctx,
                    pair_override,
                )
            } else {
                let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
                run_v4_worker_tick_with_exec_for(
                    state,
                    state.solana_client.as_deref(),
                    &mut ctx,
                    pair_override,
                )
            }
        }
    }
}

pub fn run_v4_worker_tick_with_exec<T: SolanaTransport>(
    state: &AppState,
    sol_client: Option<&SolanaChainClient<T>>,
    exec_ctx: &mut ExecutionContext<'_, T>,
) -> Result<(V4TickOutcome, Option<String>), String> {
    run_v4_worker_tick_with_exec_for(state, sol_client, exec_ctx, None)
}

pub fn run_v4_worker_tick_with_exec_for<T: SolanaTransport>(
    state: &AppState,
    sol_client: Option<&SolanaChainClient<T>>,
    exec_ctx: &mut ExecutionContext<'_, T>,
    pair_override: Option<&str>,
) -> Result<(V4TickOutcome, Option<String>), String> {
    let data_dir = state.data_dir();
    std::fs::create_dir_all(&data_dir)
        .map_err(|e| format!("v4_worker_mkdir({}): {e}", data_dir.display()))?;

    let db_path = state.db_path();
    let conn = db::open_file(&db_path).map_err(|e| format!("v4_worker_db_open: {e}"))?;
    db::migrate(&conn).map_err(|e| format!("v4_worker_db_migrate: {e}"))?;

    let now_ms = state.now_ms();
    let rt = state.runtime_v3.blocking_read().clone();
    let network = rt.network_enum();
    let net_str = network.as_str();
    let raw_pair = pair_override.unwrap_or(&rt.trading_pair);
    let exec_mode = resolve_exec_mode(state);
    let sb = SupabaseConfig::from_env_map(&state.env);
    let heartbeat_path = state.heartbeat_file();

    // Chặn cứng: cặp không thuộc allowlist của mạng runtime ⇒ bỏ qua tick, KHÔNG trade.
    let Some(canonical_pair) = crate::app::canonical_pair_for_network(net_str, raw_pair).ok() else {
        let _ = write_heartbeat_atomic(
            &heartbeat_path,
            &json!({
                "strategyVersion": "V4",
                "status": "PAIR_NOT_ALLOWED",
                "network": net_str,
                "pair": raw_pair,
                "mode": exec_mode.as_str(),
                "atMs": now_ms,
            }),
        );
        return Ok((V4TickOutcome::PairNotAllowed(raw_pair.to_string()), None));
    };

    if state.kill_switch().halted() {
        let _ = write_heartbeat_atomic(
            &heartbeat_path,
            &json!({
                "strategyVersion": "V4",
                "status": "HALTED",
                "network": net_str,
                "pair": canonical_pair,
                "mode": exec_mode.as_str(),
                "atMs": now_ms,
            }),
        );
        sync_supabase_heartbeat(state, sb.as_ref(), network, "HALTED", now_ms);
        return Ok((V4TickOutcome::Halted, None));
    }

    // 1. Run startup/per-tick RecoveryGate across pending orders
    let chain_reader = V4OrderChainReader::new(Some(state.reader.as_ref()), sol_client);
    let recovery = run_v4_recovery_gate(&conn, &chain_reader, now_ms)?;
    let hb_status = if recovery.entry_allowed {
        "RUNNING"
    } else {
        "RECOVERY_BLOCKED"
    };
    let _ = write_heartbeat_atomic(
        &heartbeat_path,
        &json!({
            "strategyVersion": "V4",
            "status": hb_status,
            "network": net_str,
            "pair": canonical_pair,
            "mode": exec_mode.as_str(),
            "entryAllowed": recovery.entry_allowed,
            "unresolvedOrders": recovery.unresolved_order_ids.len(),
            "atMs": now_ms,
        }),
    );
    sync_supabase_heartbeat(state, sb.as_ref(), network, hb_status, now_ms);

    // 2. Load pair-isolated state from SQLite `pair_states`
    let mut pair_state: V4PairWorkerState = load_v4_pair_state_compat(&conn, net_str, canonical_pair)?;

    // 3. Load >= 505 closed candles from cached feeds (supports V4_TIMEFRAME=4H for V4.2 Trend-Rider, default 1H)
    let tf = env_or_process(state, "V4_TIMEFRAME")
        .map(|s| s.trim().to_ascii_uppercase())
        .filter(|s| matches!(s.as_str(), "1H" | "4H" | "1D"))
        .unwrap_or_else(|| "1H".to_string());
    let cap_bps = state
        .env_f64("MAX_FEED_QUOTE_DEVIATION_BPS")
        .unwrap_or(100.0);
    // Spec §5.1: ring-buffer nến intraday trong RAM bị chặn trên (`600` nến 1H/4H) — đủ warm-up 505 nến.
    // Ngoài ra phải nạp đủ `LIVE_ROTATION_SOURCE_HOURLY_BARS` (54 ngày) vào cache để rotation live dựng
    // đúng EMA50 ngày + lợi suất 30 ngày; sau khi sort/dedup chỉ giữ `LIVE_INTRADAY_MAX_BARS` cho strategy.
    let strategy_bars_want = (V4_WARMUP_BARS + 20).min(LIVE_INTRADAY_MAX_BARS);
    let fetch_bars_want = strategy_bars_want.max(LIVE_ROTATION_SOURCE_HOURLY_BARS);
    let consensus = state
        .feeds
        .consensus_candles_cached(
            &db_path,
            net_str,
            canonical_pair,
            &tf,
            fetch_bars_want,
            cap_bps,
            now_ms,
        )
        .map_err(|e| format!("v4_worker_candles: {e}"))?;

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
    if bars.len() > LIVE_INTRADAY_MAX_BARS {
        let drop_n = bars.len() - LIVE_INTRADAY_MAX_BARS;
        bars.drain(0..drop_n);
    }

    if bars.len() < V4_WARMUP_BARS {
        return Ok((V4TickOutcome::WarmupInsufficient(bars.len()), None));
    }

    let last_bar = *bars.last().expect("bars checked >= V4_WARMUP_BARS");
    let last_hour = u64::try_from(last_bar.hour_index().max(0)).unwrap_or(0);
    if last_hour <= pair_state.last_bar_h {
        return Ok((V4TickOutcome::AlreadyProcessed(last_hour), None));
    }

    // 4. Causal V4Strategy warmup + state restore + step final closed bar
    let use_v42 = env_or_process(state, "V4_TREND_RIDER")
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "true" | "1" | "yes"))
        .unwrap_or(false);
    let mut strat_cfg = if use_v42 {
        V4StrategyConfig::v4_2_trend_rider()
    } else {
        V4StrategyConfig::default()
    };
    match rt.strategy_profile {
        engine::v3_engine::StrategyProfile::TrendOnly => {
            strat_cfg.mr_chop_min = 999.0;
        }
        engine::v3_engine::StrategyProfile::RangeMr => {
            strat_cfg.trend_z_trend_min = 999.0;
            strat_cfg.breakout_z_trend_min = 999.0;
        }
        engine::v3_engine::StrategyProfile::Hybrid | engine::v3_engine::StrategyProfile::Grid => {}
    }
    let mut sizing_cfg = V4SizingConfig {
        target_vol: (rt.target_vol_pct / 100.0).clamp(0.05, 0.60),
        kelly_fraction: rt.kelly_fraction.clamp(0.05, 1.0),
        ..Default::default()
    };
    if let Some(min_ord) = state.env_f64("MIN_ORDER_USD") {
        if min_ord.is_finite() && min_ord > 0.0 {
            sizing_cfg.min_order_usd = min_ord;
        }
    }

    let est_gas_usd = if network.is_solana() {
        FALLBACK_SOL_GAS_USD
    } else {
        FALLBACK_ARB_GAS_USD
    };

    let mut strategy = V4Strategy::new(strat_cfg, sizing_cfg);
    for warmup_bar in &bars[..bars.len() - 1] {
        let _ = strategy.step_bar(warmup_bar, pair_state.equity_usd, est_gas_usd);
    }
    strategy.restore_account_state(
        pair_state.position,
        pair_state.kelly_stats,
        pair_state.peak_equity_usd,
        pair_state.cooldown_bars,
    );
    let mut eval = strategy.step_bar(&last_bar, pair_state.equity_usd, est_gas_usd);

    let eval_regime = eval.snapshot.regime.regime;
    let eval_regime_prob = match eval_regime {
        engine::v4_regime::V4Regime::TrendUp => eval.snapshot.regime.probs.trend_up,
        engine::v4_regime::V4Regime::RangeMr => eval.snapshot.regime.probs.range_mr,
        engine::v4_regime::V4Regime::VolExpansion => eval.snapshot.regime.probs.vol_expansion,
        engine::v4_regime::V4Regime::BearShield => eval.snapshot.regime.probs.bear_shield,
    };
    let eval_yz_vol = eval.snapshot.features.yz_vol;

    pair_state.last_bar_h = last_hour;
    pair_state.last_updated_ms = now_ms;
    pair_state.last_regime = Some(eval_regime);
    pair_state.last_regime_prob = Some(eval_regime_prob);
    pair_state.last_annualized_vol = Some(eval_yz_vol);

    // Spec §3.2.2: nếu cặp đang giữ gãy EMA50 ngày (Cash Shield) hoặc rơi khỏi top-K/sector cap
    // thì BẮT BUỘC thoát về USDC/USDT (kể cả khi tín hiệu V4 1H chỉ Hold/WaitCashShield).
    if pair_state.position.is_some() && !matches!(eval.action, V4Action::Exit { .. }) {
        let portfolio_summary = compute_live_portfolio_summary(
            state,
            Some(&conn),
            net_str,
            canonical_pair,
            Some((canonical_pair, eval_regime, eval_regime_prob, eval_yz_vol)),
        )?;
        let plan = &portfolio_summary.rotation_plan;
        let alloc = plan
            .allocations
            .iter()
            .find(|a| a.pair.eq_ignore_ascii_case(canonical_pair));
        let forced_reason: Option<&'static str> = match alloc {
            Some(a) if a.selected => None,
            Some(a) => Some(match a.reason.as_str() {
                "CASH_SHIELD_BELOW_EMA50" => "CASH_SHIELD_EXIT",
                "STALE_DATA" => "STALE_DATA_EXIT",
                _ => "ROTATION_EXIT",
            }),
            None => Some("ROTATION_EXIT"),
        };
        if let Some(reason_code) = forced_reason {
            eval.action = V4Action::Exit {
                reason: V4ExitReason::RegimeShield,
                intent_type: V4ExitReason::RegimeShield.intent_type(),
                reason_code,
                trigger_price: last_bar.close,
                max_slippage_bps: strategy.strat_cfg.max_slippage_bps,
            };
        }
    }

    let max_dev_bps = cap_bps;
    let feed_dev_bps = consensus
        .comparison
        .map(|c| c.max_deviation_bps as f64)
        .unwrap_or(0.0);

    let mut filled = false;
    let mut action_label = eval.action.action_label().to_string();
    let mut reason_label = eval.action.reason_label().to_string();
    let mut intent_label: Option<&'static str> = None;
    let mut cycle_ref = pair_state.open_cycle_id.clone();
    let mut tx_hash_ref: Option<String> = None;
    let mut alert_msg: Option<String> = None;

    match eval.action {
        V4Action::Buy {
            regime,
            notional_usd,
            hard_sl_bps,
            planned_tp_bps,
            is_range_mr,
            max_slippage_bps,
            reason,
            ..
        } => {
            intent_label = Some("ENTRY");
            if !recovery.entry_allowed {
                pair_state.last_action = "RECOVERY_BLOCKED".to_string();
                pair_state.last_reason = CODE_RECOVERY_BLOCKED.to_string();
                let _ = db::insert_event(
                    &conn,
                    now_ms,
                    "V4_BUY_REJECTED",
                    &json!({
                        "network": net_str,
                        "pair": canonical_pair,
                        "code": CODE_RECOVERY_BLOCKED,
                        "unresolved": recovery.unresolved_order_ids,
                    })
                    .to_string(),
                );
                let _ = db::save_pair_state(&conn, net_str, canonical_pair, &pair_state, now_ms);
                return Ok((
                    V4TickOutcome::RecoveryBlocked(CODE_RECOVERY_BLOCKED.to_string()),
                    None,
                ));
            }

            // Spec §5.3 — hai cổng AN TOÀN VẬN HÀNH, kiểm TRƯỚC khi chia vốn/lập lệnh. Từ chối ⇒ ghi event
            // `V4_BUY_REJECTED` (code rõ ràng), giữ `position = None`, tick vẫn kết thúc bình thường —
            // một mã stale/hết gas KHÔNG làm đổ vòng lặp của các mã khác.
            let sector = engine::v4_basket::classify_asset_sector(canonical_pair);
            // Tuổi dữ liệu tính từ lúc ĐÓNG của nến cuối — đúng cho mọi khung 1H/4H/1D (nến 1D bình
            // thường đã cũ tới 24h kể từ lúc MỞ, nên không được dùng mốc mở nến).
            let last_bar_closed_ms = last_bar
                .ts_ms
                .saturating_add(crate::feeds::timeframe_ms(&tf).unwrap_or(0));
            let feed_stale = crate::feeds::feed_bar_is_stale(sector, last_bar_closed_ms, now_ms);
            let operational_block: Option<(&str, Value)> = if feed_stale {
                // Feed của mã quá hạn (Crypto > 36h, Tech/Other > 5 ngày) ⇒ không mua mới mã này.
                Some((
                    "STALE_DATA",
                    json!({
                        "sector": sector.as_str(),
                        "timeframe": tf,
                        "lastBarClosedMs": last_bar_closed_ms,
                        "dataAgeMs": now_ms.saturating_sub(last_bar_closed_ms),
                    }),
                ))
            } else {
                match sol_gas_balance_check(state, network, exec_mode, exec_ctx) {
                    GasBalanceCheck::Low { lamports } => {
                        // Số dư SOL trả phí dưới ngưỡng ⇒ tạm dừng mở vị thế mới + cảnh báo (throttle
                        // 1 giờ để không spam event/Telegram; lệnh THOÁT không bị cổng này chặn).
                        let min_sol = min_sol_gas_lamports(|key| env_or_process(state, key)) as f64
                            / LAMPORTS_PER_SOL;
                        let balance_sol = lamports as f64 / LAMPORTS_PER_SOL;
                        if low_gas_alert_due(&conn, now_ms) {
                            let _ = db::insert_event(
                                &conn,
                                now_ms,
                                "LOW_GAS_BALANCE",
                                &json!({
                                    "network": net_str,
                                    "pair": canonical_pair,
                                    "solBalance": balance_sol,
                                    "minSol": min_sol,
                                })
                                .to_string(),
                            );
                            let _ = db::set_runtime_config(
                                &conn,
                                LOW_GAS_ALERT_AT_KEY,
                                &now_ms.to_string(),
                                now_ms,
                            );
                            alert_msg = Some(format!(
                                "⛽️ *ATH V4 LOW_GAS_BALANCE* ({} · {})\nSOL: `{:.4}` < `{:.2}` — tạm dừng mở vị thế mới (nạp SOL để tiếp tục).",
                                exec_mode.as_str(),
                                net_str,
                                balance_sol,
                                min_sol
                            ));
                        }
                        Some((
                            "LOW_GAS_BALANCE",
                            json!({ "solBalance": balance_sol, "minSol": min_sol }),
                        ))
                    }
                    _ => None,
                }
            };
            if let Some((code, extra)) = operational_block {
                pair_state.position = None;
                action_label = code.to_string();
                reason_label = code.to_string();
                let _ = db::insert_event(
                    &conn,
                    now_ms,
                    "V4_BUY_REJECTED",
                    &json!({
                        "network": net_str,
                        "pair": canonical_pair,
                        "code": code,
                        "reason": reason,
                        "detail": extra,
                    })
                    .to_string(),
                );
            } else {
                let portfolio_summary = compute_live_portfolio_summary(
                    state,
                    Some(&conn),
                    net_str,
                    canonical_pair,
                    Some((canonical_pair, eval_regime, eval_regime_prob, eval_yz_vol)),
                )?;

                let alloc_opt = portfolio_summary
                    .rotation_plan
                    .allocations
                    .iter()
                    .find(|a| a.pair.eq_ignore_ascii_case(canonical_pair));
                let (alloc_selected, alloc_target_usd, alloc_reason) = match alloc_opt {
                    Some(a) => (a.selected, a.target_notional_usd, a.reason.clone()),
                    None => (false, 0.0, "PAIR_NOT_IN_ROTATION_UNIVERSE".to_string()),
                };

                if !alloc_selected || alloc_target_usd <= 0.0 {
                    pair_state.position = None;
                    action_label = "ROTATION_SKIP".to_string();
                    reason_label = alloc_reason.clone();
                    let _ = db::insert_event(
                        &conn,
                        now_ms,
                        "V4_BUY_REJECTED",
                        &json!({
                            "network": net_str,
                            "pair": canonical_pair,
                            "code": "ROTATION_SKIP",
                            "reason": alloc_reason,
                        })
                        .to_string(),
                    );
                } else {
                        let pool_cap_usd =
                            crate::execution::reference_pool_depth_usd(canonical_pair) * 0.15;
                        let cash_cap_usd = portfolio_summary.cash_usd * 0.98;
                        let dd_heat_mult = if portfolio_summary.drawdown_pct < 8.0 {
                            1.0
                        } else if portfolio_summary.drawdown_pct < 15.0 {
                            0.50
                        } else {
                            0.25
                        };
                        let effective_notional = (notional_usd.min(alloc_target_usd) * dd_heat_mult)
                            .min(pool_cap_usd)
                            .min(cash_cap_usd);

                        if effective_notional < sizing_cfg.min_order_usd {
                            pair_state.position = None;
                            action_label = "PORTFOLIO_CAP_SKIP".to_string();
                            reason_label = "BELOW_MIN_ORDER_AFTER_PORTFOLIO_CAP".to_string();
                            let _ = db::insert_event(
                                &conn,
                                now_ms,
                                "V4_BUY_REJECTED",
                                &json!({
                                    "network": net_str,
                                    "pair": canonical_pair,
                                    "code": "PORTFOLIO_CAP_SKIP",
                                    "effectiveNotionalUsd": effective_notional,
                                    "minOrderUsd": sizing_cfg.min_order_usd,
                                })
                                .to_string(),
                            );
                        } else {
                            let cid = format!("v4-{net_str}-{canonical_pair}-{last_hour}-BUY");
                            let req = OrderExecRequest {
                                network,
                                pair: canonical_pair.to_string(),
                                side: ExecSide::Buy,
                                intent_type: IntentType::Entry,
                                mode: exec_mode,
                                client_order_id: cid,
                                notional_usd: effective_notional,
                                base_qty: 0.0,
                                mid_price: last_bar.close,
                                planned_tp_bps: planned_tp_bps
                                    .unwrap_or(strategy.strat_cfg.trail_activate_bps),
                                max_slippage_bps: f64::from(max_slippage_bps),
                                max_gas_usd: rt.max_gas_usd,
                                feed_agreed: !consensus.degraded,
                                feed_deviation_bps: feed_dev_bps,
                                max_feed_deviation_bps: max_dev_bps,
                                deployable_usd: portfolio_summary.cash_usd.max(effective_notional),
                                min_order_usd: sizing_cfg.min_order_usd,
                                min_viable_usd: sizing_cfg.min_order_usd,
                                daily_loss_breached: false,
                                cooldown_active: pair_state.cooldown_bars > 0,
                                breaker: BREAKER_IDLE,
                                now_ms,
                                // Spec §5.2: lệnh MUA LIVE trên Solana phải có dữ liệu thanh khoản pool,
                                // thiếu ⇒ tầng thực thi từ chối `LOW_POOL_LIQUIDITY` (fail-closed).
                                dex: dex_safety_for_buy(state, network, exec_mode, canonical_pair),
                            };

                            let outcome = ExecutionAdapter::execute_order(&conn, &req, exec_ctx);
                            tx_hash_ref = outcome.tx_hash.clone();
                            if outcome.filled {
                                filled = true;
                                strategy.confirm_buy(
                                    outcome.fill_price,
                                    outcome.filled_notional_usd,
                                    hard_sl_bps,
                                    planned_tp_bps,
                                    is_range_mr,
                                    regime,
                                );
                                pair_state.position = strategy.position().copied();
                                pair_state.base_qty = outcome.filled_base_qty;
                                pair_state.total_gas_usd += outcome.gas_usd;

                                let cycle_id = format!("v4-{net_str}-{canonical_pair}-{last_hour}");
                                cycle_ref = Some(cycle_id.clone());
                                pair_state.open_cycle_id = Some(cycle_id.clone());

                                let _ = conn.execute(
                                    "UPDATE cycles SET state = 'SUPERSEDED' WHERE state = 'OPEN' AND symbol = ?1",
                                    rusqlite::params![canonical_pair],
                                );
                                let _ = db::open_cycle(&conn, &cycle_id, canonical_pair, now_ms);

                                let trade = TradeRecord {
                                    trade_id: format!("{cycle_id}-BUY"),
                                    cycle_id: Some(cycle_id.clone()),
                                    intent_id: outcome.order_id.clone(),
                                    tx_hash: outcome.tx_hash.clone(),
                                    side: "BUY".to_string(),
                                    at_ms: now_ms,
                                    amount_in: Some(format!("{:.6}", outcome.filled_notional_usd)),
                                    amount_out: Some(format!("{:.8}", outcome.filled_base_qty)),
                                    amount_in_symbol: Some("USDT".to_string()),
                                    amount_out_symbol: Some(
                                        canonical_pair
                                            .split('-')
                                            .next()
                                            .unwrap_or("ASSET")
                                            .to_string(),
                                    ),
                                    fill_price_usd: Some(outcome.fill_price),
                                    value_usd: Some(outcome.filled_notional_usd),
                                    pool_fee_bps: Some(5.0),
                                    gas_usd: Some(outcome.gas_usd),
                                    realized_pnl_usd: None,
                                    mode: exec_mode.as_str().to_string(),
                                    note: Some(format!("V4 {reason} ({regime:?})")),
                                };
                                let _ = db::record_trade(&conn, &trade);
                                if let Some(ref sb_cfg) = sb {
                                    let _ = sb_cfg.upsert_trade(&trade);
                                    if let Some(ref oid) = outcome.order_id {
                                        if let Ok(Some(orow)) = db::get_order(&conn, oid) {
                                            let _ = sb_cfg.upsert_order(&orow);
                                        }
                                    }
                                }
                                alert_msg = Some(format!(
                                    "🟢 *ATH V4 BUY* ({} · {} · {})\nGiá: `${:.2}` | Vốn: `${:.2}` | Regime: `{:?}`",
                                    exec_mode.as_str(),
                                    net_str,
                                    canonical_pair,
                                    outcome.fill_price,
                                    outcome.filled_notional_usd,
                                    regime
                                ));
                            } else {
                                // CRITICAL SAFETY: failed BUY MUST leave strategy.position == None
                                pair_state.position = None;
                                action_label = outcome
                                    .gate_code
                                    .clone()
                                    .unwrap_or_else(|| "BUY_FAILED".to_string());
                                reason_label = outcome.note.clone();
                                let _ = db::insert_event(
                                    &conn,
                                    now_ms,
                                    "V4_BUY_REJECTED",
                                    &json!({
                                        "network": net_str,
                                        "pair": canonical_pair,
                                        "code": outcome.gate_code,
                                        "note": outcome.note,
                                    })
                                    .to_string(),
                                );
                            }
                        }
                    }
            }
        }
        V4Action::Exit {
            reason,
            intent_type,
            reason_code,
            max_slippage_bps,
            ..
        } => {
            intent_label = Some(intent_type);
            let mapped_intent = match intent_type {
                "TARGET_EXIT" => IntentType::TargetExit,
                "TRAIL_EXIT" => IntentType::TrailExit,
                _ => IntentType::ProtectiveExit,
            };
            let pos_notional = pair_state
                .position
                .map(|p| p.notional_usd)
                .unwrap_or(0.0);
            let qty_to_sell = if pair_state.base_qty > 0.0 {
                pair_state.base_qty
            } else if let Some(p) = pair_state.position {
                if p.entry_price > 0.0 {
                    p.notional_usd / p.entry_price
                } else {
                    0.0
                }
            } else {
                0.0
            };

            let cid = format!("v4-{net_str}-{canonical_pair}-{last_hour}-EXIT");
            let req = OrderExecRequest {
                network,
                pair: canonical_pair.to_string(),
                side: ExecSide::Exit,
                intent_type: mapped_intent,
                mode: exec_mode,
                client_order_id: cid,
                notional_usd: qty_to_sell * last_bar.close,
                base_qty: qty_to_sell,
                mid_price: last_bar.close,
                planned_tp_bps: 0.0,
                max_slippage_bps: f64::from(max_slippage_bps),
                max_gas_usd: rt.max_gas_usd,
                feed_agreed: !consensus.degraded,
                feed_deviation_bps: feed_dev_bps,
                max_feed_deviation_bps: max_dev_bps,
                deployable_usd: pair_state.equity_usd,
                min_order_usd: 1.0,
                min_viable_usd: 1.0,
                daily_loss_breached: false,
                cooldown_active: false,
                breaker: BREAKER_IDLE,
                now_ms,
                // Lệnh THOÁT không cần dữ liệu thanh khoản (ưu tiên thoát); chỉ mang trần impact của lệnh mua.
                dex: DexSafetyInput::default(),
            };

            // Spec §5.2: lệnh thoát PHÒNG VỆ trên Solana bị revert do trượt giá ⇒ tự leo thang
            // 50 → 100 → 200 bps, tối đa 3 lần thử cách nhau 3 giây (các lệnh thoát khác giữ 1 lần như cũ).
            let escalation = protective_exit_escalation_policy(|key| env_or_process(state, key));
            let (outcome, exit_attempts) = run_protective_exit_with_escalation(&req, escalation, |attempt| {
                ExecutionAdapter::execute_order(&conn, attempt, exec_ctx)
            });
            for attempt in exit_attempts.iter().skip(1) {
                let _ = db::insert_event(
                    &conn,
                    now_ms,
                    "V4_EXIT_RETRY",
                    &json!({
                        "network": net_str,
                        "pair": canonical_pair,
                        "reason": reason_code,
                        "attempt": attempt.attempt,
                        "slippageBps": attempt.slippage_bps,
                        "previousCode": exit_attempts[attempt.attempt - 1].gate_code,
                    })
                    .to_string(),
                );
            }
            if !outcome.filled && exit_attempts.len() > 1 {
                alert_msg = Some(format!(
                    "🛑 *ATH V4 PROTECTIVE_EXIT CHƯA KHỚP* ({} · {} · {})\nĐã thử {} lần (trượt giá ≤ {} bps) — vị thế VẪN MỞ, sẽ thử lại ở nến kế tiếp.",
                    exec_mode.as_str(),
                    net_str,
                    canonical_pair,
                    exit_attempts.len(),
                    exit_attempts.last().map(|a| a.slippage_bps).unwrap_or(0.0)
                ));
            }
            tx_hash_ref = outcome.tx_hash.clone();
            if outcome.filled {
                filled = true;
                let net_pnl_usd =
                    outcome.filled_notional_usd - pos_notional - outcome.gas_usd;
                let net_ret_ratio = if pos_notional > 0.0 {
                    net_pnl_usd / pos_notional
                } else {
                    0.0
                };
                strategy.confirm_exit(reason, net_ret_ratio);

                pair_state.position = None;
                pair_state.base_qty = 0.0;
                pair_state.kelly_stats = strategy.kelly_stats();
                pair_state.cooldown_bars = strategy.cooldown_bars();
                pair_state.equity_usd = (pair_state.equity_usd + net_pnl_usd).max(0.0);
                pair_state.peak_equity_usd = pair_state.peak_equity_usd.max(pair_state.equity_usd);
                pair_state.trades_count = pair_state.trades_count.saturating_add(1);
                if net_pnl_usd > 0.0 {
                    pair_state.wins_count = pair_state.wins_count.saturating_add(1);
                } else {
                    pair_state.losses_count = pair_state.losses_count.saturating_add(1);
                }
                pair_state.total_gas_usd += outcome.gas_usd;

                let cid_open = pair_state
                    .open_cycle_id
                    .take()
                    .unwrap_or_else(|| format!("v4-{net_str}-{canonical_pair}-{last_hour}"));
                cycle_ref = Some(cid_open.clone());
                let _ = db::close_cycle(&conn, &cid_open, now_ms);

                let trade = TradeRecord {
                    trade_id: format!("{cid_open}-EXIT"),
                    cycle_id: Some(cid_open.clone()),
                    intent_id: outcome.order_id.clone(),
                    tx_hash: outcome.tx_hash.clone(),
                    side: "EXIT".to_string(),
                    at_ms: now_ms,
                    amount_in: Some(format!("{:.8}", outcome.filled_base_qty)),
                    amount_out: Some(format!("{:.6}", outcome.filled_notional_usd)),
                    amount_in_symbol: Some(
                        canonical_pair.split('-').next().unwrap_or("ASSET").to_string(),
                    ),
                    amount_out_symbol: Some("USDT".to_string()),
                    fill_price_usd: Some(outcome.fill_price),
                    value_usd: Some(outcome.filled_notional_usd),
                    pool_fee_bps: Some(5.0),
                    gas_usd: Some(outcome.gas_usd),
                    realized_pnl_usd: Some(net_pnl_usd),
                    mode: exec_mode.as_str().to_string(),
                    note: Some(format!("V4 {reason_code}")),
                };
                let _ = db::record_trade(&conn, &trade);
                let _ = db::set_trade_realized_pnl(&conn, &cid_open, net_pnl_usd);
                let _ = db::record_equity(&conn, now_ms, pair_state.equity_usd);
                let _ = db::insert_event(
                    &conn,
                    now_ms,
                    "V4_EXIT",
                    &json!({
                        "network": net_str,
                        "pair": canonical_pair,
                        "reason": reason_code,
                        "pnlUsd": net_pnl_usd,
                        "equityUsd": pair_state.equity_usd,
                    })
                    .to_string(),
                );
                if let Some(ref sb_cfg) = sb {
                    let _ = sb_cfg.upsert_trade(&trade);
                    if let Some(ref oid) = outcome.order_id {
                        if let Ok(Some(orow)) = db::get_order(&conn, oid) {
                            let _ = sb_cfg.upsert_order(&orow);
                        }
                    }
                }
                alert_msg = Some(format!(
                    "{} *ATH V4 EXIT ({reason_code})* ({} · {})\nGiá: `${:.2}` | PnL: `${:+.2}` | Equity: `${:.2}`",
                    if net_pnl_usd >= 0.0 { "💰" } else { "🛑" },
                    net_str,
                    canonical_pair,
                    outcome.fill_price,
                    net_pnl_usd,
                    pair_state.equity_usd
                ));
            } else {
                // Keep position intact on failed EXIT so next bar retries exit cleanly
                pair_state.position = strategy.position().copied();
                action_label = outcome
                    .gate_code
                    .clone()
                    .unwrap_or_else(|| "EXIT_FAILED".to_string());
                reason_label = outcome.note.clone();
            }
        }
        V4Action::HoldPosition { .. }
        | V4Action::WaitCashShield { .. }
        | V4Action::NoTrade { .. } => {
            pair_state.position = strategy.position().copied();
            pair_state.kelly_stats = strategy.kelly_stats();
            pair_state.peak_equity_usd = strategy.peak_equity_usd().max(pair_state.equity_usd);
            pair_state.cooldown_bars = strategy.cooldown_bars();
        }
    }

    pair_state.last_action = action_label.clone();
    pair_state.last_reason = reason_label.clone();

    db::save_pair_state(&conn, net_str, canonical_pair, &pair_state, now_ms)
        .map_err(|e| format!("v4_worker_save_pair_state: {e}"))?;

    // Refresh persisted shared portfolio peak after saving updated pair_state
    let _ = compute_live_portfolio_summary(state, Some(&conn), net_str, canonical_pair, None);

    if let Some(ref sb_cfg) = sb {
        if let Ok(val) = serde_json::to_value(&pair_state) {
            let _ = sb_cfg.upsert_pair_state(net_str, canonical_pair, &val, now_ms);
        }
    }

    write_v4_paper_summary_atomic(
        &conn,
        &state.report_path(),
        exec_mode,
        network,
        canonical_pair,
        &pair_state,
        state.started_ms,
        now_ms,
        &action_label,
        &reason_label,
        intent_label,
        cycle_ref.as_deref(),
        Some(last_bar.close),
        tx_hash_ref.as_deref(),
    )?;

    let _ = env_or_process as fn(&AppState, &str) -> Option<String>;
    Ok((
        V4TickOutcome::Evaluated {
            hour_index: last_hour,
            action: action_label,
            filled,
        },
        alert_msg,
    ))
}

/// Parse `V4PairWorkerState` from `state_json`, transparently upgrading legacy `V3State` JSON if migrated from v2.
pub(crate) fn parse_v4_pair_state_compat(
    state_json: &str,
    updated_ms: i64,
) -> Option<V4PairWorkerState> {
    if let Ok(parsed) = serde_json::from_str::<V4PairWorkerState>(state_json) {
        return Some(parsed);
    }
    if let Ok(v3) = serde_json::from_str::<engine::v3_engine::V3State>(state_json) {
        let eq = v3.effective_equity_usd(DEFAULT_INITIAL_EQUITY_USD);
        return Some(V4PairWorkerState {
            equity_usd: eq,
            initial_equity_usd: DEFAULT_INITIAL_EQUITY_USD,
            peak_equity_usd: v3.peak_equity_usd.max(eq),
            last_bar_h: v3.last_bar_h,
            last_updated_ms: updated_ms,
            last_action: "MIGRATED_V3".to_string(),
            last_reason: "V3_STATE_UPGRADE".to_string(),
            ..Default::default()
        });
    }
    None
}

pub(crate) fn load_v4_pair_state_compat(
    conn: &Connection,
    network: &str,
    pair: &str,
) -> Result<V4PairWorkerState, String> {
    match db::load_pair_state_raw(conn, network, pair)
        .map_err(|e| format!("v4_worker_load_pair_state: {e}"))?
    {
        Some(row) => parse_v4_pair_state_compat(&row.state_json, row.updated_ms)
            .ok_or_else(|| "v4_worker_load_pair_state: invalid pair_states JSON".to_string()),
        None => Ok(V4PairWorkerState::default()),
    }
}

/// Tải tất cả `pair_states` và tổng hợp thành portfolio snapshot dùng cho `/api/v4/portfolio`.
pub fn load_v4_portfolio_rows(conn: &Connection) -> Result<Vec<(String, String, V4PairWorkerState)>, String> {
    let rows = db::list_pair_states(conn).map_err(|e| format!("DB_LIST_PAIR_STATES: {e}"))?;
    let mut out = Vec::with_capacity(rows.len());
    for row in rows {
        if let Some(parsed) = parse_v4_pair_state_compat(&row.state_json, row.updated_ms) {
            out.push((row.network, row.pair, parsed));
        }
    }
    Ok(out)
}

pub(crate) struct LivePortfolioSummary {
    pub portfolio_equity_usd: f64,
    pub portfolio_peak_equity_usd: f64,
    pub deployed_usd: f64,
    pub cash_usd: f64,
    pub total_pnl_usd: f64,
    pub total_pnl_pct: f64,
    pub drawdown_pct: f64,
    pub pairs_json: Vec<Value>,
    pub rotation_plan: engine::v4_portfolio::PortfolioAllocationPlan,
}

fn skip1_return_from_cached(bars: &[db::CachedCandle], lookback_bars: usize) -> f64 {
    if bars.len() < 3 {
        return 0.0;
    }
    let end_idx = bars.len() - 2;
    let start_idx = end_idx.saturating_sub(lookback_bars);
    if start_idx >= end_idx {
        return 0.0;
    }
    let p0 = bars[start_idx].close;
    let p1 = bars[end_idx].close;
    if p0.is_finite() && p1.is_finite() && p0 > 0.0 {
        p1 / p0 - 1.0
    } else {
        0.0
    }
}

/// Lợi suất `lookback_days` từ chuỗi close ngày (cũ → mới). Thiếu lịch sử (cache live chỉ ~54 ngày)
/// ⇒ `0.0` để engine lùi về công thức RS legacy thay vì bịa return ngắn hạn làm ret dài.
fn daily_return_lookback(closes: &[f64], lookback_days: usize) -> f64 {
    if lookback_days == 0 || closes.len() <= lookback_days {
        return 0.0;
    }
    let end_idx = closes.len() - 1;
    let p0 = closes[end_idx - lookback_days];
    let p1 = closes[end_idx];
    if p0.is_finite() && p1.is_finite() && p0 > 0.0 && p1 > 0.0 {
        p1 / p0 - 1.0
    } else {
        0.0
    }
}

/// Đóng gói nến 1H đã đóng trong cache thành chuỗi close theo ngày UTC (cũ → mới). Ngày cuối có thể
/// đang diễn ra và mang close của nến 1H đã đóng mới nhất — đây là "close_1d" hợp lệ ở thời điểm live.
fn utc_daily_closes_from_hourly(bars: &[db::CachedCandle]) -> Vec<f64> {
    let mut days: Vec<(i64, f64)> = Vec::new();
    for bar in bars {
        if !bar.close.is_finite() || bar.close <= 0.0 {
            continue;
        }
        let day = bar.ts.div_euclid(86_400_000);
        match days.last_mut() {
            Some((last_day, last_close)) if *last_day == day => *last_close = bar.close,
            _ => days.push((day, bar.close)),
        }
    }
    days.into_iter().map(|(_, close)| close).collect()
}

/// EMA trên chuỗi close ngày — CÙNG đệ quy với engine (`alpha = 2/(period+1)`, seed = close đầu tiên),
/// để bộ lọc Cash Shield của live khớp định nghĩa trong `engine::v4_rotation`.
fn ema_daily(closes: &[f64], period: usize) -> f64 {
    let alpha = 2.0 / (period.max(1) as f64 + 1.0);
    let mut ema = 0.0_f64;
    let mut initialized = false;
    for close in closes {
        if !close.is_finite() || *close <= 0.0 {
            continue;
        }
        if !initialized {
            ema = *close;
            initialized = true;
        } else {
            ema = alpha * *close + (1.0 - alpha) * ema;
        }
    }
    if initialized { ema } else { 0.0 }
}

/// Độ biến động thực hiện annualized (`sqrt(365)`) từ `window` log-return ngày cuối cùng.
/// Không đủ dữ liệu ⇒ `0.0` (engine sẽ tự lùi về `annualized_vol` từ nến 1H).
fn realized_vol_from_daily_closes(closes: &[f64], window: usize) -> f64 {
    if window == 0 || closes.len() <= window {
        return 0.0;
    }
    let tail = &closes[closes.len() - window - 1..];
    let mut rets = Vec::with_capacity(window);
    for pair in tail.windows(2) {
        if pair[0].is_finite() && pair[1].is_finite() && pair[0] > 0.0 && pair[1] > 0.0 {
            rets.push((pair[1] / pair[0]).ln());
        }
    }
    if rets.len() < window {
        return 0.0;
    }
    let n = rets.len() as f64;
    let mean = rets.iter().sum::<f64>() / n;
    let var = rets.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (n - 1.0);
    let ann = var.max(0.0).sqrt() * 365.0_f64.sqrt();
    if ann.is_finite() && ann > 0.0 { ann } else { 0.0 }
}

fn trailing_annualized_vol_from_cached(bars: &[db::CachedCandle], window: usize) -> Option<f64> {
    if bars.len() < 25 {
        return None;
    }
    let start = bars.len().saturating_sub(window.saturating_add(1));
    let slice = &bars[start..];
    let mut rets = Vec::with_capacity(slice.len().saturating_sub(1));
    for w in slice.windows(2) {
        if w[0].close > 0.0 && w[1].close > 0.0 && w[0].close.is_finite() && w[1].close.is_finite() {
            rets.push((w[1].close / w[0].close).ln());
        }
    }
    if rets.len() < 24 {
        return None;
    }
    let mean = rets.iter().sum::<f64>() / (rets.len() as f64);
    let var = rets
        .iter()
        .map(|r| {
            let d = *r - mean;
            d * d
        })
        .sum::<f64>()
        / ((rets.len() - 1) as f64);
    let ann = var.max(0.0).sqrt() * (8_760.0_f64).sqrt();
    if ann.is_finite() && ann > 0.0 {
        Some(ann.clamp(0.10, 3.00))
    } else {
        None
    }
}

/// Cặp trong cache là STALE khi KHÔNG có nến nào, hoặc nến 1H đã đóng cuối cùng quá hạn theo ngưỡng
/// spec §5.3 (Crypto > 36h, Tech/Other > 5 ngày) — CÙNG phép đo với cổng mua của worker.
fn last_cached_bar_is_stale(sector: engine::v4_basket::AssetSector, bars: &[db::CachedCandle], now_ms: i64) -> bool {
    bars.last()
        .map_or(true, |bar| crate::feeds::feed_bar_is_stale(sector, bar.ts, now_ms))
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
struct PortfolioEquityDay {
    day: i64,
    equity: f64,
}

fn read_runtime_json<T: serde::de::DeserializeOwned>(conn: &Connection, key: &str) -> Option<T> {
    db::get_runtime_config(conn, key)
        .ok()
        .flatten()
        .and_then(|r| serde_json::from_str::<T>(&r.value_json).ok())
}

fn write_runtime_json<T: Serialize>(conn: &Connection, key: &str, value: &T, now_ms: i64) {
    if let Ok(txt) = serde_json::to_string(value) {
        let _ = db::set_runtime_config(conn, key, &txt, now_ms);
    }
}

/// Ghi/upsert equity danh mục theo ngày UTC (giữ tối đa 200 ngày) và trả chuỗi close ngày cũ→mới
/// dùng cho Portfolio Vol-Targeting (§1, §3.2.4) ở chế độ live.
fn record_live_portfolio_equity_day(conn: &Connection, now_ms: i64, equity: f64) -> Vec<f64> {
    if !equity.is_finite() || equity <= 0.0 {
        return Vec::new();
    }
    let day = now_ms.div_euclid(86_400_000);
    let mut history: Vec<PortfolioEquityDay> =
        read_runtime_json(conn, PORTFOLIO_EQUITY_HISTORY_KEY).unwrap_or_default();
    history.retain(|d| d.equity.is_finite() && d.equity > 0.0 && d.day <= day);
    history.sort_by_key(|d| d.day);
    match history.last_mut() {
        Some(last) if last.day == day => last.equity = equity,
        _ => history.push(PortfolioEquityDay { day, equity }),
    }
    if history.len() > PORTFOLIO_EQUITY_HISTORY_MAX_DAYS {
        let drop_n = history.len() - PORTFOLIO_EQUITY_HISTORY_MAX_DAYS;
        history.drain(0..drop_n);
    }
    write_runtime_json(conn, PORTFOLIO_EQUITY_HISTORY_KEY, &history, now_ms);
    history.into_iter().map(|d| d.equity).collect()
}

/// Realized portfolio vol 20 ngày annualized (`sqrt(365)`) từ chuỗi equity ngày — CÙNG công thức
/// với `engine::v4_rotation::realized_portfolio_vol_20d`. Thiếu dữ liệu (< 5 return) ⇒ `None`
/// (engine lùi về `vol_scale = 1.0`).
fn realized_portfolio_vol_from_equity_closes(closes: &[f64]) -> Option<f64> {
    if closes.len() < 6 {
        return None;
    }
    let start = closes.len().saturating_sub(21);
    let mut rets: Vec<f64> = Vec::new();
    for w in closes[start..].windows(2) {
        if w[0].is_finite() && w[1].is_finite() && w[0] > 0.0 && w[1] > 0.0 {
            rets.push(w[1] / w[0] - 1.0);
        }
    }
    if rets.len() < 5 {
        return None;
    }
    let n = rets.len().min(20);
    let window = &rets[rets.len() - n..];
    let nf = n as f64;
    let mean = window.iter().sum::<f64>() / nf;
    let var = window.iter().map(|r| (r - mean).powi(2)).sum::<f64>() / (nf - 1.0);
    if !var.is_finite() || var <= 0.0 {
        return None;
    }
    let vol = var.sqrt() * 365.0_f64.sqrt();
    (vol.is_finite() && vol > 0.0).then_some(vol)
}

pub(crate) fn compute_live_portfolio_summary(
    state: &AppState,
    conn: Option<&Connection>,
    active_net: &str,
    active_pair: &str,
    current_override: Option<(&str, engine::v4_regime::V4Regime, f64, f64)>,
) -> Result<LivePortfolioSummary, String> {
    let saved_rows = match conn {
        Some(c) => load_v4_portfolio_rows(c)?,
        None => Vec::new(),
    };
    let enabled_pairs = parse_enabled_pairs_for_network(state, active_pair, active_net);

    // Build deduplicated portfolio universe: all saved rows + any enabled pairs on active_net not yet in DB.
    let mut effective_rows: Vec<(String, String, V4PairWorkerState)> = saved_rows;
    for ep in &enabled_pairs {
        let exists = effective_rows
            .iter()
            .any(|(n, p, _)| n.eq_ignore_ascii_case(active_net) && p.eq_ignore_ascii_case(ep));
        if !exists {
            effective_rows.push((
                active_net.to_string(),
                ep.clone(),
                V4PairWorkerState::default(),
            ));
        }
    }
    if effective_rows.is_empty() {
        effective_rows.push((
            active_net.to_string(),
            active_pair.to_string(),
            V4PairWorkerState::default(),
        ));
    }

    let stored_init = conn
        .and_then(|c| db::get_runtime_config(c, "v4_portfolio_initial_equity_usd").ok().flatten())
        .and_then(|r| serde_json::from_str::<f64>(&r.value_json).ok())
        .filter(|v| v.is_finite() && *v > 0.0);
    let env_init = state
        .env_f64("INITIAL_CAPITAL_USD")
        .filter(|v| v.is_finite() && *v > 0.0);
    let row_init = effective_rows
        .iter()
        .map(|(_, _, ps)| ps.initial_equity_usd)
        .find(|v| v.is_finite() && *v > 0.0 && (*v - DEFAULT_INITIAL_EQUITY_USD).abs() > 1e-6);
    let base_capital_usd = stored_init
        .or(env_init)
        .or(row_init)
        .unwrap_or(DEFAULT_INITIAL_EQUITY_USD);

    let now_ms = state.now_ms();
    let cap_bps = state
        .env_f64("MAX_FEED_QUOTE_DEVIATION_BPS")
        .unwrap_or(100.0);

    let mut sum_realized_pnl = 0.0_f64;
    let mut sum_unrealized_pnl = 0.0_f64;
    let mut total_deployed = 0.0_f64;
    let mut pairs_json = Vec::with_capacity(effective_rows.len());
    let mut snapshots = Vec::with_capacity(effective_rows.len());

    for (net, pair, ps) in &effective_rows {
        let cached_bars = match conn {
            Some(c) => {
                let cache_key = format!("{}:{pair}", net.to_ascii_lowercase());
                // Nến 1H trong cache (≤ 54 ngày) chỉ là NGUỒN suy ra close 1D cho Cash Shield của rotation
                // live (EMA50 ngày + lợi suất 30 ngày); thiếu thì dùng những gì có (tối thiểu 725 nến cho ret 30 ngày).
                // Chuỗi 1D suy ra được chặn trên ở [`LIVE_ROTATION_MAX_DAILY_BARS`] (spec §5.1).
                db::load_candles_cache(c, &cache_key, "1H", LIVE_ROTATION_SOURCE_HOURLY_BARS).unwrap_or_default()
            }
            None => Vec::new(),
        };

        let mark_price = if ps.position.is_some() {
            state
                .feeds
                .pair_consensus_mid(pair, cap_bps, now_ms)
                .price
                .or_else(|| cached_bars.last().map(|b| b.close))
        } else {
            cached_bars.last().map(|b| b.close)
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

        let init_eq = if ps.initial_equity_usd > 0.0 {
            ps.initial_equity_usd
        } else {
            DEFAULT_INITIAL_EQUITY_USD
        };
        let realized_pnl = ps.equity_usd - init_eq;
        sum_realized_pnl += realized_pnl;
        sum_unrealized_pnl += unrealized_usd.unwrap_or(0.0);
        total_deployed += size_usd.unwrap_or(0.0);

        let r7d = skip1_return_from_cached(&cached_bars, 168);
        let r14d = skip1_return_from_cached(&cached_bars, 336);
        let r30d = skip1_return_from_cached(&cached_bars, 720);
        let realized_vol = trailing_annualized_vol_from_cached(&cached_bars, 168);

        let (regime, regime_prob, annualized_vol) = match current_override {
            Some((ovr_pair, ovr_reg, ovr_prob, ovr_vol))
                if ovr_pair.eq_ignore_ascii_case(pair) && net.eq_ignore_ascii_case(active_net) =>
            {
                (
                    ovr_reg,
                    ovr_prob,
                    if ovr_vol.is_finite() && ovr_vol > 0.0 {
                        ovr_vol
                    } else {
                        realized_vol.unwrap_or(0.35)
                    },
                )
            }
            _ => (
                ps.last_regime
                    .or_else(|| ps.position.map(|p| p.entry_regime))
                    .unwrap_or(engine::v4_regime::V4Regime::TrendUp),
                ps.last_regime_prob.unwrap_or(0.70),
                ps.last_annualized_vol
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .or(realized_vol)
                    .unwrap_or(0.35),
            ),
        };

        // Only pairs on the active network participate in live cross-sectional rotation
        if net.eq_ignore_ascii_case(active_net) {
            // Multi-asset rotation fields (spec §3.1/§3.2): sector + Cash Shield trên close/EMA50
            // ngày + vol 20 ngày, suy từ chính nến 1H đã đóng trong cache (không bịa số). Thiếu dữ
            // liệu ⇒ `close_1d = ema50_1d = 0`, `is_stale = true` ⇒ cặp KHÔNG đủ điều kiện (fail-closed).
            let sector = engine::v4_basket::classify_asset_sector(pair);
            let mut daily_closes = utc_daily_closes_from_hourly(&cached_bars);
            // Spec §5.1: ring-buffer 1D trong RAM của rotation live bị chặn trên (200 ngày).
            if daily_closes.len() > LIVE_ROTATION_MAX_DAILY_BARS {
                let drop_n = daily_closes.len() - LIVE_ROTATION_MAX_DAILY_BARS;
                daily_closes.drain(0..drop_n);
            }
            let close_1d = daily_closes.last().copied().unwrap_or(0.0);
            // `close(t) > EMA50(t)` của engine ⟺ `close(t) > EMA50(t-1)` ⇒ dùng EMA qua các ngày TRƯỚC.
            let ema50_1d = if daily_closes.len() >= 2 {
                ema_daily(&daily_closes[..daily_closes.len() - 1], 50)
            } else {
                0.0
            };
            // Nến 1H đã đóng: tuổi dữ liệu tính từ lúc mở nến (thận trọng hơn 1 giờ).
            let is_stale = last_cached_bar_is_stale(sector, &cached_bars, now_ms);
            snapshots.push(engine::v4_portfolio::PairSnapshot {
                pair: pair.clone(),
                network: net.clone(),
                r7d,
                r14d,
                r30d,
                annualized_vol,
                regime,
                regime_prob,
                is_open: ps.position.is_some(),
                current_notional_usd: size_usd.unwrap_or(0.0),
                sector,
                close_1d,
                ema50_1d,
                // ret_7d/14d/30d là CÙNG phép đo với r7d/r14d/r30d (lợi suất 7/14/30 ngày, bỏ nến đang chạy).
                ret_7d: r7d,
                ret_14d: r14d,
                ret_30d: r30d,
                // V4.2 4-khung: cache live giữ ~54 ngày ⇒ thiếu 63/126 ngày thì trả 0.0 và engine tự
                // fallback về công thức RS legacy (không bịa return).
                ret_63d: daily_return_lookback(&daily_closes, 63),
                ret_126d: daily_return_lookback(&daily_closes, 126),
                ann_vol_20d: realized_vol_from_daily_closes(&daily_closes, 20),
                is_stale,
            });
        }

        pairs_json.push(json!({
            "pair": pair,
            "network": net,
            "active": ps.position.is_some(),
            "regime": ps.position.map(|p| p.entry_regime).or(ps.last_regime),
            "entryPrice": ps.position.map(|p| p.entry_price),
            "markPrice": mark_price,
            "sizeUsd": size_usd,
            "hardSlPrice": ps.position.map(|p| p.hard_sl_price),
            "chandelierStopPrice": ps.position.and_then(|p| p.chandelier_stop_price),
            "unrealizedPnlUsd": unrealized_usd,
            "unrealizedPnlPct": unrealized_pct,
            "realizedPnlUsd": realized_pnl,
            "r7d": r7d,
            "r14d": r14d,
            "r30d": r30d,
            "annualizedVol": annualized_vol,
            "tradesCount": ps.trades_count,
            "updatedMs": ps.last_updated_ms,
        }));
    }

    let portfolio_equity_usd = (base_capital_usd + sum_realized_pnl + sum_unrealized_pnl).max(0.0);

    let mut port_cfg = engine::v4_portfolio::PortfolioConfig::default();
    if let Some(k) = env_or_process(state, "V4_MAX_CONCURRENT_PAIRS")
        .and_then(|s| s.parse::<usize>().ok())
    {
        port_cfg.top_k = k.clamp(1, 10);
    }
    if let Some(w) = state.env_f64("V4_MAX_PAIR_WEIGHT") {
        if w.is_finite() {
            port_cfg.max_pair_weight = w.clamp(0.05, 1.0);
        }
    }
    if let Some(dd) = state.env_f64("V4_MAX_PORTFOLIO_DD") {
        if dd.is_finite() {
            port_cfg.max_portfolio_dd = dd.clamp(0.02, 0.50);
        }
    }

    let stored_peak = conn
        .and_then(|c| db::get_runtime_config(c, PORTFOLIO_PEAK_KEY).ok().flatten())
        .and_then(|r| serde_json::from_str::<f64>(&r.value_json).ok())
        .filter(|v| v.is_finite() && *v > 0.0);
    let portfolio_peak_equity_usd = stored_peak
        .unwrap_or(base_capital_usd)
        .max(base_capital_usd)
        .max(portfolio_equity_usd);
    let peak_should_persist =
        stored_peak.is_none_or(|prev| (portfolio_peak_equity_usd - prev).abs() > 1e-6);

    // V4.2: KHÔNG có state machine halt/re-arm DD. `max_portfolio_dd` chỉ phát cảnh báo
    // `PORTFOLIO_DD_LIMIT` trong rotation plan; đỉnh vốn luôn đơn điệu tăng và `dd_scale` tự
    // giảm exposure mượt, không neo lại đỉnh về equity hiện tại.

    if let Some(c) = conn {
        if peak_should_persist {
            let _ = db::set_runtime_config(
                c,
                PORTFOLIO_PEAK_KEY,
                &format!("{portfolio_peak_equity_usd:.6}"),
                now_ms,
            );
        }
    }

    // Live Portfolio Vol-Targeting (§1, §3.2.4): realized vol 20 ngày của equity danh mục từ
    // equity history theo ngày UTC — cùng công thức với backtest. Thiếu dữ liệu ⇒ vol_scale = 1.0.
    let realized_portfolio_vol = conn.and_then(|c| {
        let closes = record_live_portfolio_equity_day(c, now_ms, portfolio_equity_usd);
        realized_portfolio_vol_from_equity_closes(&closes)
    });
    let rotation_plan = engine::v4_portfolio::compute_rotation_plan_with_vol(
        &snapshots,
        portfolio_equity_usd,
        portfolio_peak_equity_usd,
        realized_portfolio_vol,
        &port_cfg,
    );

    let drawdown_pct = if portfolio_peak_equity_usd > 0.0 {
        ((portfolio_peak_equity_usd - portfolio_equity_usd) / portfolio_peak_equity_usd * 100.0)
            .max(0.0)
    } else {
        0.0
    };
    let total_pnl_usd = portfolio_equity_usd - base_capital_usd;
    let total_pnl_pct = if base_capital_usd > 0.0 {
        total_pnl_usd / base_capital_usd * 100.0
    } else {
        0.0
    };
    let cash_usd = (portfolio_equity_usd - total_deployed).max(0.0);

    Ok(LivePortfolioSummary {
        portfolio_equity_usd,
        portfolio_peak_equity_usd,
        deployed_usd: total_deployed,
        cash_usd,
        total_pnl_usd,
        total_pnl_pct,
        drawdown_pct,
        pairs_json,
        rotation_plan,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    type MockBarSeries = Vec<(i64, f64, f64, f64, f64)>;

    #[derive(Clone, Default)]
    struct MockServerState {
        candles_by_pair: BTreeMap<String, MockBarSeries>,
    }

    fn spawn_v4_mock_feeds() -> (String, Arc<Mutex<MockServerState>>, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let shared = Arc::new(Mutex::new(MockServerState::default()));
        let shared_srv = Arc::clone(&shared);

        let handle = std::thread::spawn(move || {
            loop {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 16384];
                let n = stream.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    continue;
                }
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let first_line = req.lines().next().unwrap_or("");
                let target = first_line.split_whitespace().nth(1).unwrap_or("/");
                if target == "/__stop" {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }

                let guard = shared_srv.lock().unwrap();
                let inst_id = target
                    .split("instId=")
                    .nth(1)
                    .and_then(|s| s.split('&').next())
                    .unwrap_or("ETH-USDT");
                let series = guard
                    .candles_by_pair
                    .get(inst_id)
                    .or_else(|| guard.candles_by_pair.values().next())
                    .cloned()
                    .unwrap_or_default();

                let (status, body) = if target.starts_with("/api/v5/market/candles")
                    || target.starts_with("/api/v5/market/history-candles")
                {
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
                    let mut rows: Vec<Value> = series
                        .iter()
                        .filter(|(ts, ..)| after_ts.is_none_or(|a| *ts < a))
                        .map(|(ts, o, h, l, c)| {
                            json!([
                                ts.to_string(),
                                format!("{o:.4}"),
                                format!("{h:.4}"),
                                format!("{l:.4}"),
                                format!("{c:.4}"),
                                "150.0",
                                "0",
                                "0",
                                "1"
                            ])
                        })
                        .collect();
                    rows.reverse();
                    rows.truncate(limit);
                    ("200 OK", json!({"code": "0", "msg": "", "data": rows}).to_string())
                } else if target.starts_with("/0/public/OHLC") {
                    ("200 OK", json!({"error": ["EQuery:Unavailable"]}).to_string())
                } else {
                    ("404 Not Found", "{}".to_string())
                };
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        (format!("http://{addr}"), shared, handle)
    }

    fn build_v4_test_state(dir: &Path, mock_url: &str, extra_env: &[(&str, &str)]) -> AppState {
        let mut lines = vec![
            "MODE=PAPER".to_string(),
            "STRATEGY_VERSION=V4".to_string(),
            "DASHBOARD_HOST=127.0.0.1".to_string(),
            "DASHBOARD_PORT=8787".to_string(),
            "DASHBOARD_AUTH_TOKEN=v4-worker-token".to_string(),
            format!("DATA_DIR={}", dir.join("data").display()),
            format!("HALT_FILE={}", dir.join("data").join("HALT").display()),
            format!("HEARTBEAT_FILE={}", dir.join("data").join("heartbeat.json").display()),
            format!("OKX_API_BASE={mock_url}"),
            format!("KRAKEN_API_BASE={mock_url}"),
        ];
        for (k, v) in extra_env {
            lines.push(format!("{k}={v}"));
        }
        let env_text = lines.join("\r\n");
        let cfg = engine::config::load_from_env_text(&env_text).unwrap();
        let env = Arc::new(engine::config::parse_env(&env_text));
        let runtime_v3 = crate::app::V3RuntimeOverrides::from_env_map(&env);
        let feeds = Arc::new(crate::feeds::Feeds::from_env_map(&env).unwrap());
        AppState {
            token: cfg.dashboard.token().to_string(),
            config: cfg,
            env,
            reader: Arc::new(crate::offline::OfflineChainReader::new("offline", "test")),
            failover: None,
            feeds,
            base_dir: Arc::new(dir.to_path_buf()),
            dist_dir: Arc::new(dir.to_path_buf()),
            started: Instant::now(),
            started_ms: 1_000,
            chain_note: None,
            cache: Arc::new(crate::app::ApiCache::new()),
            telegram_status: Arc::new(tokio::sync::RwLock::new(
                crate::telegram::TelegramBotStatus::default(),
            )),
            cloud_mode: false,
            license: Arc::new(tokio::sync::RwLock::new(
                crate::license::LicenseInfo::trial_default(false),
            )),
            runtime_v3: Arc::new(tokio::sync::RwLock::new(runtime_v3)),
            arbitrum_allowlist: None,
            solana_allowlist: None,
            solana_client: None,
            solana_note: None,
            arbitrum_nonce_lane: Arc::new(std::sync::Mutex::new(None)),
            wfo_active: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            wfo_job: Arc::new(tokio::sync::RwLock::new(None)),
            worker_wakeup: Arc::new(tokio::sync::Notify::new()),
        }
    }

    fn sample_v4_trend_bars(start_price: f64, count: usize) -> Vec<(i64, f64, f64, f64, f64)> {
        let hour_ms = 3_600_000_i64;
        // Align start_ts so latest bar is fresh relative to SystemTime::now()
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let last_ts = ((now_ms / hour_ms) - 1) * hour_ms;
        let first_ts = last_ts - ((count as i64 - 1) * hour_ms);
        let mut out = Vec::with_capacity(count);
        let mut px = start_price;
        for i in 0..count {
            let ts = first_ts + (i as i64) * hour_ms;
            let step = if i % 7 == 5 { -0.4 } else { 0.8 };
            let open = px;
            px = (px + step).max(10.0);
            let high = open.max(px) + 1.2;
            let low = open.min(px) - 0.8;
            out.push((ts, open, high, low, px));
        }
        out
    }

    #[tokio::test]
    async fn v4_worker_recovery_gate_blocks_unknown_and_isolated_pair_states_and_atomic_files() {
        let dir = std::env::temp_dir().join(format!("ath-v4-worker-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let (mock_url, ctrl, handle) = spawn_v4_mock_feeds();
        {
            let mut g = ctrl.lock().unwrap();
            g.candles_by_pair
                .insert("ETH-USDT".to_string(), sample_v4_trend_bars(2000.0, 520));
            g.candles_by_pair
                .insert("SOL-USDT".to_string(), sample_v4_trend_bars(150.0, 520));
        }

        let state = build_v4_test_state(&dir, &mock_url, &[("NETWORK", "arbitrum")]);
        let db_path = state.db_path();
        let conn = db::open_file(&db_path).unwrap();
        db::migrate(&conn).unwrap();

        // 1) Insert an UNKNOWN order -> RecoveryGate must block entries and persist allowEntry=false
        db::insert_order(
            &conn,
            &db::OrderRow {
                id: "ord-unknown-1".to_string(),
                client_order_id: "cid-unknown-1".to_string(),
                network: "arbitrum".to_string(),
                pair: "ETH-USDT".to_string(),
                side: "BUY".to_string(),
                status: "UNKNOWN".to_string(),
                amount_in: "100000000".to_string(),
                min_amount_out: "1".to_string(),
                amount_out: None,
                tx_hash: Some(format!("0x{}", "11".repeat(32))),
                fee_tier: Some(500),
                nonce: Some(1),
                last_valid_block_height: None,
                error_code: None,
                error_message: None,
                created_ms: 1_000,
                updated_ms: 1_000,
            },
        )
        .unwrap();

        let gate_blocked = run_v4_worker_tick(&state).await.unwrap();
        assert!(
            matches!(
                gate_blocked,
                V4TickOutcome::Evaluated { .. } | V4TickOutcome::RecoveryBlocked(_)
            ),
            "unexpected outcome: {gate_blocked:?}"
        );
        let rec_gate = engine::recovery::load_recovery_gate(&conn).unwrap().unwrap();
        assert!(
            !rec_gate.allow_entry,
            "RecoveryGate MUST block new entries when an UNKNOWN order cannot be resolved"
        );
        assert_eq!(rec_gate.block_code.as_deref(), Some("UNKNOWN_TX_STATE"));
        assert!(state.heartbeat_file().is_file(), "heartbeat file must be written atomically");

        // Resolve the unknown order to FAILED -> RecoveryGate clears to allowEntry=true
        engine::recovery::transition_order(
            &conn,
            "ord-unknown-1",
            engine::recovery::OrderState::Failed,
            &db::OrderPatch::default(),
            2_000,
        )
        .unwrap();

        // Clear ETH-USDT pair state so the next tick evaluates cleanly
        db::delete_pair_state(&conn, "arbitrum", "ETH-USDT").unwrap();

        let outcome_eth = run_v4_worker_tick(&state).await.unwrap();
        assert!(matches!(outcome_eth, V4TickOutcome::Evaluated { .. }));
        let rec_clear = engine::recovery::load_recovery_gate(&conn).unwrap().unwrap();
        assert!(rec_clear.allow_entry, "RecoveryGate must allowEntry once unresolved orders clear");

        // Switch runtime config to Solana SOL-USDT -> separate pair_states row!
        {
            let mut rt = state.runtime_v3.write().await;
            rt.network = "solana".to_string();
            rt.trading_pair = "SOL-USDT".to_string();
        }
        let outcome_sol = run_v4_worker_tick(&state).await.unwrap();
        assert!(matches!(outcome_sol, V4TickOutcome::Evaluated { .. }));

        let pair_rows = db::list_pair_states(&conn).unwrap();
        assert_eq!(pair_rows.len(), 2, "ETH-USDT and SOL-USDT must have isolated pair_states rows");
        assert!(state.report_path().is_file(), "paper-summary.json must be persisted");

        // Verify paper-summary.json retains at most 100 rows and accumulates decision counts
        let before_no_trade = std::fs::read_to_string(state.report_path())
            .ok()
            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            .and_then(|v| v["decisions"]["NO_TRADE"].as_i64())
            .unwrap_or(0);
        let dummy_ps = V4PairWorkerState::default();
        for i in 0..105 {
            write_v4_paper_summary_atomic(
                &conn,
                &state.report_path(),
                Mode::Paper,
                Network::Solana,
                "SOL-USDT",
                &dummy_ps,
                1_000,
                1_000 + i,
                "NO_TRADE",
                "TEST",
                None,
                None,
                Some(150.0),
                None,
            )
            .unwrap();
        }
        let summary_json: Value =
            serde_json::from_str(&std::fs::read_to_string(state.report_path()).unwrap()).unwrap();
        assert_eq!(summary_json["cycles"].as_array().unwrap().len(), 100);
        assert_eq!(summary_json["decisions"]["NO_TRADE"], json!(before_no_trade + 105));

        if let Ok(mut s) = std::net::TcpStream::connect(mock_url.trim_start_matches("http://")) {
            let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        handle.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn failed_live_buy_never_mutates_pair_state_position() {
        let dir = std::env::temp_dir().join(format!("ath-v4-failed-buy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let (mock_url, ctrl, handle) = spawn_v4_mock_feeds();
        // Construct bars with a guaranteed pullback setup on the last bar
        let mut bars = sample_v4_trend_bars(2000.0, 520);
        // Pull down slightly then green bounce close at bar 519 so TrendUp pullback triggers if needed
        let n = bars.len();
        bars[n - 2].4 -= 15.0;
        bars[n - 1].1 = bars[n - 2].4;
        bars[n - 1].4 = bars[n - 2].4 + 4.0;
        bars[n - 1].2 = bars[n - 1].4 + 1.0;
        bars[n - 1].3 = bars[n - 1].1 - 1.0;
        ctrl.lock()
            .unwrap()
            .candles_by_pair
            .insert("ETH-USDT".to_string(), bars);

        // MODE=LIVE without keys/context -> ExecutionAdapter MUST fail closed (`filled=false`)
        let state = build_v4_test_state(&dir, &mock_url, &[("MODE", "LIVE"), ("LIVE_CONFIRM", "CONFIRM_LIVE")]);
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        let (outcome, _) = run_v4_worker_tick_with_exec::<HttpSolanaTransport>(&state, None, &mut ctx).unwrap();
        assert!(matches!(outcome, V4TickOutcome::Evaluated { filled: false, .. }));

        let conn = db::open_file(&state.db_path()).unwrap();
        let ps: V4PairWorkerState = db::load_pair_state(&conn, "arbitrum", "ETH-USDT").unwrap();
        assert!(
            ps.position.is_none(),
            "failed/blocked BUY must NEVER mutate V4PairWorkerState.position to Some(...)"
        );

        if let Ok(mut s) = std::net::TcpStream::connect(mock_url.trim_start_matches("http://")) {
            let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        handle.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn multipair_cycles_stay_open_and_paper_reset_and_hot_v3_rejected_v4_hold() {
        use axum::body::{to_bytes, Body};
        use axum::http::{header, Request as HttpRequest, StatusCode};
        use tower::ServiceExt;

        let dir = std::env::temp_dir().join(format!("ath-v4-iter2-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let (mock_url, ctrl, handle) = spawn_v4_mock_feeds();
        // Build a BUY-triggering 1H bar series (long steady trend + pullback)
        let mut buy_bars = sample_v4_trend_bars(2000.0, 520);
        let n = buy_bars.len();
        buy_bars[n - 2].4 -= 15.0;
        buy_bars[n - 1].1 = buy_bars[n - 2].4;
        buy_bars[n - 1].4 = buy_bars[n - 2].4 + 4.0;
        buy_bars[n - 1].2 = buy_bars[n - 1].4 + 1.0;
        buy_bars[n - 1].3 = buy_bars[n - 1].1 - 1.0;

        {
            let mut g = ctrl.lock().unwrap();
            g.candles_by_pair
                .insert("ETH-USDT".to_string(), buy_bars.clone());
            g.candles_by_pair
                .insert("BTC-USDT".to_string(), buy_bars.clone());
        }

        let state = build_v4_test_state(&dir, &mock_url, &[("NETWORK", "arbitrum")]);
        let db_path = state.db_path();
        let conn = db::open_file(&db_path).unwrap();
        db::migrate(&conn).unwrap();

        // Seed 2 concurrent OPEN cycles across ETH-USDT & BTC-USDT and verify V4 BUY cleanup keeps other pair OPEN
        db::open_cycle(&conn, "v4-arbitrum-ETH-USDT-100", "ETH-USDT", 100).unwrap();
        let o1 = run_v4_worker_tick(&state).await.unwrap();
        assert!(matches!(o1, V4TickOutcome::Evaluated { .. }));
        // Switch runtime_v3 to BTC-USDT via POST /api/config/runtime
        let bearer = format!("Bearer {}", state.token);
        let cfg_req = HttpRequest::builder()
            .method("POST")
            .uri("/api/config/runtime")
            .header(header::AUTHORIZATION, &bearer)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"tradingPair":"BTC-USDT"}"#))
            .unwrap();
        let cfg_resp = crate::app::router(state.clone()).oneshot(cfg_req).await.unwrap();
        assert_eq!(cfg_resp.status(), StatusCode::OK);
        let o2 = run_v4_worker_tick(&state).await.unwrap();
        assert!(matches!(o2, V4TickOutcome::Evaluated { .. }));

        // Verify any pre-existing OPEN ETH-USDT cycle was NOT closed with closed_ms when BTC-USDT ran
        let eth_closed: Option<i64> = conn
            .query_row(
                "SELECT closed_ms FROM cycles WHERE cycle_id = 'v4-arbitrum-ETH-USDT-100'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(eth_closed, None, "BTC-USDT tick must never close ETH-USDT cycle");

        // /api/trades must return 0 closed rows when no EXIT occurred
        let trades_req = HttpRequest::builder()
            .method("GET")
            .uri("/api/trades")
            .header(header::AUTHORIZATION, &bearer)
            .body(Body::empty())
            .unwrap();
        let trades_resp = crate::app::router(state.clone()).oneshot(trades_req).await.unwrap();
        assert_eq!(trades_resp.status(), StatusCode::OK);
        let trades_body: Value = serde_json::from_slice(
            &to_bytes(trades_resp.into_body(), 1024 * 1024).await.unwrap(),
        )
        .unwrap();
        assert_eq!(trades_body["count"], json!(0));

        // Seed an historical EXIT trade + event, then call POST /api/paper/reset (global)
        db::record_trade(
            &conn,
            &TradeRecord {
                trade_id: "hist-exit-1".to_string(),
                cycle_id: Some("v4-arbitrum-ETH-USDT-100".to_string()),
                intent_id: None,
                tx_hash: None,
                side: "EXIT".to_string(),
                at_ms: state.now_ms(),
                amount_in: Some("1.0".to_string()),
                amount_out: Some("2500.0".to_string()),
                amount_in_symbol: Some("WETH".to_string()),
                amount_out_symbol: Some("USDT0".to_string()),
                fill_price_usd: Some(2500.0),
                value_usd: Some(2500.0),
                pool_fee_bps: Some(5.0),
                gas_usd: Some(0.05),
                realized_pnl_usd: Some(42.0),
                mode: "PAPER".to_string(),
                note: None,
            },
        )
        .unwrap();
        db::insert_event(&conn, state.now_ms(), "V4_EXIT", r#"{"pnlUsd":42.0}"#).unwrap();

        let reset_req = HttpRequest::builder()
            .method("POST")
            .uri("/api/paper/reset")
            .header(header::AUTHORIZATION, &bearer)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"initialEquityUsd":3000}"#))
            .unwrap();
        let reset_resp = crate::app::router(state.clone()).oneshot(reset_req).await.unwrap();
        assert_eq!(reset_resp.status(), StatusCode::OK);
        let reset_body: Value = serde_json::from_slice(
            &to_bytes(reset_resp.into_body(), 1024 * 1024).await.unwrap(),
        )
        .unwrap();
        assert_eq!(reset_body["portfolio"]["totalPnlUsd"], json!(0.0));
        assert_eq!(reset_body["portfolio"]["equityUsd"], json!(3000.0));

        // Next worker tick must preserve trades=0, wins=0, losses=0 in paper-summary.json
        let dummy_ps = V4PairWorkerState {
            equity_usd: 3000.0,
            initial_equity_usd: 3000.0,
            peak_equity_usd: 3000.0,
            ..Default::default()
        };
        write_v4_paper_summary_atomic(
            &conn,
            &state.report_path(),
            Mode::Paper,
            Network::Arbitrum,
            "BTC-USDT",
            &dummy_ps,
            1_000,
            state.now_ms() + 10,
            "NO_TRADE",
            "POST_RESET_TICK",
            None,
            None,
            Some(100_000.0),
            None,
        )
        .unwrap();
        let summary_after: Value = serde_json::from_str(
            &std::fs::read_to_string(state.report_path()).unwrap(),
        )
        .unwrap();
        assert_eq!(summary_after["trades"], json!(0));
        assert_eq!(summary_after["wins"], json!(0));
        assert_eq!(summary_after["losses"], json!(0));
        assert_eq!(summary_after["alerts"], json!(0));

        // Legacy STRATEGY_VERSION V3 bị từ chối qua public API (400 strategy_retired); heartbeat giữ V4.
        let to_v3 = HttpRequest::builder()
            .method("POST")
            .uri("/api/config/runtime")
            .header(header::AUTHORIZATION, &bearer)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"strategyVersion":"V3","tradingPair":"ETH-USDT"}"#))
            .unwrap();
        let to_v3_resp = crate::app::router(state.clone()).oneshot(to_v3).await.unwrap();
        assert_eq!(to_v3_resp.status(), StatusCode::BAD_REQUEST);
        let to_v3_body: Value = serde_json::from_slice(
            &to_bytes(to_v3_resp.into_body(), 1024 * 1024).await.unwrap(),
        )
        .unwrap();
        assert_eq!(to_v3_body["error"], json!("strategy_retired"));
        run_strategy_tick_once(&state).await.unwrap();
        let hb_after_v3: Value = serde_json::from_str(
            &std::fs::read_to_string(state.heartbeat_file()).unwrap(),
        )
        .unwrap();
        assert_eq!(hb_after_v3["strategyVersion"], json!("V4"));

        let to_v4 = HttpRequest::builder()
            .method("POST")
            .uri("/api/config/runtime")
            .header(header::AUTHORIZATION, &bearer)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"strategyVersion":"V4"}"#))
            .unwrap();
        assert_eq!(
            crate::app::router(state.clone()).oneshot(to_v4).await.unwrap().status(),
            StatusCode::OK
        );
        run_strategy_tick_once(&state).await.unwrap();
        let hb_v4: Value = serde_json::from_str(
            &std::fs::read_to_string(state.heartbeat_file()).unwrap(),
        )
        .unwrap();
        assert_eq!(hb_v4["strategyVersion"], json!("V4"));

        if let Ok(mut s) = std::net::TcpStream::connect(mock_url.trim_start_matches("http://")) {
            let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        handle.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn parse_enabled_pairs_accepts_all_verified_solana_pairs_and_arbitrum_stays_five() {
        let raw = crate::app::SOLANA_ALLOWED_PAIRS.join(",");
        let sol = parse_enabled_pairs_raw(Some(&raw), "SOL-USDT", "solana");
        assert_eq!(sol, crate::app::SOLANA_ALLOWED_PAIRS);
        for pair in [
            "AAPLX-USDT",
            "MSFTX-USDT",
            "TSLAX-USDT",
            "GOOGLX-USDT",
            "AMZNX-USDT",
            "METAX-USDT",
            "SPYX-USDT",
            "QQQX-USDT",
            "COINX-USDT",
            "MSTRX-USDT",
            "GLDX-USDT",
            "CRCLX-USDT",
        ] {
            assert!(sol.iter().any(|p| p == pair), "missing {pair}");
            assert_eq!(
                parse_enabled_pairs_raw(Some(pair), "SOL-USDT", "arbitrum"),
                vec!["SOL-USDT".to_string()],
                "{pair} must be rejected/filtered on Arbitrum"
            );
        }
        assert_eq!(crate::app::ARBITRUM_ALLOWED_PAIRS.len(), 5);
    }

    #[test]
    fn parse_enabled_pairs_filters_by_network_allowlist() {
        // Solana: chỉ giữ cặp Solana; ETH/BTC/ARB/LINK/DOGE bị bỏ qua; alias cũng bị bỏ qua.
        let sol = parse_enabled_pairs_raw(
            Some("CBBTC-USDT, eth-usdt, NVDAX-USDT, BTC-USDT, ARB-USDT, LINK-USDT, SPCX-USDC, SPCX-USDT, CBBTC-USDT, DOGE-USDT, AAPLX-USDT, TSLAX-USDT"),
            "ETH-USDT",
            "solana",
        );
        assert_eq!(
            sol,
            vec![
                "CBBTC-USDT".to_string(),
                "NVDAX-USDT".to_string(),
                "SPCX-USDT".to_string(),
                "AAPLX-USDT".to_string(),
                "TSLAX-USDT".to_string(),
            ]
        );

        // Arbitrum: chỉ giữ cặp Arbitrum; CBBTC/NVDAX/SPCX/ANT/AAPLX/TSLAX/DOGE bị bỏ qua.
        let arb = parse_enabled_pairs_raw(
            Some("ETH-USDT,BTC-USDT,SOL-USDT,ARB-USDT,LINK-USDT,CBBTC-USDT,NVDAX-USDT,SPCX-USDT,ANT-USDT,AAPLX-USDT,TSLAX-USDT,DOGE-USDT,SOL-USDT"),
            "ETH-USDT",
            "arbitrum",
        );
        assert_eq!(
            arb,
            vec![
                "ETH-USDT".to_string(),
                "BTC-USDT".to_string(),
                "SOL-USDT".to_string(),
                "ARB-USDT".to_string(),
                "LINK-USDT".to_string(),
            ]
        );

        // Fallback: rỗng sau lọc => fallback hợp lệ theo mạng, hoặc mặc định của mạng.
        assert_eq!(
            parse_enabled_pairs_raw(Some("ETH-USDT,BTC-USDT"), "BTC-USDT", "solana"),
            vec!["SOL-USDT".to_string()]
        );
        assert_eq!(
            parse_enabled_pairs_raw(Some("CBBTC-USDT"), "CBBTC-USDT", "arbitrum"),
            vec!["ETH-USDT".to_string()]
        );
        assert_eq!(
            parse_enabled_pairs_raw(None, "SOL-USDT", "solana"),
            vec!["SOL-USDT".to_string()]
        );
        assert_eq!(
            parse_enabled_pairs_raw(Some("   "), "BTC-USDT", "arbitrum"),
            vec!["BTC-USDT".to_string()]
        );
    }

    #[test]
    fn parse_enabled_pairs_includes_selected_trading_pair_in_rotation() {
        let sol = parse_enabled_pairs_raw(
            Some("CBBTC-USDT,NVDAX-USDT,SPCX-USDT,ANT-USDT"),
            "AAPLX-USDT",
            "solana",
        );
        assert_eq!(sol.first().map(String::as_str), Some("AAPLX-USDT"));
        assert!(sol.contains(&"CBBTC-USDT".to_string()));
        assert_eq!(sol.len(), 5);

        let arb = parse_enabled_pairs_raw(
            Some("ETH-USDT,BTC-USDT"),
            "LINK-USDT",
            "arbitrum",
        );
        assert_eq!(arb.first().map(String::as_str), Some("LINK-USDT"));
        assert_eq!(arb.len(), 3);

        // Cặp chọn không hợp lệ không được thêm; giữ danh sách đã lọc.
        let bad = parse_enabled_pairs_raw(Some("CBBTC-USDT"), "DOGE-USDT", "solana");
        assert_eq!(bad, vec!["CBBTC-USDT".to_string()]);
    }

    #[test]
    fn parse_enabled_pairs_state_uses_runtime_network() {
        let dir = std::env::temp_dir().join(format!("ath-v4-pairs-net-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let sol_state = build_v4_test_state(
            &dir,
            "http://127.0.0.1:9",
            &[
                ("NETWORK", "solana"),
                ("ENABLED_PAIRS", "ETH-USDT,CBBTC-USDT,BTC-USDT,NVDAX-USDT,ARB-USDT"),
            ],
        );
        assert_eq!(
            parse_enabled_pairs(&sol_state, "ETH-USDT"),
            vec!["CBBTC-USDT".to_string(), "NVDAX-USDT".to_string()]
        );

        let arb_state = build_v4_test_state(
            &dir,
            "http://127.0.0.1:9",
            &[
                ("NETWORK", "arbitrum"),
                ("ENABLED_PAIRS", "CBBTC-USDT,ETH-USDT,NVDAX-USDT,BTC-USDT,SPCX-USDT"),
            ],
        );
        assert_eq!(
            parse_enabled_pairs(&arb_state, "CBBTC-USDT"),
            vec!["ETH-USDT".to_string(), "BTC-USDT".to_string()]
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn v4_tick_skips_pair_not_allowed_on_runtime_network() {
        let dir = std::env::temp_dir().join(format!("ath-v4-pair-block-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let state = build_v4_test_state(&dir, "http://127.0.0.1:9", &[("NETWORK", "solana")]);
        // Force a cross-network pair directly in runtime state (bypassing hot-config guard).
        {
            let mut rt = state.runtime_v3.write().await;
            rt.trading_pair = "ETH-USDT".to_string();
        }
        let outcome = run_v4_worker_tick(&state).await.unwrap();
        assert_eq!(outcome, V4TickOutcome::PairNotAllowed("ETH-USDT".to_string()));

        // No pair state saved / no trade executed.
        let conn = db::open_file(&state.db_path()).unwrap();
        assert!(db::list_pair_states(&conn).unwrap().is_empty());
        let hb: Value =
            serde_json::from_str(&std::fs::read_to_string(state.heartbeat_file()).unwrap()).unwrap();
        assert_eq!(hb["status"], json!("PAIR_NOT_ALLOWED"));

        // Arbitrum must refuse Solana-only pairs too.
        {
            let mut rt = state.runtime_v3.write().await;
            rt.network = "arbitrum".to_string();
            rt.trading_pair = "CBBTC-USDT".to_string();
        }
        let outcome_arb = run_v4_worker_tick(&state).await.unwrap();
        assert_eq!(outcome_arb, V4TickOutcome::PairNotAllowed("CBBTC-USDT".to_string()));

        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Gieo 725 nến 1H đã đóng (tương đối với đồng hồ máy) với xu hướng tăng nhẹ, biến động tuần hoàn
    /// ⇒ `close_1d > ema50_1d`, `rs > 0`, `ann_vol_20d > 0`, không stale ⇒ cặp đủ điều kiện rotation.
    fn seed_hourly_candles(conn: &Connection, pair: &str, p0: f64, drift: f64) {
        let hour_ms = 3_600_000_i64;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let last_ts = ((now_ms / hour_ms) - 1) * hour_ms;
        let total = 725i64;
        let base_ts = last_ts - (total - 1) * hour_ms;
        let mut rows = Vec::with_capacity(total as usize);
        for i in 0..total {
            let px = p0 * (1.0 + drift).powf(i as f64) * (1.0 + 0.004 * (i as f64 * 0.9).sin());
            rows.push(db::CachedCandle {
                ts: base_ts + i * hour_ms,
                open: px,
                high: px * 1.001,
                low: px * 0.999,
                close: px,
                volume: 1_000.0,
            });
        }
        db::upsert_candles_cache(conn, &format!("solana:{pair}"), "1H", &rows).unwrap();
    }

    #[test]
    fn portfolio_rotation_shares_capital_caps_weight_and_halts_at_10pct_dd() {
        let dir = std::env::temp_dir().join(format!("ath-v4-port-rot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        // Trần DD danh mục mặc định của spec là 25%; test này khóa TƯỜNG MINH 10% qua env để vẫn
        // kiểm tra đúng nhánh halt cứng của worker (giữ nguyên hành vi an toàn cũ).
        let state = build_v4_test_state(
            &dir,
            "http://127.0.0.1:9",
            &[
                ("NETWORK", "solana"),
                ("ENABLED_PAIRS", "CBBTC-USDT,NVDAX-USDT,AAPLX-USDT,SPCX-USDT"),
                ("V4_MAX_PORTFOLIO_DD", "0.10"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();

        // Seed 4 pairs each with default $1,000 state -> shared portfolio equity MUST be $1,000, NOT $4,000!
        for p in ["CBBTC-USDT", "NVDAX-USDT", "AAPLX-USDT", "SPCX-USDT"] {
            db::save_pair_state(&conn, "solana", p, &V4PairWorkerState::default(), 1_000).unwrap();
        }
        // RS giảm dần theo thứ tự: Crypto (CBBTC) > Tech NVDAX > Tech AAPLX > Other SPCX.
        seed_hourly_candles(&conn, "CBBTC-USDT", 100.0, 0.0012);
        seed_hourly_candles(&conn, "NVDAX-USDT", 50.0, 0.0009);
        seed_hourly_candles(&conn, "AAPLX-USDT", 80.0, 0.0006);
        seed_hourly_candles(&conn, "SPCX-USDT", 20.0, 0.0003);
        let summary =
            compute_live_portfolio_summary(&state, Some(&conn), "solana", "CBBTC-USDT", None)
                .unwrap();
        assert!(
            (summary.portfolio_equity_usd - 1_000.0).abs() < 1e-6,
            "4 pairs must share $1,000 base capital, got {}",
            summary.portfolio_equity_usd
        );
        assert!(!summary.rotation_plan.portfolio_dd_halted);
        let selected: Vec<_> = summary
            .rotation_plan
            .allocations
            .iter()
            .filter(|a| a.selected)
            .collect();
        assert_eq!(selected.len(), 3, "top_k = 3 phải được lấp đầy");
        assert_eq!(
            selected
                .iter()
                .filter(|a| a.pair == "CBBTC-USDT")
                .count(),
            1,
            "crypto_max_slots = 1"
        );
        assert!(selected.iter().any(|a| a.pair == "NVDAX-USDT"));
        assert!(selected.iter().any(|a| a.pair == "AAPLX-USDT"));
        assert!(
            !selected.iter().any(|a| a.pair == "SPCX-USDT"),
            "rank 4 (không đang giữ) phải rơi out_of_top_k"
        );
        for alloc in &summary.rotation_plan.allocations {
            assert!(
                alloc.target_notional_usd <= 400.0 + 1e-6,
                "pair {} exceeded 40% ($400) cap: {}",
                alloc.pair,
                alloc.target_notional_usd
            );
        }

        // Simulate -$110 realized loss on NVDAX-USDT -> portfolio equity = $890 (11% DD >= 10% halt!)
        let loss_ps = V4PairWorkerState {
            equity_usd: 890.0,
            initial_equity_usd: 1_000.0,
            peak_equity_usd: 1_000.0,
            ..Default::default()
        };
        db::save_pair_state(&conn, "solana", "NVDAX-USDT", &loss_ps, 2_000).unwrap();

        let halted_summary =
            compute_live_portfolio_summary(&state, Some(&conn), "solana", "CBBTC-USDT", None)
                .unwrap();
        assert!((halted_summary.portfolio_equity_usd - 890.0).abs() < 1e-6);
        // V4.2: chạm trần DD chỉ phát cảnh báo PORTFOLIO_DD_LIMIT, KHÔNG halt / bán sạch về cash.
        assert!(
            !halted_summary.rotation_plan.portfolio_dd_halted,
            "V4.2 không halt về cash ở DD limit"
        );
        assert!(
            halted_summary
                .rotation_plan
                .alerts
                .iter()
                .any(|a| a == "PORTFOLIO_DD_LIMIT"),
            "11% portfolio drawdown phải phát cảnh báo PORTFOLIO_DD_LIMIT: {:?}",
            halted_summary.rotation_plan.alerts
        );
        assert!(
            halted_summary
                .rotation_plan
                .allocations
                .iter()
                .any(|a| a.selected && a.target_notional_usd > 0.0),
            "V4.2 vẫn giữ tỷ trọng thay vì bán sạch về cash"
        );
        assert!(halted_summary.rotation_plan.total_target_exposure > 0.0);

        // Không có nến 1H trong cache ⇒ thiếu dữ liệu là fail-closed: KHÔNG cặp nào đủ điều kiện
        // (DD về 0 để tách riêng nhánh "thiếu dữ liệu" khỏi nhánh halt DD).
        db::save_pair_state(&conn, "solana", "NVDAX-USDT", &V4PairWorkerState::default(), 3_000)
            .unwrap();
        let _ = conn.execute_batch("DELETE FROM candles_cache;");
        let no_data =
            compute_live_portfolio_summary(&state, Some(&conn), "solana", "CBBTC-USDT", None)
                .unwrap();
        assert!(!no_data.rotation_plan.portfolio_dd_halted);
        assert!(no_data
            .rotation_plan
            .allocations
            .iter()
            .all(|a| !a.eligible && !a.selected && a.target_notional_usd == 0.0));
        assert!((no_data.rotation_plan.cash_weight - 1.0).abs() < 1e-9);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_vol_target_uses_equity_history_and_dd_limit_never_halts_or_rearms() {
        let dir = std::env::temp_dir().join(format!("ath-v4-live-dd-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            "http://127.0.0.1:9",
            &[
                ("NETWORK", "solana"),
                ("ENABLED_PAIRS", "CBBTC-USDT,NVDAX-USDT,AAPLX-USDT"),
                ("V4_MAX_PORTFOLIO_DD", "0.20"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        for p in ["CBBTC-USDT", "NVDAX-USDT", "AAPLX-USDT"] {
            db::save_pair_state(&conn, "solana", p, &V4PairWorkerState::default(), 1_000).unwrap();
        }
        seed_hourly_candles(&conn, "CBBTC-USDT", 100.0, 0.0012);
        seed_hourly_candles(&conn, "NVDAX-USDT", 50.0, 0.0009);
        seed_hourly_candles(&conn, "AAPLX-USDT", 80.0, 0.0006);

        // Lịch sử equity 25 ngày dao động mạnh ⇒ realized vol 20d > 0 ⇒ Portfolio Vol-Targeting
        // phải hạ `vol_scale` xuống dưới 1.0 (trước đây live luôn 1.0).
        let now_ms = state.now_ms();
        let today = now_ms.div_euclid(86_400_000);
        let mut history = Vec::new();
        for i in 0..25i64 {
            history.push(PortfolioEquityDay {
                day: today - 25 + i,
                equity: if i % 2 == 0 { 1_000.0 } else { 1_080.0 },
            });
        }
        write_runtime_json(&conn, PORTFOLIO_EQUITY_HISTORY_KEY, &history, now_ms);
        let with_vol =
            compute_live_portfolio_summary(&state, Some(&conn), "solana", "CBBTC-USDT", None)
                .unwrap();
        assert!(
            with_vol.rotation_plan.vol_scale < 0.9,
            "live vol-targeting phải bật khi có equity history: vol_scale={}",
            with_vol.rotation_plan.vol_scale
        );

        // Lỗ -$300 (equity 700, DD 30% >= 20%) ⇒ CHỈ cảnh báo PORTFOLIO_DD_LIMIT, KHÔNG halt/re-arm.
        let loss_ps = V4PairWorkerState {
            equity_usd: 700.0,
            initial_equity_usd: 1_000.0,
            peak_equity_usd: 1_000.0,
            ..Default::default()
        };
        db::save_pair_state(&conn, "solana", "NVDAX-USDT", &loss_ps, 2_000).unwrap();
        let dd_limited =
            compute_live_portfolio_summary(&state, Some(&conn), "solana", "CBBTC-USDT", None)
                .unwrap();
        assert!(!dd_limited.rotation_plan.portfolio_dd_halted, "V4.2 không halt về cash");
        assert!(
            dd_limited
                .rotation_plan
                .alerts
                .iter()
                .any(|a| a == "PORTFOLIO_DD_LIMIT"),
            "30% DD phải phát cảnh báo PORTFOLIO_DD_LIMIT: {:?}",
            dd_limited.rotation_plan.alerts
        );
        assert!(dd_limited.rotation_plan.total_target_exposure > 0.0);
        // Đỉnh vốn đơn điệu, không reset về equity; dd_scale hạ exposure mượt.
        assert!((dd_limited.portfolio_peak_equity_usd - 1_000.0).abs() < 1e-6);
        assert!((dd_limited.rotation_plan.portfolio_dd - 0.30).abs() < 1e-6);
        assert!(dd_limited.rotation_plan.dd_scale < 1.0);
        assert!(dd_limited.rotation_plan.dd_scale >= 0.40);
        // Không còn state machine halt/re-arm kiểu cũ trong live worker.
        assert!(read_runtime_json::<i64>(&conn, PORTFOLIO_DD_HALTED_SINCE_KEY).is_none());
        let halt_events: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE event = 'V4_PORTFOLIO_DD_HALT'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(halt_events, 0, "V4.2 không phát event halt DD");

        // Dữ liệu halt/re-arm legacy còn sót trong DB cũng không được đọc/ghi đè state.
        write_runtime_json(
            &conn,
            PORTFOLIO_DD_HALTED_SINCE_KEY,
            &(now_ms - 400 * 86_400_000),
            now_ms,
        );
        let after_legacy =
            compute_live_portfolio_summary(&state, Some(&conn), "solana", "CBBTC-USDT", None)
                .unwrap();
        assert!((after_legacy.portfolio_peak_equity_usd - 1_000.0).abs() < 1e-6);
        assert!((after_legacy.rotation_plan.portfolio_dd - 0.30).abs() < 1e-6);
        assert!(after_legacy.rotation_plan.dd_scale < 1.0);
        let rearm_events: i64 = conn
            .query_row(
                "SELECT COUNT(*) FROM events WHERE event = 'V4_DD_REARM'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(rearm_events, 0, "V4.2 không re-arm/neo lại đỉnh vốn");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn daily_helpers_from_hourly_cache_match_engine_definitions() {
        let hour_ms = 3_600_000_i64;
        let day_ms = 24 * hour_ms;
        let base = 1_700_000_000_000_i64.div_euclid(day_ms) * day_ms; // 00:00 UTC
        // 3 ngày × 24 nến: mỗi ngày close không đổi trong ngày, tăng 1%/ngày.
        let mut bars = Vec::new();
        for d in 0..3i64 {
            for h in 0..24i64 {
                let px = 100.0 * 1.01_f64.powf(d as f64);
                bars.push(db::CachedCandle {
                    ts: base + d * day_ms + h * hour_ms,
                    open: px,
                    high: px,
                    low: px,
                    close: px,
                    volume: 1.0,
                });
            }
        }
        assert_eq!(
            utc_daily_closes_from_hourly(&bars),
            vec![100.0, 101.0, 102.01]
        );
        // EMA seed = close đầu, alpha = 2/51.
        let ema = ema_daily(&[100.0, 110.0], 50);
        assert!((ema - (2.0 / 51.0 * 110.0 + 49.0 / 51.0 * 100.0)).abs() < 1e-12);
        assert_eq!(ema_daily(&[], 50), 0.0);
        // Vol 20 ngày cần >= 21 close ngày; thiếu ⇒ 0.0 (engine tự lùi về annualized_vol).
        assert_eq!(realized_vol_from_daily_closes(&[100.0, 101.0], 20), 0.0);
        let long: Vec<f64> = (0..30).map(|i| 100.0 * (1.0 + 0.01 * (i % 3) as f64 - 0.01)).collect();
        assert!(realized_vol_from_daily_closes(&long, 20) > 0.0);
        // V4.2 ret_63d/ret_126d: thiếu lịch sử ⇒ 0.0 (engine fallback RS legacy), đủ ⇒ đúng lookback.
        assert_eq!(daily_return_lookback(&long, 63), 0.0);
        assert_eq!(daily_return_lookback(&long, 126), 0.0);
        let closes_63: Vec<f64> = (0..=63).map(|i| 100.0 * 1.01_f64.powf(i as f64)).collect();
        assert!((daily_return_lookback(&closes_63, 63) - (1.01_f64.powi(63) - 1.0)).abs() < 1e-9);
        assert_eq!(daily_return_lookback(&closes_63, 126), 0.0);
        assert_eq!(daily_return_lookback(&closes_63, 0), 0.0);
    }

    // ─────────────────── Spec §5.3: an toàn vận hành 24/7 — hàm THUẦN ───────────────────

    /// Ngưỡng gas mặc định đúng 0.02 SOL = 20,000,000 lamports; đúng bằng ngưỡng vẫn là đủ.
    #[test]
    fn sol_gas_balance_classification_and_env_threshold() {
        let min = min_sol_gas_lamports(|_| None);
        assert_eq!(min, 20_000_000, "mặc định 0.02 SOL");
        assert_eq!(DEFAULT_MIN_SOL_GAS_BALANCE, 0.02);
        assert_eq!(classify_sol_gas_balance(Some(min), min), GasBalanceCheck::Ok);
        assert_eq!(classify_sol_gas_balance(Some(min - 1), min), GasBalanceCheck::Low { lamports: min - 1 });
        assert_eq!(classify_sol_gas_balance(Some(0), min), GasBalanceCheck::Low { lamports: 0 });
        assert_eq!(classify_sol_gas_balance(None, min), GasBalanceCheck::Unknown);
        assert_eq!(classify_sol_gas_balance(Some(1), 0), GasBalanceCheck::Ok);
        // Env override hợp lệ; giá trị lạ/≤ 0 ⇒ về mặc định (không tắt được cổng bằng env hỏng).
        assert_eq!(min_sol_gas_lamports(|_| Some("0.1".to_string())), 100_000_000);
        assert_eq!(min_sol_gas_lamports(|_| Some(" 0.05 ".to_string())), 50_000_000);
        for bad in ["", "abc", "0", "-1", "NaN", "inf"] {
            assert_eq!(min_sol_gas_lamports(|_| Some(bad.to_string())), 20_000_000, "{bad:?}");
        }
    }

    /// Chính sách leo thang của worker: bậc thang cố định 50 → 100 → 200, nghỉ 3 giây; env chỉ đổi được
    /// khoảng nghỉ (và bị chặn trên 60 giây).
    #[test]
    fn worker_protective_exit_escalation_policy_defaults_and_env() {
        let d = protective_exit_escalation_policy(|_| None);
        assert_eq!(d.steps_bps, [50.0, 100.0, 200.0]);
        assert_eq!(d.interval, Duration::from_secs(3));
        assert_eq!(d.ladder(50.0), [50.0, 100.0, 200.0]);
        assert_eq!(protective_exit_escalation_policy(|_| Some("0".to_string())).interval, Duration::ZERO);
        assert_eq!(
            protective_exit_escalation_policy(|_| Some("999999999".to_string())).interval,
            Duration::from_secs(60),
            "không cho env kéo dài quá 60 giây"
        );
        assert_eq!(protective_exit_escalation_policy(|_| Some("abc".to_string())).interval, Duration::from_secs(3));
    }

    /// `alertCodes` của paper-summary: mã lấy từ `code` của `V4_BUY_REJECTED`, sự kiện cảnh báo dùng
    /// chính tên sự kiện; payload hỏng không làm panic.
    #[test]
    fn alert_codes_are_counted_from_rejection_events() {
        let rows = vec![
            ("V4_BUY_REJECTED".to_string(), r#"{"code":"LOW_GAS_BALANCE"}"#.to_string()),
            ("V4_BUY_REJECTED".to_string(), r#"{"code":"STALE_DATA","pair":"ETH-USDT"}"#.to_string()),
            ("V4_BUY_REJECTED".to_string(), r#"{"code":"LOW_POOL_LIQUIDITY"}"#.to_string()),
            ("V4_BUY_REJECTED".to_string(), r#"{"code":"STALE_DATA"}"#.to_string()),
            ("V4_BUY_REJECTED".to_string(), r#"{"code":"STALE_DATA"}"#.to_string()),
            ("LOW_GAS_BALANCE".to_string(), r#"{"solBalance":0.01}"#.to_string()),
            ("V4_EXIT_RETRY".to_string(), r#"{"attempt":1}"#.to_string()),
            ("V4_EXIT_RETRY".to_string(), "not-json".to_string()),
            ("V4_BUY_REJECTED".to_string(), r#"{"code":"   "}"#.to_string()),
        ];
        let codes = alert_codes_from_events(&rows);
        assert_eq!(codes.get("LOW_GAS_BALANCE"), Some(&2));
        assert_eq!(codes.get("STALE_DATA"), Some(&3));
        assert_eq!(codes.get("LOW_POOL_LIQUIDITY"), Some(&1));
        assert_eq!(codes.get("V4_EXIT_RETRY"), Some(&2));
        assert_eq!(codes.get("V4_BUY_REJECTED"), Some(&1), "code rỗng ⇒ dùng tên sự kiện");
        assert_eq!(codes.len(), 5);
        assert!(alert_codes_from_events(&[]).is_empty());
    }

    /// Giới hạn RAM live (spec §5.1): warm-up 505 nến phải vừa trong trần intraday 600.
    #[test]
    fn live_ram_caps_are_consistent_with_warmup() {
        assert_eq!(LIVE_INTRADAY_MAX_BARS, 600);
        assert_eq!(LIVE_ROTATION_MAX_DAILY_BARS, 200);
        assert!(V4_WARMUP_BARS + 20 <= LIVE_INTRADAY_MAX_BARS);
        assert_eq!((V4_WARMUP_BARS + 20).min(LIVE_INTRADAY_MAX_BARS), V4_WARMUP_BARS + 20);
    }

    // ─────────────────── Spec §5.3: tích hợp trong worker ───────────────────

    /// LCG có seed — random walk all định (dùng để dựng nến cho test).
    struct SeededRng(u64);
    impl SeededRng {
        fn unit(&mut self) -> f64 {
            self.0 = self
                .0
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            ((self.0 >> 11) as f64) / ((1u64 << 53) as f64)
        }
        fn normal(&mut self) -> f64 {
            let u = self.unit().max(1e-12);
            let v = self.unit();
            (-2.0 * u.ln()).sqrt() * (std::f64::consts::TAU * v).cos()
        }
    }

    /// `(open, high, low, close, volume)` của một random walk all định (seed) — tham số được chọn để
    /// chiến lược V4 mặc định ra `TREND_PULLBACK_ENTRY` ở nến cuối (nến cuối luôn xanh).
    fn random_walk_ohlcv(seed: u64, p0: f64, n: usize) -> Vec<(f64, f64, f64, f64, f64)> {
        let (drift, sigma, last_green) = (0.0003_f64, 0.0025_f64, 0.001_f64);
        let mut rng = SeededRng(seed.wrapping_mul(2_688_576_529).wrapping_add(7));
        let mut px = p0;
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let open = px;
            let is_last = i + 1 == n;
            let close = if is_last {
                open * (1.0 + last_green)
            } else {
                open * (1.0 + drift + sigma * rng.normal())
            };
            let high = open.max(close) * (1.0 + sigma * 0.5 * rng.unit());
            let low = open.min(close) * (1.0 - sigma * 0.5 * rng.unit());
            let volume = if is_last {
                3_200.0
            } else {
                1_200.0 + 600.0 * rng.unit()
            };
            out.push((open, high, low, close, volume));
            px = close;
        }
        out
    }

    /// Gắn mốc thời gian thật cho chuỗi OHLCV: nến cuối là nến 1H đã ĐÓNG gần nhất, PHA 4H được ghim
    /// (`(last_idx + 1) % 4 == 0`) để EMA 4H không phụ thuộc giờ chạy test. `age_ms` > 0 dồn cả chuỗi
    /// về quá khứ (mô phỏng feed của một mã bị ngưng cập nhật).
    fn timed_series(ohlcv: &[(f64, f64, f64, f64, f64)], age_ms: i64) -> MockBarSeries {
        let hour = 3_600_000_i64;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let hour_now = now_ms.div_euclid(hour);
        let mut last_hour = hour_now - 1;
        while (last_hour + 1).rem_euclid(4) != 0 {
            last_hour -= 1;
        }
        ohlcv
            .iter()
            .enumerate()
            .map(|(i, (o, h, l, c, _v))| {
                let ts = (last_hour - (ohlcv.len() - 1 - i) as i64) * hour - age_ms;
                (ts, *o, *h, *l, *c)
            })
            .collect()
    }

    fn list_events(conn: &Connection) -> Vec<(String, Value)> {
        let mut stmt = conn
            .prepare("SELECT event, payload FROM events ORDER BY id")
            .unwrap();
        let rows = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .unwrap();
        rows.filter_map(Result::ok)
            .map(|(event, payload)| {
                let v = serde_json::from_str::<Value>(&payload).unwrap_or(Value::Null);
                (event, v)
            })
            .collect()
    }

    fn stop_mock(mock_url: &str, handle: std::thread::JoinHandle<()>, dir: &Path) {
        if let Ok(mut s) = std::net::TcpStream::connect(mock_url.trim_start_matches("http://")) {
            let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
        }
        handle.join().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Feed của mã quá hạn (Crypto > 36h) ⇒ KHÔNG mua mới mã đó: tick trả `Evaluated` bình thường (không
    /// `Err`, không làm đổ vòng lặp), ghi `V4_BUY_REJECTED/STALE_DATA`, vị thế vẫn `None`. Cùng chuỗi nến
    /// còn TƯƠI thì cổng này không chạm.
    #[test]
    fn stale_feed_blocks_new_buy_without_crashing_the_tick() {
        fn run(age_ms: i64, tag: &str) -> (V4TickOutcome, V4PairWorkerState, Vec<(String, Value)>) {
            let dir = std::env::temp_dir().join(format!("ath-v4-stale-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("data")).unwrap();
            let (mock_url, ctrl, handle) = spawn_v4_mock_feeds();
            let series = timed_series(&random_walk_ohlcv(91, 2000.0, 520), age_ms);
            ctrl.lock()
                .unwrap()
                .candles_by_pair
                .insert("ETH-USDT".to_string(), series);
            let state = build_v4_test_state(&dir, &mock_url, &[("NETWORK", "arbitrum")]);
            let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
            let (outcome, alert) =
                run_v4_worker_tick_with_exec::<HttpSolanaTransport>(&state, None, &mut ctx).unwrap();
            let conn = db::open_file(&state.db_path()).unwrap();
            let ps = db::load_pair_state(&conn, "arbitrum", "ETH-USDT").unwrap();
            let events = list_events(&conn);
            stop_mock(&mock_url, handle, &dir);
            assert!(alert.is_none());
            (outcome, ps, events)
        }

        // Mã stale 40h: nến đã đóng cuối cùng cũ hơn ngưỡng 36h của Crypto.
        let (outcome, ps, events) = run(40 * 3_600_000, "old");
        assert!(
            matches!(outcome, V4TickOutcome::Evaluated { filled: false, .. }),
            "tick phải kết thúc bình thường, không Err: {outcome:?}"
        );
        assert_eq!(ps.last_action, "STALE_DATA", "mã stale bị chặn đúng ở cổng stale");
        assert!(ps.position.is_none(), "mã stale không được mở vị thế");
        let stale_rejects: Vec<_> = events
            .iter()
            .filter(|(e, p)| e == "V4_BUY_REJECTED" && p["code"] == "STALE_DATA")
            .collect();
        assert_eq!(stale_rejects.len(), 1, "phải ghi đúng 1 event từ chối: {events:?}");
        assert_eq!(stale_rejects[0].1["detail"]["sector"], "crypto");
        assert_eq!(stale_rejects[0].1["detail"]["timeframe"], "1H");
        // Nến cuối mở cách đây 40h (đóng cách đây ~39h) — quá ngưỡng 36h của Crypto.
        let data_age_ms = stale_rejects[0].1["detail"]["dataAgeMs"].as_i64().unwrap();
        assert!(data_age_ms > crate::feeds::DAILY_STALE_CRYPTO_MS, "{data_age_ms}");

        // Điều khiển: cùng nến nhưng TƯƠI (2h) ⇒ cổng stale không chạm.
        let (outcome_fresh, ps_fresh, events_fresh) = run(2 * 3_600_000, "fresh");
        assert!(matches!(outcome_fresh, V4TickOutcome::Evaluated { .. }));
        assert_ne!(ps_fresh.last_action, "STALE_DATA");
        assert!(events_fresh
            .iter()
            .all(|(e, p)| !(e == "V4_BUY_REJECTED" && p["code"] == "STALE_DATA")));
        eprintln!("fresh control action={} reason={}", ps_fresh.last_action, ps_fresh.last_reason);
    }

    // ─────────────────── Mock Solana cho test worker (spec §5.2 leo thang + §5.3 gas) ───────────────────

    fn encode_base64_bytes(input: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b0 = u32::from(chunk[0]);
            let b1 = chunk.get(1).map_or(0, |b| u32::from(*b));
            let b2 = chunk.get(2).map_or(0, |b| u32::from(*b));
            let triple = (b0 << 16) | (b1 << 8) | b2;
            out.push(TABLE[((triple >> 18) & 0x3f) as usize] as char);
            out.push(TABLE[((triple >> 12) & 0x3f) as usize] as char);
            out.push(if chunk.len() > 1 {
                TABLE[((triple >> 6) & 0x3f) as usize] as char
            } else {
                '='
            });
            out.push(if chunk.len() > 2 {
                TABLE[(triple & 0x3f) as usize] as char
            } else {
                '='
            });
        }
        out
    }

    /// Tx v0 chưa ký hợp lệ gọi đúng program Jupiter v6 (để qua cổng anti-blind-signing).
    fn dummy_unsigned_v0_tx(fee_payer: [u8; 32], jupiter_program: &str) -> Vec<u8> {
        let jup_prog = engine::chain::solana::decode_base58(jupiter_program).unwrap();
        let mut msg = vec![0x80, 1, 0, 1, 2];
        msg.extend_from_slice(&fee_payer);
        msg.extend_from_slice(&jup_prog);
        msg.extend_from_slice(&[8u8; 32]);
        msg.push(1);
        msg.push(1);
        msg.push(1);
        msg.push(0);
        msg.push(1);
        msg.push(0x42);
        msg.push(0);
        let mut raw = Vec::new();
        raw.push(1);
        raw.extend_from_slice(&[0u8; 64]);
        raw.extend_from_slice(&msg);
        raw
    }

    #[derive(Default)]
    struct WorkerSolState {
        /// `None` = RPC `getBalance` lỗi (mô phỏng RPC hụt).
        lamports: Mutex<Option<u64>>,
        sol_usd: Mutex<f64>,
        wsol_mint: Mutex<String>,
        usdt_mint: Mutex<String>,
        usdt: Mutex<u64>,
        wsol: Mutex<u64>,
        /// Số lần `sendTransaction` đầu tiên bị revert on-chain (custom 6016 = trượt giá Jupiter).
        fail_first_sends: Mutex<usize>,
        sends: Mutex<usize>,
        last_send_failed: Mutex<bool>,
        last_out_mint: Mutex<String>,
        last_out_amount: Mutex<u64>,
        /// `slippageBps` của MỖI lần gọi quote Jupiter (để kiểm tra chuỗi leo thang).
        quote_slippage_bps: Mutex<Vec<u32>>,
    }

    #[derive(Clone, Default)]
    struct WorkerSolMock(Arc<WorkerSolState>);

    impl WorkerSolMock {
        fn new(wsol_mint: &str, usdt_mint: &str) -> Self {
            let st = WorkerSolState::default();
            *st.wsol_mint.lock().unwrap() = wsol_mint.to_string();
            *st.usdt_mint.lock().unwrap() = usdt_mint.to_string();
            *st.lamports.lock().unwrap() = Some(500_000_000);
            Self(Arc::new(st))
        }
    }

    impl SolanaTransport for WorkerSolMock {
        fn get_json(&self, url: &str) -> Result<engine::chain::solana::SolanaHttpResponse, String> {
            let st = &self.0;
            if !url.contains("/v6/quote") {
                return Ok(engine::chain::solana::SolanaHttpResponse {
                    status: 404,
                    body: "{}".to_string(),
                });
            }
            let query = |key: &str| -> Option<String> {
                url.split('?')
                    .nth(1)?
                    .split('&')
                    .find(|kv| kv.starts_with(&format!("{key}=")))
                    .and_then(|kv| kv.split_once('='))
                    .map(|(_, v)| v.to_string())
            };
            let slippage: u32 = query("slippageBps")
                .and_then(|v| v.parse().ok())
                .unwrap_or(0);
            st.quote_slippage_bps.lock().unwrap().push(slippage);
            let amount: u64 = query("amount").and_then(|v| v.parse().ok()).unwrap_or(0);
            let wsol = st.wsol_mint.lock().unwrap().clone();
            let usdt = st.usdt_mint.lock().unwrap().clone();
            let sol_usd = *st.sol_usd.lock().unwrap();
            // Phí pool 25 bps; khớp với `mid_price` của lệnh để lệch feed ≈ 25 bps (trong trần).
            let (in_mint, out_mint, out_amount) = if query("inputMint").as_deref() == Some(wsol.as_str())
            {
                (
                    wsol.clone(),
                    usdt.clone(),
                    ((amount as f64 / 1e9) * sol_usd * 1e6 * 0.9975) as u64,
                )
            } else {
                (
                    usdt.clone(),
                    wsol.clone(),
                    ((amount as f64 / 1e6) / sol_usd * 1e9 * 0.9975) as u64,
                )
            };
            *st.last_out_mint.lock().unwrap() = out_mint.clone();
            *st.last_out_amount.lock().unwrap() = out_amount;
            let threshold = out_amount * (10_000 - u64::from(slippage)) / 10_000;
            Ok(engine::chain::solana::SolanaHttpResponse {
                status: 200,
                body: json!({
                    "inputMint": in_mint,
                    "outputMint": out_mint,
                    "inAmount": amount.to_string(),
                    "outAmount": out_amount.to_string(),
                    "otherAmountThreshold": threshold.to_string(),
                    "slippageBps": slippage,
                    "priceImpactPct": "0.0002"
                })
                .to_string(),
            })
        }

        fn post_json(&self, url: &str, body: &Value) -> Result<engine::chain::solana::SolanaHttpResponse, String> {
            let st = &self.0;
            let ok = |result: Value| engine::chain::solana::SolanaHttpResponse {
                status: 200,
                body: json!({ "jsonrpc": "2.0", "id": 1, "result": result }).to_string(),
            };
            if url.contains("/v6/swap") {
                let payer = test_worker_keypair().pubkey_bytes();
                let jupiter = include_str!("../../../config/allowlist.solana.json");
                let program = engine::chain::allowlist::parse_solana_allowlist_json(jupiter)
                    .unwrap()
                    .programs
                    .jupiter_v6;
                let raw = dummy_unsigned_v0_tx(payer, &program);
                return Ok(engine::chain::solana::SolanaHttpResponse {
                    status: 200,
                    body: json!({
                        "swapTransaction": encode_base64_bytes(&raw),
                        "lastValidBlockHeight": 280_000_100u64
                    })
                    .to_string(),
                });
            }
            let method = body
                .get("method")
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let result = match method {
                "getBalance" => match *st.lamports.lock().unwrap() {
                    Some(v) => json!({ "value": v }),
                    None => return Err("mock getBalance RPC timeout".to_string()),
                },
                "getTokenAccountsByOwner" => {
                    let mint = body
                        .pointer("/params/1/mint")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .to_string();
                    let amt = if mint == *st.usdt_mint.lock().unwrap() {
                        *st.usdt.lock().unwrap()
                    } else if mint == *st.wsol_mint.lock().unwrap() {
                        *st.wsol.lock().unwrap()
                    } else {
                        0
                    };
                    json!({
                        "value": [{
                            "account": { "data": { "parsed": { "info": { "tokenAmount": { "amount": amt.to_string() } } } } }
                        }]
                    })
                }
                "simulateTransaction" => {
                    json!({ "value": { "err": null, "unitsConsumed": 180000, "logs": [] } })
                }
                "sendTransaction" => {
                    let mut sends = st.sends.lock().unwrap();
                    *sends += 1;
                    let failed = *sends <= *st.fail_first_sends.lock().unwrap();
                    *st.last_send_failed.lock().unwrap() = failed;
                    if !failed {
                        let out_mint = st.last_out_mint.lock().unwrap().clone();
                        let out_amt = *st.last_out_amount.lock().unwrap();
                        if out_mint == *st.usdt_mint.lock().unwrap() {
                            let mut b = st.usdt.lock().unwrap();
                            *b = b.saturating_add(out_amt);
                        } else {
                            let mut b = st.wsol.lock().unwrap();
                            *b = b.saturating_add(out_amt);
                        }
                    }
                    json!(engine::chain::solana::encode_base58(&[*sends as u8; 64]))
                }
                "getSignatureStatuses" => {
                    let failed = *st.last_send_failed.lock().unwrap();
                    json!({
                        "value": [{
                            "slot": 300_000_001u64,
                            "confirmations": 1,
                            "confirmationStatus": "confirmed",
                            "err": if failed {
                                json!({"InstructionError": [1, {"Custom": 6016}]})
                            } else {
                                Value::Null
                            }
                        }]
                    })
                }
                "getBlockHeight" => json!(280_000_000u64),
                _ => Value::Null,
            };
            Ok(ok(result))
        }
    }

    fn test_worker_keypair() -> SolanaKeypair {
        SolanaKeypair::from_str_secret(
            "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20",
        )
        .unwrap()
    }

    /// Dựng ngữ cảnh LIVE Solana trên mock: client, keypair, allowlist thật (shipped).
    struct WorkerSolLiveCtx {
        client: SolanaChainClient<WorkerSolMock>,
        mock: WorkerSolMock,
        allowlist: engine::chain::allowlist::SolanaAllowlist,
        keypair: SolanaKeypair,
    }

    fn worker_sol_live_ctx(sol_usd: f64) -> WorkerSolLiveCtx {
        let allowlist = engine::chain::allowlist::parse_solana_allowlist_json(include_str!(
            "../../../config/allowlist.solana.json"
        ))
        .unwrap();
        let wsol = allowlist.find_token_by_key("WSOL").unwrap().mint.clone();
        let usdt = allowlist.find_token_by_key("USDT").unwrap().mint.clone();
        let mock = WorkerSolMock::new(&wsol, &usdt);
        *mock.0.sol_usd.lock().unwrap() = sol_usd;
        let client = SolanaChainClient::new(
            vec![engine::chain::solana::SolanaRpcEndpoint {
                label: "mock".to_string(),
                url: "https://mock-solana-rpc.local".to_string(),
            }],
            mock.clone(),
        )
        .unwrap();
        WorkerSolLiveCtx {
            client,
            mock,
            allowlist,
            keypair: test_worker_keypair(),
        }
    }

    fn worker_sol_live_context<'a>(
        live: &'a WorkerSolLiveCtx,
        sol_usd: f64,
    ) -> ExecutionContext<'a, WorkerSolMock> {
        ExecutionContext {
            arb: None,
            sol: Some(SolanaLiveContext {
                client: &live.client,
                transport: &live.mock,
                keypair: &live.keypair,
                allowlist: &live.allowlist,
                jupiter_base_url: "https://mock-jup.local".to_string(),
                jito_enabled: false,
                jito_url: None,
                jito_tip_lamports: None,
                cu_price_micro_lamports: Some(10_000),
                sol_usd,
                receipt_poll_attempts: 1,
                receipt_poll_interval: Duration::from_millis(0),
            }),
        }
    }

    /// Spec §5.3: số dư SOL trả phí < 0.02 SOL ⇒ chặn mở vị thế mới (`LOW_GAS_BALANCE`), phát event +
    /// alert Telegram, tick vẫn kết thúc bình thường. Đủ gas (hoặc đọc không được) ⇒ cổng này không chặn.
    #[test]
    fn low_sol_gas_balance_blocks_new_buy_and_raises_alert() {
        struct RunOut {
            outcome: V4TickOutcome,
            alert: Option<String>,
            ps: V4PairWorkerState,
            events: Vec<(String, Value)>,
            summary: Value,
        }
        fn run(lamports: Option<u64>, tag: &str) -> RunOut {
            let dir = std::env::temp_dir().join(format!("ath-v4-gas-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("data")).unwrap();
            let (mock_url, ctrl, handle) = spawn_v4_mock_feeds();
            let ohlcv = random_walk_ohlcv(91, 150.0, 520);
            let last_close = ohlcv.last().unwrap().3;
            let series = timed_series(&ohlcv, 2 * 3_600_000);
            ctrl.lock().unwrap().candles_by_pair.insert("SOL-USDT".to_string(), series);
            let state = build_v4_test_state(
                &dir,
                &mock_url,
                &[
                    ("NETWORK", "solana"),
                    ("MODE", "LIVE"),
                    ("LIVE_CONFIRM", "CONFIRM_LIVE"),
                ],
            );
            let live = worker_sol_live_ctx(last_close);
            *live.mock.0.lamports.lock().unwrap() = lamports;
            let mut ctx = worker_sol_live_context(&live, last_close);
            let (outcome, alert) = run_v4_worker_tick_with_exec_for(
                &state,
                Some(&live.client),
                &mut ctx,
                Some("SOL-USDT"),
            )
            .unwrap();
            let conn = db::open_file(&state.db_path()).unwrap();
            let ps = db::load_pair_state(&conn, "solana", "SOL-USDT").unwrap();
            let events = list_events(&conn);
            let summary: Value = serde_json::from_str(
                &std::fs::read_to_string(state.report_path()).unwrap(),
            )
            .unwrap();
            stop_mock(&mock_url, handle, &dir);
            RunOut {
                outcome,
                alert,
                ps,
                events,
                summary,
            }
        }

        // 0.01 SOL < 0.02 SOL ⇒ chặn + cảnh báo.
        let low = run(Some(10_000_000), "low");
        assert!(
            matches!(low.outcome, V4TickOutcome::Evaluated { filled: false, .. }),
            "tick không được Err: {:?}",
            low.outcome
        );
        assert_eq!(low.ps.last_action, "LOW_GAS_BALANCE");
        assert!(low.ps.position.is_none(), "không được mở vị thế mới khi thiếu gas");
        assert_eq!(
            low.events.iter().filter(|(e, _)| e == "LOW_GAS_BALANCE").count(),
            1
        );
        let reject = low
            .events
            .iter()
            .find(|(e, p)| e == "V4_BUY_REJECTED" && p["code"] == "LOW_GAS_BALANCE")
            .expect("phải có event từ chối mua LOW_GAS_BALANCE");
        assert!((reject.1["detail"]["solBalance"].as_f64().unwrap() - 0.01).abs() < 1e-9);
        assert!((reject.1["detail"]["minSol"].as_f64().unwrap() - 0.02).abs() < 1e-9);
        let alert = low.alert.expect("phải có alert Telegram");
        assert!(alert.contains("LOW_GAS_BALANCE"), "{alert}");
        // Dashboard (`/api/alerts` đọc paper-summary) thấy mã cảnh báo.
        assert!(low.summary["alerts"].as_i64().unwrap() >= 2, "{}", low.summary["alerts"]);
        assert!(low.summary["alertCodes"]["LOW_GAS_BALANCE"].as_i64().unwrap() >= 1);

        // Điều khiển: đủ gas (đúng ngưỡng 0.02 SOL) ⇒ cổng gas không chặn (lệnh đi tiếp tới tầng thực thi).
        let ok = run(Some(20_000_000), "ok");
        assert!(matches!(ok.outcome, V4TickOutcome::Evaluated { .. }));
        assert_ne!(ok.ps.last_action, "LOW_GAS_BALANCE");
        assert!(ok.events.iter().all(|(e, _)| e != "LOW_GAS_BALANCE"));
        assert!(ok.alert.as_deref().is_none_or(|a| !a.contains("LOW_GAS_BALANCE")));
        assert!(ok.summary["alertCodes"]["LOW_GAS_BALANCE"].is_null());
        eprintln!("gas-ok control action={} reason={}", ok.ps.last_action, ok.ps.last_reason);

        // Điều khiển: RPC `getBalance` lỗi ⇒ không kết luận (tầng thực thi tự chặn fail-closed).
        let unknown = run(None, "rpc-err");
        assert!(matches!(unknown.outcome, V4TickOutcome::Evaluated { .. }));
        assert_ne!(unknown.ps.last_action, "LOW_GAS_BALANCE");
        assert!(unknown.events.iter().all(|(e, _)| e != "LOW_GAS_BALANCE"));
    }

    /// Spec §5.2 (tích hợp worker): lệnh thoát PHÒNG VỆ trên Solana bị revert on-chain do trượt giá ⇒
    /// worker tự leo thang 50 → 100 → 200 bps (3 lần thử), lần 3 khớp; mỗi lần leo thang ghi `V4_EXIT_RETRY`.
    #[test]
    fn worker_escalates_protective_exit_slippage_50_100_200_on_solana() {
        struct RunOut {
            outcome: V4TickOutcome,
            alert: Option<String>,
            ps: V4PairWorkerState,
            events: Vec<(String, Value)>,
            quotes: Vec<u32>,
            sends: usize,
        }
        fn run(fail_first_sends: usize, tag: &str) -> RunOut {
            let dir = std::env::temp_dir().join(format!("ath-v4-esc-{tag}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("data")).unwrap();
            let (mock_url, ctrl, handle) = spawn_v4_mock_feeds();
            let ohlcv = random_walk_ohlcv(91, 150.0, 520);
            let last = ohlcv.last().unwrap();
            let series = timed_series(&ohlcv, 2 * 3_600_000);
            ctrl.lock().unwrap().candles_by_pair.insert("SOL-USDT".to_string(), series);
            // Nhịp 0ms cho test (mặc định 3 giây — đã kiểm ở test policy).
            let state = build_v4_test_state(
                &dir,
                &mock_url,
                &[
                    ("NETWORK", "solana"),
                    ("MODE", "LIVE"),
                    ("LIVE_CONFIRM", "CONFIRM_LIVE"),
                    ("PROTECTIVE_EXIT_RETRY_INTERVAL_MS", "0"),
                ],
            );
            let live = worker_sol_live_ctx(last.3);
            *live.mock.0.fail_first_sends.lock().unwrap() = fail_first_sends;
            // Vị thế đang mở: hard stop nằm TRÊN low của nến cuối ⇒ nến cuối kích hoạt HARD_STOP_LOSS
            // (PROTECTIVE_EXIT).
            let entry_price = last.2 * 1.10;
            let hard_sl_bps = 255.0;
            let base_qty = 0.5;
            let mut ps = V4PairWorkerState::default();
            ps.position = Some(engine::v4_strategy::V4PositionState {
                entry_price,
                peak_price: entry_price,
                hard_sl_bps,
                hard_sl_price: entry_price * (1.0 - hard_sl_bps / 10_000.0),
                chandelier_stop_price: None,
                tp_price: None,
                notional_usd: entry_price * base_qty,
                is_range_mr: false,
                entry_regime: engine::v4_regime::V4Regime::TrendUp,
                hold_bars: 0,
            });
            ps.base_qty = base_qty;
            {
                let conn = db::open_file(&state.db_path()).unwrap();
                db::migrate(&conn).unwrap();
                db::save_pair_state(&conn, "solana", "SOL-USDT", &ps, 1_000).unwrap();
            }
            let mut ctx = worker_sol_live_context(&live, last.3);
            let (outcome, alert) = run_v4_worker_tick_with_exec_for(
                &state,
                Some(&live.client),
                &mut ctx,
                Some("SOL-USDT"),
            )
            .unwrap();
            let conn = db::open_file(&state.db_path()).unwrap();
            let ps_after = db::load_pair_state(&conn, "solana", "SOL-USDT").unwrap();
            let events = list_events(&conn);
            let quotes = live.mock.0.quote_slippage_bps.lock().unwrap().clone();
            let sends = *live.mock.0.sends.lock().unwrap();
            stop_mock(&mock_url, handle, &dir);
            RunOut {
                outcome,
                alert,
                ps: ps_after,
                events,
                quotes,
                sends,
            }
        }

        // (1) Hai lần đầu revert do trượt giá, lần 3 (200 bps) khớp ⇒ đã thoát về USDC.
        let fills = run(2, "third-fills");
        assert!(
            matches!(fills.outcome, V4TickOutcome::Evaluated { filled: true, .. }),
            "lần thử thứ 3 phải khớp: {:?}",
            fills.outcome
        );
        assert_eq!(
            fills.quotes,
            vec![50, 100, 200],
            "Jupiter quote phải nhận đúng chuỗi leo thang"
        );
        assert_eq!(fills.sends, 3, "tối đa 3 lần thử");
        assert!(fills.ps.position.is_none(), "đã thoát khỏi vị thế");
        assert_eq!(fills.ps.base_qty, 0.0);
        assert!(
            fills.events.iter().any(|(e, _)| e == "V4_EXIT"),
            "phải ghi lệnh thoát: {:?}",
            fills.events
        );
        let retries: Vec<&Value> = fills
            .events
            .iter()
            .filter(|(e, _)| e == "V4_EXIT_RETRY")
            .map(|(_, p)| p)
            .collect();
        assert_eq!(
            retries.len(),
            2,
            "2 lần leo thang ⇒ 2 event V4_EXIT_RETRY: {:?}",
            fills.events
        );
        assert_eq!(retries[0]["attempt"], 1);
        assert_eq!(retries[0]["slippageBps"], 100.0);
        assert_eq!(retries[0]["previousCode"], "SOLANA_TX_FAILED");
        assert_eq!(retries[1]["attempt"], 2);
        assert_eq!(retries[1]["slippageBps"], 200.0);
        assert!(
            fills.alert.as_deref().is_none_or(|a| !a.contains("CHƯA KHỚP")),
            "đã khớp thì không báo 'chưa khớp': {:?}",
            fills.alert
        );

        // (2) Revert cả 3 lần ⇒ DỪNG ở 200 bps (không vượt trần, không lặp vô hạn), giữ vị thế + báo động.
        let fails = run(5, "all-fail");
        assert!(matches!(fails.outcome, V4TickOutcome::Evaluated { filled: false, .. }));
        assert_eq!(fails.quotes, vec![50, 100, 200]);
        assert_eq!(fails.sends, 3);
        assert!(
            fails.ps.position.is_some(),
            "thất bại hoàn toàn ⇒ vị thế vẫn MỞ để thử lại ở nến kế tiếp"
        );
        assert!(fails.events.iter().all(|(e, _)| e != "V4_EXIT"));
        assert_eq!(
            fails.events.iter().filter(|(e, _)| e == "V4_EXIT_RETRY").count(),
            2
        );
        let alert = fails.alert.expect("thất bại sau 3 lần phải có alert");
        assert!(alert.contains("PROTECTIVE_EXIT CHƯA KHỚP") && alert.contains("200"), "{alert}");
    }
}
