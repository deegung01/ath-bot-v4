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
//! - Spec rotation §5.2 (Solana DEX): lệnh MUA LIVE cần dữ liệu thanh khoản pool ≥ `$250,000`
//!   (`LOW_POOL_LIQUIDITY`, thiếu dữ liệu cũng từ chối — fail-closed) và price-impact ≤ `50 bps`
//!   (`PRICE_IMPACT_TOO_HIGH`); lệnh thoát PHÒNG VỆ bị revert do trượt giá được leo thang
//!   `50 → 100 → 200 bps` tối đa 3 lần ([`ProtectiveExitEscalation`]) — mỗi lần là MỘT order mới, chỉ
//!   sau khi order trước CHẮC CHẮN không khớp (không bao giờ retry khi trạng thái là "có thể đã ghi ra chain").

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
    /// An toàn khớp lệnh trên Solana DEX (spec §5.2): thanh khoản pool đã đọc + hai ngưỡng. Mặc định
    /// `pool_liquidity_usd = None` ⇒ lệnh MUA LIVE trên Solana bị từ chối `LOW_POOL_LIQUIDITY` (fail-closed).
    pub dex: DexSafetyInput,
}

/// Ngưỡng thanh khoản pool tối thiểu cho lệnh MUA trên Solana DEX — `$250,000` (spec §5.2).
pub const DEFAULT_MIN_POOL_LIQUIDITY_USD: f64 = 250_000.0;
/// Trần price-impact tối đa cho lệnh MUA trên Solana DEX — `50 bps` (spec §5.2).
pub const DEFAULT_MAX_PRICE_IMPACT_BPS: f64 = 50.0;
/// Trần ABSOLUTE của `max_price_impact_bps` khi đọc env: không được lỏng hơn mức hard-code cũ (150 bps).
pub const MAX_PRICE_IMPACT_BPS_CEILING: f64 = 150.0;

/// Dữ liệu + ngưỡng an toàn DEX đi kèm MỖI lệnh (mặc định đúng spec §5.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DexSafetyInput {
    /// Thanh khoản USD của pool giàu nhất của cặp (DexScreener) do tầng gọi đọc về. `None` = KHÔNG có dữ liệu.
    pub pool_liquidity_usd: Option<f64>,
    pub min_pool_liquidity_usd: f64,
    pub max_price_impact_bps: f64,
}

impl Default for DexSafetyInput {
    fn default() -> Self {
        Self {
            pool_liquidity_usd: None,
            min_pool_liquidity_usd: DEFAULT_MIN_POOL_LIQUIDITY_USD,
            max_price_impact_bps: DEFAULT_MAX_PRICE_IMPACT_BPS,
        }
    }
}

impl DexSafetyInput {
    /// Đọc override từ env qua `get` (`MIN_POOL_LIQUIDITY_USD` > 0, `MAX_PRICE_IMPACT_BPS` trong `1..=150`).
    /// Giá trị thiếu/lạ/`NaN`/`<= 0` ⇒ giữ mặc định — không bao giờ vô hiệu hoá cổng bằng env hỏng.
    pub fn from_env_with(mut self, mut get: impl FnMut(&str) -> Option<f64>) -> Self {
        if let Some(v) = get("MIN_POOL_LIQUIDITY_USD").filter(|v| v.is_finite() && *v > 0.0) {
            self.min_pool_liquidity_usd = v;
        }
        if let Some(v) = get("MAX_PRICE_IMPACT_BPS").filter(|v| v.is_finite()) {
            self.max_price_impact_bps = v.clamp(1.0, MAX_PRICE_IMPACT_BPS_CEILING);
        }
        self
    }

    /// Trần impact (bps) áp cho lệnh MUA trên Solana; mọi lệnh khác giữ trần cũ 150 bps của cổng.
    pub fn buy_impact_cap_bps(&self, network: Network, side: ExecSide) -> f64 {
        if network.is_solana() && side == ExecSide::Buy {
            if self.max_price_impact_bps.is_finite() {
                self.max_price_impact_bps.clamp(1.0, MAX_PRICE_IMPACT_BPS_CEILING)
            } else {
                DEFAULT_MAX_PRICE_IMPACT_BPS
            }
        } else {
            MAX_PRICE_IMPACT_BPS_CEILING
        }
    }
}

/// Cổng thanh khoản cho lệnh MUA trên Solana DEX — **fail-closed**: thiếu dữ liệu (`None`), số không hợp
/// lệ, hoặc dưới ngưỡng ⇒ từ chối `LOW_POOL_LIQUIDITY` (bỏ lệnh, giữ tiền USDT).
pub fn check_pool_liquidity(
    pool_liquidity_usd: Option<f64>,
    min_usd: f64,
) -> Result<(), (&'static str, String)> {
    let min = if min_usd.is_finite() && min_usd > 0.0 {
        min_usd
    } else {
        DEFAULT_MIN_POOL_LIQUIDITY_USD
    };
    match pool_liquidity_usd {
        Some(usd) if usd.is_finite() && usd >= min => Ok(()),
        Some(usd) if usd.is_finite() => Err((
            "LOW_POOL_LIQUIDITY",
            format!("pool liquidity ${usd:.0} < ngưỡng ${min:.0} — bỏ lệnh mua, giữ USDT"),
        )),
        Some(_) => Err((
            "LOW_POOL_LIQUIDITY",
            "thanh khoản pool không hợp lệ (NaN/∞) — bỏ lệnh mua, giữ USDT".to_string(),
        )),
        None => Err((
            "LOW_POOL_LIQUIDITY",
            "THIẾU dữ liệu thanh khoản pool (không đọc được DexScreener) — bỏ lệnh mua, giữ USDT".to_string(),
        )),
    }
}

/// Trần trượt giá tuyệt đối của MỘT lệnh thoát (trùng `slippage.max_bps` của PROTECTIVE trong cổng).
pub const PROTECTIVE_EXIT_SLIPPAGE_HARD_CAP_BPS: f64 = 250.0;

/// Chính sách leo thang trượt giá cho lệnh thoát PHÒNG VỆ trên Solana (spec §5.2): `50 → 100 → 200 bps`,
/// tối đa 3 lần thử, mỗi lần cách nhau 3 giây.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProtectiveExitEscalation {
    /// Trần trượt giá của lần thử 1, 2, 3 (bps).
    pub steps_bps: [f64; 3],
    /// Khoảng nghỉ giữa hai lần thử.
    pub interval: Duration,
}

impl Default for ProtectiveExitEscalation {
    fn default() -> Self {
        Self {
            steps_bps: [50.0, 100.0, 200.0],
            interval: Duration::from_secs(3),
        }
    }
}

impl ProtectiveExitEscalation {
    /// Số lần thử tối đa (kể cả lần đầu).
    pub const MAX_ATTEMPTS: usize = 3;

    /// Bậc thang trượt giá của 3 lần thử, với `first_bps` là trần CHÍNH CHÍNH chiến lược yêu cầu cho lần
    /// đầu (lần đầu KHÔNG bị nới): mỗi bậc sau không THẤP hơn bậc trước và không vượt trần cứng
    /// [`PROTECTIVE_EXIT_SLIPPAGE_HARD_CAP_BPS`]. `first_bps = 50` ⇒ đúng `50 → 100 → 200`.
    pub fn ladder(&self, first_bps: f64) -> [f64; 3] {
        let cap = PROTECTIVE_EXIT_SLIPPAGE_HARD_CAP_BPS;
        let first = if first_bps.is_finite() && first_bps > 0.0 {
            first_bps.min(cap)
        } else {
            self.steps_bps[0]
        };
        let mut out = [first; 3];
        for idx in 1..Self::MAX_ATTEMPTS {
            out[idx] = self.steps_bps[idx].max(out[idx - 1]).min(cap);
        }
        out
    }
}

/// Một lần thử thoát phòng vệ (để ghi event/audit).
#[derive(Debug, Clone, PartialEq)]
pub struct ProtectiveExitAttempt {
    /// Thứ tự lần thử, bắt đầu từ 0.
    pub attempt: usize,
    pub slippage_bps: f64,
    pub gate_code: Option<String>,
    pub filled: bool,
}

/// Lần thử thoát phòng vệ thất bại có được leo thang trượt giá hay không (spec §5.2 — "bị revert do
/// trượt giá"): CHỈ khi order **chắc chắn KHÔNG khớp** (trạng thái cuối Failed/Expired/Cancelled hoặc bị
/// chặn trước khi lập order) VÀ lý do thuộc họ trượt giá/quote tạm thời. Trạng thái "có thể đã ghi ra
/// chain" (`Unknown`, `Broadcast`, `Signed`…), hết gas, hoặc lỗi cấu trúc ⇒ TUYỆT ĐỐI không thử lại.
pub fn is_slippage_escalatable_failure(gate_code: Option<&str>, order_state: Option<OrderState>) -> bool {
    let Some(code) = gate_code else {
        return false;
    };
    let definitely_not_executed = matches!(
        order_state,
        None | Some(OrderState::Failed | OrderState::Expired | OrderState::Cancelled)
    );
    definitely_not_executed
        && matches!(
            code,
            "SOLANA_TX_FAILED"
                | "TX_EXPIRED"
                | "PRICE_IMPACT_TOO_HIGH"
                | "FEED_QUOTE_DEVIATION"
                | "STALE_QUOTE"
                | "SLIPPAGE_TOO_TIGHT"
                | "ZERO_LIQUIDITY"
                | "QUOTE_ERROR"
                | "NO_POOL"
                | "SIMULATION_FAILED"
                | "JUPITER_QUOTE_ERROR"
                | "JUPITER_SWAP_ERROR"
                | "SIGN_ERROR"
                | "SOL_RESERVE_CHECK_FAILED"
        )
}

