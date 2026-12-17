//! **RUNNER PAPER** — vòng chạy MỘT chu kỳ ở MODE=PAPER, port từ `argx/src/runner/paperRunner.ts`
//! (oracle, chỉ đọc) + `argx/src/cli/paper.ts` (vòng lặp).
//!
//! Vì sao module này tồn tại: bản Rust ĐÃ có đủ mảnh (runner chu kỳ [`crate::cycle_runner`], cổng
//! [`crate::gates`], pipeline [`crate::pipeline`], phục hồi [`crate::recovery`]) nhưng **chưa có chỗ nào
//! ghép chúng thành một chu kỳ PAPER thật** — đúng nợ mà `build/p9/notes_faultinjection.md` §4.2 ghi:
//! `recovery_plan`/`entry_allowed_after_recovery` là hàm ĐÚNG mà **không ai tiêu thụ**. Đây là nơi tiêu thụ:
//!
//! 1. **Công tắc dừng (L12)** — kiểm TRƯỚC mỗi chu kỳ: đang dừng thì **không chu kỳ nào chạy** (đúng
//!    `paper.ts:954`), nên không ENTRY, không TARGET/TRAIL, không PROTECTIVE_EXIT.
//! 2. **Cổng phục hồi (§88)** — mỗi chu kỳ đối chiếu lại trạng thái tx (`recover_on_startup` + đọc bảng
//!    `txs`), ghi trạng thái ĐÃ BỀN vào SQLite, và **chặn intent** nếu cổng còn đóng; cổng bị chặn thì
//!    cổng thật (pipeline) **KHÔNG được gọi** (đúng `guardedGate` của `paperRunner.ts:660-678`).
//! 3. Cổng thật được TIÊM (`gate`) — đúng thiết kế oracle: PAPER không tự bịa quote/mô phỏng, và
//!    "cổng thật" là `Pipeline` với các cổng đã tiêm ở tầng gọi.
//!
//! **KHÔNG mạng · KHÔNG ký · KHÔNG phát**: mọi I/O đi qua cổng tiêm (`ReceiptReader`) và SQLite cục bộ;
//! bản thân module này không biết gì về RPC, khoá riêng hay HTTP. Ở PAPER, `Pipeline` tự SKIP bước 18-27
//! (mode guard §134) nên **0 lần ký, 0 lần phát** — bất biến đó được khoá bằng test (T5b/§4 notes).
//!
//! **GHI NHẬN lệch có chủ ý so với oracle (đã nêu ở `build/p9/notes_killrecovery.md` §3):** bản TS chạy
//! `startupRecovery` MỘT LẦN lúc khởi động rồi dùng lại kết quả đó cho MỌI chu kỳ (⇒ trong một lượt chạy,
//! cổng phục hồi không bao giờ mở lại dù chain đã rõ). Bản Rust đối chiếu LẠI mỗi chu kỳ ⇒ "phục hồi sạch"
//! mở lại cổng **ngay trong cùng tiến trình**, đúng yêu cầu của chủ dự án (§88: tx đã rõ kết quả +
//! reconcile sạch). Lớp bảo vệ THỨ HAI của oracle (`pendingTx` đọc từ DB) vẫn nguyên vẹn: cổng
//! `PENDING_TX_EXISTS` của pipeline chặn mọi loại intent khi còn hàng `txs` chưa giải quyết.

use rusqlite::Connection;

use crate::breaker::BREAKER_IDLE;
use crate::config::Mode;
use crate::cycle_runner::{run_cycle as decide_cycle, CycleDecision, CycleInputs, RunnerState};
use crate::kill_switch::{KillSwitch, CODE_KILL_SWITCH};
use crate::pipeline::{PipelineResult, TradeIntent};
use crate::recovery::{
    list_pending_txs, load_recovery_gate, persist_recovery_gate, recover_on_startup,
    recovery_compliance, ReceiptReader, RecoveryCompliance, RecoveryGate, RecoveryPorts,
};

/// Lỗi của runner — fail-LOUD, không có nhánh nào "đi tiếp cho xong".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaperRunnerError {
    /// §134: runner này CHỈ chạy ở MODE=PAPER (mirror `assertPaperMode` của oracle). LIVE/DRY_RUN đi
    /// đường khác — chạy nhầm ở đây là "chạy vòng PAPER trên tài khoản thật".
    NotPaperMode { mode: Mode },
    /// Lỗi đọc/ghi SQLite (`recover_on_startup`, `list_pending_txs`, ghi hàng cổng phục hồi).
    Storage(String),
    /// Ghi được hàng `RECOVERY_GATE` nhưng đọc lại KHÔNG thấy ⇒ trạng thái phục hồi không bền được.
    /// Đây là bất biến của module (cổng phải bền qua restart) nên phải DỪNG, không được chạy tiếp.
    RecoveryGateNotPersisted,
}

