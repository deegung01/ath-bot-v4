//! Autonomous V3 24/7 Paper/Observer Worker (F5).
//!
//! Runs on a configurable interval (`V3_WORKER_INTERVAL_S`, default 60s) with an immediate initial
//! tick on startup, evaluates newly closed 1H candles (`hour_index` idempotency), simulates PAPER
//! fills (fee + L2 gas + net PnL), persists atomically to SQLite + `paper-summary.json`, mirrors to
//! Supabase when configured, and dispatches Telegram push alerts on key V3 events.

use std::collections::BTreeMap;
use std::path::Path;

use engine::db::{self, TradeRecord};
use engine::v3_engine::{
    compute_v3_indicators, evaluate_v3_bar, Candle1H, ExitReason, V3Action, V3Config, V3State,
    V3_WARMUP_CANDLES_1H,
};
use rusqlite::Connection;
use serde_json::{json, Value};

use crate::app::AppState;
use crate::market::u256_to_u128;
use crate::supabase::SupabaseConfig;

const DEFAULT_INITIAL_EQUITY_USD: f64 = 1_000.0;
const DEFAULT_POOL_FEE_BPS: f64 = 5.0;
const FALLBACK_GAS_USD: f64 = 0.008;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TickOutcome {
    Halted,
    NonPaperSkipped,
    WarmupInsufficient(usize),
    AlreadyProcessed(u64),
    Evaluated { hour_index: u64, action: String },
}

fn env_or_process(state: &AppState, key: &str) -> Option<String> {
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

pub(crate) fn worker_interval_secs(state: &AppState) -> u64 {
    env_or_process(state, "V3_WORKER_INTERVAL_S")
        .and_then(|v| v.parse::<u64>().ok())
        .map(|s| s.max(1))
        .unwrap_or(60)
}

#[cfg(test)]
fn strategy_is_v3(state: &AppState) -> bool {
    if let Ok(rt) = state.runtime_v3.try_read() {
        return rt.normalized_strategy_version() == "V3";
    }
    env_or_process(state, "STRATEGY_VERSION")
        .map(|v| v.eq_ignore_ascii_case("V3"))
        .unwrap_or(false)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkerExecMode {
    Paper,
    DryRun,
    Live,
}

fn resolve_worker_exec_mode(state: &AppState) -> WorkerExecMode {
    let exec_env = env_or_process(state, "EXECUTION_MODE");
    if state.config.mode == engine::config::Mode::Live
        || exec_env
            .as_deref()
            .is_some_and(|v| v.eq_ignore_ascii_case("LIVE"))
    {
        WorkerExecMode::Live
    } else if state.config.mode == engine::config::Mode::DryRun
        || exec_env
            .as_deref()
            .is_some_and(|v| v.eq_ignore_ascii_case("DRY_RUN"))
    {
        WorkerExecMode::DryRun
    } else {
        WorkerExecMode::Paper
    }
}

pub struct LiveGuardContext {
    pub allowlist: engine::chain::allowlist::BroadcastAllowlist,
    pub router: alloy::primitives::Address,
    pub token_usd: alloy::primitives::Address,
    pub token_eth: alloy::primitives::Address,
    pub wallet: alloy::primitives::Address,
    pub private_key: String,
}

pub fn check_live_guards(
    state: &AppState,
    est_gas_usd: f64,
    cfg: &V3Config,
) -> Result<LiveGuardContext, Vec<&'static str>> {
    let mut blockers: Vec<&'static str> = Vec::new();
    if state.config.mode != engine::config::Mode::Live {
        blockers.push("MODE != LIVE");
    }
    if !env_or_process(state, "LIVE_CONFIRM").is_some_and(|v| v.trim() == "CONFIRM_LIVE") {
        blockers.push("LIVE_CONFIRM != CONFIRM_LIVE");
    }
    let pk = env_or_process(state, "PRIVATE_KEY").unwrap_or_default();
    let signer_opt = if pk.is_empty() {
        None
    } else {
        engine::chain::signer::make_signer(&pk).ok()
    };
    if signer_opt.is_none() {
        blockers.push("PRIVATE_KEY invalid or missing");
    }
    if state.kill_switch().halted() {
        blockers.push("Kill switch halted");
    }
    if est_gas_usd > cfg.max_gas_usd_per_tx {
        blockers.push("est_gas_usd > max_gas_usd");
    }

    let allowlist_res = crate::market::allowlist_of(state);
    let specs_res = crate::market::token_specs_of(state);
    let (allowlist, router, token_usd, token_eth) = match (allowlist_res, specs_res) {
        (Ok(al), Ok(specs)) => match (al.single_target(), crate::market::pair_of(&specs)) {
            (Ok(router), Some((usd, eth))) => (al, router, usd.address, eth.address),
            _ => {
                blockers.push("Allowlist missing router or pair");
                return Err(blockers);
            }
        },
        _ => {
            blockers.push("Allowlist unreadable");
            return Err(blockers);
        }
    };

    if !blockers.is_empty() {
        return Err(blockers);
    }
    let signer = signer_opt.expect("checked");
    use engine::chain::signer::Signer;
    Ok(LiveGuardContext {
        allowlist,
        router,
        token_usd,
        token_eth,
        wallet: signer.address(),
        private_key: pk,
    })
}

#[allow(clippy::too_many_arguments)]
pub fn execute_guarded_onchain_swap(
    mode: WorkerExecMode,
    allowlist: &engine::chain::allowlist::BroadcastAllowlist,
    router: alloy::primitives::Address,
    token_in: alloy::primitives::Address,
    token_out: alloy::primitives::Address,
    wallet: alloy::primitives::Address,
    amount_in: alloy::primitives::U256,
    amount_out_minimum: alloy::primitives::U256,
    fee: u32,
    signer: Option<&dyn engine::chain::signer::Signer>,
    sign_params: Option<&engine::chain::signer::SignParams>,
    attempt: &mut engine::chain::writer::BroadcastAttempt,
    sender: Option<&dyn engine::chain::writer::RawSender>,
) -> Result<Option<String>, String> {
    let params = engine::uniswap::encode::SwapParams {
        token_in,
        token_out,
        fee,
        recipient: wallet,
        amount_in,
        amount_out_minimum,
        sqrt_price_limit_x96: None,
    };
    let tx_req = engine::uniswap::encode::encode_swap(router, &params)?;
    let expected = engine::uniswap::encode::SwapExpectation {
        router,
        wallet,
        token_in,
        token_out,
        fee,
        amount_in,
        amount_out_minimum,
    };
    let verified = engine::uniswap::encode::verify_encoded_swap(&tx_req, &expected);
    if !verified.ok {
        return Err(format!("verify_encoded_swap failed: {:?}", verified.problems));
    }
    allowlist
        .check(tx_req.to)
        .map_err(|e| format!("{}: {}", e.code, e.detail))?;

    match mode {
        WorkerExecMode::Paper | WorkerExecMode::DryRun => Ok(None),
        WorkerExecMode::Live => {
            let signer = signer.ok_or_else(|| "missing signer".to_string())?;
            let sp = sign_params.ok_or_else(|| "missing sign_params".to_string())?;
            let sender = sender.ok_or_else(|| "missing sender".to_string())?;
            let signed = signer.sign(&tx_req, sp)?;
            engine::chain::signer::assert_fields_unchanged(&signed.raw, &tx_req, sp)?;
            let hash = engine::chain::writer::send_raw_once(attempt, sender, &signed.raw)?;
            Ok(Some(format!("{hash:#x}")))
        }
    }
}

#[cfg(test)]
fn execution_mode_is_paper(state: &AppState) -> bool {
    resolve_worker_exec_mode(state) == WorkerExecMode::Paper
}

fn effective_v3_config(state: &AppState) -> V3Config {
    let mut merged: BTreeMap<String, String> = (*state.env).clone();
    for key in [
        "V3_CAPITAL_MODE",
        "V3_ORDER_SIZE_PCT",
        "V3_HARD_SL_BPS",
        "V3_TRAIL_ACTIVATE_BPS",
        "V3_TRAIL_DISTANCE_BPS",
        "MAX_SLIPPAGE_BPS",
        "CIRCUIT_BREAKER_SL_STREAK",
        "CIRCUIT_BREAKER_LOCK_H",
        "V3_SL_COOLDOWN_H",
        "V3_TP_COOLDOWN_H",
        "VOL_SHOCK_MAX_1H_PCT",
        "MAX_GAS_USD_PER_TX",
    ] {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() && merged.get(key).map(|s| s.trim().is_empty()).unwrap_or(true) {
                merged.insert(key.to_string(), trimmed.to_string());
            }
        }
    }
    let mut cfg = V3Config::from_env(&merged);
    let overrides = state.runtime_v3.blocking_read().clone();
    overrides.apply_to_v3_config(&mut cfg);
    cfg
}

