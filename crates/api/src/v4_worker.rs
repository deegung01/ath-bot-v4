//! Autonomous V4 24/7 Worker (Unified Paper / DryRun / Live Arbitrum & Solana).
//!
//! Mô hình V3 cũ đã bị gỡ (Phase 4); worker luôn chạy V4 (`STRATEGY_VERSION=V4`):
//! - Lưu trạng thái độc lập từng `(network, pair)` vào SQLite bảng `pair_states` (không va `v3_state WHERE id=1`).
//! - Chạy `RecoveryGate` (`recover_orders_on_startup` + `persist_recovery_gate`) mỗi lượt khởi động & mỗi tick:
//!   chặn `BUY` mới với `UNKNOWN_TX_STATE` nếu còn lệnh `UNKNOWN`/`BROADCAST`/`SIGNED` chưa đối soát.
//! - Warmup nhân quả `>= 505` nến 1H từ `feeds.consensus_candles_cached` -> `V4Strategy::restore_account_state` -> `step_bar`.
//! - Chỉ gọi `confirm_buy` / `confirm_exit` SAU KHI `ExecutionAdapter` xác nhận fill thật (lệnh `BUY` lỗi
//!   tuyệt đối không làm lật `position = Some(...)`).
//! - Ghi nguyên tử `HEARTBEAT_FILE` mỗi tick (`serviceRunning: true`) và `paper-summary.json` (tối đa 100 dòng).

use std::collections::BTreeMap;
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
    persist_recovery_gate, recover_orders_on_startup, OrderChainReader, OrderChainStatus,
    OrderRecoveryReport, RecoveryCompliance, RecoveryKind, CODE_RECOVERY_BLOCKED,
};
use engine::v4_basket::AssetSector;
use engine::v4_features::{CandleBar, V4_WARMUP_BARS};
use engine::v4_portfolio::{PairSnapshot, PortfolioConfig};
use engine::v4_rotation::{
    align_daily_series, compute_indicators, indicator_at_day, utc_day_index, AlignedDailyMatrix,
    RotationSeries, DAY_MS,
};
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