impl std::fmt::Display for PaperRunnerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PaperRunnerError::NotPaperMode { mode } => write!(
                f,
                "runner PAPER chỉ chạy MODE=PAPER (§134) — nhận MODE={}; LIVE/DRY_RUN đi đường khác",
                mode.as_str()
            ),
            PaperRunnerError::Storage(detail) => write!(f, "runner PAPER: lỗi SQLite: {detail}"),
            PaperRunnerError::RecoveryGateNotPersisted => write!(
                f,
                "trạng thái cổng phục hồi KHÔNG bền được (ghi hàng RECOVERY_GATE xong đọc lại không thấy)"
            ),
        }
    }
}

impl std::error::Error for PaperRunnerError {}

/// Kết luận của **cổng THẬT** cho một intent — mirror `GateVerdict` của `argx/src/executor/exitRetry.ts`.
/// (`ok = false` + `reason_code`) là cặp tối thiểu mà tầng runner cần để báo cáo §108.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentVerdict {
    pub ok: bool,
    /// Mã §108 khi từ chối (`None` khi cho qua).
    pub reason_code: Option<String>,
}

impl IntentVerdict {
    /// Chuyển kết luận của pipeline thành kết luận của cổng — giữ NGUYÊN mã §108 của pipeline,
    /// KHÔNG diễn giải lại (một mã, một nghĩa).
    pub fn from_pipeline(result: &PipelineResult) -> Self {
        IntentVerdict {
            ok: result.ok,
            reason_code: result.reason.as_ref().map(|reason| reason.code.clone()),
        }
    }
}

/// Kết quả MỘT chu kỳ PAPER — bản ghi audit: đọc được là hiểu vì sao chu kỳ dừng (§108).
#[derive(Debug, Clone, PartialEq)]
pub struct PaperCycleRun {
    pub cycle_id: String,
    /// Quyết định của runner chu kỳ; `None` khi chu kỳ **không chạy** vì công tắc dừng đang bật.
    pub decision: Option<CycleDecision>,
    /// Mã §108 / mã quyết định — LUÔN có (không nhánh im lặng).
    pub reason: String,
    /// `true` = dừng vì công tắc của người vận hành (L12).
    pub halted: bool,
    /// `true` = intent đã bị CỔNG PHỤC HỒI chặn (§88) nên cổng thật không được gọi.
    pub blocked_by_recovery: bool,
    /// Cổng thật (pipeline) có được gọi cho chu kỳ này không.
    pub gate_called: bool,
    /// Kết luận của cổng thật — `None` khi HOLD, khi bị chặn, hoặc khi công tắc dừng.
    pub gate_ok: Option<bool>,
    /// Trạng thái cổng phục hồi NGAY TRƯỚC khi xét chu kỳ này (audit: vì sao bị chặn).
    pub recovery: RecoveryGate,
}

impl PaperCycleRun {
    /// Có tồn tại ý định giao dịch trong chu kỳ này không (kể cả khi đã bị chặn).
    pub fn intent_type(&self) -> Option<crate::pipeline::IntentType> {
        self.decision
            .as_ref()
            .and_then(|decision| decision.intent_type)
    }
}

/// Trạng thái phục hồi đã chốt lại từ SQLite + cổng đã bền hoá tương ứng.
type RefreshOutcome = Result<(RecoveryCompliance, RecoveryGate), PaperRunnerError>;

