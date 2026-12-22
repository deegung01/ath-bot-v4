//! Phục hồi sau restart (§88, §121-122, §123) + phân loại biên lai.
//!
//! Nguyên tắc: ví là nguồn sự thật (§130). Với mỗi giao dịch chưa giải quyết:
//!  - có receipt, thành công  -> `FILLED`   (đối soát ở tầng trên)
//!  - có receipt, thất bại    -> `REVERTED` (đóng cycle)
//!  - KHÔNG xác định được     -> `UNKNOWN_TX_STATE`: dừng làn, kéo breaker INTEGRITY, báo người.
//!
//! **KHÔNG BAO GIỜ** phát lại giao dịch cũ, **KHÔNG bao giờ** tự "thay thế" giao dịch (§123).
//!
//! Port NGUYÊN từ `argx/src/engine/recovery.ts` + `argx/src/executor/receipt.ts` (oracle, chỉ đọc).
//! Ràng buộc DB ở đây là **SQLite cục bộ** (không mạng) nên vẫn test được không cần RPC.

use rusqlite::Connection;

use crate::breaker::{trip, BreakerCode, BreakerState};
use crate::db;

/// Biên lai giao dịch đã chuẩn hoá (§121). `found = false` nghĩa là CHƯA BIẾT, **không** phải thất bại.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TxReceipt {
    pub found: bool,
    pub status: Option<TxStatus>,
    pub block_number: Option<i64>,
    pub gas_used: Option<u128>,
    pub effective_gas_price: Option<u128>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TxStatus {
    Success,
    Reverted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReconcileAction {
    MarkFilled,
    MarkReverted,
    UnknownTxState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReconcileOutcome {
    pub action: ReconcileAction,
    /// `true` = đã kết luận được trạng thái; `false` = chưa biết (cần người/breaker xử lý).
    pub resolved: bool,
    pub detail: String,
}

/// §121-123: từ biên lai suy ra hành động. **KHÔNG bao giờ** kết luận thất bại khi chưa thấy biên lai —
/// "chưa thấy" và "đã revert" là hai chuyện khác nhau, gộp chúng lại là cách mất tiền.
pub fn reconcile_receipt(receipt: TxReceipt) -> ReconcileOutcome {
    if !receipt.found {
        return ReconcileOutcome {
            action: ReconcileAction::UnknownTxState,
            resolved: false,
            detail: "không thấy receipt -> KHÔNG kết luận, KHÔNG phát lại, chờ đối chiếu (§123)"
                .to_string(),
        };
    }
    match receipt.status {
        Some(TxStatus::Success) => ReconcileOutcome {
            action: ReconcileAction::MarkFilled,
            resolved: true,
            detail: "receipt success -> FILLED, đối soát số dư thật".to_string(),
        },
        Some(TxStatus::Reverted) => ReconcileOutcome {
            action: ReconcileAction::MarkReverted,
            resolved: true,
            detail: "receipt reverted -> đóng cycle, không phát lại".to_string(),
        },
        None => ReconcileOutcome {
            action: ReconcileAction::UnknownTxState,
            resolved: false,
            detail: "receipt thiếu trường status -> coi như chưa biết".to_string(),
        },
    }
}

/// Một hàng giao dịch chưa giải quyết (`state ∈ PENDING/BROADCAST/UNKNOWN`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTxRow {
    pub tx_hash: String,
    pub intent_id: Option<String>,
    pub nonce: Option<i64>,
    pub state: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryKind {
    Nothing,
    Filled,
    Reverted,
    UnknownTxState,
    Mixed,
}

impl RecoveryKind {
    pub fn as_str(self) -> &'static str {
        match self {
            RecoveryKind::Nothing => "NOTHING",
            RecoveryKind::Filled => "FILLED",
            RecoveryKind::Reverted => "REVERTED",
            RecoveryKind::UnknownTxState => "UNKNOWN_TX_STATE",
            RecoveryKind::Mixed => "MIXED",
        }
    }
}

/// THỨ TỰ PHỤC HỒI (§88) — TRƯỚC ĐÂY chỉ là một CÂU MÔ TẢ trong `actions`, không có gì ép tầng runner làm
/// theo (review P4 mục B9). Nay nó là dữ liệu **CÓ KIỂU** để tầng gọi tiêu thụ được.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RecoveryStep {
    Protect,
    Reconcile,
    ProtectiveExit,
    AllowEntry,
}

impl RecoveryStep {
    pub fn as_str(self) -> &'static str {
        match self {
            RecoveryStep::Protect => "PROTECT",
            RecoveryStep::Reconcile => "RECONCILE",
            RecoveryStep::ProtectiveExit => "PROTECTIVE_EXIT",
            RecoveryStep::AllowEntry => "ALLOW_ENTRY",
        }
    }
}

/// Thứ tự phục hồi đầy đủ (§88).
pub const RECOVERY_ORDER: [RecoveryStep; 4] = [
    RecoveryStep::Protect,
    RecoveryStep::Reconcile,
    RecoveryStep::ProtectiveExit,
    RecoveryStep::AllowEntry,
];

/// Kế hoạch phục hồi theo trạng thái đã phát hiện.
///
/// Chưa xác định được trạng thái tx (UNKNOWN/MIXED) ⇒ **DỪNG ở PROTECT + RECONCILE**: không có chuyện
/// "thoát vị thế" hay "vào lệnh mới" khi còn chưa biết chain đang có gì (§123, chốt tại §C12.1).
pub fn recovery_plan(kind: RecoveryKind) -> Vec<RecoveryStep> {
    match kind {
        RecoveryKind::UnknownTxState | RecoveryKind::Mixed => {
            vec![RecoveryStep::Protect, RecoveryStep::Reconcile]
        }
        _ => RECOVERY_ORDER.to_vec(),
    }
}

/// Cổng cho tầng runner: chỉ được phép vào lệnh MỚI khi phục hồi đã XÁC ĐỊNH XONG trạng thái (§88).
pub fn entry_allowed_after_recovery(kind: RecoveryKind) -> bool {
    matches!(
        kind,
        RecoveryKind::Nothing | RecoveryKind::Filled | RecoveryKind::Reverted
    )
}

/// Cổng đọc chain — bản THẬT (Alloy) là việc của P9-3; ở đây chỉ cần biên lai.
pub trait ReceiptReader {
    fn get_tx_receipt(&self, tx_hash: &str) -> TxReceipt;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryResult {
    pub kind: RecoveryKind,
    pub resolved: usize,
    pub unknown: Vec<String>,
    pub actions: Vec<String>,
    /// Thứ tự phải thực hiện, CÓ KIỂU — xem [`recovery_plan`].
    pub plan: Vec<RecoveryStep>,
    pub breaker: BreakerState,
}

/// Cổng vào của phục hồi (mirror `RecoveryPorts` của bản TS).
pub struct RecoveryPorts<'a> {
    pub conn: &'a Connection,
    pub reader: &'a dyn ReceiptReader,
    pub wallet: &'a str,
    pub now_ms: i64,
    pub idle_breaker: BreakerState,
}

/// Danh sách giao dịch chưa giải quyết, CŨ → MỚI (đúng truy vấn của bản TS).
pub fn list_pending_txs(conn: &Connection) -> rusqlite::Result<Vec<PendingTxRow>> {
    db::list_pending_txs(conn)
}

impl RecoveryKind {
    /// Đọc lại `kind` từ chuỗi đã bền hoá (`RecoveryKind::as_str`) — `None` khi chuỗi LẠ.
    ///
    /// `None` (chứ không phải một giá trị mặc định) là có chủ ý: một hàng `RECOVERY_GATE` không đọc hiểu
    /// được thì tầng gọi phải XỬ LÝ (coi như CHƯA BIẾT rồi tự phục hồi lại), tuyệt đối không suy ra
    /// `NOTHING` — mặc định lạc quan ở đúng chỗ này là mở cửa cho entry sau một lần mất điện.
    pub fn parse(raw: &str) -> Option<RecoveryKind> {
        match raw {
            "NOTHING" => Some(RecoveryKind::Nothing),
            "FILLED" => Some(RecoveryKind::Filled),
            "REVERTED" => Some(RecoveryKind::Reverted),
            "UNKNOWN_TX_STATE" => Some(RecoveryKind::UnknownTxState),
            "MIXED" => Some(RecoveryKind::Mixed),
            _ => None,
        }
    }
}