/// Thực hiện lệnh thoát PHÒNG VỆ trên Solana với leo thang trượt giá (spec §5.2). `exec` chạy MỖI lần thử
/// (nhận request đã có trượt giá + `client_order_id` riêng cho lần thử). Chỉ áp cho lệnh THOÁT
/// `ProtectiveExit` trên Solana — mọi lệnh khác chạy đúng MỘT lần như cũ.
pub fn run_protective_exit_with_escalation<F>(
    first_request: &OrderExecRequest,
    policy: ProtectiveExitEscalation,
    mut exec: F,
) -> (OrderExecOutcome, Vec<ProtectiveExitAttempt>)
where
    F: FnMut(&OrderExecRequest) -> OrderExecOutcome,
{
    let applicable = first_request.network.is_solana()
        && first_request.side == ExecSide::Exit
        && first_request.intent_type == IntentType::ProtectiveExit;
    let ladder = policy.ladder(first_request.max_slippage_bps);
    let mut attempts = Vec::with_capacity(ProtectiveExitEscalation::MAX_ATTEMPTS);

    let mut outcome = exec(first_request);
    attempts.push(ProtectiveExitAttempt {
        attempt: 0,
        slippage_bps: ladder[0],
        gate_code: outcome.gate_code.clone(),
        filled: outcome.filled,
    });
    if !applicable {
        return (outcome, attempts);
    }

    for attempt in 1..ProtectiveExitEscalation::MAX_ATTEMPTS {
        if outcome.filled
            || !is_slippage_escalatable_failure(
                outcome.gate_code.as_deref(),
                outcome.order_state,
            )
        {
            break;
        }
        if !policy.interval.is_zero() {
            std::thread::sleep(policy.interval);
        }
        let mut req = first_request.clone();
        req.client_order_id = format!("{}-ESCAL{attempt}", first_request.client_order_id);
        req.max_slippage_bps = ladder[attempt];
        outcome = exec(&req);
        attempts.push(ProtectiveExitAttempt {
            attempt,
            slippage_bps: ladder[attempt],
            gate_code: outcome.gate_code.clone(),
            filled: outcome.filled,
        });
    }
    (outcome, attempts)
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
        if !req.notional_usd.is_finite()
            || !req.base_qty.is_finite()
            || !req.mid_price.is_finite()
            || !req.max_slippage_bps.is_finite()
            || !req.max_gas_usd.is_finite()
            || !req.deployable_usd.is_finite()
        {
            return rejected_outcome(
                "BAD_AMOUNT",
                format!(
                    "non-finite request field (notional={}, base_qty={}, mid={}, slippage={}, gas={}, deployable={})",
                    req.notional_usd,
                    req.base_qty,
                    req.mid_price,
                    req.max_slippage_bps,
                    req.max_gas_usd,
                    req.deployable_usd
                ),
            );
        }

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

        // Feed không đồng thuận/không xác minh được ⇒ fail-closed NGAY cho lệnh thường, không bịa
        // deviation giả. PROTECTIVE_EXIT (thoát khẩn cấp) vẫn được ưu tiên thoát với trần nới x3.
        if !req.feed_agreed && req.intent_type != IntentType::ProtectiveExit {
            let detail = if req.feed_deviation_bps.is_finite() && req.feed_deviation_bps >= 0.0 {
                format!(
                    "feed chưa đồng thuận hoặc không xác minh được (agreed=false, deviation={:.1} bps)",
                    req.feed_deviation_bps
                )
            } else {
                "feed chưa đồng thuận hoặc không xác minh được (agreed=false, deviation không rõ)"
                    .to_string()
            };
            return rejected_outcome("FEED_QUOTE_DEVIATION", detail);
        }

        // 3. Preliminary gates (using reference price / feed checks before quoting on-chain)
        let est_gas_usd = if req.network.is_solana() { 0.01 } else { 0.05 };
        let notional_ref = if req.side == ExecSide::Buy {
            req.notional_usd.max(0.0)
        } else {
            (req.base_qty * req.mid_price).max(0.0)
        };
        let prelim_feed_dev = if req.feed_agreed {
            req.feed_deviation_bps
        } else if req.feed_deviation_bps.is_finite() && req.feed_deviation_bps >= 0.0 {
            req.feed_deviation_bps
        } else {
            0.0
        };
        let prelim_input = match build_gate_input(
            req,
            notional_ref,
            est_gas_usd,
            0.0,
            prelim_feed_dev,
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
        ) {
            Ok(input) => input,
            Err(err) => return rejected_outcome("BAD_AMOUNT", err),
        };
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
) -> Result<GateInput, String> {
    let breaker_active = breaker_blocks(&req.breaker, req.intent_type);
    let side = match req.side {
        ExecSide::Buy => Side::Buy,
        ExecSide::Exit => Side::Sell,
    };
    let base_scale = match req.pair.as_str() {
        "BTC-USDT" | "CBBTC-USDT" | "NVDAX-USDT" | "SPCX-USDT" | "ANT-USDT" | "AAPLX-USDT"
        | "MSFTX-USDT" | "TSLAX-USDT" | "GOOGLX-USDT" | "AMZNX-USDT" | "METAX-USDT"
        | "SPYX-USDT" | "QQQX-USDT" | "COINX-USDT" | "MSTRX-USDT" | "GLDX-USDT"
        | "CRCLX-USDT" => 1e8,
        "SOL-USDT" => 1e9,
        _ => 1e18,
    };
    let amount_in_raw = match amount_in_raw_override {
        Some(v) => v,
        None => {
            let raw = if req.side == ExecSide::Buy {
                notional_usd * 1e6
            } else {
                req.base_qty * base_scale
            };
            checked_amount_to_u128(raw, "amount_in_raw")?
        }
    };
    let amount_out_raw = if req.side == ExecSide::Buy && req.mid_price > 0.0 {
        checked_amount_to_u128(
            (notional_usd / req.mid_price) * base_scale,
            "amount_out_raw_buy",
        )?
        .max(1)
    } else {
        checked_amount_to_u128(
            req.base_qty * req.mid_price * 1e6,
            "amount_out_raw_exit",
        )?
        .max(1)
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
    let max_feed_deviation_bps = if req.max_feed_deviation_bps.is_finite() {
        req.max_feed_deviation_bps.clamp(10.0, 5_000.0)
    } else {
        10.0
    };
    Ok(GateInput {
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
            deployable_usd: req.deployable_usd,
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
            // Lệnh MUA trên Solana: trần 50 bps mặc định (spec §5.2); lệnh khác giữ trần cũ 150 bps.
            max_price_impact_bps: req.dex.buy_impact_cap_bps(req.network, req.side),
            max_feed_deviation_bps,
            max_gas_bps_of_notional: if req.max_gas_usd > 0.0 && notional_usd > 0.0 {
                ((req.max_gas_usd / notional_usd) * 10_000.0).max(50.0)
            } else {
                200.0
            },
            min_net_profit_bps: 15.0,
            max_price_impact_bps_protective: 450.0,
            max_feed_deviation_bps_protective: max_feed_deviation_bps * 3.0,
        },
    })
}