/// Đọc lại thế giới rồi BỀN HOÁ trạng thái cổng phục hồi (§88). Hàm tự do để [`PaperRunner::start`]
/// dùng được trước khi đối tượng runner tồn tại.
fn refresh(conn: &Connection, reader: &dyn ReceiptReader, now_ms: i64) -> RefreshOutcome {
    let result = recover_on_startup(&RecoveryPorts {
        conn,
        reader,
        // Ví là nguồn sự thật (§130) nhưng phần ĐỐI SOÁT SỐ DƯ là việc của tầng gọi (như bản TS):
        // `recover_on_startup` chỉ cần biết có tx nào chưa giải quyết và biên lai của chúng.
        wallet: "",
        now_ms,
        idle_breaker: BREAKER_IDLE,
    })
    .map_err(|error| PaperRunnerError::Storage(format!("recover_on_startup: {error}")))?;

    let compliance = recovery_compliance(&result);
    // §88 vế (b): "reconcile sạch" = không còn hàng `txs` PENDING/BROADCAST/UNKNOWN.
    let reconcile_clean = list_pending_txs(conn)
        .map_err(|error| PaperRunnerError::Storage(format!("list_pending_txs: {error}")))?
        .is_empty();
    persist_recovery_gate(conn, now_ms, &compliance, reconcile_clean, &result.unknown)
        .map_err(|error| PaperRunnerError::Storage(format!("persist_recovery_gate: {error}")))?;

    // Đọc LẠI từ DB (không dùng bản trong bộ nhớ): nhờ vậy cổng mà runner tiêu thụ CHÍNH LÀ cổng mà
    // tiến trình sau/`/api/status` sẽ đọc — một nguồn sự thật, không có bản sao trong RAM.
    let gate = load_recovery_gate(conn)
        .map_err(|error| PaperRunnerError::Storage(format!("load_recovery_gate: {error}")))?
        .ok_or(PaperRunnerError::RecoveryGateNotPersisted)?;
    Ok((compliance, gate))
}

/// Runner PAPER: giữ kết nối SQLite (bền) + cổng đọc biên lai (tiêm) + công tắc dừng (§L12).
pub struct PaperRunner<'a> {
    conn: &'a Connection,
    reader: &'a dyn ReceiptReader,
    kill_switch: KillSwitch,
    recovery: RecoveryCompliance,
    gate: RecoveryGate,
    cycles_run: u32,
}

impl<'a> PaperRunner<'a> {
    /// Mở runner: kiểm MODE (§134) rồi chạy phục hồi khởi động + ghi cổng vào SQLite (§88).
    ///
    /// Phục hồi chạy TRƯỚC cả phép kiểm công tắc (đúng `paper.ts:910` — recovery rồi mới `halted()`):
    /// một lần mất điện phải được ĐỐI CHIẾU kể cả khi người vận hành đã dừng bot.
    pub fn start(
        conn: &'a Connection,
        reader: &'a dyn ReceiptReader,
        mode: Mode,
        kill_switch: KillSwitch,
        now_ms: i64,
    ) -> Result<Self, PaperRunnerError> {
        if mode != Mode::Paper {
            return Err(PaperRunnerError::NotPaperMode { mode });
        }
        let (recovery, gate) = refresh(conn, reader, now_ms)?;
        Ok(PaperRunner {
            conn,
            reader,
            kill_switch,
            recovery,
            gate,
            cycles_run: 0,
        })
    }

    /// Đối chiếu lại trạng thái phục hồi + ghi lại cổng (§88). Trả `&self` để tầng gọi đọc ngay được cổng.
    pub fn refresh_recovery(&mut self, now_ms: i64) -> Result<&RecoveryGate, PaperRunnerError> {
        let (recovery, gate) = refresh(self.conn, self.reader, now_ms)?;
        self.recovery = recovery;
        self.gate = gate;
        Ok(&self.gate)
    }

    /// Trạng thái cổng phục hồi HIỆN TẠI (đã bền hoá trong SQLite).
    pub fn recovery(&self) -> &RecoveryGate {
        &self.gate
    }

    /// Bản mô tả cổng phục hồi của lượt đối chiếu gần nhất (kèm `plan`/`actions` để log — §88).
    pub fn compliance(&self) -> &RecoveryCompliance {
        &self.recovery
    }

    /// **Cổng cho ENTRY mới** (§88: tx đã rõ kết quả **và** reconcile sạch).
    pub fn entry_allowed(&self) -> bool {
        self.gate.entry_allowed()
    }

    /// Công tắc dừng đang bật? (L12 — `KILL_SWITCH` của `.env` hoặc file `HALT` hiện diện.)
    pub fn halted(&self) -> bool {
        self.kill_switch.halted()
    }