/// Trạng thái phục hồi **ĐÃ TIÊU THỤ** (§88) — port NGUYÊN `RecoveryCompliance` của
/// `argx/src/runner/paperRunner.ts:220-249`. Đây là thứ tầng RUNNER đọc để quyết định có được mở rủi ro
/// mới; hàm thuần `entry_allowed_after_recovery` một mình KHÔNG có tác dụng gì (nợ đã ghi ở
/// `build/p9/notes_faultinjection.md` §4.2: "hai hàm ĐÃ CÓ và ĐÚNG nhưng **không ai tiêu thụ**").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryCompliance {
    pub kind: RecoveryKind,
    /// Thứ tự phục hồi phải làm ([`recovery_plan`]) — DỮ LIỆU, không phải câu mô tả.
    pub plan: Vec<RecoveryStep>,
    pub actions: Vec<String>,
    /// §88: chỉ được VÀO lệnh mới khi phục hồi đã XÁC ĐỊNH XONG trạng thái tx.
    pub allow_entry: bool,
    /// `plan` có bước `PROTECTIVE_EXIT` ⇒ được phép THOÁT vị thế; UNKNOWN/MIXED thì KHÔNG (§123/C12.1).
    pub allow_exits: bool,
    /// Mã §108 phải dùng khi TỪ CHỐI (`None` = cổng đang mở).
    pub block_code: Option<&'static str>,
}

/// Mã §108 dùng khi cổng phục hồi đóng — ĐÚNG mã như oracle (`paperRunner.ts:247`) và như trạng thái đã
/// bền hoá trong bảng `txs` (§123). Một mã, một nghĩa, không có bản sao thứ hai.
pub const CODE_RECOVERY_BLOCKED: &str = "UNKNOWN_TX_STATE";

impl RecoveryCompliance {
    /// Mã §108 phải dùng để TỪ CHỐI intent loại này (`None` = được phép) — mirror `recoveryBlockCode`
    /// của `paperRunner.ts:383-387`: ENTRY hỏi `allow_entry`, mọi loại THOÁT hỏi `allow_exits`.
    pub fn block_code_for(&self, intent_type: crate::gates::IntentType) -> Option<&'static str> {
        if intent_type == crate::gates::IntentType::Entry {
            if self.allow_entry {
                None
            } else {
                self.block_code
            }
        } else if self.allow_exits {
            None
        } else {
            self.block_code
        }
    }

    /// Cổng CÓ MỞ cho lệnh mới không — điều kiện §88 có ĐỦ HAI VẾ: *(a)* tx đã rõ kết quả (`allow_entry`)
    /// **và** *(b)* đối soát sạch (không còn hàng `txs` chưa giải quyết). Vế (b) là câu hỏi về DB TẠI THỜI
    /// ĐIỂM CHẠY (một tx có thể được ghi SAU lần phục hồi khởi động) nên phải truyền vào, không suy từ `kind`.
    pub fn entry_allowed_with(&self, reconcile_clean: bool) -> bool {
        self.allow_entry && reconcile_clean
    }
}

/// Tiêu thụ [`RecoveryResult`] ⇒ cổng phục hồi CÓ KIỂU (§88). THUẦN: test được không cần DB/chain.
pub fn recovery_compliance(result: &RecoveryResult) -> RecoveryCompliance {
    let allow_entry = entry_allowed_after_recovery(result.kind);
    // Bước `PROTECTIVE_EXIT` CHỈ có trong kế hoạch khi trạng thái tx đã xác định (xem [`recovery_plan`]).
    let allow_exits = result.plan.contains(&RecoveryStep::ProtectiveExit);
    RecoveryCompliance {
        kind: result.kind,
        plan: result.plan.clone(),
        actions: result.actions.clone(),
        allow_entry,
        allow_exits,
        block_code: if allow_entry && allow_exits {
            None
        } else {
            Some(CODE_RECOVERY_BLOCKED)
        },
    }
}

// ───────────────────────── BỀN HOÁ CỔNG PHỤC HỒI (KHÔNG đổi schema §87/§120) ─────────────────────────

/// Tên sự kiện ghi vào bảng `events` **có sẵn** của §120 mỗi lần trạng thái cổng phục hồi được chốt.
///
/// Vì sao dùng `events` thay vì thêm bảng: schema `state.db` được port NGUYÊN (§120) và cùng file DB còn
/// được bản bot TS đọc — thêm bảng là thay đổi schema dùng chung. Bảng `events(at_ms, event, payload)` đã
/// có đúng hình dạng "nhật ký CHỈ-GHI-THÊM", nên trạng thái cổng phục hồi **BỀN qua restart** mà không có
/// rủi ro trôi schema. Hàng MỚI NHẤT quyết định trạng thái hiện tại (có `at_ms` để audit diễn biến).
pub const EVENT_RECOVERY_GATE: &str = "RECOVERY_GATE";

/// Cổng phục hồi ĐÃ ĐỌC LẠI từ SQLite (tiến trình mới / vòng chạy sau).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryGate {
    pub kind: RecoveryKind,
    pub allow_entry: bool,
    pub allow_exits: bool,
    pub block_code: Option<String>,
    /// Không còn hàng `txs` `PENDING/BROADCAST/UNKNOWN` ở thời điểm ghi (§88 vế (b)).
    pub reconcile_clean: bool,
    pub unknown: Vec<String>,
    pub at_ms: i64,
}

impl RecoveryGate {
    /// **Cổng cho ENTRY mới** — §88 đòi CẢ HAI: tx đã rõ kết quả **và** đối soát sạch.
    pub fn entry_allowed(&self) -> bool {
        self.allow_entry && self.reconcile_clean
    }

    /// Mã §108 phải dùng để từ chối intent loại này (`None` = cho qua) — cùng luật với
    /// [`RecoveryCompliance::block_code_for`].
    pub fn block_code_for(&self, intent_type: crate::gates::IntentType) -> Option<String> {
        let allowed = if intent_type == crate::gates::IntentType::Entry {
            self.entry_allowed()
        } else {
            self.allow_exits
        };
        if allowed {
            None
        } else {
            Some(
                self.block_code
                    .clone()
                    .unwrap_or_else(|| CODE_RECOVERY_BLOCKED.to_string()),
            )
        }
    }
}

/// Ghi trạng thái cổng phục hồi vào bảng `events` (CHỈ GHI THÊM — không sửa hàng cũ, để audit đọc được
/// diễn biến: UNKNOWN lúc nào, sạch lại lúc nào).
pub fn persist_recovery_gate(
    conn: &Connection,
    now_ms: i64,
    compliance: &RecoveryCompliance,
    reconcile_clean: bool,
    unknown: &[String],
) -> rusqlite::Result<()> {
    let payload = serde_json::json!({
        "kind": compliance.kind.as_str(),
        "allowEntry": compliance.allow_entry,
        "allowExits": compliance.allow_exits,
        "blockCode": compliance.block_code,
        "reconcileClean": reconcile_clean,
        "unknown": unknown,
        "plan": compliance
            .plan
            .iter()
            .map(|step| step.as_str())
            .collect::<Vec<_>>(),
    })
    .to_string();
    conn.execute(
        "INSERT INTO events (at_ms, event, payload) VALUES (?1, ?2, ?3)",
        rusqlite::params![now_ms, EVENT_RECOVERY_GATE, payload],
    )?;
    Ok(())
}

/// Đọc hàng `RECOVERY_GATE` MỚI NHẤT. `Ok(None)` = chưa từng ghi (vòng chạy chưa phục hồi lần nào) HOẶC
/// hàng không đọc hiểu được (payload hỏng / `kind` lạ) — cả hai đều KHÔNG suy ra "sạch".
pub fn load_recovery_gate(conn: &Connection) -> rusqlite::Result<Option<RecoveryGate>> {
    let row = conn
        .query_row(
            "SELECT at_ms, payload FROM events WHERE event = ?1 ORDER BY id DESC LIMIT 1",
            rusqlite::params![EVENT_RECOVERY_GATE],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, String>(1)?)),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(other),
        })?;
    let Some((at_ms, payload)) = row else {
        return Ok(None);
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&payload) else {
        return Ok(None);
    };
    let Some(kind) = value
        .get("kind")
        .and_then(serde_json::Value::as_str)
        .and_then(RecoveryKind::parse)
    else {
        return Ok(None);
    };
    let flag = |key: &str| {
        value
            .get(key)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false)
    };
    Ok(Some(RecoveryGate {
        kind,
        allow_entry: flag("allowEntry"),
        allow_exits: flag("allowExits"),
        block_code: value
            .get("blockCode")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string),
        reconcile_clean: flag("reconcileClean"),
        unknown: value
            .get("unknown")
            .and_then(serde_json::Value::as_array)
            .map(|rows| {
                rows.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_string)
                    .collect()
            })
            .unwrap_or_default(),
        at_ms,
    }))
}