pub(crate) fn estimate_l2_gas_usd(state: &AppState, eth_usd: f64) -> f64 {
    if !eth_usd.is_finite() || eth_usd <= 0.0 {
        return FALLBACK_GAS_USD;
    }
    let Some(gas_price) = state.reader.get_gas_price().ok() else {
        return FALLBACK_GAS_USD;
    };
    let l1_base_fee = engine::chain::gas_l1::read_l1_base_fee_wei(&*state.reader);
    let est = engine::gas::swap_cost_usd(
        engine::gas::RESERVE_SWAP_GAS_UNITS,
        u256_to_u128(gas_price),
        eth_usd,
        None,
        l1_base_fee.map(u256_to_u128),
        None,
    );
    if est.is_finite() && est > 0.0 {
        est
    } else {
        FALLBACK_GAS_USD
    }
}

fn raw_units(amount: f64, decimals: i32) -> String {
    if !amount.is_finite() || amount <= 0.0 {
        return "0".to_string();
    }
    let scaled = (amount * 10f64.powi(decimals)).round();
    if !scaled.is_finite() || scaled <= 0.0 {
        "0".to_string()
    } else {
        format!("{scaled:.0}")
    }
}

/// Execute one synchronous-safe V3 worker tick inside `spawn_blocking` and send any Telegram push alert.
pub async fn run_v3_worker_tick(state: &AppState) -> Result<TickOutcome, String> {
    let state_for_block = state.clone();
    let (outcome, alert_msg) = crate::app::blocking("v3-worker", move || {
        run_v3_worker_tick_sync(&state_for_block)
    })
    .await??;

    if let Some(msg) = alert_msg {
        crate::telegram::send_push_alert(state, &msg).await;
    }
    Ok(outcome)
}

fn sync_bot_heartbeat(state: &AppState, sb: Option<&SupabaseConfig>, status: &str, now_ms: i64) {
    let Some(sb_cfg) = sb else { return };
    let deploy = if state.cloud_mode { "CLOUD" } else { "LOCAL" };
    let net = state.config.network.as_str();
    let instance_id = env_or_process(state, "BOT_INSTANCE_ID").unwrap_or_else(|| {
        format!("{}-{}", deploy.to_ascii_lowercase(), net.to_ascii_lowercase().replace(' ', "-"))
    });
    let name = env_or_process(state, "BOT_INSTANCE_NAME")
        .unwrap_or_else(|| format!("ATH Bot ({deploy} · {net})"));
    let row = crate::supabase::BotInstanceRow {
        instance_id,
        license_key: None,
        name,
        deployment_mode: deploy.to_string(),
        network: net.to_string(),
        execution_mode: state.config.mode.as_str().to_string(),
        last_heartbeat_ms: Some(now_ms),
        status: status.to_string(),
    };
    if let Err(err) = sb_cfg.upsert_bot_instance(&row) {
        tracing::warn!(error = %err, "v3_worker: heartbeat sync failed");
    }
}