    /// Nhãn công tắc cho log/`/api/status` (`KILL_SWITCH` | `HALT` | `IDLE`).
    pub fn halt_label(&self) -> &'static str {
        self.kill_switch.label()
    }

    /// Số chu kỳ đã đi qua runner này.
    pub fn cycles_run(&self) -> u32 {
        self.cycles_run
    }

    /// Chạy MỘT chu kỳ PAPER. Thứ tự (bám đúng `paperRunner.ts`):
    /// (a) công tắc dừng §L12 → (b) đối chiếu lại phục hồi §88 → (c) quyết định của runner chu kỳ
    /// → (d) cổng PHỤC HỒI → (e) cổng THẬT (tiêm). Bị (a) hoặc (d) chặn thì cổng thật KHÔNG được gọi.
    pub fn run_cycle(
        &mut self,
        state: RunnerState,
        inputs: &CycleInputs<'_>,
        gate: &mut dyn FnMut(&TradeIntent) -> IntentVerdict,
    ) -> Result<PaperCycleRun, PaperRunnerError> {
        let now_ms = inputs.now_ms as i64;
        let cycle_id = inputs.cycle_id.clone();
        self.cycles_run += 1;

        // (a) L12 — công tắc dừng của NGƯỜI VẬN HÀNH: không chu kỳ nào chạy ⇒ không quyết định giao dịch
        // nào được sinh ra (kể cả lệnh thoát). Đây là tầng thứ hai; tầng thứ nhất là chính pipeline
        // (`PipelinePorts::halted` — chặn cả khi công tắc bật GIỮA chu kỳ, sau khi intent đã sinh).
        if self.kill_switch.halted() {
            return Ok(PaperCycleRun {
                cycle_id,
                decision: None,
                reason: CODE_KILL_SWITCH.to_string(),
                halted: true,
                blocked_by_recovery: false,
                gate_called: false,
                gate_ok: None,
                recovery: self.gate.clone(),
            });
        }

        // (b) §88 — trạng thái phục hồi được ĐỐI CHIẾU LẠI (và ghi lại) ở MỖI chu kỳ: tx vừa rõ kết quả
        // ⇒ cổng mở lại ngay, không cần restart. Lỗi đọc/ghi DB ⇒ dừng chu kỳ bằng Err (fail-loud).
        self.refresh_recovery(now_ms)?;

        // (b2) §88 — cổng phục hồi CHƯA SẠCH ⇒ KHÔNG chạy decide/cổng thật; MỌI chu kỳ trong
        // thời gian phục hồi mang mã recovery (nhìn thấy, KHÔNG lẫn vào DataInsufficient —
        // §108 không-im-lặng: operator phải thấy là có tx chưa rõ kết quả, không phải "thiếu nến").
        if !self.gate.entry_allowed() {
            let code = self
                .gate
                .block_code_for(crate::pipeline::IntentType::Entry)
                .unwrap_or_else(|| crate::recovery::CODE_RECOVERY_BLOCKED.to_string());
            return Ok(PaperCycleRun {
                cycle_id,
                decision: None,
                reason: code,
                halted: false,
                blocked_by_recovery: true,
                gate_called: false,
                gate_ok: None,
                recovery: self.gate.clone(),
            });
        }

        // (c) quyết định của runner chu kỳ (THUẦN, tất định).
        let decision = decide_cycle(state, inputs);

        // HOLD: không có ý định giao dịch ⇒ không có gì để chặn, không gọi cổng.
        let Some(intent) = decision.intent.as_ref() else {
            let reason = decision.reason.as_str().to_string();
            return Ok(PaperCycleRun {
                cycle_id,
                decision: Some(decision),
                reason,
                halted: false,
                blocked_by_recovery: false,
                gate_called: false,
                gate_ok: None,
                recovery: self.gate.clone(),
            });
        };

        // (d) cổng PHỤC HỒI (§88/§123) — bọc NGOÀI cổng thật, đúng `guardedGate` của oracle.
        if let Some(code) = self.gate.block_code_for(intent.intent_type) {
            let recovery = self.gate.clone();
            return Ok(PaperCycleRun {
                cycle_id,
                decision: Some(decision),
                reason: code,
                halted: false,
                blocked_by_recovery: true,
                gate_called: false,
                gate_ok: None,
                recovery,
            });
        }

        // (e) cổng THẬT (TIÊM). Mã §108 của cổng thắng mã quyết định khi cổng từ chối.
        let verdict = gate(intent);
        let reason = verdict
            .reason_code
            .clone()
            .unwrap_or_else(|| decision.reason.as_str().to_string());
        let gate_ok = Some(verdict.ok);
        Ok(PaperCycleRun {
            cycle_id,
            decision: Some(decision),
            reason,
            halted: false,
            blocked_by_recovery: false,
            gate_called: true,
            gate_ok,
            recovery: self.gate.clone(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db;
    use crate::exits::ExitConfig;
    use crate::kill_switch::KillSwitch;
    use crate::recovery::TxReceipt;

    struct NoReceipts;

    impl ReceiptReader for NoReceipts {
        fn get_tx_receipt(&self, _tx_hash: &str) -> TxReceipt {
            TxReceipt::default()
        }
    }

    const NOW: i64 = 1_760_000_000_000;

    fn conn() -> Connection {
        let conn = db::open_in_memory().unwrap();
        db::migrate(&conn).unwrap();
        conn
    }

    fn inputs(cycle_id: &str, now_ms: i64) -> CycleInputs<'static> {
        // Nến RỖNG ⇒ `DATA_INSUFFICIENT` (HOLD) — đủ để khoá các nhánh KHÔNG cần thị trường thật.
        CycleInputs {
            now_ms: now_ms as f64,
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
            cycle_id: cycle_id.to_string(),
            intent_id: format!("i-{cycle_id}"),
        }
    }

    fn no_gate_verdict(_intent: &TradeIntent) -> IntentVerdict {
        IntentVerdict {
            ok: true,
            reason_code: None,
        }
    }

    /// §134: runner này CHỈ chạy ở PAPER — chạy nhầm LIVE/DRY_RUN phải bị TỪ CHỐI ngay.
    #[test]
    fn chi_chay_mode_paper() {
        let conn = conn();
        let reader = NoReceipts;
        for mode in [Mode::Live, Mode::DryRun] {
            let err = PaperRunner::start(&conn, &reader, mode, KillSwitch::idle("HALT"), NOW)
                .err()
                .expect("mode không phải PAPER phải bị từ chối");
            assert_eq!(err, PaperRunnerError::NotPaperMode { mode });
        }
        let runner =
            PaperRunner::start(&conn, &reader, Mode::Paper, KillSwitch::idle("HALT"), NOW).unwrap();
        assert!(
            runner.entry_allowed(),
            "không có tx chưa giải quyết ⇒ cổng mở"
        );
        assert!(!runner.halted());
        assert_eq!(runner.halt_label(), "IDLE");
        assert_eq!(runner.cycles_run(), 0);
    }

    /// Công tắc dừng: chu kỳ KHÔNG chạy (decision = None), cổng thật KHÔNG được gọi, lý do là mã §108
    /// `KILL_SWITCH`. Đảo nhánh `halted` (chạy chu kỳ rồi mới kiểm) ⇒ test này ĐỎ.
    #[test]
    fn cong_tac_dung_thi_khong_chay_chu_ky_va_khong_goi_cong() {
        let conn = conn();
        let reader = NoReceipts;
        let dir = std::env::temp_dir().join(format!("ath-paper-runner-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let halt = dir.join("HALT");
        let _ = std::fs::remove_file(&halt);
        let kill = KillSwitch::probe(false, halt.display().to_string());
        kill.engage_halt_file().unwrap();

        let mut runner = PaperRunner::start(&conn, &reader, Mode::Paper, kill, NOW).unwrap();
        assert!(runner.halted());
        assert_eq!(runner.halt_label(), "HALT");

        let mut calls = 0usize;
        let mut counted = |intent: &TradeIntent| {
            calls += 1;
            no_gate_verdict(intent)
        };
        let run = runner
            .run_cycle(
                crate::cycle_runner::RUNNER_INIT,
                &inputs("c-halt", NOW),
                &mut counted,
            )
            .unwrap();
        assert!(run.halted);
        assert!(
            run.decision.is_none(),
            "không chu kỳ nào chạy khi đang dừng"
        );
        assert_eq!(run.reason, CODE_KILL_SWITCH);
        assert!(!run.gate_called);
        assert_eq!(calls, 0, "cổng thật KHÔNG được gọi khi công tắc đang bật");

        // Gỡ công tắc = XOÁ file HALT (ngữ nghĩa oracle: `existsSync` dò LIVE mỗi lần —
        // file còn tồn tại thì công tắc VẪN bật, probe mới không "gỡ" được).
        let _ = std::fs::remove_file(&halt);
        let cleared = KillSwitch::probe(false, halt.display().to_string());
        let mut runner = PaperRunner::start(&conn, &reader, Mode::Paper, cleared, NOW).unwrap();
        let mut counted2 = |intent: &TradeIntent| no_gate_verdict(intent);
        let run2 = runner
            .run_cycle(
                crate::cycle_runner::RUNNER_INIT,
                &inputs("c-sau", NOW + 1),
                &mut counted2,
            )
            .unwrap();
        assert!(!run2.halted);
        assert_eq!(run2.reason, "DATA_INSUFFICIENT");
        assert!(!run2.gate_called);

        let _ = std::fs::remove_file(&halt);
        let _ = std::fs::remove_dir(&dir);
    }
}
