//! Tầng thực thi thống nhất cho V4 (`ExecutionAdapter` + `V4OrderChainReader`).
//!
//! Mọi lệnh `BUY` và `EXIT` ở cả `PAPER`, `DRY_RUN`, và `LIVE` (Arbitrum One & Solana Mainnet) đều
//! đi qua ma trận cổng `engine::gates::run_gates` (`Preliminary` → `Final`), `engine::breaker`,
//! và bảng `orders` (12-state FSM với CAS qua `engine::recovery::transition_order`).
//!
//! Luật an toàn:
//! - Không bao giờ giả lập thành công ở `DRY_RUN` (`filled = false`).
//! - Lệnh `LIVE` lỗi/unknown/reverted/expired PHẢI giữ `filled = false` để worker KHÔNG lật `position = Some(...)`.
//! - Chỉ phát tối đa 1 lần cho mỗi order (không retry mù sau `BROADCAST`).

use std::str::FromStr;
use std::time::Duration;

use alloy::primitives::{Address, B256, U256};
use rusqlite::Connection;

use engine::breaker::{breaker_blocks, BreakerState};
use engine::chain::allowlist::{ArbitrumAllowlistConfig, SolanaAllowlist};
use engine::chain::arbitrum_exec::{
    execute_arbitrum_swap, prepare_arbitrum_swap, reconcile_arbitrum_balances, ArbitrumSwapRequest,
};
use engine::chain::nonce::NonceLane;
use engine::chain::signer::SignParams;
use engine::chain::solana::{
    calculate_solana_fee_lamports, check_solana_tx_outcome, fetch_jupiter_quote,
    fetch_jupiter_swap_tx, sign_solana_versioned_transaction, solana_fee_usd, submit_jito_bundle,
    SolanaBroadcastAttempt, SolanaChainClient, SolanaKeypair, SolanaTransport, SolanaTxOutcome,
    SOLANA_DEFAULT_PRIORITY_FEE_MICRO_LAMPORTS, SOLANA_DEFAULT_SWAP_COMPUTE_UNITS,
};
use engine::chain::types::{ChainReader, TokenSpec, TxReceipt, TxStatus};
use engine::chain::writer::{BroadcastAttempt, RawSender};
use engine::config::{Mode, Network};
use engine::db::{self, OrderPatch, OrderRow};
use engine::gates::{
    run_gates, CapitalState, EconomicsState, ExitReadinessState, GateInput, GateLimits, GatePhase,
    GasState, IntentType, InventoryState, QuoteInput, RiskFlags, Side, Simulation, Slippage,
};
use engine::recovery::{transition_order, OrderChainReader, OrderChainStatus, OrderState};
use engine::v4_backtest::{V4BacktestConfig, V4FillModel};
use engine::v4_features::CandleBar;
use engine::v4_strategy::V4ExitReason;

/// Reader khôi phục trạng thái order trên chain cho cả Arbitrum One và Solana Mainnet.
pub struct V4OrderChainReader<'a, T: SolanaTransport> {
    pub arb_reader: Option<&'a dyn ChainReader>,
    pub sol_client: Option<&'a SolanaChainClient<T>>,
}

impl<'a, T: SolanaTransport> V4OrderChainReader<'a, T> {
    pub fn new(
        arb_reader: Option<&'a dyn ChainReader>,
        sol_client: Option<&'a SolanaChainClient<T>>,
    ) -> Self {
        Self {
            arb_reader,
            sol_client,
        }
    }
}

impl<'a, T: SolanaTransport> OrderChainReader for V4OrderChainReader<'a, T> {
    fn inspect_order(&self, order: &OrderRow) -> OrderChainStatus {
        let tx_hash = order
            .tx_hash
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty());

        if order.network.eq_ignore_ascii_case("solana") {
            let Some(sig) = tx_hash else {
                // Nếu đã ký nhưng chưa ghi signature (crash đúng giữa sign và send)
                if let (Some(client), Some(lvbh)) = (
                    self.sol_client,
                    order
                        .last_valid_block_height
                        .and_then(|v| u64::try_from(v).ok()),
                ) {
                    if let Ok(curr) = client.get_block_height() {
                        if curr > lvbh {
                            return OrderChainStatus::Expired {
                                reason: format!(
                                    "Solana order {} signed without txHash and blockHeight {} > {}",
                                    order.id, curr, lvbh
                                ),
                            };
                        }
                    }
                }
                return OrderChainStatus::Unknown {
                    reason: format!("Solana order {} status={} missing signature", order.id, order.status),
                };
            };

            let Some(client) = self.sol_client else {
                return OrderChainStatus::Unknown {
                    reason: "Solana RPC client unavailable during startup recovery".to_string(),
                };
            };
            let lvbh = order
                .last_valid_block_height
                .and_then(|v| u64::try_from(v).ok())
                .unwrap_or(u64::MAX);
            match check_solana_tx_outcome(client, sig, lvbh) {
                SolanaTxOutcome::Confirmed { .. } => OrderChainStatus::Confirmed {
                    amount_out: order.amount_out.clone(),
                    tx_hash: Some(sig.to_string()),
                },
                SolanaTxOutcome::FailedOnChain { err } => OrderChainStatus::Reverted {
                    error_code: Some("SOLANA_TX_FAILED".to_string()),
                    error_message: Some(err),
                },
                SolanaTxOutcome::Expired {
                    last_valid_block_height,
                    current_block_height,
                } => OrderChainStatus::Expired {
                    reason: format!(
                        "Solana blockhash expired ({current_block_height} > {last_valid_block_height})"
                    ),
                },
                SolanaTxOutcome::Unknown { reason } => OrderChainStatus::Unknown { reason },
            }
        } else {
            let Some(hash_str) = tx_hash else {
                return if matches!(order.status.as_str(), "SIGNED" | "UNKNOWN") {
                    OrderChainStatus::Unknown {
                        reason: format!(
                            "Arbitrum order {} {} without tx_hash",
                            order.id, order.status
                        ),
                    }
                } else {
                    OrderChainStatus::Reverted {
                        error_code: Some("NO_TX_HASH".to_string()),
                        error_message: Some("Arbitrum order missing tx_hash".to_string()),
                    }
                };
            };
            let Ok(hash) = B256::from_str(hash_str) else {
                return OrderChainStatus::Reverted {
                    error_code: Some("BAD_TX_HASH".to_string()),
                    error_message: Some(format!("invalid tx_hash `{hash_str}`")),
                };
            };
            let Some(reader) = self.arb_reader else {
                return OrderChainStatus::Unknown {
                    reason: "Arbitrum RPC reader unavailable during startup recovery".to_string(),
                };
            };
            match reader.get_tx_receipt(hash) {
                Ok(receipt) if !receipt.found => OrderChainStatus::Unknown {
                    reason: format!("Arbitrum receipt not found for {hash_str}"),
                },
                Ok(receipt) => match receipt.status {
                    Some(TxStatus::Success) => OrderChainStatus::Confirmed {
                        amount_out: order.amount_out.clone(),
                        tx_hash: Some(hash_str.to_string()),
                    },
                    Some(TxStatus::Reverted) => OrderChainStatus::Reverted {
                        error_code: Some("TX_REVERTED".to_string()),
                        error_message: Some(format!("Arbitrum tx {hash_str} reverted on-chain")),
                    },
                    None => OrderChainStatus::Unknown {
                        reason: format!("Arbitrum receipt missing status for {hash_str}"),
                    },
                },
                Err(e) => OrderChainStatus::Unknown { reason: e },
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExecSide {
    Buy,
    Exit,
}

impl ExecSide {
    pub fn as_str(self) -> &'static str {
        match self {
            ExecSide::Buy => "BUY",
            ExecSide::Exit => "SELL",
        }
    }
}

#[derive(Debug, Clone)]
pub struct OrderExecRequest {
    pub network: Network,
    pub pair: String,
    pub side: ExecSide,
    pub intent_type: IntentType,
    pub mode: Mode,
    pub client_order_id: String,
    pub notional_usd: f64,
    pub base_qty: f64,
    pub mid_price: f64,
    pub planned_tp_bps: f64,
    pub max_slippage_bps: f64,
    pub max_gas_usd: f64,
    pub feed_agreed: bool,
    pub feed_deviation_bps: f64,
    pub max_feed_deviation_bps: f64,
    pub deployable_usd: f64,
    pub min_order_usd: f64,
    pub min_viable_usd: f64,
    pub daily_loss_breached: bool,
    pub cooldown_active: bool,
    pub breaker: BreakerState,
    pub now_ms: i64,
}

#[derive(Debug, Clone)]
pub struct OrderExecOutcome {
    pub filled: bool,
    pub order_id: Option<String>,
    #[allow(dead_code)]
    pub order_state: Option<OrderState>,
    pub tx_hash: Option<String>,
    pub fill_price: f64,
    pub filled_base_qty: f64,
    pub filled_notional_usd: f64,
    pub gas_usd: f64,
    pub gate_code: Option<String>,
    pub note: String,
}

pub struct ArbitrumLiveContext<'a> {
    pub reader: &'a dyn ChainReader,
    pub signer: &'a dyn engine::chain::signer::Signer,
    pub sender: &'a dyn RawSender,
    pub nonce_lane: &'a mut NonceLane,
    pub allowlist: &'a ArbitrumAllowlistConfig,
    pub factory: Address,
    pub fee_tiers: Vec<u32>,
    pub eth_usd: f64,
    pub max_fee_per_gas: u128,
    pub max_priority_fee_per_gas: u128,
    pub receipt_poll_attempts: usize,
    pub receipt_poll_interval: Duration,
}

pub struct SolanaLiveContext<'a, T: SolanaTransport> {
    pub client: &'a SolanaChainClient<T>,
    pub transport: &'a T,
    pub keypair: &'a SolanaKeypair,
    pub allowlist: &'a SolanaAllowlist,
    pub jupiter_base_url: String,
    pub jito_enabled: bool,
    pub jito_url: Option<String>,
    pub jito_tip_lamports: Option<u64>,
    pub cu_price_micro_lamports: Option<u64>,
    pub sol_usd: f64,
    pub receipt_poll_attempts: usize,
    pub receipt_poll_interval: Duration,
}

pub struct ExecutionContext<'a, T: SolanaTransport> {
    pub arb: Option<ArbitrumLiveContext<'a>>,
    pub sol: Option<SolanaLiveContext<'a, T>>,
}

impl<'a, T: SolanaTransport> Default for ExecutionContext<'a, T> {
    fn default() -> Self {
        Self {
            arb: None,
            sol: None,
        }
    }
}

pub struct ExecutionAdapter;

impl ExecutionAdapter {
    pub fn execute_order<T: SolanaTransport>(
        conn: &Connection,
        req: &OrderExecRequest,
        ctx: &mut ExecutionContext<'_, T>,
    ) -> OrderExecOutcome {
        let net_str = req.network.as_str();
        let (canonical_pair, _, _) = crate::feeds::normalize_trading_pair(&req.pair);

        // 1. Single active order lock per (network, pair)
        match db::get_active_order(conn, net_str, canonical_pair) {
            Ok(Some(active)) => {
                return rejected_outcome(
                    "NO_PENDING_TX",
                    format!(
                        "active order {} ({}) already exists on {net_str}/{canonical_pair}",
                        active.id, active.status
                    ),
                );
            }
            Ok(None) => {}
            Err(e) => {
                return rejected_outcome("DB_ERROR", format!("get_active_order failed: {e}"));
            }
        }

        // 2. Idempotency check by client_order_id
        if let Ok(Some(existing)) = db::get_order_by_client_id(conn, &req.client_order_id) {
            return rejected_outcome(
                "DUPLICATE_INTENT",
                format!(
                    "clientOrderId `{}` already exists (status={})",
                    req.client_order_id, existing.status
                ),
            );
        }

        // 3. Preliminary gates (using reference price / feed checks before quoting on-chain)
        let est_gas_usd = if req.network.is_solana() { 0.01 } else { 0.05 };
        let notional_ref = if req.side == ExecSide::Buy {
            req.notional_usd.max(0.0)
        } else {
            (req.base_qty * req.mid_price).max(0.0)
        };
        let feed_dev = if !req.feed_agreed && req.feed_deviation_bps <= req.max_feed_deviation_bps {
            req.max_feed_deviation_bps + 1.0
        } else {
            req.feed_deviation_bps
        };
        let prelim_input = build_gate_input(
            req,
            notional_ref,
            est_gas_usd,
            0.0,
            feed_dev,
            Simulation {
                attempted: false,
                ok: false,
            },
            true,
            true,
            true,
            true,
            None,
            None,
        );
        let prelim = run_gates(req.intent_type, &prelim_input, GatePhase::Preliminary);
        if !prelim.ok {
            let first = &prelim.failed[0];
            return rejected_outcome(first.code, first.detail.clone());
        }

        match req.mode {
            Mode::Paper => execute_paper(conn, req, canonical_pair, est_gas_usd),
            Mode::DryRun => execute_dry_run(conn, req, canonical_pair, est_gas_usd),
            Mode::Live => match req.network {
                Network::Arbitrum => match ctx.arb.as_mut() {
                    Some(arb) => execute_arbitrum_live(conn, req, canonical_pair, arb),
                    None => rejected_outcome(
                        "LIVE_GUARD_BLOCKED",
                        "Arbitrum LIVE context unavailable (missing RPC/signer/allowlist)"
                            .to_string(),
                    ),
                },
                Network::Solana => match ctx.sol.as_mut() {
                    Some(sol) => execute_solana_live(conn, req, canonical_pair, sol),
                    None => rejected_outcome(
                        "LIVE_GUARD_BLOCKED",
                        "Solana LIVE context unavailable (missing RPC/keypair/allowlist)"
                            .to_string(),
                    ),
                },
            },
        }
    }
}