/// Phục hồi khi khởi động (§88/§121-123).
pub fn recover_on_startup(p: &RecoveryPorts<'_>) -> rusqlite::Result<RecoveryResult> {
    let pending = list_pending_txs(p.conn)?;
    let mut actions: Vec<String> = Vec::new();
    if pending.is_empty() {
        return Ok(RecoveryResult {
            kind: RecoveryKind::Nothing,
            resolved: 0,
            unknown: Vec::new(),
            actions: vec!["RECONCILED: không có giao dịch chưa giải quyết".to_string()],
            plan: recovery_plan(RecoveryKind::Nothing),
            breaker: p.idle_breaker.clone(),
        });
    }

    let mut unknown: Vec<String> = Vec::new();
    let mut filled = 0usize;
    let mut reverted = 0usize;
    let mut breaker = p.idle_breaker.clone();

    for row in &pending {
        let receipt = p.reader.get_tx_receipt(&row.tx_hash);
        let rec = reconcile_receipt(receipt);
        match rec.action {
            ReconcileAction::UnknownTxState => {
                // Chưa thấy receipt: KHÔNG kết luận, KHÔNG phát lại.
                unknown.push(row.tx_hash.clone());
                db::update_tx_state(p.conn, &row.tx_hash, "UNKNOWN")?;
                actions.push(format!(
                    "UNKNOWN_TX_STATE: {} (không thấy receipt) -> dừng làn, chờ người kiểm tra",
                    row.tx_hash
                ));
                breaker = trip(
                    BreakerCode::UnknownTxState,
                    format!("tx {} không xác định được", row.tx_hash),
                    p.now_ms,
                );
            }
            ReconcileAction::MarkFilled => {
                filled += 1;
                db::update_tx_state(p.conn, &row.tx_hash, "FILLED")?;
                actions.push(format!(
                    "FILLED: {} -> đối soát số dư thật của ví",
                    row.tx_hash
                ));
            }
            ReconcileAction::MarkReverted => {
                reverted += 1;
                db::update_tx_state(p.conn, &row.tx_hash, "REVERTED")?;
                actions.push(format!(
                    "REVERTED: {} -> đóng cycle, không phát lại",
                    row.tx_hash
                ));
            }
        }
    }

    let kind = if !unknown.is_empty() {
        if filled + reverted > 0 {
            RecoveryKind::Mixed
        } else {
            RecoveryKind::UnknownTxState
        }
    } else if reverted > 0 && filled == 0 {
        RecoveryKind::Reverted
    } else {
        RecoveryKind::Filled
    };

    let plan = recovery_plan(kind);
    actions.push(format!(
        "THỨ TỰ PHỤC HỒI: {}",
        plan.iter()
            .enumerate()
            .map(|(i, s)| format!("{} {}", i + 1, s.as_str()))
            .collect::<Vec<_>>()
            .join(" -> ")
    ));

    let _ = p.wallet; // ví là nguồn sự thật (§130) — việc đối soát số dư là của tầng gọi; giữ trong ports cho khớp TS.
    Ok(RecoveryResult {
        kind,
        resolved: filled + reverted,
        unknown,
        actions,
        plan,
        breaker,
    })
}

// ───────────────────────────── V4 12-STATE ORDER FSM & RECOVERY ─────────────────────────────

/// 12-state Order FSM (R3 / §2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum OrderState {
    Created,
    Quoted,
    Approved,
    Signed,
    Broadcast,
    Confirming,
    Confirmed,
    Failed,
    Expired,
    Cancelled,
    Unknown,
    Reconciled,
}

impl OrderState {
    pub const ALL: [OrderState; 12] = [
        OrderState::Created,
        OrderState::Quoted,
        OrderState::Approved,
        OrderState::Signed,
        OrderState::Broadcast,
        OrderState::Confirming,
        OrderState::Confirmed,
        OrderState::Failed,
        OrderState::Expired,
        OrderState::Cancelled,
        OrderState::Unknown,
        OrderState::Reconciled,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            OrderState::Created => "CREATED",
            OrderState::Quoted => "QUOTED",
            OrderState::Approved => "APPROVED",
            OrderState::Signed => "SIGNED",
            OrderState::Broadcast => "BROADCAST",
            OrderState::Confirming => "CONFIRMING",
            OrderState::Confirmed => "CONFIRMED",
            OrderState::Failed => "FAILED",
            OrderState::Expired => "EXPIRED",
            OrderState::Cancelled => "CANCELLED",
            OrderState::Unknown => "UNKNOWN",
            OrderState::Reconciled => "RECONCILED",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim() {
            "CREATED" => Some(OrderState::Created),
            "QUOTED" => Some(OrderState::Quoted),
            "APPROVED" => Some(OrderState::Approved),
            "SIGNED" => Some(OrderState::Signed),
            "BROADCAST" => Some(OrderState::Broadcast),
            "CONFIRMING" => Some(OrderState::Confirming),
            "CONFIRMED" => Some(OrderState::Confirmed),
            "FAILED" => Some(OrderState::Failed),
            "EXPIRED" => Some(OrderState::Expired),
            "CANCELLED" => Some(OrderState::Cancelled),
            "UNKNOWN" => Some(OrderState::Unknown),
            "RECONCILED" => Some(OrderState::Reconciled),
            _ => None,
        }
    }

    /// True for the exact 7 states protected by `idx_orders_active_per_pair`.
    pub const fn is_active(self) -> bool {
        matches!(
            self,
            OrderState::Created
                | OrderState::Quoted
                | OrderState::Approved
                | OrderState::Signed
                | OrderState::Broadcast
                | OrderState::Confirming
                | OrderState::Unknown
        )
    }

    /// True when no further state transitions are permitted.
    pub const fn is_terminal(self) -> bool {
        matches!(
            self,
            OrderState::Failed
                | OrderState::Expired
                | OrderState::Cancelled
                | OrderState::Reconciled
        )
    }

    /// True when startup recovery must inspect chain state before allowing new entries.
    pub const fn requires_startup_recovery(self) -> bool {
        matches!(
            self,
            OrderState::Signed
                | OrderState::Broadcast
                | OrderState::Confirming
                | OrderState::Unknown
        )
    }

    /// Validates whether `self -> next` is a legal FSM edge.
    pub const fn can_transition_to(self, next: OrderState) -> bool {
        matches!(
            (self, next),
            (
                OrderState::Created,
                OrderState::Quoted | OrderState::Cancelled | OrderState::Failed
            ) | (
                OrderState::Quoted,
                OrderState::Approved | OrderState::Cancelled | OrderState::Expired | OrderState::Failed
            ) | (
                OrderState::Approved,
                OrderState::Signed | OrderState::Cancelled | OrderState::Expired | OrderState::Failed
            ) | (
                OrderState::Signed,
                OrderState::Broadcast
                    | OrderState::Confirming
                    | OrderState::Confirmed
                    | OrderState::Unknown
                    | OrderState::Expired
                    | OrderState::Cancelled
                    | OrderState::Failed
            ) | (
                OrderState::Broadcast,
                OrderState::Confirming
                    | OrderState::Confirmed
                    | OrderState::Failed
                    | OrderState::Expired
                    | OrderState::Unknown
            ) | (
                OrderState::Confirming,
                OrderState::Confirmed | OrderState::Failed | OrderState::Expired | OrderState::Unknown
            ) | (
                OrderState::Unknown,
                OrderState::Confirming
                    | OrderState::Confirmed
                    | OrderState::Failed
                    | OrderState::Expired
                    | OrderState::Reconciled
            ) | (OrderState::Confirmed, OrderState::Reconciled)
        )
    }
}

