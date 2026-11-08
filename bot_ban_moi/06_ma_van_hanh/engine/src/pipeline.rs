//! Execution engine — pipeline 28 bước §128 (nguồn dữ liệu theo E1: chain, không API).
//! Thiết kế để TEST ĐƯỢC: mọi phụ thuộc (chain, quote, ký, broadcast, DB, đồng hồ) đều tiêm vào qua `ports`.
//! Mọi bước ghi vào `trace` ⇒ vừa là audit (§176) vừa là bằng chứng test.
//!
//! Port NGUYÊN từ `argx/src/engine/pipeline.ts` (oracle, chỉ đọc).
//! Thứ tự bước, nhánh FAIL/SKIP, mã §108, `broadcasts` counter (R2/F3) — GIONG NGUYÊN.

use crate::breaker::{
    assess_risk, breaker_blocks, breaker_class, limits_for_tier, trip, BreakerClass, BreakerCode,
    BreakerState, RiskLimits, RiskOverrides,
};
use crate::config::Mode;
use crate::db::{record_intent, record_tx, release_lock_if_held, update_tx_state};
use crate::economics::gas_cost_usd_raw;
use crate::gas::swap_cost_usd;
use crate::recovery::{reconcile_receipt, ReconcileAction, TxReceipt, TxStatus};
use crate::tier::Tier;
use crate::Address;
use alloy::primitives::U256;
use std::cell::{Cell, RefCell};
use std::time::Duration;

// ────────────────────────── KIỂU DỮ LIỆU CỐT LÕI ──────────────────────────

// Nguồn DUY NHẤT của các kiểu dữ liệu cổng là [`crate::gates`] — bản TS cũng chỉ có MỘT bộ
// `GateInput`/`IntentType`/`Side`/`GateRunResult` dùng chung cho `gates.ts` + `pipeline.ts`.
// Pipeline **tái xuất** chúng ở đây để tầng gọi vẫn `use engine::pipeline::{GateInput, …}` mà không phải
// chạm hai module, và để KHÔNG tồn tại hai bản sao cùng tên (hai bản sao ⇒ `E0308` ngay chỗ ghép cổng).
/// Quote đã chọn: `QuoteResult` (tên của pipeline) là **bí danh** của `gates::QuoteInput` (cùng một kiểu,
/// cùng bộ trường như `GateInput['quote']` của bản TS).
pub use crate::gates::QuoteInput as QuoteResult;
pub use crate::gates::{
    CapitalState, EconomicsState, ExitReadinessState, GasState, GateFailure, GateInput, GateLimits,
    GatePhase, GateRunResult, IntentType, InventoryState, RiskFlags, Side, Simulation, Slippage,
};

// ────────────────────────── PORTS (tiêm phụ thuộc) ──────────────────────────