/// Reference pool liquidity depth (USD) used for realistic `MODE=PAPER` price-impact simulation.
pub fn reference_pool_depth_usd(canonical_pair: &str) -> f64 {
    match canonical_pair {
        "NVDAX-USDT" | "SPCX-USDT" | "ANT-USDT" | "AAPLX-USDT" | "MSFTX-USDT" | "TSLAX-USDT"
        | "GOOGLX-USDT" | "AMZNX-USDT" | "METAX-USDT" | "SPYX-USDT" | "QQQX-USDT"
        | "COINX-USDT" | "MSTRX-USDT" | "GLDX-USDT" | "CRCLX-USDT" => 50_000.0,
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

    let final_input = match build_gate_input(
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
    ) {
        Ok(input) => input,
        Err(err) => return rejected_outcome("BAD_AMOUNT", err),
    };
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
    let final_input = match build_gate_input(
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
    ) {
        Ok(input) => input,
        Err(err) => return rejected_outcome("BAD_AMOUNT", err),
    };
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
        .cloned()
        .ok_or_else(|| {
            "TOKEN_NOT_ALLOWED: missing tradable USDT0/USDT in Arbitrum allowlist".to_string()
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

fn checked_amount_to_u128(value: f64, label: &str) -> Result<u128, String> {
    if !value.is_finite() || value < 0.0 || value >= u128::MAX as f64 {
        return Err(format!(
            "BAD_AMOUNT: {label} must be finite, non-negative and <= u128::MAX (got {value})"
        ));
    }
    Ok(value.round() as u128)
}

fn checked_amount_to_u64(value: f64, label: &str) -> Result<u64, String> {
    if !value.is_finite() || value < 0.0 || value >= u64::MAX as f64 {
        return Err(format!(
            "BAD_AMOUNT: {label} must be finite, non-negative and <= u64::MAX (got {value})"
        ));
    }
    Ok(value.floor() as u64)
}

fn checked_round_i64(value: f64, label: &str) -> Result<i64, String> {
    if !value.is_finite() || value <= i64::MIN as f64 || value >= i64::MAX as f64 {
        return Err(format!(
            "BAD_AMOUNT: {label} must be finite and in i64 range (got {value})"
        ));
    }
    Ok(value.round() as i64)
}

fn checked_raw_from_units(amount: f64, decimals: u8, label: &str) -> Result<U256, String> {
    if !amount.is_finite() || amount < 0.0 {
        return Err(format!(
            "BAD_AMOUNT: {label} must be finite and non-negative (got {amount})"
        ));
    }
    let scaled = (amount * 10f64.powi(i32::from(decimals))).floor();
    if !scaled.is_finite() || scaled < 0.0 || scaled >= u128::MAX as f64 {
        return Err(format!(
            "BAD_AMOUNT: {label} overflows u128 at {decimals} decimals (got {amount})"
        ));
    }
    Ok(U256::from(scaled as u128))
}

#[cfg(test)]
fn raw_from_units(amount: f64, decimals: u8) -> U256 {
    checked_raw_from_units(amount, decimals, "test").unwrap()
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

    let slippage_bps = match checked_round_i64(req.max_slippage_bps, "max_slippage_bps") {
        Ok(v) => v,
        Err(e) => return rejected_outcome("BAD_AMOUNT", e),
    };

    let (token_in, token_out, amount_in, out_usd_per_unit) = match req.side {
        ExecSide::Buy => {
            let amount_in = match checked_raw_from_units(
                req.notional_usd,
                usd.decimals,
                "arbitrum buy amount_in",
            ) {
                Ok(v) => v,
                Err(e) => return rejected_outcome("BAD_AMOUNT", e),
            };
            (usd.clone(), base.clone(), amount_in, req.mid_price)
        }
        ExecSide::Exit => {
            let amount_in = match checked_raw_from_units(
                req.base_qty,
                base.decimals,
                "arbitrum exit amount_in",
            ) {
                Ok(v) => v,
                Err(e) => return rejected_outcome("BAD_AMOUNT", e),
            };
            (base.clone(), usd.clone(), amount_in, 1.0)
        }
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

    // Approve đúng bằng amount_in của lệnh (không nhân đôi, không sàn $50).
    let approve_cap = amount_in;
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
        slippage_bps,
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
    let final_input = match build_gate_input(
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
    ) {
        Ok(input) => input,
        Err(err) => {
            let patch = OrderPatch {
                error_code: Some("BAD_AMOUNT".to_string()),
                error_message: Some(err.clone()),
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
                gate_code: Some("BAD_AMOUNT".to_string()),
                note: err,
            };
        }
    };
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
        "AAPLX-USDT" => Some("AAPLX"),
        "MSFTX-USDT" => Some("MSFTX"),
        "TSLAX-USDT" => Some("TSLAX"),
        "GOOGLX-USDT" => Some("GOOGLX"),
        "AMZNX-USDT" => Some("AMZNX"),
        "METAX-USDT" => Some("METAX"),
        "SPYX-USDT" => Some("SPYX"),
        "QQQX-USDT" => Some("QQQX"),
        "COINX-USDT" => Some("COINX"),
        "MSTRX-USDT" => Some("MSTRX"),
        "GLDX-USDT" => Some("GLDX"),
        "CRCLX-USDT" => Some("CRCLX"),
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

    // Fail-closed anti-spoofing: the allowlist entry's mint MUST match the canonical hardcoded
    // mint for this pair. A tampered/corrupted allowlist token map must never reach quote/sign.
    let Some(canonical_mint) = crate::feeds::solana_mint_for_pair(canonical_pair) else {
        return rejected_outcome(
            "TOKEN_NOT_ALLOWED",
            format!("Solana canonical mint missing for pair `{canonical_pair}`"),
        );
    };
    if base_tok.mint != canonical_mint {
        return rejected_outcome(
            "TOKEN_NOT_ALLOWED",
            format!(
                "Solana allowlist mint mismatch for {base_key} ({canonical_pair}): allowlist={} expected={canonical_mint} — refusing to trade",
                base_tok.mint
            ),
        );
    }

    // Spec §5.2 — cổng thanh khoản cho lệnh MUA: THIẾU dữ liệu hoặc pool quá mỏng ⇒ từ chối TRƯỚC khi lập
    // order/quote/sign (bỏ lệnh, giữ tiền USDT). Fail-closed: `None` cũng bị từ chối.
    if req.side == ExecSide::Buy {
        if let Err((code, detail)) =
            check_pool_liquidity(req.dex.pool_liquidity_usd, req.dex.min_pool_liquidity_usd)
        {
            tracing::warn!(
                pair = canonical_pair,
                code,
                note = %detail,
                "Solana BUY rejected by pool-liquidity guard — holding USDT"
            );
            return rejected_outcome(code, detail);
        }
    }

    let (token_in, token_out, amount_in_u64) = match req.side {
        ExecSide::Buy => {
            let raw = req.notional_usd * 10f64.powi(i32::from(usd.decimals));
            let amount = match checked_amount_to_u64(raw, "solana buy amount_in") {
                Ok(v) => v,
                Err(e) => return rejected_outcome("BAD_AMOUNT", e),
            };
            (usd.clone(), base_tok.clone(), amount)
        }
        ExecSide::Exit => {
            let raw = req.base_qty * 10f64.powi(i32::from(base_tok.decimals));
            let amount = match checked_amount_to_u64(raw, "solana exit amount_in") {
                Ok(v) => v,
                Err(e) => return rejected_outcome("BAD_AMOUNT", e),
            };
            (base_tok.clone(), usd.clone(), amount)
        }
    };
    if amount_in_u64 == 0 {
        return rejected_outcome("BAD_AMOUNT", "Solana amount_in rounded to zero".to_string());
    }

    let wallet_pubkey = sol.keypair.pubkey_base58();
    let slippage_bps = if req.max_slippage_bps.is_finite() {
        req.max_slippage_bps.round().clamp(1.0, 250.0) as u32
    } else {
        return rejected_outcome(
            "BAD_AMOUNT",
            format!("non-finite max_slippage_bps: {}", req.max_slippage_bps),
        );
    };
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

    // Spec §5.2 — trần price-impact (mặc định 50 bps) cho lệnh MUA: vượt ⇒ huỷ TRƯỚC khi dựng/ký tx.
    // (`!(a <= cap)` nên impact NaN/∞ cũng bị từ chối — fail-closed.)
    let impact_bps = quote.price_impact_pct.abs() * 10_000.0;
    if req.side == ExecSide::Buy && !(impact_bps <= req.dex.buy_impact_cap_bps(req.network, req.side)) {
        let cap = req.dex.buy_impact_cap_bps(req.network, req.side);
        let detail = format!("{:.1} bps > {} bps", impact_bps, cap);
        let patch = OrderPatch {
            error_code: Some("PRICE_IMPACT_TOO_HIGH".to_string()),
            error_message: Some(detail.clone()),
            ..Default::default()
        };
        let _ = transition_order(conn, &order_id, OrderState::Cancelled, &patch, req.now_ms);
        tracing::warn!(
            pair = canonical_pair,
            impact_bps,
            cap,
            "Solana BUY rejected: PRICE_IMPACT_TOO_HIGH — holding USDT"
        );
        return OrderExecOutcome {
            filled: false,
            order_id: Some(order_id),
            order_state: Some(OrderState::Cancelled),
            tx_hash: None,
            fill_price: 0.0,
            filled_base_qty: 0.0,
            filled_notional_usd: 0.0,
            gas_usd: est_gas_usd,
            gate_code: Some("PRICE_IMPACT_TOO_HIGH".to_string()),
            note: detail,
        };
    }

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
    // Vị thế SOL-USDT legacy có thể đang giữ native SOL (WSOL ATA = 0): khi SELL và ATA không đủ,
    // bật wrapAndUnwrapSol để Jupiter wrap native SOL trước khi bán. BUY/lệnh khác giữ false.
    let wrap_and_unwrap_sol =
        if req.side == ExecSide::Exit && token_in.key.eq_ignore_ascii_case("WSOL") {
            match sol
                .client
                .get_spl_token_balance(&wallet_pubkey, &token_in.mint)
            {
                Ok(wsol_ata) => wsol_ata < amount_in_u64,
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
            }
        } else {
            false
        };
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
        wrap_and_unwrap_sol,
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
    // Thanh khoản thật (USD) khi tầng gọi đã đọc được; lệnh thoát không cần ⇒ giữ giá trị chỗ > 0 cũ.
    let pool_liquidity = req
        .dex
        .pool_liquidity_usd
        .filter(|v| v.is_finite() && *v > 0.0)
        .and_then(|v| {
            let rounded = v.round();
            if rounded.is_finite() && rounded < i64::MAX as f64 {
                u128::try_from(rounded as i64).ok()
            } else {
                None
            }
        })
        .unwrap_or(1);
    let sol_quote_input = QuoteInput {
        pool: Address::ZERO,
        fee: 2500,
        amount_out: u128::from(quote.out_amount),
        gas_estimate: u128::from(sim_units.unwrap_or(SOLANA_DEFAULT_SWAP_COMPUTE_UNITS)),
        age_ms: 0,
        liquidity: pool_liquidity,
        price_impact_bps: impact_bps,
        feed_quote_deviation_bps: feed_quote_dev_bps,
    };
    let final_input = match build_gate_input(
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
    ) {
        Ok(input) => input,
        Err(err) => {
            let patch = OrderPatch {
                error_code: Some("BAD_AMOUNT".to_string()),
                error_message: Some(err.clone()),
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
                gate_code: Some("BAD_AMOUNT".to_string()),
                note: err,
            };
        }
    };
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
            // Không bao giờ fallback về `quote.out_amount`: nếu không đọc được số dư SPL sau swap
            // hoặc delta thực nhận == 0 (cả BUY lẫn EXIT, kể cả WSOL trong SPL ATA), chuyển order
            // sang UNKNOWN + BALANCE_MISMATCH và trả `filled: false` để worker không ghi vị thế ảo.
            let read_after = sol
                .client
                .get_spl_token_balance(&wallet_pubkey, &token_out.mint);
            let out_units = match read_after {
                Ok(after_out) => {
                    let actual_out = after_out.saturating_sub(before_out);
                    if actual_out > 0 {
                        Ok(actual_out)
                    } else {
                        Err(format!(
                            "Solana {} confirmed on-chain ({sig}) but {} SPL balance did not increase (before={before_out}, after={after_out})",
                            req.side.as_str(),
                            token_out.key
                        ))
                    }
                }
                Err(err) => Err(format!(
                    "Solana {} confirmed on-chain ({sig}) but reading {} SPL balance failed: {err}",
                    req.side.as_str(),
                    token_out.key
                )),
            };
            let out_units = match out_units {
                Ok(v) => v,
                Err(msg) => {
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
                }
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
        fail_spl_read_after_send: Mutex<bool>,
        sends: Mutex<usize>,
        skip_credit_on_send: Mutex<bool>,
        last_quote_output_mint: Mutex<String>,
        last_quote_out_amount: Mutex<u64>,
        /// `priceImpactPct` Jupiter trả về (tỉ số: `0.0005` = 5 bps) — test của cổng impact ghi đè.
        quote_price_impact_pct: Mutex<f64>,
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
                fail_spl_read_after_send: Mutex::new(false),
                sends: Mutex::new(0),
                skip_credit_on_send: Mutex::new(false),
                last_quote_output_mint: Mutex::new(wsol_mint.to_string()),
                last_quote_out_amount: Mutex::new(500_000_000),
                quote_price_impact_pct: Mutex::new(0.0005),
            }
        }
    }

    impl SolanaTransport for MockSolTransport {
        fn get_json(&self, url: &str) -> Result<SolanaHttpResponse, String> {
            if url.contains("/v6/quote") {
                let price_impact_pct = *self.quote_price_impact_pct.lock().unwrap();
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
                            "priceImpactPct": price_impact_pct.to_string()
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
                        "priceImpactPct": price_impact_pct.to_string()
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
            if method == "getTokenAccountsByOwner"
                && (*self.fail_spl_read.lock().unwrap()
                    || (*self.fail_spl_read_after_send.lock().unwrap()
                        && *self.sends.lock().unwrap() > 0))
            {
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
                    *self.sends.lock().unwrap() += 1;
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
                "ANT": { "mint": "ANTBTZQ1EUuTxUs3tfeampxdqTWPHmwyJmcWj4xoAyNe", "decimals": 8, "tradable": true, "pricing": "ant" },
                "AAPLX": { "mint": "XsbEhLAtcf6HdfpFZ5xEMdqW8nfAvcsP5bdudRLJzJp", "decimals": 8, "tradable": true, "pricing": "aaplx" },
                "MSFTX": { "mint": "XspzcW1PRtgf6Wj92HCiZdjzKCyFekVD8P5Ueh3dRMX", "decimals": 8, "tradable": true, "pricing": "msftx" },
                "TSLAX": { "mint": "XsDoVfqeBukxuZHWhdvWHBhgEHjGNst4MLodqsJHzoB", "decimals": 8, "tradable": true, "pricing": "tslax" },
                "GOOGLX": { "mint": "XsCPL9dNWBMvFtTmwcCA5v3xWPSMEBCszbQdiLLq6aN", "decimals": 8, "tradable": true, "pricing": "googlx" },
                "AMZNX": { "mint": "Xs3eBt7uRfJX8QUs4suhyU8p2M6DoUDrJyWBa8LLZsg", "decimals": 8, "tradable": true, "pricing": "amznx" },
                "METAX": { "mint": "Xsa62P5mvPszXL1krVUnU5ar38bBSVcWAB6fmPCo5Zu", "decimals": 8, "tradable": true, "pricing": "metax" },
                "SPYX": { "mint": "XsoCS1TfEyfFhfvj8EtZ528L3CaKBDBRqRapnBbDF2W", "decimals": 8, "tradable": true, "pricing": "spyx" },
                "QQQX": { "mint": "Xs8S1uUs1zvS2p7iwtsG3b6fkhpvmwz4GYU3gWAmWHZ", "decimals": 8, "tradable": true, "pricing": "qqqx" },
                "COINX": { "mint": "Xs7ZdzSHLU9ftNJsii5fCeJhoRWSC32SQGzGQtePxNu", "decimals": 8, "tradable": true, "pricing": "coinx" },
                "MSTRX": { "mint": "XsP7xzNPvEHS1m6qfanPUGjNmdnmsLKEoNAnHjdxxyZ", "decimals": 8, "tradable": true, "pricing": "mstrx" },
                "GLDX": { "mint": "Xsv9hRk1z5ystj9MhnA7Lq4vjSsLwzL2nxrwmwtD3re", "decimals": 8, "tradable": true, "pricing": "gldx" },
                "CRCLX": { "mint": "XsueG8BtpquVJX9LVLLEGuViXUungE6WmK5YZ3p3bd1", "decimals": 8, "tradable": true, "pricing": "crclx" }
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
            dex: DexSafetyInput {
                // Fixture mặc định: pool đủ sâu ($2M ≥ $250k) để các test LUỒNG KHỚP cũ đi qua cổng mới;
                // test của chính cổng thanh khoản sẽ ghi đè bằng `None` / giá trị thấp.
                pool_liquidity_usd: Some(2_000_000.0),
                ..Default::default()
            },
        }
    }

    // ─────────────────── Spec §5.2: an toàn khớp lệnh trên Solana DEX ───────────────────

    /// Cổng thanh khoản fail-closed: `None` (thiếu dữ liệu) / NaN / dưới ngưỡng ⇒ `LOW_POOL_LIQUIDITY`.
    #[test]
    fn pool_liquidity_guard_is_fail_closed() {
        assert_eq!(check_pool_liquidity(Some(250_000.0), 250_000.0), Ok(()));
        assert_eq!(check_pool_liquidity(Some(2_000_000.0), 250_000.0), Ok(()));
        for (liq, why) in [
            (None, "thiếu dữ liệu"),
            (Some(249_999.99), "dưới ngưỡng"),
            (Some(0.0), "pool rỗng"),
            (Some(-5.0), "số âm"),
            (Some(f64::NAN), "NaN"),
            (Some(f64::INFINITY), "∞"),
        ] {
            let (code, detail) = check_pool_liquidity(liq, 250_000.0).expect_err(why);
            assert_eq!(code, "LOW_POOL_LIQUIDITY", "{why}");
            assert!(!detail.is_empty());
        }
        // Ngưỡng env hỏng (NaN/âm) ⇒ dùng lại mặc định $250k, không tắt cổng.
        let (code, _) = check_pool_liquidity(Some(100_000.0), f64::NAN).expect_err("ngưỡng NaN giữ mặc định");
        assert_eq!(code, "LOW_POOL_LIQUIDITY");
        assert_eq!(check_pool_liquidity(Some(250_000.0), -1.0), Ok(()));
    }

    /// Env override: chỉ nhận trong khoảng hợp lệ; giá trị lạ giữ mặc định; trần không vượt 150 bps.
    #[test]
    fn dex_safety_env_overrides_are_clamped_and_never_disable_guard() {
        let d = DexSafetyInput::default();
        assert_eq!(d.min_pool_liquidity_usd, DEFAULT_MIN_POOL_LIQUIDITY_USD);
        assert_eq!(d.max_price_impact_bps, DEFAULT_MAX_PRICE_IMPACT_BPS);
        assert!(d.pool_liquidity_usd.is_none(), "mặc định KHÔNG có dữ liệu ⇒ LIVE mua bị từ chối");

        let over = DexSafetyInput::default().from_env_with(|key| match key {
            "MIN_POOL_LIQUIDITY_USD" => Some(100_000.0),
            "MAX_PRICE_IMPACT_BPS" => Some(9_999.0),
            _ => None,
        });
        assert_eq!(over.min_pool_liquidity_usd, 100_000.0);
        assert_eq!(over.max_price_impact_bps, MAX_PRICE_IMPACT_BPS_CEILING);

        let bad = DexSafetyInput::default().from_env_with(|key| match key {
            "MIN_POOL_LIQUIDITY_USD" => Some(-1.0),
            "MAX_PRICE_IMPACT_BPS" => Some(f64::NAN),
            _ => None,
        });
        assert_eq!(bad, DexSafetyInput::default(), "env hỏng giữ mặc định");
        let zero_cap = DexSafetyInput::default().from_env_with(|_| Some(0.0));
        assert_eq!(zero_cap.max_price_impact_bps, 1.0, "trần 0 ⇒ kẹp về 1 bps, không tắt cổng");
        assert_eq!(
            zero_cap.min_pool_liquidity_usd, DEFAULT_MIN_POOL_LIQUIDITY_USD,
            "ngưỡng 0/âm không được tắt cổng thanh khoản — giữ mặc định $250k"
        );
        let (code, _) = check_pool_liquidity(Some(1_000.0), 0.0)
            .expect_err("ngưỡng 0 phải lùi về mặc định $250k, không được mở cổng");
        assert_eq!(code, "LOW_POOL_LIQUIDITY");

        // Trần impact chỉ THẮT cho lệnh MUA trên Solana; lệnh thoát và Arbitrum giữ trần cũ.
        let d = DexSafetyInput::default();
        assert_eq!(d.buy_impact_cap_bps(Network::Solana, ExecSide::Buy), 50.0);
        assert_eq!(d.buy_impact_cap_bps(Network::Solana, ExecSide::Exit), MAX_PRICE_IMPACT_BPS_CEILING);
        assert_eq!(d.buy_impact_cap_bps(Network::Arbitrum, ExecSide::Buy), MAX_PRICE_IMPACT_BPS_CEILING);
    }

    /// Solana LIVE MUA: thiếu dữ liệu thanh khoản ⇒ từ chối TRƯỚC khi lập order/quote/sign.
    #[test]
    fn live_solana_buy_without_pool_liquidity_is_rejected_before_quote_or_sign() {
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

        // (a) THIẾU dữ liệu thanh khoản (mặc định) ⇒ LOW_POOL_LIQUIDITY, không lập order, không gọi quote/sign.
        let mut no_data = base_req(Network::Solana, Mode::Live, "sol-buy-no-liq");
        no_data.dex = DexSafetyInput::default();
        let out_none = ExecutionAdapter::execute_order(&conn, &no_data, &mut ctx);
        assert!(!out_none.filled);
        assert_eq!(out_none.gate_code.as_deref(), Some("LOW_POOL_LIQUIDITY"));
        assert!(out_none.note.contains("THIẾU"), "{}", out_none.note);
        assert!(out_none.order_id.is_none(), "phải bị từ chối TRƯỚC khi lập order");
        assert!(db::list_orders(&conn, None, 10).unwrap().is_empty());

        // (b) Pool quá mỏng ($50k < $250k — đúng độ sâu tham chiếu của tokenized stock) ⇒ từ chối.
        let mut thin = base_req(Network::Solana, Mode::Live, "sol-buy-thin");
        thin.dex.pool_liquidity_usd = Some(50_000.0);
        let out_thin = ExecutionAdapter::execute_order(&conn, &thin, &mut ctx);
        assert!(!out_thin.filled);
        assert_eq!(out_thin.gate_code.as_deref(), Some("LOW_POOL_LIQUIDITY"));
        assert!(out_thin.order_id.is_none());
        assert!(db::list_orders(&conn, None, 10).unwrap().is_empty());

        // (c) Đủ thanh khoản (fixture $2M) ⇒ đi tiếp tới Jupiter quote và khớp như cũ.
        let out_ok = ExecutionAdapter::execute_order(&conn, &base_req(Network::Solana, Mode::Live, "sol-buy-liq-ok"), &mut ctx);
        assert!(out_ok.filled, "Solana LIVE mock BUY must reconcile: {}", out_ok.note);
        assert_eq!(out_ok.order_state, Some(OrderState::Reconciled));

        // (d) Lệnh THOÁT không cần dữ liệu thanh khoản (ưu tiên thoát về USDT).
        let mut exit = base_req(Network::Solana, Mode::Live, "sol-exit-no-liq");
        exit.side = ExecSide::Exit;
        exit.intent_type = IntentType::ProtectiveExit;
        exit.base_qty = 0.5;
        exit.dex = DexSafetyInput::default();
        let out_exit = ExecutionAdapter::execute_order(&conn, &exit, &mut ctx);
        assert!(out_exit.filled, "Solana LIVE EXIT failed: {}", out_exit.note);
    }

    /// Solana LIVE MUA với quote bị impact vượt trần ⇒ huỷ TRƯỚC khi dựng/ký tx (PRICE_IMPACT_TOO_HIGH).
    #[test]
    fn live_solana_buy_rejects_high_price_impact_before_sign() {
        let conn = db::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        let al = sol_allowlist();
        let kp = test_solana_keypair();
        let transport_arc = Arc::new(MockSolTransport::new(
            "So11111111111111111111111111111111111111112",
            "Es9vMFrzaCERmJfrF4H2FYD4KCoNkY11McCe8BenwNYB",
        ));
        // priceImpactPct = 0.006 = 0.6 % = 60 bps: vượt trần 50 bps của lệnh MUA, nhưng vẫn trong
        // trần nới ×3 (450 bps) của lệnh THOÁT phòng vệ.
        *transport_arc.quote_price_impact_pct.lock().unwrap() = 0.006;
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

        let out_hi = ExecutionAdapter::execute_order(&conn, &base_req(Network::Solana, Mode::Live, "sol-buy-hi-impact"), &mut ctx);
        assert!(!out_hi.filled);
        assert_eq!(out_hi.gate_code.as_deref(), Some("PRICE_IMPACT_TOO_HIGH"));
        assert_eq!(out_hi.order_state, Some(OrderState::Cancelled));
        assert!(out_hi.tx_hash.is_none(), "KHÔNG được ký/phát tx khi impact vượt trần");
        let row = db::list_orders(&conn, None, 10).unwrap();
        assert_eq!(row.len(), 1);
        assert_eq!(row[0].error_code.as_deref(), Some("PRICE_IMPACT_TOO_HIGH"));

        // Cùng quote đó cho lệnh THOÁT phòng vệ vẫn đi qua (trần impact thoát được nới ×3 như cũ).
        let mut exit = base_req(Network::Solana, Mode::Live, "sol-exit-hi-impact");
        exit.side = ExecSide::Exit;
        exit.intent_type = IntentType::ProtectiveExit;
        exit.base_qty = 0.5;
        let out_exit = ExecutionAdapter::execute_order(&conn, &exit, &mut ctx);
        assert_ne!(out_exit.gate_code.as_deref(), Some("PRICE_IMPACT_TOO_HIGH"), "lệnh thoát không bị chặn bởi trần impact của lệnh mua");
    }

    // ─────────────────── Spec §5.2: leo thang trượt giá cho lệnh thoát phòng vệ ───────────────────

    /// Đúng chuỗi leo thang 50 → 100 → 200 bps, tối đa 3 lần thử, lần sau luôn ≥ lần trước.
    #[test]
    fn protective_exit_escalation_ladder_is_50_100_200() {
        let policy = ProtectiveExitEscalation::default();
        assert_eq!(policy.steps_bps, [50.0, 100.0, 200.0]);
        assert_eq!(policy.interval, Duration::from_secs(3));
        assert_eq!(ProtectiveExitEscalation::MAX_ATTEMPTS, 3);
        assert_eq!(policy.ladder(50.0), [50.0, 100.0, 200.0]);
        // Lần đầu giữ ĐÚNG trần chiến lược (không nới), các bậc sau không thấp hơn bậc trước.
        assert_eq!(policy.ladder(30.0), [30.0, 100.0, 200.0]);
        assert_eq!(policy.ladder(100.0), [100.0, 100.0, 200.0]);
        assert_eq!(policy.ladder(150.0), [150.0, 150.0, 200.0]);
        // Không bao giờ vượt trần cứng 250 bps của cổng PROTECTIVE.
        assert_eq!(policy.ladder(300.0), [250.0, 250.0, 250.0]);
        // Trần chiến lược hỏng ⇒ về đúng bậc thang mặc định.
        assert_eq!(policy.ladder(f64::NAN), [50.0, 100.0, 200.0]);
        assert_eq!(policy.ladder(0.0), [50.0, 100.0, 200.0]);
    }

    /// Chỉ những thất bại "chắc chắn KHÔNG khớp + họ trượt giá/quote tạm thời" mới được leo thang.
    #[test]
    fn protective_exit_escalation_retries_only_definitive_slippage_failures() {
        use OrderState::*;
        for code in ["SOLANA_TX_FAILED", "TX_EXPIRED", "PRICE_IMPACT_TOO_HIGH", "STALE_QUOTE", "SLIPPAGE_TOO_TIGHT"] {
            assert!(is_slippage_escalatable_failure(Some(code), Some(Failed)), "{code}/Failed");
            assert!(is_slippage_escalatable_failure(Some(code), Some(Expired)), "{code}/Expired");
            assert!(is_slippage_escalatable_failure(Some(code), None), "{code} chặn trước khi lập order");
        }
        // "Có thể đã ghi ra chain" ⇒ tuyệt đối không thử lại.
        for code in ["UNKNOWN_TX_STATE", "BROADCAST_UNCERTAIN", "BALANCE_MISMATCH", "SOLANA_TX_FAILED", "PRICE_IMPACT_TOO_HIGH"] {
            assert!(!is_slippage_escalatable_failure(Some(code), Some(Unknown)), "{code}/Unknown");
            assert!(!is_slippage_escalatable_failure(Some(code), Some(Broadcast)), "{code}/Broadcast");
            assert!(!is_slippage_escalatable_failure(Some(code), Some(Signed)), "{code}/Signed");
        }
        // Hết gas / lỗi cấu trúc / đã khớp ⇒ không leo thang.
        for code in [
            "GAS_NOT_READY",
            "INSUFFICIENT_SOL_RESERVE",
            "TOKEN_NOT_ALLOWED",
            "UNSUPPORTED_PAIR",
            "BAD_AMOUNT",
            "NO_PENDING_TX",
            "DUPLICATE_INTENT",
            "DB_ERROR",
            "LIVE_GUARD_BLOCKED",
            "TX_REVERTED",
        ] {
            assert!(!is_slippage_escalatable_failure(Some(code), Some(Failed)), "{code}");
            assert!(!is_slippage_escalatable_failure(Some(code), None), "{code}");
        }
        assert!(!is_slippage_escalatable_failure(None, Some(Failed)));
    }

    /// Lệnh thoát phòng vệ Solana thất bại do trượt giá ⇒ thử lại đúng 50 → 100 → 200 (không quá 3 lần),
    /// mỗi lần là một `client_order_id` riêng; thất bại "không chắc" thì DỪNG ngay sau 1 lần.
    #[test]
    fn protective_exit_runner_escalates_50_100_200_then_stops() {
        let base = base_req(Network::Solana, Mode::Live, "v4-solana-SOL-USDT-42-EXIT");
        let exit_req = OrderExecRequest {
            side: ExecSide::Exit,
            intent_type: IntentType::ProtectiveExit,
            base_qty: 0.5,
            max_slippage_bps: 50.0,
            ..base.clone()
        };
        let mut policy = ProtectiveExitEscalation::default();
        policy.interval = Duration::ZERO; // test: không chờ 3 giây thật

        // (1) Hai lần đầu revert do trượt giá, lần 3 khớp ⇒ đúng chuỗi 50 → 100 → 200 rồi DỪNG.
        let mut seen: Vec<(String, f64)> = Vec::new();
        let (out, attempts) = run_protective_exit_with_escalation(&exit_req, policy, |req| {
            seen.push((req.client_order_id.clone(), req.max_slippage_bps));
            if seen.len() < 3 {
                rejected_terminal("SOLANA_TX_FAILED", OrderState::Failed)
            } else {
                filled_outcome()
            }
        });
        assert!(out.filled);
        assert_eq!(
            seen.iter().map(|(_, b)| *b).collect::<Vec<_>>(),
            vec![50.0, 100.0, 200.0],
            "đúng chuỗi escalations"
        );
        assert_eq!(
            seen.iter().map(|(id, _)| id.as_str()).collect::<Vec<_>>(),
            vec![
                "v4-solana-SOL-USDT-42-EXIT",
                "v4-solana-SOL-USDT-42-EXIT-ESCAL1",
                "v4-solana-SOL-USDT-42-EXIT-ESCAL2"
            ]
        );
        assert_eq!(attempts.len(), 3);
        assert_eq!(attempts[1].slippage_bps, 100.0);
        assert_eq!(attempts[2].slippage_bps, 200.0);

        // (2) Revert cả 3 lần ⇒ DỪNG ở đúng 3 lần (không lặp vô hạn), không vượt 200 bps.
        let mut count = 0usize;
        let (out, attempts) = run_protective_exit_with_escalation(&exit_req, policy, |_| {
            count += 1;
            rejected_terminal("SOLANA_TX_FAILED", OrderState::Failed)
        });
        assert!(!out.filled);
        assert_eq!(count, 3, "tối đa 3 lần thử");
        assert_eq!(attempts.iter().map(|a| a.slippage_bps).collect::<Vec<_>>(), vec![50.0, 100.0, 200.0]);

        // (3) Thất bại "có thể đã ghi ra chain" ⇒ đúng MỘT lần, không bao giờ thử lại.
        let mut count = 0usize;
        let (out, attempts) = run_protective_exit_with_escalation(&exit_req, policy, |_| {
            count += 1;
            rejected_terminal("UNKNOWN_TX_STATE", OrderState::Unknown)
        });
        assert!(!out.filled);
        assert_eq!(count, 1);
        assert_eq!(attempts.len(), 1);

        // (4) Hết gas ⇒ không leo thang (thử lại vô nghĩa).
        let mut count = 0usize;
        run_protective_exit_with_escalation(&exit_req, policy, |_| {
            count += 1;
            rejected_terminal("GAS_NOT_READY", OrderState::Failed)
        });
        assert_eq!(count, 1);

        // (5) Khớp ngay lần đầu ⇒ không có lần thử nào khác.
        let mut count = 0usize;
        let (out, attempts) = run_protective_exit_with_escalation(&exit_req, policy, |_| {
            count += 1;
            filled_outcome()
        });
        assert!(out.filled);
        assert_eq!(count, 1);
        assert_eq!(attempts.len(), 1);

        // (6) Lệnh thoát KHÔNG phòng vệ hoặc ngoài Solana ⇒ giữ hành vi cũ: đúng MỘT lần.
        for other in [
            OrderExecRequest { intent_type: IntentType::TrailExit, ..exit_req.clone() },
            OrderExecRequest { intent_type: IntentType::TargetExit, ..exit_req.clone() },
            OrderExecRequest { network: Network::Arbitrum, ..exit_req.clone() },
            OrderExecRequest { side: ExecSide::Buy, intent_type: IntentType::Entry, ..exit_req.clone() },
        ] {
            let mut count = 0usize;
            let (out, attempts) = run_protective_exit_with_escalation(&other, policy, |_| {
                count += 1;
                rejected_terminal("SOLANA_TX_FAILED", OrderState::Failed)
            });
            assert!(!out.filled);
            assert_eq!(count, 1, "không leo thang cho intent/side/network này");
            assert_eq!(attempts.len(), 1);
        }
    }

    fn rejected_terminal(code: &str, state: OrderState) -> OrderExecOutcome {
        OrderExecOutcome {
            filled: false,
            order_id: Some(format!("ord-{code}")),
            order_state: Some(state),
            tx_hash: None,
            fill_price: 0.0,
            filled_base_qty: 0.0,
            filled_notional_usd: 0.0,
            gas_usd: 0.0,
            gate_code: Some(code.to_string()),
            note: format!("{code} (mock)"),
        }
    }

    fn filled_outcome() -> OrderExecOutcome {
        OrderExecOutcome {
            filled: true,
            order_id: Some("ord-filled".to_string()),
            order_state: Some(OrderState::Reconciled),
            tx_hash: Some("sig".to_string()),
            fill_price: 200.0,
            filled_base_qty: 0.5,
            filled_notional_usd: 100.0,
            gas_usd: 0.0,
            gate_code: None,
            note: "filled (mock)".to_string(),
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
    fn degraded_feed_rejected_even_with_low_or_nan_max_feed_deviation_cap() {
        let conn = db::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        let mut ctx = ExecutionContext::<MockSolTransport>::default();

        for (idx, cap) in [1.0, 5.0, 9.0, f64::NAN, f64::INFINITY].into_iter().enumerate() {
            let mut req = base_req(
                Network::Arbitrum,
                Mode::Paper,
                &format!("feed-degraded-{idx}"),
            );
            req.feed_agreed = false;
            req.feed_deviation_bps = 0.0;
            req.max_feed_deviation_bps = cap;
            let out = ExecutionAdapter::execute_order(&conn, &req, &mut ctx);
            assert!(!out.filled, "cap={cap}: degraded feed must never fill");
            assert_eq!(
                out.gate_code.as_deref(),
                Some("FEED_QUOTE_DEVIATION"),
                "cap={cap}: {:?}",
                out
            );
            assert!(out.order_id.is_none(), "cap={cap}: reject before creating order");
        }

        // Deviation thật vượt trần đã sanitize (NaN ⇒ floor 10 bps) vẫn bị chặn.
        let mut dev_req = base_req(Network::Arbitrum, Mode::Paper, "feed-real-dev-nan-cap");
        dev_req.feed_agreed = true;
        dev_req.feed_deviation_bps = 60.0;
        dev_req.max_feed_deviation_bps = f64::NAN;
        let out = ExecutionAdapter::execute_order(&conn, &dev_req, &mut ctx);
        assert!(!out.filled);
        assert_eq!(out.gate_code.as_deref(), Some("FEED_QUOTE_DEVIATION"));

        // Baseline đồng thuận bình thường vẫn khớp.
        let ok = ExecutionAdapter::execute_order(
            &conn,
            &base_req(Network::Arbitrum, Mode::Paper, "feed-ok"),
            &mut ctx,
        );
        assert!(ok.filled, "{:?}", ok);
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
        reader.allowances.lock().unwrap().insert((usdt, router), U256::ZERO);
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
        // Approve cap MUST equal exact amount_in (100 USDT0), not x2 / $50 floor.
        {
            let signed = signer.signed_txs.lock().unwrap();
            let approve_tx = signed
                .iter()
                .find(|tx| tx.to == usdt)
                .expect("USDT0 approve tx must be signed for BUY");
            let approved_cap = U256::from_be_slice(&approve_tx.data[36..68]);
            assert_eq!(approved_cap, raw_from_units(100.0, 6));
            drop(signed);
        }

        // 2) ETH-USDT LIVE EXIT with zero initial allowance -> approve_cap equals exact amount_in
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
        let approve_tx = signed
            .iter()
            .rev()
            .find(|tx| tx.to == weth)
            .expect("approve tx must be signed");
        let approved_cap = U256::from_be_slice(&approve_tx.data[36..68]);
        assert_eq!(
            approved_cap, amount_in_weth,
            "approve_cap phải đúng bằng amount_in, không nhân đôi"
        );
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

        // 5) Solana tokenized equity pair mapping resolves CBBTC, NVDAX, SPCX, ANT and all xStocks cleanly
        assert_eq!(solana_base_token_key_for_pair("CBBTC-USDT"), Some("CBBTC"));
        assert_eq!(solana_base_token_key_for_pair("NVDAX-USDT"), Some("NVDAX"));
        assert_eq!(solana_base_token_key_for_pair("SPCX-USDT"), Some("SPCX"));
        assert_eq!(solana_base_token_key_for_pair("ANT-USDT"), Some("ANT"));
        for (pair, key) in [
            ("AAPLX-USDT", "AAPLX"),
            ("MSFTX-USDT", "MSFTX"),
            ("TSLAX-USDT", "TSLAX"),
            ("GOOGLX-USDT", "GOOGLX"),
            ("AMZNX-USDT", "AMZNX"),
            ("METAX-USDT", "METAX"),
            ("SPYX-USDT", "SPYX"),
            ("QQQX-USDT", "QQQX"),
            ("COINX-USDT", "COINX"),
            ("MSTRX-USDT", "MSTRX"),
            ("GLDX-USDT", "GLDX"),
            ("CRCLX-USDT", "CRCLX"),
        ] {
            assert_eq!(solana_base_token_key_for_pair(pair), Some(key));
        }
        assert_eq!(solana_base_token_key_for_pair("ETH-USDT"), None);
    }

    #[test]
    fn solana_allowlist_mismatch_against_canonical_mint_is_rejected_before_quote_or_sign() {
        let raw = include_str!("../../../config/allowlist.solana.json");
        let shipped = parse_solana_allowlist_json(raw).unwrap();

        // Shipped allowlist parses and every supported Solana equity pair maps to its exact
        // canonical mint, with 8 decimals and tradable=true.
        for pair in [
            "CBBTC-USDT",
            "NVDAX-USDT",
            "SPCX-USDT",
            "ANT-USDT",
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
            let key = solana_base_token_key_for_pair(pair).expect("pair must map to token key");
            let tok = shipped
                .find_token_by_key(key)
                .unwrap_or_else(|| panic!("shipped allowlist missing {key}"));
            assert!(tok.tradable, "{key} must be tradable");
            assert_eq!(tok.decimals, 8, "{key} decimals");
            assert_eq!(
                Some(tok.mint.as_str()),
                crate::feeds::solana_mint_for_pair(pair),
                "shipped allowlist mint for {pair} must equal canonical mint"
            );
            assert!(!tok.pricing.trim().is_empty(), "{key} pricing must be non-empty");
        }

        // Tamper the allowlist: swap AAPLX mint to an attacker-controlled valid Solana address.
        let canonical_aaplx = "XsbEhLAtcf6HdfpFZ5xEMdqW8nfAvcsP5bdudRLJzJp";
        let attacker_mint = "11111111111111111111111111111111";
        let tampered_raw = raw.replacen(canonical_aaplx, attacker_mint, 1);
        assert_ne!(tampered_raw, raw);
        let tampered = parse_solana_allowlist_json(&tampered_raw).unwrap();
        assert_eq!(
            tampered.find_token_by_key("AAPLX").unwrap().mint,
            attacker_mint
        );

        let conn = db::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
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
                allowlist: &tampered,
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
        let mut req = base_req(Network::Solana, Mode::Live, "sol-spoof-aaplx");
        req.pair = "AAPLX-USDT".to_string();
        req.mid_price = 200.0;
        let out = ExecutionAdapter::execute_order(&conn, &req, &mut ctx);
        assert!(!out.filled, "tampered allowlist mint must never fill");
        assert_eq!(out.gate_code.as_deref(), Some("TOKEN_NOT_ALLOWED"), "{}", out.note);
        assert!(out.note.contains("mint mismatch"), "{}", out.note);
        assert!(
            out.order_id.is_none(),
            "mismatch must be rejected BEFORE order insert/quote/sign"
        );
        assert!(db::list_orders(&conn, None, 10).unwrap().is_empty());

        // Sanity check: the shipped (untampered) allowlist reaches Jupiter quote path for the same pair.
        let mut ctx_ok = ExecutionContext {
            arb: None,
            sol: Some(SolanaLiveContext {
                client: &client,
                transport: &shared_transport,
                keypair: &kp,
                allowlist: &shipped,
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
        let mut ok_req = base_req(Network::Solana, Mode::Live, "sol-ok-aaplx");
        ok_req.pair = "AAPLX-USDT".to_string();
        ok_req.mid_price = 200.0;
        let out_ok = ExecutionAdapter::execute_order(&conn, &ok_req, &mut ctx_ok);
        // Mock Jupiter hardcodes WSOL/USDT mints, so the canonical pair passes the allowlist
        // guard and fails later at the quote-response mint check (NOT TOKEN_NOT_ALLOWED).
        assert_ne!(out_ok.gate_code.as_deref(), Some("TOKEN_NOT_ALLOWED"), "{}", out_ok.note);
        assert_ne!(out_ok.gate_code.as_deref(), Some("UNSUPPORTED_PAIR"), "{}", out_ok.note);
    }

    #[test]
    fn solana_confirmed_buy_zero_delta_or_post_read_error_is_unknown_without_quote_fallback() {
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

        // BUY SOL-USDT: quote OK, tx Confirmed nhưng WSOL ATA không tăng ⇒ KHÔNG fallback quote.out_amount.
        *transport_arc.skip_credit_on_send.lock().unwrap() = true;
        let out_zero = ExecutionAdapter::execute_order(
            &conn,
            &base_req(Network::Solana, Mode::Live, "sol-buy-zero-delta"),
            &mut ctx,
        );
        assert!(!out_zero.filled, "actual_out == 0 không được coi là khớp");
        assert_eq!(out_zero.order_state, Some(OrderState::Unknown));
        assert_eq!(out_zero.gate_code.as_deref(), Some("BALANCE_MISMATCH"));
        assert_eq!(out_zero.filled_base_qty, 0.0);
        let ord = db::get_order(&conn, out_zero.order_id.as_deref().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(ord.status, "UNKNOWN");
        assert_eq!(ord.error_code.as_deref(), Some("BALANCE_MISMATCH"));

        // BUY SOL-USDT: tx Confirmed nhưng đọc SPL balance sau swap lỗi ⇒ UNKNOWN + BALANCE_MISMATCH.
        conn.execute("DELETE FROM orders", []).unwrap();
        *transport_arc.skip_credit_on_send.lock().unwrap() = false;
        *transport_arc.fail_spl_read_after_send.lock().unwrap() = true;
        *transport_arc.sends.lock().unwrap() = 0;
        let out_err = ExecutionAdapter::execute_order(
            &conn,
            &base_req(Network::Solana, Mode::Live, "sol-buy-post-read-err"),
            &mut ctx,
        );
        assert!(!out_err.filled);
        assert_eq!(out_err.order_state, Some(OrderState::Unknown));
        assert_eq!(out_err.gate_code.as_deref(), Some("BALANCE_MISMATCH"));
        assert!(out_err.note.contains("reading WSOL"), "{}", out_err.note);
        let ord_err = db::get_order(&conn, out_err.order_id.as_deref().unwrap())
            .unwrap()
            .unwrap();
        assert_eq!(ord_err.status, "UNKNOWN");
        assert_eq!(ord_err.error_code.as_deref(), Some("BALANCE_MISMATCH"));

        // EXIT SOL-USDT: đọc USDT balance sau swap lỗi cũng UNKNOWN + BALANCE_MISMATCH.
        conn.execute("DELETE FROM orders", []).unwrap();
        *transport_arc.fail_spl_read_after_send.lock().unwrap() = false;
        *transport_arc.fail_spl_read_after_send.lock().unwrap() = true;
        *transport_arc.sends.lock().unwrap() = 0;
        let mut exit = base_req(Network::Solana, Mode::Live, "sol-exit-post-read-err");
        exit.side = ExecSide::Exit;
        exit.intent_type = IntentType::ProtectiveExit;
        exit.base_qty = 0.5;
        exit.notional_usd = 100.0;
        let out_exit = ExecutionAdapter::execute_order(&conn, &exit, &mut ctx);
        assert!(!out_exit.filled);
        assert_eq!(out_exit.order_state, Some(OrderState::Unknown));
        assert_eq!(out_exit.gate_code.as_deref(), Some("BALANCE_MISMATCH"));
    }

    #[test]
    fn non_finite_and_overflow_amounts_are_rejected_before_float_to_int_casts() {
        assert!(checked_amount_to_u64(f64::NAN, "t").is_err());
        assert!(checked_amount_to_u64(f64::INFINITY, "t").is_err());
        assert!(checked_amount_to_u64(u64::MAX as f64, "t").is_err());
        assert!(checked_amount_to_u64(1e30, "t").is_err());
        assert_eq!(checked_amount_to_u64(123.9, "t").unwrap(), 123);
        assert!(checked_amount_to_u128(f64::NAN, "t").is_err());
        assert!(checked_amount_to_u128(f64::INFINITY, "t").is_err());
        assert!(checked_amount_to_u128(u128::MAX as f64, "t").is_err());
        assert!(checked_raw_from_units(f64::NAN, 18, "t").is_err());
        assert!(checked_raw_from_units(f64::INFINITY, 18, "t").is_err());
        assert!(checked_raw_from_units(-1.0, 18, "t").is_err());
        assert!(checked_raw_from_units(1e300, 18, "t").is_err());
        assert_eq!(checked_raw_from_units(100.0, 6, "t").unwrap(), U256::from(100_000_000u128));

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

        // Solana LIVE overflow (vượt u64) bị từ chối BAD_AMOUNT, không tạo order.
        let mut huge_sol = base_req(Network::Solana, Mode::Live, "sol-overflow");
        huge_sol.notional_usd = 1e30;
        let out_sol = ExecutionAdapter::execute_order(&conn, &huge_sol, &mut ctx);
        assert!(!out_sol.filled);
        assert_eq!(out_sol.gate_code.as_deref(), Some("BAD_AMOUNT"));
        assert!(db::list_orders(&conn, None, 10).unwrap().is_empty());

        // NaN field bị từ chối trước mọi cast.
        let mut nan_req = base_req(Network::Solana, Mode::Live, "sol-nan");
        nan_req.notional_usd = f64::NAN;
        let out_nan = ExecutionAdapter::execute_order(&conn, &nan_req, &mut ctx);
        assert!(!out_nan.filled);
        assert_eq!(out_nan.gate_code.as_deref(), Some("BAD_AMOUNT"));

        // Arbitrum LIVE overflow cũng bị từ chối BAD_AMOUNT trước khi cast u128.
        let arb_al = arb_allowlist();
        let wallet = address!("0x1111111111111111111111111111111111111111");
        let usdt = arb_al.find_tradable_token_by_key("USDT0").unwrap().address;
        let weth = arb_al.find_tradable_token_by_key("WETH").unwrap().address;
        let wbtc = arb_al.find_tradable_token_by_key("WBTC").unwrap().address;
        let router = arb_al.broadcast.single_target().unwrap();
        let reader = MockArbReader::new(wallet, usdt, weth, wbtc, router, arb_al.quoter_v2);
        let signer = MockSigner::new(wallet);
        let sender = MockSender {
            reader: &reader,
            tx_hash: B256::repeat_byte(0x77),
            succeed_on_chain: true,
            fail_broadcast: false,
            debit_token: usdt,
            credit_token: weth,
            debit_amt: raw_from_units(100.0, 6),
            credit_amt: raw_from_units(0.04, 18),
        };
        let mut nonce_lane = NonceLane::new(wallet);
        let mut ctx_arb = ExecutionContext::<MockSolTransport> {
            arb: Some(ArbitrumLiveContext {
                reader: &reader,
                signer: &signer,
                sender: &sender,
                nonce_lane: &mut nonce_lane,
                allowlist: &arb_al,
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
        let mut huge_arb = base_req(Network::Arbitrum, Mode::Live, "arb-overflow");
        huge_arb.notional_usd = 1e30;
        huge_arb.base_qty = 1e30;
        let out_arb = ExecutionAdapter::execute_order(&conn, &huge_arb, &mut ctx_arb);
        assert!(!out_arb.filled);
        assert_eq!(out_arb.gate_code.as_deref(), Some("BAD_AMOUNT"));
        assert!(db::list_orders(&conn, None, 10).unwrap().is_empty());
    }

    #[test]
    fn arbitrum_live_only_supports_allowlisted_eth_btc_pairs_and_keeps_token_not_allowed() {
        // Chỉ USDC (tradable) không có USDT0/USDT ⇒ TOKEN_NOT_ALLOWED, không fallback USDC.
        let raw_usdc_only = r#"{
            "chainId": 42161,
            "routersV3": { "swapRouter02": "0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45" },
            "quoterV2": "0x61fFE014bA17989E743c5F6cB21bF9697530B21e",
            "tokens": {
                "USDC": { "address": "0xaf88d065e77c8cC2239327C5EDb3A432268e5831", "decimals": 6, "tradable": true, "pricing": "usd" },
                "WETH": { "address": "0x82aF49447D8a07e3bd95BD0d56f35241523fBab1", "decimals": 18, "tradable": true, "pricing": "eth" },
                "WBTC": { "address": "0x2f2a2543B76A4166549F7aaB2e75Bef0aefC5B0f", "decimals": 8, "tradable": true, "pricing": "btc" }
            }
        }"#;
        let al_usdc = parse_arbitrum_allowlist_json(raw_usdc_only).unwrap();
        let err = find_arbitrum_pair_tokens(&al_usdc, "ETH-USDT").unwrap_err();
        assert!(err.starts_with("TOKEN_NOT_ALLOWED"), "{err}");

        // Thiếu WBTC tradable ⇒ TOKEN_NOT_ALLOWED cho BTC-USDT.
        let raw_no_wbtc = r#"{
            "chainId": 42161,
            "routersV3": { "swapRouter02": "0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45" },
            "quoterV2": "0x61fFE014bA17989E743c5F6cB21bF9697530B21e",
            "tokens": {
                "USDT0": { "address": "0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9", "decimals": 6, "tradable": true, "pricing": "usd" },
                "WETH": { "address": "0x82aF49447D8a07e3bd95BD0d56f35241523fBab1", "decimals": 18, "tradable": true, "pricing": "eth" }
            }
        }"#;
        let al_no_wbtc = parse_arbitrum_allowlist_json(raw_no_wbtc).unwrap();
        assert!(find_arbitrum_pair_tokens(&al_no_wbtc, "ETH-USDT").is_ok());
        let err = find_arbitrum_pair_tokens(&al_no_wbtc, "BTC-USDT").unwrap_err();
        assert!(err.starts_with("TOKEN_NOT_ALLOWED"), "{err}");
        for unsupported in ["SOL-USDT", "ARB-USDT", "LINK-USDT"] {
            let err = find_arbitrum_pair_tokens(&al_no_wbtc, unsupported).unwrap_err();
            assert!(err.starts_with("UNSUPPORTED_PAIR"), "{unsupported}: {err}");
        }
    }

    #[test]
    fn deployable_usd_gate_uses_exact_request_value_without_notional_floor() {
        let conn = db::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        let mut ctx = ExecutionContext::<MockSolTransport>::default();
        let mut req = base_req(Network::Arbitrum, Mode::Paper, "paper-cap-floor");
        req.notional_usd = 100.0;
        req.deployable_usd = 5.0;
        req.min_order_usd = 10.0;
        req.min_viable_usd = 10.0;
        let out = ExecutionAdapter::execute_order(&conn, &req, &mut ctx);
        assert!(!out.filled, "deployable_usd 5 < min_viable 10 phải bị chặn");
        assert_eq!(out.gate_code.as_deref(), Some("CAPITAL_TOO_LOW"));
        assert!(db::list_orders(&conn, None, 10).unwrap().is_empty());
    }
}