#[derive(Debug, thiserror::Error)]
pub enum OrderFsmError {
    #[error("order not found: {0}")]
    NotFound(String),
    #[error("unknown stored order status: {0}")]
    UnknownStoredStatus(String),
    #[error("illegal order state transition: {from:?} -> {to:?}")]
    InvalidTransition { from: OrderState, to: OrderState },
    #[error("concurrent order modification on {id}")]
    ConcurrentModification { id: String },
    #[error("sqlite storage error: {0}")]
    Storage(#[from] rusqlite::Error),
}

/// Validates FSM transition and applies optimistic CAS update in SQLite.
pub fn transition_order(
    conn: &Connection,
    order_id: &str,
    to: OrderState,
    patch: &db::OrderPatch,
    now_ms: i64,
) -> Result<OrderState, OrderFsmError> {
    let row = db::get_order(conn, order_id)?
        .ok_or_else(|| OrderFsmError::NotFound(order_id.to_string()))?;
    let from = OrderState::parse(&row.status)
        .ok_or_else(|| OrderFsmError::UnknownStoredStatus(row.status.clone()))?;
    if !from.can_transition_to(to) {
        return Err(OrderFsmError::InvalidTransition { from, to });
    }
    let updated = db::update_order_status_cas(
        conn,
        order_id,
        from.as_str(),
        to.as_str(),
        patch,
        now_ms,
    )?;
    if !updated {
        return Err(OrderFsmError::ConcurrentModification {
            id: order_id.to_string(),
        });
    }
    Ok(to)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderChainStatus {
    Confirmed {
        amount_out: Option<String>,
        tx_hash: Option<String>,
    },
    Reverted {
        error_code: Option<String>,
        error_message: Option<String>,
    },
    Expired {
        reason: String,
    },
    StillPending,
    Unknown {
        reason: String,
    },
}

pub trait OrderChainReader {
    fn inspect_order(&self, order: &db::OrderRow) -> OrderChainStatus;

    /// Đồng bộ `pair_states` từ on-chain cho một order đã `Confirmed` trong startup recovery.
    /// Trả `Err` (mặc định fail-closed) nghĩa là CHƯA đối soát xong ⇒ order giữ `Confirmed`
    /// và `entry_allowed` bị chặn cho tới khi đồng bộ thành công.
    fn reconcile_confirmed_order(
        &self,
        _conn: &Connection,
        order: &db::OrderRow,
        _now_ms: i64,
    ) -> Result<(), String> {
        Err(format!(
            "CONFIRMED_ORDER_RECONCILE_UNSUPPORTED: {}",
            order.id
        ))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderRecoveryItem {
    pub order_id: String,
    pub client_order_id: String,
    pub network: String,
    pub pair: String,
    pub from: OrderState,
    pub to: OrderState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderRecoveryReport {
    pub checked: usize,
    pub resolved: usize,
    pub transitions: Vec<OrderRecoveryItem>,
    pub unresolved_order_ids: Vec<String>,
    pub breaker: BreakerState,
    pub entry_allowed: bool,
}

fn list_confirmed_orders(conn: &Connection) -> rusqlite::Result<Vec<db::OrderRow>> {
    let mut stmt = conn.prepare(
        "SELECT id FROM orders WHERE status = 'CONFIRMED' ORDER BY created_ms ASC, rowid ASC",
    )?;
    let ids: Vec<String> = stmt
        .query_map([], |row| row.get::<_, String>(0))?
        .filter_map(Result::ok)
        .collect();
    let mut out = Vec::with_capacity(ids.len());
    for id in ids {
        if let Some(row) = db::get_order(conn, &id)? {
            out.push(row);
        }
    }
    Ok(out)
}

/// Reconciles `SIGNED`, `BROADCAST`, `CONFIRMING`, `UNKNOWN` (and any leftover `CONFIRMED` not yet
/// reconciled) orders on startup. Never blind-retries; trips `BreakerCode::UnknownTxState` on
/// uncertain outcomes. A `Confirmed` order only becomes `Reconciled` (and stops blocking entries)
/// after `OrderChainReader::reconcile_confirmed_order` succeeds in syncing `pair_states` from chain.
pub fn recover_orders_on_startup(
    conn: &Connection,
    reader: &dyn OrderChainReader,
    now_ms: i64,
    idle_breaker: BreakerState,
) -> Result<OrderRecoveryReport, OrderFsmError> {
    let mut orders = db::list_recoverable_orders(conn)?;
    orders.extend(list_confirmed_orders(conn)?);
    let mut transitions = Vec::new();
    let mut unresolved_order_ids = Vec::new();
    let mut resolved = 0usize;
    let mut breaker = idle_breaker;

    for order in &orders {
        let from = OrderState::parse(&order.status)
            .ok_or_else(|| OrderFsmError::UnknownStoredStatus(order.status.clone()))?;
        if from == OrderState::Confirmed {
            // Order đã Confirmed từ lần chạy trước nhưng chưa đối soát xong pair_states.
            match reader.reconcile_confirmed_order(conn, order, now_ms) {
                Ok(()) => {
                    transition_order(
                        conn,
                        &order.id,
                        OrderState::Reconciled,
                        &db::OrderPatch::default(),
                        now_ms,
                    )?;
                    transitions.push(OrderRecoveryItem {
                        order_id: order.id.clone(),
                        client_order_id: order.client_order_id.clone(),
                        network: order.network.clone(),
                        pair: order.pair.clone(),
                        from: OrderState::Confirmed,
                        to: OrderState::Reconciled,
                    });
                    resolved += 1;
                }
                Err(_) => unresolved_order_ids.push(order.id.clone()),
            }
            continue;
        }
        let outcome = reader.inspect_order(order);
        match outcome {
            OrderChainStatus::Confirmed { amount_out, tx_hash } => {
                let target = OrderState::Confirmed;
                if from != target {
                    let patch = db::OrderPatch {
                        amount_out,
                        tx_hash,
                        clear_error: true,
                        ..Default::default()
                    };
                    transition_order(conn, &order.id, target, &patch, now_ms)?;
                    transitions.push(OrderRecoveryItem {
                        order_id: order.id.clone(),
                        client_order_id: order.client_order_id.clone(),
                        network: order.network.clone(),
                        pair: order.pair.clone(),
                        from,
                        to: target,
                    });
                }
                let confirmed = db::get_order(conn, &order.id)?.unwrap_or_else(|| order.clone());
                match reader.reconcile_confirmed_order(conn, &confirmed, now_ms) {
                    Ok(()) => {
                        transition_order(
                            conn,
                            &order.id,
                            OrderState::Reconciled,
                            &db::OrderPatch::default(),
                            now_ms,
                        )?;
                        transitions.push(OrderRecoveryItem {
                            order_id: order.id.clone(),
                            client_order_id: order.client_order_id.clone(),
                            network: order.network.clone(),
                            pair: order.pair.clone(),
                            from: OrderState::Confirmed,
                            to: OrderState::Reconciled,
                        });
                        resolved += 1;
                    }
                    Err(_) => unresolved_order_ids.push(order.id.clone()),
                }
            }
            OrderChainStatus::Reverted {
                error_code,
                error_message,
            } => {
                let target = OrderState::Failed;
                let patch = db::OrderPatch {
                    error_code: Some(error_code.unwrap_or_else(|| "TX_REVERTED".to_string())),
                    error_message: Some(
                        error_message
                            .unwrap_or_else(|| "transaction reverted on-chain".to_string()),
                    ),
                    ..Default::default()
                };
                transition_order(conn, &order.id, target, &patch, now_ms)?;
                transitions.push(OrderRecoveryItem {
                    order_id: order.id.clone(),
                    client_order_id: order.client_order_id.clone(),
                    network: order.network.clone(),
                    pair: order.pair.clone(),
                    from,
                    to: target,
                });
                resolved += 1;
            }
            OrderChainStatus::Expired { reason } => {
                let target = OrderState::Expired;
                let patch = db::OrderPatch {
                    error_code: Some("TX_EXPIRED".to_string()),
                    error_message: Some(reason),
                    ..Default::default()
                };
                transition_order(conn, &order.id, target, &patch, now_ms)?;
                transitions.push(OrderRecoveryItem {
                    order_id: order.id.clone(),
                    client_order_id: order.client_order_id.clone(),
                    network: order.network.clone(),
                    pair: order.pair.clone(),
                    from,
                    to: target,
                });
                resolved += 1;
            }
            OrderChainStatus::StillPending => {
                let target = OrderState::Confirming;
                if from != target {
                    let patch = db::OrderPatch {
                        clear_error: from == OrderState::Unknown,
                        ..Default::default()
                    };
                    transition_order(conn, &order.id, target, &patch, now_ms)?;
                    transitions.push(OrderRecoveryItem {
                        order_id: order.id.clone(),
                        client_order_id: order.client_order_id.clone(),
                        network: order.network.clone(),
                        pair: order.pair.clone(),
                        from,
                        to: target,
                    });
                }
                unresolved_order_ids.push(order.id.clone());
            }
            OrderChainStatus::Unknown { reason } => {
                let target = OrderState::Unknown;
                if from != target {
                    let patch = db::OrderPatch {
                        error_code: Some("UNKNOWN_TX_STATE".to_string()),
                        error_message: Some(reason.clone()),
                        ..Default::default()
                    };
                    transition_order(conn, &order.id, target, &patch, now_ms)?;
                    transitions.push(OrderRecoveryItem {
                        order_id: order.id.clone(),
                        client_order_id: order.client_order_id.clone(),
                        network: order.network.clone(),
                        pair: order.pair.clone(),
                        from,
                        to: target,
                    });
                }
                unresolved_order_ids.push(order.id.clone());
                breaker = trip(
                    BreakerCode::UnknownTxState,
                    format!("order {} ({}) unknown: {reason}", order.id, order.pair),
                    now_ms,
                );
            }
        }
    }

    let entry_allowed = unresolved_order_ids.is_empty() && !breaker.active;
    Ok(OrderRecoveryReport {
        checked: orders.len(),
        resolved,
        transitions,
        unresolved_order_ids,
        breaker,
        entry_allowed,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::breaker::BREAKER_IDLE;
    use std::collections::BTreeMap;

    const NOW: i64 = 1_760_000_000_000;
    const WALLET: &str = "0x1111111111111111111111111111111111111111";

    /// Mock reader (mirror `MockChainReader` của bộ TS): chỉ có biên lai được khai.
    struct MockReader {
        receipts: BTreeMap<String, TxReceipt>,
    }
    impl MockReader {
        fn new() -> Self {
            MockReader {
                receipts: BTreeMap::new(),
            }
        }
        fn with(entries: &[(&str, TxReceipt)]) -> Self {
            MockReader {
                receipts: entries
                    .iter()
                    .map(|(h, r)| ((*h).to_string(), *r))
                    .collect(),
            }
        }
    }
    impl ReceiptReader for MockReader {
        fn get_tx_receipt(&self, tx_hash: &str) -> TxReceipt {
            self.receipts
                .get(tx_hash)
                .copied()
                .unwrap_or(TxReceipt::default())
        }
    }

    fn db() -> Connection {
        let conn = db::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        conn
    }

    fn receipt_found(status: TxStatus) -> TxReceipt {
        TxReceipt {
            found: true,
            status: Some(status),
            block_number: Some(123),
            gas_used: Some(94_169),
            effective_gas_price: Some(20_000_000),
        }
    }

    fn ports<'a>(conn: &'a Connection, reader: &'a dyn ReceiptReader) -> RecoveryPorts<'a> {
        RecoveryPorts {
            conn,
            reader,
            wallet: WALLET,
            now_ms: NOW,
            idle_breaker: BREAKER_IDLE,
        }
    }

    #[test]
    fn khong_co_gi_chua_giai_quyet_thi_nothing() {
        let conn = db();
        let reader = MockReader::new();
        let r = recover_on_startup(&ports(&conn, &reader)).unwrap();
        assert_eq!(r.kind, RecoveryKind::Nothing);
        assert!(!r.breaker.active);
        assert_eq!(
            r.plan,
            vec![
                RecoveryStep::Protect,
                RecoveryStep::Reconcile,
                RecoveryStep::ProtectiveExit,
                RecoveryStep::AllowEntry
            ]
        );
    }

    #[test]
    fn tx_thanh_cong_thi_filled_khong_keo_breaker() {
        let conn = db();
        db::record_tx(&conn, "0xaaa", Some("i1"), Some(5), "PENDING", NOW - 1000).unwrap();
        let reader = MockReader::with(&[("0xaaa", receipt_found(TxStatus::Success))]);
        let r = recover_on_startup(&ports(&conn, &reader)).unwrap();
        assert_eq!(r.kind, RecoveryKind::Filled);
        assert_eq!(r.resolved, 1);
        assert!(!r.breaker.active);
        assert!(list_pending_txs(&conn).unwrap().is_empty());
    }

    #[test]
    fn tx_that_bai_thi_reverted_dong_cycle_khong_phat_lai() {
        let conn = db();
        db::record_tx(&conn, "0xbbb", Some("i2"), Some(6), "PENDING", NOW - 1000).unwrap();
        let reader = MockReader::with(&[("0xbbb", receipt_found(TxStatus::Reverted))]);
        let r = recover_on_startup(&ports(&conn, &reader)).unwrap();
        assert_eq!(r.kind, RecoveryKind::Reverted);
        assert!(r.actions.join(" ").contains("không phát lại"));
    }

    #[test]
    fn khong_xac_dinh_duoc_thi_unknown_va_breaker_integrity() {
        let conn = db();
        db::record_tx(&conn, "0xccc", Some("i3"), Some(7), "PENDING", NOW - 1000).unwrap();
        let reader = MockReader::new(); // không có receipt
        let r = recover_on_startup(&ports(&conn, &reader)).unwrap();
        assert_eq!(r.kind, RecoveryKind::UnknownTxState);
        assert_eq!(r.unknown, vec!["0xccc".to_string()]);
        assert!(r.breaker.active);
        assert_eq!(r.breaker.code, Some(BreakerCode::UnknownTxState));
        assert_eq!(r.breaker.cls, Some(crate::breaker::BreakerClass::Integrity));
        assert!(r.actions.join(" ").contains("dừng làn"));
        // C12.1 — giữ AN TOÀN: chưa biết trạng thái tx ⇒ CẤM vào lệnh mới + kế hoạch DỪNG ở 2 bước đầu.
        assert!(!entry_allowed_after_recovery(r.kind));
        assert_eq!(
            r.plan,
            vec![RecoveryStep::Protect, RecoveryStep::Reconcile],
            "UNKNOWN_TX_STATE ⇒ CẤM vào lệnh mới (C12.1)"
        );
    }

    #[test]
    fn nhieu_tx_vua_filled_vua_unknown_thi_mixed_va_van_keo_breaker() {
        let conn = db();
        db::record_tx(&conn, "0xddd", Some("i4"), Some(8), "PENDING", NOW - 2000).unwrap();
        db::record_tx(&conn, "0xeee", Some("i5"), Some(9), "PENDING", NOW - 1000).unwrap();
        let reader = MockReader::with(&[("0xddd", receipt_found(TxStatus::Success))]);
        let r = recover_on_startup(&ports(&conn, &reader)).unwrap();
        assert_eq!(r.kind, RecoveryKind::Mixed);
        assert_eq!(r.resolved, 1);
        assert_eq!(r.unknown, vec!["0xeee".to_string()]);
        assert!(r.breaker.active);
        assert!(!entry_allowed_after_recovery(r.kind));
    }

    #[test]
    fn thu_tu_phuc_hoi_la_du_lieu_co_kieu_dung_4_buoc() {
        let conn = db();
        db::record_tx(&conn, "0xfff", Some("i6"), Some(10), "PENDING", NOW - 1000).unwrap();
        let reader = MockReader::with(&[("0xfff", receipt_found(TxStatus::Success))]);
        let r = recover_on_startup(&ports(&conn, &reader)).unwrap();
        assert_eq!(
            r.plan,
            vec![
                RecoveryStep::Protect,
                RecoveryStep::Reconcile,
                RecoveryStep::ProtectiveExit,
                RecoveryStep::AllowEntry
            ]
        );
        assert!(entry_allowed_after_recovery(r.kind));
        assert!(r.actions.join(" ").contains(
            "THỨ TỰ PHỤC HỒI: 1 PROTECT -> 2 RECONCILE -> 3 PROTECTIVE_EXIT -> 4 ALLOW_ENTRY"
        ));
    }

    #[test]
    fn receipt_thieu_status_khong_duoc_ket_luan_la_that_bai() {
        // `found = true` nhưng THIẾU status ⇒ CHƯA BIẾT (không phải "đã revert") — §123.
        let conn = db();
        db::record_tx(&conn, "0x999", Some("i8"), Some(12), "PENDING", NOW - 1000).unwrap();
        let reader = MockReader::with(&[(
            "0x999",
            TxReceipt {
                found: true,
                status: None,
                block_number: Some(9),
                gas_used: None,
                effective_gas_price: None,
            },
        )]);
        let r = recover_on_startup(&ports(&conn, &reader)).unwrap();
        assert_eq!(r.kind, RecoveryKind::UnknownTxState);
        assert!(r.breaker.active);
    }

    #[test]
    fn phan_loai_bien_lai_dung_ba_nhanh() {
        assert_eq!(
            reconcile_receipt(TxReceipt::default()).action,
            ReconcileAction::UnknownTxState
        );
        assert_eq!(
            reconcile_receipt(receipt_found(TxStatus::Success)).action,
            ReconcileAction::MarkFilled
        );
        assert_eq!(
            reconcile_receipt(receipt_found(TxStatus::Reverted)).action,
            ReconcileAction::MarkReverted
        );
        assert!(!reconcile_receipt(TxReceipt::default()).resolved);
    }

    // ───────── TIÊU THỤ kế hoạch phục hồi (RecoveryCompliance) + BỀN HOÁ cổng phục hồi ─────────

    /// `recovery_compliance` phải nói ĐÚNG như oracle `paperRunner.ts:238-248`: UNKNOWN/MIXED ⇒ cấm CẢ
    /// vào lẫn thoát (mã `UNKNOWN_TX_STATE`); NOTHING/FILLED/REVERTED ⇒ mở cả hai.
    #[test]
    fn compliance_dung_luat_oracle_cho_moi_kind() {
        for (kind, allow) in [
            (RecoveryKind::Nothing, true),
            (RecoveryKind::Filled, true),
            (RecoveryKind::Reverted, true),
            (RecoveryKind::UnknownTxState, false),
            (RecoveryKind::Mixed, false),
        ] {
            let result = RecoveryResult {
                kind,
                resolved: 0,
                unknown: Vec::new(),
                actions: Vec::new(),
                plan: recovery_plan(kind),
                breaker: BREAKER_IDLE,
            };
            let c = recovery_compliance(&result);
            assert_eq!(c.allow_entry, allow, "{}: allow_entry", kind.as_str());
            assert_eq!(c.allow_exits, allow, "{}: allow_exits", kind.as_str());
            assert_eq!(
                c.block_code.is_none(),
                allow,
                "{}: mã chặn phải có/không khớp quyền",
                kind.as_str()
            );
            if !allow {
                assert_eq!(c.block_code, Some("UNKNOWN_TX_STATE"));
                assert_eq!(
                    c.block_code_for(crate::gates::IntentType::Entry),
                    Some("UNKNOWN_TX_STATE"),
                    "ENTRY phải bị chặn"
                );
                assert_eq!(
                    c.block_code_for(crate::gates::IntentType::ProtectiveExit),
                    Some("UNKNOWN_TX_STATE"),
                    "PROTECTIVE_EXIT cũng bị chặn (§123/C12.1)"
                );
            } else {
                for t in [
                    crate::gates::IntentType::Entry,
                    crate::gates::IntentType::TargetExit,
                    crate::gates::IntentType::TrailExit,
                    crate::gates::IntentType::ProtectiveExit,
                ] {
                    assert_eq!(
                        c.block_code_for(t),
                        None,
                        "{}: {}",
                        kind.as_str(),
                        t.as_str()
                    );
                }
            }
        }
    }

    /// §88 đòi HAI VẾ cho entry: tx đã rõ kết quả **và** đối soát sạch. Chỉ một vế ⇒ vẫn ĐÓNG.
    #[test]
    fn entry_chi_mo_khi_tx_ro_ket_qua_va_doi_soat_sach() {
        let clean_kind = recovery_compliance(&RecoveryResult {
            kind: RecoveryKind::Filled,
            resolved: 1,
            unknown: Vec::new(),
            actions: Vec::new(),
            plan: recovery_plan(RecoveryKind::Filled),
            breaker: BREAKER_IDLE,
        });
        assert!(clean_kind.entry_allowed_with(true));
        assert!(
            !clean_kind.entry_allowed_with(false),
            "tx đã rõ nhưng còn hàng `txs` chưa đối soát ⇒ CHƯA được vào lệnh mới"
        );
        let unknown_kind = recovery_compliance(&RecoveryResult {
            kind: RecoveryKind::UnknownTxState,
            resolved: 0,
            unknown: vec!["0xaaa".to_string()],
            actions: Vec::new(),
            plan: recovery_plan(RecoveryKind::UnknownTxState),
            breaker: BREAKER_IDLE,
        });
        assert!(
            !unknown_kind.entry_allowed_with(true),
            "chưa rõ kết quả tx ⇒ đối soát sạch cũng KHÔNG mở được cổng"
        );
    }

    /// Cổng phục hồi BỀN qua "restart": ghi bằng tiến trình #1, đọc lại bằng tiến trình #2 trên CÙNG file
    /// SQLite (mở lại kết nối). Đảo `persist_recovery_gate` thành no-op ⇒ test này ĐỎ.
    #[test]
    fn cong_phuc_hoi_ben_qua_restart_va_hang_moi_nhat_thang() {
        let dir = std::env::temp_dir().join(format!("argx-recovery-gate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("gate.sqlite");
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }

        // ── tiến trình #1: phát hiện UNKNOWN_TX_STATE ⇒ ghi cổng ĐÓNG ──
        {
            let conn = db::open_file(&path).unwrap();
            db::migrate(&conn).unwrap();
            db::record_tx(&conn, "0xaaa", Some("i1"), Some(5), "PENDING", NOW - 1000).unwrap();
            let reader = MockReader::new(); // không có biên lai ⇒ UNKNOWN
            let result = recover_on_startup(&ports(&conn, &reader)).unwrap();
            let compliance = recovery_compliance(&result);
            assert!(!compliance.allow_entry);
            persist_recovery_gate(
                &conn,
                NOW,
                &compliance,
                list_pending_txs(&conn).unwrap().is_empty(),
                &result.unknown,
            )
            .unwrap();

            // ghi lần hai (chu kỳ sau, vẫn UNKNOWN) ⇒ hàng MỚI NHẤT vẫn phải là hàng đóng cổng.
            persist_recovery_gate(
                &conn,
                NOW + 60_000,
                &compliance,
                list_pending_txs(&conn).unwrap().is_empty(),
                &result.unknown,
            )
            .unwrap();
        } // kết nối #1 đóng ở đây ⇒ mô phỏng tiến trình chết (không có Drop nào dọn trạng thái đã ghi)

        // ── tiến trình #2: đọc lại TRƯỚC khi phục hồi ⇒ cổng vẫn ĐÓNG (không cần suy lại từ trí nhớ) ──
        let conn2 = db::open_file(&path).unwrap();
        let gate = load_recovery_gate(&conn2)
            .unwrap()
            .expect("phải đọc được cổng");
        assert_eq!(gate.kind, RecoveryKind::UnknownTxState);
        assert!(!gate.entry_allowed());
        assert_eq!(gate.unknown, vec!["0xaaa".to_string()]);
        assert_eq!(gate.at_ms, NOW + 60_000, "hàng MỚI NHẤT quyết định");
        assert_eq!(
            gate.block_code_for(crate::gates::IntentType::Entry),
            Some("UNKNOWN_TX_STATE".to_string())
        );

        // ── người vận hành đối chiếu chain: tx THÀNH CÔNG ⇒ phục hồi SẠCH ⇒ ghi cổng MỞ ──
        let reader = MockReader::with(&[("0xaaa", receipt_found(TxStatus::Success))]);
        let clean = recover_on_startup(&ports(&conn2, &reader)).unwrap();
        let compliance = recovery_compliance(&clean);
        assert_eq!(compliance.kind, RecoveryKind::Filled);
        persist_recovery_gate(
            &conn2,
            NOW + 120_000,
            &compliance,
            list_pending_txs(&conn2).unwrap().is_empty(),
            &clean.unknown,
        )
        .unwrap();
        let opened = load_recovery_gate(&conn2).unwrap().unwrap();
        assert!(opened.entry_allowed(), "sạch ⇒ cổng MỞ LẠI");
        assert_eq!(opened.at_ms, NOW + 120_000);
        assert_eq!(opened.block_code_for(crate::gates::IntentType::Entry), None);

        drop(conn2);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        let _ = std::fs::remove_dir(&dir);
    }

    /// Hàng cổng KHÔNG đọc hiểu được (`kind` lạ / JSON hỏng) ⇒ `None`, **KHÔNG** suy ra "sạch".
    #[test]
    fn hang_cong_hong_thi_none_chu_khong_mac_dinh_sach() {
        let conn = db();
        conn.execute(
            "INSERT INTO events (at_ms, event, payload) VALUES (?1, ?2, ?3)",
            rusqlite::params![NOW, EVENT_RECOVERY_GATE, "{\"kind\":\"khong-co-loai-nay\"}"],
        )
        .unwrap();
        assert_eq!(load_recovery_gate(&conn).unwrap(), None);

        conn.execute(
            "INSERT INTO events (at_ms, event, payload) VALUES (?1, ?2, ?3)",
            rusqlite::params![NOW + 1, EVENT_RECOVERY_GATE, "khong-phai-json"],
        )
        .unwrap();
        assert_eq!(load_recovery_gate(&conn).unwrap(), None);

        // Chưa từng ghi ⇒ cũng `None` (không có gì để đọc, KHÔNG phải "đã sạch").
        let fresh = db();
        assert_eq!(load_recovery_gate(&fresh).unwrap(), None);
    }

    #[test]
    fn order_state_fsm_transition_matrix() {
        let mut active_count = 0usize;
        for state in OrderState::ALL {
            assert_eq!(OrderState::parse(state.as_str()), Some(state));
            if state.is_active() {
                active_count += 1;
            }
            // Self-transitions must never be legal.
            assert!(!state.can_transition_to(state), "self transition {state:?}");
            // Terminal states reject every outgoing edge.
            if state.is_terminal() {
                for next in OrderState::ALL {
                    assert!(
                        !state.can_transition_to(next),
                        "terminal state {state:?} must reject transition to {next:?}"
                    );
                }
            }
        }
        assert_eq!(active_count, 7);
        assert!(OrderState::Created.can_transition_to(OrderState::Quoted));
        assert!(!OrderState::Created.can_transition_to(OrderState::Broadcast));
        assert!(OrderState::Signed.can_transition_to(OrderState::Expired));
        assert!(OrderState::Signed.can_transition_to(OrderState::Confirmed));
        assert!(OrderState::Unknown.can_transition_to(OrderState::Confirming));
        assert!(OrderState::Confirmed.can_transition_to(OrderState::Reconciled));
    }

    struct MockOrderChainReader {
        outcomes: BTreeMap<String, OrderChainStatus>,
    }

    impl OrderChainReader for MockOrderChainReader {
        fn inspect_order(&self, order: &db::OrderRow) -> OrderChainStatus {
            self.outcomes
                .get(&order.id)
                .cloned()
                .unwrap_or(OrderChainStatus::Unknown {
                    reason: "missing mock entry".to_string(),
                })
        }
    }

    fn insert_test_order(
        conn: &Connection,
        id: &str,
        network: &str,
        pair: &str,
        status: &str,
        created_ms: i64,
    ) {
        db::insert_order(
            conn,
            &db::OrderRow {
                id: id.to_string(),
                client_order_id: format!("cid-{id}"),
                network: network.to_string(),
                pair: pair.to_string(),
                side: "BUY".to_string(),
                status: status.to_string(),
                amount_in: "1000".to_string(),
                min_amount_out: "900".to_string(),
                amount_out: None,
                tx_hash: Some(format!("tx-{id}")),
                fee_tier: None,
                nonce: None,
                last_valid_block_height: Some(120),
                error_code: None,
                error_message: None,
                created_ms,
                updated_ms: created_ms,
            },
        )
        .unwrap();
    }

    #[test]
    fn recover_orders_on_startup_handles_signed_broadcast_confirming_unknown() {
        let conn = db();
        insert_test_order(&conn, "ord-signed-exp", "solana", "SOL-USDT", "SIGNED", 10);
        insert_test_order(&conn, "ord-bcast-ok", "arbitrum", "ETH-USDT", "BROADCAST", 20);
        insert_test_order(&conn, "ord-conf-pend", "arbitrum", "BTC-USDT", "CONFIRMING", 30);
        insert_test_order(&conn, "ord-unk-rev", "solana", "USDC-USDT", "UNKNOWN", 40);

        let mut outcomes = BTreeMap::new();
        outcomes.insert(
            "ord-signed-exp".to_string(),
            OrderChainStatus::Expired {
                reason: "blockheight exceeded".to_string(),
            },
        );
        outcomes.insert(
            "ord-bcast-ok".to_string(),
            OrderChainStatus::Confirmed {
                amount_out: Some("950".to_string()),
                tx_hash: None,
            },
        );
        outcomes.insert("ord-conf-pend".to_string(), OrderChainStatus::StillPending);
        outcomes.insert(
            "ord-unk-rev".to_string(),
            OrderChainStatus::Reverted {
                error_code: None,
                error_message: Some("onchain revert".to_string()),
            },
        );

        let reader = MockOrderChainReader { outcomes };
        let report = recover_orders_on_startup(&conn, &reader, NOW, BREAKER_IDLE).unwrap();
        assert_eq!(report.checked, 4);
        assert_eq!(report.resolved, 2);
        assert_eq!(
            report.unresolved_order_ids,
            vec![
                "ord-bcast-ok".to_string(),
                "ord-conf-pend".to_string()
            ],
            "order Confirmed chưa có sync on-chain ⇒ giữ CONFIRMED + chặn entry"
        );
        assert!(!report.breaker.active);
        assert!(!report.entry_allowed);

        assert_eq!(
            db::get_order(&conn, "ord-signed-exp").unwrap().unwrap().status,
            "EXPIRED"
        );
        let bcast = db::get_order(&conn, "ord-bcast-ok").unwrap().unwrap();
        assert_eq!(bcast.status, "CONFIRMED");
        assert_eq!(bcast.amount_out.as_deref(), Some("950"));
        assert_eq!(
            db::get_order(&conn, "ord-unk-rev").unwrap().unwrap().status,
            "FAILED"
        );

        // Now resolve UNKNOWN outcome on a fresh order and confirm breaker trips.
        insert_test_order(&conn, "ord-signed-unk", "solana", "SOL-USDT", "SIGNED", 50);
        let mut outcomes2 = BTreeMap::new();
        outcomes2.insert("ord-conf-pend".to_string(), OrderChainStatus::Confirmed {
            amount_out: Some("910".to_string()),
            tx_hash: None,
        });
        outcomes2.insert(
            "ord-signed-unk".to_string(),
            OrderChainStatus::Unknown {
                reason: "rpc unavailable".to_string(),
            },
        );
        let report2 = recover_orders_on_startup(
            &conn,
            &MockOrderChainReader { outcomes: outcomes2 },
            NOW + 1000,
            BREAKER_IDLE,
        )
        .unwrap();
        assert!(report2.breaker.active);
        assert_eq!(report2.breaker.code, Some(BreakerCode::UnknownTxState));
        assert!(!report2.entry_allowed);
        assert_eq!(
            db::get_order(&conn, "ord-signed-unk").unwrap().unwrap().status,
            "UNKNOWN"
        );
    }

    #[test]
    fn recover_orders_on_startup_handles_signed_to_confirmed_and_unknown_to_confirming_clearing_errors() {
        let conn = db();
        insert_test_order(&conn, "ord-signed-ok", "solana", "SOL-USDT", "SIGNED", 10);
        db::insert_order(
            &conn,
            &db::OrderRow {
                id: "ord-unk-pend".to_string(),
                client_order_id: "cid-unk-pend".to_string(),
                network: "arbitrum".to_string(),
                pair: "ETH-USDT".to_string(),
                side: "BUY".to_string(),
                status: "UNKNOWN".to_string(),
                amount_in: "1000".to_string(),
                min_amount_out: "900".to_string(),
                amount_out: None,
                tx_hash: Some("0xpend".to_string()),
                fee_tier: None,
                nonce: None,
                last_valid_block_height: None,
                error_code: Some("UNKNOWN_TX_STATE".to_string()),
                error_message: Some("prior rpc outage".to_string()),
                created_ms: 20,
                updated_ms: 20,
            },
        )
        .unwrap();
        db::insert_order(
            &conn,
            &db::OrderRow {
                id: "ord-unk-ok".to_string(),
                client_order_id: "cid-unk-ok".to_string(),
                network: "arbitrum".to_string(),
                pair: "BTC-USDT".to_string(),
                side: "BUY".to_string(),
                status: "UNKNOWN".to_string(),
                amount_in: "1000".to_string(),
                min_amount_out: "900".to_string(),
                amount_out: None,
                tx_hash: Some("0xok".to_string()),
                fee_tier: None,
                nonce: None,
                last_valid_block_height: None,
                error_code: Some("UNKNOWN_TX_STATE".to_string()),
                error_message: Some("prior rpc timeout".to_string()),
                created_ms: 30,
                updated_ms: 30,
            },
        )
        .unwrap();

        let mut outcomes = BTreeMap::new();
        outcomes.insert(
            "ord-signed-ok".to_string(),
            OrderChainStatus::Confirmed {
                amount_out: Some("995".to_string()),
                tx_hash: Some("sig-signed-ok".to_string()),
            },
        );
        outcomes.insert("ord-unk-pend".to_string(), OrderChainStatus::StillPending);
        outcomes.insert(
            "ord-unk-ok".to_string(),
            OrderChainStatus::Confirmed {
                amount_out: Some("980".to_string()),
                tx_hash: Some("0xok".to_string()),
            },
        );

        let report = recover_orders_on_startup(
            &conn,
            &MockOrderChainReader { outcomes },
            NOW + 2000,
            BREAKER_IDLE,
        )
        .unwrap();
        assert_eq!(report.checked, 3);
        assert_eq!(report.resolved, 0);
        assert_eq!(
            report.unresolved_order_ids,
            vec![
                "ord-signed-ok".to_string(),
                "ord-unk-pend".to_string(),
                "ord-unk-ok".to_string()
            ],
            "Confirmed chưa reconcile order_pair_state ⇒ vẫn CONFIRMED + unresolved"
        );
        assert!(!report.breaker.active);
        assert!(!report.entry_allowed);

        let signed_ok = db::get_order(&conn, "ord-signed-ok").unwrap().unwrap();
        assert_eq!(signed_ok.status, "CONFIRMED");
        assert_eq!(signed_ok.amount_out.as_deref(), Some("995"));
        assert_eq!(signed_ok.tx_hash.as_deref(), Some("sig-signed-ok"));

        let unk_pend = db::get_order(&conn, "ord-unk-pend").unwrap().unwrap();
        assert_eq!(unk_pend.status, "CONFIRMING");
        assert_eq!(unk_pend.error_code, None);
        assert_eq!(unk_pend.error_message, None);

        let unk_ok = db::get_order(&conn, "ord-unk-ok").unwrap().unwrap();
        assert_eq!(unk_ok.status, "CONFIRMED");
        assert_eq!(unk_ok.amount_out.as_deref(), Some("980"));
        assert_eq!(unk_ok.error_code, None);
        assert_eq!(unk_ok.error_message, None);

        // UNKNOWN -> Reverted with error_message: None must overwrite stale UNKNOWN_TX_STATE error_message.
        db::insert_order(
            &conn,
            &db::OrderRow {
                id: "ord-unk-rev-none".to_string(),
                client_order_id: "cid-unk-rev-none".to_string(),
                network: "solana".to_string(),
                pair: "SOL-USDT".to_string(),
                side: "BUY".to_string(),
                status: "UNKNOWN".to_string(),
                amount_in: "500".to_string(),
                min_amount_out: "450".to_string(),
                amount_out: None,
                tx_hash: Some("sig-unk-rev".to_string()),
                fee_tier: None,
                nonce: None,
                last_valid_block_height: None,
                error_code: Some("UNKNOWN_TX_STATE".to_string()),
                error_message: Some("stale rpc timeout message".to_string()),
                created_ms: 40,
                updated_ms: 40,
            },
        )
        .unwrap();
        let mut outcomes_rev = BTreeMap::new();
        outcomes_rev.insert(
            "ord-unk-rev-none".to_string(),
            OrderChainStatus::Reverted {
                error_code: None,
                error_message: None,
            },
        );
        let report_rev = recover_orders_on_startup(
            &conn,
            &MockOrderChainReader {
                outcomes: outcomes_rev,
            },
            NOW + 3000,
            BREAKER_IDLE,
        )
        .unwrap();
        assert_eq!(report_rev.resolved, 1);
        let unk_rev = db::get_order(&conn, "ord-unk-rev-none").unwrap().unwrap();
        assert_eq!(unk_rev.status, "FAILED");
        assert_eq!(unk_rev.error_code.as_deref(), Some("TX_REVERTED"));
        assert_eq!(
            unk_rev.error_message.as_deref(),
            Some("transaction reverted on-chain")
        );
    }

    #[test]
    fn confirmed_order_blocks_entry_until_pair_state_synced_then_becomes_reconciled() {
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

        struct SyncReader {
            outcomes: BTreeMap<String, OrderChainStatus>,
            sync_ok: AtomicBool,
            sync_calls: AtomicUsize,
        }
        impl OrderChainReader for SyncReader {
            fn inspect_order(&self, order: &db::OrderRow) -> OrderChainStatus {
                self.outcomes
                    .get(&order.id)
                    .cloned()
                    .unwrap_or(OrderChainStatus::Unknown {
                        reason: "missing mock entry".to_string(),
                    })
            }
            fn reconcile_confirmed_order(
                &self,
                _conn: &Connection,
                order: &db::OrderRow,
                _now_ms: i64,
            ) -> Result<(), String> {
                self.sync_calls.fetch_add(1, Ordering::SeqCst);
                assert_eq!(
                    order.status, "CONFIRMED",
                    "phải sync pair_states khi order đang CONFIRMED, trước khi chuyển RECONCILED"
                );
                if self.sync_ok.load(Ordering::SeqCst) {
                    Ok(())
                } else {
                    Err("pair_states sync pending".to_string())
                }
            }
        }

        let conn = db();
        insert_test_order(&conn, "ord-conf-sync", "solana", "SOL-USDT", "BROADCAST", 10);
        let mut outcomes = BTreeMap::new();
        outcomes.insert(
            "ord-conf-sync".to_string(),
            OrderChainStatus::Confirmed {
                amount_out: Some("3000000000".to_string()),
                tx_hash: Some("sig-conf".to_string()),
            },
        );
        let reader = SyncReader {
            outcomes,
            sync_ok: AtomicBool::new(false),
            sync_calls: AtomicUsize::new(0),
        };

        // Sync chưa xong ⇒ order vẫn CONFIRMED, entry_allowed = false (kể cả khi không còn order pending khác).
        let report = recover_orders_on_startup(&conn, &reader, NOW, BREAKER_IDLE).unwrap();
        assert_eq!(report.checked, 1);
        assert_eq!(report.resolved, 0);
        assert_eq!(report.unresolved_order_ids, vec!["ord-conf-sync".to_string()]);
        assert!(!report.entry_allowed, "chưa reconcile pair_states ⇒ cấm entry");
        assert_eq!(
            db::get_order(&conn, "ord-conf-sync").unwrap().unwrap().status,
            "CONFIRMED"
        );

        // Tick startup kế tiếp: order CONFIRMED cũ vẫn được thử lại (không bị bỏ rơi) và vẫn chặn entry.
        let report_retry = recover_orders_on_startup(&conn, &reader, NOW + 60_000, BREAKER_IDLE).unwrap();
        assert_eq!(report_retry.unresolved_order_ids, vec!["ord-conf-sync".to_string()]);
        assert!(!report_retry.entry_allowed);

        // Sync thành công ⇒ Confirmed -> Reconciled, entry_allowed mở.
        reader.sync_ok.store(true, Ordering::SeqCst);
        let report_ok = recover_orders_on_startup(&conn, &reader, NOW + 120_000, BREAKER_IDLE).unwrap();
        assert_eq!(report_ok.resolved, 1);
        assert!(report_ok.unresolved_order_ids.is_empty());
        assert!(report_ok.entry_allowed);
        assert!(report_ok.transitions.iter().any(|t| {
            t.order_id == "ord-conf-sync"
                && t.from == OrderState::Confirmed
                && t.to == OrderState::Reconciled
        }));
        let row = db::get_order(&conn, "ord-conf-sync").unwrap().unwrap();
        assert_eq!(row.status, "RECONCILED");
        assert_eq!(row.amount_out.as_deref(), Some("3000000000"));
        assert_eq!(row.tx_hash.as_deref(), Some("sig-conf"));
        assert_eq!(reader.sync_calls.load(Ordering::SeqCst), 3);

        // Đã RECONCILED ⇒ lần startup sau không còn order nào, entry_allowed = true.
        let report_clean = recover_orders_on_startup(&conn, &reader, NOW + 180_000, BREAKER_IDLE).unwrap();
        assert_eq!(report_clean.checked, 0);
        assert!(report_clean.entry_allowed);
    }
}