fn run_v3_worker_tick_sync(state: &AppState) -> Result<(TickOutcome, Option<String>), String> {
    let data_dir = state.data_dir();
    std::fs::create_dir_all(&data_dir)
        .map_err(|e| format!("v3_worker_mkdir({}): {e}", data_dir.display()))?;

    let db_path = state.db_path();
    let conn = db::open_file(&db_path).map_err(|e| format!("v3_worker_db_open: {e}"))?;
    db::migrate(&conn).map_err(|e| format!("v3_worker_db_migrate: {e}"))?;

    let now_ms = state.now_ms();
    let sb = SupabaseConfig::from_env_map(&state.env);
    let heartbeat_path = state.heartbeat_file();
    let rt_snap = state.runtime_v3.blocking_read().clone();
    let net_str = rt_snap.network_enum().as_str();
    let pair_str = rt_snap.trading_pair.clone();

    if state.kill_switch().halted() {
        let _ = crate::v4_worker::write_heartbeat_atomic(
            &heartbeat_path,
            &json!({
                "strategyVersion": "V3",
                "status": "HALTED",
                "network": net_str,
                "pair": pair_str,
                "mode": state.config.mode.as_str(),
                "atMs": now_ms,
            }),
        );
        sync_bot_heartbeat(state, sb.as_ref(), "HALTED", now_ms);
        return Ok((TickOutcome::Halted, None));
    }

    let exec_mode = resolve_worker_exec_mode(state);
    let live_ctx = if exec_mode == WorkerExecMode::Live {
        let cfg_preview = effective_v3_config(state);
        match check_live_guards(state, FALLBACK_GAS_USD, &cfg_preview) {
            Ok(ctx) => Some(ctx),
            Err(blockers) => {
                let _ = crate::v4_worker::write_heartbeat_atomic(
                    &heartbeat_path,
                    &json!({
                        "strategyVersion": "V3",
                        "status": "LIVE_SKIPPED",
                        "network": net_str,
                        "pair": pair_str,
                        "mode": state.config.mode.as_str(),
                        "atMs": now_ms,
                    }),
                );
                sync_bot_heartbeat(state, sb.as_ref(), "LIVE_SKIPPED", now_ms);
                tracing::warn!(
                    ?blockers,
                    "v3_worker skipped bar execution because LIVE guards are not satisfied"
                );
                return Ok((TickOutcome::NonPaperSkipped, None));
            }
        }
    } else {
        None
    };

    let _ = crate::v4_worker::write_heartbeat_atomic(
        &heartbeat_path,
        &json!({
            "strategyVersion": "V3",
            "status": "RUNNING",
            "network": net_str,
            "pair": pair_str,
            "mode": state.config.mode.as_str(),
            "entryAllowed": true,
            "unresolvedOrders": 0,
            "atMs": now_ms,
        }),
    );
    sync_bot_heartbeat(state, sb.as_ref(), "RUNNING", now_ms);

    let mut v3_state = db::load_v3_state(&conn).map_err(|e| format!("v3_worker_load_state: {e}"))?;
    if !v3_state.active && v3_state.last_bar_h == 0 && v3_state.equity_usd == 0.0 {
        if let Some(ref sb_cfg) = sb {
            match sb_cfg.fetch_v3_state() {
                Ok(Some(remote)) => {
                    v3_state = remote;
                    let _ = db::save_v3_state(&conn, &v3_state, now_ms);
                }
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!(error = %e, "v3_worker: Supabase fetch_v3_state failed; continuing with local SQLite");
                }
            }
        }
    }

    let cap_bps = state
        .env_f64("MAX_FEED_QUOTE_DEVIATION_BPS")
        .unwrap_or(100.0);
    let trading_pair = state.runtime_v3.blocking_read().trading_pair.clone();
    let consensus = state
        .feeds
        .consensus_candles_for_pair(&trading_pair, "1H", V3_WARMUP_CANDLES_1H, cap_bps)
        .map_err(|e| format!("v3_worker_candles: {e}"))?;

    let mut candles_1h: Vec<Candle1H> = consensus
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
    candles_1h.sort_by_key(|c| c.hour_index);
    candles_1h.dedup_by_key(|c| c.hour_index);

    if candles_1h.len() < V3_WARMUP_CANDLES_1H {
        return Ok((TickOutcome::WarmupInsufficient(candles_1h.len()), None));
    }

    let last_bar = *candles_1h.last().expect("checked non-empty");
    if last_bar.hour_index <= v3_state.last_bar_h {
        return Ok((TickOutcome::AlreadyProcessed(last_bar.hour_index), None));
    }

    let Some(ind) = compute_v3_indicators(&candles_1h) else {
        return Ok((TickOutcome::WarmupInsufficient(candles_1h.len()), None));
    };

    let cfg = effective_v3_config(state);
    let est_gas_usd = estimate_l2_gas_usd(state, last_bar.close);
    let prev_state = v3_state.clone();
    let equity_before = v3_state.effective_equity_usd(DEFAULT_INITIAL_EQUITY_USD);
    v3_state.last_bar_h = last_bar.hour_index;

    let action = evaluate_v3_bar(
        &cfg,
        &mut v3_state,
        last_bar,
        ind,
        equity_before,
        est_gas_usd,
    );

    let mut mirrored_trade: Option<TradeRecord> = None;
    let mut cloud_events: Vec<(&'static str, Value)> = Vec::new();
    let mut alert_msg: Option<String> = None;
    let action_label: String;
    let mut cycle_ref: Option<String> = v3_state.open_cycle_id.clone();

    match action {
        V3Action::Buy {
            notional_usd,
            hard_sl_px,
            max_slippage_bps,
        } => {
            action_label = "BUY".to_string();
            let cycle_id = format!("v3-{}", last_bar.hour_index);
            let trade_id = format!("{cycle_id}-BUY");
            cycle_ref = Some(cycle_id.clone());

            // Ensure partial unique index on `cycles(symbol) WHERE state = 'OPEN'` cannot conflict for V3.
            let _ = conn.execute(
                "UPDATE cycles SET state = 'SUPERSEDED' WHERE state = 'OPEN' AND symbol = 'WETH/USDT0'",
                [],
            );
            db::open_cycle(&conn, &cycle_id, "WETH/USDT0", now_ms)
                .map_err(|e| format!("v3_worker_open_cycle: {e}"))?;

            let eth_qty = if last_bar.close > 0.0 {
                notional_usd / last_bar.close
            } else {
                0.0
            };
            let mut broadcast_tx_hash: Option<String> = None;
            let mut trade_mode = match exec_mode {
                WorkerExecMode::Paper => "PAPER",
                WorkerExecMode::DryRun => "DRY_RUN",
                WorkerExecMode::Live => "LIVE",
            };
            if exec_mode == WorkerExecMode::DryRun {
                if let (Ok(al), Ok(specs)) = (
                    crate::market::allowlist_of(state),
                    crate::market::token_specs_of(state),
                ) {
                    if let (Ok(router), Some((usd, eth))) =
                        (al.single_target(), crate::market::pair_of(&specs))
                    {
                        let amt_in = alloy::primitives::U256::from((notional_usd * 1e6).round() as u128);
                        let mut attempt = engine::chain::writer::BroadcastAttempt::new();
                        let _ = execute_guarded_onchain_swap(
                            WorkerExecMode::DryRun,
                            &al,
                            router,
                            usd.address,
                            eth.address,
                            alloy::primitives::Address::ZERO,
                            amt_in,
                            alloy::primitives::U256::ZERO,
                            500,
                            None,
                            None,
                            &mut attempt,
                            None,
                        );
                    }
                }
            } else if exec_mode == WorkerExecMode::Live {
                if let Some(ref ctx) = live_ctx {
                    if let Some(primary_rpc) = engine::chain::resolve_rpc_endpoints(&state.env)
                        .into_iter()
                        .next()
                    {
                        if let (Ok(signer), Ok(sender), Ok(nonce), Ok(gas_price)) = (
                            engine::chain::signer::make_signer(&ctx.private_key),
                            engine::chain::alloy_reader::AlloyRawSender::new(&primary_rpc.url, "primary"),
                            state.reader.get_transaction_count(ctx.wallet, engine::chain::types::BlockTag::Pending),
                            state.reader.get_gas_price(),
                        ) {
                            let amt_in = alloy::primitives::U256::from((notional_usd * 1e6).round() as u128);
                            let sp = engine::chain::signer::SignParams {
                                chain_id: ctx.allowlist.chain_id,
                                nonce,
                                gas: 250_000,
                                max_fee_per_gas: u256_to_u128(gas_price).saturating_mul(2).max(100_000_000),
                                max_priority_fee_per_gas: 10_000_000,
                            };
                            let mut attempt = engine::chain::writer::BroadcastAttempt::new();
                            if let Ok(hash_opt) = execute_guarded_onchain_swap(
                                WorkerExecMode::Live,
                                &ctx.allowlist,
                                ctx.router,
                                ctx.token_usd,
                                ctx.token_eth,
                                ctx.wallet,
                                amt_in,
                                alloy::primitives::U256::ZERO,
                                500,
                                Some(&signer),
                                Some(&sp),
                                &mut attempt,
                                Some(&sender),
                            ) {
                                broadcast_tx_hash = hash_opt;
                            } else {
                                trade_mode = "LIVE_FAILED";
                            }
                        }
                    }
                }
            }
            let trade = TradeRecord {
                trade_id: trade_id.clone(),
                cycle_id: Some(cycle_id.clone()),
                intent_id: None,
                tx_hash: broadcast_tx_hash,
                side: "BUY".to_string(),
                at_ms: now_ms,
                amount_in: Some(raw_units(notional_usd, 6)),
                amount_out: Some(raw_units(eth_qty, 18)),
                amount_in_symbol: Some("USDT0".to_string()),
                amount_out_symbol: Some("WETH".to_string()),
                fill_price_usd: Some(last_bar.close),
                value_usd: Some(notional_usd),
                pool_fee_bps: Some(DEFAULT_POOL_FEE_BPS),
                gas_usd: Some(est_gas_usd),
                realized_pnl_usd: None,
                mode: trade_mode.to_string(),
                note: Some(format!(
                    "V3 {trade_mode} BUY (max_slip={max_slippage_bps}bps, hard_sl=${hard_sl_px:.2})"
                )),
            };
            db::record_trade(&conn, &trade).map_err(|e| format!("v3_worker_record_buy: {e}"))?;
            v3_state.equity_usd = equity_before;
            v3_state.entry_notional_usd = notional_usd;
            v3_state.open_cycle_id = Some(cycle_id.clone());
            db::record_equity(&conn, now_ms, equity_before)
                .map_err(|e| format!("v3_worker_equity: {e}"))?;

            let ev_payload = json!({
                "cycleId": cycle_id,
                "tradeId": trade_id,
                "priceUsd": last_bar.close,
                "notionalUsd": notional_usd,
                "hardSlPx": hard_sl_px,
                "gasUsd": est_gas_usd,
                "mode": "PAPER",
            });
            let _ = db::insert_event(&conn, now_ms, "V3_BUY", &ev_payload.to_string());
            cloud_events.push(("V3_BUY", ev_payload));
            mirrored_trade = Some(trade);

            alert_msg = Some(format!(
                "🟢 *ATH V3 BUY* (PAPER)\n• Cycle: `{cycle_id}`\n• Price: `${:.2}`\n• Size: `${notional_usd:.2}`\n• Hard SL: `${hard_sl_px:.2}`",
                last_bar.close
            ));
        }
        V3Action::Exit {
            reason,
            max_slippage_bps,
        } => {
            action_label = reason.as_str().to_string();
            let exit_px = match reason {
                ExitReason::HardStopLoss | ExitReason::TrailingStop => {
                    let peak = prev_state.peak_px.max(last_bar.high);
                    let trail_active =
                        peak >= prev_state.entry_px * (1.0 + cfg.trail_activate_bps / 10_000.0);
                    let eff_stop = if trail_active {
                        prev_state
                            .hard_sl_px
                            .max(peak * (1.0 - cfg.trail_distance_bps / 10_000.0))
                    } else {
                        prev_state.hard_sl_px
                    };
                    last_bar.open.min(eff_stop).max(0.0)
                }
                ExitReason::TakeProfit => {
                    let tp_px = prev_state.entry_px
                        * engine::v3_engine::range_tp_mult(cfg.strategy_profile);
                    last_bar.open.max(tp_px)
                }
                ExitReason::MacroTrendBreak => last_bar.close,
            };

            let notional_usd = if prev_state.entry_notional_usd > 0.0 {
                prev_state.entry_notional_usd
            } else {
                equity_before * cfg.order_size_pct
            };
            let entry_px = if prev_state.entry_px > 0.0 {
                prev_state.entry_px
            } else {
                last_bar.close
            };
            let exit_notional = if entry_px > 0.0 {
                notional_usd * (exit_px / entry_px)
            } else {
                0.0
            };
            let fee_rate = DEFAULT_POOL_FEE_BPS / 10_000.0;
            let entry_fee = notional_usd * fee_rate;
            let exit_fee = exit_notional * fee_rate;
            let net_pnl_usd = (exit_notional - notional_usd) - (entry_fee + exit_fee) - (est_gas_usd * 2.0);
            let new_equity = (equity_before + net_pnl_usd).max(0.0);

            let cycle_id = prev_state
                .open_cycle_id
                .clone()
                .unwrap_or_else(|| format!("v3-{}", last_bar.hour_index));
            cycle_ref = Some(cycle_id.clone());
            let trade_id = format!("{cycle_id}-EXIT-{}", last_bar.hour_index);
            let eth_qty = if entry_px > 0.0 {
                notional_usd / entry_px
            } else {
                0.0
            };

            let _ = db::close_cycle(&conn, &cycle_id, now_ms);
            let trade = TradeRecord {
                trade_id: trade_id.clone(),
                cycle_id: Some(cycle_id.clone()),
                intent_id: None,
                tx_hash: None,
                side: "EXIT".to_string(),
                at_ms: now_ms,
                amount_in: Some(raw_units(eth_qty, 18)),
                amount_out: Some(raw_units(exit_notional, 6)),
                amount_in_symbol: Some("WETH".to_string()),
                amount_out_symbol: Some("USDT0".to_string()),
                fill_price_usd: Some(exit_px),
                value_usd: Some(exit_notional),
                pool_fee_bps: Some(DEFAULT_POOL_FEE_BPS),
                gas_usd: Some(est_gas_usd),
                realized_pnl_usd: Some(net_pnl_usd),
                mode: "PAPER".to_string(),
                note: Some(format!(
                    "V3 PAPER EXIT {} (slip<={}bps)",
                    reason.as_str(),
                    max_slippage_bps
                )),
            };
            db::record_trade(&conn, &trade).map_err(|e| format!("v3_worker_record_exit: {e}"))?;
            let _ = db::set_trade_realized_pnl(&conn, &cycle_id, net_pnl_usd);
            db::record_equity(&conn, now_ms, new_equity)
                .map_err(|e| format!("v3_worker_equity: {e}"))?;

            v3_state.equity_usd = new_equity;
            v3_state.entry_notional_usd = 0.0;
            v3_state.open_cycle_id = None;

            let ev_payload = json!({
                "cycleId": cycle_id,
                "tradeId": trade_id,
                "reason": reason.as_str(),
                "exitPx": exit_px,
                "netPnlUsd": net_pnl_usd,
                "equityUsd": new_equity,
                "gasUsd": est_gas_usd,
                "mode": "PAPER",
            });
            let _ = db::insert_event(&conn, now_ms, "V3_EXIT", &ev_payload.to_string());
            cloud_events.push(("V3_EXIT", ev_payload));
            mirrored_trade = Some(trade);

            let breaker_triggered = reason == ExitReason::HardStopLoss
                && v3_state.locked_until_h > prev_state.locked_until_h
                && v3_state.locked_until_h > last_bar.hour_index;
            if breaker_triggered {
                let lock_h = v3_state.locked_until_h - last_bar.hour_index;
                let cb_payload = json!({
                    "reason": "CONSECUTIVE_HARD_SL",
                    "lockHours": lock_h,
                    "lockedUntilH": v3_state.locked_until_h,
                });
                let _ = db::insert_event(&conn, now_ms, "V3_CIRCUIT_BREAKER", &cb_payload.to_string());
                cloud_events.push(("V3_CIRCUIT_BREAKER", cb_payload));
                alert_msg = Some(format!(
                    "🚨 *ATH V3 EXIT:* `{}` + *{}h Circuit Breaker LOCKED*\n• Cycle: `{cycle_id}`\n• Exit: `${exit_px:.2}`\n• Net PnL: `${net_pnl_usd:.2}`\n• Equity: `${new_equity:.2}`",
                    reason.as_str(),
                    lock_h
                ));
            } else {
                let icon = if net_pnl_usd >= 0.0 { "✅" } else { "🔻" };
                alert_msg = Some(format!(
                    "{icon} *ATH V3 EXIT:* `{}` (PAPER)\n• Cycle: `{cycle_id}`\n• Exit: `${exit_px:.2}`\n• Net PnL: `${net_pnl_usd:.2}`\n• Equity: `${new_equity:.2}`",
                    reason.as_str()
                ));
            }
        }
        V3Action::HoldPosition => {
            action_label = "HOLD".to_string();
            v3_state.equity_usd = equity_before;
        }
        V3Action::WaitCashShield(reason) => {
            action_label = reason.to_string();
            v3_state.equity_usd = equity_before;
        }
        V3Action::CircuitBreakerLocked { remaining_hours } => {
            action_label = "CIRCUIT_BREAKER_LOCKED".to_string();
            v3_state.equity_usd = equity_before;
            if prev_state.locked_until_h <= last_bar.hour_index
                && v3_state.locked_until_h > last_bar.hour_index
            {
                let cb_payload = json!({
                    "reason": "VOL_SHOCK_OR_LOCK",
                    "remainingHours": remaining_hours,
                    "lockedUntilH": v3_state.locked_until_h,
                });
                let _ = db::insert_event(&conn, now_ms, "V3_CIRCUIT_BREAKER", &cb_payload.to_string());
                cloud_events.push(("V3_CIRCUIT_BREAKER", cb_payload));
                alert_msg = Some(format!(
                    "⛔ *ATH V3 CIRCUIT BREAKER LOCKED* ({remaining_hours}h)\n• Bar Hour: `{}`\n• Equity: `${equity_before:.2}`",
                    last_bar.hour_index
                ));
            }
        }
    }

    db::save_v3_state(&conn, &v3_state, now_ms)
        .map_err(|e| format!("v3_worker_save_state: {e}"))?;

    if let Err(err) = write_paper_summary_atomic(
        &conn,
        &state.report_path(),
        state.started_ms,
        now_ms,
        &v3_state,
        &action_label,
        cycle_ref.as_deref(),
    ) {
        tracing::warn!(error = %err, "v3_worker failed to write paper-summary.json");
    }

    if let Some(ref sb_cfg) = sb {
        if let Err(e) = sb_cfg.upsert_v3_state(&v3_state) {
            tracing::warn!(error = %e, "v3_worker: Supabase upsert_v3_state degraded");
        }
        if let Some(ref trade) = mirrored_trade {
            if let Err(e) = sb_cfg.upsert_trade(trade) {
                tracing::warn!(error = %e, "v3_worker: Supabase upsert_trade degraded");
            }
        }
        for (ev_name, ev_payload) in cloud_events {
            if let Err(e) = sb_cfg.log_event(now_ms, ev_name, ev_payload) {
                tracing::warn!(error = %e, "v3_worker: Supabase log_event degraded");
            }
        }
    }

    Ok((
        TickOutcome::Evaluated {
            hour_index: last_bar.hour_index,
            action: action_label,
        },
        alert_msg,
    ))
}