/// Khóa Solana: ưu tiên `SOLANA_PRIVATE_KEY`, fallback `PRIVATE_KEY` (legacy/hot-switch mạng).
/// Việc kiểm tra ví vẫn fail-closed qua `assert_matches_wallet` ở caller.
fn solana_keypair_from_state(state: &AppState) -> Option<SolanaKeypair> {
    env_or_process(state, "SOLANA_PRIVATE_KEY")
        .or_else(|| env_or_process(state, "PRIVATE_KEY"))
        .and_then(|raw| SolanaKeypair::from_str_secret(&raw).ok())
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

/// Khởi động vòng chạy nền V4.
///
/// Luồng mặc định của V4 là **V4.2 Daily Rotation** (`run_v4_rotation_tick`) — cùng lõi tính toán với
/// backtest (`engine::v4_rotation` + `engine::v4_portfolio`). Nhánh intraday 1H cũ chỉ còn chạy khi
/// bật tường minh `V4_INTRADAY_LEGACY=1` (tương thích ngược, không còn là mặc định).
pub fn spawn_strategy_worker(state: AppState) {
    tokio::spawn(async move {
        let mut startup_reconciliation_done = false;
        loop {
            if intraday_legacy_enabled(&state) {
                let active_pair = state.runtime_v3.read().await.trading_pair.clone();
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
            } else {
                // Startup Reconciliation chạy đúng MỘT lần khi worker khởi động (PAPER/DRY_RUN bỏ qua an toàn).
                if !startup_reconciliation_done {
                    startup_reconciliation_done = true;
                    match run_startup_reconciliation_once(&state).await {
                        Ok(report) => {
                            if report.checked_pairs > 0 || report.skipped_reason.is_none() {
                                tracing::info!(
                                    checked = report.checked_pairs,
                                    synced = report.synced_pairs,
                                    events = report.events_recorded,
                                    "v4_worker: startup reconciliation completed"
                                );
                            } else if let Some(reason) = report.skipped_reason {
                                tracing::info!(reason = %reason, "v4_worker: startup reconciliation skipped safely");
                            }
                        }
                        Err(err) => tracing::warn!(error = %err, "v4_worker: startup reconciliation failed (will continue safely)"),
                    }
                }
                if let Err(err) = run_v4_rotation_tick(&state).await {
                    tracing::warn!(error = %err, "v4_rotation_worker tick failed (will retry)");
                }
            }
            let interval_s = worker_interval_secs(&state);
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
            "SELECT COUNT(*) FROM events WHERE event IN ('V4_EXIT', 'V4_BUY_REJECTED', 'RECOVERY_GATE', 'LOW_GAS_BALANCE', 'V4_EXIT_RETRY', 'RECONCILE_DRIFT_DETECTED') AND id > ?1",
            rusqlite::params![reset_event_id],
            |r| r.get(0),
        )
        .unwrap_or(0);

    // Mã cảnh báo cho dashboard (`/api/alerts` → `codes`): trước đây luôn là `{}` ⇒ `LOW_GAS_BALANCE`,
    // `LOW_POOL_LIQUIDITY`, `STALE_DATA`… bị từ chối mà dashboard không thấy mã nào.
    let alert_codes: std::collections::BTreeMap<String, i64> = conn
        .prepare(
            "SELECT event, payload FROM events \
             WHERE id > ?1 AND event IN ('V4_BUY_REJECTED', 'LOW_GAS_BALANCE', 'V4_EXIT_RETRY', 'RECONCILE_DRIFT_DETECTED') \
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
pub fn run_v4_recovery_gate(
    conn: &Connection,
    chain_reader: &dyn OrderChainReader,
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

/// Reader recovery production: chuyển tiếp `inspect_order` sang `V4OrderChainReader` và đồng bộ
/// `pair_states` từ on-chain khi một order vừa `Confirmed` (trước khi mở `entry_allowed`/chuyển
/// `Confirmed → Reconciled`).
struct V4RecoveryChainReader<'a, 'b, T: SolanaTransport> {
    inner: &'a V4OrderChainReader<'b, T>,
    state: &'a AppState,
    sol_client: Option<&'a SolanaChainClient<T>>,
    wallet: Option<String>,
}

impl<'a, 'b, T: SolanaTransport> OrderChainReader for V4RecoveryChainReader<'a, 'b, T> {
    fn inspect_order(&self, order: &db::OrderRow) -> OrderChainStatus {
        self.inner.inspect_order(order)
    }

    fn reconcile_confirmed_order(
        &self,
        conn: &Connection,
        order: &db::OrderRow,
        now_ms: i64,
    ) -> Result<(), String> {
        sync_confirmed_order_pair_state(
            self.state,
            conn,
            order,
            self.sol_client,
            self.wallet.as_deref(),
            now_ms,
        )
    }
}

fn sync_confirmed_order_pair_state<T: SolanaTransport>(
    state: &AppState,
    conn: &Connection,
    order: &db::OrderRow,
    sol_client: Option<&SolanaChainClient<T>>,
    wallet: Option<&str>,
    now_ms: i64,
) -> Result<(), String> {
    let network = Network::parse(Some(order.network.as_str()), None);
    let canonical = crate::feeds::normalize_trading_pair(&order.pair).0.to_string();
    let token_key = chain_token_key_for_pair(network, &canonical)
        .ok_or_else(|| format!("NO_ONCHAIN_TOKEN_FOR_PAIR: {canonical}"))?;
    let wallet_raw = wallet
        .map(str::trim)
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .or_else(|| env_or_process(state, "WALLET_ADDRESS"));
    let onchain = match network {
        Network::Solana => {
            let client = sol_client.ok_or_else(|| "SOLANA_CLIENT_UNAVAILABLE".to_string())?;
            let allowlist = state
                .solana_allowlist
                .as_deref()
                .ok_or_else(|| "SOLANA_ALLOWLIST_UNAVAILABLE".to_string())?;
            let owner = wallet_raw.ok_or_else(|| "SOLANA_WALLET_UNAVAILABLE".to_string())?;
            if engine::chain::solana::validate_solana_address(&owner).is_err() {
                return Err("SOLANA_WALLET_INVALID".to_string());
            }
            let reader = SolanaSplBalanceReader {
                client,
                owner,
                allowlist,
            };
            reader.token_balance_units(token_key)?
        }
        Network::Arbitrum => {
            let allowlist = state
                .arbitrum_allowlist
                .as_deref()
                .ok_or_else(|| "ARBITRUM_ALLOWLIST_UNAVAILABLE".to_string())?;
            let holder = wallet_raw
                .ok_or_else(|| "ARBITRUM_WALLET_UNAVAILABLE".to_string())?
                .parse::<Address>()
                .map_err(|_| "ARBITRUM_WALLET_INVALID".to_string())?;
            let reader = ArbitrumErc20BalanceReader {
                reader: state.reader.as_ref(),
                holder,
                allowlist,
            };
            reader.token_balance_units(token_key)?
        }
    };
    if !onchain.is_finite() || onchain < 0.0 {
        return Err("INVALID_ONCHAIN_BALANCE".to_string());
    }
    // Giá tham chiếu: ưu tiên giá khớp thật của order (amount_in/amount_out + decimals), rồi
    // consensus mid, rồi cache nến. Không có giá hợp lệ mà on-chain vẫn còn token ⇒ lỗi để order giữ
    // CONFIRMED và entry_allowed=false thay vì ghi pair_state entry_price/notional = 0.
    let ref_price = order_fill_reference_price(state, network, order, token_key)
        .or_else(|| {
            state
                .feeds
                .pair_consensus_mid(
                    &canonical,
                    state.max_feed_deviation_bps(100.0),
                    now_ms,
                )
                .price
                .filter(|p| p.is_finite() && *p > 0.0)
        })
        .or_else(|| latest_cached_price_for_pair(conn, network, &canonical));
    if onchain > 1e-9 && ref_price.is_none() {
        return Err(format!(
            "NO_REFERENCE_PRICE_FOR_CONFIRMED_ORDER: {} ({canonical})",
            order.id
        ));
    }
    apply_onchain_qty_to_pair_state(
        conn,
        network,
        &canonical,
        onchain,
        ref_price,
        &format!("RECOVERY_CONFIRMED_SYNC {}", order.id),
        now_ms,
    )?;
    Ok(())
}

/// Giá USD/base token suy từ chính order đã khớp (`amount_in`, `amount_out`, decimals allowlist).
fn order_fill_reference_price(
    state: &AppState,
    network: Network,
    order: &db::OrderRow,
    token_key: &str,
) -> Option<f64> {
    let (base_decimals, quote_decimals) = match network {
        Network::Solana => {
            let al = state.solana_allowlist.as_deref()?;
            let base = al.find_token_by_key(token_key)?;
            let quote = al.find_token_by_key("USDT")?;
            (base.decimals, quote.decimals)
        }
        Network::Arbitrum => {
            let al = state.arbitrum_allowlist.as_deref()?;
            let base = engine::chain::TokenSpec::find_by_key(&al.tokens, token_key)?;
            let quote = engine::chain::TokenSpec::find_by_key(&al.tokens, "USDT0")
                .or_else(|| engine::chain::TokenSpec::find_by_key(&al.tokens, "USDT"))?;
            (base.decimals, quote.decimals)
        }
    };
    let amount_in = order.amount_in.trim().parse::<f64>().ok()?;
    let amount_out = order.amount_out.as_deref()?.trim().parse::<f64>().ok()?;
    if !amount_in.is_finite() || !amount_out.is_finite() || amount_in <= 0.0 || amount_out <= 0.0 {
        return None;
    }
    let (base_raw, quote_raw) = match order.side.trim().to_ascii_uppercase().as_str() {
        "BUY" => (amount_out, amount_in),
        "SELL" | "EXIT" => (amount_in, amount_out),
        _ => return None,
    };
    let base_units = base_raw / 10f64.powi(i32::from(base_decimals));
    let quote_units = quote_raw / 10f64.powi(i32::from(quote_decimals));
    if base_units <= 0.0 || quote_units <= 0.0 {
        return None;
    }
    let price = quote_units / base_units;
    (price.is_finite() && price > 0.0).then_some(price)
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

/// Test helper — tick V4 mặc định: **V4.2 Daily Rotation** (Single Source of Truth với backtest).
/// Nhánh intraday 1H legacy chỉ chạy khi bật `V4_INTRADAY_LEGACY=1`.
#[cfg(test)]
pub async fn run_v4_worker_tick(state: &AppState) -> Result<V4TickOutcome, String> {
    if intraday_legacy_enabled(state) {
        let active_pair = state.runtime_v3.read().await.trading_pair.clone();
        run_v4_worker_tick_for_pair(state, &active_pair).await
    } else {
        run_v4_rotation_tick(state).await
    }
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
                let cap_bps = state.max_feed_deviation_bps(100.0);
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
            let kp_opt = solana_keypair_from_state(state);
            let wallet_matches = match (&kp_opt, env_or_process(state, "WALLET_ADDRESS")) {
                (Some(kp), Some(w)) => kp.assert_matches_wallet(&w).is_ok(),
                _ => false,
            };
            let transport_opt = HttpSolanaTransport::new().ok();
            if let (Some(kp), Some(transport)) = (kp_opt.filter(|_| wallet_matches), transport_opt) {
                let cap_bps = state.max_feed_deviation_bps(100.0);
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
    let recovery_wallet = env_or_process(state, "WALLET_ADDRESS")
        .filter(|w| !w.trim().is_empty())
        .or_else(|| exec_ctx.sol.as_ref().map(|s| s.keypair.pubkey_base58()));
    let recovery_reader = V4RecoveryChainReader {
        inner: &chain_reader,
        state,
        sol_client,
        wallet: recovery_wallet,
    };
    let recovery = run_v4_recovery_gate(&conn, &recovery_reader, now_ms)?;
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
    let cap_bps = state.max_feed_deviation_bps(100.0);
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
    let (strat_cfg, mut sizing_cfg) = {
        let strat_cfg = if use_v42 {
            V4StrategyConfig::v4_2_trend_rider()
        } else {
            V4StrategyConfig::default()
        };
        let sizing_cfg = V4SizingConfig {
            target_vol: (rt.target_vol_pct / 100.0).clamp(0.05, 0.60),
            kelly_fraction: rt.kelly_fraction.clamp(0.05, 1.0),
            ..Default::default()
        };
        (strat_cfg, sizing_cfg)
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
    // thì BẮT BUỘC thoát về USDT (kể cả khi tín hiệu V4 1H chỉ Hold/WaitCashShield).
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
            } else if let Some(extra) = legacy_weekend_tech_deviation(
                state,
                network,
                canonical_pair,
                last_bar.close,
                now_ms,
                cap_bps,
            ) {
                Some((WEEKEND_PRICE_DEVIATION, extra))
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
                if code == WEEKEND_PRICE_DEVIATION {
                    let _ = db::insert_event(
                        &conn,
                        now_ms,
                        WEEKEND_PRICE_DEVIATION,
                        &json!({
                            "network": net_str,
                            "pair": canonical_pair,
                            "code": code,
                            "reason": reason,
                            "detail": extra,
                        })
                        .to_string(),
                    );
                }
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
                                deployable_usd: portfolio_summary.cash_usd,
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
                                // BUY chịu phí gas từ equity của cặp (nhất quán với rotation/SELL).
                                pair_state.equity_usd =
                                    (pair_state.equity_usd - outcome.gas_usd).max(0.0);
                                pair_state.peak_equity_usd =
                                    pair_state.peak_equity_usd.max(pair_state.equity_usd);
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

    // Refresh persisted shared portfolio peak after saving updated pair_state + ghi equity TỔNG
    // đúng 1 lần cuối tick (không ghi equity riêng từng cặp).
    if let Ok(summary) =
        compute_live_portfolio_summary(state, Some(&conn), net_str, canonical_pair, None)
    {
        let _ = db::record_equity(&conn, now_ms, summary.portfolio_equity_usd);
    }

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
    if let Ok(v3) = serde_json::from_str::<engine::legacy_v3::V3State>(state_json) {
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

/// Đọc close 1D đã đóng từ cache SQLite `daily_candles_cache` cho execution pair (cùng nguồn với
/// rotation worker `daily_candles_cached`): thử signal symbol đã ánh xạ (`CBBTC-USDT` → `BTC-USDT`,
/// `NVDAX-USDT` → `NVDA`), rồi symbol daily trực tiếp và raw pair. Trả `(closes, last_ts_ms)`.
fn cached_daily_closes_for_pair(
    conn: Option<&Connection>,
    network: &str,
    pair: &str,
    max_bars: usize,
) -> Option<(Vec<f64>, i64)> {
    let conn = conn?;
    let mut keys: Vec<String> = Vec::new();
    let mut push_key = |key: String| {
        let trimmed = key.trim().to_ascii_uppercase();
        if !trimmed.is_empty() && !keys.iter().any(|k| k == &trimmed) {
            keys.push(trimmed);
        }
    };
    if let Some(signal) = engine::v4_symbol_map::signal_symbol_for_exec_pair(pair, network) {
        push_key(signal.to_string());
    }
    if let Ok(daily) = crate::feeds::daily_symbol(pair) {
        push_key(daily.symbol);
    }
    push_key(pair.to_string());
    let mut best: Option<(Vec<f64>, i64)> = None;
    for key in keys {
        let Ok(rows) = db::load_daily_candles_cache(conn, &key, max_bars) else {
            continue;
        };
        let closes: Vec<f64> = rows
            .iter()
            .filter(|r| r.close.is_finite() && r.close > 0.0)
            .map(|r| r.close)
            .collect();
        if closes.is_empty() {
            continue;
        }
        let last_ts = rows.last().map(|r| r.ts).unwrap_or(0);
        if best.as_ref().is_none_or(|(current, _)| closes.len() > current.len()) {
            best = Some((closes, last_ts));
        }
    }
    best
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
    let cap_bps = state.max_feed_deviation_bps(100.0);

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
            (Some(pos), Some(mark)) if mark.is_finite() && mark > 0.0 => {
                // Giá trị thị trường nhất quán với `rotation_position_value` /
                // `expected_cash_usd_for_network`: base_qty × mark, fallback notional × mark / entry.
                let value = if ps.base_qty.is_finite() && ps.base_qty > 0.0 {
                    ps.base_qty * mark
                } else if pos.entry_price.is_finite() && pos.entry_price > 0.0 {
                    pos.notional_usd * mark / pos.entry_price
                } else {
                    pos.notional_usd
                };
                let notional = if pos.notional_usd.is_finite() && pos.notional_usd >= 0.0 {
                    pos.notional_usd
                } else {
                    0.0
                };
                let usd = value - notional;
                let pct = if notional > 0.0 {
                    (value / notional - 1.0) * 100.0
                } else if pos.entry_price.is_finite() && pos.entry_price > 0.0 {
                    (mark / pos.entry_price - 1.0) * 100.0
                } else {
                    0.0
                };
                (Some(usd), Some(pct), Some(value))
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

        let sector = engine::v4_basket::classify_asset_sector(pair);
        // Nguồn ưu tiên: daily_candles_cache (cùng nến 1D worker dùng) ⇒ ret_63d/ret_126d đúng và
        // RS V4.2 4 khung khớp plan worker. Cache 1H chỉ là fallback khi chưa có nến 1D.
        let daily_cache = cached_daily_closes_for_pair(
            conn,
            net,
            pair,
            ROTATION_LIVE_DAILY_BARS,
        );
        let r7d = daily_cache
            .as_ref()
            .map(|(closes, _)| daily_return_lookback(closes, 7))
            .unwrap_or_else(|| skip1_return_from_cached(&cached_bars, 168));
        let r14d = daily_cache
            .as_ref()
            .map(|(closes, _)| daily_return_lookback(closes, 14))
            .unwrap_or_else(|| skip1_return_from_cached(&cached_bars, 336));
        let r30d = daily_cache
            .as_ref()
            .map(|(closes, _)| daily_return_lookback(closes, 30))
            .unwrap_or_else(|| skip1_return_from_cached(&cached_bars, 720));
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
            // ngày + vol 20 ngày. Ưu tiên nến 1D trong cache SQLite (cùng nguồn worker) để
            // ret_7/14/30/63/126 khớp `engine::v4_rotation::compute_indicators`; thiếu cache 1D mới
            // suy từ nến 1H. Thiếu hết ⇒ `close_1d = ema50_1d = 0`, `is_stale = true` (fail-closed).
            let mut daily_closes = daily_cache
                .as_ref()
                .map(|(closes, _)| closes.clone())
                .unwrap_or_else(|| utc_daily_closes_from_hourly(&cached_bars));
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
            let is_stale = match daily_cache.as_ref() {
                Some((_, last_ts)) => crate::feeds::is_daily_stale(sector, *last_ts, now_ms),
                // Nến 1H đã đóng: tuổi dữ liệu tính từ lúc mở nến (thận trọng hơn 1 giờ).
                None => last_cached_bar_is_stale(sector, &cached_bars, now_ms),
            };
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
                // V4.2 4-khung: dùng đúng lookback daily close như worker/backtest.
                ret_7d: r7d,
                ret_14d: r14d,
                ret_30d: r30d,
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
    apply_target_vol_pct_to_portfolio_config(state, &mut port_cfg);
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


// ══════════════════════════════════════════════════════════════════════════════════════════════════
// V4.2 DAILY ROTATION WORKER — luồng mặc định của V4 (Single Source of Truth với backtest)
// ══════════════════════════════════════════════════════════════════════════════════════════════════

/// Bật nhánh intraday 1H legacy bằng `V4_INTRADAY_LEGACY=1`. Mặc định (không đặt) chạy V4.2 Daily
/// Rotation — cùng lõi `align_daily_series` / `compute_indicators` / `compute_rotation_plan_with_vol`.
pub const V4_INTRADAY_LEGACY_ENV: &str = "V4_INTRADAY_LEGACY";
/// Số nến 1D tối đa nạp cho mỗi signal symbol ở live rotation (đủ EMA50 + ret126, giới hạn RAM N6000).
pub const ROTATION_LIVE_DAILY_BARS: usize = LIVE_ROTATION_MAX_DAILY_BARS;
/// Khoá `runtime_config` lưu ngày UTC (day index) của lần rebalance gần nhất — idempotency khi restart.
pub const LAST_REBALANCE_DAY_INDEX_KEY: &str = "last_rebalance_day_index";
/// Khoá `runtime_config` lưu ngày lịch rebalance bị dời (rổ Tech đóng cửa) để chạy bù ngày mở kế tiếp.
pub const PENDING_REBALANCE_DAY_INDEX_KEY: &str = "pending_rebalance_day_index";
/// Override danh sách signal symbol của rotation worker (mặc định = preset `CRYPTO_TECH_CORE`).
pub const ROTATION_SYMBOLS_ENV: &str = "V4_ROTATION_SYMBOLS";
/// Override chu kỳ rebalance (ngày), mặc định 14 (V4.2).
pub const ROTATION_REBALANCE_DAYS_ENV: &str = "V4_REBALANCE_DAYS";
/// Env target volatility danh mục — phần trăm, mặc định 28 (%).
pub const TARGET_VOL_PCT_ENV: &str = "V4_TARGET_VOL_PCT";
/// Target volatility mặc định của V4.2: 28% (0.28).
pub const DEFAULT_TARGET_VOL_PCT: f64 = 28.0;
/// Sự kiện ghi khi số dư on-chain lệch > ngưỡng so với `pair_states`.
pub const RECONCILE_DRIFT_DETECTED: &str = "RECONCILE_DRIFT_DETECTED";
/// Ngưỡng lệch tương đối tối đa giữa `pair_states` và số dư on-chain (2%).
pub const RECONCILE_DRIFT_THRESHOLD: f64 = 0.02;
/// Khoá `runtime_config` lưu tổng stablecoin đọc được trên chain sau reconciliation (audit).
pub const RECONCILE_STABLE_USD_KEY: &str = "v4_reconciled_stable_usd";

/// `true` khi người dùng chủ động bật lại nhánh intraday 1H cũ (`V4_INTRADAY_LEGACY=1`).
pub fn intraday_legacy_enabled(state: &AppState) -> bool {
    env_or_process(state, V4_INTRADAY_LEGACY_ENV)
        .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "true" | "yes"))
        .unwrap_or(false)
}

fn snapshot_runtime_overrides(state: &AppState) -> crate::app::V3RuntimeOverrides {
    if let Ok(rt) = state.runtime_v3.try_read() {
        return rt.clone();
    }
    state.runtime_v3.blocking_read().clone()
}

/// Danh sách signal symbol (canonical) của rotation worker: `V4_ROTATION_SYMBOLS` nếu khai báo, ngược
/// lại lấy preset V4.2 `CRYPTO_TECH_CORE` (3 Crypto + 8 Tech). Các alias (`NVDAX-USDT`, `solana:...`)
/// được chuẩn hoá qua `engine::v4_symbol_map`.
pub fn rotation_universe_signals(state: &AppState) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(raw) = env_or_process(state, ROTATION_SYMBOLS_ENV) {
        for part in raw.split(',') {
            let trimmed = part.trim();
            if trimmed.is_empty() {
                continue;
            }
            let signal = engine::v4_symbol_map::normalize_signal_symbol(trimmed)
                .map(str::to_string)
                .unwrap_or_else(|| {
                    let upper = trimmed.to_ascii_uppercase().replace('/', "-");
                    match upper.rsplit_once(':') {
                        Some((_, tail)) => tail.to_string(),
                        None => upper,
                    }
                });
            if !signal.is_empty() && !out.iter().any(|s: &String| s.eq_ignore_ascii_case(&signal)) {
                out.push(signal);
            }
        }
        if !out.is_empty() {
            return out;
        }
    }
    let preset = engine::v4_basket::default_portfolio_preset();
    for raw in preset.pairs {
        let signal = engine::v4_symbol_map::normalize_signal_symbol(&raw)
            .map(str::to_string)
            .unwrap_or_else(|| raw.trim().to_ascii_uppercase());
        if !signal.is_empty() && !out.iter().any(|s: &String| s.eq_ignore_ascii_case(&signal)) {
            out.push(signal);
        }
    }
    out
}

/// Ngày lịch rebalance gần nhất ≤ `day_index` theo mốc `REBALANCE_ANCHOR_DAY` (Thứ 4 UTC):
/// `(utc_day_index - 6) % rebalance_days == 0`.
pub fn scheduled_rotation_rebalance_day(day_index: i64, rebalance_days: usize) -> i64 {
    let rd = rebalance_days.max(1) as i64;
    day_index - (day_index - engine::v4_rotation::REBALANCE_ANCHOR_DAY).rem_euclid(rd)
}

/// `true` nếu `day_index` đúng là ngày lịch rebalance `(day_index - 6) % rebalance_days == 0`.
pub fn rotation_is_schedule_day(day_index: i64, rebalance_days: usize) -> bool {
    let rd = rebalance_days.max(1) as i64;
    (day_index - engine::v4_rotation::REBALANCE_ANCHOR_DAY).rem_euclid(rd) == 0
}

/// Quyết định "có kỳ rebalance đang chờ" cho ngày `day_index` (chưa xét thị trường mở/đóng):
/// - Đúng ngày lịch rebalance và chưa chạy (`last < scheduled`) ⇒ chờ.
/// - Có `pending` từ ngày lịch trước đó (bị dời vì rổ Tech đóng cửa) và chưa chạy ⇒ chờ.
pub fn rotation_rebalance_candidate(
    day_index: i64,
    rebalance_days: usize,
    last_rebalance_day_index: Option<i64>,
    pending_rebalance_day_index: Option<i64>,
) -> bool {
    let sched = scheduled_rotation_rebalance_day(day_index, rebalance_days);
    let schedule_due = rotation_is_schedule_day(day_index, rebalance_days)
        && last_rebalance_day_index.is_none_or(|last| last < sched);
    let pending_due = pending_rebalance_day_index
        .is_some_and(|pending| pending <= day_index && last_rebalance_day_index.is_none_or(|last| last < pending));
    schedule_due || pending_due
}

/// Rổ có Tech thì rebalance chỉ chạy khi thị trường Mỹ mở: nếu matrix có ngày `day_index` (dữ liệu
/// nến thật) thì yêu cầu ít nhất một mã Tech có nến ngày đó; nếu chưa có nến ngày đó thì dùng lịch
/// Thứ 2–Thứ 6 (`feeds::is_us_equity_market_day`, ngày lễ được dữ liệu thiếu nến xử lý sau).
pub fn rotation_tech_market_open_for_day(
    matrix: &AlignedDailyMatrix,
    day_index: i64,
    now_ms: i64,
) -> bool {
    let has_tech = matrix.sectors.iter().any(|s| *s == AssetSector::Tech);
    if !has_tech {
        return true;
    }
    let day_ms = day_index.saturating_mul(DAY_MS);
    if let Some(pos) = matrix.days_ms.iter().position(|d| *d == day_ms) {
        return (0..matrix.symbols.len()).any(|i| {
            matrix.sectors[i] == AssetSector::Tech && matrix.is_market_open[pos][i]
        });
    }
    crate::feeds::is_us_equity_market_day(now_ms)
}

/// Daily Cash Shield: thoát nếu `close <= ema50` hoặc dữ liệu stale (Crypto > 36h / Tech > 5 ngày).
pub fn rotation_cash_shield_broken(close: f64, ema50: f64, is_stale: bool) -> bool {
    is_stale
        || !close.is_finite()
        || !ema50.is_finite()
        || close <= 0.0
        || ema50 <= 0.0
        || close <= ema50
}

/// Daily Cash Shield đầy đủ theo V4.2 backtest (`engine::v4_rotation`: `vol20 <= 0` cũng là gãy):
/// cùng điều kiện với `rotation_cash_shield_broken` cộng thêm kiểm tra `vol20` hữu hạn và > 0.
pub fn rotation_cash_shield_broken_with_vol(
    close: f64,
    ema50: f64,
    vol20: f64,
    is_stale: bool,
) -> bool {
    rotation_cash_shield_broken(close, ema50, is_stale) || !vol20.is_finite() || vol20 <= 0.0
}

/// Mã từ chối mở mới Tech khi DEX quote lệch quá ngưỡng so với `close_1d` trong lúc thị trường Mỹ đóng.
pub const WEEKEND_PRICE_DEVIATION: &str = "WEEKEND_PRICE_DEVIATION";
/// Env override ngưỡng lệch tối đa DEX quote vs `close_1d` (bps), mặc định 300 bps = 3%.
pub const MAX_DEX_REF_DEVIATION_BPS_ENV: &str = "MAX_DEX_REF_DEVIATION_BPS";
/// Ngưỡng mặc định 300 bps (3%) theo spec Phase 3.1.
pub const DEFAULT_MAX_DEX_REF_DEVIATION_BPS: f64 = 300.0;

/// Ngưỡng lệch DEX quote/reference (bps) từ env; giá trị thiếu/lạ/≤ 0 ⇒ mặc định 300 bps.
pub fn max_dex_ref_deviation_bps(state: &AppState) -> f64 {
    env_or_process(state, MAX_DEX_REF_DEVIATION_BPS_ENV)
        .and_then(|raw| raw.trim().parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(|v| v.clamp(1.0, 5_000.0))
        .unwrap_or(DEFAULT_MAX_DEX_REF_DEVIATION_BPS)
}

/// Độ lệch tuyệt đối (bps) giữa giá DEX và giá đóng cửa tham chiếu; `None` nếu giá không hợp lệ.
pub fn price_deviation_bps(dex_price: f64, reference_close: f64) -> Option<f64> {
    if !dex_price.is_finite()
        || !reference_close.is_finite()
        || dex_price <= 0.0
        || reference_close <= 0.0
    {
        return None;
    }
    Some(((dex_price - reference_close).abs() / reference_close) * 10_000.0)
}

/// Quyết định chặn mở mới Tech Solana xStock: chỉ chặn khi mạng Solana, sector Tech, thị trường Mỹ
/// đóng cửa (`!is_market_open`), có giá DEX hợp lệ và lệch > `max_deviation_bps` so với `close_1d`.
/// Trả `Some(deviation_bps)` nếu phải từ chối.
pub fn weekend_tech_open_should_reject(
    network: Network,
    sector: AssetSector,
    is_market_open: bool,
    dex_price: Option<f64>,
    reference_close: f64,
    max_deviation_bps: f64,
) -> Option<f64> {
    if !network.is_solana() || sector != AssetSector::Tech || is_market_open {
        return None;
    }
    let dex = dex_price?;
    let max_bps = if max_deviation_bps.is_finite() && max_deviation_bps > 0.0 {
        max_deviation_bps
    } else {
        DEFAULT_MAX_DEX_REF_DEVIATION_BPS
    };
    let deviation = price_deviation_bps(dex, reference_close)?;
    (deviation > max_bps).then_some(deviation)
}

/// Giá DEX quote hiện tại cho cặp Solana: ưu tiên consensus/OKX/Kraken (mock được trong test), fallback
/// DexScreener cho token xStock; `None` nếu không đọc được (không chặn oan khi thiếu dữ liệu).
fn rotation_dex_price_for_pair(
    state: &AppState,
    exec_pair: &str,
    cap_bps: f64,
    now_ms: i64,
) -> Option<f64> {
    state
        .feeds
        .pair_consensus_mid(exec_pair, cap_bps, now_ms)
        .price
        .filter(|px| px.is_finite() && *px > 0.0)
        .or_else(|| {
            state
                .feeds
                .dexscreener_snapshot_for_pair(exec_pair)
                .map(|(px, _)| px)
                .filter(|px| px.is_finite() && *px > 0.0)
        })
}

/// Hành động tỷ trọng sau khi áp dụng `min_weight_delta = 0.05` (V4.2):
/// - `target == 0` luôn `Exit` nếu đang giữ vị thế (không bị chặn bởi deadband).
/// - Điều chỉnh tỷ trọng `|target - current| <= min_weight_delta` ⇒ `Skip`.
/// - Còn lại `Buy(delta)` / `Sell(delta)` (delta > 0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RotationWeightAction {
    Skip,
    Exit,
    Buy(f64),
    Sell(f64),
}

pub fn rotation_weight_action(
    target_weight: f64,
    current_weight: f64,
    min_weight_delta: f64,
) -> RotationWeightAction {
    let target = if target_weight.is_finite() {
        target_weight.max(0.0)
    } else {
        0.0
    };
    let current = if current_weight.is_finite() {
        current_weight.max(0.0)
    } else {
        0.0
    };
    let min_delta = if min_weight_delta.is_finite() {
        min_weight_delta.max(0.0)
    } else {
        0.05
    };
    if target <= 1e-12 {
        return if current > 1e-9 {
            RotationWeightAction::Exit
        } else {
            RotationWeightAction::Skip
        };
    }
    let delta = target - current;
    if delta.abs() <= min_delta {
        RotationWeightAction::Skip
    } else if delta > 0.0 {
        RotationWeightAction::Buy(delta)
    } else {
        RotationWeightAction::Sell(-delta)
    }
}

fn rotation_position_qty(ps: &V4PairWorkerState) -> f64 {
    if ps.position.is_none() {
        return 0.0;
    }
    if ps.base_qty.is_finite() && ps.base_qty > 0.0 {
        return ps.base_qty;
    }
    match ps.position {
        Some(p) if p.entry_price.is_finite() && p.entry_price > 0.0 => {
            (p.notional_usd / p.entry_price).max(0.0)
        }
        _ => 0.0,
    }
}

fn rotation_position_value(ps: &V4PairWorkerState, price: f64) -> f64 {
    let Some(pos) = ps.position else {
        return 0.0;
    };
    if ps.base_qty.is_finite() && ps.base_qty > 0.0 && price.is_finite() && price > 0.0 {
        return ps.base_qty * price;
    }
    if pos.entry_price.is_finite() && pos.entry_price > 0.0 && price.is_finite() && price > 0.0 {
        return pos.notional_usd * price / pos.entry_price;
    }
    if pos.notional_usd.is_finite() {
        pos.notional_usd.max(0.0)
    } else {
        0.0
    }
}

fn compute_portfolio_equity_usd(
    pair_states: &BTreeMap<String, V4PairWorkerState>,
    instruments: &[RotationInstrument],
    base_capital_usd: f64,
) -> f64 {
    let mut sum_realized_pnl = 0.0_f64;
    let mut sum_unrealized_pnl = 0.0_f64;
    for (pair, ps) in pair_states {
        let init_eq = if ps.initial_equity_usd.is_finite() && ps.initial_equity_usd > 0.0 {
            ps.initial_equity_usd
        } else {
            DEFAULT_INITIAL_EQUITY_USD
        };
        if ps.equity_usd.is_finite() {
            sum_realized_pnl += ps.equity_usd - init_eq;
        }
        if let Some(pos) = ps.position {
            let close = instruments
                .iter()
                .find(|i| i.exec_pair.as_deref() == Some(pair.as_str()))
                .map(|i| i.close)
                .unwrap_or(0.0);
            if close.is_finite() && close > 0.0 && pos.entry_price.is_finite() && pos.entry_price > 0.0
            {
                let value = if ps.base_qty.is_finite() && ps.base_qty > 0.0 {
                    ps.base_qty * close
                } else {
                    pos.notional_usd * close / pos.entry_price
                };
                if value.is_finite() {
                    sum_unrealized_pnl += value - pos.notional_usd;
                }
            }
        }
    }
    let base = if base_capital_usd.is_finite() && base_capital_usd > 0.0 {
        base_capital_usd
    } else {
        DEFAULT_INITIAL_EQUITY_USD
    };
    (base + sum_realized_pnl + sum_unrealized_pnl).max(0.0)
}

// ─────────────────────────── Startup Reconciliation (Phase 1.3) ───────────────────────────

/// Nguồn đọc số dư token on-chain (human units) — trừu tượng để mock trong test, không gọi mạng thật.
pub trait ChainBalanceReader {
    fn token_balance_units(&self, token_key: &str) -> Result<f64, String>;

    /// Fallback CHỈ cho vị thế SOL-USDT legacy đang giữ native SOL (WSOL ATA = 0 nhưng DB ghi có
    /// vị thế). Mặc định không hỗ trợ để reader khác fail-closed.
    fn legacy_native_sol_units(&self) -> Result<f64, String> {
        Err("LEGACY_NATIVE_SOL_UNSUPPORTED".to_string())
    }
}

/// Reader rỗng: mọi truy vấn trả lỗi ⇒ reconciliation bỏ qua an toàn (PAPER/DRY_RUN/thiếu client).
#[allow(dead_code)]
pub struct NoopBalanceReader;

impl ChainBalanceReader for NoopBalanceReader {
    fn token_balance_units(&self, token_key: &str) -> Result<f64, String> {
        Err(format!("BALANCE_READER_UNAVAILABLE: {token_key}"))
    }
}

/// Reader số dư SPL token trên Solana qua `getTokenAccountsByOwner` (allowlist là source of truth mint).
pub struct SolanaSplBalanceReader<'a, T: SolanaTransport> {
    pub client: &'a SolanaChainClient<T>,
    pub owner: String,
    pub allowlist: &'a engine::chain::allowlist::SolanaAllowlist,
}

impl<T: SolanaTransport> ChainBalanceReader for SolanaSplBalanceReader<'_, T> {
    fn token_balance_units(&self, token_key: &str) -> Result<f64, String> {
        let spec = self
            .allowlist
            .find_token_by_key(token_key)
            .ok_or_else(|| format!("TOKEN_NOT_IN_ALLOWLIST: {token_key}"))?;
        let raw = self.client.get_spl_token_balance(&self.owner, &spec.mint)?;
        // Chỉ đọc SPL ATA. KHÔNG tự cộng native SOL (phí gas) vào WSOL: làm vậy sẽ tạo vị thế ảo
        // SOL-USDT khi DB không giữ vị thế, hoặc bán lẹm quỹ gas khi đang giữ WSOL ATA.
        Ok(raw as f64 / 10f64.powi(i32::from(spec.decimals)))
    }

    fn legacy_native_sol_units(&self) -> Result<f64, String> {
        let spec = self
            .allowlist
            .find_token_by_key("WSOL")
            .ok_or_else(|| "TOKEN_NOT_IN_ALLOWLIST: WSOL".to_string())?;
        let native_lamports = self.client.get_balance_lamports(&self.owner)?;
        let reserve = self.allowlist.rent_reserves.min_sol_balance_lamports;
        let available_native = native_lamports.saturating_sub(reserve);
        Ok(available_native as f64 / 10f64.powi(i32::from(spec.decimals)))
    }
}

/// Reader số dư ERC-20 trên Arbitrum qua `ChainReader::get_token_balance` (địa chỉ lấy từ allowlist).
pub struct ArbitrumErc20BalanceReader<'a> {
    pub reader: &'a dyn engine::chain::types::ChainReader,
    pub holder: Address,
    pub allowlist: &'a engine::chain::allowlist::ArbitrumAllowlistConfig,
}

impl ChainBalanceReader for ArbitrumErc20BalanceReader<'_> {
    fn token_balance_units(&self, token_key: &str) -> Result<f64, String> {
        let key = token_key.trim();
        let find = |k: &str| {
            self.allowlist
                .tokens
                .iter()
                .find(|t| t.key.eq_ignore_ascii_case(k))
        };
        let spec = find(key)
            .or_else(|| {
                if key.eq_ignore_ascii_case("USDT") {
                    find("USDT0")
                } else {
                    None
                }
            })
            .ok_or_else(|| format!("TOKEN_NOT_IN_ALLOWLIST: {key}"))?;
        let raw = self.reader.get_token_balance(spec.address, self.holder)?;
        let units: f64 = raw
            .to_string()
            .parse()
            .map_err(|_| "INVALID_TOKEN_BALANCE".to_string())?;
        if !units.is_finite() {
            return Err("INVALID_TOKEN_BALANCE".to_string());
        }
        Ok(units / 10f64.powi(i32::from(spec.decimals)))
    }
}

/// Kết quả một lượt Startup Reconciliation.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ReconciliationReport {
    /// Lý do bỏ qua an toàn (PAPER/DRY_RUN/thiếu client).
    pub skipped_reason: Option<String>,
    pub checked_pairs: usize,
    pub synced_pairs: usize,
    pub events_recorded: usize,
    pub stable_checked: bool,
    pub stable_drift_recorded: bool,
    pub notes: Vec<String>,
}

/// Token key trong allowlist cho base asset của cặp giao dịch (None: mạng không có token on-chain
/// tương ứng trong allowlist — bỏ qua an toàn khi reconciliation).
pub fn chain_token_key_for_pair(network: Network, pair: &str) -> Option<&'static str> {
    let (canonical, _, _) = crate::feeds::normalize_trading_pair(pair);
    match network {
        Network::Solana => crate::execution::solana_base_token_key_for_pair(canonical),
        Network::Arbitrum => match canonical {
            "ETH-USDT" => Some("WETH"),
            "BTC-USDT" => Some("WBTC"),
            _ => None,
        },
    }
}

fn balance_drift_ratio(recorded: f64, onchain: f64) -> f64 {
    let r = if recorded.is_finite() { recorded.abs() } else { 0.0 };
    let o = if onchain.is_finite() { onchain.abs() } else { 0.0 };
    let denom = r.max(o);
    if denom <= 1e-12 {
        0.0
    } else {
        (r - o).abs() / denom
    }
}

/// Đồng bộ `pair_states` theo số lượng on-chain thực tế. `notional_usd` được đánh lại theo
/// `onchain_qty × ref_price`; phần unrealized cũ (`qty_cũ × giá - notional_cũ`) được chuyển vào
/// `equity_usd` một lần duy nhất để tổng vốn không bị double count khi đọc lại portfolio.
pub(crate) fn apply_onchain_qty_to_pair_state(
    conn: &Connection,
    network: Network,
    canonical: &str,
    onchain_qty: f64,
    reference_price: Option<f64>,
    reason: &str,
    now_ms: i64,
) -> Result<V4PairWorkerState, String> {
    let net_str = network.as_str();
    let ps = load_v4_pair_state_compat(conn, net_str, canonical)?;
    let recorded_qty = rotation_position_qty(&ps);
    let existing = ps.position;
    // Giá đánh giá hiện tại: ưu tiên giá tham chiếu on-chain/cached, fallback entry_price khi thiếu.
    let mark_price = reference_price
        .filter(|p| p.is_finite() && *p > 0.0)
        .or_else(|| latest_cached_price_for_pair(conn, network, canonical))
        .or_else(|| {
            existing
                .map(|p| p.entry_price)
                .filter(|p| p.is_finite() && *p > 0.0)
        })
        .unwrap_or(0.0);
    if onchain_qty > 1e-9 && mark_price <= 0.0 {
        return Err(format!(
            "NO_REFERENCE_PRICE_FOR_ONCHAIN_QTY: {canonical} (onchain_qty={onchain_qty})"
        ));
    }
    let entry_price = existing
        .map(|p| p.entry_price)
        .filter(|p| p.is_finite() && *p > 0.0)
        .unwrap_or(mark_price);
    let old_notional = existing
        .map(|p| p.notional_usd)
        .filter(|v| v.is_finite() && *v >= 0.0)
        .unwrap_or(0.0);
    let old_unrealized = if existing.is_some() && mark_price > 0.0 && recorded_qty > 0.0 {
        recorded_qty * mark_price - old_notional
    } else {
        0.0
    };

    let mut updated = ps.clone();
    if onchain_qty <= 1e-9 {
        updated.position = None;
        updated.base_qty = 0.0;
        if let Some(cid) = updated.open_cycle_id.take() {
            let _ = db::close_cycle(conn, &cid, now_ms);
        }
    } else {
        let new_notional = onchain_qty * mark_price;
        let pos = V4PositionState {
            entry_price,
            peak_price: existing
                .map(|p| p.peak_price)
                .unwrap_or(entry_price)
                .max(mark_price),
            hard_sl_bps: existing.map(|p| p.hard_sl_bps).unwrap_or(0.0),
            hard_sl_price: existing.map(|p| p.hard_sl_price).unwrap_or(0.0),
            chandelier_stop_price: existing.and_then(|p| p.chandelier_stop_price),
            tp_price: existing.and_then(|p| p.tp_price),
            notional_usd: new_notional,
            is_range_mr: existing.map(|p| p.is_range_mr).unwrap_or(false),
            entry_regime: existing
                .map(|p| p.entry_regime)
                .unwrap_or(engine::v4_regime::V4Regime::TrendUp),
            hold_bars: existing.map(|p| p.hold_bars).unwrap_or(0),
        };
        updated.base_qty = onchain_qty;
        updated.position = Some(pos);
    }
    if old_unrealized.is_finite() {
        updated.equity_usd = (updated.equity_usd + old_unrealized).max(0.0);
    }
    if !updated.equity_usd.is_finite() {
        updated.equity_usd = 0.0;
    }
    if !updated.initial_equity_usd.is_finite() || updated.initial_equity_usd <= 0.0 {
        updated.initial_equity_usd = DEFAULT_INITIAL_EQUITY_USD;
    }
    updated.peak_equity_usd = updated
        .peak_equity_usd
        .max(updated.equity_usd)
        .max(updated.initial_equity_usd);
    updated.last_action = "RECONCILED_ONCHAIN".to_string();
    updated.last_reason = reason.to_string();
    updated.last_updated_ms = now_ms;
    db::save_pair_state(conn, net_str, canonical, &updated, now_ms)
        .map_err(|e| format!("reconcile_save_pair_state: {e}"))?;
    Ok(updated)
}

/// Tiền mặt kỳ vọng = tổng equity danh mục (vốn gốc + realized + unrealized) − giá trị thị trường
/// của toàn bộ vị thế đang mở (>= 0). Dùng làm `expected_cash_usd` cho reconciliation.
pub(crate) fn expected_cash_usd_for_network(
    state: Option<&AppState>,
    conn: &Connection,
    network: Network,
    reference_prices: &BTreeMap<String, f64>,
) -> f64 {
    let net_str = network.as_str();
    let Ok(rows) = load_v4_portfolio_rows(conn) else {
        return 0.0;
    };
    let pairs: Vec<(String, V4PairWorkerState)> = rows
        .into_iter()
        .filter(|(net, _, _)| net.eq_ignore_ascii_case(net_str))
        .map(|(_, pair, ps)| {
            (
                crate::feeds::normalize_trading_pair(&pair).0.to_string(),
                ps,
            )
        })
        .collect();
    let stored_init = read_runtime_json::<f64>(conn, "v4_portfolio_initial_equity_usd")
        .filter(|v| v.is_finite() && *v > 0.0);
    let env_init = state
        .and_then(|s| s.env_f64("INITIAL_CAPITAL_USD"))
        .filter(|v| v.is_finite() && *v > 0.0);
    let row_init = pairs
        .iter()
        .map(|(_, ps)| ps.initial_equity_usd)
        .find(|v| v.is_finite() && *v > 0.0 && (*v - DEFAULT_INITIAL_EQUITY_USD).abs() > 1e-6);
    let base_capital_usd = stored_init
        .or(env_init)
        .or(row_init)
        .unwrap_or(DEFAULT_INITIAL_EQUITY_USD);
    if pairs.is_empty() {
        // DB mới chưa có pair_states: cash kỳ vọng vẫn là vốn gốc, không phải 0 (tránh drift giả).
        return base_capital_usd;
    }
    let mut sum_realized_pnl = 0.0_f64;
    let mut sum_unrealized_pnl = 0.0_f64;
    let mut open_positions_value = 0.0_f64;
    for (pair, ps) in &pairs {
        let init_eq = if ps.initial_equity_usd.is_finite() && ps.initial_equity_usd > 0.0 {
            ps.initial_equity_usd
        } else {
            DEFAULT_INITIAL_EQUITY_USD
        };
        if ps.equity_usd.is_finite() {
            sum_realized_pnl += ps.equity_usd - init_eq;
        }
        if let Some(pos) = ps.position {
            let price = reference_prices
                .get(pair)
                .copied()
                .filter(|p| p.is_finite() && *p > 0.0)
                .or_else(|| {
                    (pos.entry_price.is_finite() && pos.entry_price > 0.0)
                        .then_some(pos.entry_price)
                })
                .unwrap_or(0.0);
            let value = if price > 0.0 {
                if ps.base_qty.is_finite() && ps.base_qty > 0.0 {
                    ps.base_qty * price
                } else if pos.entry_price > 0.0 {
                    pos.notional_usd * price / pos.entry_price
                } else {
                    pos.notional_usd
                }
            } else {
                pos.notional_usd
            };
            let value = if value.is_finite() && value >= 0.0 {
                value
            } else {
                0.0
            };
            let notional = if pos.notional_usd.is_finite() && pos.notional_usd >= 0.0 {
                pos.notional_usd
            } else {
                0.0
            };
            open_positions_value += value;
            sum_unrealized_pnl += value - notional;
        }
    }
    let portfolio_equity_usd = (base_capital_usd + sum_realized_pnl + sum_unrealized_pnl).max(0.0);
    (portfolio_equity_usd - open_positions_value).max(0.0)
}

/// Độ đồng thuận feed thật cho cặp giao dịch rotation: `(feed_agreed, feed_deviation_bps)`.
///
/// - CEX consensus 2 nguồn đồng thuận ⇒ dùng deviation thật giữa 2 sàn.
/// - Cặp DEX-only (Tech xStock không niêm yết trên OKX/Kraken) ⇒ dùng giá DEX thật
///   (DexScreener) và deviation thật so với `reference_price`; chỉ fail-closed khi không có giá thật.
/// - Các trường hợp còn lại (CEX thiếu/không đồng thuận) ⇒ `agreed=false`, giữ deviation thật nếu đo được.
fn rotation_feed_consensus_for_pair(
    state: &AppState,
    exec_pair: &str,
    reference_price: f64,
    max_feed_deviation_bps: f64,
    now_ms: i64,
) -> (bool, f64) {
    let consensus = state
        .feeds
        .pair_consensus_mid(exec_pair, max_feed_deviation_bps, now_ms);
    let real_deviation = consensus
        .deviation_bps
        .filter(|v| v.is_finite() && *v >= 0.0);
    if consensus.agreed == Some(true) && !consensus.degraded {
        if let Some(deviation) = real_deviation {
            return (true, deviation);
        }
    }
    if crate::feeds::is_dex_only_pair(exec_pair) {
        let dex_price = state
            .feeds
            .dexscreener_snapshot_for_pair(exec_pair)
            .map(|(px, _)| px)
            .filter(|px| px.is_finite() && *px > 0.0)
            .or_else(|| {
                consensus
                    .ticks
                    .iter()
                    .find(|tick| tick.source == "dexscreener")
                    .map(|tick| tick.price)
                    .filter(|px| px.is_finite() && *px > 0.0)
            });
        if let Some(deviation) = dex_price.and_then(|px| price_deviation_bps(px, reference_price)) {
            let cap = if max_feed_deviation_bps.is_finite() {
                max_feed_deviation_bps.max(0.0)
            } else {
                0.0
            };
            return (deviation <= cap, deviation);
        }
    }
    (false, real_deviation.unwrap_or(0.0))
}

/// Nối target vol (%) vào `PortfolioConfig.portfolio_target_vol` (tỉ lệ): ưu tiên runtime override
/// đang sống (hot-config UI/SQLite), fallback env `V4_TARGET_VOL_PCT`, rồi `DEFAULT_TARGET_VOL_PCT`.
fn apply_target_vol_pct_to_portfolio_config(state: &AppState, port_cfg: &mut PortfolioConfig) {
    let runtime_pct = snapshot_runtime_overrides(state).target_vol_pct;
    let pct = if runtime_pct.is_finite() && runtime_pct > 0.0 {
        runtime_pct
    } else {
        env_or_process(state, TARGET_VOL_PCT_ENV)
            .and_then(|s| s.trim().parse::<f64>().ok())
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(DEFAULT_TARGET_VOL_PCT)
    };
    port_cfg.portfolio_target_vol = (pct / 100.0).clamp(0.05, 0.60);
}

fn latest_cached_price_for_pair(conn: &Connection, network: Network, pair: &str) -> Option<f64> {
    if let Ok(ds) = crate::feeds::daily_symbol(pair) {
        if let Ok(rows) = db::load_daily_candles_cache(conn, &ds.symbol, 1) {
            if let Some(last) = rows.last() {
                if last.close.is_finite() && last.close > 0.0 {
                    return Some(last.close);
                }
            }
        }
    }
    let (canonical, _, _) = crate::feeds::normalize_trading_pair(pair);
    let cache_key = format!("{}:{canonical}", network.as_str().to_ascii_lowercase());
    if let Ok(rows) = db::load_candles_cache(conn, &cache_key, "1H", 1) {
        if let Some(last) = rows.last() {
            if last.close.is_finite() && last.close > 0.0 {
                return Some(last.close);
            }
        }
    }
    None
}

fn build_reference_prices(
    conn: &Connection,
    network: Network,
    pairs: &[String],
) -> BTreeMap<String, f64> {
    let mut out = BTreeMap::new();
    for pair in pairs {
        let canonical = crate::feeds::normalize_trading_pair(pair).0.to_string();
        if let Some(px) = latest_cached_price_for_pair(conn, network, &canonical) {
            out.insert(canonical, px);
        }
    }
    out
}

/// Tập cặp cần đối soát on-chain cho `network`: union của `ENABLED_PAIRS` + execution pair của toàn
/// bộ rotation universe (`V4_ROTATION_SYMBOLS` hoặc preset mặc định) + mọi `pair_states` đã lưu của
/// mạng. Nhờ vậy vị thế rotation mở ngoài `ENABLED_PAIRS` (vd BTC/NVDA trên Solana khi `ENABLED_PAIRS`
/// chỉ có SOL-USDT) vẫn được đối soát và phát `RECONCILE_DRIFT_DETECTED` khi lệch.
pub fn reconciliation_pairs_for_network(
    state: &AppState,
    network: &str,
    fallback_pair: &str,
    conn: Option<&Connection>,
) -> Vec<String> {
    let raw_enabled = env_or_process(state, "ENABLED_PAIRS");
    let mut out = parse_enabled_pairs_raw(raw_enabled.as_deref(), fallback_pair, network);
    let push_unique = |out: &mut Vec<String>, raw_pair: &str| {
        if let Ok(canonical) = crate::app::canonical_pair_for_network(network, raw_pair) {
            if !out.iter().any(|p| p.eq_ignore_ascii_case(canonical)) {
                out.push(canonical.to_string());
            }
        }
    };
    let allowed = crate::app::allowed_pairs_for_network(network);
    for signal in rotation_universe_signals(state) {
        if let Ok(pair) = engine::v4_symbol_map::resolve_exec_pair(&signal, network, allowed) {
            push_unique(&mut out, pair);
        }
    }
    if let Some(conn) = conn {
        if let Ok(rows) = db::list_pair_states(conn) {
            for row in rows {
                if row.network.eq_ignore_ascii_case(network) {
                    push_unique(&mut out, &row.pair);
                }
            }
        }
    }
    out
}

/// Đối soát `pair_states` với số dư token on-chain cho `enabled_pairs` + stablecoin `USDT`/`USDC`.
///
/// - Lệch > 2% ⇒ đồng bộ `pair_states` theo on-chain, ghi event `RECONCILE_DRIFT_DETECTED`.
/// - KHÔNG BAO GIỜ gửi/đặt lại lệnh cũ (chỉ đọc chain + sửa state/event).
/// - Lỗi đọc số dư một mã (mạng lỗi/thiếu token) ⇒ ghi note và bỏ qua an toàn, không crash.
#[allow(clippy::too_many_arguments)]
pub fn run_startup_reconciliation_with_reader(
    conn: &Connection,
    network: Network,
    enabled_pairs: &[String],
    reader: &dyn ChainBalanceReader,
    reference_prices: &BTreeMap<String, f64>,
    expected_cash_usd: Option<f64>,
    now_ms: i64,
) -> Result<ReconciliationReport, String> {
    let mut report = ReconciliationReport::default();
    let net_str = network.as_str();

    for pair in enabled_pairs {
        let canonical = crate::feeds::normalize_trading_pair(pair).0.to_string();
        let Some(token_key) = chain_token_key_for_pair(network, &canonical) else {
            report.notes.push(format!(
                "{canonical}: không có token on-chain trong allowlist của mạng {net_str}"
            ));
            continue;
        };
        let mut onchain = match reader.token_balance_units(token_key) {
            Ok(v) if v.is_finite() && v >= 0.0 => v,
            Ok(_) => {
                report
                    .notes
                    .push(format!("{canonical}: số dư on-chain không hợp lệ"));
                continue;
            }
            Err(err) => {
                report
                    .notes
                    .push(format!("{canonical}: không đọc được số dư on-chain ({err})"));
                continue;
            }
        };
        report.checked_pairs += 1;

        let ps = load_v4_pair_state_compat(conn, net_str, &canonical)?;
        let recorded = rotation_position_qty(&ps);
        // Legacy SOL-USDT (mua bằng bản cũ unwrap WSOL thành native SOL): chỉ fallback native SOL
        // khi DB thực sự đang ghi vị thế VÀ WSOL ATA = 0. Ví chỉ có native SOL phí gas (recorded=0)
        // tuyệt đối không bị biến thành vị thế ảo; WSOL ATA đã có hàng thì không cộng thêm gas.
        if network == Network::Solana
            && token_key.eq_ignore_ascii_case("WSOL")
            && onchain <= 1e-9
            && recorded > 1e-9
        {
            match reader.legacy_native_sol_units() {
                Ok(native_units) if native_units.is_finite() && native_units >= 0.0 => {
                    onchain = native_units;
                    if native_units > 1e-9 {
                        report.notes.push(format!(
                            "{canonical}: dùng native SOL legacy fallback ({native_units:.6} SOL sau reserve)"
                        ));
                    }
                }
                Ok(_) => {
                    report
                        .notes
                        .push(format!("{canonical}: native SOL legacy fallback không hợp lệ — bỏ qua"));
                    continue;
                }
                Err(err) => {
                    report.notes.push(format!(
                        "{canonical}: không đọc được native SOL legacy fallback ({err}) — giữ nguyên state"
                    ));
                    continue;
                }
            }
        }
        let drift = balance_drift_ratio(recorded, onchain);
        if drift <= RECONCILE_DRIFT_THRESHOLD {
            continue;
        }

        apply_onchain_qty_to_pair_state(
            conn,
            network,
            &canonical,
            onchain,
            reference_prices.get(&canonical).copied(),
            &format!("{RECONCILE_DRIFT_DETECTED} {:.2}%", drift * 100.0),
            now_ms,
        )?;
        let payload = json!({
            "network": net_str,
            "pair": canonical,
            "asset": token_key,
            "recordedQty": recorded,
            "onChainQty": onchain,
            "driftPct": drift * 100.0,
            "thresholdPct": RECONCILE_DRIFT_THRESHOLD * 100.0,
            "action": "SYNCED_PAIR_STATE",
        });
        let _ = db::insert_event(conn, now_ms, RECONCILE_DRIFT_DETECTED, &payload.to_string());
        report.synced_pairs += 1;
        report.events_recorded += 1;
    }

    // Luôn đọc số dư stablecoin USDT/USDC trên chain (audit); so sánh drift khi có expected cash.
    let mut stable_total = 0.0_f64;
    let mut stable_all_ok = true;
    for key in ["USDT", "USDC"] {
        match reader.token_balance_units(key) {
            Ok(v) if v.is_finite() && v >= 0.0 => stable_total += v,
            _ => stable_all_ok = false,
        }
    }
    if stable_all_ok {
        report.stable_checked = true;
        write_runtime_json(conn, RECONCILE_STABLE_USD_KEY, &stable_total, now_ms);
        if let Some(expected_cash) = expected_cash_usd.filter(|v| v.is_finite() && *v >= 0.0) {
            let drift = balance_drift_ratio(expected_cash, stable_total);
            if drift > RECONCILE_DRIFT_THRESHOLD {
                let payload = json!({
                    "network": net_str,
                    "asset": "USDT+USDC",
                    "recordedUsd": expected_cash,
                    "onChainUsd": stable_total,
                    "driftPct": drift * 100.0,
                    "thresholdPct": RECONCILE_DRIFT_THRESHOLD * 100.0,
                    "action": "OBSERVED_STABLECOIN_DRIFT",
                });
                let _ = db::insert_event(conn, now_ms, RECONCILE_DRIFT_DETECTED, &payload.to_string());
                report.events_recorded += 1;
                report.stable_drift_recorded = true;
            }
        }
    }

    Ok(report)
}

/// Startup Reconciliation (đồng bộ, dùng `rt` đã chụp sẵn để gọi trong `spawn_blocking`).
/// PAPER/DRY_RUN: bỏ qua an toàn (không cần client/mạng). LIVE thiếu client/ví: trả report skipped,
/// không lỗi, không crash.
pub fn run_startup_reconciliation_once_with(
    state: &AppState,
    rt: &crate::app::V3RuntimeOverrides,
) -> Result<ReconciliationReport, String> {
    let exec_mode = resolve_exec_mode(state);
    if exec_mode != Mode::Live {
        return Ok(ReconciliationReport {
            skipped_reason: Some(format!(
                "reconciliation skipped in {} mode (no on-chain client required)",
                exec_mode.as_str()
            )),
            ..Default::default()
        });
    }
    let network = rt.network_enum();
    let data_dir = state.data_dir();
    std::fs::create_dir_all(&data_dir)
        .map_err(|e| format!("reconcile_mkdir({}): {e}", data_dir.display()))?;
    let db_path = state.db_path();
    let conn = db::open_file(&db_path).map_err(|e| format!("reconcile_db_open: {e}"))?;
    db::migrate(&conn).map_err(|e| format!("reconcile_db_migrate: {e}"))?;
    let now_ms = state.now_ms();
    let enabled_pairs = reconciliation_pairs_for_network(
        state,
        network.as_str(),
        &rt.trading_pair,
        Some(&conn),
    );
    let reference_prices = build_reference_prices(&conn, network, &enabled_pairs);
    let wallet = env_or_process(state, "WALLET_ADDRESS");

    match network {
        Network::Solana => {
            let Some(client) = state.solana_client.as_deref() else {
                return Ok(ReconciliationReport {
                    skipped_reason: Some("solana client unavailable".to_string()),
                    ..Default::default()
                });
            };
            let Some(allowlist) = state.solana_allowlist.as_deref() else {
                return Ok(ReconciliationReport {
                    skipped_reason: Some("solana allowlist unavailable".to_string()),
                    ..Default::default()
                });
            };
            let owner = wallet
                .filter(|w| !w.trim().is_empty())
                .or_else(|| {
                    solana_keypair_from_state(state).map(|kp| kp.pubkey_base58())
                })
                .unwrap_or_default();
            if engine::chain::solana::validate_solana_address(&owner).is_err() {
                return Ok(ReconciliationReport {
                    skipped_reason: Some("solana wallet address unavailable/invalid".to_string()),
                    ..Default::default()
                });
            }
            let reader = SolanaSplBalanceReader {
                client,
                owner,
                allowlist,
            };
            let expected_cash = expected_cash_usd_for_network(
                Some(state),
                &conn,
                network,
                &reference_prices,
            );
            run_startup_reconciliation_with_reader(
                &conn,
                network,
                &enabled_pairs,
                &reader,
                &reference_prices,
                Some(expected_cash),
                now_ms,
            )
        }
        Network::Arbitrum => {
            let Some(allowlist) = state.arbitrum_allowlist.as_deref() else {
                return Ok(ReconciliationReport {
                    skipped_reason: Some("arbitrum allowlist unavailable".to_string()),
                    ..Default::default()
                });
            };
            let Some(wallet_raw) = wallet else {
                return Ok(ReconciliationReport {
                    skipped_reason: Some("arbitrum wallet address unavailable".to_string()),
                    ..Default::default()
                });
            };
            let Ok(holder) = wallet_raw.trim().parse::<Address>() else {
                return Ok(ReconciliationReport {
                    skipped_reason: Some("arbitrum wallet address invalid".to_string()),
                    ..Default::default()
                });
            };
            let reader = ArbitrumErc20BalanceReader {
                reader: state.reader.as_ref(),
                holder,
                allowlist,
            };
            let expected_cash = expected_cash_usd_for_network(
                Some(state),
                &conn,
                network,
                &reference_prices,
            );
            run_startup_reconciliation_with_reader(
                &conn,
                network,
                &enabled_pairs,
                &reader,
                &reference_prices,
                Some(expected_cash),
                now_ms,
            )
        }
    }
}

/// Async wrapper dùng ở startup worker. PAPER/DRY_RUN trả `Ok(skipped)` không cần client/mạng.
pub async fn run_startup_reconciliation_once(
    state: &AppState,
) -> Result<ReconciliationReport, String> {
    let rt = state.runtime_v3.read().await.clone();
    let st = state.clone();
    crate::app::blocking("v4_startup_reconciliation", move || {
        run_startup_reconciliation_once_with(&st, &rt)
    })
    .await?
}

/// Chạy reconciliation trước rebalance ở LIVE (dùng ngữ cảnh ký/đọc hiện có). Không bao giờ Err ra
/// ngoài — lỗi đọc/thiếu client chỉ trả `None` để tick tiếp tục an toàn.
#[allow(clippy::too_many_arguments)]
fn maybe_reconcile_live_rotation<T: SolanaTransport>(
    state: &AppState,
    conn: &Connection,
    network: Network,
    enabled_pairs: &[String],
    exec_mode: Mode,
    exec_ctx: &ExecutionContext<'_, T>,
    now_ms: i64,
) -> Option<ReconciliationReport> {
    if exec_mode != Mode::Live {
        return None;
    }
    let reference_prices = build_reference_prices(conn, network, enabled_pairs);
    let expected_cash_usd =
        expected_cash_usd_for_network(Some(state), conn, network, &reference_prices);
    match network {
        Network::Solana => {
            let sol = exec_ctx.sol.as_ref()?;
            let owner = env_or_process(state, "WALLET_ADDRESS")
                .filter(|w| !w.trim().is_empty())
                .unwrap_or_else(|| sol.keypair.pubkey_base58());
            if engine::chain::solana::validate_solana_address(&owner).is_err() {
                return None;
            }
            let reader = SolanaSplBalanceReader {
                client: sol.client,
                owner,
                allowlist: sol.allowlist,
            };
            run_startup_reconciliation_with_reader(
                conn,
                network,
                enabled_pairs,
                &reader,
                &reference_prices,
                Some(expected_cash_usd),
                now_ms,
            )
            .ok()
        }
        Network::Arbitrum => {
            let arb = exec_ctx.arb.as_ref()?;
            let holder = env_or_process(state, "WALLET_ADDRESS")?
                .trim()
                .parse::<Address>()
                .ok()?;
            let reader = ArbitrumErc20BalanceReader {
                reader: arb.reader,
                holder,
                allowlist: arb.allowlist,
            };
            run_startup_reconciliation_with_reader(
                conn,
                network,
                enabled_pairs,
                &reader,
                &reference_prices,
                Some(expected_cash_usd),
                now_ms,
            )
            .ok()
        }
    }
}

// ─────────────────────────── Rotation execution helpers ───────────────────────────

#[derive(Debug, Clone)]
struct RotationInstrument {
    signal: String,
    sector: AssetSector,
    exec_pair: Option<String>,
    resolve_error: Option<String>,
    stale: bool,
    market_open: bool,
    close: f64,
    ema50: f64,
    vol20: f64,
}

#[derive(Debug, Clone)]
struct RotationActionOutcome {
    filled: bool,
    action: String,
    reason: String,
    alert: Option<String>,
}

impl RotationActionOutcome {
    fn skipped(action: &str, reason: &str) -> Self {
        Self {
            filled: false,
            action: action.to_string(),
            reason: reason.to_string(),
            alert: None,
        }
    }
}

fn rotation_pair_base_symbol(exec_pair: &str) -> String {
    exec_pair
        .split('-')
        .next()
        .unwrap_or("ASSET")
        .to_string()
}

#[allow(clippy::too_many_arguments)]
fn rotation_execute_buy<T: SolanaTransport>(
    state: &AppState,
    conn: &Connection,
    sb: Option<&SupabaseConfig>,
    network: Network,
    net_str: &str,
    exec_mode: Mode,
    exec_ctx: &mut ExecutionContext<'_, T>,
    max_gas_usd: f64,
    max_feed_deviation_bps: f64,
    now_ms: i64,
    day_index: i64,
    signal: &str,
    sector: AssetSector,
    exec_pair: &str,
    pair_state: &mut V4PairWorkerState,
    notional_usd: f64,
    reference_price: f64,
    is_stale: bool,
    is_us_market_open: bool,
    recovery_allowed: bool,
) -> RotationActionOutcome {
    if !recovery_allowed {
        let _ = db::insert_event(
            conn,
            now_ms,
            "V4_BUY_REJECTED",
            &json!({
                "network": net_str,
                "pair": exec_pair,
                "signalSymbol": signal,
                "code": CODE_RECOVERY_BLOCKED,
                "reason": "V4.2_ROTATION",
            })
            .to_string(),
        );
        pair_state.last_action = "RECOVERY_BLOCKED".to_string();
        pair_state.last_reason = CODE_RECOVERY_BLOCKED.to_string();
        pair_state.last_updated_ms = now_ms;
        return RotationActionOutcome::skipped("RECOVERY_BLOCKED", CODE_RECOVERY_BLOCKED);
    }

    if is_stale {
        let _ = db::insert_event(
            conn,
            now_ms,
            "V4_BUY_REJECTED",
            &json!({
                "network": net_str,
                "pair": exec_pair,
                "signalSymbol": signal,
                "code": "STALE_DATA",
                "reason": "V4.2_ROTATION",
                "detail": {
                    "sector": engine::v4_basket::classify_asset_sector(signal).as_str(),
                    "timeframe": "1D",
                },
            })
            .to_string(),
        );
        pair_state.last_action = "STALE_DATA".to_string();
        pair_state.last_reason = "STALE_DATA".to_string();
        pair_state.last_updated_ms = now_ms;
        return RotationActionOutcome::skipped("STALE_DATA", "STALE_DATA");
    }

    // Phase 3.1: khi thị trường Mỹ đóng cửa, DEX quote của xStock có thể lệch xa close_1d cuối tuần
    // ⇒ từ chối MỞ MỚI Tech nếu lệch > MAX_DEX_REF_DEVIATION_BPS (mặc định 300 bps). Bán/thoát Cash
    // Shield không đi qua đây nên vẫn được phép.
    if network.is_solana() && sector == AssetSector::Tech && !is_us_market_open {
        let cap_bps = state.max_feed_deviation_bps(100.0);
        let dex_price = rotation_dex_price_for_pair(state, exec_pair, cap_bps, now_ms);
        let max_bps = max_dex_ref_deviation_bps(state);
        if let Some(deviation_bps) = weekend_tech_open_should_reject(
            network,
            sector,
            is_us_market_open,
            dex_price,
            reference_price,
            max_bps,
        ) {
            let detail = json!({
                "network": net_str,
                "pair": exec_pair,
                "signalSymbol": signal,
                "code": WEEKEND_PRICE_DEVIATION,
                "dexPrice": dex_price,
                "referenceClose": reference_price,
                "deviationBps": deviation_bps,
                "maxDeviationBps": max_bps,
                "marketOpen": false,
                "reason": "V4.2_ROTATION",
            });
            let _ = db::insert_event(
                conn,
                now_ms,
                WEEKEND_PRICE_DEVIATION,
                &detail.to_string(),
            );
            let _ = db::insert_event(
                conn,
                now_ms,
                "V4_BUY_REJECTED",
                &json!({
                    "network": net_str,
                    "pair": exec_pair,
                    "signalSymbol": signal,
                    "code": WEEKEND_PRICE_DEVIATION,
                    "reason": "V4.2_ROTATION",
                    "detail": detail,
                })
                .to_string(),
            );
            pair_state.last_action = WEEKEND_PRICE_DEVIATION.to_string();
            pair_state.last_reason = format!(
                "DEX {:.4} lệch {:.1} bps so với close_1d {:.4} (> {:.0} bps) khi thị trường Mỹ đóng",
                dex_price.unwrap_or(0.0),
                deviation_bps,
                reference_price,
                max_bps
            );
            pair_state.last_updated_ms = now_ms;
            return RotationActionOutcome::skipped(
                WEEKEND_PRICE_DEVIATION,
                "WEEKEND_PRICE_DEVIATION",
            );
        }
    }

    let mut alert: Option<String> = None;
    match sol_gas_balance_check(state, network, exec_mode, exec_ctx) {
        GasBalanceCheck::Low { lamports } => {
            let min_sol = min_sol_gas_lamports(|key| env_or_process(state, key)) as f64
                / LAMPORTS_PER_SOL;
            let balance_sol = lamports as f64 / LAMPORTS_PER_SOL;
            if low_gas_alert_due(conn, now_ms) {
                let _ = db::insert_event(
                    conn,
                    now_ms,
                    "LOW_GAS_BALANCE",
                    &json!({
                        "network": net_str,
                        "pair": exec_pair,
                        "solBalance": balance_sol,
                        "minSol": min_sol,
                    })
                    .to_string(),
                );
                let _ = db::set_runtime_config(
                    conn,
                    LOW_GAS_ALERT_AT_KEY,
                    &now_ms.to_string(),
                    now_ms,
                );
                alert = Some(format!(
                    "⛽️ *ATH V4 LOW_GAS_BALANCE* ({} · {})\nSOL: `{:.4}` < `{:.2}` — tạm dừng mở vị thế mới.",
                    exec_mode.as_str(),
                    net_str,
                    balance_sol,
                    min_sol
                ));
            }
            let _ = db::insert_event(
                conn,
                now_ms,
                "V4_BUY_REJECTED",
                &json!({
                    "network": net_str,
                    "pair": exec_pair,
                    "signalSymbol": signal,
                    "code": "LOW_GAS_BALANCE",
                    "reason": "V4.2_ROTATION",
                    "detail": { "solBalance": balance_sol, "minSol": min_sol },
                })
                .to_string(),
            );
            pair_state.last_action = "LOW_GAS_BALANCE".to_string();
            pair_state.last_reason = "LOW_GAS_BALANCE".to_string();
            pair_state.last_updated_ms = now_ms;
            return RotationActionOutcome {
                filled: false,
                action: "LOW_GAS_BALANCE".to_string(),
                reason: "LOW_GAS_BALANCE".to_string(),
                alert,
            };
        }
        _ => {}
    }

    let min_order_usd = state
        .env_f64("MIN_ORDER_USD")
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or_else(|| V4SizingConfig::default().min_order_usd);
    let notional = notional_usd.max(0.0);
    if !notional.is_finite() || notional < min_order_usd {
        let _ = db::insert_event(
            conn,
            now_ms,
            "V4_BUY_REJECTED",
            &json!({
                "network": net_str,
                "pair": exec_pair,
                "signalSymbol": signal,
                "code": "BELOW_MIN_ORDER",
                "reason": "V4.2_ROTATION",
                "detail": { "notionalUsd": notional, "minOrderUsd": min_order_usd },
            })
            .to_string(),
        );
        pair_state.last_action = "PORTFOLIO_CAP_SKIP".to_string();
        pair_state.last_reason = "BELOW_MIN_ORDER".to_string();
        pair_state.last_updated_ms = now_ms;
        return RotationActionOutcome::skipped("PORTFOLIO_CAP_SKIP", "BELOW_MIN_ORDER");
    }
    let price = if reference_price.is_finite() && reference_price > 0.0 {
        reference_price
    } else {
        0.0
    };
    // Dùng đúng vốn của cặp (không sàn $1,000 / không kẹp theo notional).
    let deployable_usd = if pair_state.equity_usd.is_finite() {
        pair_state.equity_usd.max(0.0)
    } else {
        0.0
    };
    let (feed_agreed, feed_deviation_bps) =
        rotation_feed_consensus_for_pair(state, exec_pair, price, max_feed_deviation_bps, now_ms);

    let cid = format!("v4-rot-{net_str}-{exec_pair}-{day_index}-BUY-{now_ms}");
    let req = OrderExecRequest {
        network,
        pair: exec_pair.to_string(),
        side: ExecSide::Buy,
        intent_type: IntentType::Entry,
        mode: exec_mode,
        client_order_id: cid,
        notional_usd: notional,
        base_qty: 0.0,
        mid_price: price,
        planned_tp_bps: 400.0,
        max_slippage_bps: 50.0,
        max_gas_usd,
        feed_agreed,
        feed_deviation_bps,
        max_feed_deviation_bps,
        deployable_usd,
        min_order_usd,
        min_viable_usd: min_order_usd,
        daily_loss_breached: false,
        cooldown_active: false,
        breaker: BREAKER_IDLE,
        now_ms,
        dex: dex_safety_for_buy(state, network, exec_mode, exec_pair),
    };
    let outcome = ExecutionAdapter::execute_order(conn, &req, exec_ctx);
    if outcome.filled {
        let fill_price = if outcome.fill_price.is_finite() && outcome.fill_price > 0.0 {
            outcome.fill_price
        } else {
            price
        };
        let filled_qty = if outcome.filled_base_qty.is_finite() && outcome.filled_base_qty > 0.0 {
            outcome.filled_base_qty
        } else if fill_price > 0.0 {
            outcome.filled_notional_usd / fill_price
        } else {
            0.0
        };
        let prev_pos = pair_state.position;
        let prev_qty = rotation_position_qty(pair_state);
        let prev_notional = prev_pos.map(|p| p.notional_usd).unwrap_or(0.0);
        let new_qty = prev_qty + filled_qty;
        let new_notional = prev_notional + outcome.filled_notional_usd;
        let new_entry = if new_qty > 0.0 {
            let prev_entry = prev_pos.map(|p| p.entry_price).unwrap_or(fill_price);
            (prev_qty * prev_entry + filled_qty * fill_price) / new_qty
        } else {
            fill_price
        };
        pair_state.position = Some(V4PositionState {
            entry_price: new_entry,
            peak_price: prev_pos
                .map(|p| p.peak_price)
                .unwrap_or(fill_price)
                .max(fill_price),
            hard_sl_bps: 0.0,
            hard_sl_price: 0.0,
            chandelier_stop_price: None,
            tp_price: None,
            notional_usd: new_notional,
            is_range_mr: false,
            entry_regime: engine::v4_regime::V4Regime::TrendUp,
            hold_bars: 0,
        });
        pair_state.base_qty = new_qty;
        // BUY chịu phí gas từ equity của cặp (nhất quán với SELL cũng trừ gas).
        pair_state.equity_usd = (pair_state.equity_usd - outcome.gas_usd).max(0.0);
        pair_state.peak_equity_usd = pair_state.peak_equity_usd.max(pair_state.equity_usd);
        pair_state.total_gas_usd += outcome.gas_usd;
        pair_state.last_action = "ROTATION_BUY".to_string();
        pair_state.last_reason = format!("V4.2_ROTATION_BUY {signal}");
        pair_state.last_updated_ms = now_ms;

        let cycle_id = match pair_state.open_cycle_id.clone() {
            Some(cid) => cid,
            None => {
                let cid = format!("v4-rot-{net_str}-{exec_pair}-{day_index}");
                let _ = conn.execute(
                    "UPDATE cycles SET state = 'SUPERSEDED' WHERE state = 'OPEN' AND symbol = ?1",
                    rusqlite::params![exec_pair],
                );
                let _ = db::open_cycle(conn, &cid, exec_pair, now_ms);
                pair_state.open_cycle_id = Some(cid.clone());
                cid
            }
        };
        let trade = TradeRecord {
            trade_id: format!("{cycle_id}-BUY-{now_ms}"),
            cycle_id: Some(cycle_id.clone()),
            intent_id: outcome.order_id.clone(),
            tx_hash: outcome.tx_hash.clone(),
            side: "BUY".to_string(),
            at_ms: now_ms,
            amount_in: Some(format!("{:.6}", outcome.filled_notional_usd)),
            amount_out: Some(format!("{:.8}", filled_qty)),
            amount_in_symbol: Some("USDT".to_string()),
            amount_out_symbol: Some(rotation_pair_base_symbol(exec_pair)),
            fill_price_usd: Some(outcome.fill_price),
            value_usd: Some(outcome.filled_notional_usd),
            pool_fee_bps: Some(5.0),
            gas_usd: Some(outcome.gas_usd),
            realized_pnl_usd: None,
            mode: exec_mode.as_str().to_string(),
            note: Some(format!("V4.2 rotation BUY {signal}")),
        };
        let _ = db::record_trade(conn, &trade);
        let _ = db::insert_event(
            conn,
            now_ms,
            "V4_ROTATION_BUY",
            &json!({
                "network": net_str,
                "pair": exec_pair,
                "signalSymbol": signal,
                "notionalUsd": outcome.filled_notional_usd,
                "fillPrice": outcome.fill_price,
                "dayIndex": day_index,
            })
            .to_string(),
        );
        if let Some(sb_cfg) = sb {
            let _ = sb_cfg.upsert_trade(&trade);
            if let Some(ref oid) = outcome.order_id {
                if let Ok(Some(orow)) = db::get_order(conn, oid) {
                    let _ = sb_cfg.upsert_order(&orow);
                }
            }
        }
        return RotationActionOutcome {
            filled: true,
            action: "ROTATION_BUY".to_string(),
            reason: format!("target_notional=${notional:.2}"),
            alert: alert.or_else(|| {
                Some(format!(
                    "🟢 *ATH V4.2 ROTATION BUY* ({} · {} · {})\nGiá: `${:.2}` | Vốn: `${:.2}` | Target: `${:.2}`",
                    exec_mode.as_str(),
                    net_str,
                    exec_pair,
                    outcome.fill_price,
                    outcome.filled_notional_usd,
                    notional
                ))
            }),
        };
    }

    let code = outcome
        .gate_code
        .clone()
        .unwrap_or_else(|| "BUY_FAILED".to_string());
    let _ = db::insert_event(
        conn,
        now_ms,
        "V4_BUY_REJECTED",
        &json!({
            "network": net_str,
            "pair": exec_pair,
            "signalSymbol": signal,
            "code": code,
            "note": outcome.note,
            "reason": "V4.2_ROTATION",
        })
        .to_string(),
    );
    pair_state.last_action = code.clone();
    pair_state.last_reason = outcome.note.clone();
    pair_state.last_updated_ms = now_ms;
    RotationActionOutcome {
        filled: false,
        action: code,
        reason: outcome.note,
        alert,
    }
}

#[allow(clippy::too_many_arguments)]
fn rotation_execute_sell<T: SolanaTransport>(
    state: &AppState,
    conn: &Connection,
    sb: Option<&SupabaseConfig>,
    network: Network,
    net_str: &str,
    exec_mode: Mode,
    exec_ctx: &mut ExecutionContext<'_, T>,
    max_gas_usd: f64,
    max_feed_deviation_bps: f64,
    now_ms: i64,
    signal: &str,
    exec_pair: &str,
    pair_state: &mut V4PairWorkerState,
    sell_qty: f64,
    reference_price: f64,
    reason_code: &str,
    client_order_id: String,
) -> RotationActionOutcome {
    let held_qty = rotation_position_qty(pair_state);
    if pair_state.position.is_none() || held_qty <= 1e-12 {
        return RotationActionOutcome::skipped("NO_POSITION", "NO_POSITION_TO_EXIT");
    }
    let qty = if sell_qty.is_finite() {
        sell_qty.min(held_qty).max(0.0)
    } else {
        0.0
    };
    if qty <= 1e-12 {
        return RotationActionOutcome::skipped("ROTATION_SELL", "QTY_ZERO");
    }
    let price = if reference_price.is_finite() && reference_price > 0.0 {
        reference_price
    } else {
        pair_state
            .position
            .map(|p| p.entry_price)
            .filter(|p| p.is_finite() && *p > 0.0)
            .unwrap_or(0.0)
    };
    if price <= 0.0 {
        pair_state.last_action = "EXIT_FAILED".to_string();
        pair_state.last_reason = "NO_REFERENCE_PRICE".to_string();
        pair_state.last_updated_ms = now_ms;
        return RotationActionOutcome::skipped("EXIT_FAILED", "NO_REFERENCE_PRICE");
    }
    let full_exit = qty >= held_qty * (1.0 - 1e-9);
    let (feed_agreed, feed_deviation_bps) =
        rotation_feed_consensus_for_pair(state, exec_pair, price, max_feed_deviation_bps, now_ms);
    let req = OrderExecRequest {
        network,
        pair: exec_pair.to_string(),
        side: ExecSide::Exit,
        intent_type: IntentType::ProtectiveExit,
        mode: exec_mode,
        client_order_id,
        notional_usd: qty * price,
        base_qty: qty,
        mid_price: price,
        planned_tp_bps: 0.0,
        max_slippage_bps: 50.0,
        max_gas_usd,
        feed_agreed,
        feed_deviation_bps,
        max_feed_deviation_bps,
        deployable_usd: if pair_state.equity_usd.is_finite() {
            pair_state.equity_usd.max(0.0)
        } else {
            0.0
        },
        min_order_usd: 1.0,
        min_viable_usd: 1.0,
        daily_loss_breached: false,
        cooldown_active: false,
        breaker: BREAKER_IDLE,
        now_ms,
        dex: DexSafetyInput::default(),
    };
    // PROTECTIVE_EXIT: bị revert do trượt giá ⇒ leo thang 50 → 100 → 200 bps (tối đa 3 lần).
    let escalation = protective_exit_escalation_policy(|key| env_or_process(state, key));
    let (outcome, exit_attempts) = run_protective_exit_with_escalation(&req, escalation, |attempt| {
        ExecutionAdapter::execute_order(conn, attempt, exec_ctx)
    });
    for attempt in exit_attempts.iter().skip(1) {
        let _ = db::insert_event(
            conn,
            now_ms,
            "V4_EXIT_RETRY",
            &json!({
                "network": net_str,
                "pair": exec_pair,
                "signalSymbol": signal,
                "reason": reason_code,
                "attempt": attempt.attempt,
                "slippageBps": attempt.slippage_bps,
                "previousCode": exit_attempts[attempt.attempt - 1].gate_code,
            })
            .to_string(),
        );
    }
    let mut alert: Option<String> = None;
    if !outcome.filled && exit_attempts.len() > 1 {
        alert = Some(format!(
            "🛑 *ATH V4 PROTECTIVE_EXIT CHƯA KHỚP* ({} · {} · {})\nĐã thử {} lần (trượt giá ≤ {} bps) — vị thế VẪN MỞ, sẽ thử lại chu kỳ kế tiếp.",
            exec_mode.as_str(),
            net_str,
            exec_pair,
            exit_attempts.len(),
            exit_attempts.last().map(|a| a.slippage_bps).unwrap_or(0.0)
        ));
    }
    if !outcome.filled {
        let code = outcome
            .gate_code
            .clone()
            .unwrap_or_else(|| "EXIT_FAILED".to_string());
        pair_state.last_action = code.clone();
        pair_state.last_reason = outcome.note.clone();
        pair_state.last_updated_ms = now_ms;
        return RotationActionOutcome {
            filled: false,
            action: code,
            reason: outcome.note,
            alert,
        };
    }

    let prev_pos = pair_state.position;
    let pos_notional = prev_pos.map(|p| p.notional_usd).unwrap_or(0.0);
    let (net_pnl_usd, cost_basis_sold) = if full_exit {
        (
            outcome.filled_notional_usd - pos_notional - outcome.gas_usd,
            pos_notional,
        )
    } else {
        let ratio = (qty / held_qty).clamp(0.0, 1.0);
        let cost_basis = pos_notional * ratio;
        (
            outcome.filled_notional_usd - cost_basis - outcome.gas_usd,
            cost_basis,
        )
    };
    let mut cycle_for_trade = pair_state.open_cycle_id.clone();
    if full_exit {
        pair_state.position = None;
        pair_state.base_qty = 0.0;
        pair_state.trades_count = pair_state.trades_count.saturating_add(1);
        if net_pnl_usd > 0.0 {
            pair_state.wins_count = pair_state.wins_count.saturating_add(1);
        } else {
            pair_state.losses_count = pair_state.losses_count.saturating_add(1);
        }
        if let Some(cid) = pair_state.open_cycle_id.take() {
            let _ = db::close_cycle(conn, &cid, now_ms);
            cycle_for_trade = Some(cid);
        }
    } else if let Some(pos) = prev_pos {
        pair_state.position = Some(V4PositionState {
            notional_usd: (pos.notional_usd - cost_basis_sold).max(0.0),
            ..pos
        });
        pair_state.base_qty = (held_qty - qty).max(0.0);
    }
    pair_state.equity_usd = (pair_state.equity_usd + net_pnl_usd).max(0.0);
    pair_state.peak_equity_usd = pair_state.peak_equity_usd.max(pair_state.equity_usd);
    pair_state.total_gas_usd += outcome.gas_usd;
    pair_state.last_action = reason_code.to_string();
    pair_state.last_reason = reason_code.to_string();
    pair_state.last_updated_ms = now_ms;

    let trade = TradeRecord {
        trade_id: format!(
            "{}-EXIT-{now_ms}",
            cycle_for_trade
                .clone()
                .unwrap_or_else(|| format!("v4-rot-{net_str}-{exec_pair}"))
        ),
        cycle_id: cycle_for_trade.clone(),
        intent_id: outcome.order_id.clone(),
        tx_hash: outcome.tx_hash.clone(),
        side: "EXIT".to_string(),
        at_ms: now_ms,
        amount_in: Some(format!("{:.8}", outcome.filled_base_qty)),
        amount_out: Some(format!("{:.6}", outcome.filled_notional_usd)),
        amount_in_symbol: Some(rotation_pair_base_symbol(exec_pair)),
        amount_out_symbol: Some("USDT".to_string()),
        fill_price_usd: Some(outcome.fill_price),
        value_usd: Some(outcome.filled_notional_usd),
        pool_fee_bps: Some(5.0),
        gas_usd: Some(outcome.gas_usd),
        realized_pnl_usd: Some(net_pnl_usd),
        mode: exec_mode.as_str().to_string(),
        note: Some(format!("V4.2 rotation {reason_code} {signal}")),
    };
    let _ = db::record_trade(conn, &trade);
    if let Some(cid) = cycle_for_trade.as_deref() {
        let _ = db::set_trade_realized_pnl(conn, cid, net_pnl_usd);
    }
    let _ = db::insert_event(
        conn,
        now_ms,
        "V4_EXIT",
        &json!({
            "network": net_str,
            "pair": exec_pair,
            "signalSymbol": signal,
            "reason": reason_code,
            "intentType": "PROTECTIVE_EXIT",
            "pnlUsd": net_pnl_usd,
            "equityUsd": pair_state.equity_usd,
            "rotation": true,
        })
        .to_string(),
    );
    if let Some(sb_cfg) = sb {
        let _ = sb_cfg.upsert_trade(&trade);
        if let Some(ref oid) = outcome.order_id {
            if let Ok(Some(orow)) = db::get_order(conn, oid) {
                let _ = sb_cfg.upsert_order(&orow);
            }
        }
    }
    alert = Some(format!(
        "{} *ATH V4 EXIT ({reason_code})* ({} · {})\nGiá: `${:.2}` | PnL: `${:+.2}` | Equity: `${:.2}`",
        if net_pnl_usd >= 0.0 { "💰" } else { "🛑" },
        net_str,
        exec_pair,
        outcome.fill_price,
        net_pnl_usd,
        pair_state.equity_usd
    ));
    RotationActionOutcome {
        filled: true,
        action: reason_code.to_string(),
        reason: format!("qty={qty:.8}"),
        alert,
    }
}

fn record_unavailable_exec_pair_event(
    conn: &Connection,
    network: &str,
    signal: &str,
    sector: AssetSector,
    detail: &str,
    target_weight: f64,
    day_index: i64,
    now_ms: i64,
) {
    let code = engine::v4_symbol_map::EXEC_PAIR_UNAVAILABLE_ON_NETWORK;
    let payload = json!({
        "network": network,
        "signalSymbol": signal,
        "sector": sector.as_str(),
        "code": code,
        "detail": detail,
        "targetWeight": target_weight,
        "dayIndex": day_index,
    });
    let _ = db::insert_event(conn, now_ms, code, &payload.to_string());
    let _ = db::insert_event(
        conn,
        now_ms,
        "V4_BUY_REJECTED",
        &json!({
            "network": network,
            "signalSymbol": signal,
            "pair": Value::Null,
            "code": code,
            "reason": detail,
            "targetWeight": target_weight,
        })
        .to_string(),
    );
}

/// Legacy intraday nhánh 1H: trong lúc thị trường Mỹ đóng cửa, chặn mở mới Tech Solana nếu DEX quote
/// lệch > ngưỡng so với giá tham chiếu (close nến gần nhất).
fn legacy_weekend_tech_deviation(
    state: &AppState,
    network: Network,
    canonical_pair: &str,
    reference_close: f64,
    now_ms: i64,
    cap_bps: f64,
) -> Option<Value> {
    if !network.is_solana()
        || engine::v4_basket::classify_asset_sector(canonical_pair) != AssetSector::Tech
        || crate::feeds::is_us_equity_market_day(now_ms)
    {
        return None;
    }
    let dex_price = rotation_dex_price_for_pair(state, canonical_pair, cap_bps, now_ms)?;
    let max_bps = max_dex_ref_deviation_bps(state);
    let deviation_bps = weekend_tech_open_should_reject(
        network,
        AssetSector::Tech,
        false,
        Some(dex_price),
        reference_close,
        max_bps,
    )?;
    Some(json!({
        "dexPrice": dex_price,
        "referenceClose": reference_close,
        "deviationBps": deviation_bps,
        "maxDeviationBps": max_bps,
        "marketOpen": false,
    }))
}

/// Chạy một chu kỳ V4.2 Daily Rotation tại thời điểm `now_ms` (hàm đồng bộ, nhận sẵn context thực thi
/// để test mock không cần mạng thật).
///
/// Luồng:
/// 1. Kiểm allowlist / kill switch / RecoveryGate như mọi tick V4.
/// 2. Dựng daily series từ cache/feed (`daily_candles_cached`: OKX 1Dutc Crypto + Yahoo 1D Tech) cho các
///    signal symbol đã map qua `engine::v4_symbol_map`; align + indicators bằng chính
///    `engine::v4_rotation::{align_daily_series, compute_indicators}`.
/// 3. Đến ngày rebalance `(utc_day_index - 6) % rebalance_days == 0` (dời ngày nếu rổ Tech đóng cửa):
///    gọi `engine::v4_portfolio::compute_rotation_plan_with_vol` với `realized_port_vol_20d` từ equity
///    history, áp dụng `min_weight_delta = 0.05` (target=0 luôn thoát), lưu `last_rebalance_day_index`.
/// 4. Ngày thường: Daily Cash Shield (`close <= ema50` hoặc stale >36h Crypto / >5 ngày Tech) ⇒
///    `PROTECTIVE_EXIT` leo thang slippage 50 → 100 → 200 bps.
/// 5. Signal Tech không có exec pair trên mạng hiện tại ⇒ ghi `EXEC_PAIR_UNAVAILABLE_ON_NETWORK`, bỏ qua.
pub fn run_v4_rotation_tick_at<T: SolanaTransport>(
    state: &AppState,
    sol_client: Option<&SolanaChainClient<T>>,
    exec_ctx: &mut ExecutionContext<'_, T>,
    now_ms: i64,
) -> Result<(V4TickOutcome, Option<String>), String> {
    let data_dir = state.data_dir();
    std::fs::create_dir_all(&data_dir)
        .map_err(|e| format!("v4_rotation_mkdir({}): {e}", data_dir.display()))?;
    let db_path = state.db_path();
    let conn = db::open_file(&db_path).map_err(|e| format!("v4_rotation_db_open: {e}"))?;
    db::migrate(&conn).map_err(|e| format!("v4_rotation_db_migrate: {e}"))?;

    let rt = snapshot_runtime_overrides(state);
    let network = rt.network_enum();
    let net_str = network.as_str();
    let exec_mode = resolve_exec_mode(state);
    let sb = SupabaseConfig::from_env_map(&state.env);
    let heartbeat_path = state.heartbeat_file();
    let cap_bps = state.max_feed_deviation_bps(100.0);

    // Cổng allowlist: cặp đang chọn (tradingPair) phải thuộc allowlist của mạng runtime.
    if crate::app::canonical_pair_for_network(net_str, &rt.trading_pair).is_err() {
        let _ = write_heartbeat_atomic(
            &heartbeat_path,
            &json!({
                "strategyVersion": "V4",
                "status": "PAIR_NOT_ALLOWED",
                "network": net_str,
                "pair": rt.trading_pair,
                "mode": exec_mode.as_str(),
                "atMs": now_ms,
            }),
        );
        return Ok((V4TickOutcome::PairNotAllowed(rt.trading_pair.clone()), None));
    }

    if state.kill_switch().halted() {
        let _ = write_heartbeat_atomic(
            &heartbeat_path,
            &json!({
                "strategyVersion": "V4",
                "status": "HALTED",
                "network": net_str,
                "pair": rt.trading_pair,
                "mode": exec_mode.as_str(),
                "atMs": now_ms,
            }),
        );
        sync_supabase_heartbeat(state, sb.as_ref(), network, "HALTED", now_ms);
        return Ok((V4TickOutcome::Halted, None));
    }

    // RecoveryGate chạy mỗi tick — chặn BUY mới khi còn order UNKNOWN/BROADCAST/SIGNED chưa đối soát.
    let chain_reader = V4OrderChainReader::new(Some(state.reader.as_ref()), sol_client);
    let recovery_wallet = env_or_process(state, "WALLET_ADDRESS")
        .filter(|w| !w.trim().is_empty())
        .or_else(|| exec_ctx.sol.as_ref().map(|s| s.keypair.pubkey_base58()));
    let recovery_reader = V4RecoveryChainReader {
        inner: &chain_reader,
        state,
        sol_client,
        wallet: recovery_wallet,
    };
    let recovery = run_v4_recovery_gate(&conn, &recovery_reader, now_ms)?;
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
            "pair": rt.trading_pair,
            "mode": exec_mode.as_str(),
            "entryAllowed": recovery.entry_allowed,
            "unresolvedOrders": recovery.unresolved_order_ids.len(),
            "rotation": "V4.2_DAILY",
            "atMs": now_ms,
        }),
    );
    sync_supabase_heartbeat(state, sb.as_ref(), network, hb_status, now_ms);

    // ── Cấu hình V4.2 (mặc định: rebalance 14 ngày, sector caps Crypto=1/Tech=3, min_weight_delta=0.05,
    // không dd_budget_scale, không halt 23%). ──
    let mut port_cfg = PortfolioConfig::default();
    apply_target_vol_pct_to_portfolio_config(state, &mut port_cfg);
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
    if let Some(rd) = env_or_process(state, ROTATION_REBALANCE_DAYS_ENV)
        .and_then(|s| s.parse::<usize>().ok())
    {
        port_cfg.rebalance_days = rd.clamp(1, 90);
    }
    let rebalance_days = port_cfg.rebalance_days.max(1);
    let min_weight_delta = if port_cfg.min_weight_delta.is_finite() {
        port_cfg.min_weight_delta.max(0.0)
    } else {
        0.05
    };
    let today = utc_day_index(now_ms);
    let last_rebalance = read_runtime_json::<i64>(&conn, LAST_REBALANCE_DAY_INDEX_KEY);
    let pending_raw = read_runtime_json::<i64>(&conn, PENDING_REBALANCE_DAY_INDEX_KEY);
    let pending_effective = pending_raw.filter(|p| last_rebalance.is_none_or(|l| l < *p));
    if pending_raw != pending_effective {
        let _ = db::delete_runtime_config(&conn, PENDING_REBALANCE_DAY_INDEX_KEY);
    }
    let rebalance_candidate =
        rotation_rebalance_candidate(today, rebalance_days, last_rebalance, pending_effective);

    // LIVE: đối soát on-chain TRƯỚC kỳ rebalance (không bao giờ gửi lại lệnh cũ).
    if rebalance_candidate && exec_mode == Mode::Live {
        let reconciliation_pairs =
            reconciliation_pairs_for_network(state, net_str, &rt.trading_pair, Some(&conn));
        let _ = maybe_reconcile_live_rotation(
            state,
            &conn,
            network,
            &reconciliation_pairs,
            exec_mode,
            exec_ctx,
            now_ms,
        );
    }

    // ── Nạp pair_states của mạng hiện tại (key = execution pair) ──
    let mut pair_states: BTreeMap<String, V4PairWorkerState> = BTreeMap::new();
    for (net, pair, ps) in load_v4_portfolio_rows(&conn)? {
        if net.eq_ignore_ascii_case(net_str) {
            pair_states.insert(pair.to_ascii_uppercase(), ps);
        }
    }

    // ── Universe signal symbols + ánh xạ 1-1 qua engine::v4_symbol_map ──
    let mut universe = rotation_universe_signals(state);
    let mut held_signal_to_pair: BTreeMap<String, String> = BTreeMap::new();
    for (pair, ps) in &pair_states {
        if ps.position.is_some() || ps.base_qty > 0.0 {
            let signal = engine::v4_symbol_map::signal_symbol_for_exec_pair(pair, net_str)
                .map(str::to_string)
                .or_else(|| crate::feeds::daily_symbol(pair).ok().map(|ds| ds.symbol))
                .unwrap_or_else(|| pair.clone());
            held_signal_to_pair.insert(signal.clone(), pair.clone());
            if !universe.iter().any(|s| s.eq_ignore_ascii_case(&signal)) {
                universe.push(signal);
            }
        }
    }

    struct LoadedInstrument {
        signal: String,
        sector: AssetSector,
        exec_pair: Option<String>,
        resolve_error: Option<String>,
        ds: Option<crate::feeds::DailySeries>,
    }

    let allowed_pairs = crate::app::allowed_pairs_for_network(net_str);
    let mut loaded: Vec<LoadedInstrument> = Vec::with_capacity(universe.len());
    let mut series: Vec<RotationSeries> = Vec::new();
    for raw_signal in &universe {
        let signal = raw_signal.trim().to_ascii_uppercase();
        if signal.is_empty() || loaded.iter().any(|l| l.signal == signal) {
            continue;
        }
        let sector = engine::v4_basket::classify_asset_sector(&signal);
        let (exec_pair, resolve_error) = if let Some(held_pair) = held_signal_to_pair.get(&signal) {
            (Some(held_pair.clone()), None)
        } else {
            match engine::v4_symbol_map::resolve_exec_pair(&signal, net_str, allowed_pairs) {
                Ok(pair) => (Some(pair.to_string()), None),
                Err(err) => (None, Some(err.to_string())),
            }
        };
        let ds = match state
            .feeds
            .daily_candles_cached(&db_path, &signal, ROTATION_LIVE_DAILY_BARS, now_ms)
        {
            Ok(ds) => {
                if !ds.candles.is_empty() {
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
                Some(ds)
            }
            Err(err) => {
                tracing::warn!(signal = %signal, error = %err, "v4_rotation: daily feed lỗi — coi là stale");
                None
            }
        };
        loaded.push(LoadedInstrument {
            signal,
            sector,
            exec_pair,
            resolve_error,
            ds,
        });
    }

    // ── Single Source of Truth: align + indicators từ engine::v4_rotation ──
    let matrix = align_daily_series(&series);
    let indicators = compute_indicators(&matrix);
    let last_day = matrix.last_day_index();

    let market_open = rotation_tech_market_open_for_day(&matrix, today, now_ms);
    let should_rebalance = rebalance_candidate && market_open;
    if rebalance_candidate && !market_open && pending_effective.is_none() {
        // Dời ngày vì rổ Tech đóng cửa — nhớ ngày lịch để chạy bù ngày mở kế tiếp.
        write_runtime_json(&conn, PENDING_REBALANCE_DAY_INDEX_KEY, &today, now_ms);
    }

    // ── Dựng PairSnapshot cho compute_rotation_plan_with_vol ──
    let mut instruments: Vec<RotationInstrument> = Vec::with_capacity(loaded.len());
    let mut snapshots: Vec<PairSnapshot> = Vec::with_capacity(loaded.len());
    for item in &loaded {
        let ind = last_day.and_then(|d| indicator_at_day(&matrix, &indicators, &item.signal, d));
        let matrix_stale = match (last_day, matrix.symbol_index(&item.signal)) {
            (Some(d), Some(s)) => matrix
                .is_stale
                .get(d)
                .and_then(|row| row.get(s))
                .copied()
                .unwrap_or(true),
            _ => true,
        };
        let ds_stale = item.ds.as_ref().map_or(true, |ds| ds.stale);
        let feed_stale_now = item
            .ds
            .as_ref()
            .and_then(|ds| ds.candles.last().map(|c| c.ts_ms))
            .map_or(true, |ts| crate::feeds::is_daily_stale(item.sector, ts, now_ms));
        let stale = ds_stale || matrix_stale || feed_stale_now;

        let close = ind.map(|i| i.close).unwrap_or(0.0);
        let ema50 = ind.map(|i| i.ema50).unwrap_or(0.0);
        let ret7 = ind.map(|i| i.ret7).unwrap_or(0.0);
        let ret14 = ind.map(|i| i.ret14).unwrap_or(0.0);
        let ret30 = ind.map(|i| i.ret30).unwrap_or(0.0);
        let ret63 = ind.map(|i| i.ret63).unwrap_or(0.0);
        let ret126 = ind.map(|i| i.ret126).unwrap_or(0.0);
        let vol20 = ind.map(|i| i.vol20).unwrap_or(0.0);
        let regime = if close > 0.0 && ema50 > 0.0 && close > ema50 {
            engine::v4_regime::V4Regime::TrendUp
        } else {
            engine::v4_regime::V4Regime::BearShield
        };
        // Thị trường Mỹ mở cửa hôm nay? (Tech: nếu matrix có nến hôm nay thì yêu cầu nến Tech thật;
        // nếu chưa có nến hôm nay thì dùng lịch Thứ 2–Thứ 6 — cuối tuần/ngày lễ Tech đóng cửa).
        let market_open = if item.sector == AssetSector::Tech {
            let today_ms = today.saturating_mul(DAY_MS);
            if let Some(pos) = matrix.days_ms.iter().position(|d| *d == today_ms) {
                matrix
                    .symbol_index(&item.signal)
                    .and_then(|s| matrix.is_market_open.get(pos).and_then(|row| row.get(s)).copied())
                    .unwrap_or(false)
            } else {
                crate::feeds::is_us_equity_market_day(now_ms)
            }
        } else {
            true
        };
        let ps_opt = item
            .exec_pair
            .as_ref()
            .and_then(|pair| pair_states.get(&pair.to_ascii_uppercase()));
        let has_position = ps_opt.map(|ps| ps.position.is_some()).unwrap_or(false);
        let current_notional_usd = ps_opt
            .map(|ps| rotation_position_value(ps, close))
            .unwrap_or(0.0);
        snapshots.push(PairSnapshot {
            pair: item.signal.clone(),
            network: net_str.to_string(),
            r7d: ret7,
            r14d: ret14,
            r30d: ret30,
            annualized_vol: vol20,
            regime,
            regime_prob: 1.0,
            is_open: has_position,
            current_notional_usd,
            sector: item.sector,
            close_1d: close,
            ema50_1d: ema50,
            ret_7d: ret7,
            ret_14d: ret14,
            ret_30d: ret30,
            ret_63d: ret63,
            ret_126d: ret126,
            ann_vol_20d: vol20,
            is_stale: stale,
        });
        instruments.push(RotationInstrument {
            signal: item.signal.clone(),
            sector: item.sector,
            exec_pair: item.exec_pair.clone(),
            resolve_error: item.resolve_error.clone(),
            stale,
            market_open,
            close,
            ema50,
            vol20,
        });
    }

    // ── Portfolio equity dùng chung từ pair_states + giá đóng cửa ngày + equity history ──
    let stored_init = db::get_runtime_config(&conn, "v4_portfolio_initial_equity_usd")
        .ok()
        .flatten()
        .and_then(|r| serde_json::from_str::<f64>(&r.value_json).ok())
        .filter(|v| v.is_finite() && *v > 0.0);
    let env_init = state
        .env_f64("INITIAL_CAPITAL_USD")
        .filter(|v| v.is_finite() && *v > 0.0);
    let row_init = pair_states
        .values()
        .map(|ps| ps.initial_equity_usd)
        .find(|v| v.is_finite() && *v > 0.0 && (*v - DEFAULT_INITIAL_EQUITY_USD).abs() > 1e-6);
    let base_capital_usd = stored_init
        .or(env_init)
        .or(row_init)
        .unwrap_or(DEFAULT_INITIAL_EQUITY_USD);
    let portfolio_equity_usd =
        compute_portfolio_equity_usd(&pair_states, &instruments, base_capital_usd);
    let stored_peak = db::get_runtime_config(&conn, PORTFOLIO_PEAK_KEY)
        .ok()
        .flatten()
        .and_then(|r| serde_json::from_str::<f64>(&r.value_json).ok())
        .filter(|v| v.is_finite() && *v > 0.0);
    let portfolio_peak_equity_usd = stored_peak
        .unwrap_or(base_capital_usd)
        .max(base_capital_usd)
        .max(portfolio_equity_usd);
    if stored_peak.is_none_or(|prev| (portfolio_peak_equity_usd - prev).abs() > 1e-6) {
        let _ = db::set_runtime_config(
            &conn,
            PORTFOLIO_PEAK_KEY,
            &format!("{portfolio_peak_equity_usd:.6}"),
            now_ms,
        );
    }
    // realized_port_vol_20d từ equity history ngày (cùng công thức engine::v4_rotation).
    let equity_closes = record_live_portfolio_equity_day(&conn, now_ms, portfolio_equity_usd);
    let realized_port_vol = realized_portfolio_vol_from_equity_closes(&equity_closes);

    // ── Single Source of Truth: cùng hàm compute_rotation_plan_with_vol với backtest V4.2 ──
    let plan = engine::v4_portfolio::compute_rotation_plan_with_vol(
        &snapshots,
        portfolio_equity_usd,
        portfolio_peak_equity_usd,
        realized_port_vol,
        &port_cfg,
    );

    let mut filled_any = false;
    let mut alert_msg: Option<String> = None;
    let mut action_label = String::new();
    let mut reason_label = String::new();
    let max_gas_usd = rt.max_gas_usd;

    if should_rebalance {
        // Phase 3.2: backup DB an toàn trước mỗi kỳ rebalance (lỗi/không có file không chặn rebalance).
        match db::backup_database(&db_path, &state.data_dir(), now_ms) {
            Ok(Some(path)) => tracing::info!(backup = %path.display(), "v4_rotation: DB backup trước rebalance"),
            Ok(None) => {}
            Err(err) => tracing::warn!(error = %err, "v4_rotation: DB backup lỗi — tiếp tục rebalance an toàn"),
        }
        // Chỉ đánh dấu kỳ rebalance hoàn tất khi MỌI chân lệnh cần thực thi đều khớp; chân bị từ chối/
        // lỗi sẽ được retry ở tick kế tiếp trong cùng ngày/chu kỳ (không đợi 14 ngày sau).
        let mut rebalance_all_legs_ok = true;
        let mut planned_actions: Vec<(usize, String, RotationWeightAction)> = Vec::new();
        for (idx, info) in instruments.iter().enumerate() {
            let target_w = plan
                .allocations
                .iter()
                .find(|a| a.pair.eq_ignore_ascii_case(&info.signal))
                .map(|a| {
                    if a.selected || a.target_weight > 0.0 {
                        a.target_weight.max(0.0)
                    } else {
                        0.0
                    }
                })
                .unwrap_or(0.0);

            let Some(exec_pair) = info.exec_pair.clone() else {
                // Không có execution pair trên mạng hiện tại (vd Tech trên Arbitrum) ⇒ tín hiệu mua
                // bị bỏ qua an toàn, ghi rõ EXEC_PAIR_UNAVAILABLE_ON_NETWORK, không đặt nhầm mã.
                if matches!(
                    rotation_weight_action(target_w, 0.0, min_weight_delta),
                    RotationWeightAction::Buy(_)
                ) {
                    record_unavailable_exec_pair_event(
                        &conn,
                        net_str,
                        &info.signal,
                        info.sector,
                        info.resolve_error
                            .as_deref()
                            .unwrap_or("EXEC_PAIR_UNAVAILABLE_ON_NETWORK"),
                        target_w,
                        today,
                        now_ms,
                    );
                    if action_label.is_empty() {
                        action_label = engine::v4_symbol_map::EXEC_PAIR_UNAVAILABLE_ON_NETWORK
                            .to_string();
                        reason_label = format!("{} {}", info.signal, info.sector.as_str());
                    }
                }
                continue;
            };
            let key = exec_pair.to_ascii_uppercase();
            let ps = pair_states.entry(key).or_default();
            let current_value = rotation_position_value(ps, info.close);
            let current_w = if portfolio_equity_usd > 0.0 {
                current_value / portfolio_equity_usd
            } else {
                0.0
            };
            let action = rotation_weight_action(target_w, current_w, min_weight_delta);
            if matches!(action, RotationWeightAction::Skip) {
                continue;
            }
            planned_actions.push((idx, exec_pair, action));
        }

        // Pha 1: TOÀN BỘ Exit/Sell trước để thu hồi USDT (LIVE không bị thiếu tiền khi mua).
        for (idx, exec_pair, action) in &planned_actions {
            let info = &instruments[*idx];
            let key = exec_pair.to_ascii_uppercase();
            let ps = pair_states.entry(key).or_default();
            let price = if info.close > 0.0 {
                info.close
            } else {
                ps.position
                    .map(|p| p.entry_price)
                    .filter(|p| p.is_finite() && *p > 0.0)
                    .unwrap_or(0.0)
            };
            let (qty, reason) = match *action {
                RotationWeightAction::Exit => {
                    let qty = rotation_position_qty(ps);
                    let reason = if info.stale {
                        "STALE_DATA_EXIT"
                    } else {
                        "ROTATION_REBALANCE_EXIT"
                    };
                    (qty, reason)
                }
                RotationWeightAction::Sell(delta_w) => {
                    let held_qty = rotation_position_qty(ps);
                    let notional_to_sell = (delta_w * portfolio_equity_usd).max(0.0);
                    let qty = if price > 0.0 {
                        (notional_to_sell / price).min(held_qty)
                    } else {
                        held_qty
                    };
                    let reason = if info.stale {
                        "STALE_DATA_EXIT"
                    } else {
                        "ROTATION_REBALANCE_TRIM"
                    };
                    (qty, reason)
                }
                _ => continue,
            };
            let cid = format!("v4-rot-{net_str}-{exec_pair}-{today}-SELL-{now_ms}");
            let outcome = rotation_execute_sell(
                state,
                &conn,
                sb.as_ref(),
                network,
                net_str,
                exec_mode,
                exec_ctx,
                max_gas_usd,
                cap_bps,
                now_ms,
                &info.signal,
                exec_pair,
                ps,
                qty,
                price,
                reason,
                cid,
            );
            if outcome.filled {
                filled_any = true;
            }
            // Chân bị từ chối/lỗi (RECOVERY_BLOCKED, LOW_GAS_BALANCE, WEEKEND_PRICE_DEVIATION, lỗi
            // execution…) ⇒ kỳ rebalance CHƯA hoàn tất để retry ở tick kế tiếp; bỏ qua các skip có
            // chủ đích của bộ lập kế hoạch (dưới ngưỡng lệnh / không có vị thế để bán).
            if !outcome.filled
                && !matches!(
                    outcome.action.as_str(),
                    "PORTFOLIO_CAP_SKIP" | "NO_POSITION"
                )
            {
                rebalance_all_legs_ok = false;
            }
            if outcome.alert.is_some() {
                alert_msg = outcome.alert.clone();
            }
            if action_label.is_empty() || outcome.filled {
                action_label = outcome.action.clone();
                reason_label = outcome.reason.clone();
            }
            db::save_pair_state(&conn, net_str, exec_pair, ps, now_ms)
                .map_err(|e| format!("v4_rotation_save_pair_state: {e}"))?;
        }

        // Pha 2: chỉ mua sau khi mọi chân bán/exit đã xử lý.
        for (idx, exec_pair, action) in &planned_actions {
            let RotationWeightAction::Buy(delta_w) = *action else {
                continue;
            };
            let info = &instruments[*idx];
            let key = exec_pair.to_ascii_uppercase();
            let ps = pair_states.entry(key).or_default();
            let notional = (delta_w * portfolio_equity_usd).max(0.0);
            let price = if info.close > 0.0 {
                info.close
            } else {
                ps.position
                    .map(|p| p.entry_price)
                    .filter(|p| p.is_finite() && *p > 0.0)
                    .unwrap_or(0.0)
            };
            let outcome = rotation_execute_buy(
                state,
                &conn,
                sb.as_ref(),
                network,
                net_str,
                exec_mode,
                exec_ctx,
                max_gas_usd,
                cap_bps,
                now_ms,
                today,
                &info.signal,
                info.sector,
                exec_pair,
                ps,
                notional,
                price,
                info.stale,
                info.market_open,
                recovery.entry_allowed,
            );
            if outcome.filled {
                filled_any = true;
            }
            if !outcome.filled
                && !matches!(
                    outcome.action.as_str(),
                    "PORTFOLIO_CAP_SKIP" | "NO_POSITION"
                )
            {
                rebalance_all_legs_ok = false;
            }
            if outcome.alert.is_some() {
                alert_msg = outcome.alert.clone();
            }
            if action_label.is_empty() || outcome.filled {
                action_label = outcome.action.clone();
                reason_label = outcome.reason.clone();
            }
            db::save_pair_state(&conn, net_str, exec_pair, ps, now_ms)
                .map_err(|e| format!("v4_rotation_save_pair_state: {e}"))?;
        }

        if rebalance_all_legs_ok {
            // Idempotency: lưu ngày rebalance đã chạy ⇒ restart cùng ngày UTC không chạy lại.
            write_runtime_json(&conn, LAST_REBALANCE_DAY_INDEX_KEY, &today, now_ms);
            let _ = db::delete_runtime_config(&conn, PENDING_REBALANCE_DAY_INDEX_KEY);
            if plan.alerts.iter().any(|a| a == "PORTFOLIO_DD_LIMIT") {
                let _ = db::insert_event(
                    &conn,
                    now_ms,
                    "PORTFOLIO_DD_LIMIT",
                    &json!({
                        "network": net_str,
                        "portfolioDd": plan.portfolio_dd,
                        "maxPortfolioDd": port_cfg.max_portfolio_dd,
                        "action": "ALERT_ONLY_NO_HALT",
                    })
                    .to_string(),
                );
            }
        } else {
            // Chân lỗi ⇒ nhớ ngày lịch để retry kể cả khi đã qua 00:00 UTC (hết ngày lịch rebalance).
            if pending_effective.is_none() {
                write_runtime_json(&conn, PENDING_REBALANCE_DAY_INDEX_KEY, &today, now_ms);
            }
            reason_label = if reason_label.is_empty() {
                "REBALANCE_INCOMPLETE_RETRY_PENDING".to_string()
            } else {
                format!("{reason_label} | REBALANCE_INCOMPLETE_RETRY_PENDING")
            };
        }
        if action_label.is_empty() {
            action_label = if rebalance_all_legs_ok {
                "ROTATION_REBALANCE".to_string()
            } else {
                "ROTATION_REBALANCE_INCOMPLETE".to_string()
            };
            reason_label = format!(
                "day={today} rebalance_days={rebalance_days} min_delta={min_weight_delta:.2} vol_scale={:.2} dd_scale={:.2} breadth_scale={:.2}",
                plan.vol_scale, plan.dd_scale, plan.breadth_scale
            );
        }
    } else {
        // Daily Cash Shield mỗi chu kỳ cho mọi vị thế đang mở của mạng runtime.
        let held_pairs: Vec<String> = pair_states
            .iter()
            .filter(|(_, ps)| ps.position.is_some())
            .map(|(pair, _)| pair.clone())
            .collect();
        for pair in held_pairs {
            let info_opt = instruments
                .iter()
                .find(|i| i.exec_pair.as_deref() == Some(pair.as_str()));
            let signal = info_opt
                .map(|i| i.signal.clone())
                .or_else(|| {
                    engine::v4_symbol_map::signal_symbol_for_exec_pair(&pair, net_str)
                        .map(str::to_string)
                })
                .unwrap_or_else(|| pair.clone());
            let (close, ema50, vol20, is_stale) = match info_opt {
                Some(i) => (i.close, i.ema50, i.vol20, i.stale),
                None => (0.0, 0.0, 0.0, true),
            };
            if !rotation_cash_shield_broken_with_vol(close, ema50, vol20, is_stale) {
                continue;
            }
            let Some(ps) = pair_states.get_mut(&pair) else {
                continue;
            };
            let qty = rotation_position_qty(ps);
            let price = if close > 0.0 {
                close
            } else {
                ps.position
                    .map(|p| p.entry_price)
                    .filter(|p| p.is_finite() && *p > 0.0)
                    .unwrap_or(0.0)
            };
            let reason = if is_stale {
                "STALE_DATA_EXIT"
            } else {
                "CASH_SHIELD_EXIT"
            };
            let cid = format!("v4-rot-{net_str}-{pair}-{today}-EXIT-{now_ms}");
            let outcome = rotation_execute_sell(
                state,
                &conn,
                sb.as_ref(),
                network,
                net_str,
                exec_mode,
                exec_ctx,
                max_gas_usd,
                cap_bps,
                now_ms,
                &signal,
                &pair,
                ps,
                qty,
                price,
                reason,
                cid,
            );
            if outcome.filled {
                filled_any = true;
                action_label = reason.to_string();
                reason_label = format!(
                    "close={close:.4} ema50={ema50:.4} vol20={vol20:.4} stale={is_stale}"
                );
            } else if alert_msg.is_none() {
                alert_msg = outcome.alert.clone();
            }
            db::save_pair_state(&conn, net_str, &pair, ps, now_ms)
                .map_err(|e| format!("v4_rotation_save_pair_state: {e}"))?;
        }
        if action_label.is_empty() {
            action_label = "ROTATION_HOLD".to_string();
            reason_label = if rebalance_candidate && !market_open {
                "TECH_MARKET_CLOSED_DEFERRED".to_string()
            } else {
                "NO_REBALANCE_DUE".to_string()
            };
        }
    }

    // Ghi equity tổng danh mục đúng 1 lần cuối tick (rebalance hoặc cash shield), không ghi equity
    // riêng từng cặp / từng lệnh bán.
    let final_portfolio_equity_usd =
        compute_portfolio_equity_usd(&pair_states, &instruments, base_capital_usd);
    let _ = db::record_equity(&conn, now_ms, final_portfolio_equity_usd);

    let active_pair = rt.trading_pair.to_ascii_uppercase();
    let active_state = pair_states.get(&active_pair).cloned().unwrap_or_default();
    let active_close = instruments
        .iter()
        .find(|i| i.exec_pair.as_deref() == Some(active_pair.as_str()))
        .map(|i| i.close)
        .filter(|v| v.is_finite() && *v > 0.0);
    write_v4_paper_summary_atomic(
        &conn,
        &state.report_path(),
        exec_mode,
        network,
        &rt.trading_pair,
        &active_state,
        state.started_ms,
        now_ms,
        &action_label,
        &reason_label,
        None,
        None,
        active_close,
        None,
    )?;

    Ok((
        V4TickOutcome::Evaluated {
            hour_index: today.max(0) as u64,
            action: action_label,
            filled: filled_any,
        },
        alert_msg,
    ))
}

/// Async wrapper mặc định của worker V4: dựng context thực thi production (PAPER/DRY_RUN/LIVE) rồi
/// chạy một chu kỳ V4.2 Daily Rotation trong `spawn_blocking`.
pub async fn run_v4_rotation_tick(state: &AppState) -> Result<V4TickOutcome, String> {
    let st = state.clone();
    let (outcome, alert_opt) = crate::app::blocking("v4_rotation_tick", move || {
        run_v4_rotation_tick_production(&st)
    })
    .await??;
    if let Some(msg) = alert_opt {
        crate::telegram::send_push_alert(state, &msg).await;
    }
    Ok(outcome)
}

fn run_v4_rotation_tick_production(
    state: &AppState,
) -> Result<(V4TickOutcome, Option<String>), String> {
    let exec_mode = resolve_exec_mode(state);
    let rt = snapshot_runtime_overrides(state);
    let network = rt.network_enum();
    let now_ms = state.now_ms();

    if exec_mode != Mode::Live {
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        return run_v4_rotation_tick_at(
            state,
            state.solana_client.as_deref(),
            &mut ctx,
            now_ms,
        );
    }

    // LIVE chỉ có hiệu lực khi LIVE_CONFIRM=CONFIRM_LIVE (fail-closed).
    let live_confirmed = env_or_process(state, engine::config::LIVE_CONFIRM_ENV)
        .is_some_and(|v| v.trim() == engine::config::LIVE_CONFIRM_VALUE);
    if !live_confirmed {
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        return run_v4_rotation_tick_at(
            state,
            state.solana_client.as_deref(),
            &mut ctx,
            now_ms,
        );
    }

    match network {
        Network::Arbitrum => {
            let Some(ref arb_al) = state.arbitrum_allowlist else {
                let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
                return run_v4_rotation_tick_at(state, state.solana_client.as_deref(), &mut ctx, now_ms);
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
                (Some(s), Some(w)) => w.parse::<Address>().is_ok_and(|addr| addr == s.address()),
                _ => false,
            };
            if let (Some(signer), Some(sender)) =
                (signer_opt.filter(|_| wallet_matches), sender_opt)
            {
                let mut lane_guard = state
                    .arbitrum_nonce_lane
                    .lock()
                    .unwrap_or_else(|e| e.into_inner());
                let lane = lane_guard.get_or_insert_with(|| NonceLane::new(signer.address()));
                let cap_bps = state.max_feed_deviation_bps(100.0);
                let eth_usd = state
                    .feeds
                    .pair_consensus_mid("ETH-USDT", cap_bps, now_ms)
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
                run_v4_rotation_tick_at(state, state.solana_client.as_deref(), &mut ctx, now_ms)
            } else {
                let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
                run_v4_rotation_tick_at(state, state.solana_client.as_deref(), &mut ctx, now_ms)
            }
        }
        Network::Solana => {
            let Some(ref sol_al) = state.solana_allowlist else {
                let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
                return run_v4_rotation_tick_at(state, state.solana_client.as_deref(), &mut ctx, now_ms);
            };
            let Some(ref sol_client) = state.solana_client else {
                let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
                return run_v4_rotation_tick_at(state, state.solana_client.as_deref(), &mut ctx, now_ms);
            };
            let kp_opt = solana_keypair_from_state(state);
            let wallet_matches = match (&kp_opt, env_or_process(state, "WALLET_ADDRESS")) {
                (Some(kp), Some(w)) => kp.assert_matches_wallet(&w).is_ok(),
                _ => false,
            };
            let transport_opt = HttpSolanaTransport::new().ok();
            if let (Some(kp), Some(transport)) = (kp_opt.filter(|_| wallet_matches), transport_opt) {
                let cap_bps = state.max_feed_deviation_bps(100.0);
                let sol_usd = state
                    .feeds
                    .pair_consensus_mid("SOL-USDT", cap_bps, now_ms)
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
                run_v4_rotation_tick_at(state, Some(sol_client.as_ref()), &mut ctx, now_ms)
            } else {
                let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
                run_v4_rotation_tick_at(state, state.solana_client.as_deref(), &mut ctx, now_ms)
            }
        }
    }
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

    #[derive(Clone)]
    struct MockServerState {
        candles_by_pair: BTreeMap<String, MockBarSeries>,
        okx_ticker: f64,
        kraken_ticker: f64,
        /// `true` ⇒ mock trả cả Kraken OHLC (consensus 2 nguồn đồng thuận); mặc định tắt như cũ.
        kraken_candles: bool,
    }

    impl Default for MockServerState {
        fn default() -> Self {
            Self {
                candles_by_pair: BTreeMap::new(),
                okx_ticker: 100.0,
                kraken_ticker: 100.0,
                kraken_candles: false,
            }
        }
    }

    /// Mock server dùng chung cho các test rotation chỉ cần 2 nguồn feed đồng thuận (OKX + Kraken).
    /// Chạy nền suốt tiến trình test; các endpoint nến trả JSON rỗng để worker dùng cache SQLite.
    fn v4_agreed_ticker_base_url() -> &'static str {
        static URL: std::sync::OnceLock<String> = std::sync::OnceLock::new();
        URL.get_or_init(|| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            std::thread::spawn(move || {
                for stream in listener.incoming() {
                    let Ok(mut stream) = stream else {
                        break;
                    };
                    let mut buf = [0u8; 16384];
                    let n = stream.read(&mut buf).unwrap_or(0);
                    if n == 0 {
                        continue;
                    }
                    let req = String::from_utf8_lossy(&buf[..n]).to_string();
                    let target = req
                        .lines()
                        .next()
                        .unwrap_or("")
                        .split_whitespace()
                        .nth(1)
                        .unwrap_or("/");
                    let body = if target.starts_with("/api/v5/market/ticker") {
                        json!({
                            "code": "0",
                            "msg": "",
                            "data": [{ "bidPx": "100.0000", "askPx": "100.0000", "ts": "1700000000000" }]
                        })
                        .to_string()
                    } else if target.starts_with("/0/public/Ticker") {
                        json!({
                            "error": [],
                            "result": { "X": { "b": ["100.0000", "1", "0"], "a": ["100.0000", "1", "0"] } }
                        })
                        .to_string()
                    } else {
                        json!({"code": "1", "msg": "mock-unavailable", "data": []}).to_string()
                    };
                    let resp = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = stream.write_all(resp.as_bytes());
                }
            });
            format!("http://{addr}")
        })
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

                let (status, body) = if target.starts_with("/api/v5/market/ticker") {
                    (
                        "200 OK",
                        json!({
                            "code": "0",
                            "msg": "",
                            "data": [{
                                "bidPx": format!("{:.4}", guard.okx_ticker),
                                "askPx": format!("{:.4}", guard.okx_ticker),
                                "ts": "1700000000000"
                            }]
                        })
                        .to_string(),
                    )
                } else if target.starts_with("/0/public/Ticker") {
                    (
                        "200 OK",
                        json!({
                            "error": [],
                            "result": {
                                "X": {
                                    "b": [format!("{:.4}", guard.kraken_ticker), "1", "0"],
                                    "a": [format!("{:.4}", guard.kraken_ticker), "1", "0"]
                                }
                            }
                        })
                        .to_string(),
                    )
                } else if target.starts_with("/api/v5/market/candles")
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
                    if guard.kraken_candles {
                        let rows: Vec<Value> = series
                            .iter()
                            .map(|(ts, o, h, l, c)| {
                                json!([
                                    (ts / 1000).to_string(),
                                    format!("{o:.4}"),
                                    format!("{h:.4}"),
                                    format!("{l:.4}"),
                                    format!("{c:.4}"),
                                    format!("{:.4}", (o + c) / 2.0),
                                    "150.0",
                                    "0"
                                ])
                            })
                            .collect();
                        ("200 OK", json!({"error": [], "result": {"SOLUSDT": rows}}).to_string())
                    } else {
                        ("200 OK", json!({"error": ["EQuery:Unavailable"]}).to_string())
                    }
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
            wfo_job: Arc::new(tokio::sync::RwLock::new(None)),
            worker_wakeup: Arc::new(tokio::sync::Notify::new()),
            env_path: None,
            security: Arc::new(std::sync::RwLock::new(crate::security::SecurityStatus::default())),
            auth: Arc::new(std::sync::Mutex::new(crate::auth::AuthState::default())),
            mutation_rate: Arc::new(std::sync::Mutex::new(crate::app::MutationRateLimiter::default())),
            auth_exchange_rate: Arc::new(std::sync::Mutex::new(crate::app::MutationRateLimiter::default())),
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

        let state = build_v4_test_state(
            &dir,
            &mock_url,
            &[("NETWORK", "arbitrum"), ("V4_INTRADAY_LEGACY", "1")],
        );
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
        let (outcome, _) = run_v4_worker_tick_with_exec_for::<HttpSolanaTransport>(
            &state,
            None,
            &mut ctx,
            None,
        )
        .unwrap();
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

        let state = build_v4_test_state(
            &dir,
            &mock_url,
            &[("NETWORK", "arbitrum"), ("V4_INTRADAY_LEGACY", "1")],
        );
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
        run_v4_worker_tick(&state).await.unwrap();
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
        run_v4_worker_tick(&state).await.unwrap();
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
                vec!["ETH-USDT".to_string()],
                "{pair} must be rejected/filtered on Arbitrum (fallback SOL-USDT invalid => default ETH-USDT)"
            );
        }
        assert_eq!(crate::app::ARBITRUM_ALLOWED_PAIRS.len(), 2);
        assert_eq!(
            crate::app::ARBITRUM_ALLOWED_PAIRS,
            &["ETH-USDT", "BTC-USDT"]
        );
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

        // Arbitrum: chỉ giữ ETH-USDT/BTC-USDT; các cặp không có token allowlist bị lọc.
        let arb = parse_enabled_pairs_raw(
            Some("ETH-USDT,BTC-USDT,SOL-USDT,ARB-USDT,LINK-USDT,CBBTC-USDT,NVDAX-USDT,SPCX-USDT,ANT-USDT,AAPLX-USDT,TSLAX-USDT,DOGE-USDT,SOL-USDT"),
            "ETH-USDT",
            "arbitrum",
        );
        assert_eq!(
            arb,
            vec!["ETH-USDT".to_string(), "BTC-USDT".to_string()]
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
            Some("ETH-USDT"),
            "BTC-USDT",
            "arbitrum",
        );
        assert_eq!(arb.first().map(String::as_str), Some("BTC-USDT"));
        assert_eq!(arb.len(), 2);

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

    #[test]
    fn live_portfolio_summary_uses_daily_cache_for_v4_2_four_horizon_rs() {
        let dir = std::env::temp_dir().join(format!("ath-v4-live-rs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            "http://127.0.0.1:9",
            &[
                ("NETWORK", "solana"),
                ("ENABLED_PAIRS", "CBBTC-USDT,NVDAX-USDT"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        let last_day = utc_day_index(state.now_ms()) - 1;
        // Cache nến 1D (cùng key worker dùng: signal symbol BTC-USDT / NVDA).
        seed_daily_series(&conn, "BTC-USDT", last_day, 200, 100.0, 0.0025, 0.02);
        seed_daily_series(&conn, "NVDA", last_day, 200, 80.0, 0.0030, 0.02);

        let summary =
            compute_live_portfolio_summary(&state, Some(&conn), "solana", "CBBTC-USDT", None)
                .unwrap();
        let expected_rs = |p0: f64, drift: f64, osc: f64| -> (f64, f64) {
            let closes: Vec<f64> = (0..200usize)
                .map(|i| {
                    p0 * (1.0 + drift).powf(i as f64)
                        * (1.0 + osc * ((i as f64) * 0.9).sin())
                })
                .collect();
            let r = |n| daily_return_lookback(&closes, n);
            let rs_v42 = 0.25 * (r(14) + r(30) + r(63) + r(126));
            let rs_legacy = 0.2 * r(7) + 0.3 * r(14) + 0.5 * r(30);
            (rs_v42, rs_legacy)
        };
        let (expected_btc_rs, legacy_btc_rs) = expected_rs(100.0, 0.0025, 0.02);
        let (expected_nvda_rs, legacy_nvda_rs) = expected_rs(80.0, 0.0030, 0.02);
        assert!(
            (expected_btc_rs - legacy_btc_rs).abs() > 1e-6,
            "fixture phải phân biệt RS V4.2 với legacy"
        );
        assert!((expected_nvda_rs - legacy_nvda_rs).abs() > 1e-6);
        let btc_alloc = summary
            .rotation_plan
            .allocations
            .iter()
            .find(|a| a.pair == "CBBTC-USDT")
            .expect("CBBTC-USDT allocation");
        let nvda_alloc = summary
            .rotation_plan
            .allocations
            .iter()
            .find(|a| a.pair == "NVDAX-USDT")
            .expect("NVDAX-USDT allocation");
        assert!(
            (btc_alloc.relative_strength - expected_btc_rs).abs() < 1e-9,
            "CBBTC-USDT RS={} phải khớp RS 4 khung V4.2={} (legacy={})",
            btc_alloc.relative_strength,
            expected_btc_rs,
            legacy_btc_rs
        );
        assert!(
            (nvda_alloc.relative_strength - expected_nvda_rs).abs() < 1e-9,
            "NVDAX-USDT RS={} phải khớp RS 4 khung V4.2={}",
            nvda_alloc.relative_strength,
            expected_nvda_rs
        );
        let _ = std::fs::remove_dir_all(&dir);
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
                run_v4_worker_tick_with_exec_for::<HttpSolanaTransport>(&state, None, &mut ctx, None)
                    .unwrap();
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
        /// `wrapAndUnwrapSol` của mỗi lần gọi /v6/swap.
        swap_wrap_flags: Mutex<Vec<bool>>,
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
                st.swap_wrap_flags.lock().unwrap().push(
                    body.get("wrapAndUnwrapSol")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                );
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

        // (1) Hai lần đầu revert do trượt giá, lần 3 (200 bps) khớp ⇒ đã thoát về USDT.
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

    // ═════════════════════ V4.2 Daily Rotation + Startup Reconciliation tests ═════════════════════

    const TEST_REBALANCE_DAY: i64 = 19_732; // 2024-01-10 (Thứ 4 UTC): (19732 - 6) % 14 == 0
    const TEST_HOUR_MS: i64 = 3_600_000;

    fn test_day_noon_ms(day_index: i64) -> i64 {
        day_index * DAY_MS + 12 * TEST_HOUR_MS
    }

    fn seed_daily_series(
        conn: &Connection,
        symbol: &str,
        last_day: i64,
        days: usize,
        p0: f64,
        drift: f64,
        osc: f64,
    ) {
        let first = last_day - (days as i64 - 1);
        let bars: Vec<db::CachedCandle> = (0..days)
            .map(|i| {
                let day = first + i as i64;
                let px = p0 * (1.0 + drift).powf(i as f64)
                    * (1.0 + osc * ((i as f64) * 0.9).sin());
                db::CachedCandle {
                    ts: day * DAY_MS,
                    open: px,
                    high: px * 1.002,
                    low: px * 0.998,
                    close: px,
                    volume: 1_000.0,
                }
            })
            .collect();
        db::upsert_daily_candles_cache(conn, symbol, &bars, last_day * DAY_MS).unwrap();
    }

    fn append_daily_bar(conn: &Connection, symbol: &str, day: i64, close: f64) {
        let bar = db::CachedCandle {
            ts: day * DAY_MS,
            open: close,
            high: close * 1.002,
            low: close * 0.998,
            close,
            volume: 1_000.0,
        };
        db::upsert_daily_candles_cache(conn, symbol, &[bar], day * DAY_MS).unwrap();
    }

    fn count_orders(conn: &Connection) -> i64 {
        conn.query_row("SELECT COUNT(*) FROM orders", [], |r| r.get(0))
            .unwrap()
    }

    fn orders_by_pair(conn: &Connection) -> Vec<(String, String, f64)> {
        let mut stmt = conn
            .prepare("SELECT pair, side, CAST(amount_in AS REAL) FROM orders ORDER BY created_ms, id")
            .unwrap();
        stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .filter_map(Result::ok)
            .collect()
    }

    #[test]
    fn rotation_schedule_weight_delta_and_cash_shield_contracts() {
        assert!(rotation_is_schedule_day(TEST_REBALANCE_DAY, 14));
        assert!(!rotation_is_schedule_day(TEST_REBALANCE_DAY + 1, 14));
        assert_eq!(
            scheduled_rotation_rebalance_day(TEST_REBALANCE_DAY, 14),
            TEST_REBALANCE_DAY
        );
        assert_eq!(
            scheduled_rotation_rebalance_day(TEST_REBALANCE_DAY + 8, 14),
            TEST_REBALANCE_DAY
        );
        assert!(rotation_rebalance_candidate(TEST_REBALANCE_DAY, 14, None, None));
        assert!(!rotation_rebalance_candidate(TEST_REBALANCE_DAY + 1, 14, None, None));
        assert!(!rotation_rebalance_candidate(
            TEST_REBALANCE_DAY,
            14,
            Some(TEST_REBALANCE_DAY),
            None
        ));
        assert!(rotation_rebalance_candidate(
            TEST_REBALANCE_DAY + 14,
            14,
            Some(TEST_REBALANCE_DAY),
            None
        ));
        // Ngày lịch bị dời vì đóng cửa: chạy bù ngày mở kế tiếp qua pending.
        assert!(rotation_rebalance_candidate(
            TEST_REBALANCE_DAY + 1,
            14,
            None,
            Some(TEST_REBALANCE_DAY)
        ));
        assert!(!rotation_rebalance_candidate(
            TEST_REBALANCE_DAY + 1,
            14,
            Some(TEST_REBALANCE_DAY),
            Some(TEST_REBALANCE_DAY)
        ));

        // min_weight_delta = 0.05: target=0 luôn thoát; |delta| <= 5% bỏ qua.
        assert_eq!(
            rotation_weight_action(0.0, 0.30, 0.05),
            RotationWeightAction::Exit
        );
        assert_eq!(
            rotation_weight_action(0.0, 0.0, 0.05),
            RotationWeightAction::Skip
        );
        assert_eq!(
            rotation_weight_action(0.35, 0.30, 0.05),
            RotationWeightAction::Skip
        );
        assert_eq!(
            rotation_weight_action(0.30, 0.35, 0.05),
            RotationWeightAction::Skip
        );
        match rotation_weight_action(0.36, 0.30, 0.05) {
            RotationWeightAction::Buy(d) => assert!((d - 0.06).abs() < 1e-9),
            other => panic!("expected Buy(0.06), got {other:?}"),
        }
        match rotation_weight_action(0.24, 0.30, 0.05) {
            RotationWeightAction::Sell(d) => assert!((d - 0.06).abs() < 1e-9),
            other => panic!("expected Sell(0.06), got {other:?}"),
        }
        match rotation_weight_action(0.24, 0.30, 0.0500001) {
            RotationWeightAction::Sell(d) => assert!((d - 0.06).abs() < 1e-9),
            other => panic!("expected Sell(0.06), got {other:?}"),
        }

        // Cash Shield: close <= ema50 hoặc stale ⇒ thoát.
        assert!(rotation_cash_shield_broken(99.0, 100.0, false));
        assert!(rotation_cash_shield_broken(100.0, 100.0, false));
        assert!(rotation_cash_shield_broken(101.0, 100.0, true));
        assert!(!rotation_cash_shield_broken(101.0, 100.0, false));
        assert!(rotation_cash_shield_broken(0.0, 0.0, false));
        // V4.2 đủ điều kiện giống backtest: vol20 <= 0 / không hữu hạn cũng là gãy Cash Shield.
        assert!(rotation_cash_shield_broken_with_vol(101.0, 100.0, 0.0, false));
        assert!(rotation_cash_shield_broken_with_vol(101.0, 100.0, f64::NAN, false));
        assert!(rotation_cash_shield_broken_with_vol(101.0, 100.0, -0.1, false));
        assert!(!rotation_cash_shield_broken_with_vol(101.0, 100.0, 0.20, false));
    }

    #[test]
    fn rotation_tech_market_open_defers_weekends_and_closed_holidays() {
        let bar = |day: i64, close: f64| CandleBar {
            ts_ms: day * DAY_MS,
            open: close,
            high: close,
            low: close,
            close,
            volume: 1.0,
        };
        // Crypto-only: không bao giờ bị chặn bởi lịch chứng khoán Mỹ (kể cả cuối tuần).
        let crypto_only = align_daily_series(&[RotationSeries {
            symbol: "BTC-USDT".to_string(),
            candles: vec![bar(TEST_REBALANCE_DAY - 1, 100.0)],
        }]);
        assert!(rotation_tech_market_open_for_day(
            &crypto_only,
            TEST_REBALANCE_DAY + 3,
            test_day_noon_ms(TEST_REBALANCE_DAY + 3)
        ));

        // Có Tech, matrix chưa có nến của hôm nay ⇒ dùng lịch Mon-Fri.
        let tech_matrix = align_daily_series(&[RotationSeries {
            symbol: "NVDA".to_string(),
            candles: vec![bar(TEST_REBALANCE_DAY - 1, 100.0)],
        }]);
        assert!(rotation_tech_market_open_for_day(
            &tech_matrix,
            TEST_REBALANCE_DAY,
            test_day_noon_ms(TEST_REBALANCE_DAY)
        ));
        let saturday = TEST_REBALANCE_DAY + 3; // Thứ 7
        assert!(!rotation_tech_market_open_for_day(
            &tech_matrix,
            saturday,
            test_day_noon_ms(saturday)
        ));

        // Matrix có ngày hôm nay nhưng không có nến Tech (ngày lễ) ⇒ đóng cửa.
        let holiday_matrix = align_daily_series(&[
            RotationSeries {
                symbol: "BTC-USDT".to_string(),
                candles: vec![
                    bar(TEST_REBALANCE_DAY - 1, 100.0),
                    bar(TEST_REBALANCE_DAY, 101.0),
                ],
            },
            RotationSeries {
                symbol: "NVDA".to_string(),
                candles: vec![bar(TEST_REBALANCE_DAY - 1, 100.0)],
            },
        ]);
        assert!(!rotation_tech_market_open_for_day(
            &holiday_matrix,
            TEST_REBALANCE_DAY,
            test_day_noon_ms(TEST_REBALANCE_DAY)
        ));

        // Ngày lễ Mỹ trong tuần (2024-07-04, Thứ 5) khi matrix chưa có nến hôm nay ⇒ fallback lịch
        // NYSE phải trả đóng cửa (không chỉ Mon-Fri).
        let us_holiday = 19_908_i64; // 2024-07-04 UTC
        assert!(!rotation_tech_market_open_for_day(
            &tech_matrix,
            us_holiday,
            test_day_noon_ms(us_holiday)
        ));
        // Ngày thường kế tiếp (2024-07-05, Thứ 6) vẫn mở.
        assert!(rotation_tech_market_open_for_day(
            &tech_matrix,
            us_holiday + 1,
            test_day_noon_ms(us_holiday + 1)
        ));
    }

    #[test]
    fn rotation_worker_defers_on_us_holiday_and_runs_next_open_day() {
        let holiday = 19_908_i64; // 2024-07-04 (Thứ 5, Independence Day)
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-rot-holiday-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[
                ("NETWORK", "solana"),
                ("V4_REBALANCE_DAYS", "1"),
                ("V4_ROTATION_SYMBOLS", "BTC-USDT,NVDA"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        seed_daily_series(&conn, "BTC-USDT", holiday - 1, 200, 100.0, 0.011, 0.010);
        seed_daily_series(&conn, "NVDA", holiday - 1, 200, 80.0, 0.010, 0.015);
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();

        let (out1, _) = run_v4_rotation_tick_at::<HttpSolanaTransport>(
            &state,
            None,
            &mut ctx,
            test_day_noon_ms(holiday),
        )
        .unwrap();
        let action1 = match out1 {
            V4TickOutcome::Evaluated { action, filled, .. } => {
                assert!(!filled);
                action
            }
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(count_orders(&conn), 0, "ngày lễ Mỹ đóng cửa ⇒ không rebalance");
        assert_eq!(action1, "ROTATION_HOLD");
        assert_eq!(
            read_runtime_json::<i64>(&conn, PENDING_REBALANCE_DAY_INDEX_KEY),
            Some(holiday)
        );
        assert_eq!(
            read_runtime_json::<i64>(&conn, LAST_REBALANCE_DAY_INDEX_KEY),
            None
        );

        // Ngày mở kế tiếp (Thứ 6): chạy bù rebalance.
        let btc_last = db::load_daily_candles_cache(&conn, "BTC-USDT", 1)
            .unwrap()
            .last()
            .unwrap()
            .close;
        append_daily_bar(&conn, "BTC-USDT", holiday, btc_last * 1.01);
        let friday = holiday + 1;
        let (out2, _) = run_v4_rotation_tick_at::<HttpSolanaTransport>(
            &state,
            None,
            &mut ctx,
            test_day_noon_ms(friday),
        )
        .unwrap();
        assert!(matches!(out2, V4TickOutcome::Evaluated { filled: true, .. }));
        assert_eq!(count_orders(&conn), 2, "ngày mở kế tiếp phải chạy bù rebalance");
        assert_eq!(
            read_runtime_json::<i64>(&conn, LAST_REBALANCE_DAY_INDEX_KEY),
            Some(friday)
        );
        assert_eq!(
            read_runtime_json::<i64>(&conn, PENDING_REBALANCE_DAY_INDEX_KEY),
            None
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_cash_shield_exits_position_when_vol20_is_zero_like_backtest() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-rot-vol0-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[("NETWORK", "solana"), ("V4_ROTATION_SYMBOLS", "BTC-USDT")],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        let last_day = TEST_REBALANCE_DAY;
        // 150 ngày tăng nhẹ rồi 50 ngày đi ngang ⇒ close > EMA50 nhưng vol20 = 0.
        let first = last_day - 199;
        let bars: Vec<db::CachedCandle> = (0..200i64)
            .map(|i| {
                let px = if i < 150 {
                    100.0 * 1.005_f64.powf(i as f64)
                } else {
                    100.0 * 1.005_f64.powf(149.0)
                };
                db::CachedCandle {
                    ts: (first + i) * DAY_MS,
                    open: px,
                    high: px * 1.001,
                    low: px * 0.999,
                    close: px,
                    volume: 1_000.0,
                }
            })
            .collect();
        let last_close = bars.last().unwrap().close;
        db::upsert_daily_candles_cache(&conn, "BTC-USDT", &bars, last_day * DAY_MS).unwrap();
        db::save_pair_state(
            &conn,
            "solana",
            "CBBTC-USDT",
            &open_position_state(1.0, last_close),
            last_day * DAY_MS,
        )
        .unwrap();
        let now_ms = test_day_noon_ms(TEST_REBALANCE_DAY + 1);
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        let (outcome, _) =
            run_v4_rotation_tick_at::<HttpSolanaTransport>(&state, None, &mut ctx, now_ms).unwrap();
        assert!(
            matches!(outcome, V4TickOutcome::Evaluated { filled: true, .. }),
            "vol20=0 phải kích hoạt Cash Shield như backtest: {outcome:?}"
        );
        let ps: V4PairWorkerState = db::load_pair_state(&conn, "solana", "CBBTC-USDT").unwrap();
        assert!(ps.position.is_none(), "vị thế vol20=0 phải bị thoát");
        assert!(
            list_events(&conn)
                .iter()
                .any(|(e, p)| e == "V4_EXIT" && p["reason"] == "CASH_SHIELD_EXIT"),
            "phải có event V4_EXIT CASH_SHIELD_EXIT"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_worker_rebalances_v4_2_schedule_caps_idempotency_and_cash_shield() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-rot-worker-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let now1 = test_day_noon_ms(TEST_REBALANCE_DAY);
        let state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[
                ("NETWORK", "solana"),
                ("V4_ROTATION_SYMBOLS", "BTC-USDT,SOL-USDT,NVDA"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();

        // 200 nến 1D kết thúc ngày hôm qua (19731): BTC mạnh nhất, SOL thứ 2, NVDA Tech.
        seed_daily_series(&conn, "BTC-USDT", TEST_REBALANCE_DAY - 1, 200, 100.0, 0.012, 0.010);
        seed_daily_series(&conn, "SOL-USDT", TEST_REBALANCE_DAY - 1, 200, 50.0, 0.008, 0.010);
        seed_daily_series(&conn, "NVDA", TEST_REBALANCE_DAY - 1, 200, 80.0, 0.010, 0.015);

        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        let (outcome, _) =
            run_v4_rotation_tick_at::<HttpSolanaTransport>(&state, None, &mut ctx, now1).unwrap();
        assert!(
            matches!(outcome, V4TickOutcome::Evaluated { filled: true, .. }),
            "rebalance V4.2 phải mở được vị thế PAPER: {outcome:?}"
        );

        // Đúng lịch: lưu last_rebalance_day_index.
        let last_day: i64 =
            read_runtime_json(&conn, LAST_REBALANCE_DAY_INDEX_KEY).expect("last_rebalance");
        assert_eq!(last_day, TEST_REBALANCE_DAY);
        // Phase 3.2: backup DB trước rebalance vào <DATA_DIR>/backups/argx-YYYYMMDD.db.
        let backup_path = state
            .data_dir()
            .join(db::BACKUP_DIR_NAME)
            .join(format!("argx-{}.db", db::utc_date_compact(now1)));
        assert!(
            backup_path.is_file(),
            "rebalance phải tạo backup DB: {}",
            backup_path.display()
        );
        assert!(db::open_file(&backup_path).is_ok(), "backup DB phải mở được");

        // Sector cap Crypto=1: BTC thắng SOL ⇒ chỉ CBBTC-USDT được mua, SOL-USDT không có lệnh.
        let orders = orders_by_pair(&conn);
        assert_eq!(orders.len(), 2, "chỉ 2 lệnh mua (1 crypto + 1 tech): {orders:?}");
        assert!(orders.iter().all(|(_, side, _)| side == "BUY"));
        assert!(orders.iter().any(|(pair, _, _)| pair == "CBBTC-USDT"));
        assert!(orders.iter().any(|(pair, _, _)| pair == "NVDAX-USDT"));
        assert!(!orders.iter().any(|(pair, _, _)| pair == "SOL-USDT"));
        for (pair, _, notional) in &orders {
            // V4.2 plan: max_pair_weight 0.40, total_scale 0.95 ⇒ mỗi chân 0.38 * $1,000 = $380.
            assert!(
                *notional > 300.0 && *notional <= 380.01,
                "notional {pair}={notional} phải theo plan V4.2 (≤ 40% × 95%)"
            );
        }
        let btc_ps: V4PairWorkerState =
            db::load_pair_state(&conn, "solana", "CBBTC-USDT").unwrap();
        let nvda_ps: V4PairWorkerState =
            db::load_pair_state(&conn, "solana", "NVDAX-USDT").unwrap();
        let sol_ps: V4PairWorkerState = db::load_pair_state(&conn, "solana", "SOL-USDT").unwrap();
        assert!(btc_ps.position.is_some() && btc_ps.base_qty > 0.0);
        assert!(nvda_ps.position.is_some() && nvda_ps.base_qty > 0.0);
        assert!(sol_ps.position.is_none(), "SOL bị sector cap crypto=1 loại");
        // BUY trừ gas vào equity cặp (PAPER Solana gas = $0.01) và equity tổng ghi đúng 1 lần cuối tick.
        assert!(
            (btc_ps.equity_usd - (DEFAULT_INITIAL_EQUITY_USD - 0.01)).abs() < 1e-9,
            "equity BTC phải trừ gas BUY: {}",
            btc_ps.equity_usd
        );
        assert!((btc_ps.total_gas_usd - 0.01).abs() < 1e-9);
        let (_, eq_after_buy) = db::latest_equity(&conn).unwrap().expect("equity row");
        assert!(
            eq_after_buy < DEFAULT_INITIAL_EQUITY_USD && eq_after_buy > 999.5,
            "equity tổng portfolio sau BUY phải ~999.98 (không phải equity 1 cặp), got {eq_after_buy}"
        );
        let equity_rows_after_buy: i64 = conn
            .query_row("SELECT COUNT(*) FROM equity", [], |r| r.get(0))
            .unwrap();
        assert_eq!(equity_rows_after_buy, 1, "chỉ ghi equity tổng đúng 1 lần/tick");

        // Idempotency: chạy lại cùng ngày UTC ⇒ không rebalance lần 2, không thêm lệnh.
        let (outcome2, _) =
            run_v4_rotation_tick_at::<HttpSolanaTransport>(&state, None, &mut ctx, now1).unwrap();
        assert!(matches!(outcome2, V4TickOutcome::Evaluated { filled: false, .. }));
        assert_eq!(count_orders(&conn), 2, "rebalance không được chạy trùng trong cùng ngày");
        let (action2, _) = match outcome2 {
            V4TickOutcome::Evaluated { action, .. } => (action, ()),
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(action2, "ROTATION_HOLD");

        // Daily Cash Shield ngày kế tiếp: BTC sập dưới EMA50 ⇒ PROTECTIVE_EXIT CBBTC-USDT.
        let now2 = test_day_noon_ms(TEST_REBALANCE_DAY + 1);
        let crash_close = {
            let rows = db::load_daily_candles_cache(&conn, "BTC-USDT", 1).unwrap();
            rows.last().unwrap().close * 0.5
        };
        append_daily_bar(&conn, "BTC-USDT", TEST_REBALANCE_DAY, crash_close);
        let nvda_last = db::load_daily_candles_cache(&conn, "NVDA", 1).unwrap().last().unwrap().close;
        append_daily_bar(&conn, "NVDA", TEST_REBALANCE_DAY, nvda_last * 1.01);
        let sol_last = db::load_daily_candles_cache(&conn, "SOL-USDT", 1).unwrap().last().unwrap().close;
        append_daily_bar(&conn, "SOL-USDT", TEST_REBALANCE_DAY, sol_last * 1.005);

        let (outcome3, _) =
            run_v4_rotation_tick_at::<HttpSolanaTransport>(&state, None, &mut ctx, now2).unwrap();
        assert!(
            matches!(outcome3, V4TickOutcome::Evaluated { filled: true, .. }),
            "Cash Shield phải thoát được vị thế: {outcome3:?}"
        );
        let btc_after: V4PairWorkerState =
            db::load_pair_state(&conn, "solana", "CBBTC-USDT").unwrap();
        assert!(btc_after.position.is_none(), "BTC gãy EMA50 ⇒ thoát về USDT");
        assert_eq!(btc_after.base_qty, 0.0);
        let nvda_after: V4PairWorkerState =
            db::load_pair_state(&conn, "solana", "NVDAX-USDT").unwrap();
        assert!(nvda_after.position.is_some(), "NVDA còn trên EMA50 ⇒ giữ");
        let orders3 = orders_by_pair(&conn);
        assert!(
            orders3.iter().any(|(pair, side, _)| pair == "CBBTC-USDT" && side == "SELL"),
            "phải có lệnh SELL Cash Shield: {orders3:?}"
        );
        let events = list_events(&conn);
        assert!(events.iter().any(|(e, p)| e == "V4_EXIT"
            && p["pair"] == "CBBTC-USDT"
            && p["reason"] == "CASH_SHIELD_EXIT"));
        let last_after: i64 = read_runtime_json(&conn, LAST_REBALANCE_DAY_INDEX_KEY).unwrap();
        assert_eq!(last_after, TEST_REBALANCE_DAY, "ngày thường không đổi last_rebalance");
        let equity_rows_after_sell: i64 = conn
            .query_row("SELECT COUNT(*) FROM equity", [], |r| r.get(0))
            .unwrap();
        assert_eq!(
            equity_rows_after_sell, 2,
            "sell không được ghi equity riêng; mỗi tick chỉ 1 dòng equity tổng"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_worker_defers_when_tech_market_closed_and_runs_next_open_day() {
        // 19750 là Chủ nhật (2024-01-28) và (19750 - 6) % 4 == 0; 19751 là Thứ 2 (không phải lễ).
        let sunday: i64 = 19_750;
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-rot-defer-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[
                ("NETWORK", "solana"),
                ("V4_REBALANCE_DAYS", "4"),
                ("V4_ROTATION_SYMBOLS", "BTC-USDT,NVDA"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        seed_daily_series(&conn, "BTC-USDT", sunday - 1, 200, 100.0, 0.011, 0.010);
        seed_daily_series(&conn, "NVDA", sunday - 1, 200, 80.0, 0.010, 0.015);

        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        let (out1, _) = run_v4_rotation_tick_at::<HttpSolanaTransport>(
            &state,
            None,
            &mut ctx,
            test_day_noon_ms(sunday),
        )
        .unwrap();
        let action1 = match out1 {
            V4TickOutcome::Evaluated { action, filled, .. } => {
                assert!(!filled);
                action
            }
            other => panic!("unexpected {other:?}"),
        };
        assert_eq!(count_orders(&conn), 0, "cuối tuần rổ Tech đóng cửa ⇒ không rebalance");
        assert_eq!(action1, "ROTATION_HOLD");
        let pending: Option<i64> = read_runtime_json(&conn, PENDING_REBALANCE_DAY_INDEX_KEY);
        assert_eq!(pending, Some(sunday), "phải nhớ ngày lịch bị dời");
        let last: Option<i64> = read_runtime_json(&conn, LAST_REBALANCE_DAY_INDEX_KEY);
        assert_eq!(last, None);

        // Thứ 2 (ngày mở kế tiếp): dữ liệu có thêm nến Chủ nhật, chạy bù rebalance.
        let btc_last = db::load_daily_candles_cache(&conn, "BTC-USDT", 1).unwrap().last().unwrap().close;
        append_daily_bar(&conn, "BTC-USDT", sunday, btc_last * 1.01);
        let nvda_last = db::load_daily_candles_cache(&conn, "NVDA", 1).unwrap().last().unwrap().close;
        append_daily_bar(&conn, "NVDA", sunday, nvda_last * 1.01);
        let monday = sunday + 1;
        let (out2, _) = run_v4_rotation_tick_at::<HttpSolanaTransport>(
            &state,
            None,
            &mut ctx,
            test_day_noon_ms(monday),
        )
        .unwrap();
        assert!(matches!(out2, V4TickOutcome::Evaluated { filled: true, .. }));
        assert_eq!(count_orders(&conn), 2, "ngày mở kế tiếp phải chạy bù rebalance");
        let last2: i64 = read_runtime_json(&conn, LAST_REBALANCE_DAY_INDEX_KEY).unwrap();
        assert_eq!(last2, monday);
        let pending2: Option<i64> = read_runtime_json(&conn, PENDING_REBALANCE_DAY_INDEX_KEY);
        assert_eq!(pending2, None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_worker_records_exec_pair_unavailable_for_tech_on_arbitrum() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-rot-unavail-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[
                ("NETWORK", "arbitrum"),
                ("V4_ROTATION_SYMBOLS", "BTC-USDT,NVDA"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        seed_daily_series(&conn, "BTC-USDT", TEST_REBALANCE_DAY - 1, 200, 100.0, 0.012, 0.010);
        seed_daily_series(&conn, "NVDA", TEST_REBALANCE_DAY - 1, 200, 80.0, 0.012, 0.015);
        let now1 = test_day_noon_ms(TEST_REBALANCE_DAY);
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        let (outcome, _) =
            run_v4_rotation_tick_at::<HttpSolanaTransport>(&state, None, &mut ctx, now1).unwrap();
        assert!(
            matches!(outcome, V4TickOutcome::Evaluated { .. }),
            "không crash khi Tech thiếu exec pair: {outcome:?}"
        );
        // BTC arbitrum có cặp thật ⇒ mua PAPER; NVDA không có cặp ⇒ bỏ qua + event.
        let orders = orders_by_pair(&conn);
        assert_eq!(orders.len(), 1, "chỉ mua BTC, không đặt nhầm mã Tech: {orders:?}");
        assert_eq!(orders[0].0, "BTC-USDT");
        let events = list_events(&conn);
        let unavailable: Vec<&Value> = events
            .iter()
            .filter(|(e, _)| e == "EXEC_PAIR_UNAVAILABLE_ON_NETWORK")
            .map(|(_, p)| p)
            .collect();
        assert_eq!(unavailable.len(), 1, "phải ghi rõ EXEC_PAIR_UNAVAILABLE_ON_NETWORK: {events:?}");
        assert_eq!(unavailable[0]["signalSymbol"], "NVDA");
        assert_eq!(unavailable[0]["network"], "arbitrum");
        assert_eq!(unavailable[0]["sector"], "tech");
        assert_eq!(unavailable[0]["code"], "EXEC_PAIR_UNAVAILABLE_ON_NETWORK");
        assert!(unavailable[0]["targetWeight"].as_f64().unwrap() > 0.05);
        assert!(events.iter().any(|(e, p)| e == "V4_BUY_REJECTED"
            && p["code"] == "EXEC_PAIR_UNAVAILABLE_ON_NETWORK"));
        let rows = db::list_pair_states(&conn).unwrap();
        assert!(!rows.iter().any(|r| r.pair == "NVDAX-USDT" || r.pair == "NVDA"));
        assert!(rows.iter().any(|r| r.pair == "BTC-USDT"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_worker_passes_realized_portfolio_vol_from_equity_history() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-rot-vol-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[
                ("NETWORK", "solana"),
                ("V4_ROTATION_SYMBOLS", "BTC-USDT,NVDA"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        seed_daily_series(&conn, "BTC-USDT", TEST_REBALANCE_DAY - 1, 200, 100.0, 0.012, 0.010);
        seed_daily_series(&conn, "NVDA", TEST_REBALANCE_DAY - 1, 200, 80.0, 0.012, 0.015);
        let now1 = test_day_noon_ms(TEST_REBALANCE_DAY);
        // Equity history dao động mạnh ⇒ realized_port_vol_20d cao ⇒ vol_scale = 0.30.
        let mut history = Vec::new();
        for i in 0..25i64 {
            history.push(PortfolioEquityDay {
                day: TEST_REBALANCE_DAY - 25 + i,
                equity: if i % 2 == 0 { 1_000.0 } else { 1_300.0 },
            });
        }
        write_runtime_json(&conn, PORTFOLIO_EQUITY_HISTORY_KEY, &history, now1);
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        run_v4_rotation_tick_at::<HttpSolanaTransport>(&state, None, &mut ctx, now1).unwrap();
        let orders = orders_by_pair(&conn);
        assert_eq!(orders.len(), 2, "{orders:?}");
        for (pair, _, notional) in &orders {
            // 0.40 × vol_scale(0.30) × $1,000 = $120 (thay vì $380 khi không có vol history).
            assert!(
                *notional <= 125.0 && *notional >= 50.0,
                "vol-targeting từ equity history phải hạ notional {pair} xuống ~$120, got {notional}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_worker_respects_kill_switch_and_recovery_gate() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-rot-gates-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[
                ("NETWORK", "arbitrum"),
                ("V4_ROTATION_SYMBOLS", "BTC-USDT"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        seed_daily_series(&conn, "BTC-USDT", TEST_REBALANCE_DAY - 1, 200, 100.0, 0.012, 0.01);
        let now1 = test_day_noon_ms(TEST_REBALANCE_DAY);

        // Kill switch (file HALT) ⇒ Halted, không đặt lệnh.
        std::fs::write(state.halt_file(), b"halt").unwrap();
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        let (out_halt, _) =
            run_v4_rotation_tick_at::<HttpSolanaTransport>(&state, None, &mut ctx, now1).unwrap();
        assert_eq!(out_halt, V4TickOutcome::Halted);
        assert_eq!(count_orders(&conn), 0);
        let _ = std::fs::remove_file(state.halt_file());

        // RecoveryGate: order UNKNOWN chưa đối soát ⇒ chặn BUY (không thêm order mới).
        db::insert_order(
            &conn,
            &db::OrderRow {
                id: "rot-unknown-1".to_string(),
                client_order_id: "rot-cid-unknown-1".to_string(),
                network: "arbitrum".to_string(),
                pair: "ETH-USDT".to_string(),
                side: "BUY".to_string(),
                status: "UNKNOWN".to_string(),
                amount_in: "100000000".to_string(),
                min_amount_out: "1".to_string(),
                amount_out: None,
                tx_hash: Some(format!("0x{}", "22".repeat(32))),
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
        let orders_before = count_orders(&conn);
        let (out_rec, _) =
            run_v4_rotation_tick_at::<HttpSolanaTransport>(&state, None, &mut ctx, now1).unwrap();
        assert!(matches!(out_rec, V4TickOutcome::Evaluated { filled: false, .. }));
        assert_eq!(count_orders(&conn), orders_before, "RecoveryGate không được gửi BUY mới");
        let events = list_events(&conn);
        assert!(events.iter().any(|(e, p)| e == "V4_BUY_REJECTED"
            && p["code"] == CODE_RECOVERY_BLOCKED));
        // Kỳ rebalance bị từ chối một phần ⇒ KHÔNG ghi last_rebalance_day_index (còn retry).
        assert_eq!(
            read_runtime_json::<i64>(&conn, LAST_REBALANCE_DAY_INDEX_KEY),
            None,
            "RECOVERY_BLOCKED không được đánh dấu rebalance hoàn tất"
        );

        // RecoveryGate hết chặn trong cùng ngày UTC ⇒ tick kế tiếp retry và hoàn tất rebalance.
        conn.execute("DELETE FROM orders WHERE id = 'rot-unknown-1'", [])
            .unwrap();
        let (out_retry, _) =
            run_v4_rotation_tick_at::<HttpSolanaTransport>(&state, None, &mut ctx, now1 + 60_000)
                .unwrap();
        assert!(
            matches!(out_retry, V4TickOutcome::Evaluated { filled: true, .. }),
            "phải retry được chân lệnh lỗi trong cùng ngày: {out_retry:?}"
        );
        assert_eq!(count_orders(&conn), 1, "retry phải đặt được lệnh BUY");
        assert_eq!(
            read_runtime_json::<i64>(&conn, LAST_REBALANCE_DAY_INDEX_KEY),
            Some(TEST_REBALANCE_DAY),
            "hoàn tất sau retry mới lưu last_rebalance"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    struct TestBalanceReader {
        balances: BTreeMap<String, f64>,
        fail: std::collections::BTreeSet<String>,
    }

    impl TestBalanceReader {
        fn new(entries: &[(&str, f64)]) -> Self {
            let mut balances = BTreeMap::new();
            for (k, v) in entries {
                balances.insert((*k).to_string(), *v);
            }
            Self {
                balances,
                fail: std::collections::BTreeSet::new(),
            }
        }
    }

    impl ChainBalanceReader for TestBalanceReader {
        fn token_balance_units(&self, token_key: &str) -> Result<f64, String> {
            if self.fail.contains(token_key) {
                return Err("MOCK_RPC_ERROR".to_string());
            }
            self.balances
                .get(token_key)
                .copied()
                .ok_or_else(|| format!("MOCK_NO_TOKEN: {token_key}"))
        }
    }

    fn open_position_state(qty: f64, entry_price: f64) -> V4PairWorkerState {
        V4PairWorkerState {
            equity_usd: 1_000.0,
            initial_equity_usd: 1_000.0,
            peak_equity_usd: 1_000.0,
            base_qty: qty,
            position: Some(V4PositionState {
                entry_price,
                peak_price: entry_price,
                hard_sl_bps: 0.0,
                hard_sl_price: 0.0,
                chandelier_stop_price: None,
                tp_price: None,
                notional_usd: qty * entry_price,
                is_range_mr: false,
                entry_regime: engine::v4_regime::V4Regime::TrendUp,
                hold_bars: 0,
            }),
            ..Default::default()
        }
    }

    #[test]
    fn startup_reconciliation_syncs_onchain_drift_over_2pct_and_never_resends_orders() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-reconcile-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(&dir, "http://127.0.0.1:9", &[("NETWORK", "solana")]);
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();

        db::save_pair_state(
            &conn,
            "solana",
            "NVDAX-USDT",
            &open_position_state(1.0, 100.0),
            1_000,
        )
        .unwrap();
        db::save_pair_state(
            &conn,
            "solana",
            "CBBTC-USDT",
            &open_position_state(2.0, 50.0),
            1_000,
        )
        .unwrap();
        let pairs = vec!["NVDAX-USDT".to_string(), "CBBTC-USDT".to_string()];
        let reader = TestBalanceReader::new(&[
            ("NVDAX", 1.5), // lệch 33.3% > 2%
            ("CBBTC", 2.0), // khớp 0%
            ("USDT", 400.0),
            ("USDC", 600.0),
        ]);
        let report = run_startup_reconciliation_with_reader(
            &conn,
            Network::Solana,
            &pairs,
            &reader,
            &BTreeMap::new(),
            None,
            5_000,
        )
        .unwrap();
        assert_eq!(report.checked_pairs, 2);
        assert_eq!(report.synced_pairs, 1);
        assert_eq!(report.events_recorded, 1);
        assert!(report.stable_checked, "phải đọc cả USDT/USDC trên chain");
        assert!(!report.stable_drift_recorded);
        let stable_read: f64 = read_runtime_json(&conn, RECONCILE_STABLE_USD_KEY).unwrap();
        assert!((stable_read - 1_000.0).abs() < 1e-9);

        let nvda: V4PairWorkerState =
            db::load_pair_state(&conn, "solana", "NVDAX-USDT").unwrap();
        assert_eq!(nvda.base_qty, 1.5, "pair_state phải đồng bộ theo on-chain");
        assert!(nvda.position.is_some());
        assert_eq!(nvda.last_action, "RECONCILED_ONCHAIN");
        assert!((nvda.position.unwrap().notional_usd - 150.0).abs() < 1e-9);
        let btc: V4PairWorkerState = db::load_pair_state(&conn, "solana", "CBBTC-USDT").unwrap();
        assert_eq!(btc.base_qty, 2.0, "drift 0% không đổi state");
        assert_ne!(btc.last_action, "RECONCILED_ONCHAIN");

        let events = list_events(&conn);
        let drift_events: Vec<&Value> = events
            .iter()
            .filter(|(e, _)| e == RECONCILE_DRIFT_DETECTED)
            .map(|(_, p)| p)
            .collect();
        assert_eq!(drift_events.len(), 1);
        assert_eq!(drift_events[0]["pair"], "NVDAX-USDT");
        assert_eq!(drift_events[0]["asset"], "NVDAX");
        assert_eq!(drift_events[0]["recordedQty"], 1.0);
        assert_eq!(drift_events[0]["onChainQty"], 1.5);
        assert!(drift_events[0]["driftPct"].as_f64().unwrap() > 2.0);
        assert_eq!(count_orders(&conn), 0, "reconciliation không được gửi lại lệnh cũ");

        // Drift <= 2% (1%) ⇒ không đồng bộ, không thêm event.
        let near = TestBalanceReader::new(&[("NVDAX", 1.515), ("CBBTC", 2.0)]);
        let report_near = run_startup_reconciliation_with_reader(
            &conn,
            Network::Solana,
            &pairs,
            &near,
            &BTreeMap::new(),
            None,
            6_000,
        )
        .unwrap();
        assert_eq!(report_near.synced_pairs, 0);
        let nvda_near: V4PairWorkerState =
            db::load_pair_state(&conn, "solana", "NVDAX-USDT").unwrap();
        assert_eq!(nvda_near.base_qty, 1.5);
        assert_eq!(
            list_events(&conn)
                .iter()
                .filter(|(e, _)| e == RECONCILE_DRIFT_DETECTED)
                .count(),
            1
        );

        // On-chain về 0 (người dùng bán tay) ⇒ đóng vị thế trong pair_states + event.
        let zero = TestBalanceReader::new(&[("NVDAX", 0.0), ("CBBTC", 2.0)]);
        run_startup_reconciliation_with_reader(
            &conn,
            Network::Solana,
            &pairs,
            &zero,
            &BTreeMap::new(),
            None,
            7_000,
        )
        .unwrap();
        let nvda_zero: V4PairWorkerState =
            db::load_pair_state(&conn, "solana", "NVDAX-USDT").unwrap();
        assert!(nvda_zero.position.is_none());
        assert_eq!(nvda_zero.base_qty, 0.0);
        assert_eq!(
            list_events(&conn)
                .iter()
                .filter(|(e, _)| e == RECONCILE_DRIFT_DETECTED)
                .count(),
            2
        );

        // Phantom on-chain (có token nhưng DB chưa có vị thế) + stablecoin drift event.
        let phantom = TestBalanceReader::new(&[
            ("NVDAX", 0.0),
            ("CBBTC", 2.0),
            ("WSOL", 3.0),
            ("USDT", 500.0),
            ("USDC", 500.0),
        ]);
        let mut ref_prices = BTreeMap::new();
        ref_prices.insert("SOL-USDT".to_string(), 150.0);
        let report_phantom = run_startup_reconciliation_with_reader(
            &conn,
            Network::Solana,
            &[String::from("SOL-USDT")],
            &phantom,
            &ref_prices,
            Some(100.0),
            8_000,
        )
        .unwrap();
        assert_eq!(report_phantom.synced_pairs, 1);
        assert!(report_phantom.stable_checked);
        assert!(report_phantom.stable_drift_recorded);
        let sol: V4PairWorkerState = db::load_pair_state(&conn, "solana", "SOL-USDT").unwrap();
        assert_eq!(sol.base_qty, 3.0);
        assert!(sol.position.is_some());
        assert_eq!(sol.position.unwrap().entry_price, 150.0);
        assert_eq!(count_orders(&conn), 0);
        let stable_usd: f64 = read_runtime_json(&conn, RECONCILE_STABLE_USD_KEY).unwrap();
        assert!((stable_usd - 1_000.0).abs() < 1e-9);

        // Lỗi đọc token bị bỏ qua an toàn (không crash/lỗi).
        let mut failing = TestBalanceReader::new(&[("CBBTC", 2.0)]);
        failing.fail.insert("NVDAX".to_string());
        let report_err = run_startup_reconciliation_with_reader(
            &conn,
            Network::Solana,
            &pairs,
            &failing,
            &BTreeMap::new(),
            None,
            9_000,
        )
        .unwrap();
        assert_eq!(report_err.checked_pairs, 1);
        assert!(report_err.notes.iter().any(|n| n.contains("NVDAX-USDT")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reconciliation_pairs_cover_rotation_universe_and_stored_states_beyond_enabled_pairs() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-reconcile-universe-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            "http://127.0.0.1:9",
            &[("NETWORK", "solana"), ("ENABLED_PAIRS", "SOL-USDT")],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        db::save_pair_state(&conn, "solana", "SPCX-USDT", &V4PairWorkerState::default(), 1_000)
            .unwrap();

        let pairs = reconciliation_pairs_for_network(&state, "solana", "SOL-USDT", Some(&conn));
        for expected in [
            "SOL-USDT",
            "CBBTC-USDT",
            "NVDAX-USDT",
            "GOOGLX-USDT",
            "AAPLX-USDT",
            "MSFTX-USDT",
            "METAX-USDT",
            "AMZNX-USDT",
            "TSLAX-USDT",
            "SPCX-USDT",
        ] {
            assert!(
                pairs.iter().any(|p| p == expected),
                "thiếu {expected} trong tập đối soát: {pairs:?}"
            );
        }
        assert!(!pairs.iter().any(|p| p == "ETH-USDT"), "ETH không có exec pair trên Solana");

        // Vị thế rotation mở ở CBBTC-USDT (ngoài ENABLED_PAIRS=SOL-USDT) vẫn bị phát hiện lệch on-chain.
        db::save_pair_state(
            &conn,
            "solana",
            "CBBTC-USDT",
            &open_position_state(1.0, 100.0),
            1_000,
        )
        .unwrap();
        let reader = TestBalanceReader::new(&[
            ("WSOL", 0.0),
            ("CBBTC", 1.5),
            ("NVDAX", 0.0),
            ("GOOGLX", 0.0),
            ("AAPLX", 0.0),
            ("MSFTX", 0.0),
            ("METAX", 0.0),
            ("AMZNX", 0.0),
            ("TSLAX", 0.0),
            ("SPCX", 0.0),
            ("USDT", 0.0),
            ("USDC", 0.0),
        ]);
        let report = run_startup_reconciliation_with_reader(
            &conn,
            Network::Solana,
            &pairs,
            &reader,
            &BTreeMap::new(),
            None,
            3_000,
        )
        .unwrap();
        assert!(report.synced_pairs >= 1, "phải đồng bộ CBBTC-USDT: {report:?}");
        let drift_pairs: Vec<String> = list_events(&conn)
            .into_iter()
            .filter(|(e, _)| e == RECONCILE_DRIFT_DETECTED)
            .filter_map(|(_, p)| p["pair"].as_str().map(str::to_string))
            .collect();
        assert!(
            drift_pairs.iter().any(|p| p == "CBBTC-USDT"),
            "thiếu RECONCILE_DRIFT_DETECTED cho CBBTC-USDT: {drift_pairs:?}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reconcile_drift_event_is_exposed_in_paper_summary_and_alerts() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-reconcile-alert-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(&dir, "http://127.0.0.1:9", &[("NETWORK", "solana")]);
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        db::insert_event(
            &conn,
            2_000,
            RECONCILE_DRIFT_DETECTED,
            &json!({"network":"solana","pair":"NVDAX-USDT","action":"SYNCED_PAIR_STATE"})
                .to_string(),
        )
        .unwrap();
        let report_path = state.report_path();
        write_v4_paper_summary_atomic(
            &conn,
            &report_path,
            Mode::Paper,
            Network::Solana,
            "SOL-USDT",
            &V4PairWorkerState::default(),
            1_000,
            2_000,
            "ROTATION_HOLD",
            "TEST",
            None,
            None,
            None,
            None,
        )
        .unwrap();
        let summary: Value =
            serde_json::from_str(&std::fs::read_to_string(&report_path).unwrap()).unwrap();
        assert_eq!(summary["alerts"], json!(1), "alerts phải đếm sự kiện drift");
        assert_eq!(
            summary["alertCodes"][RECONCILE_DRIFT_DETECTED],
            json!(1),
            "alertCodes phải có RECONCILE_DRIFT_DETECTED"
        );
        let alerts = crate::ledger::build_alerts(&state);
        assert_eq!(alerts["total"], json!(1));
        assert_eq!(alerts["codes"][RECONCILE_DRIFT_DETECTED], json!(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn startup_reconciliation_skips_safely_in_paper_and_dry_run_without_clients() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-reconcile-mode-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        for mode in ["PAPER", "DRY_RUN"] {
            let state = build_v4_test_state(
                &dir,
                "http://127.0.0.1:9",
                &[("NETWORK", "solana"), ("MODE", mode)],
            );
            assert!(state.solana_client.is_none());
            let report = run_startup_reconciliation_once(&state).await.unwrap();
            assert_eq!(report.checked_pairs, 0);
            assert!(
                report.skipped_reason.is_some(),
                "mode {mode} phải bỏ qua an toàn khi thiếu client"
            );
        }
        // LIVE nhưng thiếu client/allowlist cũng bỏ qua an toàn (không crash).
        let live_state = build_v4_test_state(
            &dir,
            "http://127.0.0.1:9",
            &[
                ("NETWORK", "solana"),
                ("MODE", "LIVE"),
                ("LIVE_CONFIRM", "CONFIRM_LIVE"),
            ],
        );
        let live_report = run_startup_reconciliation_once(&live_state).await.unwrap();
        assert_eq!(live_report.checked_pairs, 0);
        assert!(live_report.skipped_reason.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn solana_spl_balance_reader_reads_token_accounts_in_human_units() {
        let allowlist = engine::chain::allowlist::parse_solana_allowlist_json(include_str!(
            "../../../config/allowlist.solana.json"
        ))
        .unwrap();
        let wsol = allowlist.find_token_by_key("WSOL").unwrap().mint.clone();
        let usdt = allowlist.find_token_by_key("USDT").unwrap().mint.clone();
        let mock = WorkerSolMock::new(&wsol, &usdt);
        *mock.0.usdt.lock().unwrap() = 2_500_000; // 2.5 USDT (6 decimals)
        let client = SolanaChainClient::new(
            vec![engine::chain::solana::SolanaRpcEndpoint {
                label: "mock".to_string(),
                url: "https://mock-solana-rpc.local".to_string(),
            }],
            mock.clone(),
        )
        .unwrap();
        let reader = SolanaSplBalanceReader {
            client: &client,
            owner: test_worker_keypair().pubkey_base58(),
            allowlist: &allowlist,
        };
        assert!((reader.token_balance_units("USDT").unwrap() - 2.5).abs() < 1e-9);
        assert!(reader.token_balance_units("NOPE").is_err());
    }

    #[test]
    fn legacy_intraday_buy_deducts_gas_and_records_total_portfolio_equity_once() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-legacy-gas-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let (mock_url, ctrl, handle) = spawn_v4_mock_feeds();
        let mut buy_bars: Vec<(i64, f64, f64, f64, f64)> = Vec::with_capacity(520);
        let hour_ms = 3_600_000_i64;
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        let last_ts = ((now_ms / hour_ms) - 1) * hour_ms;
        let first_ts = last_ts - 519 * hour_ms;
        let mut px = 2000.0_f64;
        for i in 0..420usize {
            let ts = first_ts + i as i64 * hour_ms;
            let step = if i % 7 == 5 { -0.4 } else { 0.8 };
            let open = px;
            px = (px + step).max(10.0);
            buy_bars.push((ts, open, open.max(px) + 1.2, open.min(px) - 0.8, px));
        }
        // Pullback chậm ~99 nến về sát EMA168 (không tạo -DI áp đảo), rồi nến xanh hồi cuối.
        for i in 420..519usize {
            let ts = first_ts + i as i64 * hour_ms;
            let open = px;
            let close = (open - 0.35).max(10.0);
            buy_bars.push((ts, open, open + 0.1, close - 0.1, close));
            px = close;
        }
        let ts = first_ts + 519 * hour_ms;
        let open = px;
        let close = open + 1.0;
        buy_bars.push((ts, open, close + 15.0, open - 0.5, close));
        {
            let mut g = ctrl.lock().unwrap();
            g.kraken_candles = true;
            g.candles_by_pair.insert("ETH-USDT".to_string(), buy_bars);
        }

        let state = build_v4_test_state(
            &dir,
            &mock_url,
            &[("NETWORK", "arbitrum"), ("V4_INTRADAY_LEGACY", "1")],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();

        let rt = state.runtime_v3.blocking_read().clone();
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        let (outcome, _) = run_v4_worker_tick_with_exec_for(
            &state,
            None,
            &mut ctx,
            None,
        )
        .unwrap();
        let ps: V4PairWorkerState =
            db::load_pair_state(&conn, "arbitrum", &rt.trading_pair).unwrap_or_default();
        assert!(
            matches!(outcome, V4TickOutcome::Evaluated { filled: true, .. }),
            "legacy tick phải mở BUY PAPER: {outcome:?}, last_reason={}",
            ps.last_reason
        );
        assert!(ps.position.is_some());
        assert!(
            (ps.equity_usd - (DEFAULT_INITIAL_EQUITY_USD - FALLBACK_ARB_GAS_USD)).abs() < 1e-9,
            "BUY legacy phải trừ gas khỏi equity_usd, got {}",
            ps.equity_usd
        );
        let (recorded_at, recorded_equity) =
            db::latest_equity(&conn).unwrap().expect("phải ghi equity tổng cuối tick legacy");
        assert!(recorded_at > 0);
        let summary = compute_live_portfolio_summary(
            &state,
            Some(&conn),
            "arbitrum",
            &rt.trading_pair,
            None,
        )
        .unwrap();
        assert!(
            (recorded_equity - summary.portfolio_equity_usd).abs() < 1e-6,
            "equity ghi phải là equity TỔNG danh mục ({}) không phải equity từng cặp ({})",
            summary.portfolio_equity_usd,
            ps.equity_usd
        );
        if let Ok(mut s) = std::net::TcpStream::connect(mock_url.trim_start_matches("http://")) {
            let _ = s.write_all(
                b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
            );
        }
        let _ = handle.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_cash_shield_exit_escalates_slippage_50_100_200_on_solana() {
        struct RunOut {
            filled: bool,
            quotes: Vec<u32>,
            sends: usize,
            position_still_open: bool,
            events: Vec<(String, Value)>,
            alert: Option<String>,
        }
        fn run(fail_first_sends: usize, tag: &str) -> RunOut {
            let dir = std::env::temp_dir().join(format!(
                "ath-v4-rot-esc-{tag}-{}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("data")).unwrap();
            let (mock_url, _ctrl, handle) = spawn_v4_mock_feeds();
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
            let conn = db::open_file(&state.db_path()).unwrap();
            db::migrate(&conn).unwrap();
            let live = worker_sol_live_ctx(150.0);
            *live.mock.0.fail_first_sends.lock().unwrap() = fail_first_sends;
            let mut ps = open_position_state(0.5, 150.0);
            let mut ctx = worker_sol_live_context(&live, 150.0);
            let out = rotation_execute_sell(
                &state,
                &conn,
                None,
                Network::Solana,
                "solana",
                Mode::Live,
                &mut ctx,
                0.025,
                100.0,
                5_000,
                "SOL-USDT",
                "SOL-USDT",
                &mut ps,
                0.5,
                150.0,
                "CASH_SHIELD_EXIT",
                "rot-sell-test-cid".to_string(),
            );
            let events = list_events(&conn);
            let quotes = live.mock.0.quote_slippage_bps.lock().unwrap().clone();
            let sends = *live.mock.0.sends.lock().unwrap();
            stop_mock(&mock_url, handle, &dir);
            RunOut {
                filled: out.filled,
                quotes,
                sends,
                position_still_open: ps.position.is_some(),
                events,
                alert: out.alert,
            }
        }

        let ok = run(2, "fills");
        assert!(ok.filled, "lần 3 (200 bps) phải khớp");
        assert_eq!(ok.quotes, vec![50, 100, 200]);
        assert_eq!(ok.sends, 3);
        assert!(!ok.position_still_open);
        assert_eq!(
            ok.events
                .iter()
                .filter(|(e, _)| e == "V4_EXIT_RETRY")
                .count(),
            2
        );
        assert!(ok.events.iter().any(|(e, p)| e == "V4_EXIT"
            && p["reason"] == "CASH_SHIELD_EXIT"
            && p["rotation"] == true));

        let fail = run(5, "fails");
        assert!(!fail.filled);
        assert_eq!(fail.quotes, vec![50, 100, 200]);
        assert_eq!(fail.sends, 3);
        assert!(fail.position_still_open, "thất bại cả 3 lần ⇒ giữ vị thế");
        let alert = fail.alert.expect("phải có alert");
        assert!(alert.contains("PROTECTIVE_EXIT CHƯA KHỚP") && alert.contains("200"), "{alert}");
    }
    #[test]
    fn rotation_v4_2_plan_defaults_no_dd_budget_scale_no_halt_and_sector_caps() {
        let cfg = PortfolioConfig::default();
        assert_eq!(cfg.rebalance_days, 14);
        assert_eq!(cfg.min_weight_delta, 0.05);
        assert_eq!(cfg.portfolio_target_vol, 0.28);
        assert_eq!(cfg.max_portfolio_dd, 0.25);
        assert_eq!(cfg.sector_cap(AssetSector::Crypto), 1);
        assert_eq!(cfg.sector_cap(AssetSector::Tech), 3);

        let snap = |pair: &str, sector: AssetSector, rs: f64, vol: f64| PairSnapshot {
            pair: pair.to_string(),
            network: "solana".to_string(),
            r7d: rs,
            r14d: rs,
            r30d: rs,
            annualized_vol: vol,
            regime: engine::v4_regime::V4Regime::TrendUp,
            regime_prob: 1.0,
            is_open: false,
            current_notional_usd: 0.0,
            sector,
            close_1d: 110.0,
            ema50_1d: 100.0,
            ret_7d: rs,
            ret_14d: rs,
            ret_30d: rs,
            ret_63d: rs,
            ret_126d: rs,
            ann_vol_20d: vol,
            is_stale: false,
        };
        let snapshots = vec![
            snap("BTC-USDT", AssetSector::Crypto, 0.20, 0.40),
            snap("ETH-USDT", AssetSector::Crypto, 0.10, 0.40),
            snap("NVDA", AssetSector::Tech, 0.30, 0.30),
            snap("AAPL", AssetSector::Tech, 0.25, 0.30),
            snap("MSFT", AssetSector::Tech, 0.20, 0.30),
            snap("TSLA", AssetSector::Tech, 0.15, 0.30),
        ];
        // DD 30% (>= max_portfolio_dd 25%): V4.2 chỉ cảnh báo, KHÔNG halt / KHÔNG dd_budget_scale.
        let plan = engine::v4_portfolio::compute_rotation_plan_with_vol(
            &snapshots,
            700.0,
            1_000.0,
            None::<f64>,
            &cfg,
        );
        assert!(!plan.portfolio_dd_halted, "V4.2 không halt ở 23%/25%");
        assert_eq!(plan.dd_budget_scale, 1.0, "dd_budget_scale đã bị xoá khỏi V4.2");
        assert!(plan.alerts.iter().any(|a| a == "PORTFOLIO_DD_LIMIT"));
        assert!(plan.total_target_exposure > 0.0, "không bán sạch về cash");
        let selected: Vec<_> = plan.allocations.iter().filter(|a| a.selected).collect();
        assert_eq!(selected.len(), 3, "top_k = 3");
        assert_eq!(
            selected
                .iter()
                .filter(|a| a.pair == "BTC-USDT" || a.pair == "ETH-USDT")
                .count(),
            1,
            "crypto cap = 1"
        );
        assert!(plan
            .allocations
            .iter()
            .all(|a| a.target_weight <= cfg.max_pair_weight + 1e-9));
    }

    #[test]
    fn arbitrum_erc20_balance_reader_reads_allowlisted_tokens() {
        let allowlist = engine::chain::allowlist::parse_arbitrum_allowlist_json(include_str!(
            "../../../config/allowlist.arbitrum.json"
        ))
        .unwrap();
        let holder = Address::repeat_byte(0xAA);
        let weth = allowlist.tokens.iter().find(|t| t.key == "WETH").unwrap();
        let usdt0 = allowlist.tokens.iter().find(|t| t.key == "USDT0").unwrap();
        let reader = engine::chain::mock::mock_reader()
            .with_token_balance(
                weth.address,
                holder,
                alloy::primitives::U256::from(1_500_000_000_000_000_000u128),
            )
            .with_token_balance(
                usdt0.address,
                holder,
                alloy::primitives::U256::from(2_500_000u128),
            );
        let br = ArbitrumErc20BalanceReader {
            reader: &reader,
            holder,
            allowlist: &allowlist,
        };
        assert!((br.token_balance_units("WETH").unwrap() - 1.5).abs() < 1e-9);
        // Alias USDT -> USDT0 (token thanh khoản trên Arbitrum).
        assert!((br.token_balance_units("USDT").unwrap() - 2.5).abs() < 1e-9);
        assert!(br.token_balance_units("LINK").is_err());
        assert_eq!(
            chain_token_key_for_pair(Network::Arbitrum, "ETH-USDT"),
            Some("WETH")
        );
        assert_eq!(
            chain_token_key_for_pair(Network::Arbitrum, "BTC-USDT"),
            Some("WBTC")
        );
        assert_eq!(chain_token_key_for_pair(Network::Arbitrum, "SOL-USDT"), None);
        assert_eq!(
            chain_token_key_for_pair(Network::Solana, "CBBTC-USDT"),
            Some("CBBTC")
        );
        assert_eq!(
            chain_token_key_for_pair(Network::Solana, "NVDAX-USDT"),
            Some("NVDAX")
        );
    }


    // ─────────────────── Phase 3.1: weekend Tech DEX vs close_1d deviation ───────────────────

    #[test]
    fn weekend_tech_deviation_gate_contract() {
        // 104 vs 100 = +400 bps.
        let dev = price_deviation_bps(104.0, 100.0).expect("valid prices");
        assert!((dev - 400.0).abs() < 1e-9);
        assert!(price_deviation_bps(0.0, 100.0).is_none());
        assert!(price_deviation_bps(f64::NAN, 100.0).is_none());

        // Solana + Tech + Mỹ đóng cửa + lệch > 300 bps ⇒ chặn.
        let rejected = weekend_tech_open_should_reject(
            Network::Solana,
            AssetSector::Tech,
            false,
            Some(104.0),
            100.0,
            300.0,
        )
        .expect("phải chặn");
        assert!((rejected - 400.0).abs() < 1e-9);

        // Trong ngưỡng (<= 3%) ⇒ không chặn.
        assert!(weekend_tech_open_should_reject(
            Network::Solana,
            AssetSector::Tech,
            false,
            Some(102.9),
            100.0,
            300.0
        )
        .is_none());
        // Thị trường mở ⇒ không áp cổng cuối tuần.
        assert!(weekend_tech_open_should_reject(
            Network::Solana,
            AssetSector::Tech,
            true,
            Some(150.0),
            100.0,
            300.0
        )
        .is_none());
        // Chỉ áp cho Solana + Tech.
        assert!(weekend_tech_open_should_reject(
            Network::Arbitrum,
            AssetSector::Tech,
            false,
            Some(150.0),
            100.0,
            300.0
        )
        .is_none());
        assert!(weekend_tech_open_should_reject(
            Network::Solana,
            AssetSector::Crypto,
            false,
            Some(150.0),
            100.0,
            300.0
        )
        .is_none());
        // Thiếu giá DEX ⇒ không chặn oan (các cổng khác vẫn fail-closed nếu cần).
        assert!(weekend_tech_open_should_reject(
            Network::Solana,
            AssetSector::Tech,
            false,
            None,
            100.0,
            300.0
        )
        .is_none());
        // Ngưỡng env mặc định 300 bps, override hợp lệ và giá trị lạ về mặc định.
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-weekend-cfg-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let default_state = build_v4_test_state(&dir, "http://127.0.0.1:9", &[]);
        assert_eq!(max_dex_ref_deviation_bps(&default_state), 300.0);
        let overridden = build_v4_test_state(
            &dir,
            "http://127.0.0.1:9",
            &[("MAX_DEX_REF_DEVIATION_BPS", "500")],
        );
        assert_eq!(max_dex_ref_deviation_bps(&overridden), 500.0);
        let bad = build_v4_test_state(
            &dir,
            "http://127.0.0.1:9",
            &[("MAX_DEX_REF_DEVIATION_BPS", "-5")],
        );
        assert_eq!(max_dex_ref_deviation_bps(&bad), 300.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_buy_blocks_weekend_tech_deviation_on_solana_and_allows_open_market() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        fn spawn_ticker_mock(price: f64) -> (String, std::thread::JoinHandle<()>) {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let handle = std::thread::spawn(move || loop {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let mut buf = [0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let target = req
                    .lines()
                    .next()
                    .unwrap_or("")
                    .split_whitespace()
                    .nth(1)
                    .unwrap_or("/");
                if target == "/__stop" {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }
                let body = if target.starts_with("/api/v5/market/ticker") {
                    json!({
                        "code": "0",
                        "msg": "",
                        "data": [{
                            "bidPx": format!("{price:.4}"),
                            "askPx": format!("{price:.4}"),
                            "ts": "1700000000000"
                        }]
                    })
                    .to_string()
                } else if target.starts_with("/0/public/Ticker") {
                    json!({
                        "error": [],
                        "result": {
                            "X": {
                                "b": [format!("{price:.4}"), "1", "0"],
                                "a": [format!("{price:.4}"), "1", "0"]
                            }
                        }
                    })
                    .to_string()
                } else {
                    json!({"code": "1", "msg": "unknown", "data": []}).to_string()
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            });
            (format!("http://{addr}"), handle)
        }

        fn stop_mock(addr_url: &str, handle: std::thread::JoinHandle<()>) {
            if let Ok(mut stream) =
                std::net::TcpStream::connect(addr_url.trim_start_matches("http://"))
            {
                let _ = stream.write_all(
                    b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
                );
            }
            let _ = handle.join();
        }

        let dir = std::env::temp_dir().join(format!(
            "ath-v4-weekend-gate-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let (mock_url, handle) = spawn_ticker_mock(104.0); // +4% so với close_1d 100
        let state = build_v4_test_state(
            &dir,
            &mock_url,
            &[
                ("NETWORK", "solana"),
                ("V4_ROTATION_SYMBOLS", "NVDA"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        let now_ms = test_day_noon_ms(19_722); // Chủ nhật
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();

        // Thị trường Mỹ đóng cửa + DEX 104 lệch 400 bps > 300 ⇒ từ chối mở mới, không đặt lệnh.
        let mut ps = V4PairWorkerState::default();
        let out = rotation_execute_buy(
            &state,
            &conn,
            None,
            Network::Solana,
            "solana",
            Mode::Paper,
            &mut ctx,
            0.025,
            100.0,
            now_ms,
            19_722,
            "NVDA",
            AssetSector::Tech,
            "NVDAX-USDT",
            &mut ps,
            100.0,
            100.0,
            false,
            false, // is_us_market_open = false (cuối tuần)
            true,
        );
        assert!(!out.filled);
        assert_eq!(out.action, WEEKEND_PRICE_DEVIATION);
        assert!(ps.position.is_none(), "bị chặn ⇒ không mở vị thế, giữ tiền");
        assert_eq!(count_orders(&conn), 0, "không được đặt lệnh khi lệch cuối tuần");
        let events = list_events(&conn);
        let weekend = events
            .iter()
            .find(|(e, _)| e == WEEKEND_PRICE_DEVIATION)
            .expect("phải ghi event WEEKEND_PRICE_DEVIATION");
        assert_eq!(weekend.1["code"], WEEKEND_PRICE_DEVIATION);
        assert_eq!(weekend.1["pair"], "NVDAX-USDT");
        assert_eq!(weekend.1["signalSymbol"], "NVDA");
        assert!((weekend.1["dexPrice"].as_f64().unwrap() - 104.0).abs() < 1e-6);
        assert!((weekend.1["referenceClose"].as_f64().unwrap() - 100.0).abs() < 1e-6);
        assert!(weekend.1["deviationBps"].as_f64().unwrap() > 300.0);
        assert!(events.iter().any(|(e, p)| e == "V4_BUY_REJECTED"
            && p["code"] == WEEKEND_PRICE_DEVIATION));
        assert_eq!(ps.last_action, WEEKEND_PRICE_DEVIATION);

        // Thị trường mở ⇒ cùng độ lệch vẫn cho mở mới (gate chỉ áp khi đóng cửa).
        let mut ps_open = V4PairWorkerState::default();
        let out_open = rotation_execute_buy(
            &state,
            &conn,
            None,
            Network::Solana,
            "solana",
            Mode::Paper,
            &mut ctx,
            0.025,
            100.0,
            now_ms,
            19_732,
            "NVDA",
            AssetSector::Tech,
            "NVDAX-USDT",
            &mut ps_open,
            100.0,
            100.0,
            false,
            true, // is_us_market_open = true
            true,
        );
        assert!(out_open.filled, "market open ⇒ không chặn: {:?}", out_open);
        assert!(ps_open.position.is_some());
        assert_eq!(count_orders(&conn), 1);

        stop_mock(&mock_url, handle);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_rebalance_sells_before_buys_and_appends_attempt_suffix_to_client_order_id() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-rot-sell-first-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[
                ("NETWORK", "solana"),
                ("V4_ROTATION_SYMBOLS", "BTC-USDT,SOL-USDT,NVDA"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        seed_daily_series(&conn, "BTC-USDT", TEST_REBALANCE_DAY - 1, 200, 100.0, 0.012, 0.010);
        seed_daily_series(&conn, "SOL-USDT", TEST_REBALANCE_DAY - 1, 200, 50.0, -0.005, 0.010);
        seed_daily_series(&conn, "NVDA", TEST_REBALANCE_DAY - 1, 200, 80.0, 0.010, 0.015);
        let sol_last = db::load_daily_candles_cache(&conn, "SOL-USDT", 1)
            .unwrap()
            .last()
            .unwrap()
            .close;
        db::save_pair_state(
            &conn,
            "solana",
            "SOL-USDT",
            &open_position_state(2.0, sol_last),
            1_000,
        )
        .unwrap();
        let now1 = test_day_noon_ms(TEST_REBALANCE_DAY);
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        let (outcome, _) =
            run_v4_rotation_tick_at::<HttpSolanaTransport>(&state, None, &mut ctx, now1).unwrap();
        assert!(
            matches!(outcome, V4TickOutcome::Evaluated { filled: true, .. }),
            "rebalance phải bán SOL yếu rồi mua BTC/NVDA: {outcome:?}"
        );

        let mut stmt = conn
            .prepare("SELECT pair, side, client_order_id FROM orders ORDER BY rowid")
            .unwrap();
        let seq: Vec<(String, String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        assert_eq!(seq.len(), 3, "1 SELL + 2 BUY: {seq:?}");
        assert_eq!(seq[0].0, "SOL-USDT", "SELL/EXIT phải chạy trước mọi BUY");
        assert_eq!(seq[0].1, "SELL");
        assert!(
            seq[0].2.ends_with(&format!("-SELL-{now1}")),
            "client_order_id rebalance SELL phải có suffix attempt: {}",
            seq[0].2
        );
        assert!(
            seq[1..].iter().all(|(_, side, _)| side == "BUY"),
            "sau SELL mới đến lượt BUY: {seq:?}"
        );
        for (_, _, cid) in &seq[1..] {
            assert!(
                cid.ends_with(&format!("-BUY-{now1}")),
                "client_order_id rebalance BUY phải có suffix attempt: {cid}"
            );
        }
        let sol_ps: V4PairWorkerState = db::load_pair_state(&conn, "solana", "SOL-USDT").unwrap();
        assert!(sol_ps.position.is_none(), "SOL không được chọn ⇒ phải thoát về USDT");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_failed_rebalance_persists_pending_and_retries_next_utc_day_without_duplicate_cid() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-rot-pending-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[
                ("NETWORK", "solana"),
                ("V4_ROTATION_SYMBOLS", "BTC-USDT,NVDA"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        seed_daily_series(&conn, "BTC-USDT", TEST_REBALANCE_DAY - 1, 200, 100.0, 0.012, 0.010);
        seed_daily_series(&conn, "NVDA", TEST_REBALANCE_DAY - 1, 200, 80.0, 0.010, 0.015);
        let now1 = test_day_noon_ms(TEST_REBALANCE_DAY);
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();

        // Cổng Recovery chặn BUY ⇒ chân lệnh lỗi ⇒ phải ghi pending=today để retry cả khi qua 00:00 UTC.
        db::insert_order(
            &conn,
            &db::OrderRow {
                id: "rot-unknown-pending".to_string(),
                client_order_id: "rot-cid-unknown-pending".to_string(),
                network: "solana".to_string(),
                pair: "SOL-USDT".to_string(),
                side: "BUY".to_string(),
                status: "UNKNOWN".to_string(),
                amount_in: "100".to_string(),
                min_amount_out: "1".to_string(),
                amount_out: None,
                tx_hash: Some("sig-unknown-pending".to_string()),
                fee_tier: None,
                nonce: None,
                last_valid_block_height: None,
                error_code: None,
                error_message: None,
                created_ms: 1_000,
                updated_ms: 1_000,
            },
        )
        .unwrap();
        let (out1, _) =
            run_v4_rotation_tick_at::<HttpSolanaTransport>(&state, None, &mut ctx, now1).unwrap();
        assert!(matches!(out1, V4TickOutcome::Evaluated { filled: false, .. }));
        assert_eq!(
            read_runtime_json::<i64>(&conn, LAST_REBALANCE_DAY_INDEX_KEY),
            None
        );
        assert_eq!(
            read_runtime_json::<i64>(&conn, PENDING_REBALANCE_DAY_INDEX_KEY),
            Some(TEST_REBALANCE_DAY),
            "rebalance lỗi phải ghi pending=today"
        );

        // Gỡ order UNKNOWN + giả lập một order terminal cũ theo format cũ (không suffix) cho ngày kế tiếp.
        conn.execute("DELETE FROM orders WHERE id = 'rot-unknown-pending'", [])
            .unwrap();
        let next_day = TEST_REBALANCE_DAY + 1;
        db::insert_order(
            &conn,
            &db::OrderRow {
                id: "ord-v4-rot-solana-CBBTC-USDT-next-BUY".to_string(),
                client_order_id: format!("v4-rot-solana-CBBTC-USDT-{next_day}-BUY"),
                network: "solana".to_string(),
                pair: "CBBTC-USDT".to_string(),
                side: "BUY".to_string(),
                status: "FAILED".to_string(),
                amount_in: "100".to_string(),
                min_amount_out: "1".to_string(),
                amount_out: None,
                tx_hash: None,
                fee_tier: None,
                nonce: None,
                last_valid_block_height: None,
                error_code: Some("SOLANA_TX_FAILED".to_string()),
                error_message: Some("old terminal attempt".to_string()),
                created_ms: now1,
                updated_ms: now1,
            },
        )
        .unwrap();

        let btc_last = db::load_daily_candles_cache(&conn, "BTC-USDT", 1)
            .unwrap()
            .last()
            .unwrap()
            .close;
        append_daily_bar(&conn, "BTC-USDT", TEST_REBALANCE_DAY, btc_last * 1.01);
        let nvda_last = db::load_daily_candles_cache(&conn, "NVDA", 1)
            .unwrap()
            .last()
            .unwrap()
            .close;
        append_daily_bar(&conn, "NVDA", TEST_REBALANCE_DAY, nvda_last * 1.01);

        let now2 = test_day_noon_ms(next_day);
        let (out2, _) =
            run_v4_rotation_tick_at::<HttpSolanaTransport>(&state, None, &mut ctx, now2).unwrap();
        assert!(
            matches!(out2, V4TickOutcome::Evaluated { filled: true, .. }),
            "ngày UTC kế tiếp phải retry nhờ pending: {out2:?}"
        );
        assert_eq!(
            read_runtime_json::<i64>(&conn, LAST_REBALANCE_DAY_INDEX_KEY),
            Some(next_day)
        );
        assert_eq!(
            read_runtime_json::<i64>(&conn, PENDING_REBALANCE_DAY_INDEX_KEY),
            None
        );
        let mut stmt = conn
            .prepare("SELECT pair, client_order_id FROM orders WHERE status != 'FAILED' ORDER BY rowid")
            .unwrap();
        let fresh: Vec<(String, String)> = stmt
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .unwrap()
            .filter_map(Result::ok)
            .collect();
        assert_eq!(fresh.len(), 2, "phải mua BTC + NVDA: {fresh:?}");
        for (_, cid) in &fresh {
            assert!(
                cid.ends_with(&format!("-BUY-{now2}")),
                "attempt mới phải có suffix now_ms khác order terminal cũ: {cid}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_buy_uses_exact_deployable_equity_and_deducts_gas_from_equity() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-rot-cap-gas-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[("NETWORK", "arbitrum")],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        let network = Network::Arbitrum;
        let now_ms = test_day_noon_ms(TEST_REBALANCE_DAY);

        // Không còn sàn deployable_usd $1,000 / .max(notional): equity 5 < min_viable 10 ⇒ CAPITAL_TOO_LOW.
        let mut poor = V4PairWorkerState::default();
        poor.equity_usd = 5.0;
        let out_poor = rotation_execute_buy(
            &state,
            &conn,
            None,
            network,
            "arbitrum",
            Mode::Paper,
            &mut ctx,
            0.05,
            100.0,
            now_ms,
            TEST_REBALANCE_DAY,
            "BTC-USDT",
            AssetSector::Crypto,
            "BTC-USDT",
            &mut poor,
            100.0,
            100.0,
            false,
            true,
            true,
        );
        assert!(!out_poor.filled, "phải bị cổng vốn chặn");
        assert_eq!(out_poor.action, "CAPITAL_TOO_LOW", "{:?}", out_poor);
        assert_eq!(count_orders(&conn), 0);

        // Đủ vốn: BUY trừ gas vào equity_usd (PAPER Arbitrum gas = $0.05).
        let mut ok = V4PairWorkerState::default();
        let out_ok = rotation_execute_buy(
            &state,
            &conn,
            None,
            network,
            "arbitrum",
            Mode::Paper,
            &mut ctx,
            0.05,
            100.0,
            now_ms + 1_000,
            TEST_REBALANCE_DAY,
            "BTC-USDT",
            AssetSector::Crypto,
            "BTC-USDT",
            &mut ok,
            100.0,
            100.0,
            false,
            true,
            true,
        );
        assert!(out_ok.filled, "PAPER BUY phải khớp: {:?}", out_ok);
        assert!(
            (ok.equity_usd - (DEFAULT_INITIAL_EQUITY_USD - 0.05)).abs() < 1e-9,
            "BUY phải trừ gas vào equity_usd, got {}",
            ok.equity_usd
        );
        assert!((ok.total_gas_usd - 0.05).abs() < 1e-9);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_feed_consensus_deviation_is_real_and_blocks_buy_and_sell() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-rot-feed-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let (mock_url, ctrl, handle) = spawn_v4_mock_feeds();
        {
            let mut g = ctrl.lock().unwrap();
            g.okx_ticker = 100.0;
            g.kraken_ticker = 105.0; // lệch 500 bps > trần 100 bps
        }
        let state = build_v4_test_state(&dir, &mock_url, &[("NETWORK", "solana")]);
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        let now_ms = test_day_noon_ms(TEST_REBALANCE_DAY);

        let mut ps_buy = V4PairWorkerState::default();
        let out_buy = rotation_execute_buy(
            &state,
            &conn,
            None,
            Network::Solana,
            "solana",
            Mode::Paper,
            &mut ctx,
            0.05,
            100.0,
            now_ms,
            TEST_REBALANCE_DAY,
            "SOL-USDT",
            AssetSector::Crypto,
            "SOL-USDT",
            &mut ps_buy,
            100.0,
            100.0,
            false,
            true,
            true,
        );
        assert!(!out_buy.filled);
        assert_eq!(out_buy.action, "FEED_QUOTE_DEVIATION", "{:?}", out_buy);

        let mut ps_sell = open_position_state(1.0, 100.0);
        let out_sell = rotation_execute_sell(
            &state,
            &conn,
            None,
            Network::Solana,
            "solana",
            Mode::Paper,
            &mut ctx,
            0.05,
            100.0,
            now_ms,
            "SOL-USDT",
            "SOL-USDT",
            &mut ps_sell,
            1.0,
            100.0,
            "ROTATION_REBALANCE_EXIT",
            "rot-feed-sell-cid".to_string(),
        );
        assert!(!out_sell.filled);
        assert_eq!(out_sell.action, "FEED_QUOTE_DEVIATION", "{:?}", out_sell);

        // Hai nguồn đồng thuận ⇒ BUY đi qua cổng feed thật.
        {
            let mut g = ctrl.lock().unwrap();
            g.okx_ticker = 100.0;
            g.kraken_ticker = 100.0;
        }
        let mut ps_ok = V4PairWorkerState::default();
        let out_ok = rotation_execute_buy(
            &state,
            &conn,
            None,
            Network::Solana,
            "solana",
            Mode::Paper,
            &mut ctx,
            0.05,
            100.0,
            now_ms + 1_000,
            TEST_REBALANCE_DAY,
            "SOL-USDT",
            AssetSector::Crypto,
            "SOL-USDT",
            &mut ps_ok,
            100.0,
            100.0,
            false,
            true,
            true,
        );
        assert!(out_ok.filled, "feed đồng thuận phải cho mua: {:?}", out_ok);
        stop_mock(&mock_url, handle, &dir);
    }

    #[test]
    fn rotation_dex_only_tech_uses_real_dex_price_deviation_vs_reference() {
        use std::io::{Read, Write};
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = std::thread::spawn(move || loop {
            let Ok((mut stream, _)) = listener.accept() else {
                break;
            };
            let mut buf = [0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            if n == 0 {
                continue;
            }
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let target = req
                .lines()
                .next()
                .unwrap_or("")
                .split_whitespace()
                .nth(1)
                .unwrap_or("/");
            if target == "/__stop" {
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok",
                );
                break;
            }
            let (status, body) = if target.starts_with("/latest/dex/tokens/") {
                (
                    "200 OK",
                    json!({
                        "pairs": [{
                            "chainId": "solana",
                            "priceUsd": "100.4000",
                            "liquidity": { "usd": 500_000.0 },
                            "priceChange": { "h24": 0.4 }
                        }]
                    })
                    .to_string(),
                )
            } else {
                // OKX/Kraken không niêm yết xStock (DEX-only) ⇒ 404.
                ("404 Not Found", "{}".to_string())
            };
            let resp = format!(
                "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
        });
        let mock_url = format!("http://{addr}");
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-rot-dex-only-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            &mock_url,
            &[("NETWORK", "solana"), ("DEXSCREENER_API_BASE", &mock_url)],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        let mut ctx = ExecutionContext::<HttpSolanaTransport>::default();
        let now_ms = test_day_noon_ms(TEST_REBALANCE_DAY);

        let mut ps_in_range = V4PairWorkerState::default();
        let out_ok = rotation_execute_buy(
            &state,
            &conn,
            None,
            Network::Solana,
            "solana",
            Mode::Paper,
            &mut ctx,
            0.05,
            100.0,
            now_ms,
            TEST_REBALANCE_DAY,
            "NVDA",
            AssetSector::Tech,
            "NVDAX-USDT",
            &mut ps_in_range,
            100.0,
            100.0,
            false,
            true,
            true,
        );
        assert!(
            out_ok.filled,
            "DEX-only Tech có giá DexScreener thật trong ngưỡng phải mua được: {:?}",
            out_ok
        );
        assert!(ps_in_range.position.is_some());
        assert_eq!(count_orders(&conn), 1);

        // Giá DEX lệch thật > trần 100 bps (100.4 vs 120) ⇒ chặn FEED_QUOTE_DEVIATION, không bịa số.
        let mut ps_far = V4PairWorkerState::default();
        let out_far = rotation_execute_buy(
            &state,
            &conn,
            None,
            Network::Solana,
            "solana",
            Mode::Paper,
            &mut ctx,
            0.05,
            100.0,
            now_ms + 1_000,
            TEST_REBALANCE_DAY,
            "NVDA",
            AssetSector::Tech,
            "NVDAX-USDT",
            &mut ps_far,
            100.0,
            120.0,
            false,
            true,
            true,
        );
        assert!(!out_far.filled);
        assert_eq!(out_far.action, "FEED_QUOTE_DEVIATION", "{:?}", out_far);

        if let Ok(mut s) = std::net::TcpStream::connect(addr) {
            let _ = s.write_all(
                b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n",
            );
        }
        let _ = handle.join();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_target_vol_pct_wires_into_portfolio_config_with_default_28_and_clamp() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-rot-tvol-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        for (raw, expected) in [
            (None, 0.28),
            (Some("35"), 0.35),
            (Some("1"), 0.05),
            (Some("100"), 0.60),
            (Some("abc"), 0.28),
            (Some("-5"), 0.28),
        ] {
            let mut extra: Vec<(&str, &str)> = vec![("NETWORK", "solana")];
            if let Some(v) = raw {
                extra.push(("V4_TARGET_VOL_PCT", v));
            }
            let state = build_v4_test_state(&dir, v4_agreed_ticker_base_url(), &extra);
            let mut cfg = PortfolioConfig::default();
            apply_target_vol_pct_to_portfolio_config(&state, &mut cfg);
            assert!(
                (cfg.portfolio_target_vol - expected).abs() < 1e-12,
                "V4_TARGET_VOL_PCT={raw:?} => {}, expected {expected}",
                cfg.portfolio_target_vol
            );
        }
        // Hot-update runtime (POST /api/config/runtime cập nhật runtime_v3) phải thắng env cũ.
        let hot_state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[("NETWORK", "solana")],
        );
        let mut rt = hot_state.runtime_v3.blocking_write();
        rt.target_vol_pct = 42.0;
        drop(rt);
        let mut cfg_hot = PortfolioConfig::default();
        apply_target_vol_pct_to_portfolio_config(&hot_state, &mut cfg_hot);
        assert!(
            (cfg_hot.portfolio_target_vol - 0.42).abs() < 1e-12,
            "hot targetVolPct=42 phải áp vào port_cfg, got {}",
            cfg_hot.portfolio_target_vol
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn reconciliation_expected_cash_and_equity_sync_are_consistent_without_double_count() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-reconcile-eq-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(&dir, "http://127.0.0.1:9", &[("NETWORK", "solana")]);
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();

        db::save_pair_state(
            &conn,
            "solana",
            "SOL-USDT",
            &open_position_state(1.0, 100.0),
            1_000,
        )
        .unwrap();
        let mut prices = BTreeMap::new();
        prices.insert("SOL-USDT".to_string(), 150.0);
        // base 1000 + unrealized (1×150 - 100 = 50) = 1050; open value 150 ⇒ cash kỳ vọng 900.
        let expected_before =
            expected_cash_usd_for_network(Some(&state), &conn, Network::Solana, &prices);
        assert!(
            (expected_before - 900.0).abs() < 1e-9,
            "expected_cash phải = portfolio equity - giá trị vị thế mở: {expected_before}"
        );

        let reader = TestBalanceReader::new(&[
            ("WSOL", 2.0),
            ("USDT", 100.0),
            ("USDC", 0.0),
        ]);
        let report = run_startup_reconciliation_with_reader(
            &conn,
            Network::Solana,
            &[String::from("SOL-USDT")],
            &reader,
            &prices,
            Some(expected_before),
            5_000,
        )
        .unwrap();
        assert_eq!(report.synced_pairs, 1);
        assert!(report.stable_drift_recorded, "stablecoin 100 != expected cash 900");

        let ps: V4PairWorkerState = db::load_pair_state(&conn, "solana", "SOL-USDT").unwrap();
        assert_eq!(ps.base_qty, 2.0);
        let pos = ps.position.expect("vẫn giữ vị thế");
        assert_eq!(pos.entry_price, 100.0, "giữ entry_price gốc");
        assert!(
            (pos.notional_usd - 300.0).abs() < 1e-9,
            "notional = onchain × mark price = 2×150"
        );
        assert!(
            (ps.equity_usd - 1_050.0).abs() < 1e-9,
            "unrealized cũ (50) chuyển vào equity đúng một lần, không double count: {}",
            ps.equity_usd
        );
        // Tổng vốn danh mục sau sync = 1000 + (1050-1000) + (giá trị 300 - notional 300) = 1050.
        let expected_after =
            expected_cash_usd_for_network(Some(&state), &conn, Network::Solana, &prices);
        assert!(
            (expected_after - 750.0).abs() < 1e-9,
            "cash sau sync = 1050 - 300 = 750, got {expected_after}"
        );
        // Summary phải dùng base_qty × mark - notional (không dùng notional × mark/entry cũ ⇒ 1200).
        db::upsert_candles_cache(
            &conn,
            "solana:SOL-USDT",
            "1H",
            &[db::CachedCandle {
                ts: 4_000,
                open: 150.0,
                high: 150.0,
                low: 150.0,
                close: 150.0,
                volume: 1.0,
            }],
        )
        .unwrap();
        let summary = compute_live_portfolio_summary(
            &state,
            Some(&conn),
            "solana",
            "SOL-USDT",
            None,
        )
        .unwrap();
        assert!(
            (summary.portfolio_equity_usd - 1_050.0).abs() < 1e-6,
            "summary equity phải = 1050, got {}",
            summary.portfolio_equity_usd
        );
        assert!(
            (summary.deployed_usd - 300.0).abs() < 1e-6,
            "summary deployed phải = 300, got {}",
            summary.deployed_usd
        );
        assert!(
            (summary.portfolio_equity_usd - (expected_after + summary.deployed_usd)).abs() < 1e-6,
            "equity summary phải = expected_cash + giá trị vị thế mở"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn solana_wsol_reader_and_reconcile_preserve_sol_position() {
        let allowlist = engine::chain::allowlist::parse_solana_allowlist_json(include_str!(
            "../../../config/allowlist.solana.json"
        ))
        .unwrap();
        let wsol = allowlist.find_token_by_key("WSOL").unwrap().mint.clone();
        let usdt = allowlist.find_token_by_key("USDT").unwrap().mint.clone();
        let mock = WorkerSolMock::new(&wsol, &usdt);
        *mock.0.wsol.lock().unwrap() = 3_000_000_000;
        // Native SOL chỉ còn đúng rent/fee reserve ⇒ vị thế 3.0 SOL nằm hoàn toàn trong WSOL ATA.
        *mock.0.lamports.lock().unwrap() = Some(10_000_000);
        *mock.0.usdt.lock().unwrap() = 550_000_000;
        let client = SolanaChainClient::new(
            vec![engine::chain::solana::SolanaRpcEndpoint {
                label: "mock".to_string(),
                url: "https://mock-solana-rpc.local".to_string(),
            }],
            mock.clone(),
        )
        .unwrap();
        let reader = SolanaSplBalanceReader {
            client: &client,
            owner: test_worker_keypair().pubkey_base58(),
            allowlist: &allowlist,
        };
        assert!(
            (reader.token_balance_units("WSOL").unwrap() - 3.0).abs() < 1e-9,
            "reader phải đọc WSOL từ SPL ATA"
        );

        let dir = std::env::temp_dir().join(format!(
            "ath-v4-reconcile-sol-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(&dir, "http://127.0.0.1:9", &[("NETWORK", "solana")]);
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        db::save_pair_state(
            &conn,
            "solana",
            "SOL-USDT",
            &open_position_state(3.0, 150.0),
            1_000,
        )
        .unwrap();
        let mut prices = BTreeMap::new();
        prices.insert("SOL-USDT".to_string(), 150.0);
        // equity 1000, open value 450 ⇒ expected cash 550 = đúng USDT on-chain.
        let report = run_startup_reconciliation_with_reader(
            &conn,
            Network::Solana,
            &[String::from("SOL-USDT")],
            &reader,
            &prices,
            Some(550.0),
            5_000,
        )
        .unwrap();
        assert_eq!(report.synced_pairs, 0, "WSOL khớp ⇒ không sync/không xóa vị thế");
        assert!(!report.stable_drift_recorded);
        let ps: V4PairWorkerState = db::load_pair_state(&conn, "solana", "SOL-USDT").unwrap();
        assert_eq!(ps.base_qty, 3.0);
        assert!(ps.position.is_some(), "vị thế SOL thật phải được giữ nguyên");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn solana_wsol_reader_includes_native_sol_and_preserves_legacy_position() {
        let allowlist = engine::chain::allowlist::parse_solana_allowlist_json(include_str!(
            "../../../config/allowlist.solana.json"
        ))
        .unwrap();
        let wsol = allowlist.find_token_by_key("WSOL").unwrap().mint.clone();
        let usdt = allowlist.find_token_by_key("USDT").unwrap().mint.clone();
        let mock = WorkerSolMock::new(&wsol, &usdt);
        // Legacy: WSOL ATA = 0, native SOL = 3.0 SOL + 0.01 SOL reserve (minSolBalanceLamports=10M).
        *mock.0.wsol.lock().unwrap() = 0;
        *mock.0.lamports.lock().unwrap() = Some(3_010_000_000);
        *mock.0.usdt.lock().unwrap() = 550_000_000;
        let client = SolanaChainClient::new(
            vec![engine::chain::solana::SolanaRpcEndpoint {
                label: "mock".to_string(),
                url: "https://mock-solana-rpc.local".to_string(),
            }],
            mock.clone(),
        )
        .unwrap();
        let reader = SolanaSplBalanceReader {
            client: &client,
            owner: test_worker_keypair().pubkey_base58(),
            allowlist: &allowlist,
        };
        assert!(
            (reader.token_balance_units("WSOL").unwrap()).abs() < 1e-9,
            "reader WSOL chỉ đọc SPL ATA (không tự cộng native SOL gas)"
        );
        assert!(
            (reader.legacy_native_sol_units().unwrap() - 3.0).abs() < 1e-9,
            "legacy fallback đọc native SOL trừ reserve"
        );

        let dir = std::env::temp_dir().join(format!(
            "ath-v4-reconcile-native-sol-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(&dir, "http://127.0.0.1:9", &[("NETWORK", "solana")]);
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        db::save_pair_state(
            &conn,
            "solana",
            "SOL-USDT",
            &open_position_state(3.0, 150.0),
            1_000,
        )
        .unwrap();
        let mut prices = BTreeMap::new();
        prices.insert("SOL-USDT".to_string(), 150.0);
        let report = run_startup_reconciliation_with_reader(
            &conn,
            Network::Solana,
            &[String::from("SOL-USDT")],
            &reader,
            &prices,
            Some(550.0),
            5_000,
        )
        .unwrap();
        assert_eq!(
            report.synced_pairs, 0,
            "native SOL đủ qty ⇒ không xóa vị thế legacy"
        );
        let ps: V4PairWorkerState = db::load_pair_state(&conn, "solana", "SOL-USDT").unwrap();
        assert_eq!(ps.base_qty, 3.0);
        assert!(ps.position.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn solana_wsol_reader_does_not_turn_gas_native_sol_into_phantom_position() {
        let allowlist = engine::chain::allowlist::parse_solana_allowlist_json(include_str!(
            "../../../config/allowlist.solana.json"
        ))
        .unwrap();
        let wsol = allowlist.find_token_by_key("WSOL").unwrap().mint.clone();
        let usdt = allowlist.find_token_by_key("USDT").unwrap().mint.clone();
        let mock = WorkerSolMock::new(&wsol, &usdt);
        // Không có vị thế SOL-USDT; ví chỉ có 1.0 SOL native (trong đó > reserve) để trả phí gas.
        *mock.0.wsol.lock().unwrap() = 0;
        *mock.0.lamports.lock().unwrap() = Some(1_010_000_000);
        *mock.0.usdt.lock().unwrap() = 1_000_000_000;
        let client = SolanaChainClient::new(
            vec![engine::chain::solana::SolanaRpcEndpoint {
                label: "mock".to_string(),
                url: "https://mock-solana-rpc.local".to_string(),
            }],
            mock.clone(),
        )
        .unwrap();
        let reader = SolanaSplBalanceReader {
            client: &client,
            owner: test_worker_keypair().pubkey_base58(),
            allowlist: &allowlist,
        };
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-reconcile-gas-phantom-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(&dir, "http://127.0.0.1:9", &[("NETWORK", "solana")]);
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        let mut prices = BTreeMap::new();
        prices.insert("SOL-USDT".to_string(), 150.0);
        let report = run_startup_reconciliation_with_reader(
            &conn,
            Network::Solana,
            &[String::from("SOL-USDT")],
            &reader,
            &prices,
            Some(1_000.0),
            5_000,
        )
        .unwrap();
        assert_eq!(
            report.synced_pairs, 0,
            "native SOL phí gas không được tạo vị thế SOL-USDT ảo"
        );
        assert!(!report.stable_drift_recorded);
        let ps = load_v4_pair_state_compat(&conn, "solana", "SOL-USDT").unwrap();
        assert_eq!(rotation_position_qty(&ps), 0.0);
        assert!(ps.position.is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn solana_keypair_falls_back_to_legacy_private_key_on_runtime_switch() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-sol-key-fallback-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            "http://127.0.0.1:9",
            &[
                ("NETWORK", "Arbitrum One"),
                (
                    "PRIVATE_KEY",
                    "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20",
                ),
            ],
        );
        let kp = solana_keypair_from_state(&state).expect("fallback PRIVATE_KEY phải parse được");
        assert_eq!(kp.pubkey_base58(), test_worker_keypair().pubkey_base58());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rotation_sell_legacy_native_sol_position_enables_wrap_and_unwrap() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-sell-native-sol-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[
                ("NETWORK", "solana"),
                ("MODE", "LIVE"),
                ("LIVE_CONFIRM", "CONFIRM_LIVE"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        let live = worker_sol_live_ctx(150.0);
        *live.mock.0.wsol.lock().unwrap() = 0;
        *live.mock.0.lamports.lock().unwrap() = Some(3_010_000_000);
        *live.mock.0.usdt.lock().unwrap() = 550_000_000;
        let mut ctx = worker_sol_live_context(&live, 150.0);
        let mut ps = open_position_state(3.0, 150.0);
        let out = rotation_execute_sell(
            &state,
            &conn,
            None,
            Network::Solana,
            "solana",
            Mode::Live,
            &mut ctx,
            0.025,
            100.0,
            6_000,
            "SOL-USDT",
            "SOL-USDT",
            &mut ps,
            3.0,
            150.0,
            "ROTATION_REBALANCE_EXIT",
            "rot-sell-legacy-native-sol".to_string(),
        );
        assert!(out.filled, "SELL vị thế legacy native SOL phải khớp: {:?}", out);
        assert!(ps.position.is_none(), "full exit phải đóng vị thế");
        assert_eq!(
            *live.mock.0.swap_wrap_flags.lock().unwrap(),
            vec![true],
            "SELL native SOL (WSOL ATA=0) phải bật wrapAndUnwrapSol=true"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn recovery_blocks_entry_until_confirmed_order_pair_state_is_synced_from_onchain() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-recovery-sync-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let live = worker_sol_live_ctx(150.0);
        let owner = live.keypair.pubkey_base58();
        *live.mock.0.wsol.lock().unwrap() = 3_000_000_000;
        *live.mock.0.lamports.lock().unwrap() = Some(10_000_000);
        *live.mock.0.usdt.lock().unwrap() = 550_000_000;
        let mut state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[("NETWORK", "solana"), ("WALLET_ADDRESS", owner.as_str())],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        db::insert_order(
            &conn,
            &db::OrderRow {
                id: "ord-recovery-confirmed-1".to_string(),
                client_order_id: "cid-recovery-confirmed-1".to_string(),
                network: "solana".to_string(),
                pair: "SOL-USDT".to_string(),
                side: "BUY".to_string(),
                status: "BROADCAST".to_string(),
                amount_in: "150000000".to_string(),
                min_amount_out: "1000000000".to_string(),
                amount_out: Some("3000000000".to_string()),
                tx_hash: Some("sig-recovery-confirmed-1".to_string()),
                fee_tier: None,
                nonce: None,
                last_valid_block_height: Some(280_000_100),
                error_code: None,
                error_message: None,
                created_ms: 1_000,
                updated_ms: 1_000,
            },
        )
        .unwrap();

        // Allowlist chưa nạp ⇒ không sync được pair_states ⇒ order giữ CONFIRMED, entry_allowed=false.
        state.solana_allowlist = None;
        let chain_reader = V4OrderChainReader::new(None, Some(&live.client));
        let reader = V4RecoveryChainReader {
            inner: &chain_reader,
            state: &state,
            sol_client: Some(&live.client),
            wallet: Some(owner.clone()),
        };
        let blocked = run_v4_recovery_gate(&conn, &reader, 2_000).unwrap();
        assert!(!blocked.entry_allowed, "chưa sync xong ⇒ phải chặn entry");
        assert_eq!(
            db::get_order(&conn, "ord-recovery-confirmed-1")
                .unwrap()
                .unwrap()
                .status,
            "CONFIRMED"
        );
        let ps_before: V4PairWorkerState =
            db::load_pair_state(&conn, "solana", "SOL-USDT").unwrap_or_default();
        assert!(ps_before.position.is_none());

        // Nạp allowlist ⇒ tick startup kế tiếp retry order CONFIRMED, sync WSOL 3.0 vào pair_states,
        // chuyển Confirmed -> Reconciled và mở entry_allowed.
        state.solana_allowlist = Some(Arc::new(live.allowlist.clone()));
        let reader = V4RecoveryChainReader {
            inner: &chain_reader,
            state: &state,
            sol_client: Some(&live.client),
            wallet: Some(owner),
        };
        let ok = run_v4_recovery_gate(&conn, &reader, 3_000).unwrap();
        assert!(ok.entry_allowed, "đã sync xong mới được mở entry");
        assert_eq!(
            db::get_order(&conn, "ord-recovery-confirmed-1")
                .unwrap()
                .unwrap()
                .status,
            "RECONCILED"
        );
        let ps_after: V4PairWorkerState =
            db::load_pair_state(&conn, "solana", "SOL-USDT").unwrap();
        assert_eq!(ps_after.base_qty, 3.0);
        let pos_after = ps_after.position.expect("phải có vị thế sau sync");
        assert!(
            pos_after.entry_price > 0.0,
            "entry_price phải lấy từ giá fill order (150 USDT / 3 SOL = 50), got {}",
            pos_after.entry_price
        );
        assert!(
            pos_after.notional_usd > 0.0,
            "notional_usd phải > 0 sau sync, got {}",
            pos_after.notional_usd
        );
        assert_eq!(ps_after.last_action, "RECONCILED_ONCHAIN");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn confirmed_order_without_reference_price_fails_instead_of_writing_zero_entry() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-recovery-noref-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let live = worker_sol_live_ctx(150.0);
        let owner = live.keypair.pubkey_base58();
        *live.mock.0.wsol.lock().unwrap() = 3_000_000_000;
        *live.mock.0.lamports.lock().unwrap() = Some(10_000_000);
        let mut state = build_v4_test_state(
            &dir,
            "http://127.0.0.1:9",
            &[("NETWORK", "solana"), ("WALLET_ADDRESS", owner.as_str())],
        );
        state.solana_allowlist = Some(Arc::new(live.allowlist.clone()));
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        let order = db::OrderRow {
            id: "ord-no-ref".to_string(),
            client_order_id: "cid-no-ref".to_string(),
            network: "solana".to_string(),
            pair: "SOL-USDT".to_string(),
            side: "BUY".to_string(),
            status: "CONFIRMED".to_string(),
            amount_in: "bad".to_string(),
            min_amount_out: "0".to_string(),
            amount_out: None,
            tx_hash: Some("sig-no-ref".to_string()),
            fee_tier: None,
            nonce: None,
            last_valid_block_height: None,
            error_code: None,
            error_message: None,
            created_ms: 1_000,
            updated_ms: 1_000,
        };
        db::insert_order(&conn, &order).unwrap();
        let err = sync_confirmed_order_pair_state(
            &state,
            &conn,
            &order,
            Some(&live.client),
            Some(&owner),
            2_000,
        )
        .unwrap_err();
        assert!(err.contains("NO_REFERENCE_PRICE"), "{err}");
        let ps: V4PairWorkerState =
            db::load_pair_state(&conn, "solana", "SOL-USDT").unwrap_or_default();
        assert!(
            ps.position.is_none(),
            "không được ghi pair_state entry/notional = 0 khi thiếu giá tham chiếu"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn expected_cash_empty_pair_states_returns_base_capital_no_false_drift() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-reconcile-empty-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(&dir, "http://127.0.0.1:9", &[("NETWORK", "solana")]);
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        let prices = BTreeMap::new();
        let expected =
            expected_cash_usd_for_network(Some(&state), &conn, Network::Solana, &prices);
        assert!(
            (expected - DEFAULT_INITIAL_EQUITY_USD).abs() < 1e-9,
            "DB chưa có pair_states ⇒ expected cash = vốn gốc {DEFAULT_INITIAL_EQUITY_USD}, got {expected}"
        );
        let reader = TestBalanceReader::new(&[("USDT", 1_000.0), ("USDC", 0.0)]);
        let report = run_startup_reconciliation_with_reader(
            &conn,
            Network::Solana,
            &[],
            &reader,
            &prices,
            Some(expected),
            5_000,
        )
        .unwrap();
        assert!(report.stable_checked);
        assert!(
            !report.stable_drift_recorded,
            "ví đúng vốn gốc ⇒ không được ghi RECONCILE_DRIFT_DETECTED giả"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn live_pre_rebalance_reconciliation_passes_real_expected_cash_usd() {
        let dir = std::env::temp_dir().join(format!(
            "ath-v4-reconcile-live-cash-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();
        let state = build_v4_test_state(
            &dir,
            v4_agreed_ticker_base_url(),
            &[("NETWORK", "solana")],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();
        db::save_pair_state(
            &conn,
            "solana",
            "SOL-USDT",
            &open_position_state(3.0, 150.0),
            1_000,
        )
        .unwrap();
        let live = worker_sol_live_ctx(150.0);
        *live.mock.0.wsol.lock().unwrap() = 3_000_000_000;
        *live.mock.0.lamports.lock().unwrap() = Some(10_000_000);
        *live.mock.0.usdt.lock().unwrap() = 100_000_000; // 100 USDT, expected cash 550
        let mut ctx = worker_sol_live_context(&live, 150.0);
        let report = maybe_reconcile_live_rotation(
            &state,
            &conn,
            Network::Solana,
            &[String::from("SOL-USDT")],
            Mode::Live,
            &mut ctx,
            5_000,
        )
        .expect("reconciliation result");
        assert_eq!(report.synced_pairs, 0, "WSOL khớp 3.0");
        assert!(
            report.stable_drift_recorded,
            "phải phát drift vì expected cash 550 != on-chain 100"
        );
        let events = list_events(&conn);
        let drift = events
            .iter()
            .find(|(e, p)| e == RECONCILE_DRIFT_DETECTED && p["asset"] == "USDT+USDC")
            .expect("stable drift event");
        let recorded = drift.1["recordedUsd"].as_f64().unwrap();
        assert!(
            (recorded - 550.0).abs() < 1e-6,
            "expected_cash_usd thật phải = 1000 - 3×150 = 550, got {recorded}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
