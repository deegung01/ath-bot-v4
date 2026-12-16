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
    V4Action, V4PositionState, V4Strategy, V4StrategyConfig,
};

use crate::app::AppState;
use crate::execution::{
    ArbitrumLiveContext, ExecSide, ExecutionAdapter, ExecutionContext, OrderExecRequest,
    SolanaLiveContext, V4OrderChainReader,
};
use crate::supabase::SupabaseConfig;

pub const DEFAULT_INITIAL_EQUITY_USD: f64 = 1_000.0;
const MAX_PAPER_SUMMARY_ROWS: usize = 100;
const FALLBACK_ARB_GAS_USD: f64 = 0.05;
const FALLBACK_SOL_GAS_USD: f64 = 0.01;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum V4TickOutcome {
    Halted,
    RecoveryBlocked(String),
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

/// Chạy 1 tick theo `STRATEGY_VERSION` hiện hành (`V4` hoặc `V3`).
pub fn parse_enabled_pairs_raw(raw: Option<&str>, fallback_pair: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in raw.unwrap_or("").split(',') {
        let trimmed = part.trim();
        if trimmed.is_empty() {
            continue;
        }
        let (canonical, _, _) = crate::feeds::normalize_trading_pair(trimmed);
        let s = canonical.to_string();
        if !out.contains(&s) {
            out.push(s);
        }
    }
    if out.is_empty() {
        let (canonical, _, _) = crate::feeds::normalize_trading_pair(fallback_pair);
        out.push(canonical.to_string());
    }
    out
}

pub fn parse_enabled_pairs(state: &AppState, fallback_pair: &str) -> Vec<String> {
    let raw = env_or_process(state, "ENABLED_PAIRS");
    parse_enabled_pairs_raw(raw.as_deref(), fallback_pair)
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
                for pair in pairs {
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
            "SELECT COUNT(*) FROM events WHERE event IN ('V4_EXIT', 'V4_BUY_REJECTED', 'RECOVERY_GATE') AND id > ?1",
            rusqlite::params![reset_event_id],
            |r| r.get(0),
        )
        .unwrap_or(0);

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
        "alertCodes": {},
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

    let live_confirmed = env_or_process(state, "LIVE_CONFIRM")
        .is_some_and(|v| v.trim() == "CONFIRM_LIVE");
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
    let (canonical_pair, _, _) = crate::feeds::normalize_trading_pair(raw_pair);
    let exec_mode = resolve_exec_mode(state);
    let sb = SupabaseConfig::from_env_map(&state.env);
    let heartbeat_path = state.heartbeat_file();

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
    let consensus = state
        .feeds
        .consensus_candles_cached(
            &db_path,
            net_str,
            canonical_pair,
            &tf,
            V4_WARMUP_BARS + 20,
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
    let eval = strategy.step_bar(&last_bar, pair_state.equity_usd, est_gas_usd);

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

            let portfolio_summary = compute_live_portfolio_summary(
                state,
                Some(&conn),
                net_str,
                canonical_pair,
                Some((canonical_pair, eval_regime, eval_regime_prob, eval_yz_vol)),
            )?;

            if portfolio_summary.rotation_plan.portfolio_dd_halted {
                pair_state.position = None;
                action_label = "PORTFOLIO_DD_HALT".to_string();
                reason_label = "PORTFOLIO_DD_10PCT_HALT".to_string();
                let _ = db::insert_event(
                    &conn,
                    now_ms,
                    "V4_BUY_REJECTED",
                    &json!({
                        "network": net_str,
                        "pair": canonical_pair,
                        "code": "PORTFOLIO_DD_HALT",
                        "portfolioDd": portfolio_summary.rotation_plan.portfolio_dd,
                    })
                    .to_string(),
                );
            } else {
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
            };

            let outcome = ExecutionAdapter::execute_order(&conn, &req, exec_ctx);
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
    let enabled_pairs = parse_enabled_pairs(state, active_pair);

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
                db::load_candles_cache(c, &cache_key, "1H", 725).unwrap_or_default()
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
    let stored_peak = conn
        .and_then(|c| db::get_runtime_config(c, "v4_portfolio_peak_equity_usd").ok().flatten())
        .and_then(|r| serde_json::from_str::<f64>(&r.value_json).ok())
        .filter(|v| v.is_finite() && *v > 0.0);
    let portfolio_peak_equity_usd = stored_peak
        .unwrap_or(base_capital_usd)
        .max(base_capital_usd)
        .max(portfolio_equity_usd);

    if let Some(c) = conn {
        if stored_peak.is_none_or(|prev| portfolio_peak_equity_usd > prev + 1e-6) {
            let _ = db::set_runtime_config(
                c,
                "v4_portfolio_peak_equity_usd",
                &format!("{portfolio_peak_equity_usd:.6}"),
                now_ms,
            );
        }
    }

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

    let rotation_plan = engine::v4_portfolio::compute_rotation_plan(
        &snapshots,
        portfolio_equity_usd,
        portfolio_peak_equity_usd,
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
    async fn multipair_cycles_stay_open_and_paper_reset_and_hot_v3_v4_switch_hold() {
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

        // Hot-switch STRATEGY_VERSION V4 -> V3 -> V4 via POST /api/config/runtime + run_strategy_tick_once
        let to_v3 = HttpRequest::builder()
            .method("POST")
            .uri("/api/config/runtime")
            .header(header::AUTHORIZATION, &bearer)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(r#"{"strategyVersion":"V3","tradingPair":"ETH-USDT"}"#))
            .unwrap();
        assert_eq!(
            crate::app::router(state.clone()).oneshot(to_v3).await.unwrap().status(),
            StatusCode::OK
        );
        run_strategy_tick_once(&state).await.unwrap();
        let hb_v3: Value = serde_json::from_str(
            &std::fs::read_to_string(state.heartbeat_file()).unwrap(),
        )
        .unwrap();
        assert_eq!(hb_v3["strategyVersion"], json!("V3"));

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
    fn parse_enabled_pairs_deduplicates_and_normalizes() {
        let pairs = parse_enabled_pairs_raw(
            Some("CBBTC-USDT, NVDAX-USDT, SPCX-USDC, ANT-USDT, CBBTC-USDC"),
            "ETH-USDT",
        );
        assert_eq!(
            pairs,
            vec![
                "CBBTC-USDT".to_string(),
                "NVDAX-USDT".to_string(),
                "SPCX-USDT".to_string(),
                "ANT-USDT".to_string(),
            ]
        );
    }

    #[test]
    fn portfolio_rotation_shares_capital_caps_weight_and_halts_at_10pct_dd() {
        let dir = std::env::temp_dir().join(format!("ath-v4-port-rot-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let state = build_v4_test_state(
            &dir,
            "http://127.0.0.1:9",
            &[
                ("NETWORK", "solana"),
                ("ENABLED_PAIRS", "CBBTC-USDT,NVDAX-USDT,SPCX-USDT,ANT-USDT"),
            ],
        );
        let conn = db::open_file(&state.db_path()).unwrap();
        db::migrate(&conn).unwrap();

        // Seed 4 pairs each with default $1,000 state -> shared portfolio equity MUST be $1,000, NOT $4,000!
        for p in ["CBBTC-USDT", "NVDAX-USDT", "SPCX-USDT", "ANT-USDT"] {
            db::save_pair_state(&conn, "solana", p, &V4PairWorkerState::default(), 1_000).unwrap();
        }
        let summary =
            compute_live_portfolio_summary(&state, Some(&conn), "solana", "CBBTC-USDT", None)
                .unwrap();
        assert!(
            (summary.portfolio_equity_usd - 1_000.0).abs() < 1e-6,
            "4 pairs must share $1,000 base capital, got {}",
            summary.portfolio_equity_usd
        );
        assert!(!summary.rotation_plan.portfolio_dd_halted);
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
        assert!(
            halted_summary.rotation_plan.portfolio_dd_halted,
            "11% portfolio drawdown must trigger portfolio_dd_halted"
        );
        assert!(halted_summary
            .rotation_plan
            .allocations
            .iter()
            .all(|a| !a.selected && a.target_notional_usd == 0.0));

        let _ = std::fs::remove_dir_all(&dir);
    }
}
