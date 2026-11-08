//! **TEST PHÁ HOẠI (fault-injection)** — trả lời câu hỏi *"mất điện / mất internet rồi lại có thì bot
//! xử lý thế nào"* bằng TEST THẬT, không bằng lời.
//!
//! ## Ràng buộc TUYỆT ĐỐI của file này
//! **KHÔNG mạng · KHÔNG ký thật · KHÔNG phát thật.** Mọi cổng đều được TIÊM bản giả:
//! `PipelinePorts` (quote/ví/mô phỏng/biên lai/nonce/ký/phát), `ChainReader` (`MockChainReader` có sẵn),
//! `RawSender` (bộ đếm), đồng hồ và `sleeper`. SQLite là file THẬT trong thư mục tạm (để "restart" đọc lại
//! cùng một file, đúng nghĩa phục hồi sau khi tiến trình chết).
//!
//! Ghi chú về `OfflineChainReader`: bản giả đó nằm trong crate `api` — mà `api` là **bin**, không phải lib
//! — nên `engine/tests/**` KHÔNG link được nó. Hành vi "cổng chain KHÔNG dùng được" ở đây được tiêm bằng
//! chính các cổng trả `Err(…)` (quote/mô phỏng/allowance/ví/biên lai) — cùng ngữ nghĩa: MỌI lời gọi đều lỗi
//! và **không bịa số**. `MockChainReader` (engine/src/chain/mock.rs) thì được dùng thật, cho làn nonce (§77)
//! và cho việc đọc biên lai trong `recover_on_startup`.
//!
//! ## Kịch bản (T1-T5) — bất biến được khoá
//! - **T1 — mất điện GIỮA chu kỳ** (sau khi broadcast mock thành công, trước khi đọc được biên lai):
//!   tiến trình MỚI đọc cùng SQLite ⇒ `pendingTx` nhận ĐÚNG, intent **KHÔNG bị tạo trùng** (§87 UNIQUE),
//!   **KHÔNG phát lại** tx đã broadcast (một cửa), nonce đọc `pending` **không trùng** (§77).
//! - **T2 — mất điện TRƯỚC BROADCAST (sau khi ký)**: restart ⇒ tx KHÔNG bị phát lại khi nó ĐÃ CỐ ra chain
//!   (cờ "đã CỐ ghi"), còn khi chưa từng ra chain thì chu kỳ MỚI vẫn chạy được; `UNKNOWN_TX_STATE` ⇒ CHẶN
//!   (kể cả lệnh thoát) + breaker INTEGRITY như §123/C12.1.
//! - **T3 — mất internet**: cổng chết ⇒ KHÔNG trade + thất bại CÓ MÃ + CÓ lý do (KHÔNG bịa số, KHÔNG ghi DB);
//!   RPC chết giữa chu kỳ (đọc biên lai) ⇒ KHÔNG kết luận thành/bại; RPC hồi ⇒ chu kỳ sau tự phục vụ lại
//!   **không cần restart** (engine không "latch" lỗi).
//! - **T4 — phục hồi chưa sạch ⇒ CHẶN entry** (§88): chỉ mở lại khi trạng thái tx đã XÁC ĐỊNH XONG.
//! - **T5 — xung đột**: breaker **INTEGRITY thắng** OPERATIONAL khi cùng bật (đây là lỗi THẬT đã tìm ra
//!   và đã sửa — xem `build/p9/notes_faultinjection.md` §3). Phần `kill_switch` **chưa tồn tại trong bản
//!   Rust** (chỉ có ở oracle TS) ⇒ KHÔNG tự chế, đã ghi vào notes phần "CHỜ ORCHESTRATOR".
//!
//! ## Cách mô phỏng "mất điện" (trung thực, không bịa hàng DB)
//! 1. **Cắt điện hẳn**: dựng lại ĐÚNG hai hàng mà pipeline ghi trước khi chờ biên lai — `intents` ở
//!    `LOCKED` (bước 3, §87) + `txs` ở `PENDING` (bước 20, §128 b.21) — bằng chính API `engine::db`.
//!    Tiến trình chết ở đó ⇒ KHÔNG có `Drop` nào chạy ⇒ hàng intent còn `LOCKED`.
//! 2. **Crash có unwind**: cổng `wait_receipt` panic giữa chu kỳ (tiến trình bị giết sau khi tx đã ra tới
//!    node) — bắt bằng `catch_unwind` (panic in ra ở đây là CỐ Ý, không phải test hỏng), rồi đọc SQLite
//!    như tiến trình mới. Kiểu này cho thấy `IntentLockGuard` (RAII) đã nhả khoá ⇒ hàng intent về `FAILED`.

use std::cell::Cell;
use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::str::FromStr;
use std::sync::Mutex;

use alloy::primitives::{address, Address, B256};
use engine::breaker::{
    breaker_blocks, breaker_class, trip, BreakerClass, BreakerCode, BreakerState, RiskOverrides,
    BREAKER_IDLE,
};
use engine::chain::mock::{mock_reader, MockChainReader};
use engine::chain::nonce::NonceLane as ChainNonceLane;
use engine::chain::types::{BlockTag, ChainReader as ChainRead};
use engine::chain::writer::{
    send_raw_once, BroadcastAttempt, RawSender, BROADCAST_ALREADY_ATTEMPTED,
};
use engine::config::Mode;
use engine::cycle_runner::{run_cycle, CycleInputs, RUNNER_INIT};
use engine::db;
use engine::exits::ExitConfig;
use engine::kill_switch::KillSwitch;
use engine::paper_runner::{IntentVerdict, PaperRunner};
use engine::pipeline::{
    AssetIdentity, Broadcaster, EquitySnapshot, GasState, IntentType, InventoryReconcile,
    NonceLane, Pipeline, PipelineConfig, PipelinePorts, QuoteResult, RealSleeper, ReceiptWaiter,
    RetryPolicy, Side, SignedTx, Signer, SimResult, Sleeper, TokensConfig, TradeIntent, TxRequest,
    WalletSnapshot,
};
use engine::recovery::{
    entry_allowed_after_recovery, recover_on_startup, ReceiptReader, RecoveryKind, RecoveryPorts,
    RecoveryStep, TxReceipt, TxStatus,
};
use engine::regime::Candle;
use engine::tier::Tier;
use rusqlite::Connection;

// ───────────────────────────── HẰNG SỐ (chép từ bộ test của pipeline) ─────────────────────────────

const WALLET: Address = address!("0xf05749136b604669fA9d83125AD4f69c8d17d21A");
const USDT0: Address = address!("0xFd086bC7CD5C481DCC9C85ebE478A1C0b69FCbb9");
const WETH: Address = address!("0x82aF49447D8a07e3bd95BD0d56f35241523fBab1");
const ROUTER: Address = address!("0x68b3465833fb72A70ecDF485E0e4C7bD8665Fc45");
const POOL: Address = address!("0x641C00A822e8b671738d32a431a4Fb6074E5c79d");

const NOW: i64 = 1_760_000_000_000;
/// Nonce `pending` của ví TRƯỚC khi có tx nào bay (§77 đọc `pending`, không `latest`).
const CHAIN_PENDING_START: u64 = 7;

const TX1: B256 = B256::repeat_byte(0x11);
const TX2: B256 = B256::repeat_byte(0x22);

fn addr_key(a: &Address) -> String {
    format!("{a:#x}")
}

// ───────────────────────────── SQLITE FILE THẬT (để "restart" là THẬT) ─────────────────────────────

fn temp_db_path(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("argx-faultinj-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tạo thư mục tạm");
    dir.join(format!("{tag}.sqlite"))
}

/// Mở (hoặc mở LẠI) file DB rồi `migrate` — giống hệt tiến trình mới đọc vùng nhớ cũ (§88).
fn open_db(path: &Path) -> Connection {
    let conn = db::open_file(path).expect("mở file DB");
    db::migrate(&conn).expect("migrate schema §87/§120");
    conn
}

fn drop_db_files(path: &Path) {
    for suffix in ["", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
    }
}

/// Dựng lại ĐÚNG residue mà một lần CẮT ĐIỆN HẲN để lại (không có `Drop`, không có `finally`):
/// intent `LOCKED` (bước 3, §87) + hàng `txs` `PENDING` (bước 20, §128 b.21).
fn residue_power_cut(conn: &Connection, intent_id: &str, tx_hash: &str, nonce: u64) {
    db::record_intent(conn, intent_id, "ENTRY", "LOCKED", NOW).expect("ghi intent LOCKED");
    db::record_tx(
        conn,
        tx_hash,
        Some(intent_id),
        Some(nonce as i64),
        "PENDING",
        NOW,
    )
    .expect("ghi tx PENDING");
}

// ───────────────────────────── CỔNG GIẢ (tiêm) ─────────────────────────────