fn write_paper_summary_atomic(
    conn: &Connection,
    report_path: &Path,
    started_at_ms: i64,
    now_ms: i64,
    v3_state: &V3State,
    action_label: &str,
    cycle_id: Option<&str>,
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
        .unwrap_or((0, 0, 0));

    let alerts: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM events WHERE event IN ('V3_CIRCUIT_BREAKER', 'V3_EXIT') AND id > ?1",
            rusqlite::params![reset_event_id],
            |r| r.get(0),
        )
        .unwrap_or(0);

    let mut decisions = serde_json::Map::new();
    decisions.insert(action_label.to_string(), json!(1));

    let summary = json!({
        "mode": "PAPER",
        "runId": format!("v3-worker-{started_at_ms}"),
        "startedAtMs": started_at_ms,
        "finishedAtMs": now_ms,
        "stoppedBy": Value::Null,
        "cyclesRun": trades.max(1),
        "decisions": decisions,
        "alerts": alerts,
        "alertCodes": {},
        "wroteCycles": 0,
        "initialEquityUsd": DEFAULT_INITIAL_EQUITY_USD,
        "finalEquityUsd": v3_state.effective_equity_usd(DEFAULT_INITIAL_EQUITY_USD),
        "trades": trades,
        "wins": wins,
        "losses": losses,
        "cycles": [{
            "atMs": now_ms,
            "cycleId": cycle_id,
            "reason": action_label,
            "intentType": if action_label == "BUY" { Some("ENTRY") } else if action_label.contains("STOP") || action_label.contains("BREAK") { Some("PROTECTIVE_EXIT") } else { None },
        }],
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    #[derive(Clone, Default)]
    struct MockControl {
        candles: Vec<(i64, f64, f64, f64, f64)>,
        supabase_503: bool,
        supabase_v3_posts: usize,
        supabase_trade_posts: usize,
        supabase_event_posts: usize,
        telegram_alerts: Vec<String>,
    }

    fn spawn_worker_mock_server() -> (String, Arc<Mutex<MockControl>>, std::thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let shared = Arc::new(Mutex::new(MockControl::default()));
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
                let method = first_line.split_whitespace().next().unwrap_or("GET");
                let target = first_line.split_whitespace().nth(1).unwrap_or("/");
                if target == "/__stop" {
                    let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok");
                    break;
                }
                let body_str = req.split("\r\n\r\n").nth(1).unwrap_or("");

                let mut guard = shared_srv.lock().unwrap();
                let (status, resp_body) = if target.starts_with("/api/v5/market/candles")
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
                    let mut rows: Vec<Value> = guard
                        .candles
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
                    ("200 OK", json!({"code": "0", "msg": "", "data": rows}).to_string())
                } else if target.starts_with("/0/public/OHLC") {
                    let mut rows: Vec<Value> = guard
                        .candles
                        .iter()
                        .map(|(ts, o, h, l, c)| {
                            json!([ts / 1000, format!("{o:.4}"), format!("{h:.4}"), format!("{l:.4}"), format!("{c:.4}"), "0", "120.0", 1])
                        })
                        .collect();
                    if let Some(&(ts, _, _, _, c)) = guard.candles.last() {
                        rows.push(json!([(ts / 1000) + 3600, format!("{c:.4}"), format!("{c:.4}"), format!("{c:.4}"), format!("{c:.4}"), "0", "0", 0]));
                    }
                    ("200 OK", json!({"error": [], "result": {"ETHUSDT": rows}}).to_string())
                } else if target.starts_with("/rest/v1/v3_state") {
                    if guard.supabase_503 {
                        ("503 Service Unavailable", r#"{"message":"down"}"#.to_string())
                    } else if method == "GET" {
                        ("200 OK", "[]".to_string())
                    } else {
                        guard.supabase_v3_posts += 1;
                        ("201 Created", "[]".to_string())
                    }
                } else if target.starts_with("/rest/v1/trades") {
                    if guard.supabase_503 {
                        ("503 Service Unavailable", r#"{"message":"down"}"#.to_string())
                    } else {
                        guard.supabase_trade_posts += 1;
                        ("201 Created", "[]".to_string())
                    }
                } else if target.starts_with("/rest/v1/bot_events") {
                    if guard.supabase_503 {
                        ("503 Service Unavailable", r#"{"message":"down"}"#.to_string())
                    } else {
                        guard.supabase_event_posts += 1;
                        ("201 Created", "[]".to_string())
                    }
                } else if target.ends_with("/sendMessage") {
                    if let Ok(v) = serde_json::from_str::<Value>(body_str) {
                        if let Some(txt) = v["text"].as_str() {
                            guard.telegram_alerts.push(txt.to_string());
                        }
                    }
                    ("200 OK", json!({"ok": true, "result": {"message_id": 1}}).to_string())
                } else {
                    ("404 Not Found", "{}".to_string())
                };
                drop(guard);

                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{resp_body}",
                    resp_body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
            }
        });
        (format!("http://{addr}"), shared, handle)
    }

    fn stop_mock_server(base_url: &str, handle: std::thread::JoinHandle<()>) {
        if let Some(addr) = base_url.strip_prefix("http://") {
            if let Ok(mut s) = std::net::TcpStream::connect(addr) {
                let _ = s.write_all(b"GET /__stop HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n");
            }
        }
        let _ = handle.join();
    }

    fn build_worker_state(dir: &Path, mock_url: &str, extra_env: &[(&str, &str)]) -> AppState {
        let mut lines = vec![
            "MODE=PAPER".to_string(),
            "STRATEGY_VERSION=V3".to_string(),
            "DASHBOARD_HOST=127.0.0.1".to_string(),
            "DASHBOARD_PORT=8787".to_string(),
            "DASHBOARD_AUTH_TOKEN=worker-test-token".to_string(),
            format!("DATA_DIR={}", dir.join("data").display()),
            format!("HALT_FILE={}", dir.join("data").join("HALT").display()),
            format!("OKX_API_BASE={mock_url}"),
            format!("KRAKEN_API_BASE={mock_url}"),
            format!("SUPABASE_URL={mock_url}"),
            "SUPABASE_SERVICE_ROLE_KEY=sb_worker_secret".to_string(),
            format!("TELEGRAM_API_BASE={mock_url}"),
            "TELEGRAM_BOT_TOKEN=999:worker_tg_secret".to_string(),
            "TELEGRAM_CHAT_ID=777001".to_string(),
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

    fn warmup_plus_buy_bars() -> Vec<(i64, f64, f64, f64, f64)> {
        let hour_ms: i64 = 3_600_000;
        let start_ts: i64 = 1_760_000_000_000;
        let mut out = Vec::with_capacity(512);
        let mut c = 2_000.0_f64;
        for i in 0..510usize {
            let step = if i < 498 { 0.15 } else { 0.50 };
            if i > 0 {
                c += step;
            }
            out.push((start_ts + (i as i64) * hour_ms, c - 0.5, c + 1.0, c + 0.1, c));
        }
        let last_c = c;
        out.push((start_ts + 510 * hour_ms, last_c - 2.0, last_c + 3.0, last_c - 4.8, last_c + 1.5));
        out
    }

    #[tokio::test]
    #[ignore = "V3 worker là chiến lược cũ đã bị xóa; runtime chỉ chạy V4 rotation 1D"]
    async fn v3_worker_paper_buy_trailing_exit_idempotency_and_supabase_degradation() {
        let dir = std::env::temp_dir().join(format!("ath-v3-worker-main-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let (mock_url, ctrl, handle) = spawn_worker_mock_server();
        let buy_bars = warmup_plus_buy_bars();
        let last_hour_index = (buy_bars.last().unwrap().0 as u64) / 3_600_000;
        ctrl.lock().unwrap().candles = buy_bars.clone();

        let state = build_worker_state(&dir, &mock_url, &[("V3_WORKER_INTERVAL_S", "5")]);
        assert_eq!(worker_interval_secs(&state), 5);
        assert!(strategy_is_v3(&state));
        assert!(execution_mode_is_paper(&state));

        // 1) Initial tick -> BUY
        let o1 = run_v3_worker_tick(&state).await.unwrap();
        assert_eq!(
            o1,
            TickOutcome::Evaluated {
                hour_index: last_hour_index,
                action: "BUY".to_string()
            }
        );

        // 2) Repeat tick on same hour_index -> idempotent AlreadyProcessed
        let o2 = run_v3_worker_tick(&state).await.unwrap();
        assert_eq!(o2, TickOutcome::AlreadyProcessed(last_hour_index));

        // Verify SQLite BUY, paper-summary.json, Supabase mirror, and Telegram BUY alert
        {
            let conn = crate::store::open_read_only(&state.db_path()).unwrap();
            let buy_count: i64 = conn
                .query_row("SELECT COUNT(*) FROM trades WHERE side = 'BUY'", [], |r| r.get(0))
                .unwrap();
            assert_eq!(buy_count, 1);
            let st = db::load_v3_state(&conn).unwrap();
            assert!(st.active);
            assert_eq!(st.last_bar_h, last_hour_index);
        }
        assert!(state.report_path().is_file());
        {
            let g = ctrl.lock().unwrap();
            assert_eq!(g.supabase_v3_posts, 1);
            assert_eq!(g.supabase_trade_posts, 1);
            assert_eq!(g.supabase_event_posts, 1);
            assert!(g.telegram_alerts.iter().any(|m| m.contains("BUY")));
        }

        // 3) Advance 6 rally bars -> peak tracked; turn Supabase 503 to verify graceful degradation
        let hour_ms: i64 = 3_600_000;
        let entry_ts = buy_bars.last().unwrap().0;
        let entry_c = buy_bars.last().unwrap().4;
        let mut bars = buy_bars;
        let mut peak_h = entry_c;
        for step in 1..=6i64 {
            let rc = entry_c * (1.0 + step as f64 * 0.015);
            peak_h = rc + 5.0;
            bars.push((entry_ts + step * hour_ms, rc - 5.0, peak_h, rc - 6.0, rc));
            ctrl.lock().unwrap().candles = bars.clone();
            let o = run_v3_worker_tick(&state).await.unwrap();
            assert!(matches!(o, TickOutcome::Evaluated { .. }));
        }

        // 4) TrailingStop exit bar with Supabase returning 503
        ctrl.lock().unwrap().supabase_503 = true;
        let stop_hit = peak_h * 0.965;
        bars.push((entry_ts + 7 * hour_ms, peak_h - 10.0, peak_h - 5.0, stop_hit, stop_hit + 5.0));
        ctrl.lock().unwrap().candles = bars;

        let o_exit = run_v3_worker_tick(&state).await.unwrap();
        assert_eq!(
            o_exit,
            TickOutcome::Evaluated {
                hour_index: last_hour_index + 7,
                action: "TRAILING_STOP".to_string()
            }
        );

        let conn = crate::store::open_read_only(&state.db_path()).unwrap();
        let (exit_count, pnl): (i64, f64) = conn
            .query_row(
                "SELECT COUNT(*), COALESCE(SUM(realized_pnl_usd), 0.0) FROM trades WHERE side = 'EXIT'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(exit_count, 1);
        assert!(pnl > 0.0, "expected profitable trailing stop exit, got {pnl}");
        let latest_eq = db::latest_equity(&conn).unwrap().unwrap().1;
        assert!(latest_eq > 1_000.0);
        drop(conn);

        let summary = crate::store::read_report(&state.report_path()).report.unwrap();
        assert_eq!(summary.trades, Some(1));
        assert_eq!(summary.wins, Some(1));
        assert!(summary.final_equity_usd.unwrap() > 1_000.0);

        let g = ctrl.lock().unwrap();
        assert!(g.telegram_alerts.iter().any(|m| m.contains("TRAILING_STOP")));
        drop(g);

        stop_mock_server(&mock_url, handle);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn v3_worker_halt_live_skip_and_vol_shock_breaker_alert() {
        let dir = std::env::temp_dir().join(format!("ath-v3-worker-guard-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let (mock_url, ctrl, handle) = spawn_worker_mock_server();
        let mut bars = warmup_plus_buy_bars();
        // Replace final bar with >4% Vol Shock candle
        let last = bars.pop().unwrap();
        bars.push((last.0, 2_000.0, 2_120.0, 2_000.0, 2_020.0));
        ctrl.lock().unwrap().candles = bars;

        let state = build_worker_state(&dir, &mock_url, &[]);

        // 1) HALT blocks execution
        state.kill_switch().engage_halt_file().unwrap();
        assert_eq!(run_v3_worker_tick(&state).await.unwrap(), TickOutcome::Halted);
        state.kill_switch().release_halt_file().unwrap();

        // 2) EXECUTION_MODE=LIVE skips background paper worker
        let live_state = build_worker_state(&dir, &mock_url, &[("EXECUTION_MODE", "LIVE")]);
        assert!(!execution_mode_is_paper(&live_state));
        assert_eq!(
            run_v3_worker_tick(&live_state).await.unwrap(),
            TickOutcome::NonPaperSkipped
        );

        // 3) VolShock triggers CircuitBreakerLocked + Telegram alert without opening any trade
        let outcome = run_v3_worker_tick(&state).await.unwrap();
        assert!(matches!(
            outcome,
            TickOutcome::Evaluated { ref action, .. } if action == "CIRCUIT_BREAKER_LOCKED"
        ));
        let conn = crate::store::open_read_only(&state.db_path()).unwrap();
        let trade_count: i64 = conn
            .query_row("SELECT COUNT(*) FROM trades", [], |r| r.get(0))
            .unwrap();
        assert_eq!(trade_count, 0);
        let st = db::load_v3_state(&conn).unwrap();
        assert!(st.locked_until_h > st.last_bar_h);
        drop(conn);
        assert!(ctrl
            .lock()
            .unwrap()
            .telegram_alerts
            .iter()
            .any(|m| m.contains("CIRCUIT BREAKER LOCKED")));

        stop_mock_server(&mock_url, handle);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn v3_worker_two_hard_sl_72h_breaker_and_macro_trend_break_alerts() {
        let dir = std::env::temp_dir().join(format!("ath-v3-worker-sl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("data")).unwrap();

        let (mock_url, ctrl, handle) = spawn_worker_mock_server();
        let hour_ms: i64 = 3_600_000;
        let mut bars = warmup_plus_buy_bars();
        let entry1 = bars.last().unwrap().4;
        let t0 = bars.last().unwrap().0;
        ctrl.lock().unwrap().candles = bars.clone();

        let state = build_worker_state(&dir, &mock_url, &[]);
        // Buy #1
        assert!(matches!(
            run_v3_worker_tick(&state).await.unwrap(),
            TickOutcome::Evaluated { ref action, .. } if action == "BUY"
        ));

        // Hard SL #1 (-4.0%)
        let sl1_close = entry1 * 0.962;
        bars.push((t0 + hour_ms, entry1 * 0.992, entry1 * 0.995, entry1 * 0.960, sl1_close));
        ctrl.lock().unwrap().candles = bars.clone();
        assert!(matches!(
            run_v3_worker_tick(&state).await.unwrap(),
            TickOutcome::Evaluated { ref action, .. } if action == "HARD_STOP_LOSS"
        ));

        // 26 recovery bars past 24h SL cooldown + Buy #2
        let mut rec = sl1_close;
        for k in 1..=26i64 {
            rec += if k <= 18 { 4.0 } else { 0.5 };
            bars.push((t0 + (k + 1) * hour_ms, rec - 0.5, rec + 1.0, rec + 0.1, rec));
            ctrl.lock().unwrap().candles = bars.clone();
            let _ = run_v3_worker_tick(&state).await.unwrap();
        }
        let entry2 = rec + 1.5;
        bars.push((t0 + 28 * hour_ms, rec - 2.0, rec + 3.0, rec - 6.0, entry2));
        ctrl.lock().unwrap().candles = bars.clone();
        assert!(matches!(
            run_v3_worker_tick(&state).await.unwrap(),
            TickOutcome::Evaluated { ref action, .. } if action == "BUY"
        ));

        // Hard SL #2 -> triggers 72h Circuit Breaker LOCKED push alert
        bars.push((t0 + 29 * hour_ms, entry2 * 0.992, entry2 * 0.995, entry2 * 0.960, entry2 * 0.962));
        ctrl.lock().unwrap().candles = bars;
        assert!(matches!(
            run_v3_worker_tick(&state).await.unwrap(),
            TickOutcome::Evaluated { ref action, .. } if action == "HARD_STOP_LOSS"
        ));

        let alerts = ctrl.lock().unwrap().telegram_alerts.clone();
        assert!(alerts.iter().any(|m| m.contains("HARD_STOP_LOSS")), "{alerts:?}");
        assert!(alerts.iter().any(|m| m.contains("72h Circuit Breaker LOCKED")), "{alerts:?}");

        // Also verify MACRO_TREND_BREAK exit alert in a fresh DB
        let dir2 = std::env::temp_dir().join(format!("ath-v3-worker-mtb-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir2);
        std::fs::create_dir_all(dir2.join("data")).unwrap();
        let state2 = build_worker_state(&dir2, &mock_url, &[("V3_HARD_SL_BPS", "1500")]);
        let mut bars2 = warmup_plus_buy_bars();
        let e2 = bars2.last().unwrap().4;
        let t2 = bars2.last().unwrap().0;
        ctrl.lock().unwrap().candles = bars2.clone();
        assert!(matches!(
            run_v3_worker_tick(&state2).await.unwrap(),
            TickOutcome::Evaluated { ref action, .. } if action == "BUY"
        ));
        // Close sharply below ema20d * 0.985 without hitting 15% Hard SL
        for d in 1..=3i64 {
            let dc = e2 * (1.0 - d as f64 * 0.017);
            bars2.push((t2 + d * hour_ms, dc + 4.0, dc + 6.0, dc - 2.0, dc));
            ctrl.lock().unwrap().candles = bars2.clone();
            let o = run_v3_worker_tick(&state2).await.unwrap();
            if matches!(o, TickOutcome::Evaluated { ref action, .. } if action == "MACRO_TREND_BREAK") {
                break;
            }
        }
        assert!(ctrl
            .lock()
            .unwrap()
            .telegram_alerts
            .iter()
            .any(|m| m.contains("MACRO_TREND_BREAK")));

        stop_mock_server(&mock_url, handle);
        let _ = std::fs::remove_dir_all(&dir);
        let _ = std::fs::remove_dir_all(&dir2);
    }

    #[test]
    fn guarded_onchain_swap_enforces_dry_run_and_single_broadcast_live() {
        use alloy::primitives::{address, B256, U256};
        use engine::chain::allowlist::BroadcastAllowlist;
        use engine::chain::signer::{make_signer, SignParams, Signer};
        use engine::chain::writer::{BroadcastAttempt, RawSender};
        use std::sync::atomic::{AtomicUsize, Ordering};

        struct MockRawSender {
            calls: AtomicUsize,
        }
        impl RawSender for MockRawSender {
            fn send_raw_transaction(&self, _raw: &[u8]) -> Result<B256, String> {
                self.calls.fetch_add(1, Ordering::SeqCst);
                Ok(B256::repeat_byte(0xAA))
            }
        }

        let router = address!("68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");
        let token_in = address!("Fd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9");
        let token_out = address!("82aF49447D8a07e3bd95BD0d56f35241523fBab1");
        let allowlist = BroadcastAllowlist {
            chain_id: 42161,
            allowed: vec![router],
            not_a_broadcast_target: vec![],
        };
        let signer =
            make_signer("0x0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
                .unwrap();
        let sp = SignParams {
            chain_id: 42161,
            nonce: 1,
            gas: 250_000,
            max_fee_per_gas: 100_000_000,
            max_priority_fee_per_gas: 10_000_000,
        };
        let sender = MockRawSender {
            calls: AtomicUsize::new(0),
        };

        // 1) DRY_RUN encodes & verifies calldata with 0 broadcasts
        let mut dry_attempt = BroadcastAttempt::new();
        let dry_res = execute_guarded_onchain_swap(
            WorkerExecMode::DryRun,
            &allowlist,
            router,
            token_in,
            token_out,
            signer.address(),
            U256::from(10_000_000u64),
            U256::from(1u64),
            500,
            None,
            None,
            &mut dry_attempt,
            Some(&sender),
        )
        .unwrap();
        assert!(dry_res.is_none());
        assert_eq!(sender.calls.load(Ordering::SeqCst), 0);

        // 2) LIVE broadcasts exactly once and blocks second attempt on same BroadcastAttempt
        let mut live_attempt = BroadcastAttempt::new();
        let live_res = execute_guarded_onchain_swap(
            WorkerExecMode::Live,
            &allowlist,
            router,
            token_in,
            token_out,
            signer.address(),
            U256::from(10_000_000u64),
            U256::from(1u64),
            500,
            Some(&signer),
            Some(&sp),
            &mut live_attempt,
            Some(&sender),
        )
        .unwrap();
        assert!(live_res.is_some());
        assert_eq!(sender.calls.load(Ordering::SeqCst), 1);

        let second = execute_guarded_onchain_swap(
            WorkerExecMode::Live,
            &allowlist,
            router,
            token_in,
            token_out,
            signer.address(),
            U256::from(10_000_000u64),
            U256::from(1u64),
            500,
            Some(&signer),
            Some(&sp),
            &mut live_attempt,
            Some(&sender),
        );
        assert!(second.is_err());
        assert_eq!(sender.calls.load(Ordering::SeqCst), 1);
    }
}