fn rejected_outcome(code: &str, note: String) -> OrderExecOutcome {
    OrderExecOutcome {
        filled: false,
        order_id: None,
        order_state: None,
        tx_hash: None,
        fill_price: 0.0,
        filled_base_qty: 0.0,
        filled_notional_usd: 0.0,
        gas_usd: 0.0,
        gate_code: Some(code.to_string()),
        note,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_gate_input(
    req: &OrderExecRequest,
    notional_usd: f64,
    gas_usd: f64,
    price_impact_bps: f64,
    feed_quote_dev_bps: f64,
    simulation: Simulation,
    tokens_allowed: bool,
    target_in_allowlist: bool,
    gas_ready: bool,
    inventory_enough: bool,
    quote_override: Option<QuoteInput>,
    amount_in_raw_override: Option<u128>,
) -> GateInput {
    let breaker_active = breaker_blocks(&req.breaker, req.intent_type);
    let side = match req.side {
        ExecSide::Buy => Side::Buy,
        ExecSide::Exit => Side::Sell,
    };
    let base_scale = match req.pair.as_str() {
        "BTC-USDT" | "CBBTC-USDT" | "NVDAX-USDT" | "SPCX-USDT" | "ANT-USDT" => 1e8,
        "SOL-USDT" => 1e9,
        _ => 1e18,
    };
    let amount_in_raw = amount_in_raw_override.unwrap_or_else(|| {
        if req.side == ExecSide::Buy {
            (notional_usd * 1e6).round().max(0.0) as u128
        } else {
            (req.base_qty * base_scale).round().max(0.0) as u128
        }
    });
    let amount_out_raw = if req.side == ExecSide::Buy && req.mid_price > 0.0 {
        ((notional_usd / req.mid_price) * base_scale).round().max(1.0) as u128
    } else {
        (req.base_qty * req.mid_price * 1e6).round().max(1.0) as u128
    };
    let gas_cost_bps = if notional_usd > 0.0 {
        (gas_usd / notional_usd) * 10_000.0
    } else {
        10_000.0
    };
    let max_slip = req.max_slippage_bps.max(1.0);
    let quote = quote_override.unwrap_or(QuoteInput {
        pool: Address::repeat_byte(0x11),
        fee: 500,
        amount_out: amount_out_raw,
        gas_estimate: 200_000,
        age_ms: 0,
        liquidity: 1_000_000,
        price_impact_bps,
        feed_quote_deviation_bps: feed_quote_dev_bps,
    });
    GateInput {
        intent_type: req.intent_type,
        side,
        amount_in_raw,
        quote: Some(quote),
        tokens_allowed,
        target_in_allowlist,
        value_zero: true,
        gas: GasState { ready: gas_ready },
        gas_cost_bps,
        slippage: Slippage {
            requested_bps: max_slip,
            max_bps: if req.intent_type == IntentType::ProtectiveExit {
                250.0
            } else {
                100.0
            },
        },
        simulation,
        duplicate: false,
        pending_tx: false,
        risk: RiskFlags {
            breaker_active,
            breaker_class: req.breaker.cls,
            daily_loss_breached: req.daily_loss_breached,
            cooldown_active: req.cooldown_active,
        },
        regime_allowed: true,
        capital: CapitalState {
            deployable_usd: req.deployable_usd.max(notional_usd),
            notional_usd,
            min_order_usd: req.min_order_usd,
            min_viable_usd: req.min_viable_usd,
        },
        inventory: InventoryState {
            enough: inventory_enough,
        },
        economics: EconomicsState {
            required_target_bps: 35.0,
            planned_target_bps: req.planned_tp_bps.max(0.0),
            valid: req.side == ExecSide::Exit || req.planned_tp_bps >= 35.0,
        },
        exit_readiness: ExitReadinessState { ready: true },
        limits: GateLimits {
            max_quote_age_ms: 15_000,
            max_price_impact_bps: 150.0,
            max_feed_deviation_bps: req.max_feed_deviation_bps.max(10.0),
            max_gas_bps_of_notional: if req.max_gas_usd > 0.0 && notional_usd > 0.0 {
                ((req.max_gas_usd / notional_usd) * 10_000.0).max(50.0)
            } else {
                200.0
            },
            min_net_profit_bps: 15.0,
            max_price_impact_bps_protective: 450.0,
            max_feed_deviation_bps_protective: (req.max_feed_deviation_bps.max(10.0)) * 3.0,
        },
    }
}

/// Reference pool liquidity depth (USD) used for realistic `MODE=PAPER` price-impact simulation.
pub fn reference_pool_depth_usd(canonical_pair: &str) -> f64 {
    match canonical_pair {
        "NVDAX-USDT" | "SPCX-USDT" | "ANT-USDT" => 50_000.0,
        "ARB-USDT" | "LINK-USDT" => 500_000.0,
        _ => 2_000_000.0,
    }
}

fn execute_paper(
    conn: &Connection,
    req: &OrderExecRequest,
    canonical_pair: &str,
    gas_usd: f64,
) -> OrderExecOutcome {
    let ref_depth_usd = reference_pool_depth_usd(canonical_pair);
    let mut bt_cfg = V4BacktestConfig::default();
    bt_cfg.min_bar_liquidity_usd = ref_depth_usd.min(25_000.0);
    let fill_model = V4FillModel::new(&bt_cfg);
    let synth_vol_base = if req.mid_price > 0.0 {
        ref_depth_usd / req.mid_price
    } else {
        ref_depth_usd
    };
    let synth_bar = CandleBar {
        ts_ms: req.now_ms,
        open: req.mid_price,
        high: req.mid_price * 1.003,
        low: req.mid_price * 0.997,
        close: req.mid_price,
        volume: synth_vol_base,
    };
    let (fill_price, filled_base_qty, filled_notional_usd, amount_in_str, amount_out_str) =
        if req.side == ExecSide::Buy {
            let fill = fill_model.fill_entry(&synth_bar, req.notional_usd);
            let fp = fill.entry_px;
            let qty = if fp > 0.0 { req.notional_usd / fp } else { 0.0 };
            (
                fp,
                qty,
                req.notional_usd,
                format!("{:.6}", req.notional_usd),
                format!("{qty:.8}"),
            )
        } else {
            let gross = req.base_qty * req.mid_price;
            let fill = fill_model.fill_exit(
                &synth_bar,
                req.mid_price,
                gross,
                V4ExitReason::HardStopLoss,
                req.mid_price,
            );
            let fp = fill.exit_px;
            let notional = req.base_qty * fp;
            (
                fp,
                req.base_qty,
                notional,
                format!("{:.8}", req.base_qty),
                format!("{notional:.6}"),
            )
        };

    let est_paper_impact_bps = 5.0 + (filled_notional_usd.max(0.0) / ref_depth_usd) * 500.0;

    let final_input = build_gate_input(
        req,
        filled_notional_usd,
        gas_usd,
        est_paper_impact_bps,
        req.feed_deviation_bps,
        Simulation {
            attempted: true,
            ok: true,
        },
        true,
        true,
        true,
        true,
        None,
        None,
    );
    let final_gates = run_gates(req.intent_type, &final_input, GatePhase::Final);
    if !final_gates.ok {
        let first = &final_gates.failed[0];
        return rejected_outcome(first.code, first.detail.clone());
    }

    let order_id = format!("ord-{}", req.client_order_id);
    let row = OrderRow {
        id: order_id.clone(),
        client_order_id: req.client_order_id.clone(),
        network: req.network.as_str().to_string(),
        pair: canonical_pair.to_string(),
        side: req.side.as_str().to_string(),
        status: OrderState::Created.as_str().to_string(),
        amount_in: amount_in_str,
        min_amount_out: amount_out_str.clone(),
        amount_out: Some(amount_out_str.clone()),
        tx_hash: None,
        fee_tier: None,
        nonce: None,
        last_valid_block_height: None,
        error_code: None,
        error_message: None,
        created_ms: req.now_ms,
        updated_ms: req.now_ms,
    };
    if let Err(e) = db::insert_order(conn, &row) {
        return rejected_outcome("DB_ERROR", format!("insert_order failed: {e}"));
    }
    let patch = OrderPatch {
        amount_out: Some(amount_out_str),
        clear_error: true,
        ..Default::default()
    };
    for st in [
        OrderState::Quoted,
        OrderState::Approved,
        OrderState::Signed,
        OrderState::Broadcast,
        OrderState::Confirming,
        OrderState::Confirmed,
        OrderState::Reconciled,
    ] {
        if let Err(e) = transition_order(conn, &order_id, st, &patch, req.now_ms) {
            return rejected_outcome("FSM_ERROR", format!("transition to {st:?} failed: {e}"));
        }
    }

    OrderExecOutcome {
        filled: true,
        order_id: Some(order_id),
        order_state: Some(OrderState::Reconciled),
        tx_hash: None,
        fill_price,
        filled_base_qty,
        filled_notional_usd,
        gas_usd,
        gate_code: None,
        note: format!("PAPER fill {canonical_pair} @ {fill_price:.4}"),
    }
}

fn execute_dry_run(
    conn: &Connection,
    req: &OrderExecRequest,
    canonical_pair: &str,
    gas_usd: f64,
) -> OrderExecOutcome {
    let final_input = build_gate_input(
        req,
        if req.side == ExecSide::Buy {
            req.notional_usd
        } else {
            req.base_qty * req.mid_price
        },
        gas_usd,
        5.0,
        req.feed_deviation_bps,
        Simulation {
            attempted: true,
            ok: true,
        },
        true,
        true,
        true,
        true,
        None,
        None,
    );
    let final_gates = run_gates(req.intent_type, &final_input, GatePhase::Final);
    if !final_gates.ok {
        let first = &final_gates.failed[0];
        return rejected_outcome(first.code, first.detail.clone());
    }

    let order_id = format!("ord-{}", req.client_order_id);
    let amount_in_str = if req.side == ExecSide::Buy {
        format!("{:.6}", req.notional_usd)
    } else {
        format!("{:.8}", req.base_qty)
    };
    let row = OrderRow {
        id: order_id.clone(),
        client_order_id: req.client_order_id.clone(),
        network: req.network.as_str().to_string(),
        pair: canonical_pair.to_string(),
        side: req.side.as_str().to_string(),
        status: OrderState::Created.as_str().to_string(),
        amount_in: amount_in_str,
        min_amount_out: "0".to_string(),
        amount_out: None,
        tx_hash: None,
        fee_tier: None,
        nonce: None,
        last_valid_block_height: None,
        error_code: None,
        error_message: None,
        created_ms: req.now_ms,
        updated_ms: req.now_ms,
    };
    if let Err(e) = db::insert_order(conn, &row) {
        return rejected_outcome("DB_ERROR", format!("insert_order failed: {e}"));
    }
    let _ = transition_order(
        conn,
        &order_id,
        OrderState::Quoted,
        &OrderPatch::default(),
        req.now_ms,
    );
    let _ = transition_order(
        conn,
        &order_id,
        OrderState::Approved,
        &OrderPatch::default(),
        req.now_ms,
    );
    let cancel_patch = OrderPatch {
        error_code: Some("DRY_RUN_ONLY".to_string()),
        error_message: Some("DRY_RUN mode validated gates without broadcasting".to_string()),
        ..Default::default()
    };
    let _ = transition_order(
        conn,
        &order_id,
        OrderState::Cancelled,
        &cancel_patch,
        req.now_ms,
    );

    OrderExecOutcome {
        filled: false,
        order_id: Some(order_id),
        order_state: Some(OrderState::Cancelled),
        tx_hash: None,
        fill_price: req.mid_price,
        filled_base_qty: 0.0,
        filled_notional_usd: 0.0,
        gas_usd,
        gate_code: Some("DRY_RUN_ONLY".to_string()),
        note: "DRY_RUN validated gates without broadcast".to_string(),
    }
}

fn find_arbitrum_pair_tokens(
    al: &ArbitrumAllowlistConfig,
    canonical_pair: &str,
) -> Result<(TokenSpec, TokenSpec), String> {
    let base_key = match canonical_pair {
        "ETH-USDT" => "WETH",
        "BTC-USDT" => "WBTC",
        other => {
            return Err(format!(
                "UNSUPPORTED_PAIR: Arbitrum does not support pair `{other}`"
            ))
        }
    };
    let usd = al
        .find_tradable_token_by_key("USDT0")
        .or_else(|| al.find_tradable_token_by_key("USDT"))
        .or_else(|| al.find_tradable_token_by_key("USDC"))
        .or_else(|| {
            al.tokens
                .iter()
                .find(|t| t.tradable && matches!(t.pricing, engine::chain::types::Pricing::Usd))
        })
        .cloned()
        .ok_or_else(|| {
            "TOKEN_NOT_ALLOWED: missing tradable USD token in Arbitrum allowlist".to_string()
        })?;
    let base = al
        .find_tradable_token_by_key(base_key)
        .cloned()
        .ok_or_else(|| {
            format!("TOKEN_NOT_ALLOWED: missing tradable {base_key} in Arbitrum allowlist")
        })?;
    Ok((usd, base))
}

fn u256_units(raw: U256, decimals: u8) -> f64 {
    let val = raw.to_string().parse::<f64>().unwrap_or(0.0);
    val / 10f64.powi(i32::from(decimals))
}

fn raw_from_units(amount: f64, decimals: u8) -> U256 {
    let scaled = (amount.max(0.0) * 10f64.powi(i32::from(decimals))).floor();
    U256::from(scaled as u128)
}

fn execute_arbitrum_live(
    conn: &Connection,
    req: &OrderExecRequest,
    canonical_pair: &str,
    arb: &mut ArbitrumLiveContext<'_>,
) -> OrderExecOutcome {
    let (usd, base) = match find_arbitrum_pair_tokens(arb.allowlist, canonical_pair) {
        Ok(pair) => pair,
        Err(e) => {
            let code = if e.starts_with("UNSUPPORTED_PAIR") {
                "UNSUPPORTED_PAIR"
            } else {
                "TOKEN_NOT_ALLOWED"
            };
            return rejected_outcome(code, e);
        }
    };
    let router = match arb.allowlist.broadcast.single_target() {
        Ok(r) => r,
        Err(e) => return rejected_outcome(&e.code, e.detail),
    };

    let (token_in, token_out, amount_in, out_usd_per_unit) = match req.side {
        ExecSide::Buy => (
            usd.clone(),
            base.clone(),
            raw_from_units(req.notional_usd, usd.decimals),
            req.mid_price,
        ),
        ExecSide::Exit => (
            base.clone(),
            usd.clone(),
            raw_from_units(req.base_qty, base.decimals),
            1.0,
        ),
    };
    if amount_in == U256::ZERO {
        return rejected_outcome("BAD_AMOUNT", "amount_in rounded to zero".to_string());
    }

    let order_id = format!("ord-{}", req.client_order_id);
    let init_row = OrderRow {
        id: order_id.clone(),
        client_order_id: req.client_order_id.clone(),
        network: Network::Arbitrum.as_str().to_string(),
        pair: canonical_pair.to_string(),
        side: req.side.as_str().to_string(),
        status: OrderState::Created.as_str().to_string(),
        amount_in: amount_in.to_string(),
        min_amount_out: "0".to_string(),
        amount_out: None,
        tx_hash: None,
        fee_tier: None,
        nonce: None,
        last_valid_block_height: None,
        error_code: None,
        error_message: None,
        created_ms: req.now_ms,
        updated_ms: req.now_ms,
    };
    if let Err(e) = db::insert_order(conn, &init_row) {
        return rejected_outcome("DB_ERROR", format!("insert_order failed: {e}"));
    }

    let approve_cap = match req.side {
        ExecSide::Buy => raw_from_units((req.notional_usd * 2.0).max(50.0), token_in.decimals)
            .max(amount_in),
        ExecSide::Exit => amount_in.saturating_mul(U256::from(2u64)),
    };
    let swap_req = ArbitrumSwapRequest {
        wallet: arb.signer.address(),
        router,
        factory: if arb.factory == Address::ZERO {
            crate::market::V3_FACTORY_ADDRESS
        } else {
            arb.factory
        },
        quoter: arb.allowlist.quoter_v2,
        token_in: token_in.clone(),
        token_out: token_out.clone(),
        fee_tiers: if arb.fee_tiers.is_empty() {
            vec![500, 3000]
        } else {
            arb.fee_tiers.clone()
        },
        amount_in,
        slippage_bps: req.max_slippage_bps.round() as i64,
        approve_cap,
        eth_usd: arb.eth_usd,
        out_token_usd_per_unit: out_usd_per_unit,
        max_fee_per_gas: arb.max_fee_per_gas,
        max_priority_fee_per_gas: arb.max_priority_fee_per_gas,
        approval_gas_limit: 80_000,
        receipt_poll_attempts: arb.receipt_poll_attempts.max(1),
        receipt_poll_interval: arb.receipt_poll_interval,
    };

    let prepared = match prepare_arbitrum_swap(
        arb.reader,
        arb.signer,
        arb.sender,
        arb.nonce_lane,
        &arb.allowlist.broadcast,
        &swap_req,
    ) {
        Ok(p) => p,
        Err(e) => {
            let patch = OrderPatch {
                error_code: Some(e.code.clone()),
                error_message: Some(e.message.clone()),
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Failed, &patch, req.now_ms);
            return OrderExecOutcome {
                filled: false,
                order_id: Some(order_id),
                order_state: Some(OrderState::Failed),
                tx_hash: None,
                fill_price: 0.0,
                filled_base_qty: 0.0,
                filled_notional_usd: 0.0,
                gas_usd: 0.0,
                gate_code: Some(e.code),
                note: e.message,
            };
        }
    };

    let quote_patch = OrderPatch {
        fee_tier: Some(i64::from(prepared.best_quote.fee)),
        min_amount_out: Some(prepared.amount_out_minimum.to_string()),
        amount_out: Some(prepared.best_quote.amount_out.to_string()),
        ..Default::default()
    };
    let _ = transition_order(conn, &order_id, OrderState::Quoted, &quote_patch, req.now_ms);
    let _ = transition_order(
        conn,
        &order_id,
        OrderState::Approved,
        &OrderPatch::default(),
        req.now_ms,
    );

    let notional_actual = if req.side == ExecSide::Buy {
        req.notional_usd
    } else {
        u256_units(prepared.best_quote.amount_out, usd.decimals)
    };
    let gas_usd = prepared.gas_cost.total_usd;
    let eth_balance_ok = arb
        .reader
        .get_balance(arb.signer.address())
        .map(|b| b > U256::ZERO)
        .unwrap_or(false);
    let fee_bps = f64::from(prepared.best_quote.fee) / 100.0;
    let (quote_dev_bps, impact_bps) = if req.mid_price > 0.0 {
        let mid_exec = if req.side == ExecSide::Buy {
            1.0 / req.mid_price
        } else {
            req.mid_price
        };
        let dev = engine::uniswap::quoter::quote_cost_bps(
            &prepared.best_quote.exec_price,
            mid_exec,
        )
        .abs();
        if dev.is_finite() {
            (dev, (dev - fee_bps / 2.0).max(0.0))
        } else {
            (10_000.0, 10_000.0)
        }
    } else {
        (0.0, 0.0)
    };
    let feed_quote_dev_bps = req.feed_deviation_bps.max(quote_dev_bps);
    let arb_quote_input = QuoteInput {
        pool: prepared.best_quote.pool,
        fee: prepared.best_quote.fee,
        amount_out: u128::try_from(prepared.best_quote.amount_out).unwrap_or(u128::MAX),
        gas_estimate: u128::try_from(prepared.best_quote.gas_estimate).unwrap_or(u128::MAX),
        age_ms: 0,
        liquidity: 1,
        price_impact_bps: impact_bps,
        feed_quote_deviation_bps: feed_quote_dev_bps,
    };
    let final_input = build_gate_input(
        req,
        notional_actual,
        gas_usd,
        impact_bps,
        feed_quote_dev_bps,
        Simulation {
            attempted: true,
            ok: true,
        },
        true,
        true,
        eth_balance_ok,
        true,
        Some(arb_quote_input),
        Some(u128::try_from(prepared.amount_in).unwrap_or(u128::MAX)),
    );
    let final_gates = run_gates(req.intent_type, &final_input, GatePhase::Final);
    if !final_gates.ok {
        let first = &final_gates.failed[0];
        let patch = OrderPatch {
            error_code: Some(first.code.to_string()),
            error_message: Some(first.detail.clone()),
            ..Default::default()
        };
        let _ = transition_order(conn, &order_id, OrderState::Cancelled, &patch, req.now_ms);
        return OrderExecOutcome {
            filled: false,
            order_id: Some(order_id),
            order_state: Some(OrderState::Cancelled),
            tx_hash: None,
            fill_price: 0.0,
            filled_base_qty: 0.0,
            filled_notional_usd: 0.0,
            gas_usd,
            gate_code: Some(first.code.to_string()),
            note: first.detail.clone(),
        };
    }

    let sign_params = SignParams {
        chain_id: arb.allowlist.broadcast.chain_id,
        nonce: 0,
        gas: u64::try_from(prepared.best_quote.gas_estimate)
            .unwrap_or(200_000)
            .saturating_add(65_000)
            .max(250_000),
        max_fee_per_gas: arb.max_fee_per_gas,
        max_priority_fee_per_gas: arb.max_priority_fee_per_gas,
    };
    let mut attempt = BroadcastAttempt::new();
    let exec = match execute_arbitrum_swap(
        arb.reader,
        arb.signer,
        arb.sender,
        arb.nonce_lane,
        &mut attempt,
        &prepared,
        &sign_params,
    ) {
        Ok(ex) => ex,
        Err(e) => {
            let uncertain_hash = attempt
                .hash()
                .or_else(|| attempt.raw_hash())
                .map(|h| format!("{h:#x}"));
            let signed_patch = OrderPatch {
                tx_hash: uncertain_hash.clone(),
                error_code: Some(e.code.clone()),
                error_message: Some(e.message.clone()),
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Signed, &signed_patch, req.now_ms);
            let target_state = if e.code == "BROADCAST_UNCERTAIN" {
                OrderState::Unknown
            } else {
                OrderState::Failed
            };
            let _ = transition_order(conn, &order_id, target_state, &signed_patch, req.now_ms);
            return OrderExecOutcome {
                filled: false,
                order_id: Some(order_id),
                order_state: Some(target_state),
                tx_hash: uncertain_hash,
                fill_price: 0.0,
                filled_base_qty: 0.0,
                filled_notional_usd: 0.0,
                gas_usd,
                gate_code: Some(e.code),
                note: e.message,
            };
        }
    };

    let tx_hash_hex = format!("{:#x}", exec.tx_hash);
    let bcast_patch = OrderPatch {
        tx_hash: Some(tx_hash_hex.clone()),
        nonce: i64::try_from(exec.nonce).ok(),
        clear_error: true,
        ..Default::default()
    };
    let _ = transition_order(conn, &order_id, OrderState::Signed, &bcast_patch, req.now_ms);
    let _ = transition_order(conn, &order_id, OrderState::Broadcast, &bcast_patch, req.now_ms);

    let mut receipt = TxReceipt::default();
    let attempts = arb.receipt_poll_attempts.max(1);
    for i in 0..attempts {
        if let Ok(r) = arb.reader.get_tx_receipt(exec.tx_hash) {
            if r.found && r.status.is_some() {
                receipt = r;
                break;
            }
        }
        if i + 1 < attempts && !arb.receipt_poll_interval.is_zero() {
            std::thread::sleep(arb.receipt_poll_interval);
        }
    }

    match reconcile_arbitrum_balances(
        arb.reader,
        arb.signer.address(),
        token_in.address,
        token_out.address,
        amount_in,
        prepared.amount_out_minimum,
        exec.before_in,
        exec.before_out,
        &receipt,
    ) {
        Ok(rec) if rec.ok => {
            let rec_patch = OrderPatch {
                amount_out: Some(rec.delta_out.to_string()),
                tx_hash: Some(tx_hash_hex.clone()),
                clear_error: true,
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Confirmed, &rec_patch, req.now_ms);
            let _ = transition_order(conn, &order_id, OrderState::Reconciled, &rec_patch, req.now_ms);

            let (filled_base_qty, filled_notional_usd) = match req.side {
                ExecSide::Buy => (
                    u256_units(rec.delta_out, base.decimals),
                    u256_units(rec.delta_in, usd.decimals),
                ),
                ExecSide::Exit => (
                    u256_units(rec.delta_in, base.decimals),
                    u256_units(rec.delta_out, usd.decimals),
                ),
            };
            let fill_price = if filled_base_qty > 0.0 {
                filled_notional_usd / filled_base_qty
            } else {
                req.mid_price
            };

            OrderExecOutcome {
                filled: true,
                order_id: Some(order_id),
                order_state: Some(OrderState::Reconciled),
                tx_hash: Some(tx_hash_hex),
                fill_price,
                filled_base_qty,
                filled_notional_usd,
                gas_usd,
                gate_code: None,
                note: format!("LIVE Arbitrum fill reconciled ({rec:?})"),
            }
        }
        Ok(rec) => {
            let target_state = if rec.code == "TX_REVERTED" {
                OrderState::Failed
            } else {
                OrderState::Unknown
            };
            let err_patch = OrderPatch {
                error_code: Some(rec.code.clone()),
                error_message: Some(rec.detail.clone()),
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, target_state, &err_patch, req.now_ms);
            OrderExecOutcome {
                filled: false,
                order_id: Some(order_id),
                order_state: Some(target_state),
                tx_hash: Some(tx_hash_hex),
                fill_price: 0.0,
                filled_base_qty: 0.0,
                filled_notional_usd: 0.0,
                gas_usd,
                gate_code: Some(rec.code),
                note: rec.detail,
            }
        }
        Err(e) => {
            let err_patch = OrderPatch {
                error_code: Some(e.code.clone()),
                error_message: Some(e.message.clone()),
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Unknown, &err_patch, req.now_ms);
            OrderExecOutcome {
                filled: false,
                order_id: Some(order_id),
                order_state: Some(OrderState::Unknown),
                tx_hash: Some(tx_hash_hex),
                fill_price: 0.0,
                filled_base_qty: 0.0,
                filled_notional_usd: 0.0,
                gas_usd,
                gate_code: Some(e.code),
                note: e.message,
            }
        }
    }
}

pub fn solana_base_token_key_for_pair(canonical_pair: &str) -> Option<&'static str> {
    match canonical_pair {
        "SOL-USDT" => Some("WSOL"),
        "CBBTC-USDT" => Some("CBBTC"),
        "NVDAX-USDT" => Some("NVDAX"),
        "SPCX-USDT" => Some("SPCX"),
        "ANT-USDT" => Some("ANT"),
        _ => None,
    }
}

fn execute_solana_live<T: SolanaTransport>(
    conn: &Connection,
    req: &OrderExecRequest,
    canonical_pair: &str,
    sol: &mut SolanaLiveContext<'_, T>,
) -> OrderExecOutcome {
    let Some(base_key) = solana_base_token_key_for_pair(canonical_pair) else {
        return rejected_outcome(
            "UNSUPPORTED_PAIR",
            format!("UNSUPPORTED_PAIR: Solana does not support pair `{canonical_pair}`"),
        );
    };
    let Some(usd) = sol
        .allowlist
        .find_token_by_key("USDT")
        .filter(|t| t.tradable)
        .cloned()
    else {
        return rejected_outcome(
            "TOKEN_NOT_ALLOWED",
            "Solana allowlist missing tradable USDT mint".to_string(),
        );
    };
    let Some(base_tok) = sol
        .allowlist
        .find_token_by_key(base_key)
        .filter(|t| t.tradable)
        .cloned()
    else {
        return rejected_outcome(
            "TOKEN_NOT_ALLOWED",
            format!("Solana allowlist missing tradable {base_key} mint"),
        );
    };

    let (token_in, token_out, amount_in_u64) = match req.side {
        ExecSide::Buy => {
            let raw = (req.notional_usd.max(0.0) * 10f64.powi(i32::from(usd.decimals))).floor();
            (usd.clone(), base_tok.clone(), raw as u64)
        }
        ExecSide::Exit => {
            let raw = (req.base_qty.max(0.0) * 10f64.powi(i32::from(base_tok.decimals))).floor();
            (base_tok.clone(), usd.clone(), raw as u64)
        }
    };
    if amount_in_u64 == 0 {
        return rejected_outcome("BAD_AMOUNT", "Solana amount_in rounded to zero".to_string());
    }

    let wallet_pubkey = sol.keypair.pubkey_base58();
    let slippage_bps = req.max_slippage_bps.round().clamp(1.0, 250.0) as u32;
    let cu_price = sol
        .cu_price_micro_lamports
        .unwrap_or(SOLANA_DEFAULT_PRIORITY_FEE_MICRO_LAMPORTS);
    let est_fee_lamports = calculate_solana_fee_lamports(SOLANA_DEFAULT_SWAP_COMPUTE_UNITS, cu_price);
    let est_gas_usd = solana_fee_usd(est_fee_lamports, sol.sol_usd.max(1.0));

    let order_id = format!("ord-{}", req.client_order_id);
    let init_row = OrderRow {
        id: order_id.clone(),
        client_order_id: req.client_order_id.clone(),
        network: Network::Solana.as_str().to_string(),
        pair: canonical_pair.to_string(),
        side: req.side.as_str().to_string(),
        status: OrderState::Created.as_str().to_string(),
        amount_in: amount_in_u64.to_string(),
        min_amount_out: "0".to_string(),
        amount_out: None,
        tx_hash: None,
        fee_tier: None,
        nonce: None,
        last_valid_block_height: None,
        error_code: None,
        error_message: None,
        created_ms: req.now_ms,
        updated_ms: req.now_ms,
    };
    if let Err(e) = db::insert_order(conn, &init_row) {
        return rejected_outcome("DB_ERROR", format!("insert_order failed: {e}"));
    }

    // 1. Jupiter quote
    let quote = match fetch_jupiter_quote(
        sol.transport,
        &sol.jupiter_base_url,
        sol.allowlist,
        &token_in.mint,
        &token_out.mint,
        amount_in_u64,
        slippage_bps,
        500,
    ) {
        Ok(q) => q,
        Err(e) => {
            let patch = OrderPatch {
                error_code: Some("JUPITER_QUOTE_ERROR".to_string()),
                error_message: Some(e.clone()),
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Failed, &patch, req.now_ms);
            return OrderExecOutcome {
                filled: false,
                order_id: Some(order_id),
                order_state: Some(OrderState::Failed),
                tx_hash: None,
                fill_price: 0.0,
                filled_base_qty: 0.0,
                filled_notional_usd: 0.0,
                gas_usd: est_gas_usd,
                gate_code: Some("JUPITER_QUOTE_ERROR".to_string()),
                note: e,
            };
        }
    };
    let quote_patch = OrderPatch {
        min_amount_out: Some(quote.other_amount_threshold.to_string()),
        amount_out: Some(quote.out_amount.to_string()),
        ..Default::default()
    };
    let _ = transition_order(conn, &order_id, OrderState::Quoted, &quote_patch, req.now_ms);

    // 2. Check SOL gas/rent reserve
    let gas_ready = match sol.client.has_sufficient_sol_reserve(
        &wallet_pubkey,
        sol.allowlist,
        est_fee_lamports,
        true,
    ) {
        Ok(ok) => ok,
        Err(e) => {
            let patch = OrderPatch {
                error_code: Some("SOL_RESERVE_CHECK_FAILED".to_string()),
                error_message: Some(e.clone()),
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Failed, &patch, req.now_ms);
            return OrderExecOutcome {
                filled: false,
                order_id: Some(order_id),
                order_state: Some(OrderState::Failed),
                tx_hash: None,
                fill_price: 0.0,
                filled_base_qty: 0.0,
                filled_notional_usd: 0.0,
                gas_usd: est_gas_usd,
                gate_code: Some("GAS_NOT_READY".to_string()),
                note: e,
            };
        }
    };
    if !gas_ready {
        let patch = OrderPatch {
            error_code: Some("INSUFFICIENT_SOL_RESERVE".to_string()),
            error_message: Some("insufficient SOL for rent-exempt reserve + tx fee".to_string()),
            ..Default::default()
        };
        let _ = transition_order(conn, &order_id, OrderState::Failed, &patch, req.now_ms);
        return OrderExecOutcome {
            filled: false,
            order_id: Some(order_id),
            order_state: Some(OrderState::Failed),
            tx_hash: None,
            fill_price: 0.0,
            filled_base_qty: 0.0,
            filled_notional_usd: 0.0,
            gas_usd: est_gas_usd,
            gate_code: Some("GAS_NOT_READY".to_string()),
            note: "insufficient SOL for rent-exempt reserve + tx fee".to_string(),
        };
    }

    let _ = transition_order(
        conn,
        &order_id,
        OrderState::Approved,
        &OrderPatch::default(),
        req.now_ms,
    );

    // 3. Build swap tx + simulate
    let tip_lamports = if sol.jito_enabled {
        sol.jito_tip_lamports.or(Some(10_000))
    } else {
        None
    };
    let swap_tx = match fetch_jupiter_swap_tx(
        sol.transport,
        &sol.jupiter_base_url,
        &quote,
        &wallet_pubkey,
        Some(cu_price),
        tip_lamports,
    ) {
        Ok(s) => s,
        Err(e) => {
            let patch = OrderPatch {
                error_code: Some("JUPITER_SWAP_ERROR".to_string()),
                error_message: Some(e.clone()),
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Failed, &patch, req.now_ms);
            return OrderExecOutcome {
                filled: false,
                order_id: Some(order_id),
                order_state: Some(OrderState::Failed),
                tx_hash: None,
                fill_price: 0.0,
                filled_base_qty: 0.0,
                filled_notional_usd: 0.0,
                gas_usd: est_gas_usd,
                gate_code: Some("JUPITER_SWAP_ERROR".to_string()),
                note: e,
            };
        }
    };

    let (sim_ok, sim_units) = match sol.client.simulate_transaction(&swap_tx.swap_transaction) {
        Ok(sim) => (sim.ok, sim.units_consumed),
        Err(_) => (false, None),
    };

    let impact_bps = quote.price_impact_pct.abs() * 10_000.0;
    let in_units = (quote.in_amount as f64) / 10f64.powi(i32::from(token_in.decimals));
    let out_units_quote = (quote.out_amount as f64) / 10f64.powi(i32::from(token_out.decimals));
    let quote_price_usd = match req.side {
        ExecSide::Buy if out_units_quote > 0.0 => in_units / out_units_quote,
        ExecSide::Exit if in_units > 0.0 => out_units_quote / in_units,
        _ => 0.0,
    };
    let quote_dev_bps = if req.mid_price > 0.0 && quote_price_usd > 0.0 {
        ((quote_price_usd - req.mid_price) / req.mid_price * 10_000.0).abs()
    } else {
        0.0
    };
    let feed_quote_dev_bps = req.feed_deviation_bps.max(quote_dev_bps);
    let notional_actual = if req.side == ExecSide::Buy {
        req.notional_usd
    } else {
        (quote.out_amount as f64) / 10f64.powi(i32::from(usd.decimals))
    };
    let sol_quote_input = QuoteInput {
        pool: Address::ZERO,
        fee: 2500,
        amount_out: u128::from(quote.out_amount),
        gas_estimate: u128::from(sim_units.unwrap_or(SOLANA_DEFAULT_SWAP_COMPUTE_UNITS)),
        age_ms: 0,
        liquidity: 1,
        price_impact_bps: impact_bps,
        feed_quote_deviation_bps: feed_quote_dev_bps,
    };
    let final_input = build_gate_input(
        req,
        notional_actual,
        est_gas_usd,
        impact_bps,
        feed_quote_dev_bps,
        Simulation {
            attempted: true,
            ok: sim_ok,
        },
        true,
        true,
        gas_ready,
        true,
        Some(sol_quote_input),
        Some(u128::from(amount_in_u64)),
    );
    let final_gates = run_gates(req.intent_type, &final_input, GatePhase::Final);
    if !final_gates.ok {
        let first = &final_gates.failed[0];
        let patch = OrderPatch {
            error_code: Some(first.code.to_string()),
            error_message: Some(first.detail.clone()),
            ..Default::default()
        };
        let _ = transition_order(conn, &order_id, OrderState::Cancelled, &patch, req.now_ms);
        return OrderExecOutcome {
            filled: false,
            order_id: Some(order_id),
            order_state: Some(OrderState::Cancelled),
            tx_hash: None,
            fill_price: 0.0,
            filled_base_qty: 0.0,
            filled_notional_usd: 0.0,
            gas_usd: est_gas_usd,
            gate_code: Some(first.code.to_string()),
            note: first.detail.clone(),
        };
    }

    // Pre-swap SPL balance snapshot (fail closed BEFORE signing/broadcasting if unreadable)
    let before_out = match sol
        .client
        .get_spl_token_balance(&wallet_pubkey, &token_out.mint)
    {
        Ok(bal) => bal,
        Err(e) => {
            let patch = OrderPatch {
                error_code: Some("SOL_BALANCE_READ_ERROR".to_string()),
                error_message: Some(e.clone()),
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Failed, &patch, req.now_ms);
            return OrderExecOutcome {
                filled: false,
                order_id: Some(order_id),
                order_state: Some(OrderState::Failed),
                tx_hash: None,
                fill_price: 0.0,
                filled_base_qty: 0.0,
                filled_notional_usd: 0.0,
                gas_usd: est_gas_usd,
                gate_code: Some("SOL_BALANCE_READ_ERROR".to_string()),
                note: e,
            };
        }
    };

    // 4. Anti-blind-signing check: ensure swapTransaction invokes allowlisted Jupiter v6 program BEFORE touching private key
    if let Err(e) = engine::chain::solana::verify_solana_b64_tx_invokes_program(
        &swap_tx.swap_transaction,
        &sol.allowlist.programs.jupiter_v6,
    ) {
        let patch = OrderPatch {
            error_code: Some("TARGET_NOT_ALLOWED".to_string()),
            error_message: Some(e.clone()),
            ..Default::default()
        };
        let _ = transition_order(conn, &order_id, OrderState::Failed, &patch, req.now_ms);
        return OrderExecOutcome {
            filled: false,
            order_id: Some(order_id),
            order_state: Some(OrderState::Failed),
            tx_hash: None,
            fill_price: 0.0,
            filled_base_qty: 0.0,
            filled_notional_usd: 0.0,
            gas_usd: est_gas_usd,
            gate_code: Some("TARGET_NOT_ALLOWED".to_string()),
            note: e,
        };
    }

    // 5. Sign VersionedTransaction
    let signed = match sign_solana_versioned_transaction(&swap_tx.swap_transaction, sol.keypair) {
        Ok(s) => s,
        Err(e) => {
            let patch = OrderPatch {
                error_code: Some("SIGN_ERROR".to_string()),
                error_message: Some(e.clone()),
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Failed, &patch, req.now_ms);
            return OrderExecOutcome {
                filled: false,
                order_id: Some(order_id),
                order_state: Some(OrderState::Failed),
                tx_hash: None,
                fill_price: 0.0,
                filled_base_qty: 0.0,
                filled_notional_usd: 0.0,
                gas_usd: est_gas_usd,
                gate_code: Some("SIGN_ERROR".to_string()),
                note: e,
            };
        }
    };

    let signed_patch = OrderPatch {
        last_valid_block_height: i64::try_from(swap_tx.last_valid_block_height).ok(),
        ..Default::default()
    };
    let _ = transition_order(conn, &order_id, OrderState::Signed, &signed_patch, req.now_ms);

    // 5. Broadcast once (Jito bundle or standard sendTransaction)
    let send_res = if sol.jito_enabled {
        if let (Some(jito_url), Some(tip_acc)) =
            (sol.jito_url.as_deref(), sol.allowlist.jito_tips.first())
        {
            submit_jito_bundle(
                sol.transport,
                jito_url,
                sol.allowlist,
                std::slice::from_ref(&signed.signed_tx_base64),
                tip_acc,
            )
            .map(|_| signed.signature_base58.clone())
        } else {
            let mut attempt = SolanaBroadcastAttempt::new();
            sol.client
                .send_transaction(&mut attempt, &signed.signed_tx_base64)
        }
    } else {
        let mut attempt = SolanaBroadcastAttempt::new();
        sol.client
            .send_transaction(&mut attempt, &signed.signed_tx_base64)
    };

    let sig = match send_res {
        Ok(sig) => sig,
        Err(e) => {
            let patch = OrderPatch {
                tx_hash: Some(signed.signature_base58.clone()),
                error_code: Some("BROADCAST_UNCERTAIN".to_string()),
                error_message: Some(e.clone()),
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Unknown, &patch, req.now_ms);
            return OrderExecOutcome {
                filled: false,
                order_id: Some(order_id),
                order_state: Some(OrderState::Unknown),
                tx_hash: Some(signed.signature_base58),
                fill_price: 0.0,
                filled_base_qty: 0.0,
                filled_notional_usd: 0.0,
                gas_usd: est_gas_usd,
                gate_code: Some("BROADCAST_UNCERTAIN".to_string()),
                note: e,
            };
        }
    };

    let bcast_patch = OrderPatch {
        tx_hash: Some(sig.clone()),
        last_valid_block_height: i64::try_from(swap_tx.last_valid_block_height).ok(),
        clear_error: true,
        ..Default::default()
    };
    let _ = transition_order(conn, &order_id, OrderState::Broadcast, &bcast_patch, req.now_ms);

    // 6. Poll confirmation & blockhash expiry
    let attempts = sol.receipt_poll_attempts.max(1);
    let mut final_outcome = SolanaTxOutcome::Unknown {
        reason: "pending".to_string(),
    };
    for i in 0..attempts {
        final_outcome =
            check_solana_tx_outcome(sol.client, &sig, swap_tx.last_valid_block_height);
        if !matches!(final_outcome, SolanaTxOutcome::Unknown { .. }) {
            break;
        }
        if i + 1 < attempts && !sol.receipt_poll_interval.is_zero() {
            std::thread::sleep(sol.receipt_poll_interval);
        }
    }

    match final_outcome {
        SolanaTxOutcome::Confirmed { .. } => {
            let after_res = sol
                .client
                .get_spl_token_balance(&wallet_pubkey, &token_out.mint);
            let out_units = match after_res {
                Ok(after_out) => {
                    let actual_out = after_out.saturating_sub(before_out);
                    if actual_out > 0 {
                        actual_out
                    } else if req.side == ExecSide::Exit
                        && token_out.mint != engine::chain::solana::SOL_MINT
                    {
                        let msg = format!(
                            "Solana EXIT confirmed on-chain ({sig}) but {} SPL balance did not increase (before={before_out}, after={after_out})",
                            token_out.key
                        );
                        let patch = OrderPatch {
                            tx_hash: Some(sig.clone()),
                            error_code: Some("BALANCE_MISMATCH".to_string()),
                            error_message: Some(msg.clone()),
                            ..Default::default()
                        };
                        let _ = transition_order(
                            conn,
                            &order_id,
                            OrderState::Unknown,
                            &patch,
                            req.now_ms,
                        );
                        return OrderExecOutcome {
                            filled: false,
                            order_id: Some(order_id),
                            order_state: Some(OrderState::Unknown),
                            tx_hash: Some(sig),
                            fill_price: 0.0,
                            filled_base_qty: 0.0,
                            filled_notional_usd: 0.0,
                            gas_usd: est_gas_usd,
                            gate_code: Some("BALANCE_MISMATCH".to_string()),
                            note: msg,
                        };
                    } else {
                        quote.out_amount
                    }
                }
                Err(_) => quote.out_amount,
            };
            let conf_patch = OrderPatch {
                amount_out: Some(out_units.to_string()),
                tx_hash: Some(sig.clone()),
                clear_error: true,
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Confirmed, &conf_patch, req.now_ms);
            let _ = transition_order(conn, &order_id, OrderState::Reconciled, &conf_patch, req.now_ms);

            let (filled_base_qty, filled_notional_usd) = match req.side {
                ExecSide::Buy => (
                    (out_units as f64) / 10f64.powi(i32::from(base_tok.decimals)),
                    (amount_in_u64 as f64) / 10f64.powi(i32::from(usd.decimals)),
                ),
                ExecSide::Exit => (
                    (amount_in_u64 as f64) / 10f64.powi(i32::from(base_tok.decimals)),
                    (out_units as f64) / 10f64.powi(i32::from(usd.decimals)),
                ),
            };
            let fill_price = if filled_base_qty > 0.0 {
                filled_notional_usd / filled_base_qty
            } else {
                req.mid_price
            };

            OrderExecOutcome {
                filled: true,
                order_id: Some(order_id),
                order_state: Some(OrderState::Reconciled),
                tx_hash: Some(sig),
                fill_price,
                filled_base_qty,
                filled_notional_usd,
                gas_usd: est_gas_usd,
                gate_code: None,
                note: format!("LIVE Solana Jupiter fill reconciled @ {fill_price:.4}"),
            }
        }
        SolanaTxOutcome::FailedOnChain { err } => {
            let patch = OrderPatch {
                error_code: Some("SOLANA_TX_FAILED".to_string()),
                error_message: Some(err.clone()),
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Failed, &patch, req.now_ms);
            OrderExecOutcome {
                filled: false,
                order_id: Some(order_id),
                order_state: Some(OrderState::Failed),
                tx_hash: Some(sig),
                fill_price: 0.0,
                filled_base_qty: 0.0,
                filled_notional_usd: 0.0,
                gas_usd: est_gas_usd,
                gate_code: Some("SOLANA_TX_FAILED".to_string()),
                note: err,
            }
        }
        SolanaTxOutcome::Expired {
            last_valid_block_height,
            current_block_height,
        } => {
            let msg = format!(
                "blockhash expired ({current_block_height} > {last_valid_block_height})"
            );
            let patch = OrderPatch {
                error_code: Some("TX_EXPIRED".to_string()),
                error_message: Some(msg.clone()),
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Expired, &patch, req.now_ms);
            OrderExecOutcome {
                filled: false,
                order_id: Some(order_id),
                order_state: Some(OrderState::Expired),
                tx_hash: Some(sig),
                fill_price: 0.0,
                filled_base_qty: 0.0,
                filled_notional_usd: 0.0,
                gas_usd: est_gas_usd,
                gate_code: Some("TX_EXPIRED".to_string()),
                note: msg,
            }
        }
        SolanaTxOutcome::Unknown { reason } => {
            let patch = OrderPatch {
                error_code: Some("UNKNOWN_TX_STATE".to_string()),
                error_message: Some(reason.clone()),
                ..Default::default()
            };
            let _ = transition_order(conn, &order_id, OrderState::Unknown, &patch, req.now_ms);
            OrderExecOutcome {
                filled: false,
                order_id: Some(order_id),
                order_state: Some(OrderState::Unknown),
                tx_hash: Some(sig),
                fill_price: 0.0,
                filled_base_qty: 0.0,
                filled_notional_usd: 0.0,
                gas_usd: est_gas_usd,
                gate_code: Some("UNKNOWN_TX_STATE".to_string()),
                note: reason,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::{Arc, Mutex};

    use alloy::primitives::address;
    use engine::breaker::BREAKER_IDLE;
    use engine::chain::allowlist::{
        parse_arbitrum_allowlist_json, parse_solana_allowlist_json,
    };
    use engine::chain::gas_l1::ARB_GAS_INFO_ADDRESS;
    use engine::chain::signer::{SignedPayload, Signer};
    use engine::chain::solana::{
        encode_base58, SolanaHttpResponse, SolanaRpcEndpoint,
    };
    use engine::chain::types::{BlockTag, SimResult, StateOverride, TokenMetadata};
    use engine::uniswap::encode::TxRequest;

    fn encode_base64(input: &[u8]) -> String {
        const TABLE: &[u8; 64] =
            b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
        for chunk in input.chunks(3) {
            let b0 = u32::from(chunk[0]);
            let b1 = if chunk.len() > 1 { u32::from(chunk[1]) } else { 0 };
            let b2 = if chunk.len() > 2 { u32::from(chunk[2]) } else { 0 };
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

    // ── Deterministic Mock Arbitrum Reader/Signer/Sender ──

    struct MockArbReader {
        wallet: Address,
        weth: Address,
        wbtc: Address,
        usdt: Address,
        quoter: Address,
        pool: Address,
        balances: Mutex<BTreeMap<Address, U256>>,
        allowances: Mutex<BTreeMap<(Address, Address), U256>>,
        receipts: Mutex<BTreeMap<B256, TxReceipt>>,
        nonce: Mutex<u64>,
        revert_sim: bool,
        fail_eth_balance: bool,
        eth_balance_calls: Mutex<usize>,
        quote_out_override: Option<U256>,
    }

    impl MockArbReader {
        fn new(
            wallet: Address,
            usdt: Address,
            weth: Address,
            wbtc: Address,
            router: Address,
            quoter: Address,
        ) -> Self {
            let mut balances = BTreeMap::new();
            balances.insert(usdt, U256::from(10_000_000_000u128)); // 10,000 USDT0
            balances.insert(weth, U256::from(0u128));
            balances.insert(wbtc, U256::from(0u128));
            let mut allowances = BTreeMap::new();
            allowances.insert((usdt, router), U256::from(100_000_000_000u128));
            allowances.insert((weth, router), U256::from(100_000_000_000_000_000_000u128));
            allowances.insert((wbtc, router), U256::from(1_000_000_000u128));
            Self {
                wallet,
                weth,
                wbtc,
                usdt,
                quoter,
                pool: address!("0x641C00A822e8b671738d32a431a4Fb6074E5c79d"),
                balances: Mutex::new(balances),
                allowances: Mutex::new(allowances),
                receipts: Mutex::new(BTreeMap::new()),
                nonce: Mutex::new(7),
                revert_sim: false,
                fail_eth_balance: false,
                eth_balance_calls: Mutex::new(0),
                quote_out_override: None,
            }
        }
    }

    impl ChainReader for MockArbReader {
        fn label(&self) -> &str {
            "mock_arb"
        }
        fn expected_chain_id(&self) -> u64 {
            42161
        }
        fn get_chain_id(&self) -> Result<u64, String> {
            Ok(42161)
        }
        fn get_gas_price(&self) -> Result<U256, String> {
            Ok(U256::from(100_000_000u64))
        }
        fn get_balance(&self, _addr: Address) -> Result<U256, String> {
            let mut calls = self.eth_balance_calls.lock().unwrap();
            let call_idx = *calls;
            *calls += 1;
            // Allow prepare_arbitrum_swap::assert_eoa (call 0) to succeed, then fail eth_balance_ok (call >= 1).
            if self.fail_eth_balance && call_idx >= 1 {
                Err("mock eth_getBalance RPC timeout".to_string())
            } else {
                Ok(U256::from(1_000_000_000_000_000_000u128))
            }
        }
        fn get_code(&self, addr: Address) -> Result<Option<Vec<u8>>, String> {
            if addr == self.wallet {
                Ok(None)
            } else {
                Ok(Some(vec![0x60, 0x80]))
            }
        }
        fn get_transaction_count(&self, _addr: Address, _tag: BlockTag) -> Result<u64, String> {
            Ok(*self.nonce.lock().unwrap())
        }
        fn get_token_metadata(&self, token: Address) -> Result<TokenMetadata, String> {
            if token == self.usdt {
                Ok(TokenMetadata {
                    decimals: 6,
                    symbol: "USDT0".to_string(),
                    name: "USD₮0".to_string(),
                })
            } else if token == self.wbtc {
                Ok(TokenMetadata {
                    decimals: 8,
                    symbol: "WBTC".to_string(),
                    name: "Wrapped BTC".to_string(),
                })
            } else {
                Ok(TokenMetadata {
                    decimals: 18,
                    symbol: "WETH".to_string(),
                    name: "Wrapped Ether".to_string(),
                })
            }
        }
        fn get_token_balance(&self, token: Address, _wallet: Address) -> Result<U256, String> {
            Ok(*self
                .balances
                .lock()
                .unwrap()
                .get(&token)
                .unwrap_or(&U256::ZERO))
        }
        fn get_allowance(
            &self,
            token: Address,
            _owner: Address,
            spender: Address,
        ) -> Result<U256, String> {
            Ok(*self
                .allowances
                .lock()
                .unwrap()
                .get(&(token, spender))
                .unwrap_or(&U256::ZERO))
        }
        fn get_tx_receipt(&self, hash: B256) -> Result<TxReceipt, String> {
            Ok(self
                .receipts
                .lock()
                .unwrap()
                .get(&hash)
                .cloned()
                .unwrap_or_default())
        }
        fn call(&self, to: Address, data: &[u8]) -> Result<Vec<u8>, String> {
            if to == ARB_GAS_INFO_ADDRESS {
                return Ok(U256::from(1_000_000_000u64).to_be_bytes::<32>().to_vec());
            }
            if to == crate::market::V3_FACTORY_ADDRESS {
                let mut ret = vec![0u8; 32];
                ret[12..32].copy_from_slice(self.pool.as_slice());
                return Ok(ret);
            }
            if to == self.pool {
                return Ok(U256::from(50_000_000_000_000_000_000u128)
                    .to_be_bytes::<32>()
                    .to_vec());
            }
            if to == self.quoter {
                let out = if let Some(forced) = self.quote_out_override {
                    forced
                } else if data.len() >= 100 {
                    let t_in = Address::from_slice(&data[16..36]);
                    let t_out = Address::from_slice(&data[48..68]);
                    let amt_in = U256::from_be_slice(&data[68..100]);
                    if t_in == self.usdt && t_out == self.weth {
                        raw_from_units(u256_units(amt_in, 6) / 2500.0, 18)
                    } else if t_in == self.weth && t_out == self.usdt {
                        raw_from_units(u256_units(amt_in, 18) * 2500.0, 6)
                    } else if t_in == self.usdt && t_out == self.wbtc {
                        raw_from_units(u256_units(amt_in, 6) / 100_000.0, 8)
                    } else if t_in == self.wbtc && t_out == self.usdt {
                        raw_from_units(u256_units(amt_in, 8) * 100_000.0, 6)
                    } else {
                        raw_from_units(100.0 / 2500.0, 18)
                    }
                } else {
                    raw_from_units(100.0 / 2500.0, 18)
                };
                let mut ret = Vec::with_capacity(128);
                ret.extend_from_slice(&out.to_be_bytes::<32>());
                ret.extend_from_slice(&[0u8; 32]);
                ret.extend_from_slice(&U256::from(1u64).to_be_bytes::<32>());
                ret.extend_from_slice(&U256::from(140_000u64).to_be_bytes::<32>());
                return Ok(ret);
            }
            Ok(vec![0u8; 32])
        }
        fn simulate(
            &self,
            _from: Address,
            _to: Address,
            _data: &[u8],
            _state_override: &[StateOverride],
        ) -> Result<SimResult, String> {
            if self.revert_sim {
                Ok(SimResult::revert("execution reverted: STF"))
            } else {
                Ok(SimResult::success(vec![0x01]))
            }
        }
        fn estimate_gas(
            &self,
            _from: Option<Address>,
            _to: Address,
            _data: &[u8],
            _value: U256,
        ) -> Result<u64, String> {
            Ok(160_000)
        }
    }

    struct MockSigner {
        addr: Address,
        signed_txs: Mutex<Vec<TxRequest>>,
    }
    impl MockSigner {
        fn new(addr: Address) -> Self {
            Self {
                addr,
                signed_txs: Mutex::new(Vec::new()),
            }
        }
    }
    impl Signer for MockSigner {
        fn address(&self) -> Address {
            self.addr
        }
        fn sign(
            &self,
            tx: &TxRequest,
            _params: &SignParams,
        ) -> Result<SignedPayload, String> {
            self.signed_txs.lock().unwrap().push(tx.clone());
            Ok(SignedPayload {
                raw: vec![0x02, 0xf8, 0x01],
                hash: B256::repeat_byte(0xaa),
                from: self.addr,
            })
        }
        fn recover(&self, _raw: &[u8]) -> Result<Address, String> {
            Ok(self.addr)
        }
    }

    struct MockSender<'a> {
        reader: &'a MockArbReader,
        tx_hash: B256,
        succeed_on_chain: bool,
        fail_broadcast: bool,
        debit_token: Address,
        credit_token: Address,
        debit_amt: U256,
        credit_amt: U256,
    }
    impl<'a> RawSender for MockSender<'a> {
        fn send_raw_transaction(&self, _raw: &[u8]) -> Result<B256, String> {
            if self.fail_broadcast {
                return Err("RPC sendRawTransaction timeout".to_string());
            }
            let last_to = self
                .reader
                .allowances
                .lock()
                .ok()
                .map(|_| ());
            let _ = last_to;
            // If allowance was 0 for debit_token, first tx is ERC20 approve -> update allowance and return approve receipt
            let router = address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");
            {
                let mut al = self.reader.allowances.lock().unwrap();
                let cur_al = *al.get(&(self.debit_token, router)).unwrap_or(&U256::ZERO);
                if cur_al < self.debit_amt {
                    al.insert((self.debit_token, router), self.debit_amt.saturating_mul(U256::from(2u64)));
                    let app_hash = B256::repeat_byte(0xdd);
                    self.reader.receipts.lock().unwrap().insert(
                        app_hash,
                        TxReceipt {
                            found: true,
                            status: Some(TxStatus::Success),
                            block_number: Some(250_000_000),
                        },
                    );
                    return Ok(app_hash);
                }
            }
            if self.succeed_on_chain {
                let mut bal = self.reader.balances.lock().unwrap();
                let cur_in = *bal.get(&self.debit_token).unwrap_or(&U256::ZERO);
                bal.insert(self.debit_token, cur_in.saturating_sub(self.debit_amt));
                let cur_out = *bal.get(&self.credit_token).unwrap_or(&U256::ZERO);
                bal.insert(self.credit_token, cur_out + self.credit_amt);
                self.reader.receipts.lock().unwrap().insert(
                    self.tx_hash,
                    TxReceipt {
                        found: true,
                        status: Some(TxStatus::Success),
                        block_number: Some(250_000_001),
                    },
                );
            } else {
                self.reader.receipts.lock().unwrap().insert(
                    self.tx_hash,
                    TxReceipt {
                        found: true,
                        status: Some(TxStatus::Reverted),
                        block_number: Some(250_000_001),
                    },
                );
            }
            Ok(self.tx_hash)
        }
    }

    // ── Deterministic Mock Solana Transport ──

    struct MockSolTransport {
        sig_status: Mutex<serde_json::Value>,
        block_height: Mutex<u64>,
        spl_balances: Mutex<BTreeMap<String, u64>>,
        sim_err: Mutex<Option<serde_json::Value>>,
        fail_spl_read: Mutex<bool>,
        skip_credit_on_send: Mutex<bool>,
        last_quote_output_mint: Mutex<String>,
        last_quote_out_amount: Mutex<u64>,
    }

    impl MockSolTransport {
        fn new(wsol_mint: &str, usdt_mint: &str) -> Self {
            let mut bals = BTreeMap::new();
            bals.insert(usdt_mint.to_string(), 5_000_000_000);
            bals.insert(wsol_mint.to_string(), 0);
            Self {
                sig_status: Mutex::new(serde_json::json!({
                    "slot": 300_000_001u64,
                    "confirmations": 1,
                    "confirmationStatus": "confirmed",
                    "err": null
                })),
                block_height: Mutex::new(280_000_000),
                spl_balances: Mutex::new(bals),
                sim_err: Mutex::new(None),
                fail_spl_read: Mutex::new(false),
                skip_credit_on_send: Mutex::new(false),
                last_quote_output_mint: Mutex::new(wsol_mint.to_string()),
                last_quote_out_amount: Mutex::new(500_000_000),
            }
        }
    }

    impl SolanaTransport for MockSolTransport {
        fn get_json(&self, url: &str) -> Result<SolanaHttpResponse, String> {
            if url.contains("/v6/quote") {
                let is_exit = url.contains("inputMint=So11111111111111111111111111111111111111112");
                if is_exit {
                    *self.last_quote_output_mint.lock().unwrap() =
                        "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB".to_string();
                    *self.last_quote_out_amount.lock().unwrap() = 100_000_000;
                    return Ok(SolanaHttpResponse {
                        status: 200,
                        body: serde_json::json!({
                            "inputMint": "So11111111111111111111111111111111111111112",
                            "outputMint": "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB",
                            "inAmount": "500000000",
                            "outAmount": "100000000",
                            "otherAmountThreshold": "99000000",
                            "slippageBps": 50,
                            "priceImpactPct": "0.0005"
                        })
                        .to_string(),
                    });
                }
                *self.last_quote_output_mint.lock().unwrap() =
                    "So11111111111111111111111111111111111111112".to_string();
                *self.last_quote_out_amount.lock().unwrap() = 500_000_000;
                return Ok(SolanaHttpResponse {
                    status: 200,
                    body: serde_json::json!({
                        "inputMint": "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB",
                        "outputMint": "So11111111111111111111111111111111111111112",
                        "inAmount": "100000000",
                        "outAmount": "500000000",
                        "otherAmountThreshold": "495000000",
                        "slippageBps": 50,
                        "priceImpactPct": "0.0005"
                    })
                    .to_string(),
                });
            }
            Ok(SolanaHttpResponse {
                status: 404,
                body: "{}".to_string(),
            })
        }

        fn post_json(&self, url: &str, body: &serde_json::Value) -> Result<SolanaHttpResponse, String> {
            if url.contains("/v6/swap") {
                // Build valid unsigned v0 Solana tx with test fee payer
                let kp = test_solana_keypair();
                let raw_tx = build_dummy_unsigned_v0_tx(kp.pubkey_bytes());
                let b64 = encode_base64(&raw_tx);
                return Ok(SolanaHttpResponse {
                    status: 200,
                    body: serde_json::json!({
                        "swapTransaction": b64,
                        "lastValidBlockHeight": 280_000_100u64
                    })
                    .to_string(),
                });
            }
            let method = body.get("method").and_then(|v| v.as_str()).unwrap_or("");
            if method == "getTokenAccountsByOwner" && *self.fail_spl_read.lock().unwrap() {
                return Err("mock SPL RPC read error".to_string());
            }
            let result = match method {
                "getBalance" => serde_json::json!({ "value": 500_000_000u64 }),
                "getTokenAccountsByOwner" => {
                    let mint = body
                        .pointer("/params/1/mint")
                        .and_then(|v| v.as_str())
                        .unwrap_or("");
                    let amt = *self.spl_balances.lock().unwrap().get(mint).unwrap_or(&0);
                    serde_json::json!({
                        "value": [{
                            "account": { "data": { "parsed": { "info": { "tokenAmount": { "amount": amt.to_string() } } } } }
                        }]
                    })
                }
                "simulateTransaction" => {
                    let err = self.sim_err.lock().unwrap().clone().unwrap_or(serde_json::Value::Null);
                    serde_json::json!({ "value": { "err": err, "unitsConsumed": 180000, "logs": [] } })
                }
                "sendTransaction" => {
                    if !*self.skip_credit_on_send.lock().unwrap() {
                        let out_mint = self.last_quote_output_mint.lock().unwrap().clone();
                        let out_amt = *self.last_quote_out_amount.lock().unwrap();
                        let mut bals = self.spl_balances.lock().unwrap();
                        let prev = *bals.get(&out_mint).unwrap_or(&0);
                        bals.insert(out_mint, prev + out_amt);
                    }
                    serde_json::json!(encode_base58(&[9u8; 64]))
                }
                "getSignatureStatuses" => {
                    let st = self.sig_status.lock().unwrap().clone();
                    serde_json::json!({ "value": [st] })
                }
                "getBlockHeight" => {
                    serde_json::json!(*self.block_height.lock().unwrap())
                }
                _ => serde_json::json!(null),
            };
            Ok(SolanaHttpResponse {
                status: 200,
                body: serde_json::json!({ "jsonrpc": "2.0", "id": 1, "result": result }).to_string(),
            })
        }
    }

    fn test_solana_keypair() -> SolanaKeypair {
        let seed_hex = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20";
        SolanaKeypair::from_str_secret(seed_hex).unwrap()
    }

    fn build_dummy_unsigned_v0_tx(fee_payer: [u8; 32]) -> Vec<u8> {
        let jup_prog = engine::chain::solana::decode_base58(
            "JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4",
        )
        .unwrap();
        let mut msg = vec![0x80, 1, 0, 1, 2]; // v0, 1 sig, 0 ro_s, 1 ro_u, 2 static keys
        msg.extend_from_slice(&fee_payer);
        msg.extend_from_slice(&jup_prog); // allowlisted Jupiter v6 program id
        msg.extend_from_slice(&[8u8; 32]); // recent blockhash
        msg.push(1); // 1 instruction
        msg.push(1); // program_id_index = 1
        msg.push(1); // 1 account index
        msg.push(0); // account index 0
        msg.push(1); // data len 1
        msg.push(0x42); // dummy ix data
        msg.push(0); // 0 lookup tables

        let mut raw = Vec::new();
        raw.push(1); // 1 signature slot
        raw.extend_from_slice(&[0u8; 64]);
        raw.extend_from_slice(&msg);
        raw
    }

    fn arb_allowlist() -> ArbitrumAllowlistConfig {
        let raw = r#"{
            "chainId": 42161,
            "routersV3": { "swapRouter02": "0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45" },
            "quoterV2": "0x61fFE014bA17989E743c5F6cB21bF9697530B21e",
            "tokens": {
                "USDT0": { "address": "0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9", "decimals": 6, "tradable": true, "pricing": "usd" },
                "USDC": { "address": "0xaf88d065e77c8cC2239327C5EDb3A432268e5831", "decimals": 6, "tradable": false, "pricing": "usd" },
                "WETH": { "address": "0x82aF49447D8a07e3bd95BD0d56f35241523fBab1", "decimals": 18, "tradable": true, "pricing": "eth" },
                "WBTC": { "address": "0x2f2a2543B76A4166549F7aaB2e75Bef0aefC5B0f", "decimals": 8, "tradable": true, "pricing": "btc" }
            }
        }"#;
        parse_arbitrum_allowlist_json(raw).unwrap()
    }

    fn sol_allowlist() -> SolanaAllowlist {
        let raw = r#"{
            "network": "solana-mainnet",
            "chainId": "solana-mainnet",
            "programs": {
                "jupiterV6": "JUP6LkbZbjS1jKKwapdHNy74zcZ3tLUZoi5QNyVTaV4",
                "splToken": "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA",
                "associatedToken": "ATokenGPvbdGVxr1b2hvZbsiqW5xWH25efTNsLJA8knL"
            },
            "jitoTips": ["96gYZGLnJYVFmbjzopPSU6QiEV5fGqZNyN9nmNhvrZU5"],
            "rentReserves": {
                "minSolBalanceLamports": 5000000,
                "splTokenAccountRentLamports": 2039280,
                "txBaseFeeLamports": 5000
            },
            "tokens": {
                "WSOL": { "mint": "So11111111111111111111111111111111111111112", "decimals": 9, "tradable": true, "pricing": "sol" },
                "USDT": { "mint": "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB", "decimals": 6, "tradable": true, "pricing": "usd" },
                "CBBTC": { "mint": "cbbtcf3aa214zXHbiAZQwf4122FBYbraNdFqgw4iMij", "decimals": 8, "tradable": true, "pricing": "btc" },
                "NVDAX": { "mint": "Xsc9qvGR1efVDFGLrVsmkzv3qi45LTBjeUKSPmx9qEh", "decimals": 8, "tradable": true, "pricing": "nvda" },
                "SPCX": { "mint": "SPCXxcqXj6e5dJDVNovHN8744zkbhM2bYudU45BimGb", "decimals": 8, "tradable": true, "pricing": "spcx" },
                "ANT": { "mint": "ANTBTZQ1EUuTxUs3tfeampxdqTWPHmwyJmcWj4xoAyNe", "decimals": 8, "tradable": true, "pricing": "ant" }
            }
        }"#;
        parse_solana_allowlist_json(raw).unwrap()
    }

    fn base_req(network: Network, mode: Mode, cid: &str) -> OrderExecRequest {
        OrderExecRequest {
            network,
            pair: if network.is_solana() {
                "SOL-USDT".to_string()
            } else {
                "ETH-USDT".to_string()
            },
            side: ExecSide::Buy,
            intent_type: IntentType::Entry,
            mode,
            client_order_id: cid.to_string(),
            notional_usd: 100.0,
            base_qty: 0.0,
            mid_price: if network.is_solana() { 200.0 } else { 2500.0 },
            planned_tp_bps: 180.0,
            max_slippage_bps: 50.0,
            max_gas_usd: 1.0,
            feed_agreed: true,
            feed_deviation_bps: 4.0,
            max_feed_deviation_bps: 100.0,
            deployable_usd: 1000.0,
            min_order_usd: 10.0,
            min_viable_usd: 10.0,
            daily_loss_breached: false,
            cooldown_active: false,
            breaker: BREAKER_IDLE,
            now_ms: 1_700_000_000_000,
        }
    }

    #[test]
    fn paper_and_dry_run_fsm_and_active_order_lock() {
        let conn = db::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();

        let paper_req = base_req(Network::Arbitrum, Mode::Paper, "paper-1");
        let mut ctx = ExecutionContext::<MockSolTransport>::default();
        let out = ExecutionAdapter::execute_order(&conn, &paper_req, &mut ctx);
        assert!(out.filled, "PAPER BUY must fill: {:?}", out.note);
        assert_eq!(out.order_state, Some(OrderState::Reconciled));
        assert!(out.filled_base_qty > 0.0);

        // Duplicate client_order_id blocked
        let dup = ExecutionAdapter::execute_order(&conn, &paper_req, &mut ctx);
        assert!(!dup.filled);
        assert_eq!(dup.gate_code.as_deref(), Some("DUPLICATE_INTENT"));

        // DRY_RUN must NOT fill
        let dry_req = base_req(Network::Solana, Mode::DryRun, "dry-1");
        let dry_out = ExecutionAdapter::execute_order(&conn, &dry_req, &mut ctx);
        assert!(!dry_out.filled);
        assert_eq!(dry_out.order_state, Some(OrderState::Cancelled));
    }

    #[test]
    fn live_arbitrum_mock_success_and_revert_fsm() {
        let conn = db::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        let al = arb_allowlist();
        let wallet = address!("0x1111111111111111111111111111111111111111");
        let usdt = al.find_tradable_token_by_key("USDT0").unwrap().address;
        let weth = al.find_tradable_token_by_key("WETH").unwrap().address;
        let wbtc = al.find_tradable_token_by_key("WBTC").unwrap().address;
        let router = al.broadcast.single_target().unwrap();

        let reader = MockArbReader::new(wallet, usdt, weth, wbtc, router, al.quoter_v2);
        let signer = MockSigner::new(wallet);
        let sender_ok = MockSender {
            reader: &reader,
            tx_hash: B256::repeat_byte(0xbb),
            succeed_on_chain: true,
            fail_broadcast: false,
            debit_token: usdt,
            credit_token: weth,
            debit_amt: raw_from_units(100.0, 6),
            credit_amt: raw_from_units(100.0 / 2500.0, 18),
        };
        let mut nonce_lane = NonceLane::new(wallet);

        let req_ok = base_req(Network::Arbitrum, Mode::Live, "arb-live-ok");
        let mut ctx = ExecutionContext::<MockSolTransport> {
            arb: Some(ArbitrumLiveContext {
                reader: &reader,
                signer: &signer,
                sender: &sender_ok,
                nonce_lane: &mut nonce_lane,
                allowlist: &al,
                factory: crate::market::V3_FACTORY_ADDRESS,
                fee_tiers: vec![500],
                eth_usd: 2500.0,
                max_fee_per_gas: 200_000_000,
                max_priority_fee_per_gas: 10_000_000,
                receipt_poll_attempts: 1,
                receipt_poll_interval: Duration::from_millis(0),
            }),
            sol: None,
        };
        let out_ok = ExecutionAdapter::execute_order(&conn, &req_ok, &mut ctx);
        assert!(out_ok.filled, "Arbitrum LIVE mock BUY must succeed: {}", out_ok.note);
        assert_eq!(out_ok.order_state, Some(OrderState::Reconciled));
        assert!(out_ok.tx_hash.is_some());
        let ord_ok = db::get_order(&conn, out_ok.order_id.as_deref().unwrap())
            .unwrap()
            .unwrap();
        assert_ne!(ord_ok.min_amount_out, "0");

        // Revert path must NOT mark filled
        let sender_rev = MockSender {
            reader: &reader,
            tx_hash: B256::repeat_byte(0xcc),
            succeed_on_chain: false,
            fail_broadcast: false,
            debit_token: usdt,
            credit_token: weth,
            debit_amt: raw_from_units(100.0, 6),
            credit_amt: raw_from_units(100.0 / 2500.0, 18),
        };
        let req_rev = base_req(Network::Arbitrum, Mode::Live, "arb-live-rev");
        let mut ctx_rev = ExecutionContext::<MockSolTransport> {
            arb: Some(ArbitrumLiveContext {
                reader: &reader,
                signer: &signer,
                sender: &sender_rev,
                nonce_lane: &mut nonce_lane,
                allowlist: &al,
                factory: crate::market::V3_FACTORY_ADDRESS,
                fee_tiers: vec![500],
                eth_usd: 2500.0,
                max_fee_per_gas: 200_000_000,
                max_priority_fee_per_gas: 10_000_000,
                receipt_poll_attempts: 1,
                receipt_poll_interval: Duration::from_millis(0),
            }),
            sol: None,
        };
        let out_rev = ExecutionAdapter::execute_order(&conn, &req_rev, &mut ctx_rev);
        assert!(!out_rev.filled);
        assert_eq!(out_rev.order_state, Some(OrderState::Failed));
    }

    #[derive(Clone)]
    struct SharedMockSol(Arc<MockSolTransport>);

    impl SolanaTransport for SharedMockSol {
        fn post_json(&self, url: &str, body: &serde_json::Value) -> Result<SolanaHttpResponse, String> {
            self.0.post_json(url, body)
        }
        fn get_json(&self, url: &str) -> Result<SolanaHttpResponse, String> {
            self.0.get_json(url)
        }
    }

    #[test]
    fn live_solana_mock_buy_and_expired_blockhash_recovery() {
        let conn = db::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        let al = sol_allowlist();
        let kp = test_solana_keypair();
        let transport_arc = Arc::new(MockSolTransport::new(
            "So11111111111111111111111111111111111111112",
            "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB",
        ));
        let shared_transport = SharedMockSol(Arc::clone(&transport_arc));
        let client = SolanaChainClient::new(
            vec![SolanaRpcEndpoint {
                label: "mock".to_string(),
                url: "https://mock-solana-rpc.local".to_string(),
            }],
            shared_transport.clone(),
        )
        .unwrap();

        let req_ok = base_req(Network::Solana, Mode::Live, "sol-live-ok");
        let mut ctx = ExecutionContext {
            arb: None,
            sol: Some(SolanaLiveContext {
                client: &client,
                transport: &shared_transport,
                keypair: &kp,
                allowlist: &al,
                jupiter_base_url: "https://mock-jup.local".to_string(),
                jito_enabled: false,
                jito_url: None,
                jito_tip_lamports: None,
                cu_price_micro_lamports: Some(10_000),
                sol_usd: 200.0,
                receipt_poll_attempts: 1,
                receipt_poll_interval: Duration::from_millis(0),
            }),
        };
        let out_ok = ExecutionAdapter::execute_order(&conn, &req_ok, &mut ctx);
        assert!(out_ok.filled, "Solana LIVE mock BUY must reconcile: {}", out_ok.note);
        assert_eq!(out_ok.order_state, Some(OrderState::Reconciled));
        assert!(out_ok.tx_hash.is_some());

        // Expired blockhash path + V4OrderChainReader inspection
        *transport_arc.sig_status.lock().unwrap() = serde_json::Value::Null;
        *transport_arc.block_height.lock().unwrap() = 280_000_200;
        let req_exp = base_req(Network::Solana, Mode::Live, "sol-live-exp");
        let out_exp = ExecutionAdapter::execute_order(&conn, &req_exp, &mut ctx);
        assert!(!out_exp.filled);
        assert_eq!(out_exp.order_state, Some(OrderState::Expired));

        // Verify V4OrderChainReader detects expired UNKNOWN order during startup recovery
        let pending_sol = OrderRow {
            id: "ord-rec-sol".to_string(),
            client_order_id: "rec-sol".to_string(),
            network: "solana".to_string(),
            pair: "SOL-USDT".to_string(),
            side: "BUY".to_string(),
            status: "BROADCAST".to_string(),
            amount_in: "100000000".to_string(),
            min_amount_out: "490000000".to_string(),
            amount_out: None,
            tx_hash: Some(encode_base58(&[5u8; 64])),
            fee_tier: None,
            nonce: None,
            last_valid_block_height: Some(280_000_100),
            error_code: None,
            error_message: None,
            created_ms: 1_700_000_000_000,
            updated_ms: 1_700_000_000_000,
        };
        let reader = V4OrderChainReader::new(None, Some(&client));
        assert!(matches!(
            reader.inspect_order(&pending_sol),
            OrderChainStatus::Expired { .. }
        ));
    }

    #[test]
    fn live_arbitrum_wbtc_buy_and_exit_with_real_allowlist_and_approve_cap_guard() {
        let conn = db::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        let raw = include_str!("../../../config/allowlist.arbitrum.json");
        let al = parse_arbitrum_allowlist_json(raw).unwrap();
        let wallet = address!("0x1111111111111111111111111111111111111111");
        let usdt = al.find_tradable_token_by_key("USDT0").unwrap().address;
        let weth = al.find_tradable_token_by_key("WETH").unwrap().address;
        let wbtc = al.find_tradable_token_by_key("WBTC").unwrap().address;
        let router = al.broadcast.single_target().unwrap();

        // 1) BTC-USDT LIVE BUY using shipped allowlist.arbitrum.json ("USDT0" + "WBTC")
        let reader = MockArbReader::new(wallet, usdt, weth, wbtc, router, al.quoter_v2);
        let signer = MockSigner::new(wallet);
        let sender_buy = MockSender {
            reader: &reader,
            tx_hash: B256::repeat_byte(0x12),
            succeed_on_chain: true,
            fail_broadcast: false,
            debit_token: usdt,
            credit_token: wbtc,
            debit_amt: raw_from_units(100.0, 6),
            credit_amt: raw_from_units(0.001, 8),
        };
        let mut nonce_lane = NonceLane::new(wallet);
        let mut req_buy = base_req(Network::Arbitrum, Mode::Live, "arb-wbtc-buy");
        req_buy.pair = "BTC-USDT".to_string();
        req_buy.mid_price = 100_000.0;
        let mut ctx_buy = ExecutionContext::<MockSolTransport> {
            arb: Some(ArbitrumLiveContext {
                reader: &reader,
                signer: &signer,
                sender: &sender_buy,
                nonce_lane: &mut nonce_lane,
                allowlist: &al,
                factory: crate::market::V3_FACTORY_ADDRESS,
                fee_tiers: vec![500],
                eth_usd: 2500.0,
                max_fee_per_gas: 200_000_000,
                max_priority_fee_per_gas: 10_000_000,
                receipt_poll_attempts: 1,
                receipt_poll_interval: Duration::from_millis(0),
            }),
            sol: None,
        };
        let buy_out = ExecutionAdapter::execute_order(&conn, &req_buy, &mut ctx_buy);
        assert!(buy_out.filled, "BTC-USDT LIVE BUY failed: {}", buy_out.note);
        assert!((buy_out.filled_base_qty - 0.001).abs() < 1e-8);

        // 2) ETH-USDT LIVE EXIT with zero initial allowance -> approve_cap must be 2 * amount_in (NOT 200 WETH)
        let exit_qty = 0.04;
        let amount_in_weth = raw_from_units(exit_qty, 18);
        reader.balances.lock().unwrap().insert(weth, amount_in_weth);
        reader.allowances.lock().unwrap().insert((weth, router), U256::ZERO);
        let sender_exit = MockSender {
            reader: &reader,
            tx_hash: B256::repeat_byte(0x34),
            succeed_on_chain: true,
            fail_broadcast: false,
            debit_token: weth,
            credit_token: usdt,
            debit_amt: amount_in_weth,
            credit_amt: raw_from_units(100.0, 6),
        };
        let mut req_exit = base_req(Network::Arbitrum, Mode::Live, "arb-eth-exit");
        req_exit.side = ExecSide::Exit;
        req_exit.intent_type = IntentType::ProtectiveExit;
        req_exit.notional_usd = 100.0;
        req_exit.base_qty = exit_qty;
        req_exit.mid_price = 2500.0;
        let mut ctx_exit = ExecutionContext::<MockSolTransport> {
            arb: Some(ArbitrumLiveContext {
                reader: &reader,
                signer: &signer,
                sender: &sender_exit,
                nonce_lane: &mut nonce_lane,
                allowlist: &al,
                factory: crate::market::V3_FACTORY_ADDRESS,
                fee_tiers: vec![500],
                eth_usd: 2500.0,
                max_fee_per_gas: 200_000_000,
                max_priority_fee_per_gas: 10_000_000,
                receipt_poll_attempts: 1,
                receipt_poll_interval: Duration::from_millis(0),
            }),
            sol: None,
        };
        let exit_out = ExecutionAdapter::execute_order(&conn, &req_exit, &mut ctx_exit);
        assert!(exit_out.filled, "ETH-USDT LIVE EXIT failed: {}", exit_out.note);
        let signed = signer.signed_txs.lock().unwrap();
        // Second-to-last signed tx was approve(router, approve_cap)
        let approve_tx = signed.iter().find(|tx| tx.to == weth).expect("approve tx must be signed");
        let approved_cap = U256::from_be_slice(&approve_tx.data[36..68]);
        assert_eq!(approved_cap, amount_in_weth.saturating_mul(U256::from(2u64)));
    }

    #[test]
    fn live_guards_reject_unsupported_pairs_eth_balance_err_high_impact_and_broadcast_uncertain() {
        let conn = db::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        let al = arb_allowlist();
        let sol_al = sol_allowlist();
        let wallet = address!("0x1111111111111111111111111111111111111111");
        let usdt = al.find_tradable_token_by_key("USDT0").unwrap().address;
        let weth = al.find_tradable_token_by_key("WETH").unwrap().address;
        let wbtc = al.find_tradable_token_by_key("WBTC").unwrap().address;
        let router = al.broadcast.single_target().unwrap();

        // 1) Unsupported (network, pair) rejected BEFORE DB insert
        let reader = MockArbReader::new(wallet, usdt, weth, wbtc, router, al.quoter_v2);
        let signer = MockSigner::new(wallet);
        let sender = MockSender {
            reader: &reader,
            tx_hash: B256::repeat_byte(0x11),
            succeed_on_chain: true,
            fail_broadcast: false,
            debit_token: usdt,
            credit_token: weth,
            debit_amt: raw_from_units(100.0, 6),
            credit_amt: raw_from_units(0.04, 18),
        };
        let mut nonce_lane = NonceLane::new(wallet);
        let mut bad_arb_req = base_req(Network::Arbitrum, Mode::Live, "bad-arb-pair");
        bad_arb_req.pair = "SOL-USDT".to_string();
        let mut ctx_arb = ExecutionContext::<MockSolTransport> {
            arb: Some(ArbitrumLiveContext {
                reader: &reader,
                signer: &signer,
                sender: &sender,
                nonce_lane: &mut nonce_lane,
                allowlist: &al,
                factory: crate::market::V3_FACTORY_ADDRESS,
                fee_tiers: vec![500],
                eth_usd: 2500.0,
                max_fee_per_gas: 200_000_000,
                max_priority_fee_per_gas: 10_000_000,
                receipt_poll_attempts: 1,
                receipt_poll_interval: Duration::from_millis(0),
            }),
            sol: None,
        };
        let out_bad_arb = ExecutionAdapter::execute_order(&conn, &bad_arb_req, &mut ctx_arb);
        assert!(!out_bad_arb.filled);
        assert_eq!(out_bad_arb.gate_code.as_deref(), Some("UNSUPPORTED_PAIR"));
        assert!(db::list_orders(&conn, None, 10).unwrap().is_empty());

        let kp = test_solana_keypair();
        let transport_arc = Arc::new(MockSolTransport::new(
            "So11111111111111111111111111111111111111112",
            "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB",
        ));
        let shared_transport = SharedMockSol(Arc::clone(&transport_arc));
        let client = SolanaChainClient::new(
            vec![SolanaRpcEndpoint {
                label: "mock".to_string(),
                url: "https://mock-solana-rpc.local".to_string(),
            }],
            shared_transport.clone(),
        )
        .unwrap();
        let mut bad_sol_req = base_req(Network::Solana, Mode::Live, "bad-sol-pair");
        bad_sol_req.pair = "ETH-USDT".to_string();
        let mut ctx_sol = ExecutionContext {
            arb: None,
            sol: Some(SolanaLiveContext {
                client: &client,
                transport: &shared_transport,
                keypair: &kp,
                allowlist: &sol_al,
                jupiter_base_url: "https://mock-jup.local".to_string(),
                jito_enabled: false,
                jito_url: None,
                jito_tip_lamports: None,
                cu_price_micro_lamports: Some(10_000),
                sol_usd: 200.0,
                receipt_poll_attempts: 1,
                receipt_poll_interval: Duration::from_millis(0),
            }),
        };
        let out_bad_sol = ExecutionAdapter::execute_order(&conn, &bad_sol_req, &mut ctx_sol);
        assert!(!out_bad_sol.filled);
        assert_eq!(out_bad_sol.gate_code.as_deref(), Some("UNSUPPORTED_PAIR"));

        // 2) eth_balance_ok RPC failure must fail CLOSED (GAS_STARVED, Cancelled)
        let mut reader_gas_err = MockArbReader::new(wallet, usdt, weth, wbtc, router, al.quoter_v2);
        reader_gas_err.fail_eth_balance = true;
        let sender_gas = MockSender {
            reader: &reader_gas_err,
            tx_hash: B256::repeat_byte(0x22),
            succeed_on_chain: true,
            fail_broadcast: false,
            debit_token: usdt,
            credit_token: weth,
            debit_amt: raw_from_units(100.0, 6),
            credit_amt: raw_from_units(0.04, 18),
        };
        let mut ctx_gas = ExecutionContext::<MockSolTransport> {
            arb: Some(ArbitrumLiveContext {
                reader: &reader_gas_err,
                signer: &signer,
                sender: &sender_gas,
                nonce_lane: &mut nonce_lane,
                allowlist: &al,
                factory: crate::market::V3_FACTORY_ADDRESS,
                fee_tiers: vec![500],
                eth_usd: 2500.0,
                max_fee_per_gas: 200_000_000,
                max_priority_fee_per_gas: 10_000_000,
                receipt_poll_attempts: 1,
                receipt_poll_interval: Duration::from_millis(0),
            }),
            sol: None,
        };
        let out_gas = ExecutionAdapter::execute_order(
            &conn,
            &base_req(Network::Arbitrum, Mode::Live, "arb-gas-err"),
            &mut ctx_gas,
        );
        assert!(!out_gas.filled);
        assert_eq!(out_gas.order_state, Some(OrderState::Cancelled));
        assert_eq!(out_gas.gate_code.as_deref(), Some("GAS_STARVED"));

        // 3) High price impact / quote deviation rejected at GatePhase::Final
        let mut reader_hi = MockArbReader::new(wallet, usdt, weth, wbtc, router, al.quoter_v2);
        reader_hi.quote_out_override = Some(raw_from_units(0.02, 18)); // 50% worse than mid!
        let sender_hi = MockSender {
            reader: &reader_hi,
            tx_hash: B256::repeat_byte(0x33),
            succeed_on_chain: true,
            fail_broadcast: false,
            debit_token: usdt,
            credit_token: weth,
            debit_amt: raw_from_units(100.0, 6),
            credit_amt: raw_from_units(0.02, 18),
        };
        let mut ctx_hi = ExecutionContext::<MockSolTransport> {
            arb: Some(ArbitrumLiveContext {
                reader: &reader_hi,
                signer: &signer,
                sender: &sender_hi,
                nonce_lane: &mut nonce_lane,
                allowlist: &al,
                factory: crate::market::V3_FACTORY_ADDRESS,
                fee_tiers: vec![500],
                eth_usd: 2500.0,
                max_fee_per_gas: 200_000_000,
                max_priority_fee_per_gas: 10_000_000,
                receipt_poll_attempts: 1,
                receipt_poll_interval: Duration::from_millis(0),
            }),
            sol: None,
        };
        let out_hi = ExecutionAdapter::execute_order(
            &conn,
            &base_req(Network::Arbitrum, Mode::Live, "arb-hi-impact"),
            &mut ctx_hi,
        );
        assert!(!out_hi.filled);
        assert_eq!(out_hi.order_state, Some(OrderState::Cancelled));
        assert!(
            matches!(
                out_hi.gate_code.as_deref(),
                Some("PRICE_IMPACT_TOO_HIGH") | Some("FEED_QUOTE_DEVIATION")
            ),
            "expected Final impact/deviation rejection, got {:?}",
            out_hi.gate_code
        );

        // 4) Arbitrum BROADCAST_UNCERTAIN preserves raw_hash in tx_hash and reader fails closed
        let sender_unc = MockSender {
            reader: &reader,
            tx_hash: B256::repeat_byte(0x44),
            succeed_on_chain: false,
            fail_broadcast: true,
            debit_token: usdt,
            credit_token: weth,
            debit_amt: raw_from_units(100.0, 6),
            credit_amt: raw_from_units(0.04, 18),
        };
        let mut ctx_unc = ExecutionContext::<MockSolTransport> {
            arb: Some(ArbitrumLiveContext {
                reader: &reader,
                signer: &signer,
                sender: &sender_unc,
                nonce_lane: &mut nonce_lane,
                allowlist: &al,
                factory: crate::market::V3_FACTORY_ADDRESS,
                fee_tiers: vec![500],
                eth_usd: 2500.0,
                max_fee_per_gas: 200_000_000,
                max_priority_fee_per_gas: 10_000_000,
                receipt_poll_attempts: 1,
                receipt_poll_interval: Duration::from_millis(0),
            }),
            sol: None,
        };
        let out_unc = ExecutionAdapter::execute_order(
            &conn,
            &base_req(Network::Arbitrum, Mode::Live, "arb-uncertain"),
            &mut ctx_unc,
        );
        assert!(!out_unc.filled);
        assert_eq!(out_unc.order_state, Some(OrderState::Unknown));
        assert!(out_unc.tx_hash.is_some(), "raw_hash must be preserved on BROADCAST_UNCERTAIN");
        let arb_reader = V4OrderChainReader::<MockSolTransport>::new(Some(&reader), None);
        let no_hash_unknown = OrderRow {
            id: "ord-unk-nohash".to_string(),
            client_order_id: "cid-unk-nohash".to_string(),
            network: "arbitrum".to_string(),
            pair: "ETH-USDT".to_string(),
            side: "BUY".to_string(),
            status: "UNKNOWN".to_string(),
            amount_in: "100".to_string(),
            min_amount_out: "1".to_string(),
            amount_out: None,
            tx_hash: None,
            fee_tier: None,
            nonce: None,
            last_valid_block_height: None,
            error_code: None,
            error_message: None,
            created_ms: 1,
            updated_ms: 1,
        };
        assert!(matches!(
            arb_reader.inspect_order(&no_hash_unknown),
            OrderChainStatus::Unknown { .. }
        ));
    }

    #[test]
    fn live_solana_exit_and_spl_balance_guards() {
        let conn = db::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        let al = sol_allowlist();
        let kp = test_solana_keypair();
        let transport_arc = Arc::new(MockSolTransport::new(
            "So11111111111111111111111111111111111111112",
            "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB",
        ));
        let shared_transport = SharedMockSol(Arc::clone(&transport_arc));
        let client = SolanaChainClient::new(
            vec![SolanaRpcEndpoint {
                label: "mock".to_string(),
                url: "https://mock-solana-rpc.local".to_string(),
            }],
            shared_transport.clone(),
        )
        .unwrap();

        let mut ctx = ExecutionContext {
            arb: None,
            sol: Some(SolanaLiveContext {
                client: &client,
                transport: &shared_transport,
                keypair: &kp,
                allowlist: &al,
                jupiter_base_url: "https://mock-jup.local".to_string(),
                jito_enabled: false,
                jito_url: None,
                jito_tip_lamports: None,
                cu_price_micro_lamports: Some(10_000),
                sol_usd: 200.0,
                receipt_poll_attempts: 1,
                receipt_poll_interval: Duration::from_millis(0),
            }),
        };

        // 1) Successful Solana LIVE EXIT (WSOL -> USDT)
        let mut exit_ok = base_req(Network::Solana, Mode::Live, "sol-exit-ok");
        exit_ok.side = ExecSide::Exit;
        exit_ok.intent_type = IntentType::ProtectiveExit;
        exit_ok.base_qty = 0.5;
        exit_ok.notional_usd = 100.0;
        let out_exit = ExecutionAdapter::execute_order(&conn, &exit_ok, &mut ctx);
        assert!(out_exit.filled, "Solana LIVE EXIT failed: {}", out_exit.note);
        assert_eq!(out_exit.order_state, Some(OrderState::Reconciled));
        assert!((out_exit.filled_notional_usd - 100.0).abs() < 1e-6);

        // 2) Pre-swap SPL balance read error fails closed before broadcast
        *transport_arc.fail_spl_read.lock().unwrap() = true;
        let mut exit_read_err = exit_ok.clone();
        exit_read_err.client_order_id = "sol-exit-read-err".to_string();
        let out_read_err = ExecutionAdapter::execute_order(&conn, &exit_read_err, &mut ctx);
        assert!(!out_read_err.filled);
        assert_eq!(out_read_err.order_state, Some(OrderState::Failed));
        assert_eq!(out_read_err.gate_code.as_deref(), Some("SOL_BALANCE_READ_ERROR"));
        *transport_arc.fail_spl_read.lock().unwrap() = false;

        // 3) EXIT with 0 post-confirm USDT delta fails closed as Unknown (BALANCE_MISMATCH)
        *transport_arc.skip_credit_on_send.lock().unwrap() = true;
        let mut exit_mismatch = exit_ok;
        exit_mismatch.client_order_id = "sol-exit-mismatch".to_string();
        let out_mismatch = ExecutionAdapter::execute_order(&conn, &exit_mismatch, &mut ctx);
        assert!(!out_mismatch.filled);
        assert_eq!(out_mismatch.order_state, Some(OrderState::Unknown));
        assert_eq!(out_mismatch.gate_code.as_deref(), Some("BALANCE_MISMATCH"));

        // 4) Whale oversized order ($20,000) on thin NVDAX-USDT pool ($50k depth -> 205 bps > 150 bps) is rejected in PAPER mode!
        let mut whale_paper = base_req(Network::Solana, Mode::Paper, "whale-nvdax-paper");
        whale_paper.pair = "NVDAX-USDT".to_string();
        whale_paper.mid_price = 140.0;
        whale_paper.deployable_usd = 100_000.0;
        whale_paper.notional_usd = 20_000.0;
        let out_whale = ExecutionAdapter::execute_order(&conn, &whale_paper, &mut ctx);
        assert!(
            !out_whale.filled,
            "Oversized whale order on thin NVDAX pool must be blocked by price impact gate"
        );
        assert_eq!(out_whale.gate_code.as_deref(), Some("PRICE_IMPACT_TOO_HIGH"));

        // 5) Solana tokenized equity pair mapping resolves CBBTC, NVDAX, SPCX, ANT cleanly
        assert_eq!(solana_base_token_key_for_pair("CBBTC-USDT"), Some("CBBTC"));
        assert_eq!(solana_base_token_key_for_pair("NVDAX-USDT"), Some("NVDAX"));
        assert_eq!(solana_base_token_key_for_pair("SPCX-USDT"), Some("SPCX"));
        assert_eq!(solana_base_token_key_for_pair("ANT-USDT"), Some("ANT"));
        assert_eq!(solana_base_token_key_for_pair("ETH-USDT"), None);
    }
}