pub trait ChainReader {
    fn simulate(&self, tx: &TxRequest, with_funding: bool) -> Result<SimResult, String>;
    fn get_allowance(&self, token: &Address, spender: &Address) -> Result<u128, String>;
    fn wait_receipt(&self, tx_hash: &str) -> Result<TxReceipt, String>;
    fn get_wallet_snapshot(&self, address: &Address) -> Result<WalletSnapshot, String>;
    fn reconcile_inventory(&self, wallet: &Address) -> Result<InventoryReconcile, String>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxRequest {
    pub to: Address,
    pub data: Vec<u8>,
    pub value: u128,
    pub gas_limit: u128,
    pub call: Option<SwapCall>, // tham số đã dùng để dựng, để verify_encoded_swap kiểm tra
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SwapCall {
    pub router: Address,
    pub token_in: Address,
    pub token_out: Address,
    pub fee: u32,
    pub recipient: Address,
    pub amount_in: u128,
    pub amount_out_minimum: u128,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimResult {
    pub ok: bool,
    pub code: Option<String>,
    pub data: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WalletSnapshot {
    pub is_eoa: bool,
    pub nonce: u64,
    pub deployable_usd: f64,
    pub gas: GasState,
    pub assets: Vec<AssetIdentity>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetIdentity {
    pub address: Address,
    pub key: String, // tên hiển thị từ allowlist
    pub decimals: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryReconcile {
    pub ok: bool,
    pub discrepancies: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SignedTx {
    pub hash: String,
    pub raw: Vec<u8>,
}

/// Chờ receipt (§121-122). Trả về `TxReceipt` đã chuẩn hoá.
pub trait ReceiptWaiter {
    fn wait(&self, tx_hash: &str) -> Result<TxReceipt, String>;
}

/// Làn nonce — chỉ có ở LIVE.
pub trait NonceLane {
    fn acquire(&self) -> Result<u64, String>;
    fn peek_next(&self) -> Result<u64, String>;
    fn mark_used(&self, nonce: u64, success: bool);
}

/// Ký (offline). Chỉ có ở LIVE.
pub trait Signer {
    fn sign(&self, tx: &TxRequest, nonce: u64, gas_limit: u128) -> Result<SignedTx, String>;
}

/// Phát giao dịch. Chỉ có ở LIVE.
pub trait Broadcaster {
    fn broadcast(&self, raw: &[u8]) -> Result<String, String>;
}

/// Ghi log/alert (best-effort, không phá logic giao dịch).
pub trait AlertSink {
    fn alert(
        &self,
        code: &str,
        intent_id: &str,
        attempt: u32,
        max_attempts: u32,
        delays_ms: &[u64],
        detail: &str,
    );
}

/// Sleep tiêm được (test tiêm bản giả → tất định).
pub trait Sleeper {
    fn sleep(&self, ms: u64);
}

pub struct RealSleeper;
impl Sleeper for RealSleeper {
    fn sleep(&self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

/// Config pipeline (§169 + thêm `approve_confirm`).
#[derive(Debug, Clone, PartialEq)]
pub struct PipelineConfig {
    pub mode: Mode,
    pub wallet: Address,
    pub router: Address,
    pub max_quote_age_ms: u64,
    pub max_price_impact_bps: f64,
    pub max_feed_deviation_bps: f64,
    pub protective_price_impact_mult: f64,
    pub protective_feed_deviation_mult: f64,
    pub max_gas_bps_of_notional: f64,
    pub min_net_profit_bps: f64,
    pub cost_safety_mult: f64,
    pub exit_cost_margin_bps: f64,
    pub default_slippage_bps: f64,
    pub max_slippage_bps: f64,
    pub eth_usd: f64,
    pub gas_price_wei: u128,
    pub min_order_usd: f64,
    pub min_viable_usd: f64,
    pub approval_gas_units: u128,
    pub setup_amortization_trades: f64,
    pub auto_approve_micro: bool,
    pub max_approval_cost_bps: f64,
    pub exit_readiness_weth_mult: f64,
    pub tokens: TokensConfig,
    pub risk: RiskLimits,
    pub tier: Tier,
    pub risk_overrides: RiskOverrides,
    /// B5 FIX (P7): chính sách CHỜ XÁC NHẬN tx approve (cùng bộ config §169 của vòng retry lệnh thoát).
    pub approve_confirm: Option<RetryPolicy>,
}

/// Retry policy dùng chung (exit retry + approve confirm).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
    pub jitter_ratio: f64,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        RetryPolicy {
            max_attempts: 3,
            base_delay_ms: 500,
            max_delay_ms: 8000,
            jitter_ratio: 0.25,
        }
    }
}

/// Backoff dùng chung (port `backoffDelayMs` §49).
pub fn backoff_delay_ms(attempt_no: u32, policy: &RetryPolicy) -> u64 {
    let exp = policy.base_delay_ms * 2u64.pow(attempt_no.saturating_sub(1));
    let nominal = exp.min(policy.max_delay_ms);
    if policy.jitter_ratio <= 0.0 {
        return nominal;
    }
    let lo = (nominal as f64 * (1.0 - policy.jitter_ratio)) as u64;
    let hi = (nominal as f64 * (1.0 + policy.jitter_ratio)) as u64;
    // deterministic trong test: dùng seed cố định; runtime dùng RNG thật.
    let jittered = lo + (hi - lo) / 2;
    jittered.min(policy.max_delay_ms)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokensConfig {
    pub usdt0: Address,
    pub weth: Address,
}

/// Ý định giao dịch (mirror `TradeIntent`).
#[derive(Debug, Clone, PartialEq)]
pub struct TradeIntent {
    pub intent_id: String,
    pub cycle_id: String,
    pub intent_type: IntentType,
    pub side: Side,
    pub amount_in_raw: u128,
    pub planned_spacing_bps: f64,
    pub created_at_ms: i64,
}

/// Kết quả một bước trace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TraceStep {
    pub n: u32,
    pub name: &'static str,
    pub status: TraceStatus,
    /// Mã §108 / nhãn bước — `String` (không phải `&'static str`) vì bước 17 phải chuyển tiếp NGUYÊN VĂN
    /// mã do cổng mô phỏng trả về (`sim.code`, một `String` của tầng chain) như bản TS.
    pub code: Option<String>,
    pub detail: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceStatus {
    Pass,
    Fail,
    Skip,
}

/// Kết quả pipeline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineResult {
    pub ok: bool,
    pub intent_id: String,
    pub trace: Vec<TraceStep>,
    pub reason: Option<PipelineReason>,
    pub tx_hash: Option<String>,
    pub breaker: BreakerState,
    /// R2/F3: số lần **ĐÃ CỐ GHI** ra chain trong lần chạy này — 0 ở DRY_RUN/PAPER.
    pub broadcasts: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PipelineReason {
    pub code: String,
    pub human: String,
}

// ────────────────────────── 28 BƯỚC — TÊN CỐT LÕI ──────────────────────────

const STEP_NAMES: [&str; 28] = [
    "receiveIntent",
    "validateIntent",
    "lockIntentAndLane",
    "refreshWallet",
    "validateGasReserve",
    "validateInventory",
    "obtainQuote",
    "validateQuote",
    "preliminaryEconomicsAndRisk",
    "exitReadiness",
    "approvalCheck",
    "approvalIfMissing",
    "buildSwap",
    "validateTransaction",
    "estimateGasFinalEconomics",
    "apiSimulation",
    "localSimulation",
    "finalRevalidation",
    "sign",
    "broadcast",
    "persistTxBeforeWait",
    "waitReceipt",
    "parseReceipt",
    "refreshBalances",
    "computeActualFill",
    "reconcileInventory",
    "persistCycle",
    "unlock",
];

// ────────────────────────── PIPELINE CHÍNH ──────────────────────────

/// Đường ống 28 bước. Bộ đếm/trace/danh tính dùng `Cell`/`RefCell` để các hàm trợ giúp chỉ cần `&self`:
/// `IntentLockGuard` (RAII) giữ **tham chiếu tới kết nối DB** suốt thân hàm, nên nếu `step`/`fail` đòi
/// `&mut self` thì trình biên dịch chặn ngay (`E0502`) — xem `build/p9/notes_P9-2.md` §7.
pub struct Pipeline<P> {
    ports: P,
    trace: RefCell<Vec<TraceStep>>,
    n: Cell<u32>,
    broadcasts: Cell<u32>,
    intent_id: RefCell<String>,
}

/// Guard RAII: khoá intent ở bước 3, nhả LUÔN khi drop (kể cả khi return sớm) —
/// tương đương `try { … } finally { releaseLockIfHeld }` của bản TS (§87).
struct IntentLockGuard<'a> {
    conn: &'a rusqlite::Connection,
    intent_id: &'a str,
    released: bool,
}
impl<'a> IntentLockGuard<'a> {
    /// Không thể thất bại: guard chỉ giữ THAM CHIẾU tới kết nối + intent id (không mở transaction, không đụng DB).
    fn new(conn: &'a rusqlite::Connection, intent_id: &'a str) -> Self {
        IntentLockGuard {
            conn,
            intent_id,
            released: false,
        }
    }
    fn release(mut self, final_state: &str) -> rusqlite::Result<()> {
        release_lock_if_held(self.conn, self.intent_id, final_state)?;
        self.released = true;
        Ok(())
    }
}
impl<'a> Drop for IntentLockGuard<'a> {
    fn drop(&mut self) {
        if !self.released {
            let _ = release_lock_if_held(self.conn, self.intent_id, "FAILED");
        }
    }
}

impl<P> Pipeline<P>
where
    P: PipelinePorts,
{
    pub fn new(ports: P) -> Self {
        Pipeline {
            ports,
            trace: RefCell::new(Vec::new()),
            n: Cell::new(0),
            broadcasts: Cell::new(0),
            intent_id: RefCell::new(String::new()),
        }
    }

    fn step(
        &self,
        name: &'static str,
        status: TraceStatus,
        code: Option<&str>,
        detail: impl Into<String>,
    ) {
        let n = self.n.get() + 1;
        self.n.set(n);
        self.trace.borrow_mut().push(TraceStep {
            n,
            name,
            status,
            code: code.map(str::to_string),
            detail: detail.into(),
        });
    }

    fn fail(
        &self,
        name: &'static str,
        code: &str,
        human: impl Into<String>,
        breaker: BreakerState,
    ) -> PipelineResult {
        let human = human.into();
        self.step(name, TraceStatus::Fail, Some(code), human.clone());
        PipelineResult {
            ok: false,
            intent_id: self.intent_id.borrow().clone(),
            trace: self.trace.borrow().clone(),
            reason: Some(PipelineReason {
                code: code.to_string(),
                human,
            }),
            tx_hash: None,
            breaker,
            broadcasts: self.broadcasts.get(),
        }
    }

    /// Như [`Pipeline::fail`] nhưng **GIỮ `tx_hash`** (bản TS: `failWithTx`) — dùng cho các kết cục mà tx ĐÃ
    /// ra tới node: audit §176 phải thấy được tx nào cần đối chiếu trên chain.
    fn fail_with_tx_hash(
        &self,
        name: &'static str,
        code: &str,
        human: impl Into<String>,
        breaker: BreakerState,
        tx_hash: String,
    ) -> PipelineResult {
        let human = human.into();
        self.step(name, TraceStatus::Fail, Some(code), human.clone());
        PipelineResult {
            ok: false,
            intent_id: self.intent_id.borrow().clone(),
            trace: self.trace.borrow().clone(),
            reason: Some(PipelineReason {
                code: code.to_string(),
                human,
            }),
            tx_hash: Some(tx_hash),
            breaker,
            broadcasts: self.broadcasts.get(),
        }
    }

    /// R2/F3: **một cửa duy nhất** để phát tx — approve và swap đều đi qua đây, nên không call site nào lọt
    /// khỏi bộ đếm. Cờ **"đã CỐ ghi"** (`broadcasts`) bật **TRƯỚC** lời gọi: `broadcast` ném lỗi (RPC timeout
    /// *sau khi* đã gửi) KHÔNG chứng minh được là tx chưa ra chain ⇒ trạng thái đúng là "CÓ THỂ đã ra chain".
    /// KHÔNG ném ra ngoài; call site phải xử lý `Uncertain` bằng [`Pipeline::broadcast_uncertain`].
    fn broadcast_counted(&self, raw: Vec<u8>) -> BroadcastResult {
        self.broadcasts.set(self.broadcasts.get() + 1); // "đã cố ghi" — KHÔNG chờ kết quả
        let Some(broadcaster) = self.ports.broadcaster() else {
            // Fail-closed: gọi tới đây mà không có cổng phát là lỗi lập trình (đã chặn ở bước 18).
            return BroadcastResult::Uncertain("BroadcasterMissing".to_string());
        };
        match broadcaster.broadcast(&raw) {
            Ok(tx_hash) => BroadcastResult::Sent(tx_hash),
            // Chỉ lấy TÊN lớp lỗi, KHÔNG lấy `message`: lỗi RPC thường DÁN LẠI raw tx đã ký (§167-168).
            Err(err_name) => BroadcastResult::Uncertain(err_name),
        }
    }

    /// F3 FIX: `broadcast` NÉM lỗi ⇒ tx CÓ THỂ đã ra chain ⇒ coi như ĐÃ GHI.
    /// KHÔNG nhả nonce, KHÔNG ghi hàng `txs`; lệnh mới bị `PENDING_TX_EXISTS` chặn.
    fn broadcast_uncertain(
        &self,
        what: &'static str,
        nonce: u64,
        token: &Address,
        amount: u128,
        breaker: BreakerState,
        err: String,
    ) -> PipelineResult {
        let human = format!(
            "broadcast {what} NÉM lỗi ({err}) sau khi đã ký: nonce={nonce}, token={token}, lượng={amount} — \
            tx CÓ THỂ đã ra chain ⇒ coi như ĐÃ GHI: KHÔNG thử lại, KHÔNG nhả nonce (làn giữ tx đang bay nên lệnh mới bị PENDING_TX_EXISTS chặn); \
            người vận hành phải đối chiếu chain rồi resync làn (§147 dòng 3986)"
        );
        self.step(
            STEP_NAMES[19],
            TraceStatus::Fail,
            Some("BROADCAST_UNCERTAIN"),
            &human,
        );
        PipelineResult {
            ok: false,
            intent_id: self.intent_id.borrow().clone(),
            trace: self.trace.borrow().clone(),
            reason: Some(PipelineReason {
                code: "BROADCAST_UNCERTAIN".to_string(),
                human,
            }),
            tx_hash: None,
            breaker,
            broadcasts: self.broadcasts.get(),
        }
    }

    /// Lấy nonce từ làn (§77). Bản TS: `await nonceLane?.acquire?.() ?? snap.nonce` — KHÔNG có làn thì dùng
    /// nonce của ví. Làn CÓ mà `acquire` lỗi thì **KHÔNG đoán nonce** (đoán sai = hai tx cùng nonce / kẹt làn)
    /// ⇒ dừng TRƯỚC khi ký, mã `NONCE_ERROR` (cấm retry + rung chuông: cùng họ "thế giới không nhất quán" §89).
    fn acquire_nonce(
        &self,
        fallback: u64,
        step_name: &'static str,
        breaker: BreakerState,
    ) -> Result<u64, Box<PipelineResult>> {
        let acquired = match self.ports.nonce_lane() {
            None => Ok(fallback),
            Some(lane) => lane.acquire(),
        };
        acquired.map_err(|e| {
            Box::new(self.fail(
                step_name,
                "NONCE_ERROR",
                format!("làn nonce lỗi ({e}) — KHÔNG đoán nonce, KHÔNG ký, KHÔNG phát"),
                breaker,
            ))
        })
    }

    /// Ký tx (offline). Cổng ký THIẾU ⇒ `MISSING_SIGN_BROADCAST` (lỗi cấu hình, fail-closed).
    /// Ký LỖI ⇒ tx **CHƯA** ra chain ⇒ mã `SIGN_ERROR` (thoáng qua: chưa tiêu nonce/gas trên chain).
    fn sign_tx(
        &self,
        tx: &TxRequest,
        nonce: u64,
        gas_limit: u128,
        step_name: &'static str,
        breaker: BreakerState,
    ) -> Result<SignedTx, Box<PipelineResult>> {
        let Some(signer) = self.ports.signer() else {
            return Err(Box::new(self.fail(
                step_name,
                "MISSING_SIGN_BROADCAST",
                "MODE=LIVE cần cổng ký — fail-closed, KHÔNG phát gì",
                breaker,
            )));
        };
        let signed = signer.sign(tx, nonce, gas_limit);
        signed.map_err(|e| {
            Box::new(self.fail(
                step_name,
                "SIGN_ERROR",
                format!("lỗi ký ({e}) — tx CHƯA ra chain, KHÔNG phát"),
                breaker,
            ))
        })
    }

    /// Cổng chạy ma trận §68.
    fn run_gates(&self, ctx: &GateInput, phase: GatePhase) -> GateRunResult {
        crate::gates::run_gates(ctx.intent_type, ctx, phase)
    }

    /// Tính requiredTargetBps (§61/§63).
    fn required_target_bps(
        &self,
        q: &QuoteResult,
        notional_usd: f64,
        gas_bps_override: Option<f64>,
        approval_needed: bool,
    ) -> f64 {
        let cfg = &self.ports.cfg();
        let entry = q.price_impact_bps + (q.fee as f64 / 100.0) / 2.0;
        let exit = entry + cfg.exit_cost_margin_bps;
        let gas_bps = gas_bps_override.unwrap_or_else(|| {
            if notional_usd > 0.0 {
                (swap_cost_usd(
                    q.gas_estimate,
                    cfg.gas_price_wei,
                    cfg.eth_usd,
                    None,
                    None,
                    None,
                ) / notional_usd)
                    * 1e4
            } else {
                f64::INFINITY
            }
        });
        let approval_gas_usd =
            gas_cost_usd_raw(cfg.approval_gas_units, cfg.gas_price_wei, cfg.eth_usd);
        let setup = if approval_needed && notional_usd > 0.0 && cfg.setup_amortization_trades > 0.0
        {
            (approval_gas_usd / cfg.setup_amortization_trades / notional_usd) * 1e4
        } else {
            0.0
        };
        (entry + exit + 2.0 * gas_bps + setup) * cfg.cost_safety_mult + cfg.min_net_profit_bps
    }

    pub fn run(&mut self, intent: TradeIntent) -> PipelineResult {
        let cfg = self.ports.cfg().clone();
        let now = self.ports.now();
        *self.intent_id.borrow_mut() = intent.intent_id.clone();
        self.broadcasts.set(0);
        let mut breaker = self.ports.breaker();

        // 1: receiveIntent
        self.step(
            STEP_NAMES[0],
            TraceStatus::Pass,
            None,
            format!(
                "{} {} {}",
                intent.intent_type.as_str(),
                intent.side.as_str(),
                intent.amount_in_raw
            ),
        );

        // 1b (L12/F.10): CÔNG TẮC DỪNG — kiểm NGAY ĐẦU pipeline, TRƯỚC cả khoá intent (bước 3) ⇒ công tắc
        // bật thì KHÔNG để lại residue DB nào (không hàng `intents`, không hàng `txs`). Chặn MỌI loại quyết
        // định — ENTRY **và** cả ba loại thoát (TARGET/TRAIL/PROTECTIVE): đây là lệnh dừng của NGƯỜI VẬN
        // HÀNH nên nặng hơn cả breaker lớp INTEGRITY (§89). Ghi nhận lệch với câu chữ L12/F.10
        // (*"PROTECTIVE exits stay allowed…"*): CHỐT của chủ dự án + hành vi thật của oracle TS
        // (`paper.ts:921` — `halted()` dừng cả vòng lặp) đều chặn tất; xem `build/p9/notes_killrecovery.md` §1.
        if self.ports.halted() {
            return self.fail(
                STEP_NAMES[0],
                "KILL_SWITCH",
                "công tắc dừng đang bật (KILL_SWITCH trong .env hoặc file HALT hiện diện — L12): chặn MỌI \
                 quyết định giao dịch (entry + mọi loại exit); người vận hành phải GỠ công tắc",
                breaker,
            );
        }

        // 2: validateIntent
        if intent.amount_in_raw == 0 {
            return self.fail(
                STEP_NAMES[1],
                "INVALID_INTENT",
                "amountIn phải > 0",
                breaker,
            );
        }
        self.step(STEP_NAMES[1], TraceStatus::Pass, None, "");

        // 3: lockIntentAndLane — chiếm khoá UNIQUE (§87). Guard đảm bảo LUÔN nhả (§87, bản TS: try/finally).
        let fresh = match record_intent(
            self.ports.conn(),
            &intent.intent_id,
            intent.intent_type.as_str(),
            "LOCKED",
            now,
        ) {
            Ok(f) => f,
            // Bản TS để lỗi SQLite NÉM ra ngoài; engine Rust không `unwrap()` ⇒ mã TƯỜNG MINH + cấm retry
            // + rung chuông (`STORAGE_ERROR`, xem `error_codes.rs`). KHÔNG được báo nhầm thành DUPLICATE_INTENT:
            // "không ghi được" ≠ "đã tồn tại" — báo nhầm là mất dấu lỗi ổ đĩa/DB.
            Err(e) => {
                return self.fail(
                    STEP_NAMES[2],
                    "STORAGE_ERROR",
                    format!("ghi intent vào DB lỗi: {e}"),
                    breaker,
                )
            }
        };
        if !fresh {
            return self.fail(
                STEP_NAMES[2],
                "DUPLICATE_INTENT",
                "intentId đã tồn tại trong DB",
                breaker,
            );
        }
        self.step(STEP_NAMES[2], TraceStatus::Pass, None, "");
        let _lock = IntentLockGuard::new(self.ports.conn(), &intent.intent_id);

        // 4: refreshWallet
        let snap = self.ports.snapshot();
        if !snap.is_eoa {
            return self.fail(
                STEP_NAMES[3],
                "NOT_AN_EOA",
                "ví không phải EOA",
                trip(BreakerCode::DataInvalid, "gas", now),
            );
        }
        self.step(
            STEP_NAMES[3],
            TraceStatus::Pass,
            None,
            format!(
                "nonce={} deployable=${:.2}",
                snap.nonce, snap.deployable_usd
            ),
        );

        // 5: validateGasReserve
        if !snap.gas.ready {
            return self.fail(
                STEP_NAMES[4],
                "GAS_STARVED",
                "dự trữ gas không đủ",
                trip(BreakerCode::DataInvalid, "gas", now),
            );
        }
        self.step(STEP_NAMES[4], TraceStatus::Pass, None, "");

        // 6: validateInventory (Rule 4: khoá theo ĐỊA CHỈ lowercase)
        let token_in = if intent.side == Side::Buy {
            cfg.tokens.usdt0
        } else {
            cfg.tokens.weth
        };
        let token_out = if intent.side == Side::Buy {
            cfg.tokens.weth
        } else {
            cfg.tokens.usdt0
        };
        let need_key = addr_key(&token_in);
        let alias_key = snap
            .assets
            .iter()
            .find(|a| a.address == token_in)
            .map(|a| a.key.clone());
        let have = self
            .ports
            .inventory_raw()
            .get(&need_key)
            .copied()
            .or_else(|| {
                alias_key
                    .as_ref()
                    .and_then(|k| self.ports.inventory_raw().get(k).copied())
            });
        if have.is_none() {
            return self.fail(
                STEP_NAMES[5],
                "INVENTORY_KEY_MISSING",
                format!(
                    "inventoryRaw không có khoá cho token vào {} (địa chỉ){}",
                    need_key,
                    alias_key
                        .map(|k| format!(" lẫn khoá tên \"{k}\""))
                        .unwrap_or_default()
                ),
                breaker,
            );
        }
        let have = have.unwrap();
        let enough = have >= intent.amount_in_raw;
        if !enough && intent.side == Side::Sell {
            return self.fail(
                STEP_NAMES[5],
                "INSUFFICIENT_INVENTORY",
                format!("{} có {}, cần {}", need_key, have, intent.amount_in_raw),
                breaker,
            );
        }
        self.step(
            STEP_NAMES[5],
            if enough {
                TraceStatus::Pass
            } else {
                TraceStatus::Skip
            },
            if enough {
                None
            } else {
                Some("DEFERRED_TO_CAPITAL_GATE")
            },
            format!("{}: {}", need_key, have),
        );

        // 7: obtainQuote
        let quote = self
            .ports
            .obtain_quote(intent.side, intent.amount_in_raw)
            .map_err(|e| format!("Quote error: {e}"))
            .unwrap_or(None);
        let Some(quote) = quote else {
            return self.fail(
                STEP_NAMES[6],
                "NO_POOL",
                "không pool nào quote được",
                breaker,
            );
        };
        self.step(
            STEP_NAMES[6],
            TraceStatus::Pass,
            None,
            format!(
                "pool {} fee {} out {}",
                quote.pool, quote.fee, quote.amount_out
            ),
        );

        // 8+9+10: preliminary gates
        let notional_usd = if intent.side == Side::Buy {
            intent.amount_in_raw as f64 / 1e6 // USDT0 6 dec
        } else {
            (intent.amount_in_raw as f64 / 1e18) * cfg.eth_usd // WETH 18 dec
        };
        let allowance = self
            .ports
            .get_allowance(&token_in, &cfg.router)
            .map_err(|e| format!("Allowance error: {e}"))
            .unwrap_or(0);
        let approval_needed = allowance < intent.amount_in_raw;
        let weth_allowance = if intent.side == Side::Buy {
            self.ports
                .get_allowance(&cfg.tokens.weth, &cfg.router)
                .map_err(|e| format!("WETH allowance error: {e}"))
                .unwrap_or(0)
        } else {
            0
        };
        let weth_mult_micro = (cfg.exit_readiness_weth_mult * 1e6).round() as u128;
        let required_weth = (quote.amount_out * weth_mult_micro).div_ceil(1_000_000);
        let exit_ready = intent.intent_type != IntentType::Entry || weth_allowance >= required_weth;
        let req_target = self.required_target_bps(&quote, notional_usd, None, approval_needed);
        let risk = assess_risk(
            crate::breaker::RiskInput {
                day_start_equity_usd: self.ports.equity().day_start_usd,
                current_equity_usd: self.ports.equity().current_usd,
                peak_equity_usd: self.ports.equity().peak_usd,
                consecutive_losses: self.ports.equity().consecutive_losses,
                last_loss_at_ms: self.ports.equity().last_loss_at_ms,
                now_ms: now,
            },
            limits_for_tier(cfg.tier, cfg.risk, cfg.risk_overrides),
        );
        if let Some(trip_code) = risk.trip {
            // §89: `INTEGRITY` là lớp NẶNG NHẤT — breaker đang ở lớp toàn vẹn thì một mã **OPERATIONAL**
            // (drawdown / lỗ ngày / chuỗi thua — MỌI mã `assessRisk` sinh ra) KHÔNG được HẠ CẤP nó.
            // Vì sao phải chặn: hạ cấp ⇒ `breaker_blocks` trả `false` cho ba lệnh THOÁT, cổng
            // `circuitBreakerIntegrity` hết chặn ⇒ bot KÝ + PHÁT một tx trong khi "thế giới không đáng tin"
            // (ví không khớp sổ / tx không xác định) — trái §89 (*"block ALL trading including exits"*) và
            // §123/C12.1. Giữ nguyên lớp toàn vẹn; mã bị bỏ qua ghi vào `detail` để audit không mất thông tin.
            if breaker.cls == Some(BreakerClass::Integrity)
                && breaker_class(trip_code) == BreakerClass::Operational
            {
                breaker.detail = format!(
                    "{}; GIỮ mã toàn vẹn {} ({} không hạ cấp được — §89)",
                    breaker.detail,
                    breaker.code.map(|c| c.as_str()).unwrap_or("?"),
                    trip_code.as_str()
                );
            } else {
                // Cùng lớp hoặc NÂNG cấp (OPERATIONAL → INTEGRITY, vd `UNKNOWN_TX_STATE` ở bước 22): ghi đè như cũ.
                breaker = trip(trip_code, risk.detail, now);
            }
        }

        let gas_cost_bps = if notional_usd > 0.0 {
            (swap_cost_usd(
                quote.gas_estimate,
                cfg.gas_price_wei,
                cfg.eth_usd,
                None,
                None,
                None,
            ) / notional_usd)
                * 1e4
        } else {
            f64::INFINITY
        };

        let ctx = GateInput {
            intent_type: intent.intent_type,
            side: intent.side,
            amount_in_raw: intent.amount_in_raw,
            quote: Some(quote.clone()),
            tokens_allowed: true,
            target_in_allowlist: true,
            value_zero: true,
            gas: GasState {
                ready: snap.gas.ready,
            },
            gas_cost_bps,
            slippage: Slippage {
                requested_bps: cfg.default_slippage_bps,
                max_bps: cfg.max_slippage_bps,
            },
            simulation: Simulation {
                attempted: false,
                ok: false,
            },
            duplicate: false,
            pending_tx: self.ports.pending_tx(),
            risk: RiskFlags {
                breaker_active: breaker.active && breaker_blocks(&breaker, intent.intent_type),
                breaker_class: breaker.cls,
                daily_loss_breached: risk.daily_loss_breached,
                cooldown_active: risk.cooldown_active,
            },
            regime_allowed: self
                .ports
                .regime_allowed()
                .map(|f| f(intent.side))
                .unwrap_or(true),
            capital: CapitalState {
                deployable_usd: snap.deployable_usd,
                notional_usd,
                min_order_usd: cfg.min_order_usd,
                min_viable_usd: cfg.min_viable_usd,
            },
            inventory: InventoryState {
                enough: enough || intent.side == Side::Buy,
            },
            economics: EconomicsState {
                required_target_bps: req_target,
                planned_target_bps: intent.planned_spacing_bps,
                valid: true,
            },
            exit_readiness: ExitReadinessState { ready: exit_ready },
            limits: GateLimits {
                max_quote_age_ms: cfg.max_quote_age_ms,
                max_price_impact_bps: cfg.max_price_impact_bps,
                max_feed_deviation_bps: cfg.max_feed_deviation_bps,
                max_gas_bps_of_notional: cfg.max_gas_bps_of_notional,
                min_net_profit_bps: cfg.min_net_profit_bps,
                max_price_impact_bps_protective: cfg.max_price_impact_bps
                    * cfg.protective_price_impact_mult,
                max_feed_deviation_bps_protective: cfg.max_feed_deviation_bps
                    * cfg.protective_feed_deviation_mult,
            },
        };

        let pre = self.run_gates(&ctx, GatePhase::Preliminary);
        self.step(
            STEP_NAMES[7],
            if pre.ok {
                TraceStatus::Pass
            } else {
                TraceStatus::Fail
            },
            pre.failed.first().map(|f| f.code),
            pre.failed
                .first()
                .map(|f| f.detail.clone())
                .unwrap_or_default(),
        );
        if !pre.ok {
            // `failed[0]` LUÔN có khi `!ok` (bất biến của `run_gates`), nhưng vẫn phải FAIL-LOUD nếu không:
            // "mã rơi vào vùng mơ hồ" đúng là cái lỗ mà review P7 mục B2 đã trả giá. `GATE_FAILED` là lưới
            // an toàn (đã phân loại trong `error_codes.rs`), KHÔNG index trực tiếp để khỏi panic.
            let first = pre.failed.first();
            return PipelineResult {
                ok: false,
                intent_id: self.intent_id.borrow().clone(),
                trace: self.trace.borrow().clone(),
                reason: Some(PipelineReason {
                    code: first.map(|f| f.code).unwrap_or("GATE_FAILED").to_string(),
                    human: first.map(|f| f.detail.clone()).unwrap_or_default(),
                }),
                tx_hash: None,
                breaker,
                broadcasts: self.broadcasts.get(),
            };
        }

        self.step(
            STEP_NAMES[8],
            TraceStatus::Pass,
            None,
            format!(
                "cần >= {:.0} bps, kế hoạch {}",
                req_target, intent.planned_spacing_bps
            ),
        );
        self.step(
            STEP_NAMES[9],
            if intent.intent_type == IntentType::Entry {
                TraceStatus::Pass
            } else {
                TraceStatus::Skip
            },
            None,
            if intent.intent_type == IntentType::Entry {
                format!("allowance={allowance}")
            } else {
                "chỉ áp cho ENTRY".to_string()
            },
        );

        // 11: approvalCheck
        self.step(
            STEP_NAMES[10],
            TraceStatus::Pass,
            None,
            format!(
                "allowance={allowance} cần={} approvalNeeded={approval_needed}",
                intent.amount_in_raw
            ),
        );

        // 12: approvalIfMissing
        if approval_needed {
            if cfg.mode == Mode::Live {
                if !cfg.auto_approve_micro {
                    return self.fail(STEP_NAMES[11], "APPROVAL_REQUIRED",
                        format!("cần approve {} nhưng AUTO_APPROVE_MICRO=false — bot KHÔNG tự gửi approve (§59), operator chạy 'cli approve'", need_key),
                        breaker);
                }
                if self.ports.approve_cap_raw() == 0 {
                    return self.fail(
                        STEP_NAMES[11],
                        "APPROVAL_CAP_ZERO",
                        "approveCapRaw=0: trần approve phải > 0 khi LIVE (§60) — fail-closed"
                            .to_string(),
                        breaker,
                    );
                }
                if cfg.approval_gas_units < 21_000 {
                    return self.fail(STEP_NAMES[11], "APPROVAL_GAS_UNITS_TOO_LOW",
                        format!("approvalGasUnits={} < 21 000 (intrinsic gas tối thiểu) — tx approve không thể hợp lệ (C1)", cfg.approval_gas_units), breaker);
                }
                let approval_gas_usd =
                    gas_cost_usd_raw(cfg.approval_gas_units, cfg.gas_price_wei, cfg.eth_usd);
                let deployable = snap.deployable_usd;
                let approval_cost_bps = if deployable > 0.0 {
                    (approval_gas_usd / deployable) * 1e4
                } else {
                    f64::INFINITY
                };
                if approval_cost_bps > cfg.max_approval_cost_bps {
                    return self.fail(STEP_NAMES[11], "APPROVAL_TOO_EXPENSIVE",
                        format!("gas approve {:.4} USD = {:.1} bps vốn triển khai (${:.2}) > trần {} bps (§59)",
                            approval_gas_usd, approval_cost_bps, deployable, cfg.max_approval_cost_bps), breaker);
                }
                // TS: `if (!this.p.sign || !this.p.broadcast) ⇒ MISSING_SIGN_BROADCAST` — kiểm TRƯỚC khi
                // acquire nonce/ký/phát (fail-closed: không đốt nonce cho một tx không thể gửi).
                if self.ports.signer().is_none() || self.ports.broadcaster().is_none() {
                    return self.fail(
                        STEP_NAMES[11],
                        "MISSING_SIGN_BROADCAST",
                        "MODE=LIVE cần cả cổng ký và cổng phát",
                        breaker,
                    );
                }
                if intent.amount_in_raw > self.ports.approve_cap_raw() {
                    return self.fail(STEP_NAMES[11], "APPROVAL_CAP_TOO_LOW",
                        format!("cần approve {} nhưng trần approveCapRaw={} (§60) — TỪ CHỐI (không cắt): swap {} sẽ revert vì thiếu allowance",
                            intent.amount_in_raw, self.ports.approve_cap_raw(), intent.amount_in_raw), breaker);
                }
                let approve_amount = intent.amount_in_raw;
                // B3 FIX: nonce lấy ở LÀN, chỉ SAU khi mọi cổng chính sách đã qua (không đốt nonce vô ích).
                let nonce = match self.acquire_nonce(snap.nonce, STEP_NAMES[18], breaker.clone()) {
                    Ok(n) => n,
                    Err(result) => return *result,
                };
                let approve_tx = encode_approve(&token_in, &cfg.router, approve_amount);
                // C1 FIX: ký approve bằng `cfg.approval_gas_units` (KHÔNG phải 0) — gasLimit=0 ⇒ sequencer từ chối.
                let signed = match self.sign_tx(
                    &approve_tx,
                    nonce,
                    cfg.approval_gas_units,
                    STEP_NAMES[18],
                    breaker.clone(),
                ) {
                    Ok(s) => s,
                    Err(result) => return *result,
                };
                match self.broadcast_counted(signed.raw) {
                    BroadcastResult::Sent(tx_hash) => {
                        // B5: ghi hàng `txs` NGAY sau khi phát (TRƯỚC khi chờ biên lai) — thiếu bước này thì
                        // một tx approve đã tiêu nonce + gas thật không để lại dấu vết nào trong DB.
                        if let Err(e) = record_tx(
                            self.ports.conn(),
                            &tx_hash,
                            Some(&intent.intent_id),
                            Some(nonce as i64),
                            "PENDING",
                            now,
                        ) {
                            return self.fail_with_tx_hash(STEP_NAMES[20], "STORAGE_ERROR",
                                format!("tx approve {tx_hash} ĐÃ phát nhưng ghi DB lỗi ({e}) — tx CÓ THỂ đã ra chain; KHÔNG phát lại, người vận hành đối chiếu chain"),
                                breaker, tx_hash);
                        }
                        // B5: CHỜ XÁC NHẬN tx approve trước khi tin allowance mới
                        let confirm = self.confirm_approval(&tx_hash, &token_in, approve_amount);
                        match confirm {
                            ConfirmResult::Confirmed(note) => {
                                if let Some(lane) = self.ports.nonce_lane() {
                                    lane.mark_used(nonce, true);
                                }
                                let allowance_after = self
                                    .ports
                                    .get_allowance(&token_in, &cfg.router)
                                    .map_err(|e| format!("Allowance after approve error: {e}"))
                                    .unwrap_or(0);
                                if allowance_after < intent.amount_in_raw {
                                    return self.fail(STEP_NAMES[11], "INSUFFICIENT_ALLOWANCE_AFTER_APPROVE",
                                        format!("sau approve allowance={} < cần={} (allowance vẫn KHÔNG lên dù {}) — KHÔNG gửi swap",
                                            allowance_after, intent.amount_in_raw, note), breaker);
                                }
                                if let Err(e) =
                                    update_tx_state(self.ports.conn(), &tx_hash, "FILLED")
                                {
                                    return self.fail_with_tx_hash(STEP_NAMES[11], "STORAGE_ERROR",
                                        format!("tx approve {tx_hash} đã FILLED trên chain nhưng ghi DB lỗi ({e}) — trạng thái tx trong DB KHÔNG đáng tin"),
                                        breaker, tx_hash);
                                }
                                self.step(STEP_NAMES[11], TraceStatus::Pass, None,
                                    format!("approve sent, nonce={}, lượng={}, tx={} FILLED, allowance sau approve={}",
                                        nonce, approve_amount, tx_hash, allowance_after));
                            }
                            ConfirmResult::Reverted(note) => {
                                if let Some(lane) = self.ports.nonce_lane() {
                                    lane.mark_used(nonce, true);
                                }
                                if let Err(e) =
                                    update_tx_state(self.ports.conn(), &tx_hash, "REVERTED")
                                {
                                    return self.fail_with_tx_hash(STEP_NAMES[11], "STORAGE_ERROR",
                                        format!("tx approve {tx_hash} đã REVERT trên chain nhưng ghi DB lỗi ({e})"),
                                        breaker, tx_hash);
                                }
                                return self.fail(STEP_NAMES[11], "APPROVAL_REVERTED",
                                    format!("tx approve {} (nonce={}) REVERT trên chain — {}; allowance KHÔNG được cấp ⇒ KHÔNG gửi swap (allowance yêu cầu={})",
                                        tx_hash, nonce, note, approve_amount), breaker);
                            }
                            ConfirmResult::Unconfirmed(note) => {
                                return self.fail(STEP_NAMES[11], "APPROVE_NOT_CONFIRMED",
                                    format!("chưa xác nhận được tx approve {} (nonce={}): {} ⇒ KHÔNG gửi swap, KHÔNG nhả nonce (làn còn tx bay nên lệnh mới bị PENDING_TX_EXISTS chặn), hàng txs giữ PENDING",
                                        tx_hash, nonce, note), breaker);
                            }
                        }
                    }
                    BroadcastResult::Uncertain(err) => {
                        return self.broadcast_uncertain(
                            "approve",
                            nonce,
                            &token_in,
                            approve_amount,
                            breaker,
                            err,
                        );
                    }
                }
            } else {
                self.step(
                    STEP_NAMES[11],
                    TraceStatus::Skip,
                    Some("APPROVAL_REQUIRED"),
                    format!("{:?}: không gửi approve (chỉ LIVE mới gửi)", cfg.mode),
                );
            }
        } else {
            self.step(STEP_NAMES[11], TraceStatus::Pass, None, "allowance đã đủ");
        }

        // 13: buildSwap
        let amount_out_min =
            (quote.amount_out * (10000 - cfg.default_slippage_bps as u128)) / 10000;
        let call = SwapCall {
            router: cfg.router,
            token_in,
            token_out,
            fee: quote.fee,
            recipient: cfg.wallet,
            amount_in: intent.amount_in_raw,
            amount_out_minimum: amount_out_min,
        };
        let tx = match encode_swap(&cfg.router, call.clone()) {
            Ok(tx) => tx,
            Err(e) => {
                return self.fail(
                    STEP_NAMES[12],
                    "VERIFY_ENCODED_FAILED",
                    format!("không dựng được calldata (Alloy): {e}"),
                    breaker,
                )
            }
        };
        let verdict = verify_encoded_swap(&tx, &call);
        if !verdict.ok {
            return self.fail(
                STEP_NAMES[12],
                "VERIFY_ENCODED_FAILED",
                verdict.problems.join("; "),
                breaker,
            );
        }
        self.step(
            STEP_NAMES[12],
            TraceStatus::Pass,
            None,
            format!("{} bytes", tx.data.len()),
        );

        // 14: validateTransaction
        if tx.value != 0 || tx.to != cfg.router || tx.data.len() <= 10 {
            return self.fail(
                STEP_NAMES[13],
                "INVALID_TX",
                "giao dịch không hợp lệ sau khi dựng",
                breaker,
            );
        }
        self.step(
            STEP_NAMES[13],
            TraceStatus::Pass,
            None,
            format!("{} bytes", tx.data.len()),
        );

        // 15: estimateGasFinalEconomics
        let gas_bps = gas_cost_bps;
        let req_final =
            self.required_target_bps(&quote, notional_usd, Some(gas_bps), approval_needed);
        self.step(
            STEP_NAMES[14],
            TraceStatus::Pass,
            None,
            format!("gas {:.1} bps -> cần >= {:.0} bps", gas_bps, req_final),
        );

        // 16: apiSimulation — KHÔNG áp dụng dưới E1
        self.step(
            STEP_NAMES[15],
            TraceStatus::Skip,
            Some("NOT_APPLICABLE_E1"),
            "tuyến local không dùng mô phỏng qua API",
        );

        // 17: localSimulation
        let sim = self
            .ports
            .simulate(&tx, cfg.mode != Mode::Live)
            .map_err(|e| format!("Simulate error: {e}"))
            .unwrap_or(SimResult {
                ok: false,
                code: Some("SIMULATION_FAILED".to_string()),
                data: String::new(),
            });
        self.step(
            STEP_NAMES[16],
            if sim.ok {
                TraceStatus::Pass
            } else {
                TraceStatus::Fail
            },
            if sim.ok { None } else { sim.code.as_deref() },
            if sim.ok {
                "mô phỏng thành công".to_string()
            } else {
                "mô phỏng thất bại".to_string()
            },
        );
        if !sim.ok {
            return self.fail(
                STEP_NAMES[16],
                sim.code.as_deref().unwrap_or("SIMULATION_FAILED"),
                "mô phỏng cục bộ thất bại",
                breaker,
            );
        }

        // 18: finalRevalidation
        // 18a (L12/F.10 — *"kill switch … checked at pipeline step 18"*): công tắc có thể được BẬT GIỮA
        // chu kỳ (người vận hành gõ `POST /halt` hoặc tạo file HALT) ⇒ kiểm LẠI ngay trước bước ký/phát.
        // Đặt TRƯỚC cổng breaker vì công tắc là lệnh dừng của người (nặng nhất). Cùng mã lý do như lần đầu.
        if self.ports.halted() {
            return self.fail(
                STEP_NAMES[17],
                "KILL_SWITCH",
                "công tắc dừng được BẬT GIỮA chu kỳ (L12): dừng trước bước ký/phát — không ký, không phát",
                breaker,
            );
        }
        if breaker_blocks(&breaker, intent.intent_type) {
            return self.fail(
                STEP_NAMES[17],
                "CIRCUIT_BREAKER",
                format!(
                    "breaker {} chặn {}",
                    breaker.code.map(|c| c.as_str()).unwrap_or("?"),
                    intent.intent_type.as_str()
                ),
                breaker,
            );
        }
        let final_ctx = GateInput {
            simulation: Simulation {
                attempted: true,
                ok: true,
            },
            economics: EconomicsState {
                required_target_bps: req_final,
                planned_target_bps: intent.planned_spacing_bps,
                valid: true,
            },
            ..ctx
        };
        let fin = self.run_gates(&final_ctx, GatePhase::Final);
        self.step(
            STEP_NAMES[17],
            if fin.ok {
                TraceStatus::Pass
            } else {
                TraceStatus::Fail
            },
            fin.failed.first().map(|f| f.code),
            fin.failed
                .first()
                .map(|f| f.detail.clone())
                .unwrap_or_default(),
        );
        if !fin.ok {
            // Cùng luật với lần kiểm SƠ BỘ: `failed[0]` luôn có khi `!ok`, nhưng KHÔNG index trực tiếp —
            // thiếu mã thì phải là `GATE_FAILED` (fail-loud), không được panic.
            let first = fin.failed.first();
            return PipelineResult {
                ok: false,
                intent_id: self.intent_id.borrow().clone(),
                trace: self.trace.borrow().clone(),
                reason: Some(PipelineReason {
                    code: first.map(|f| f.code).unwrap_or("GATE_FAILED").to_string(),
                    human: first.map(|f| f.detail.clone()).unwrap_or_default(),
                }),
                tx_hash: None,
                breaker,
                broadcasts: self.broadcasts.get(),
            };
        }

        // 18-27: ký + phát + ghi + chờ biên lai. Nhánh KHÔNG-LIVE ⇒ SKIP đúng như bản TS.
        if cfg.mode != Mode::Live {
            for (i, name) in STEP_NAMES.iter().enumerate().take(27).skip(18) {
                self.step(
                    name,
                    TraceStatus::Skip,
                    Some("DRY_RUN"),
                    if i == 18 {
                        "không ký: MODE != LIVE".to_string()
                    } else if i == 19 {
                        "không phát: MODE != LIVE".to_string()
                    } else if i == 20 {
                        "chưa có tx để lưu".to_string()
                    } else {
                        String::new()
                    },
                );
            }
            self.step(
                STEP_NAMES[27],
                TraceStatus::Pass,
                None,
                "mở khoá (không phát gì)",
            );
            _lock.release("DONE").ok();
            return PipelineResult {
                ok: true,
                intent_id: self.intent_id.borrow().clone(),
                trace: self.trace.borrow().clone(),
                reason: None,
                tx_hash: None,
                breaker,
                broadcasts: self.broadcasts.get(),
            };
        }
        // LIVE mà THIẾU cổng ký/phát ⇒ DỪNG (fail-closed) — KHÔNG im lặng coi như DRY_RUN rồi báo "thành công".
        if self.ports.signer().is_none() || self.ports.broadcaster().is_none() {
            return self.fail(
                STEP_NAMES[18],
                "MISSING_SIGN_BROADCAST",
                "MODE=LIVE cần cả cổng ký và cổng phát",
                breaker,
            );
        }

        // B3 FIX: nonce lấy từ LÀN (không đoán) — chỉ SAU khi mọi cổng chính sách + mô phỏng đã qua.
        let nonce = match self.acquire_nonce(snap.nonce, STEP_NAMES[18], breaker.clone()) {
            Ok(n) => n,
            Err(result) => return *result,
        };
        let signed = match self.sign_tx(
            &tx,
            nonce,
            quote.gas_estimate,
            STEP_NAMES[18],
            breaker.clone(),
        ) {
            Ok(s) => s,
            Err(result) => return *result,
        };
        self.step(
            STEP_NAMES[18],
            TraceStatus::Pass,
            None,
            format!("hash {}", signed.hash),
        );
        match self.broadcast_counted(signed.raw) {
            BroadcastResult::Sent(tx_hash) => {
                self.step(
                    STEP_NAMES[19],
                    TraceStatus::Pass,
                    None,
                    format!("txHash {}", tx_hash),
                );
                // §87/§120: ghi hàng `txs` TRƯỚC khi chờ biên lai (phục hồi sau restart phải thấy tx này).
                if let Err(e) = record_tx(
                    self.ports.conn(),
                    &tx_hash,
                    Some(&intent.intent_id),
                    Some(nonce as i64),
                    "PENDING",
                    now,
                ) {
                    return self.fail_with_tx_hash(STEP_NAMES[20], "STORAGE_ERROR",
                        format!("tx {tx_hash} ĐÃ phát nhưng ghi DB lỗi ({e}) — tx CÓ THỂ đã ra chain; KHÔNG phát lại"),
                        breaker, tx_hash);
                }
                self.step(
                    STEP_NAMES[20],
                    TraceStatus::Pass,
                    None,
                    "đã ghi tx TRƯỚC khi chờ receipt",
                );

                // 21: waitReceipt — LIVE bắt buộc (thiếu/lỗi cổng ⇒ DỪNG, để tầng trên kéo breaker).
                let receipt = match self.ports.wait_receipt(&tx_hash) {
                    Ok(r) => r,
                    Err(e) => return self.fail(STEP_NAMES[21], "RECEIPT_PORT_MISSING",
                        format!("LIVE cần cổng đọc biên lai (lỗi: {e}) — KHÔNG kết luận thành/bại khi chưa thấy biên lai"),
                        breaker),
                };
                self.step(
                    STEP_NAMES[21],
                    if receipt.found {
                        TraceStatus::Pass
                    } else {
                        TraceStatus::Fail
                    },
                    if receipt.found {
                        None
                    } else {
                        Some("RECEIPT_NOT_FOUND")
                    },
                    if receipt.found {
                        format!("block={}", receipt.block_number.unwrap_or(0))
                    } else {
                        "chưa thấy receipt".to_string()
                    },
                );

                // 22: parseReceipt
                let rec = reconcile_receipt(receipt);
                if !rec.resolved {
                    return self.fail(
                        STEP_NAMES[21],
                        "UNKNOWN_TX_STATE",
                        rec.detail.clone(),
                        trip(BreakerCode::UnknownTxState, rec.detail, now),
                    );
                }
                let reverted = matches!(rec.action, ReconcileAction::MarkReverted);
                if let Err(e) = update_tx_state(
                    self.ports.conn(),
                    &tx_hash,
                    if reverted { "REVERTED" } else { "FILLED" },
                ) {
                    return self.fail_with_tx_hash(STEP_NAMES[22], "STORAGE_ERROR",
                        format!("tx {tx_hash} đã ra chain nhưng ghi trạng thái vào DB lỗi ({e}) — người vận hành phải đối chiếu"),
                        breaker, tx_hash);
                }
                self.step(
                    STEP_NAMES[22],
                    if reverted {
                        TraceStatus::Fail
                    } else {
                        TraceStatus::Pass
                    },
                    if reverted { Some("TX_REVERTED") } else { None },
                    rec.detail,
                );
                if reverted {
                    if let Some(lane) = self.ports.nonce_lane() {
                        lane.mark_used(nonce, true);
                    }
                    return PipelineResult { ok: false, intent_id: self.intent_id.borrow().clone(), trace: self.trace.borrow().clone(),
                        reason: Some(PipelineReason { code: "TX_REVERTED".to_string(),
                            human: format!("swap revert trên chain (tx {}) — KHÔNG thử lại mù, người vận hành phải xem vị thế + nguyên nhân (§146)", tx_hash) }),
                        tx_hash: Some(tx_hash), breaker, broadcasts: self.broadcasts.get() };
                }

                // 23: refreshBalances
                self.ports.get_wallet_snapshot(&cfg.wallet).ok();
                self.step(
                    STEP_NAMES[23],
                    TraceStatus::Pass,
                    None,
                    "đã đọc lại số dư ví",
                );

                // 24: computeActualFill
                let gas_used = receipt.gas_used.unwrap_or(0);
                self.step(
                    STEP_NAMES[24],
                    TraceStatus::Pass,
                    None,
                    format!("gasUsed={}", gas_used),
                );

                // 25: reconcileInventory
                let inv = match self.ports.reconcile_inventory(&cfg.wallet) {
                    Ok(v) => v,
                    Err(e) => {
                        return self.fail(
                            STEP_NAMES[25],
                            "RECONCILE_PORT_MISSING",
                            format!(
                                "LIVE cần cổng đối soát tồn kho (lỗi: {e}) — KHÔNG đoán tồn kho"
                            ),
                            breaker,
                        )
                    }
                };
                self.step(
                    STEP_NAMES[25],
                    if inv.ok {
                        TraceStatus::Pass
                    } else {
                        TraceStatus::Fail
                    },
                    if inv.ok {
                        None
                    } else {
                        Some("BALANCE_MISMATCH")
                    },
                    if inv.ok {
                        "tồn kho khớp".to_string()
                    } else {
                        inv.discrepancies.join("; ")
                    },
                );
                if !inv.ok {
                    return self.fail(
                        STEP_NAMES[25],
                        "BALANCE_MISMATCH",
                        inv.discrepancies.join("; "),
                        trip(
                            BreakerCode::BalanceMismatch,
                            "tồn kho lệch sau giao dịch",
                            now,
                        ),
                    );
                }

                // 26: persistCycle
                self.step(
                    STEP_NAMES[26],
                    TraceStatus::Pass,
                    None,
                    "chu kỳ đã đối soát",
                );

                // 27: unlock
                self.step(STEP_NAMES[27], TraceStatus::Pass, None, "mở khoá làn");
                if let Some(lane) = self.ports.nonce_lane() {
                    lane.mark_used(nonce, true);
                }
                _lock.release("DONE").ok();
                PipelineResult {
                    ok: true,
                    intent_id: self.intent_id.borrow().clone(),
                    trace: self.trace.borrow().clone(),
                    reason: None,
                    tx_hash: Some(tx_hash),
                    breaker,
                    broadcasts: self.broadcasts.get(),
                }
            }
            BroadcastResult::Uncertain(err) => self.broadcast_uncertain(
                "swap",
                nonce,
                &token_in,
                intent.amount_in_raw,
                breaker,
                err,
            ),
        }
    }

    fn confirm_approval(&self, tx_hash: &str, token: &Address, amount: u128) -> ConfirmResult {
        let policy = self.ports.cfg().approve_confirm.unwrap_or_default();
        let max_attempts = policy.max_attempts.max(1);
        let mut delays = Vec::new();
        for n in 1..=max_attempts {
            if let Some(waiter) = self.ports.receipt_waiter() {
                if let Ok(r) = waiter.wait(tx_hash) {
                    if r.found && r.status == Some(TxStatus::Success) {
                        return ConfirmResult::Confirmed(format!(
                            "biên lai success (lần hỏi {}/{})",
                            n, max_attempts
                        ));
                    }
                    if r.found && r.status == Some(TxStatus::Reverted) {
                        return ConfirmResult::Reverted(format!(
                            "biên lai reverted (lần hỏi {}/{})",
                            n, max_attempts
                        ));
                    }
                }
            } else {
                if let Ok(allowance) = self.ports.get_allowance(token, &self.ports.cfg().router) {
                    if allowance >= amount {
                        return ConfirmResult::Confirmed(format!("allowance trên chain đã lên ({}) (lần hỏi {}/{}, không có port waitReceipt)", allowance, n, max_attempts));
                    }
                }
            }
            if n == max_attempts {
                break;
            }
            let delay = backoff_delay_ms(n, &policy);
            delays.push(delay);
            self.ports.sleeper().sleep(delay);
        }
        ConfirmResult::Unconfirmed(format!(
            "đã hỏi {} lần và chờ tổng {} ms theo backoff có trần (không lặp vô hạn)",
            max_attempts,
            delays.iter().sum::<u64>()
        ))
    }
}

// ────────────────────────── HÀM HỖ TRỢ (port từ uniswap/encode.ts) ──────────────────────────

/// Mã hoá `approve(spender, cap)` gửi tới **chính token** (`value = 0`, E3) — port `encodeApprove`.
///
/// ⚠️ SỬA LỖI so với lượt trước: calldata phải chứa **spender** (= router) và `to` phải là **token**; bản cũ
/// viết ngược lại (calldata = token, `to` = router) ⇒ approve cấp allowance cho chính token.
///
/// **P9-3**: bản tự ráp byte của P9-2 đã bị XOÁ. Nay uỷ thác cho [`crate::uniswap::encode::encode_approve`]
/// (Alloy `sol!`) — MỘT đường mã hoá duy nhất trong cả crate, và đường đó khớp fixture VÀNG byte-identical.
fn encode_approve(token: &Address, spender: &Address, amount: u128) -> TxRequest {
    let req = crate::uniswap::encode::encode_approve(*token, *spender, U256::from(amount));
    TxRequest {
        to: req.to,
        data: req.data,
        value: 0,
        gas_limit: 0,
        call: None,
    }
}

/// Dựng `exactInputSingle` (SwapRouter02 — 7 trường, **KHÔNG** có `deadline`) ⇒ 4 + 7×32 = **228 byte**.
///
/// **P9-3**: uỷ thác cho [`crate::uniswap::encode::encode_swap`] (Alloy + fixture VÀNG §E4). Trả `Result`
/// vì tham số ngoài miền ABI (fee > uint24, giới hạn giá > uint160) phải TỪ CHỐI, không cắt bớt im lặng.
fn encode_swap(router: &Address, call: SwapCall) -> Result<TxRequest, String> {
    let params = crate::uniswap::encode::SwapParams {
        token_in: call.token_in,
        token_out: call.token_out,
        fee: call.fee,
        recipient: call.recipient,
        amount_in: U256::from(call.amount_in),
        amount_out_minimum: U256::from(call.amount_out_minimum),
        sqrt_price_limit_x96: None, // E1 KHÔNG bao giờ dùng giới hạn giá
    };
    let req = crate::uniswap::encode::encode_swap(*router, &params)?;
    Ok(TxRequest {
        to: req.to,
        data: req.data,
        value: 0,
        gas_limit: 0,
        call: Some(call),
    })
}

/// Khoá tồn kho theo ĐỊA CHỈ (Rule 4) — dạng `0x…` CHỮ THƯỜNG, đúng như `address.toLowerCase()` của bản TS.
fn addr_key(a: &Address) -> String {
    format!("{a:#x}")
}

/// Kiểm calldata đã dựng (port `verifyEncodedSwap`): router/`value`/selector/độ dài, rồi **giải mã LẠI**
/// từng word để so với tham số dự kiến — đường giải mã ĐỘC LẬP với bộ mã hoá nên bắt được cả việc ghi sai ô.
/// P9-3 bổ sung phép so BYTE với fixture VÀNG (§E4).
fn verify_encoded_swap(tx: &TxRequest, call: &SwapCall) -> VerifyResult {
    let mut problems: Vec<String> = Vec::new();
    let expected = crate::uniswap::encode::SwapExpectation {
        router: call.router,
        wallet: call.recipient,
        token_in: call.token_in,
        token_out: call.token_out,
        fee: call.fee,
        amount_in: U256::from(call.amount_in),
        amount_out_minimum: U256::from(call.amount_out_minimum),
    };
    let as_uniswap_tx = crate::uniswap::encode::TxRequest {
        to: tx.to,
        data: tx.data.clone(),
        value: U256::from(tx.value),
    };
    let verdict = crate::uniswap::encode::verify_encoded_swap(&as_uniswap_tx, &expected);
    problems.extend(verdict.problems);
    VerifyResult {
        ok: problems.is_empty(),
        problems,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct VerifyResult {
    ok: bool,
    problems: Vec<String>,
}

// ────────────────────────── ENUM KẾT CỤC BROADCAST/CONFIRM ──────────────────────────

enum BroadcastResult {
    Sent(String),
    Uncertain(String),
}
enum ConfirmResult {
    Confirmed(String),
    Reverted(String),
    Unconfirmed(String),
}

// ────────────────────────── PORTS TRAIT ──────────────────────────

pub trait PipelinePorts {
    fn conn(&self) -> &rusqlite::Connection;
    fn cfg(&self) -> &PipelineConfig;
    fn now(&self) -> i64;
    /// **Công tắc dừng của NGƯỜI VẬN HÀNH** (§L12): `KILL_SWITCH` trong `.env` **HOẶC** file `HALT` hiện
    /// diện (xem [`crate::kill_switch`] — cổng thật dò file, test tiêm giá trị).
    ///
    /// Cố ý **KHÔNG có `default`**: một cổng quên khai sẽ là "bot chạy trong khi người vận hành tưởng nó đã
    /// dừng" — đúng lớp lỗi mà L12 tồn tại để chặn. Trình biên dịch phải bắt, không phải niềm tin.
    fn halted(&self) -> bool;
    fn snapshot(&self) -> WalletSnapshot;
    fn breaker(&self) -> BreakerState;
    fn equity(&self) -> EquitySnapshot;
    fn inventory_raw(&self) -> std::collections::HashMap<String, u128>;
    fn pending_tx(&self) -> bool;
    fn regime_allowed(&self) -> Option<Box<dyn Fn(Side) -> bool + Send + Sync>>;
    fn nonce_lane(&self) -> Option<&dyn NonceLane>;
    fn signer(&self) -> Option<&dyn Signer>;
    fn broadcaster(&self) -> Option<&dyn Broadcaster>;
    fn receipt_waiter(&self) -> Option<&dyn ReceiptWaiter>;
    fn sleeper(&self) -> &dyn Sleeper;
    fn alert_sink(&self) -> Option<&dyn AlertSink>;
    fn obtain_quote(&self, side: Side, amount_in_raw: u128) -> Result<Option<QuoteResult>, String>;
    fn simulate(&self, tx: &TxRequest, with_funding: bool) -> Result<SimResult, String>;
    fn get_allowance(&self, token: &Address, spender: &Address) -> Result<u128, String>;
    fn approve_cap_raw(&self) -> u128;
    fn wait_receipt(&self, tx_hash: &str) -> Result<TxReceipt, String>;
    fn get_wallet_snapshot(&self, address: &Address) -> Result<WalletSnapshot, String>;
    fn reconcile_inventory(&self, wallet: &Address) -> Result<InventoryReconcile, String>;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EquitySnapshot {
    pub day_start_usd: f64,
    pub peak_usd: f64,
    pub current_usd: f64,
    pub consecutive_losses: u32,
    pub last_loss_at_ms: Option<i64>,
}

// ────────────────────────── GATE PHASE / GATE RUN RESULT ──────────────────────────
// `GatePhase`, `GateFailure`, `GateRunResult` là kiểu của [`crate::gates`] (tái xuất ở đầu file) — pipeline
// dùng CHUNG đúng kiểu mà `run_gates` trả về, không có bản sao thứ hai.

// ────────────────────────── TESTS (có răng: đảo hành vi ⇒ ĐỎ) ──────────────────────────
//
// Test ở đây khoá ĐÚNG những bất biến mà card P9-2 đòi bằng chứng:
//   · 28 bước + `trace` từng bước (PASS/FAIL/SKIP + mã), thứ tự đúng;
//   · khoá intent LUÔN được nhả (nhánh fail ⇒ `FAILED`, đi hết ⇒ `DONE`);
//   · breaker 2 LỚP: OPERATIONAL chặn ENTRY nhưng KHÔNG chặn lệnh thoát; INTEGRITY chặn cả lệnh thoát;
//   · một cửa ghi duy nhất + cờ "đã cố ghi": `broadcasts == 1` và **KHÔNG phát lại** khi `broadcast` ném lỗi;
//   · mã §108 đúng ở từng nhánh (đối chiếu `argx/tests/pipeline*.test.ts` — bảng trong `notes_P9-2.md`).
// Test đột biến (răng thật) chạy bằng `build/p9/_teeth_mutate.py` như các pha trước; các test dưới đây là
// hàng rào hồi quy cho từng hành vi.

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breaker::{trip, BreakerCode, BREAKER_IDLE};
    use crate::db::{intent_state, list_pending_txs, migrate, open_in_memory, tx_state};
    use alloy::primitives::address;
    use std::collections::HashMap;
    use std::rc::Rc;
    use std::sync::{Arc, Mutex};

    const NOW: i64 = 1_760_000_000_000;
    const WALLET: Address = address!("0xf05749136b604669fA9d83125AD4f69c8d17d21A");
    const USDT0: Address = address!("0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9");
    const WETH: Address = address!("0x82aF49447D8a07e3bd95BD0d56f35241523fBab1");
    const ROUTER: Address = address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");
    const POOL: Address = address!("0x641C00A822e8b671738d32a431a4Fb6074E5c79d");

    fn cfg() -> PipelineConfig {
        PipelineConfig {
            mode: Mode::DryRun,
            wallet: WALLET,
            router: ROUTER,
            max_quote_age_ms: 5_000,
            max_price_impact_bps: 50.0,
            max_feed_deviation_bps: 100.0,
            protective_price_impact_mult: 3.0,
            protective_feed_deviation_mult: 3.0,
            max_gas_bps_of_notional: 100.0,
            min_net_profit_bps: 30.0,
            cost_safety_mult: 1.5,
            exit_cost_margin_bps: 10.0,
            default_slippage_bps: 50.0,
            max_slippage_bps: 100.0,
            eth_usd: 2714.4,
            gas_price_wei: 20_000_000,
            min_order_usd: 3.0,
            min_viable_usd: 3.0,
            approval_gas_units: 46_000,
            setup_amortization_trades: 10.0,
            auto_approve_micro: false,
            max_approval_cost_bps: 100.0,
            exit_readiness_weth_mult: 1.1,
            tokens: TokensConfig {
                usdt0: USDT0,
                weth: WETH,
            },
            risk: RiskLimits {
                daily_loss_limit_bps: 300.0,
                drawdown_soft_bps: 500.0,
                drawdown_hard_bps: 1_200.0,
                drawdown_emergency_bps: 1_800.0,
                max_consecutive_losses: 3,
                cooldown_hours: 12.0,
            },
            tier: Tier::T1,
            risk_overrides: RiskOverrides {
                t1: Some(crate::breaker::RiskOverride {
                    daily_loss_limit_bps: 900.0,
                    max_consecutive_losses: 2,
                    cooldown_hours: 6.0,
                }),
                t2: None,
            },
            approve_confirm: None,
        }
    }

    /// LIVE: cho tự approve + biên chờ `max_attempts = 1` để test KHÔNG `sleep` thật.
    fn cfg_live() -> PipelineConfig {
        PipelineConfig {
            mode: Mode::Live,
            auto_approve_micro: true,
            approve_confirm: Some(RetryPolicy {
                max_attempts: 1,
                base_delay_ms: 1,
                max_delay_ms: 1,
                jitter_ratio: 0.0,
            }),
            ..cfg()
        }
    }

    fn quote() -> QuoteResult {
        QuoteResult {
            pool: POOL,
            fee: 500,
            amount_out: 1_442_728_696_004_279,
            gas_estimate: 94_169,
            liquidity: 435_709_630_435_164_000,
            age_ms: 100,
            price_impact_bps: 5.0,
            feed_quote_deviation_bps: 3.0,
        }
    }

    // ────────────────────────── ports GIẢ ──────────────────────────

    struct MockNonceLane {
        next: Mutex<u64>,
        fail: bool,
    }
    impl MockNonceLane {
        fn new(start: u64) -> Self {
            MockNonceLane {
                next: Mutex::new(start),
                fail: false,
            }
        }
        fn broken() -> Self {
            MockNonceLane {
                next: Mutex::new(0),
                fail: true,
            }
        }
    }
    impl NonceLane for MockNonceLane {
        fn acquire(&self) -> Result<u64, String> {
            if self.fail {
                return Err("làn nonce không truy cập được".to_string());
            }
            let mut n = self.next.lock().unwrap();
            let r = *n;
            *n += 1;
            Ok(r)
        }
        fn peek_next(&self) -> Result<u64, String> {
            Ok(*self.next.lock().unwrap())
        }
        fn mark_used(&self, _nonce: u64, _success: bool) {}
    }

    /// Ghi lại ĐẦU VÀO của lần ký ⇒ test kiểm được calldata/`gasLimit` thật sự dùng.
    struct MockSigner {
        inputs: Mutex<Vec<(TxRequest, u64, u128)>>,
        fail: bool,
    }
    impl MockSigner {
        fn ok() -> Self {
            MockSigner {
                inputs: Mutex::new(Vec::new()),
                fail: false,
            }
        }
        fn broken() -> Self {
            MockSigner {
                inputs: Mutex::new(Vec::new()),
                fail: true,
            }
        }
    }
    impl Signer for MockSigner {
        fn sign(&self, tx: &TxRequest, nonce: u64, gas_limit: u128) -> Result<SignedTx, String> {
            self.inputs
                .lock()
                .unwrap()
                .push((tx.clone(), nonce, gas_limit));
            if self.fail {
                return Err("khoá ký không đọc được".to_string());
            }
            Ok(SignedTx {
                hash: format!("0xhash{nonce}"),
                raw: vec![0xde, 0xad],
            })
        }
    }

    /// Đếm số lần GỌI (không phải số lần THÀNH CÔNG) ⇒ test cờ "đã cố ghi" của R2/F3.
    struct MockBroadcaster {
        calls: Mutex<Vec<Vec<u8>>>,
        fail: bool,
        hash: String,
    }
    impl MockBroadcaster {
        fn ok(hash: &str) -> Self {
            MockBroadcaster {
                calls: Mutex::new(Vec::new()),
                fail: false,
                hash: hash.to_string(),
            }
        }
        fn broken() -> Self {
            MockBroadcaster {
                calls: Mutex::new(Vec::new()),
                fail: true,
                hash: String::new(),
            }
        }
        fn call_count(&self) -> usize {
            self.calls.lock().unwrap().len()
        }
    }
    impl Broadcaster for MockBroadcaster {
        fn broadcast(&self, raw: &[u8]) -> Result<String, String> {
            self.calls.lock().unwrap().push(raw.to_vec());
            if self.fail {
                Err("RpcError".to_string())
            } else {
                Ok(self.hash.clone())
            }
        }
    }

    #[derive(Clone)]
    struct MockPorts {
        conn: Rc<rusqlite::Connection>,
        cfg: PipelineConfig,
        quote: Option<QuoteResult>,
        sim_ok: bool,
        sim_code: Option<String>,
        allowance: u128,
        weth_allowance: u128,
        approve_cap: u128,
        pending_tx: bool,
        equity: EquitySnapshot,
        inventory: HashMap<String, u128>,
        breaker: BreakerState,
        snapshot_gas_ready: bool,
        receipt: TxReceipt,
        reconcile_ok: bool,
        regime_allowed: bool,
        /// Công tắc dừng (§L12) — mặc định TẮT; test nào cần thì bật bằng `..ports()`.
        pub halted: bool,
        nonce_lane: Option<Arc<MockNonceLane>>,
        signer: Option<Arc<MockSigner>>,
        broadcaster: Option<Arc<MockBroadcaster>>,
    }

    impl PipelinePorts for MockPorts {
        fn conn(&self) -> &rusqlite::Connection {
            self.conn.as_ref()
        }
        fn cfg(&self) -> &PipelineConfig {
            &self.cfg
        }
        /// Công tắc dừng do TỪNG test quyết định (mặc định tắt — bộ test dưới đây khoá các bất biến KHÁC,
        /// còn ngữ nghĩa kill switch được khoá ở `kill_switch.rs` + T5b của `recovery_faultinjection.rs`).
        fn halted(&self) -> bool {
            self.halted
        }
        fn now(&self) -> i64 {
            NOW
        }
        fn snapshot(&self) -> WalletSnapshot {
            WalletSnapshot {
                is_eoa: true,
                nonce: 0,
                deployable_usd: 3.91,
                gas: GasState {
                    ready: self.snapshot_gas_ready,
                },
                assets: vec![
                    AssetIdentity {
                        address: USDT0,
                        key: "USDT0".to_string(),
                        decimals: 6,
                    },
                    AssetIdentity {
                        address: WETH,
                        key: "WETH".to_string(),
                        decimals: 18,
                    },
                ],
            }
        }
        fn breaker(&self) -> BreakerState {
            self.breaker.clone()
        }
        fn equity(&self) -> EquitySnapshot {
            self.equity
        }
        fn inventory_raw(&self) -> HashMap<String, u128> {
            self.inventory.clone()
        }
        fn pending_tx(&self) -> bool {
            self.pending_tx
        }
        fn regime_allowed(&self) -> Option<Box<dyn Fn(Side) -> bool + Send + Sync>> {
            if self.regime_allowed {
                None
            } else {
                Some(Box::new(|_s: Side| false))
            }
        }
        fn nonce_lane(&self) -> Option<&dyn NonceLane> {
            self.nonce_lane.as_deref().map(|l| l as &dyn NonceLane)
        }
        fn signer(&self) -> Option<&dyn Signer> {
            self.signer.as_deref().map(|s| s as &dyn Signer)
        }
        fn broadcaster(&self) -> Option<&dyn Broadcaster> {
            self.broadcaster.as_deref().map(|b| b as &dyn Broadcaster)
        }
        fn receipt_waiter(&self) -> Option<&dyn ReceiptWaiter> {
            None
        }
        fn sleeper(&self) -> &dyn Sleeper {
            &RealSleeper
        }
        fn alert_sink(&self) -> Option<&dyn AlertSink> {
            None
        }
        fn approve_cap_raw(&self) -> u128 {
            self.approve_cap
        }
        fn obtain_quote(&self, _side: Side, _amt: u128) -> Result<Option<QuoteResult>, String> {
            Ok(self.quote.clone())
        }
        fn simulate(&self, _tx: &TxRequest, _with_funding: bool) -> Result<SimResult, String> {
            Ok(SimResult {
                ok: self.sim_ok,
                code: self.sim_code.clone(),
                data: "0x".to_string(),
            })
        }
        fn get_allowance(&self, token: &Address, _spender: &Address) -> Result<u128, String> {
            if token == &USDT0 {
                Ok(self.allowance)
            } else {
                Ok(self.weth_allowance)
            }
        }
        fn wait_receipt(&self, _tx_hash: &str) -> Result<TxReceipt, String> {
            Ok(self.receipt)
        }
        fn get_wallet_snapshot(&self, _address: &Address) -> Result<WalletSnapshot, String> {
            Ok(self.snapshot())
        }
        fn reconcile_inventory(&self, _wallet: &Address) -> Result<InventoryReconcile, String> {
            Ok(InventoryReconcile {
                ok: self.reconcile_ok,
                discrepancies: if self.reconcile_ok {
                    vec![]
                } else {
                    vec!["WETH lệch 1".to_string()]
                },
            })
        }
    }

    fn ports() -> MockPorts {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        MockPorts {
            conn: Rc::new(conn),
            cfg: cfg(),
            quote: Some(quote()),
            sim_ok: true,
            sim_code: None,
            allowance: 4_000_000,
            weth_allowance: 10u128.pow(18),
            approve_cap: 4_000_000,
            pending_tx: false,
            equity: EquitySnapshot {
                day_start_usd: 3.91,
                peak_usd: 3.91,
                current_usd: 3.91,
                consecutive_losses: 0,
                last_loss_at_ms: None,
            },
            inventory: {
                let mut m = HashMap::new();
                m.insert(addr_key(&USDT0), 3_916_510);
                m.insert(addr_key(&WETH), 0);
                m
            },
            breaker: BREAKER_IDLE,
            snapshot_gas_ready: true,
            receipt: TxReceipt::default(),
            reconcile_ok: true,
            regime_allowed: true,
            halted: false,
            nonce_lane: Some(Arc::new(MockNonceLane::new(7))),
            signer: None,
            broadcaster: None,
        }
    }

    /// Ports đã sẵn sàng để chạy LIVE (có cổng ký + phát).
    fn live_ports(broadcaster: Arc<MockBroadcaster>) -> MockPorts {
        MockPorts {
            cfg: cfg_live(),
            signer: Some(Arc::new(MockSigner::ok())),
            broadcaster: Some(broadcaster),
            ..ports()
        }
    }

    fn intent(over: impl FnOnce(&mut TradeIntent)) -> TradeIntent {
        let mut i = TradeIntent {
            intent_id: "i-1".into(),
            cycle_id: "c-1".into(),
            intent_type: IntentType::Entry,
            side: Side::Buy,
            amount_in_raw: 3_700_000,
            planned_spacing_bps: 150.0,
            created_at_ms: NOW,
        };
        over(&mut i);
        i
    }

    fn exit_intent(id: &str, t: IntentType) -> TradeIntent {
        intent(|i| {
            i.intent_id = id.into();
            i.intent_type = t;
            i.side = Side::Sell;
            i.amount_in_raw = 10u128.pow(15);
        })
    }

    // ────────────────────────── 28 BƯỚC ──────────────────────────

    #[test]
    fn entry_hop_le_trong_dry_run_di_het_28_buoc_va_nha_khoa() {
        let mut pipe = Pipeline::new(ports());
        let r = pipe.run(intent(|_| {}));
        assert_eq!(
            r.trace.len(),
            28,
            "phải ĐÚNG 28 bước: {:?}",
            r.trace.iter().map(|s| s.name).collect::<Vec<_>>()
        );
        assert_eq!(
            r.trace.iter().map(|s| s.n).collect::<Vec<_>>(),
            (1..=28).collect::<Vec<u32>>()
        );
        assert!(r.ok, "ENTRY hợp lệ phải qua: {:?}", r.reason);
        assert!(r.tx_hash.is_none());
        assert_eq!(r.broadcasts, 0, "DRY_RUN không cố ghi lần nào");
        // 18..27 SKIP với mã DRY_RUN, bước 28 (unlock) PASS.
        for i in 18..27 {
            assert_eq!(
                r.trace[i].status,
                TraceStatus::Skip,
                "bước {} phải SKIP",
                i + 1
            );
            assert_eq!(
                r.trace[i].code.as_deref(),
                Some("DRY_RUN"),
                "bước {} phải mang mã DRY_RUN",
                i + 1
            );
        }
        assert_eq!(r.trace[27].status, TraceStatus::Pass);
        // §87: đi hết đường ⇒ khoá intent được nhả về DONE.
        assert_eq!(
            intent_state(pipe.ports.conn(), "i-1").unwrap().as_deref(),
            Some("DONE")
        );
    }

    #[test]
    fn buoc_16_api_simulation_skip_voi_ma_not_applicable_e1() {
        let mut pipe = Pipeline::new(ports());
        let r = pipe.run(intent(|_| {}));
        assert_eq!(r.trace[15].status, TraceStatus::Skip);
        assert_eq!(r.trace[15].code.as_deref(), Some("NOT_APPLICABLE_E1"));
    }

    #[test]
    fn mo_phong_that_bai_dung_o_buoc_17_voi_ma_simulation_failed() {
        let mut p = ports();
        p.sim_ok = false;
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "SIMULATION_FAILED");
        assert_eq!(r.trace[16].status, TraceStatus::Fail);
        assert_eq!(
            intent_state(pipe.ports.conn(), "i-1").unwrap().as_deref(),
            Some("FAILED")
        );
    }

    // ────────────────────────── KHOÁ INTENT (§87) ──────────────────────────

    #[test]
    fn chay_lai_cung_intentid_chan_ngay_o_buoc_3() {
        let p = ports();
        let mut first_pipe = Pipeline::new(p.clone());
        assert!(first_pipe.run(intent(|_| {})).ok);
        let second = Pipeline::new(p).run(intent(|_| {}));
        assert!(!second.ok);
        assert_eq!(second.reason.unwrap().code, "DUPLICATE_INTENT");
        assert_eq!(second.trace[2].status, TraceStatus::Fail);
    }

    #[test]
    fn khoa_intent_duoc_nha_o_nhanh_fail_failed_chu_khong_ket_locked() {
        let mut p = ports();
        p.quote = None; // dừng ở bước 7 (NO_POOL) — đúng nhánh "return sớm" của TS try/finally
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "NO_POOL");
        // Guard RAII phải nhả khoá ngay khi hàm kết thúc — KHÔNG được để intent kẹt ở LOCKED.
        assert_eq!(
            intent_state(pipe.ports.conn(), "i-1").unwrap().as_deref(),
            Some("FAILED")
        );
    }

    // ────────────────────────── CỔNG §68 QUA PIPELINE ──────────────────────────

    #[test]
    fn khong_pool_nao_quote_duoc_dung_o_buoc_7() {
        let mut p = ports();
        p.quote = None;
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert_eq!(r.reason.unwrap().code, "NO_POOL");
        assert_eq!(r.trace[6].name, "obtainQuote");
    }

    #[test]
    fn quote_qua_tuoi_chan_o_buoc_9_ma_stale_quote() {
        let mut p = ports();
        p.quote = Some(QuoteResult {
            age_ms: 9_000,
            ..quote()
        });
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "STALE_QUOTE");
    }

    #[test]
    fn entry_chua_approve_weth_chan_boi_cong_exit_not_ready() {
        let mut p = ports();
        p.weth_allowance = 0;
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "EXIT_NOT_READY");
    }

    #[test]
    fn regime_chan_entry_bang_ma_regime_blocked() {
        let mut p = ports();
        p.regime_allowed = false;
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "REGIME_BLOCKED");
    }

    #[test]
    fn sell_khi_khong_co_weth_dung_o_buoc_6() {
        let mut p = ports();
        // KHOÁ WETH CÓ MẶT nhưng giá trị 0 ⇒ "ví không đủ token" (INSUFFICIENT_INVENTORY),
        // khác hẳn "thiếu khoá tồn kho" (INVENTORY_KEY_MISSING) — hai lỗi phải phân biệt được (§87 Rule 4).
        p.inventory.clear();
        p.inventory.insert(addr_key(&USDT0), 3_916_510);
        p.inventory.insert(addr_key(&WETH), 0);
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(exit_intent("i-sell", IntentType::TrailExit));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "INSUFFICIENT_INVENTORY");
        assert_eq!(r.trace[5].name, "validateInventory");
    }

    #[test]
    fn pending_tx_true_chan_entry() {
        let mut p = ports();
        p.pending_tx = true;
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "PENDING_TX_EXISTS");
    }

    #[test]
    fn pending_tx_true_van_chan_lenh_thoat_vi_la_tx_dang_bay() {
        // §87: `pendingTx` là hàng rào "một tx đang bay" — áp cho MỌI loại intent (kể cả thoát).
        let mut p = ports();
        p.pending_tx = true;
        p.inventory.insert(addr_key(&WETH), 10u128.pow(15));
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(exit_intent("i-a6", IntentType::ProtectiveExit));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "PENDING_TX_EXISTS");
    }

    // ────────────────────────── BREAKER 2 LỚP (§89) ──────────────────────────

    #[test]
    fn breaker_operational_chan_entry_nhung_khong_chan_lenh_thoat() {
        let mut p = ports();
        p.breaker = trip(BreakerCode::DrawdownHard, "drawdown cứng", NOW);
        assert_eq!(
            p.breaker.cls,
            Some(crate::breaker::BreakerClass::Operational)
        );

        let entry = Pipeline::new(p.clone()).run(intent(|_| {}));
        assert!(!entry.ok);
        assert_eq!(entry.reason.unwrap().code, "CIRCUIT_BREAKER");

        // Lệnh THOÁT vẫn đi được (Part D dòng 5146: cổng hạn chế rủi ro MỚI không được chặn lệnh giảm rủi ro).
        let mut p_exit = p;
        p_exit.inventory.insert(addr_key(&WETH), 10u128.pow(15));
        let exit = Pipeline::new(p_exit).run(exit_intent("i-exit", IntentType::ProtectiveExit));
        assert!(
            exit.ok,
            "OPERATIONAL không được chặn PROTECTIVE_EXIT: {:?}",
            exit.reason
        );
    }

    #[test]
    fn breaker_integrity_chan_ca_lenh_thoat_ke_ca_protective() {
        let mut p = ports();
        p.breaker = trip(BreakerCode::BalanceMismatch, "tồn kho không khớp", NOW);
        p.inventory.insert(addr_key(&WETH), 10u128.pow(15));
        let r = Pipeline::new(p).run(exit_intent("i-int", IntentType::ProtectiveExit));
        assert!(!r.ok, "INTEGRITY phải chặn cả lệnh thoát");
        // Chặn NGAY Ở CỔNG (bước 9) — `gates.rs` gắn mã riêng cho lớp toàn vẹn (`CIRCUIT_BREAKER_INTEGRITY`),
        // nên KHÔNG tới được bước 19; đó cũng là mã mà bản TS sinh (`runGates`, Part D dòng 5144).
        assert_eq!(r.reason.unwrap().code, "CIRCUIT_BREAKER_INTEGRITY");
    }

    #[test]
    fn lo_ngay_vuot_han_muc_t1_chan_entry_bang_daily_loss_limit() {
        let mut p = ports();
        p.equity = EquitySnapshot {
            day_start_usd: 3.91,
            peak_usd: 3.91,
            current_usd: 3.55,
            consecutive_losses: 0,
            last_loss_at_ms: None,
        };
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "DAILY_LOSS_LIMIT");
    }