/// Trạng thái dùng chung giữa các `Ports` — giữ được thứ "sống ngoài chu kỳ" (SQLite, công tắc RPC chết).
struct Shared {
    conn: Connection,
    /// RPC/feed chết hay sống — ĐỔI ĐƯỢC giữa hai chu kỳ để test "RPC hồi ⇒ tự phục vụ lại".
    rpc_dead: Cell<bool>,
    quote_calls: Cell<usize>,
    sim_calls: Cell<usize>,
    receipt_calls: Cell<usize>,
    /// **Công tắc dừng (§L12)** — cổng thật ở production dò `KILL_SWITCH`/file `HALT`; ở đây TIÊM.
    halted: Cell<bool>,
    /// `true` ⇒ lật công tắc NGAY TRONG bước mô phỏng (bước 17) để khoá nhánh "bật GIỮA chu kỳ"
    /// của bước 18 (F.10: *"kill switch … checked at pipeline step 18"*).
    halt_on_sim: Cell<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BcMode {
    Ok(B256),
    /// Phát LỖI (RPC timeout) — "đã CỐ ghi", tx có thể đã ra chain.
    Fail,
    /// Tiến trình chết NGAY TRONG lời gọi phát (mất điện).
    Crash,
}

struct RecBroadcaster {
    mode: BcMode,
    calls: Mutex<Vec<Vec<u8>>>,
}

impl RecBroadcaster {
    fn ok(hash: B256) -> Self {
        RecBroadcaster {
            mode: BcMode::Ok(hash),
            calls: Mutex::new(Vec::new()),
        }
    }
    fn failing() -> Self {
        RecBroadcaster {
            mode: BcMode::Fail,
            calls: Mutex::new(Vec::new()),
        }
    }
    fn crashing() -> Self {
        RecBroadcaster {
            mode: BcMode::Crash,
            calls: Mutex::new(Vec::new()),
        }
    }
    fn call_count(&self) -> usize {
        self.calls.lock().unwrap().len()
    }
}

impl Broadcaster for RecBroadcaster {
    fn broadcast(&self, raw: &[u8]) -> Result<String, String> {
        self.calls.lock().unwrap().push(raw.to_vec());
        match self.mode {
            BcMode::Ok(h) => Ok(h.to_string()),
            BcMode::Fail => Err("RpcError: timeout sau khi đã gửi".to_string()),
            BcMode::Crash => {
                panic!("MẤT ĐIỆN (fault-injection): tiến trình chết TRONG lời gọi phát")
            }
        }
    }
}

/// Ký giả — ghi lại nonce đã ký để chứng minh "đã ký nhưng chưa phát".
struct RecSigner {
    signed: Mutex<Vec<u64>>,
    fail: bool,
}

impl RecSigner {
    fn ok() -> Self {
        RecSigner {
            signed: Mutex::new(Vec::new()),
            fail: false,
        }
    }
    fn count(&self) -> usize {
        self.signed.lock().unwrap().len()
    }
}

impl Signer for RecSigner {
    fn sign(&self, _tx: &TxRequest, nonce: u64, _gas_limit: u128) -> Result<SignedTx, String> {
        self.signed.lock().unwrap().push(nonce);
        if self.fail {
            return Err("khoá ký lỗi".to_string());
        }
        Ok(SignedTx {
            hash: format!("0xky{nonce}"),
            raw: vec![0xde, 0xad, 0xbe, 0xef],
        })
    }
}

/// Làn nonce THẬT của engine (§77) bọc sau cổng hẹp của pipeline ⇒ test được cả HÀNH VI nonce,
/// không chỉ tham số: `acquire` phải hỏi chain với `blockTag = pending`.
struct Lane {
    inner: Mutex<ChainNonceLane>,
    reader: Rc<MockChainReader>,
}

impl Lane {
    fn new(reader: Rc<MockChainReader>) -> Self {
        Lane {
            inner: Mutex::new(ChainNonceLane::new(WALLET)),
            reader,
        }
    }
    fn init(&self) -> Result<u64, String> {
        self.inner.lock().unwrap().init(&*self.reader)
    }
    fn in_flight(&self) -> Vec<u64> {
        self.inner.lock().unwrap().in_flight()
    }
}

impl NonceLane for Lane {
    fn acquire(&self) -> Result<u64, String> {
        self.inner.lock().unwrap().acquire(&*self.reader)
    }
    fn peek_next(&self) -> Result<u64, String> {
        self.inner.lock().unwrap().peek_next(&*self.reader)
    }
    fn mark_used(&self, nonce: u64, success: bool) {
        self.inner.lock().unwrap().mark_used(nonce, success);
    }
}

/// Đọc biên lai từ `MockChainReader` (bản giả có sẵn của tầng EVM) rồi đổi sang kiểu của tầng phục hồi.
struct ChainReceipts {
    inner: Rc<MockChainReader>,
}

impl ReceiptReader for ChainReceipts {
    fn get_tx_receipt(&self, tx_hash: &str) -> TxReceipt {
        let hash = B256::from_str(tx_hash).unwrap_or(B256::ZERO);
        match self.inner.get_tx_receipt(hash) {
            Ok(r) => TxReceipt {
                found: r.found,
                status: r.status.map(|s| match s {
                    engine::chain::types::TxStatus::Success => TxStatus::Success,
                    engine::chain::types::TxStatus::Reverted => TxStatus::Reverted,
                }),
                block_number: r.block_number.map(|b| b as i64),
                gas_used: Some(94_169),
                effective_gas_price: None,
            },
            // Cổng đọc chain lỗi ⇒ "CHƯA BIẾT" (KHÔNG phải "thất bại") — §121-123.
            Err(_) => TxReceipt::default(),
        }
    }
}

#[derive(Clone)]
struct Ports {
    shared: Rc<Shared>,
    cfg: PipelineConfig,
    quote: Option<QuoteResult>,
    sim: SimResult,
    receipt: Result<TxReceipt, String>,
    /// `true` ⇒ panic trong `wait_receipt`: mô phỏng MẤT ĐIỆN ngay sau khi tx đã ra tới node.
    crash_on_receipt: bool,
    allowance: u128,
    weth_allowance: u128,
    approve_cap: u128,
    inventory: HashMap<String, u128>,
    breaker: BreakerState,
    equity: EquitySnapshot,
    reconcile_ok: bool,
    /// `None` ⇒ `pendingTx` SUY TỪ SQLITE (`db::list_pending_txs`) — đúng cách tầng runner thật phải làm.
    pending_tx_override: Option<bool>,
    nonce_lane: Option<Rc<Lane>>,
    signer: Option<Rc<RecSigner>>,
    broadcaster: Option<Rc<RecBroadcaster>>,
}

fn quote() -> QuoteResult {
    QuoteResult {
        pool: POOL,
        fee: 500,
        amount_out: 1_442_728_696_004_279,
        gas_estimate: 94_169,
        age_ms: 100,
        liquidity: 435_709_630_435_164_000,
        price_impact_bps: 5.0,
        feed_quote_deviation_bps: 3.0,
    }
}

fn risk_limits() -> engine::breaker::RiskLimits {
    engine::breaker::RiskLimits {
        daily_loss_limit_bps: 300.0,
        drawdown_soft_bps: 500.0,
        drawdown_hard_bps: 1_200.0,
        drawdown_emergency_bps: 1_800.0,
        max_consecutive_losses: 3,
        cooldown_hours: 12.0,
    }
}

fn cfg_live() -> PipelineConfig {
    PipelineConfig {
        mode: Mode::Live,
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
        risk: risk_limits(),
        tier: Tier::T1,
        risk_overrides: RiskOverrides { t1: None, t2: None },
        // `max_attempts = 1` ⇒ đường approve KHÔNG ngủ thật (và trong test này allowance đã đủ).
        approve_confirm: Some(RetryPolicy {
            max_attempts: 1,
            base_delay_ms: 1,
            max_delay_ms: 1,
            jitter_ratio: 0.0,
        }),
    }
}

/// Ports mặc định: mọi cổng SỐNG, quote hợp lệ, biên lai chưa thấy (found = false ⇒ UNKNOWN).
fn ports(shared: Rc<Shared>) -> Ports {
    let mut inventory = HashMap::new();
    inventory.insert(addr_key(&USDT0), 3_916_510u128);
    inventory.insert(addr_key(&WETH), 10u128.pow(15));
    Ports {
        shared,
        cfg: cfg_live(),
        quote: Some(quote()),
        sim: SimResult {
            ok: true,
            code: None,
            data: "0x".to_string(),
        },
        receipt: Ok(TxReceipt::default()),
        crash_on_receipt: false,
        allowance: 4_000_000,
        weth_allowance: 10u128.pow(18),
        approve_cap: 4_000_000,
        inventory,
        breaker: BREAKER_IDLE,
        equity: EquitySnapshot {
            day_start_usd: 3.91,
            peak_usd: 3.91,
            current_usd: 3.91,
            consecutive_losses: 0,
            last_loss_at_ms: None,
        },
        reconcile_ok: true,
        pending_tx_override: None,
        nonce_lane: None,
        signer: None,
        broadcaster: None,
    }
}

impl PipelinePorts for Ports {
    fn conn(&self) -> &Connection {
        &self.shared.conn
    }
    fn cfg(&self) -> &PipelineConfig {
        &self.cfg
    }
    fn now(&self) -> i64 {
        NOW
    }
    /// Công tắc dừng (L12) — TIÊM (`Shared.halted`), cổng thật ở production dò `.env`/file `HALT`.
    fn halted(&self) -> bool {
        self.shared.halted.get()
    }
    fn snapshot(&self) -> WalletSnapshot {
        WalletSnapshot {
            is_eoa: true,
            nonce: CHAIN_PENDING_START,
            deployable_usd: 3.91,
            gas: GasState { ready: true },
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
    /// `pendingTx`: có giao dịch CHƯA GIẢI QUYẾT (chưa đóng sổ) — suy từ SQLite như runner thật phải làm.
    fn pending_tx(&self) -> bool {
        match self.pending_tx_override {
            Some(v) => v,
            None => !db::list_pending_txs(&self.shared.conn)
                .expect("đọc txs chưa giải quyết")
                .is_empty(),
        }
    }
    fn regime_allowed(&self) -> Option<Box<dyn Fn(Side) -> bool + Send + Sync>> {
        None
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
    fn alert_sink(&self) -> Option<&dyn engine::pipeline::AlertSink> {
        None
    }
    fn obtain_quote(
        &self,
        _side: Side,
        _amount_in_raw: u128,
    ) -> Result<Option<QuoteResult>, String> {
        self.shared
            .quote_calls
            .set(self.shared.quote_calls.get() + 1);
        if self.shared.rpc_dead.get() {
            return Err("RPC_CHET: không đọc được quote".to_string());
        }
        Ok(self.quote.clone())
    }
    fn simulate(&self, _tx: &TxRequest, _with_funding: bool) -> Result<SimResult, String> {
        self.shared.sim_calls.set(self.shared.sim_calls.get() + 1);
        if self.shared.rpc_dead.get() {
            return Err("RPC_CHET: không mô phỏng được".to_string());
        }
        // Người vận hành gõ `POST /halt` ĐÚNG LÚC chu kỳ đang chạy ⇒ công tắc bật GIỮA chu kỳ.
        if self.shared.halt_on_sim.get() {
            self.shared.halted.set(true);
        }
        Ok(self.sim.clone())
    }
    fn get_allowance(&self, token: &Address, _spender: &Address) -> Result<u128, String> {
        if self.shared.rpc_dead.get() {
            return Err("RPC_CHET: không đọc được allowance".to_string());
        }
        Ok(if token == &USDT0 {
            self.allowance
        } else {
            self.weth_allowance
        })
    }
    fn approve_cap_raw(&self) -> u128 {
        self.approve_cap
    }
    fn wait_receipt(&self, _tx_hash: &str) -> Result<TxReceipt, String> {
        self.shared
            .receipt_calls
            .set(self.shared.receipt_calls.get() + 1);
        if self.crash_on_receipt {
            panic!("MẤT ĐIỆN (fault-injection): tiến trình chết khi đang chờ biên lai");
        }
        if self.shared.rpc_dead.get() {
            return Err("RPC_CHET: không đọc được biên lai".to_string());
        }
        self.receipt.clone()
    }
    fn get_wallet_snapshot(&self, _address: &Address) -> Result<WalletSnapshot, String> {
        if self.shared.rpc_dead.get() {
            return Err("RPC_CHET: không đọc được ví".to_string());
        }
        Ok(self.snapshot())
    }
    fn reconcile_inventory(&self, _wallet: &Address) -> Result<InventoryReconcile, String> {
        if self.shared.rpc_dead.get() {
            return Err("RPC_CHET: không đối soát được tồn kho".to_string());
        }
        Ok(InventoryReconcile {
            ok: self.reconcile_ok,
            discrepancies: if self.reconcile_ok {
                Vec::new()
            } else {
                vec!["WETH lệch 1".to_string()]
            },
        })
    }
}

fn shared(conn: Connection) -> Rc<Shared> {
    Rc::new(Shared {
        conn,
        rpc_dead: Cell::new(false),
        quote_calls: Cell::new(0),
        sim_calls: Cell::new(0),
        receipt_calls: Cell::new(0),
        halted: Cell::new(false),
        halt_on_sim: Cell::new(false),
    })
}

fn entry_intent(id: &str) -> TradeIntent {
    TradeIntent {
        intent_id: id.to_string(),
        cycle_id: format!("cyc-{id}"),
        intent_type: IntentType::Entry,
        side: Side::Buy,
        amount_in_raw: 3_700_000,
        planned_spacing_bps: 150.0,
        created_at_ms: NOW,
    }
}

fn protective_exit_intent(id: &str) -> TradeIntent {
    TradeIntent {
        intent_id: id.to_string(),
        cycle_id: format!("cyc-{id}"),
        intent_type: IntentType::ProtectiveExit,
        side: Side::Sell,
        amount_in_raw: 10u128.pow(15),
        planned_spacing_bps: 150.0,
        created_at_ms: NOW,
    }
}

/// LIVE sẵn sàng phát: làn nonce (đọc `pending` theo §77) + ký giả + phát giả.
fn live_ports(shared: Rc<Shared>, bc: Rc<RecBroadcaster>) -> (Ports, Rc<RecSigner>) {
    let chain = Rc::new(
        mock_reader()
            .with_nonce_split(WALLET, CHAIN_PENDING_START, CHAIN_PENDING_START)
            .with_receipt(TX1, engine::chain::types::TxReceipt::default()),
    );
    let lane = Rc::new(Lane::new(chain));
    lane.init().expect("khởi tạo làn nonce từ chain (pending)");
    let signer = Rc::new(RecSigner::ok());
    let mut p = ports(shared);
    p.nonce_lane = Some(lane);
    p.signer = Some(Rc::clone(&signer));
    p.broadcaster = Some(bc);
    (p, signer)
}

// ══════════════════════════════════ T1 — MẤT ĐIỆN GIỮA CHU KỲ ══════════════════════════════════

/// T1: chạy 1 chu kỳ LIVE tới giữa (broadcast mock thành công, chưa đọc được biên lai) rồi "mất điện"
/// (panic) ⇒ tiến trình MỚI đọc cùng SQLite phải: thấy `pendingTx`, KHÔNG tạo trùng intent (§87),
/// KHÔNG phát lại tx đã broadcast (một cửa), và nonce đọc `pending` không trùng (§77).
#[test]
fn t1_mat_dien_giua_chu_ky_sau_broadcast_khong_phat_lai_khong_trung_intent() {
    let path = temp_db_path("t1");
    drop_db_files(&path);

    // ── TIẾN TRÌNH #1 ──
    {
        let conn = open_db(&path);
        let sh = shared(conn);
        let bc1 = Rc::new(RecBroadcaster::ok(TX1));
        let (mut p, signer1) = live_ports(Rc::clone(&sh), Rc::clone(&bc1));
        p.crash_on_receipt = true; // mất điện khi đang chờ biên lai (tx ĐÃ ra tới node)

        let res = catch_unwind(AssertUnwindSafe(|| {
            Pipeline::new(p).run(entry_intent("i-1"))
        }));
        assert!(
            res.is_err(),
            "kịch bản T1 cần 'mất điện' THẬT giữa chu kỳ (panic) — nếu không thì không phải fault-injection"
        );

        // Residue sau khi chết: tx đã GHI TRƯỚC khi chờ biên lai (§128 b.21) + hàng intent còn đó.
        assert_eq!(
            db::tx_state(&sh.conn, &TX1.to_string()).unwrap().as_deref(),
            Some("PENDING"),
            "hàng `txs` phải được ghi TRƯỚC khi chờ biên lai — nếu không, restart không có gì để phục hồi"
        );
        assert!(
            db::intent_state(&sh.conn, "i-1").unwrap().is_some(),
            "hàng `intents` phải tồn tại (hàng rào §87 qua restart)"
        );
        assert_eq!(signer1.count(), 1, "đã ký ĐÚNG MỘT lần");
        assert_eq!(bc1.call_count(), 1, "đã phát ĐÚNG MỘT lần");
        assert_eq!(
            db::list_pending_txs(&sh.conn).unwrap().len(),
            1,
            "còn đúng 1 tx chưa giải quyết"
        );
    } // Connection của tiến trình #1 chết ở đây (mô phỏng tiến trình bị giết)

    // ── TIẾN TRÌNH #2: runner MỚI, đọc CÙNG file SQLite ──
    let conn2 = open_db(&path);
    let sh2 = shared(conn2);
    let pending = db::list_pending_txs(&sh2.conn).expect("đọc txs chưa giải quyết");
    assert_eq!(pending.len(), 1, "pendingTx phải NHẬN ĐÚNG từ SQLite");
    assert_eq!(pending[0].tx_hash, TX1.to_string());
    assert_eq!(pending[0].state, "PENDING");
    assert_eq!(pending[0].nonce, Some(CHAIN_PENDING_START as i64));

    let bc2 = Rc::new(RecBroadcaster::ok(TX2));
    let (p2, _signer2) = live_ports(Rc::clone(&sh2), Rc::clone(&bc2));

    // (a) CÙNG intent ⇒ chặn ở bước 3, KHÔNG ký/phát lại (§87 UNIQUE).
    let again = Pipeline::new(p2.clone()).run(entry_intent("i-1"));
    assert!(!again.ok);
    assert_eq!(again.reason.as_ref().unwrap().code, "DUPLICATE_INTENT");
    assert_eq!(
        again.broadcasts, 0,
        "cờ 'đã CỐ ghi' của lần chạy mới phải là 0 — không có chuyện phát lại"
    );
    assert_eq!(bc2.call_count(), 0, "KHÔNG được phát lại tx đã broadcast");

    // (b) chu kỳ MỚI ⇒ bị `pendingTx` (đọc từ SQLite) chặn: §87 "một tx đang bay".
    let next = Pipeline::new(p2).run(entry_intent("i-2"));
    assert!(!next.ok);
    assert_eq!(next.reason.as_ref().unwrap().code, "PENDING_TX_EXISTS");
    assert_eq!(
        bc2.call_count(),
        0,
        "chưa giải quyết tx cũ ⇒ KHÔNG được phát tx mới"
    );

    // (c) phục hồi khởi động: RPC KHÔNG có biên lai cho tx đang bay ⇒ UNKNOWN_TX_STATE (§123/C12.1).
    let chain = Rc::new(
        mock_reader()
            .with_nonce_split(WALLET, CHAIN_PENDING_START, CHAIN_PENDING_START + 1)
            .with_receipt(TX1, engine::chain::types::TxReceipt::default()),
    );
    let reader = ChainReceipts {
        inner: Rc::clone(&chain),
    };
    let rec = recover_on_startup(&RecoveryPorts {
        conn: &sh2.conn,
        reader: &reader,
        wallet: "0xf05749136b604669fA9d83125AD4f69c8d17d21A",
        now_ms: NOW,
        idle_breaker: BREAKER_IDLE,
    })
    .expect("phục hồi khởi động");
    assert_eq!(rec.kind, RecoveryKind::UnknownTxState);
    assert_eq!(rec.breaker.cls, Some(BreakerClass::Integrity));
    assert_eq!(rec.breaker.code, Some(BreakerCode::UnknownTxState));
    assert!(!entry_allowed_after_recovery(rec.kind), "C12.1: CẤM entry");
    assert_eq!(
        rec.plan,
        vec![RecoveryStep::Protect, RecoveryStep::Reconcile],
        "UNKNOWN ⇒ kế hoạch DỪNG ở PROTECT + RECONCILE"
    );
    assert_eq!(
        db::tx_state(&sh2.conn, &TX1.to_string())
            .unwrap()
            .as_deref(),
        Some("UNKNOWN"),
        "tx được đánh dấu UNKNOWN (vẫn nằm trong nhóm chưa giải quyết ⇒ tiếp tục chặn)"
    );

    // (d) nonce: làn MỚI đọc chain `pending` (= 8, vì node ĐÃ thấy tx nonce 7 đang bay)
    //     ⇒ nonce mới KHÔNG trùng nonce của tx đang bay. Nếu đọc `latest` (7) thì sẽ TRÙNG.
    let lane = Lane::new(Rc::clone(&chain));
    let next_nonce = lane.init().expect("khởi tạo làn nonce");
    assert_eq!(
        chain
            .get_transaction_count(WALLET, BlockTag::Latest)
            .unwrap(),
        CHAIN_PENDING_START,
        "latest vẫn là nonce CŨ (tx đang bay chưa vào block) — nên đọc latest là sai"
    );
    assert_eq!(
        next_nonce,
        CHAIN_PENDING_START + 1,
        "§77: làn PHẢI đọc `pending`"
    );
    assert_ne!(
        Some(next_nonce as i64),
        pending[0].nonce,
        "nonce cấp mới KHÔNG được trùng nonce của tx còn đang bay"
    );

    drop(sh2);
    drop_db_files(&path);
}

/// T1b: kiểu "cắt điện HẲN" (tiến trình chết ở chỗ không có `Drop`/`finally` nào chạy ⇒ hàng intent
/// còn `LOCKED`, đúng như một lần mất điện thật). Hàng rào §87 + "một cửa" vẫn phải đứng vững.
#[test]
fn t1b_residue_locked_nhu_cat_dien_han_van_chan_trung_va_chan_phat_lai() {
    let path = temp_db_path("t1b");
    drop_db_files(&path);

    {
        let conn = open_db(&path);
        residue_power_cut(&conn, "i-cup", &TX1.to_string(), CHAIN_PENDING_START);
        assert_eq!(
            db::intent_state(&conn, "i-cup").unwrap().as_deref(),
            Some("LOCKED"),
            "mất điện hẳn ⇒ khoá intent còn LOCKED (không có ai nhả)"
        );
    }

    let conn2 = open_db(&path);
    let sh2 = shared(conn2);
    let bc = Rc::new(RecBroadcaster::ok(TX2));
    let (p, _signer) = live_ports(Rc::clone(&sh2), Rc::clone(&bc));

    let same = Pipeline::new(p.clone()).run(entry_intent("i-cup"));
    assert!(!same.ok);
    assert_eq!(same.reason.as_ref().unwrap().code, "DUPLICATE_INTENT");
    assert_eq!(bc.call_count(), 0, "KHÔNG phát lại (một cửa)");

    let new_cycle = Pipeline::new(p).run(entry_intent("i-moi"));
    assert!(!new_cycle.ok);
    assert_eq!(new_cycle.reason.as_ref().unwrap().code, "PENDING_TX_EXISTS");
    assert_eq!(bc.call_count(), 0, "tx chưa giải quyết ⇒ KHÔNG phát tx mới");

    drop(sh2);
    drop_db_files(&path);
}

// ══════════════════════════ T2 — MẤT ĐIỆN TRƯỚC BROADCAST (sau khi ký) ══════════════════════════

/// T2a: mất điện SAU KHI KÝ, chưa có dấu vết tx trên chain ⇒ restart:
///  - tx KHÔNG bị phát lại cho CÙNG lệnh (hàng intent §87 chặn trước khi tới chỗ ký/phát);
///  - chu kỳ MỚI vẫn chạy được ("trừ khi chưa từng ra chain"): không có hàng `txs` nào ⇒ `pendingTx=false`.
#[test]
fn t2a_mat_dien_sau_ky_truoc_khi_phat_khong_co_dau_vet_tx() {
    let path = temp_db_path("t2a");
    drop_db_files(&path);

    {
        let conn = open_db(&path);
        let sh = shared(conn);
        let bc = Rc::new(RecBroadcaster::crashing());
        let (mut p, signer) = live_ports(Rc::clone(&sh), Rc::clone(&bc));
        p.crash_on_receipt = false;

        let res = catch_unwind(AssertUnwindSafe(|| {
            Pipeline::new(p).run(entry_intent("i-1"))
        }));
        assert!(res.is_err(), "mất điện TRONG lời gọi phát");

        assert_eq!(signer.count(), 1, "tx ĐÃ được ký trước khi chết");
        assert_eq!(
            bc.call_count(),
            1,
            "lời gọi phát ĐÃ xảy ra (chết ngay trong đó)"
        );
        assert!(
            db::list_pending_txs(&sh.conn).unwrap().is_empty(),
            "chưa biết hash ⇒ KHÔNG có hàng `txs` (F3) — dấu vết DB duy nhất là hàng intent"
        );
        assert!(db::intent_state(&sh.conn, "i-1").unwrap().is_some());
    }

    let conn2 = open_db(&path);
    let sh2 = shared(conn2);
    assert!(
        db::list_pending_txs(&sh2.conn).unwrap().is_empty(),
        "tiến trình mới thấy `pendingTx = false` (không có tx nào được ghi)"
    );

    // CÙNG lệnh ⇒ vẫn bị chặn (hàng intent), KHÔNG ký/phát lại.
    let bc_same = Rc::new(RecBroadcaster::ok(TX2));
    let (p_same, signer_same) = live_ports(Rc::clone(&sh2), Rc::clone(&bc_same));
    let same = Pipeline::new(p_same).run(entry_intent("i-1"));
    assert!(!same.ok);
    assert_eq!(same.reason.as_ref().unwrap().code, "DUPLICATE_INTENT");
    assert_eq!(bc_same.call_count(), 0, "KHÔNG phát lại cho cùng lệnh");
    assert_eq!(signer_same.count(), 0, "chặn TRƯỚC khi ký");

    // Chu kỳ MỚI ⇒ đi hết đường bình thường, phát ĐÚNG MỘT lần.
    let bc_new = Rc::new(RecBroadcaster::ok(TX2));
    let (mut p_new, _s) = live_ports(Rc::clone(&sh2), Rc::clone(&bc_new));
    p_new.receipt = Ok(TxReceipt {
        found: true,
        status: Some(TxStatus::Success),
        block_number: Some(123),
        gas_used: Some(94_169),
        effective_gas_price: None,
    });
    let fresh = Pipeline::new(p_new).run(entry_intent("i-2"));
    assert!(fresh.ok, "chu kỳ mới phải chạy được: {:?}", fresh.reason);
    assert_eq!(bc_new.call_count(), 1);
    assert_eq!(
        db::tx_state(&sh2.conn, &TX2.to_string())
            .unwrap()
            .as_deref(),
        Some("FILLED")
    );

    drop(sh2);
    drop_db_files(&path);
}

/// T2b: `broadcast` NÉM lỗi = "CÓ THỂ đã ra chain" ⇒ cờ "đã CỐ ghi" bật (bộ đếm `broadcasts == 1`),
/// KHÔNG phát lại, KHÔNG nhả nonce (làn giữ tx đang bay) — §79/§147.
#[test]
fn t2b_phat_loi_la_da_co_ghi_mot_cua_cam_phat_lai_va_giu_nonce() {
    let path = temp_db_path("t2b");
    drop_db_files(&path);

    let conn = open_db(&path);
    let sh = shared(conn);
    let bc = Rc::new(RecBroadcaster::failing());
    let (p, _s) = live_ports(Rc::clone(&sh), Rc::clone(&bc));
    let lane = Rc::clone(p.nonce_lane.as_ref().expect("có làn nonce"));

    let r = Pipeline::new(p.clone()).run(entry_intent("i-loi"));
    assert!(!r.ok, "phát lỗi KHÔNG được coi là thành công");
    assert_eq!(r.reason.as_ref().unwrap().code, "BROADCAST_UNCERTAIN");
    assert_eq!(r.broadcasts, 1, "cờ 'đã CỐ ghi' phải bật ĐÚNG MỘT lần");
    assert_eq!(bc.call_count(), 1, "một cửa ghi ⇒ gọi phát ĐÚNG MỘT lần");
    assert!(r.tx_hash.is_none());
    assert!(
        r.reason.as_ref().unwrap().human.contains("KHÔNG thử lại"),
        "lý do phải nói rõ KHÔNG thử lại: {}",
        r.reason.as_ref().unwrap().human
    );
    assert_eq!(
        lane.in_flight(),
        vec![CHAIN_PENDING_START],
        "nonce KHÔNG được nhả khi chưa biết tx đã ra chain hay chưa"
    );
    assert!(
        db::list_pending_txs(&sh.conn).unwrap().is_empty(),
        "chưa có hash ⇒ không có hàng `txs` (GHI NHẬN: xem notes §4.3 — cờ 'đã cố ghi' không bền qua restart)"
    );

    // Cùng lệnh, lần chạy thứ hai ⇒ KHÔNG phát lại.
    let again = Pipeline::new(p).run(entry_intent("i-loi"));
    assert!(!again.ok);
    assert_eq!(again.reason.as_ref().unwrap().code, "DUPLICATE_INTENT");
    assert_eq!(bc.call_count(), 1, "vẫn chỉ MỘT lời gọi phát cho lệnh này");

    drop(sh);
    drop_db_files(&path);
}

/// T2c: "một cửa ghi" ở tầng EVM (`chain::writer::send_raw_once`) — răng cho cờ "đã CỐ ghi" của chính
/// tầng đó: cờ bật TRƯỚC lời gọi, nên phát LỖI cũng khoá đường phát lại (§79).
#[test]
fn t2c_mot_cua_ghi_o_tang_evm_cam_phat_lan_hai_du_lan_dau_loi() {
    struct CountingSender {
        calls: Cell<usize>,
        fail: bool,
    }
    impl RawSender for CountingSender {
        fn send_raw_transaction(&self, _raw: &[u8]) -> Result<B256, String> {
            self.calls.set(self.calls.get() + 1);
            if self.fail {
                Err("RPC timeout (giả lập: SAU khi node có thể đã nhận)".to_string())
            } else {
                Ok(TX1)
            }
        }
    }

    // (a) phát LỖI rồi thử lại ⇒ bị chặn, cổng ngoài chỉ được gọi ĐÚNG MỘT lần.
    let sender = CountingSender {
        calls: Cell::new(0),
        fail: true,
    };
    let mut attempt = BroadcastAttempt::new();
    let e1 = send_raw_once(&mut attempt, &sender, &[1, 2, 3]).unwrap_err();
    assert!(e1.contains(BROADCAST_ALREADY_ATTEMPTED), "{e1}");
    assert!(e1.contains("CÓ THỂ đã ra chain"), "{e1}");
    assert!(
        attempt.attempted(),
        "cờ 'đã CỐ ghi' phải bật DÙ lời gọi lỗi"
    );
    let e2 = send_raw_once(&mut attempt, &sender, &[1, 2, 3]).unwrap_err();
    assert!(e2.contains(BROADCAST_ALREADY_ATTEMPTED), "{e2}");
    assert_eq!(sender.calls.get(), 1, "cổng phát chỉ được gọi MỘT lần");

    // (b) phát THÀNH CÔNG rồi thử lại ⇒ cũng bị chặn.
    let sender_ok = CountingSender {
        calls: Cell::new(0),
        fail: false,
    };
    let mut attempt_ok = BroadcastAttempt::new();
    assert_eq!(
        send_raw_once(&mut attempt_ok, &sender_ok, &[9]).unwrap(),
        TX1
    );
    assert!(send_raw_once(&mut attempt_ok, &sender_ok, &[9]).is_err());
    assert_eq!(sender_ok.calls.get(), 1);
}

// ══════════════════════════════════ T3 — MẤT INTERNET ══════════════════════════════════

/// T3a: cả 2 feed chết ⇒ KHÔNG trade. Ở tầng quyết định: không có nến ⇒ `DATA_INSUFFICIENT` (HOLD);
/// đầu vào vô nghĩa (NaN) ⇒ `DATA_INVALID`. Ở tầng pipeline: cổng quote chết ⇒ `NO_POOL`, KHÔNG ghi DB.
#[test]
fn t3a_ca_hai_feed_chet_thi_khong_trade_va_khong_bia_so() {
    // (a) tầng quyết định chu kỳ: KHÔNG có nến nào (feed chết) ⇒ HOLD, không sinh intent.
    let ctx = CycleInputs {
        now_ms: NOW as f64,
        candles: &[],
        price: 2_500.0,
        atr_pct_1h: 0.05,
        adverse_regime_bars: 0.0,
        deployable_usd: 25.0,
        min_order_usd: 3.0,
        live_notional_cap_usd: 25.0,
        required_target_bps: 20.0,
        inventory_weth_raw: 0,
        usdt0_decimals: 6,
        weth_decimals: 18,
        usdt0_usd_price: 1.0,
        exit_cfg: ExitConfig {
            stop_atr_mult: 2.5,
            stop_min_bps: 300.0,
            stop_max_bps: 800.0,
            max_hold_hours: 96.0,
            trail_atr_mult: 2.5,
        },
        grid_cfg: None,
        cycle_id: "c-feed-chet".to_string(),
        intent_id: "i-feed-chet".to_string(),
    };
    let d = run_cycle(RUNNER_INIT, &ctx);
    assert!(d.intent.is_none(), "feed chết ⇒ KHÔNG được sinh intent");
    assert!(d.intent_type.is_none());
    assert_eq!(d.reason.as_str(), "DATA_INSUFFICIENT");
    assert_eq!(d.amount_in_raw, 0, "không có lệnh nào ⇒ không có số lượng");

    // (b) đầu vào vô nghĩa (NaN) ⇒ DATA_INVALID: cửa dữ liệu đóng TRƯỚC mọi quyết định.
    let bad = CycleInputs {
        price: f64::NAN,
        ..ctx
    };
    let d2 = run_cycle(RUNNER_INIT, &bad);
    assert!(d2.intent.is_none());
    assert_eq!(d2.reason.as_str(), "DATA_INVALID");

    // (c) pipeline: cổng quote chết (RPC chết) ⇒ NO_POOL, KHÔNG ghi DB, KHÔNG phát.
    let path = temp_db_path("t3a");
    drop_db_files(&path);
    let conn = open_db(&path);
    let sh = shared(conn);
    let bc = Rc::new(RecBroadcaster::ok(TX1));
    let (mut p, signer) = live_ports(Rc::clone(&sh), Rc::clone(&bc));
    p.quote = None;
    let r = Pipeline::new(p).run(entry_intent("i-quote-chet"));
    assert!(!r.ok);
    assert_eq!(r.reason.as_ref().unwrap().code, "NO_POOL");
    assert!(
        !r.reason.as_ref().unwrap().human.is_empty(),
        "phải có lý do"
    );
    assert_eq!(r.broadcasts, 0);
    assert_eq!(bc.call_count(), 0);
    assert_eq!(signer.count(), 0);
    assert!(db::list_pending_txs(&sh.conn).unwrap().is_empty());
    drop(sh);
    drop_db_files(&path);
}

/// T3b: RPC chết GIỮA chu kỳ (tx đã phát, không đọc được biên lai) ⇒ KHÔNG kết luận thành/bại:
/// mã `RECEIPT_PORT_MISSING`, hàng `txs` giữ `PENDING` để lần phục hồi sau còn dấu vết.
#[test]
fn t3b_rpc_chet_giua_chu_ky_that_bai_co_ma_va_ly_do() {
    let path = temp_db_path("t3b");
    drop_db_files(&path);

    let conn = open_db(&path);
    let sh = shared(conn);
    let bc = Rc::new(RecBroadcaster::ok(TX1));
    let (p, _s) = live_ports(Rc::clone(&sh), Rc::clone(&bc));
    sh.rpc_dead.set(true); // RPC chết ngay từ đầu chu kỳ này

    let r = Pipeline::new(p).run(entry_intent("i-rpc-chet"));
    assert!(!r.ok, "cổng chết KHÔNG được coi là thành công");
    assert!(
        r.reason.is_some(),
        "thất bại phải CÓ MÃ + lý do (§108) — không có nhánh im lặng"
    );
    let reason = r.reason.unwrap();
    assert_eq!(reason.code, "NO_POOL");
    assert!(!reason.human.is_empty(), "lý do: {}", reason.human);
    // GHI NHẬN (đúng như oracle TS): pipeline KHÔNG chuyển tiếp chuỗi lỗi của cổng quote vào
    // `reason.human` (`obtainQuote` của bản TS cũng `.unwrap_or(null)` rồi trả `NO_POOL`) — lý do THẬT của
    // RPC ("RPC_CHET …") là việc của tầng `api` (`notes` của /api/status). Engine: mã lý do §108; API: notes.
    assert_eq!(
        r.trace.last().unwrap().name,
        "obtainQuote",
        "dừng ĐÚNG bước 7"
    );
    assert!(r.tx_hash.is_none(), "không có tx nào ⇒ không được bịa hash");
    assert_eq!(r.broadcasts, 0, "cổng chết ⇒ chưa cố ghi lần nào");
    assert_eq!(bc.call_count(), 0, "KHÔNG phát gì khi quote chết");
    assert!(
        db::list_pending_txs(&sh.conn).unwrap().is_empty(),
        "không được bịa ra hàng `txs`"
    );

    // RPC chết ở ĐÚNG bước chờ biên lai (tx ĐÃ ra tới node): KHÔNG kết luận thành/bại, giữ dấu vết.
    sh.rpc_dead.set(false);
    let bc2 = Rc::new(RecBroadcaster::ok(TX2));
    let (mut p2, _s2) = live_ports(Rc::clone(&sh), Rc::clone(&bc2));
    p2.receipt = Err("RPC_CHET: không đọc được biên lai".to_string());
    let r2 = Pipeline::new(p2).run(entry_intent("i-rpc-chet-2"));
    assert!(!r2.ok);
    let reason2 = r2.reason.unwrap();
    assert_eq!(reason2.code, "RECEIPT_PORT_MISSING");
    assert!(
        reason2.human.contains("KHÔNG kết luận"),
        "lý do: {}",
        reason2.human
    );
    assert_eq!(
        bc2.call_count(),
        1,
        "tx đã ra tới node (một cửa, đúng 1 lần)"
    );
    assert_eq!(
        db::tx_state(&sh.conn, &TX2.to_string()).unwrap().as_deref(),
        Some("PENDING"),
        "tx giữ PENDING — lần phục hồi sau mới xử lý tiếp (§121-123)"
    );

    drop(sh);
    drop_db_files(&path);
}

/// T3c: RPC hồi ⇒ chu kỳ SAU **tự phục vụ lại, KHÔNG cần restart** — engine không "latch" lỗi,
/// và lần thất bại không để lại residue chặn đường.
#[test]
fn t3c_rpc_hoi_thi_chu_ky_sau_phuc_vu_lai_khong_can_restart() {
    let path = temp_db_path("t3c");
    drop_db_files(&path);

    let conn = open_db(&path);
    let sh = shared(conn);
    sh.rpc_dead.set(true); // đang mất mạng

    let bc = Rc::new(RecBroadcaster::ok(TX1));
    let (p, _s) = live_ports(Rc::clone(&sh), Rc::clone(&bc));
    let dead_run = Pipeline::new(p.clone()).run(entry_intent("i-mat-mang"));
    assert!(!dead_run.ok, "mất mạng ⇒ không chạy được");
    assert_eq!(bc.call_count(), 0);
    assert!(
        db::list_pending_txs(&sh.conn).unwrap().is_empty(),
        "chu kỳ thất bại KHÔNG được để lại residue chặn đường"
    );

    // Mạng CÓ LẠI — cùng tiến trình, cùng đối tượng cổng (không restart, không dựng lại gì).
    sh.rpc_dead.set(false);
    let (mut p2, _s2) = live_ports(Rc::clone(&sh), Rc::clone(&bc));
    p2.receipt = Ok(TxReceipt {
        found: true,
        status: Some(TxStatus::Success),
        block_number: Some(500),
        gas_used: Some(94_169),
        effective_gas_price: None,
    });
    let alive = Pipeline::new(p2).run(entry_intent("i-co-mang-lai"));
    assert!(
        alive.ok,
        "RPC hồi ⇒ phải tự phục vụ lại (không cần restart): {:?}",
        alive.reason
    );
    assert_eq!(alive.broadcasts, 1, "phát lại bình thường sau khi mạng hồi");
    assert_eq!(
        db::tx_state(&sh.conn, &TX1.to_string()).unwrap().as_deref(),
        Some("FILLED")
    );
    assert!(
        db::list_pending_txs(&sh.conn).unwrap().is_empty(),
        "đóng sổ xong ⇒ không còn tx chưa giải quyết (lệnh mới không bị chặn oan)"
    );

    drop(sh);
    drop_db_files(&path);
}

// ══════════════════════════ T4 — PHỤC HỒI CHƯA SẠCH ⇒ CHẶN ENTRY (§88) ══════════════════════════

/// T4: có residue chưa xác định ⇒ entry (và cả lệnh thoát) BỊ CHẶN; sau khi phục hồi SẠCH
/// (biên lai success ⇒ tx đóng sổ) ⇒ mới được mở lại. `entryAllowedAfterRecovery` phải là `false`
/// ở mọi trạng thái chưa xác định — đây là hàm THUẦN; việc nối vào runner là việc của orchestrator
/// (xem `build/p9/notes_faultinjection.md` §4.2).
#[test]
fn t4_phuc_hoi_chua_sach_chan_entry_cho_toi_khi_sach() {
    let path = temp_db_path("t4");
    drop_db_files(&path);

    {
        let conn = open_db(&path);
        residue_power_cut(&conn, "i-dang-bay", &TX1.to_string(), CHAIN_PENDING_START);
    }

    let conn2 = open_db(&path);
    let sh = shared(conn2);

    // Chưa biết trạng thái tx ⇒ cổng PHỤC HỒI chặn entry.
    let unknown = recover_on_startup(&RecoveryPorts {
        conn: &sh.conn,
        reader: &ChainReceipts {
            inner: Rc::new(mock_reader()),
        },
        wallet: "0xf0574173",
        now_ms: NOW,
        idle_breaker: BREAKER_IDLE,
    })
    .expect("phục hồi");
    assert_eq!(unknown.kind, RecoveryKind::UnknownTxState);
    assert!(!entry_allowed_after_recovery(unknown.kind));

    // Và cổng DỮ LIỆU (đang có tx chưa giải quyết) cũng chặn: cả ENTRY lẫn PROTECTIVE_EXIT (C12.1).
    let bc = Rc::new(RecBroadcaster::ok(TX2));
    let (p, _s) = live_ports(Rc::clone(&sh), Rc::clone(&bc));
    let blocked_entry = Pipeline::new(p.clone()).run(entry_intent("i-moi-1"));
    assert_eq!(
        blocked_entry.reason.as_ref().unwrap().code,
        "PENDING_TX_EXISTS"
    );
    let blocked_exit = Pipeline::new(p).run(protective_exit_intent("i-thoat-1"));
    assert!(
        !blocked_exit.ok,
        "UNKNOWN_TX_STATE khoá TẤT CẢ — kể cả lệnh thoát (§123/C12.1)"
    );
    assert_eq!(
        blocked_exit.reason.as_ref().unwrap().code,
        "PENDING_TX_EXISTS"
    );
    assert_eq!(bc.call_count(), 0, "chưa phục hồi sạch ⇒ KHÔNG phát gì");

    // Người vận hành đối chiếu chain: tx THÀNH CÔNG ⇒ phục hồi SẠCH (FILLED).
    let chain = Rc::new(mock_reader().with_receipt(
        TX1,
        engine::chain::types::TxReceipt {
            found: true,
            status: Some(engine::chain::types::TxStatus::Success),
            block_number: Some(777),
        },
    ));
    let clean = recover_on_startup(&RecoveryPorts {
        conn: &sh.conn,
        reader: &ChainReceipts {
            inner: Rc::clone(&chain),
        },
        wallet: "0xf0574173",
        now_ms: NOW + 60_000,
        idle_breaker: BREAKER_IDLE,
    })
    .expect("phục hồi sạch");
    assert_eq!(clean.kind, RecoveryKind::Filled);
    assert!(
        entry_allowed_after_recovery(clean.kind),
        "phục hồi sạch ⇒ mở lại"
    );
    assert_eq!(
        db::tx_state(&sh.conn, &TX1.to_string()).unwrap().as_deref(),
        Some("FILLED"),
        "tx đóng sổ"
    );
    assert!(db::list_pending_txs(&sh.conn).unwrap().is_empty());

    // Sau khi sạch, chu kỳ mới chạy được bình thường.
    let bc2 = Rc::new(RecBroadcaster::ok(TX2));
    let (mut p2, _s2) = live_ports(Rc::clone(&sh), Rc::clone(&bc2));
    p2.receipt = Ok(TxReceipt {
        found: true,
        status: Some(TxStatus::Success),
        block_number: Some(778),
        gas_used: Some(94_169),
        effective_gas_price: None,
    });
    let open_again = Pipeline::new(p2).run(entry_intent("i-sau-khi-sach"));
    assert!(
        open_again.ok,
        "phục hồi SẠCH rồi thì mới được mở lại: {:?}",
        open_again.reason
    );
    assert_eq!(bc2.call_count(), 1);

    drop(sh);
    drop_db_files(&path);
}

// ══════════════════════════════════ T5 — XUNG ĐỘT ══════════════════════════════════

/// T5a: **breaker INTEGRITY + OPERATIONAL cùng lúc ⇒ INTEGRITY thắng.**
///
/// Đây là lỗi THẬT tìm được bằng test này (đỏ trước khi sửa, xem notes §3): bước 9 ghi đè breaker vô
/// điều kiện bằng mã của `assessRisk` (chỉ sinh mã OPERATIONAL) ⇒ breaker toàn vẹn đang bật bị HẠ CẤP,
/// cổng `circuitBreakerIntegrity` hết chặn ⇒ lệnh THOÁT được ký + phát trong khi thế giới không đáng tin.
/// Sau khi sửa: mã OPERATIONAL KHÔNG hạ cấp được INTEGRITY (ghi lại mã bị bỏ qua vào `detail`).
#[test]
fn t5a_integrity_thang_operational_khong_bi_ha_cap_boi_risk_trip() {
    let path = temp_db_path("t5a");
    drop_db_files(&path);

    let conn = open_db(&path);
    let sh = shared(conn);
    let bc = Rc::new(RecBroadcaster::ok(TX1));
    let (mut p, signer) = live_ports(Rc::clone(&sh), Rc::clone(&bc));

    // Breaker đường vào: INTEGRITY (ví không khớp sổ — "thế giới không đáng tin").
    p.breaker = trip(BreakerCode::BalanceMismatch, "tồn kho lệch", NOW);
    assert_eq!(p.breaker.cls, Some(BreakerClass::Integrity));
    // Đồng thời, hạn mức rủi ro trong CÙNG chu kỳ cũng bị vượt (drawdown ≥ 1200 bps) ⇒ OPERATIONAL.
    p.equity = EquitySnapshot {
        day_start_usd: 3.91,
        peak_usd: 3.91,
        current_usd: 3.40, // −13,0% ⇒ chạm DRAWDOWN_HARD (1200 bps)
        consecutive_losses: 0,
        last_loss_at_ms: None,
    };

    let r = Pipeline::new(p).run(protective_exit_intent("i-xung-dot"));
    assert!(
        !r.ok,
        "INTEGRITY phải THẮNG: lệnh thoát cũng bị chặn ⇒ {:?}",
        r.reason
    );
    assert_eq!(
        r.reason.as_ref().unwrap().code,
        "CIRCUIT_BREAKER_INTEGRITY",
        "phải chặn bằng mã của lớp TOÀN VẸN"
    );
    assert_eq!(
        r.breaker.cls,
        Some(BreakerClass::Integrity),
        "breaker KHÔNG được bị hạ cấp xuống OPERATIONAL"
    );
    assert_eq!(
        r.breaker.code,
        Some(BreakerCode::BalanceMismatch),
        "giữ NGUYÊN mã toàn vẹn đang bật"
    );
    assert!(
        r.breaker.detail.contains("DRAWDOWN_HARD") && r.breaker.detail.contains("GIỮ"),
        "mã bị bỏ qua phải được ghi lại để audit: {}",
        r.breaker.detail
    );
    assert_eq!(r.broadcasts, 0, "chưa cố ghi lần nào");
    assert_eq!(
        bc.call_count(),
        0,
        "KHÔNG được ký/phát khi toàn vẹn không đáng tin"
    );
    assert_eq!(signer.count(), 0);

    // Chiều NGƯỢC LẠI (NÂNG cấp) vẫn phải xảy ra: OPERATIONAL cùng bật + phát hiện `UNKNOWN_TX_STATE`
    // muộn trong CÙNG chu kỳ ⇒ kết quả là INTEGRITY. Dùng lệnh THOÁT vì OPERATIONAL không chặn lệnh thoát
    // (đúng §89 "exits still allowed") nên chu kỳ đi tới được bước 22 — nơi sự thật về tx lộ ra.
    let bc2 = Rc::new(RecBroadcaster::ok(TX2));
    let (mut p2, _s2) = live_ports(Rc::clone(&sh), Rc::clone(&bc2));
    p2.breaker = trip(BreakerCode::DrawdownHard, "drawdown cứng", NOW);
    p2.equity = EquitySnapshot {
        day_start_usd: 3.91,
        peak_usd: 3.91,
        current_usd: 3.40,
        consecutive_losses: 0,
        last_loss_at_ms: None,
    };
    p2.receipt = Ok(TxReceipt::default()); // không thấy biên lai ⇒ UNKNOWN (INTEGRITY)
    let upgrade = Pipeline::new(p2).run(protective_exit_intent("i-nang-cap"));
    assert!(!upgrade.ok);
    assert_eq!(upgrade.reason.as_ref().unwrap().code, "UNKNOWN_TX_STATE");
    assert_eq!(
        upgrade.breaker.cls,
        Some(BreakerClass::Integrity),
        "UNKNOWN_TX_STATE phải NÂNG cấp lên INTEGRITY"
    );
    assert_eq!(upgrade.breaker.code, Some(BreakerCode::UnknownTxState));
    assert_eq!(
        bc2.call_count(),
        1,
        "lệnh thoát đi được khi chỉ có breaker vận hành"
    );

    drop(sh);
    drop_db_files(&path);
}

/// T5b: bảng chặn hai lớp breaker (§89 + Part D) + xác nhận xếp lớp ở tầng cổng:
/// OPERATIONAL chặn ENTRY nhưng KHÔNG chặn lệnh thoát; INTEGRITY chặn TẤT CẢ.
#[test]
fn t5b_bang_chan_hai_lop_breaker() {
    let op = trip(BreakerCode::DrawdownHard, "vận hành", NOW);
    let integ = trip(BreakerCode::UnknownTxState, "toàn vẹn", NOW);
    assert_eq!(
        breaker_class(BreakerCode::DrawdownHard),
        BreakerClass::Operational
    );
    assert_eq!(
        breaker_class(BreakerCode::UnknownTxState),
        BreakerClass::Integrity
    );

    assert!(breaker_blocks(&op, IntentType::Entry));
    assert!(!breaker_blocks(&op, IntentType::TargetExit));
    assert!(!breaker_blocks(&op, IntentType::TrailExit));
    assert!(!breaker_blocks(&op, IntentType::ProtectiveExit));

    for t in [
        IntentType::Entry,
        IntentType::TargetExit,
        IntentType::TrailExit,
        IntentType::ProtectiveExit,
    ] {
        assert!(
            breaker_blocks(&integ, t),
            "INTEGRITY phải chặn TẤT CẢ, kể cả {}",
            t.as_str()
        );
    }
    assert!(!breaker_blocks(&BREAKER_IDLE, IntentType::Entry));
}

// ═══════════════════ BỔ SUNG: breaker trong BỘ NHỚ không bền qua restart (§4.3 notes) ═══════════════════

/// T5b: kill_switch + PROTECTIVE_EXIT ⇒ kill switch THẮNG (không ký, không phát, lý do mã rõ).
/// Thiết kế: công tắc dừng (§L12) chặn MỌI loại intent — ENTRY **và** cả ba loại thoát (TARGET/TRAIL/
/// PROTECTIVE). Nặng hơn cả breaker INTEGRITY (§89). Chạy cùng tiến trình: bật công tắc GIỮA chu kỳ
/// (trước bước 18) bằng `Shared.halt_on_sim = true` ⇒ mô phỏng người vận hành tạo file HALT /
/// gõ `POST /halt` khi bot đang xử lý.
#[test]
fn t5b_kill_switch_thang_protective_exit() {
    let path = temp_db_path("t5b");
    drop_db_files(&path);

    let conn = open_db(&path);
    let sh = shared(conn);
    let bc = Rc::new(RecBroadcaster::ok(TX1));
    let (p, signer) = live_ports(Rc::clone(&sh), Rc::clone(&bc));
    sh.halted.set(false);
    sh.halt_on_sim.set(true); // công tắc bật GIỮA chu kỳ (người vận hành tạo HALT)

    let r = Pipeline::new(p).run(protective_exit_intent("i-kill"));
    assert!(
        !r.ok,
        "công tắc dừng phải chặn lệnh THOÁT (PROTECTIVE) — không ký, không phát"
    );
    assert_eq!(
        r.reason.as_ref().unwrap().code,
        "KILL_SWITCH",
        "mã lý do phải là KILL_SWITCH, không phải breaker"
    );
    assert_eq!(r.broadcasts, 0, "chưa cố ghi lần nào");
    assert_eq!(bc.call_count(), 0, "KHÔNG được phát khi công tắc đang bật");
    assert_eq!(signer.count(), 0, "KHÔNG được ký khi công tắc đang bật");

    drop(sh);
    drop_db_files(&path);
}

/// GHI NHẬN (không phải bất biến mong muốn): cờ "đã CỐ ghi" của tiến trình và của tầng EVM đều nằm
/// trong BỘ NHỚ ⇒ một `BroadcastAttempt` mới (tiến trình mới) không biết lần phát không chắc chắn trước đó.
/// Hàng rào BỀN duy nhất là SQLite (`intents` UNIQUE + `txs`). Nếu sau này bền hoá cờ này thì test ĐỎ
/// và người sửa buộc phải đọc `build/p9/notes_faultinjection.md` §4.3 (CHỜ ORCHESTRATOR).
#[test]
fn ghi_nhan_co_da_co_ghi_chi_o_bo_nho_khong_ben_qua_restart() {
    struct Sender {
        calls: Cell<usize>,
    }
    impl RawSender for Sender {
        fn send_raw_transaction(&self, _raw: &[u8]) -> Result<B256, String> {
            self.calls.set(self.calls.get() + 1);
            Err("RPC timeout".to_string())
        }
    }

    // Tiến trình #1: đã CỐ ghi (lỗi) ⇒ khoá.
    let mut attempt_1 = BroadcastAttempt::new();
    assert!(send_raw_once(
        &mut attempt_1,
        &Sender {
            calls: Cell::new(0)
        },
        &[1]
    )
    .is_err());
    assert!(attempt_1.attempted());

    // "Tiến trình #2" (đối tượng mới = bộ nhớ mới): cờ đã mất ⇒ cổng mở lại.
    let sender_2 = Sender {
        calls: Cell::new(0),
    };
    let mut attempt_2 = BroadcastAttempt::new();
    assert!(
        !attempt_2.attempted(),
        "cờ trong bộ nhớ không bền qua restart — đây là lý do phải có hàng rào SQLite"
    );
    assert!(send_raw_once(&mut attempt_2, &sender_2, &[1]).is_err());
    assert_eq!(
        sender_2.calls.get(),
        1,
        "cổng gọi ra ngoài ĐÚNG một lần trong tiến trình mới (không tự nhân đôi trong CÙNG tiến trình)"
    );
}

/// T4 via PaperRunner: phục hồi chưa sạch ⇒ CHẶN entry; phục hồi sạch ⇒ entry mở lại.
/// Đây là test CHẠY QUA RUNNER THẬT (không chỉ hàm thuần) — đúng yêu cầu notes_faultinjection §4.2.
#[test]
fn t4_via_runner_unknown_chan_entry_sach_mo_lai() {
    let path = temp_db_path("t4-runner");
    drop_db_files(&path);

    let conn = open_db(&path);
    // Dựng residue: tx đang bay (UNKNOWN)
    residue_power_cut(&conn, "i-dang-bay", &TX1.to_string(), CHAIN_PENDING_START);

    let conn2 = open_db(&path);
    let reader = ChainReceipts {
        inner: Rc::new(mock_reader()),
    };
    let kill = KillSwitch::idle("HALT");

    let mut runner = PaperRunner::start(&conn2, &reader, Mode::Paper, kill, NOW).unwrap();
    // Trước khi phục hồi sạch: cổng phục hồi phải ĐÓNG (UNKNOWN_TX_STATE)
    assert!(!runner.entry_allowed());
    assert_eq!(
        runner.recovery().kind,
        engine::recovery::RecoveryKind::UnknownTxState
    );
    assert_eq!(
        runner
            .recovery()
            .block_code_for(engine::gates::IntentType::Entry),
        Some("UNKNOWN_TX_STATE".to_string())
    );

    // Chu kỳ đầu: entry bị chặn bởi cổng phục hồi, cổng thật KHÔNG được gọi
    let mut gate_called = false;
    let run = runner
        .run_cycle(
            engine::cycle_runner::RUNNER_INIT,
            &CycleInputs {
                now_ms: NOW as f64,
                candles: &[Candle {
                    ts: NOW - 60_000,
                    open: 2500.0,
                    high: 2501.0,
                    low: 2499.0,
                    close: 2500.0,
                    volume: 1.0,
                }],
                price: 2500.0,
                atr_pct_1h: 0.05,
                adverse_regime_bars: 0.0,
                deployable_usd: 25.0,
                min_order_usd: 3.0,
                live_notional_cap_usd: 25.0,
                required_target_bps: 20.0,
                inventory_weth_raw: 0,
                usdt0_decimals: 6,
                weth_decimals: 18,
                usdt0_usd_price: 1.0,
                exit_cfg: engine::exits::ExitConfig {
                    stop_atr_mult: 2.5,
                    stop_min_bps: 300.0,
                    stop_max_bps: 800.0,
                    max_hold_hours: 96.0,
                    trail_atr_mult: 2.5,
                },
                grid_cfg: None,
                cycle_id: "c1".to_string(),
                intent_id: "i1".to_string(),
            },
            &mut |_intent| {
                gate_called = true;
                IntentVerdict {
                    ok: true,
                    reason_code: None,
                }
            },
        )
        .unwrap();
    assert!(
        run.blocked_by_recovery,
        "DEBUG T4: kind={:?} allow_entry={} allow_exits={} block_code={:?} reason={} gate_called={} intent_type={:?} decision={:?}",
        run.recovery.kind,
        run.recovery.entry_allowed(),
        run.recovery.allow_exits,
        run.recovery.block_code,
        run.reason,
        run.gate_called,
        run.intent_type(),
        run.decision,
    );
    assert_eq!(run.reason, "UNKNOWN_TX_STATE");
    assert!(
        !gate_called,
        "cổng thật KHÔNG được gọi khi cổng phục hồi chặn"
    );

    // Người vận hành đối chiếu chain: tx THÀNH CÔNG ⇒ phục hồi SẠCH
    let reader_ok = ChainReceipts {
        inner: Rc::new(mock_reader().with_receipt(
            TX1,
            engine::chain::types::TxReceipt {
                found: true,
                status: Some(engine::chain::types::TxStatus::Success),
                block_number: Some(777),
            },
        )),
    };
    // Cập nhật cổng phục hồi bằng cách tạo runner mới với reader mới (reader là private)
    let kill = KillSwitch::idle("HALT");
    let mut runner = PaperRunner::start(&conn2, &reader_ok, Mode::Paper, kill, NOW).unwrap();
    runner.refresh_recovery(NOW + 60_000).unwrap();

    // Cổng phục hồi đã MỞ (FILLED + reconcile sạch)
    assert!(runner.entry_allowed());
    // kind: `Filled` ngay lúc reconcile; lượt refresh SAU khi đã bền hoá FILLED sẽ thấy
    // `Nothing` ("không còn giao dịch chưa giải quyết") — CẢ HAI đều = phục hồi sạch, entry mở.
    assert!(
        matches!(
            runner.recovery().kind,
            engine::recovery::RecoveryKind::Filled | engine::recovery::RecoveryKind::Nothing
        ),
        "kind={:?} phải là trạng thái đã phục hồi sạch",
        runner.recovery().kind
    );

    // Chu kỳ sau: entry chạy được (HOLD vì không đủ nến, nhưng KHÔNG bị chặn bởi phục hồi)
    let run2 = runner
        .run_cycle(
            engine::cycle_runner::RUNNER_INIT,
            &CycleInputs {
                now_ms: (NOW + 60_000) as f64,
                candles: &[Candle {
                    ts: NOW,
                    open: 2500.0,
                    high: 2501.0,
                    low: 2499.0,
                    close: 2500.0,
                    volume: 1.0,
                }],
                price: 2500.0,
                atr_pct_1h: 0.05,
                adverse_regime_bars: 0.0,
                deployable_usd: 25.0,
                min_order_usd: 3.0,
                live_notional_cap_usd: 25.0,
                required_target_bps: 20.0,
                inventory_weth_raw: 0,
                usdt0_decimals: 6,
                weth_decimals: 18,
                usdt0_usd_price: 1.0,
                exit_cfg: engine::exits::ExitConfig {
                    stop_atr_mult: 2.5,
                    stop_min_bps: 300.0,
                    stop_max_bps: 800.0,
                    max_hold_hours: 96.0,
                    trail_atr_mult: 2.5,
                },
                grid_cfg: None,
                cycle_id: "c2".to_string(),
                intent_id: "i2".to_string(),
            },
            &mut |_intent| IntentVerdict {
                ok: true,
                reason_code: None,
            },
        )
        .unwrap();
    assert!(
        !run2.blocked_by_recovery,
        "phục hồi sạch ⇒ cổng phục hồi mở, không chặn entry"
    );
    assert_eq!(
        run2.reason, "DATA_INSUFFICIENT",
        "chỉ 1 nến ⇒ HOLD, không phải bị chặn"
    );

    drop_db_files(&path);
}