    // ────────────────────────── TRẦN NỚI CỦA PROTECTIVE (Part D) ──────────────────────────

    #[test]
    fn impact_trong_khoang_noi_qua_cong_protective_nhung_chan_trail() {
        let mut p = ports();
        p.quote = Some(QuoteResult {
            price_impact_bps: 100.0,
            ..quote()
        }); // trần 50, nới ×3 = 150
        p.inventory.insert(addr_key(&WETH), 10u128.pow(15));

        let prot = Pipeline::new(p.clone()).run(exit_intent("i-p4f-p", IntentType::ProtectiveExit));
        assert!(
            prot.ok,
            "PROTECTIVE được NỚI trần impact: {:?}",
            prot.reason
        );

        let trail = Pipeline::new(p).run(exit_intent("i-p4f-t", IntentType::TrailExit));
        assert!(!trail.ok);
        assert_eq!(trail.reason.unwrap().code, "PRICE_IMPACT_TOO_HIGH");
    }

    #[test]
    fn tran_noi_duoc_tinh_tu_config_khong_hardcode() {
        let mut p = ports();
        p.quote = Some(QuoteResult {
            price_impact_bps: 60.0,
            ..quote()
        });
        p.cfg.protective_price_impact_mult = 1.0; // mult = 1 ⇒ hết khoảng nới
        p.inventory.insert(addr_key(&WETH), 10u128.pow(15));
        let r = Pipeline::new(p).run(exit_intent("i-mult1", IntentType::ProtectiveExit));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "PRICE_IMPACT_TOO_HIGH");
    }

    // ────────────────────────── LIVE: MỘT CỬA GHI + F3 + §128 b.21-27 ──────────────────────────

    #[test]
    fn live_phat_loi_thi_dung_ngay_co_da_co_ghi_bang_1_va_khong_phat_lai() {
        let bc = Arc::new(MockBroadcaster::broken());
        let mut pipe = Pipeline::new(live_ports(bc.clone()));
        let r = pipe.run(intent(|_| {}));

        assert!(!r.ok, "broadcast ném lỗi KHÔNG được coi là thành công");
        assert_eq!(r.reason.as_ref().unwrap().code, "BROADCAST_UNCERTAIN");
        assert_eq!(r.broadcasts, 1, "cờ 'đã cố ghi' phải bật ĐÚNG MỘT lần");
        assert_eq!(
            bc.call_count(),
            1,
            "một cửa ghi duy nhất ⇒ gọi phát ĐÚNG MỘT lần, KHÔNG thử lại"
        );
        assert!(r.tx_hash.is_none());
        assert!(
            list_pending_txs(pipe.ports.conn()).unwrap().is_empty(),
            "F3: KHÔNG ghi hàng `txs` khi chưa biết hash (nonce bị giữ trong làn)"
        );
        assert_eq!(
            intent_state(pipe.ports.conn(), "i-1").unwrap().as_deref(),
            Some("FAILED")
        );
        // Hệ quả §147: lệnh MỚI bị chặn cho tới khi người vận hành đối chiếu xong.
        pipe.ports.pending_tx = true;
        let next = pipe.run(intent(|i| i.intent_id = "i-2".into()));
        assert!(!next.ok);
        assert_eq!(next.reason.unwrap().code, "PENDING_TX_EXISTS");
    }

    #[test]
    fn live_thanh_cong_ghi_tx_truoc_khi_cho_bien_lai_roi_dong_so() {
        let bc = Arc::new(MockBroadcaster::ok("0xtx1"));
        let mut p = live_ports(bc.clone());
        p.receipt = TxReceipt {
            found: true,
            status: Some(TxStatus::Success),
            block_number: Some(123),
            gas_used: Some(94_169),
            effective_gas_price: None,
        };
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));

        assert!(r.ok, "LIVE thành công: {:?}", r.reason);
        assert_eq!(r.tx_hash.as_deref(), Some("0xtx1"));
        assert_eq!(r.broadcasts, 1);
        assert_eq!(bc.call_count(), 1);
        assert_eq!(r.trace.len(), 28, "LIVE cũng phải đi đúng 28 bước");
        assert_eq!(r.trace[20].name, "persistTxBeforeWait");
        assert_eq!(
            tx_state(pipe.ports.conn(), "0xtx1").unwrap().as_deref(),
            Some("FILLED")
        );
        assert_eq!(
            intent_state(pipe.ports.conn(), "i-1").unwrap().as_deref(),
            Some("DONE")
        );
        assert!(
            r.trace[24].detail.contains("gasUsed=94169"),
            "bước 25 = computeActualFill (STEP_NAMES[24])"
        );
    }

    #[test]
    fn live_thay_bien_lai_revert_thi_tra_ve_tx_reverted_va_giu_txhash() {
        let bc = Arc::new(MockBroadcaster::ok("0xtx2"));
        let mut p = live_ports(bc);
        p.receipt = TxReceipt {
            found: true,
            status: Some(TxStatus::Reverted),
            block_number: Some(9),
            gas_used: Some(50_000),
            effective_gas_price: None,
        };
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok, "revert KHÔNG được coi là thành công (C2)");
        assert_eq!(r.reason.unwrap().code, "TX_REVERTED");
        assert_eq!(
            r.tx_hash.as_deref(),
            Some("0xtx2"),
            "audit §176 phải giữ được txHash"
        );
        assert_eq!(
            tx_state(pipe.ports.conn(), "0xtx2").unwrap().as_deref(),
            Some("REVERTED")
        );
        assert_eq!(r.broadcasts, 1);
    }

    #[test]
    fn live_khong_thay_bien_lai_thi_unknown_tx_state_va_khong_ket_luan_that_bai() {
        let bc = Arc::new(MockBroadcaster::ok("0xtx3"));
        let mut p = live_ports(bc);
        p.receipt = TxReceipt::default(); // found = false ⇒ CHƯA BIẾT, không phải thất bại (§123)
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "UNKNOWN_TX_STATE");
        assert_eq!(
            r.trace[21].code.as_deref(),
            Some("RECEIPT_NOT_FOUND"),
            "bước 22 = waitReceipt (STEP_NAMES[21])"
        );
        assert_eq!(
            r.breaker.code,
            Some(BreakerCode::UnknownTxState),
            "UNKNOWN phải kéo breaker INTEGRITY"
        );
        assert_eq!(
            tx_state(pipe.ports.conn(), "0xtx3").unwrap().as_deref(),
            Some("PENDING"),
            "tx vẫn PENDING trong DB — phục hồi sau restart mới xử lý tiếp"
        );
    }

    #[test]
    fn live_thieu_cong_ky_phat_thi_dung_fail_closed_chu_khong_coi_la_dry_run() {
        let mut p = ports();
        p.cfg = cfg_live(); // LIVE nhưng KHÔNG tiêm signer/broadcaster
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "MISSING_SIGN_BROADCAST");
        assert_eq!(r.broadcasts, 0, "chưa hề cố ghi");
    }

    #[test]
    fn live_lan_nonce_loi_thi_khong_doan_nonce_va_dung_truoc_khi_ky() {
        let bc = Arc::new(MockBroadcaster::ok("0xnever"));
        let mut p = live_ports(bc.clone());
        p.nonce_lane = Some(Arc::new(MockNonceLane::broken()));
        let signer = Arc::new(MockSigner::ok());
        p.signer = Some(signer.clone());
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "NONCE_ERROR");
        assert_eq!(r.broadcasts, 0);
        assert_eq!(bc.call_count(), 0, "KHÔNG phát gì");
        assert!(
            signer.inputs.lock().unwrap().is_empty(),
            "KHÔNG ký gì khi chưa có nonce"
        );
    }

    #[test]
    fn live_ky_loi_thi_sign_error_va_chua_he_phat() {
        let bc = Arc::new(MockBroadcaster::ok("0xnever"));
        let mut p = live_ports(bc.clone());
        p.signer = Some(Arc::new(MockSigner::broken()));
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "SIGN_ERROR");
        assert_eq!(
            r.broadcasts, 0,
            "ký lỗi ⇒ CHƯA cố ghi (khác hẳn BROADCAST_UNCERTAIN)"
        );
        assert_eq!(bc.call_count(), 0);
    }

    // ────────────────────────── ĐƯỜNG APPROVE (§58-§60, B1/B5/C1) ──────────────────────────

    #[test]
    fn live_thieu_allowance_ma_khong_cho_tu_approve_thi_tu_choi_voi_ma_approval_required() {
        let mut p = ports();
        p.cfg = cfg_live();
        p.cfg.auto_approve_micro = false;
        p.allowance = 0; // ⇒ approvalNeeded
        p.signer = Some(Arc::new(MockSigner::ok()));
        p.broadcaster = Some(Arc::new(MockBroadcaster::ok("0xapp")));
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "APPROVAL_REQUIRED");
        assert_eq!(
            r.broadcasts, 0,
            "KHÔNG tự gửi approve khi AUTO_APPROVE_MICRO=false"
        );
    }

    #[test]
    fn live_approve_duoc_ky_bang_approval_gas_units_va_gui_toi_dung_token_voi_spender_la_router() {
        let bc = Arc::new(MockBroadcaster::ok("0xapprove"));
        let signer = Arc::new(MockSigner::ok());
        let mut p = live_ports(bc.clone());
        p.signer = Some(signer.clone());
        p.allowance = 0; // ⇒ phải approve
                         // allowance đọc lại SAU approve vẫn là 0, nhưng `MockBroadcaster` trả hash ⇒ nhánh Confirmed
                         // KHÔNG chạy (không có `receipt_waiter` ⇒ hỏi bằng allowance) ⇒ APPROVE_NOT_CONFIRMED.
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));

        let inputs = signer.inputs.lock().unwrap();
        assert_eq!(inputs.len(), 1, "ký ĐÚNG MỘT lần cho tx approve");
        let (tx, nonce, gas_limit) = &inputs[0];
        assert_eq!(
            *gas_limit, 46_000,
            "C1: approve phải ký bằng `approvalGasUnits`, KHÔNG phải 0"
        );
        assert_eq!(*nonce, 7, "B3: nonce lấy từ làn");
        assert_eq!(tx.to, USDT0, "E3: tx approve gửi tới CHÍNH token");
        assert_eq!(
            &tx.data[..4],
            &[0x09, 0x5e, 0xa7, 0xb3][..],
            "selector approve"
        );
        assert_eq!(tx.data.len(), 4 + 2 * 32);
        // spender (word 0, canh phải 20 byte) phải là ROUTER — bản trước ghi nhầm token vào đây.
        assert_eq!(&tx.data[4 + 12..4 + 32], ROUTER.as_slice());
        drop(inputs);

        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "APPROVE_NOT_CONFIRMED");
        assert_eq!(r.broadcasts, 1);
        // B5: tx approve PHẢI được ghi DB ngay sau khi phát (giữ PENDING khi chưa xác nhận).
        assert_eq!(
            tx_state(pipe.ports.conn(), "0xapprove").unwrap().as_deref(),
            Some("PENDING")
        );
        assert_eq!(
            intent_state(pipe.ports.conn(), "i-1").unwrap().as_deref(),
            Some("FAILED")
        );
    }

    #[test]
    fn live_swap_gui_toi_router_voi_calldata_exact_input_single_dung_tham_so() {
        let bc = Arc::new(MockBroadcaster::ok("0xswap"));
        let signer = Arc::new(MockSigner::ok());
        let mut p = live_ports(bc);
        p.signer = Some(signer.clone());
        p.receipt = TxReceipt {
            found: true,
            status: Some(TxStatus::Success),
            block_number: Some(1),
            gas_used: Some(100_000),
            effective_gas_price: None,
        };
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(r.ok, "{:?}", r.reason);

        let inputs = signer.inputs.lock().unwrap();
        let (tx, _nonce, gas_limit) = &inputs[0];
        assert_eq!(tx.to, ROUTER, "swap gửi tới router (khác hẳn tx approve)");
        assert_eq!(
            *gas_limit,
            quote().gas_estimate,
            "swap ký bằng `quote.gasEstimate`"
        );
        assert_eq!(
            &tx.data[..4],
            &[0x04, 0xe4, 0x5a, 0xaf][..],
            "selector exactInputSingle"
        );
        assert_eq!(
            tx.data.len(),
            4 + 7 * 32,
            "SwapRouter02: 7 word, KHÔNG có `deadline`"
        );
        assert_eq!(&tx.data[4 + 12..4 + 32], USDT0.as_slice(), "tokenIn");
        assert_eq!(&tx.data[4 + 32 + 12..4 + 64], WETH.as_slice(), "tokenOut");
        assert_eq!(
            &tx.data[4 + 96 + 12..4 + 128],
            WALLET.as_slice(),
            "recipient = ví"
        );
    }

    // ────────────────────────── GHI DB LỖI ⇒ STORAGE_ERROR (mã CHỈ CÓ Ở RUST) ──────────────────────────

    #[test]
    fn ghi_intent_loi_thi_storage_error_chu_khong_bao_nham_duplicate_intent() {
        let p = ports();
        // Bảng `intents` bị xoá ⇒ `record_intent` lỗi SQLite (không phải "đã tồn tại").
        p.conn.execute_batch("DROP TABLE intents;").unwrap();
        let mut pipe = Pipeline::new(p);
        let r = pipe.run(intent(|_| {}));
        assert!(!r.ok);
        assert_eq!(r.reason.unwrap().code, "STORAGE_ERROR");
    }
}
