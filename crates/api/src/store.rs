//! NGUỒN ĐỌC của dashboard: báo cáo lượt chạy (`paper-summary.json`) + SQLite **CHỈ-ĐỌC**.
//!
//! Port `argx/src/dashboard/store.ts` (oracle TS) sang Rust, giữ NGUYÊN ba bất biến:
//! 1. **KHÔNG BAO GIỜ GỌI `db::migrate`** ở đây: dashboard là bên ĐỌC. Kết nối mở bằng
//!    `SQLITE_OPEN_READ_ONLY` ⇒ SQLite từ chối MỌI lệnh ghi ở tầng engine (test `mo_chi_doc_...` khoá
//!    điều này bằng cách thử INSERT và đòi lỗi).
//! 2. Hỏng/thiếu nguồn ⇒ `Option::None` + `note` (KHÔNG ném ở thời điểm request, KHÔNG bịa `0`).
//! 3. Hàm parse báo cáo là **THUẦN** (`parse_report`) ⇒ test được không cần file.
//!
//! KHÁC oracle TS có chủ ý: TS dùng `zod` để validate; ở đây đọc trực tiếp `serde_json::Value` với luật
//! "trường nào thiếu/sai kiểu ⇒ `None`" — cùng kết quả (báo cáo của phiên bản khác vẫn đọc được) mà
//! không thêm dependency nào cho máy 4 GB.

use std::collections::BTreeMap;
use std::path::Path;

use rusqlite::{Connection, OpenFlags};
use serde_json::Value;

/// Một quyết định của một chu kỳ trong báo cáo (chỉ trường cần cho §108).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportCycle {
    pub at_ms: Option<i64>,
    pub cycle_id: Option<String>,
    pub reason: String,
    pub intent_type: Option<String>,
}

/// Hình dạng TỐI THIỂU của `paper-summary.json`; mọi trường tuỳ chọn (thiếu ⇒ `None`).
///
/// KHÔNG derive `Eq`: báo cáo có số `f64` (vốn không có `Eq`) — cần `Eq` thì phải bỏ tiền ra khỏi kiểu,
/// và như thế là bịa. So sánh dùng `PartialEq` là đủ.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Report {
    pub mode: String,
    pub run_id: Option<String>,
    pub started_at_ms: Option<i64>,
    pub finished_at_ms: Option<i64>,
    pub stopped_by: Option<String>,
    pub cycles_run: Option<i64>,
    pub decisions: BTreeMap<String, i64>,
    pub alerts: Option<i64>,
    pub alert_codes: BTreeMap<String, i64>,
    pub wrote_cycles: Option<i64>,
    pub initial_equity_usd: Option<f64>,
    pub final_equity_usd: Option<f64>,
    pub trades: Option<i64>,
    pub wins: Option<i64>,
    pub losses: Option<i64>,
    pub cycles: Vec<ReportCycle>,
}

fn opt_i64(value: Option<&Value>) -> Option<i64> {
    value.and_then(|v| match v {
        Value::Number(n) => n.as_i64(),
        Value::String(s) => s.trim().parse::<i64>().ok(),
        _ => None,
    })
}

fn opt_f64(value: Option<&Value>) -> Option<f64> {
    value.and_then(|v| match v {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse::<f64>().ok(),
        _ => None,
    })
}

fn opt_str(value: Option<&Value>) -> Option<String> {
    value.and_then(Value::as_str).map(str::to_string)
}

fn count_map(value: Option<&Value>) -> BTreeMap<String, i64> {
    let mut out = BTreeMap::new();
    if let Some(map) = value.and_then(Value::as_object) {
        for (key, raw) in map {
            if let Some(n) = opt_i64(Some(raw)) {
                out.insert(key.clone(), n);
            }
        }
    }
    out
}

/// Parse báo cáo từ chuỗi JSON. `None` khi JSON hỏng / không phải object / thiếu `mode` (khoá định danh).
pub fn parse_report(text: &str) -> Option<Report> {
    let raw: Value = serde_json::from_str(text).ok()?;
    let object = raw.as_object()?;
    let mode = opt_str(object.get("mode"))?;
    let cycles = object
        .get("cycles")
        .and_then(Value::as_array)
        .map(|rows| {
            rows.iter()
                .filter_map(|row| {
                    let obj = row.as_object()?;
                    // `reason` là trường BẮT BUỘC của một quyết định (mã §108) — thiếu thì bỏ dòng.
                    let reason = opt_str(obj.get("reason"))?;
                    Some(ReportCycle {
                        at_ms: opt_i64(obj.get("atMs")),
                        cycle_id: opt_str(obj.get("cycleId")),
                        reason,
                        intent_type: opt_str(obj.get("intentType")),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(Report {
        mode,
        run_id: opt_str(object.get("runId")),
        started_at_ms: opt_i64(object.get("startedAtMs")),
        finished_at_ms: opt_i64(object.get("finishedAtMs")),
        stopped_by: opt_str(object.get("stoppedBy")),
        cycles_run: opt_i64(object.get("cyclesRun")),
        decisions: count_map(object.get("decisions")),
        alerts: opt_i64(object.get("alerts")),
        alert_codes: count_map(object.get("alertCodes")),
        wrote_cycles: opt_i64(object.get("wroteCycles")),
        initial_equity_usd: opt_f64(object.get("initialEquityUsd")),
        final_equity_usd: opt_f64(object.get("finalEquityUsd")),
        trades: opt_i64(object.get("trades")),
        wins: opt_i64(object.get("wins")),
        losses: opt_i64(object.get("losses")),
        cycles,
    })
}

/// Kết quả đọc báo cáo: `report` + `note` (lý do khi không có). Một trong hai luôn có mặt.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ReportRead {
    pub report: Option<Report>,
    pub note: Option<String>,
}

/// Đọc báo cáo từ đĩa. Thiếu file / JSON hỏng ⇒ `{ report: None, note: '<lý do>' }`.
pub fn read_report(path: &Path) -> ReportRead {
    match std::fs::read_to_string(path) {
        Err(error) => ReportRead {
            report: None,
            note: Some(format!(
                "report_unreadable: {} ({})",
                error.kind(),
                path.display()
            )),
        },
        Ok(text) => match parse_report(&text) {
            None => ReportRead {
                report: None,
                note: Some(format!("report_invalid_json_or_shape: {}", path.display())),
            },
            Some(report) => ReportRead {
                report: Some(report),
                note: None,
            },
        },
    }
}

/// Một hàng của bảng `cycles`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CycleRow {
    pub cycle_id: String,
    pub symbol: String,
    pub opened_ms: Option<i64>,
    pub closed_ms: Option<i64>,
    pub state: String,
}

/// Một hàng của bảng `intents` (mã §108 nằm ở `state`, loại ở `intent_type`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntentRow {
    pub intent_id: String,
    pub created_ms: i64,
    pub intent_type: String,
    pub state: String,
}

/// Một hàng của bảng `txs` (tx ĐÃ PHÁT — kèm hash để bấm ra explorer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TxRow {
    pub tx_hash: String,
    pub intent_id: Option<String>,
    pub nonce: Option<i64>,
    pub state: String,
    pub created_ms: i64,
}

/// Một hàng của bảng `trades` (§4 — vế ĐÃ KHỚP: lượng vào/ra, giá khớp, USD, phí pool, gas, PnL ròng).
///
/// **KHÔNG derive `Eq`**: hàng này có số `f64` (vốn không có `Eq`) — cần `Eq` thì phải bỏ tiền ra khỏi
/// kiểu, và như thế là tự bịt mắt trước số thật.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TradeRow {
    pub trade_id: String,
    pub cycle_id: Option<String>,
    pub intent_id: Option<String>,
    pub tx_hash: Option<String>,
    /// `BUY` | `SELL` | `EXIT`
    pub side: String,
    pub at_ms: i64,
    /// RAW (đơn vị nhỏ nhất) của token vào — chuỗi, không bao giờ qua `f64`.
    pub amount_in: Option<String>,
    pub amount_out: Option<String>,
    pub amount_in_symbol: Option<String>,
    pub amount_out_symbol: Option<String>,
    pub fill_price_usd: Option<f64>,
    pub value_usd: Option<f64>,
    pub pool_fee_bps: Option<f64>,
    pub gas_usd: Option<f64>,
    pub realized_pnl_usd: Option<f64>,
    /// `PAPER` | `LIVE` — nguồn của các con số trên hàng này.
    pub mode: String,
    pub note: Option<String>,
}

/// Ảnh chụp CHỈ-ĐỌC phục vụ `/api/status`, `/api/cycles`, `/api/trades`, `/api/ledger`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DbSnapshot {
    pub cycles: Vec<CycleRow>,
    pub intents: Vec<IntentRow>,
    pub txs: Vec<TxRow>,
    /// Vế đã khớp của sổ lệnh (§4). Rỗng khi DB cũ CHƯA có bảng `trades` (xem `trades_note`).
    pub trades: Vec<TradeRow>,
    /// Lý do KHÔNG đọc được bảng `trades` (thường là DB schema cũ chưa có bảng) — `None` khi đọc tốt.
    pub trades_note: Option<String>,
    pub cycles_total: i64,
    pub txs_total: i64,
    pub pending_tx_count: i64,
}

/// KHÔNG derive `Eq`: `DbSnapshot` chứa số `f64` của bảng `trades` (§4).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DbRead {
    pub snapshot: Option<DbSnapshot>,
    pub note: Option<String>,
}

/// Số chu kỳ/tx trong một cửa sổ thời gian (cho khối KL24h của §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ActivityCounts {
    pub cycles_in_window: Option<i64>,
    pub txs_in_window: Option<i64>,
    pub cycles_total: Option<i64>,
}

/// Trạng thái chưa giải quyết (§130) — cổng PENDING_TX của §166 dùng đúng danh sách này.
pub const PENDING_STATES: [&str; 3] = ["PENDING", "BROADCAST", "UNKNOWN"];

/// Mở DB **CHỈ-ĐỌC** (không `migrate`, không PRAGMA ghi). Lỗi ⇒ `Err(mã)` để tầng gọi thành `note`.
pub fn open_read_only(path: &Path) -> Result<Connection, String> {
    Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .map_err(|e| format!("db_unavailable: {e} ({})", path.display()))
}

fn count_of(conn: &Connection, sql: &str) -> rusqlite::Result<i64> {
    conn.query_row(sql, [], |row| row.get::<_, i64>(0))
}

/// Đọc bảng `trades` (§4) — MỚI NHẤT TRƯỚC. Tách riêng để lỗi ở bảng này (DB schema cũ chưa có bảng)
/// KHÔNG làm hỏng cả ảnh chụp: sổ lệnh vẫn phải hiện được từ `cycles`/`txs`, kèm lý do vắng số tiền.
pub fn read_trades(conn: &Connection, limit: i64) -> rusqlite::Result<Vec<TradeRow>> {
    let mut stmt = conn.prepare(
        "SELECT trade_id, cycle_id, intent_id, tx_hash, side, at_ms, amount_in, amount_out, \
                amount_in_symbol, amount_out_symbol, fill_price_usd, value_usd, pool_fee_bps, \
                gas_usd, realized_pnl_usd, mode, note \
         FROM trades ORDER BY at_ms DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map([limit], |row| {
        Ok(TradeRow {
            trade_id: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
            cycle_id: row.get(1)?,
            intent_id: row.get(2)?,
            tx_hash: row.get(3)?,
            side: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
            at_ms: row.get::<_, Option<i64>>(5)?.unwrap_or(0),
            amount_in: row.get(6)?,
            amount_out: row.get(7)?,
            amount_in_symbol: row.get(8)?,
            amount_out_symbol: row.get(9)?,
            fill_price_usd: row.get(10)?,
            value_usd: row.get(11)?,
            pool_fee_bps: row.get(12)?,
            gas_usd: row.get(13)?,
            realized_pnl_usd: row.get(14)?,
            mode: row.get::<_, Option<String>>(15)?.unwrap_or_default(),
            note: row.get(16)?,
        })
    })?;
    rows.collect()
}

/// Đọc ảnh chụp cho dashboard. `limit` đã được tầng gọi kẹp trong `[1, 500]`; ở đây chỉ bind tham số.
pub fn read_db_snapshot(path: &Path, limit: i64) -> DbRead {
    let conn = match open_read_only(path) {
        Ok(conn) => conn,
        Err(note) => {
            return DbRead {
                snapshot: None,
                note: Some(note),
            }
        }
    };
    let read = (|| -> rusqlite::Result<DbSnapshot> {
        let mut cycles_stmt = conn.prepare(
            "SELECT cycle_id, symbol, opened_ms, closed_ms, state FROM cycles \
             ORDER BY COALESCE(opened_ms, closed_ms, 0) DESC, cycle_id DESC LIMIT ?1",
        )?;
        let cycles = cycles_stmt
            .query_map([limit], |row| {
                Ok(CycleRow {
                    cycle_id: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    symbol: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    opened_ms: row.get(2)?,
                    closed_ms: row.get(3)?,
                    state: row.get::<_, Option<String>>(4)?.unwrap_or_default(),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut intents_stmt = conn.prepare(
            "SELECT intent_id, created_ms, intent_type, state FROM intents \
             ORDER BY created_ms DESC LIMIT ?1",
        )?;
        let intents = intents_stmt
            .query_map([limit], |row| {
                Ok(IntentRow {
                    intent_id: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    created_ms: row.get::<_, Option<i64>>(1)?.unwrap_or(0),
                    intent_type: row.get::<_, Option<String>>(2)?.unwrap_or_default(),
                    state: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut txs_stmt = conn.prepare(
            "SELECT tx_hash, intent_id, nonce, state, created_ms FROM txs \
             ORDER BY created_ms DESC LIMIT ?1",
        )?;
        let txs = txs_stmt
            .query_map([limit], |row| {
                Ok(TxRow {
                    tx_hash: row.get::<_, Option<String>>(0)?.unwrap_or_default(),
                    intent_id: row.get(1)?,
                    nonce: row.get(2)?,
                    state: row.get::<_, Option<String>>(3)?.unwrap_or_default(),
                    created_ms: row.get::<_, Option<i64>>(4)?.unwrap_or(0),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        // Bảng `trades` được đọc RIÊNG: file DB do bản bot cũ ghi (schema v1) chưa có bảng này ⇒ lỗi
        // ở đây KHÔNG được làm hỏng cả ảnh chụp. Sổ lệnh vẫn phải dựng được từ `cycles`/`txs` và nói
        // RÕ lý do vắng số tiền (thay vì 500 hay im lặng).
        let (trades, trades_note) = match read_trades(&conn, limit) {
            Ok(rows) => (rows, None),
            Err(error) => (
                Vec::new(),
                Some(format!(
                    "trades_unreadable: {error} (bảng `trades` §4 chưa có trong DB này ⇒ 6 cột tiền để trống)"
                )),
            ),
        };

        Ok(DbSnapshot {
            cycles,
            intents,
            txs,
            trades,
            trades_note,
            cycles_total: count_of(&conn, "SELECT COUNT(*) FROM cycles")?,
            txs_total: count_of(&conn, "SELECT COUNT(*) FROM txs")?,
            // Danh sách trạng thái "chưa giải quyết" lấy từ MỘT nguồn duy nhất ([`PENDING_STATES`]) —
            // không chép lại chuỗi ở đây để hai chỗ không thể lệch nhau (§130).
            pending_tx_count: count_of(
                &conn,
                &format!(
                    "SELECT COUNT(*) FROM txs WHERE state IN ({})",
                    PENDING_STATES
                        .iter()
                        .map(|state| format!("'{state}'"))
                        .collect::<Vec<_>>()
                        .join(", ")
                ),
            )?,
        })
    })();

    match read {
        Ok(snapshot) => DbRead {
            snapshot: Some(snapshot),
            note: None,
        },
        Err(error) => DbRead {
            snapshot: None,
            note: Some(format!("db_read_failed: {error} ({})", path.display())),
        },
    }
}

/// Cổng phục hồi (§88) ĐỌC từ SQLite — bọc [`engine::recovery::load_recovery_gate`].
///
/// Vì sao KHÔNG có bản sao logic đọc ở tầng API: runner PAPER cũng tiêu thụ ĐÚNG hàng `RECOVERY_GATE`
/// mới nhất trong bảng `events` (xem `engine/src/paper_runner.rs`). Nếu dashboard tự viết lại truy vấn
/// thì hai chỗ có thể lệch nhau (dashboard báo cổng mở trong khi runner vẫn chặn) — cùng loại "hai câu
/// trả lời cho một khái niệm" mà crate này cấm. Dùng chung hàm ⇒ dashboard chỉ HIỆN, không đoán.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryGateRead {
    /// `None` = CHƯA có hàng `RECOVERY_GATE` (vòng chạy chưa phục hồi lần nào) hoặc hàng không đọc
    /// hiểu được — cả hai đều KHÔNG được suy ra "cổng mở" (xem doc của `load_recovery_gate`).
    pub gate: Option<engine::recovery::RecoveryGate>,
    /// Lý do khi KHÔNG đọc được (DB thiếu/bảng `events` chưa có/schema lạ) — `None` khi đọc tốt.
    pub note: Option<String>,
}

/// Đọc cổng phục hồi đã bền hoá. Mở **CHỈ-ĐỌC** (như mọi nguồn của dashboard), không `migrate`.
pub fn read_recovery_gate(path: &Path) -> RecoveryGateRead {
    let conn = match open_read_only(path) {
        Ok(conn) => conn,
        Err(note) => {
            return RecoveryGateRead {
                gate: None,
                note: Some(note),
            }
        }
    };
    match engine::recovery::load_recovery_gate(&conn) {
        Ok(gate) => RecoveryGateRead { gate, note: None },
        Err(error) => RecoveryGateRead {
            gate: None,
            note: Some(format!(
                "recovery_gate_unreadable: {error} ({})",
                path.display()
            )),
        },
    }
}

/// Đếm chu kỳ + tx trong `[since_ms, ∞)`. Thiếu DB ⇒ mọi trường `None` (KHÔNG hiện `0` giả).
pub fn read_activity_counts(path: &Path, since_ms: i64) -> ActivityCounts {
    let Ok(conn) = open_read_only(path) else {
        return ActivityCounts::default();
    };
    let cycles = count_of(
        &conn,
        &format!(
            "SELECT COUNT(*) FROM cycles WHERE COALESCE(opened_ms, closed_ms, 0) >= {since_ms}"
        ),
    )
    .ok();
    let txs = count_of(
        &conn,
        &format!("SELECT COUNT(*) FROM txs WHERE created_ms >= {since_ms}"),
    )
    .ok();
    let total = count_of(&conn, "SELECT COUNT(*) FROM cycles").ok();
    ActivityCounts {
        cycles_in_window: cycles,
        txs_in_window: txs,
        cycles_total: total,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("argx-p9-4-store-{tag}-{}", std::process::id()));
        // DỌN trước khi dùng (Windows tái sử dụng PID ⇒ thư mục cũ có thể còn rác làm test ĐỎ OAN).
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn parse_bao_cao_dung_hinh_dang_va_bo_dong_quyet_dinh_thieu_reason() {
        let text = r#"{
          "mode": "PAPER",
          "runId": "r1",
          "finishedAtMs": 100,
          "cyclesRun": 2,
          "decisions": { "EXIT_NOT_READY": 1 },
          "alertCodes": { "ALERT_X": 2 },
          "wroteCycles": 0,
          "initialEquityUsd": 3.0,
          "finalEquityUsd": 3.25,
          "cycles": [
            { "cycleId": "c1", "atMs": 10, "reason": "EXIT_NOT_READY", "intentType": "ENTRY" },
            { "cycleId": "c2", "atMs": 11, "intentType": null }
          ]
        }"#;
        let report = parse_report(text).expect("báo cáo hợp lệ phải parse được");
        assert_eq!(report.mode, "PAPER");
        assert_eq!(report.decisions.get("EXIT_NOT_READY"), Some(&1));
        assert_eq!(report.alert_codes.get("ALERT_X"), Some(&2));
        assert_eq!(report.cycles.len(), 1, "dòng thiếu `reason` phải bị bỏ");
        assert_eq!(report.cycles[0].intent_type.as_deref(), Some("ENTRY"));
        assert_eq!(report.final_equity_usd, Some(3.25));
    }

    #[test]
    fn parse_bao_cao_hong_thi_none_chu_khong_nem() {
        assert!(parse_report("khong-phai-json").is_none());
        assert!(
            parse_report("{}").is_none(),
            "thiếu `mode` ⇒ không phải báo cáo"
        );
        assert!(parse_report("[1,2,3]").is_none());
    }

    /// RĂNG (bất biến #1 của file): kết nối dashboard là **CHỈ-ĐỌC** — SQLite phải TỪ CHỐI ghi.
    /// Không có răng này thì một lần sửa nhỏ (`open` thay vì `open_with_flags`) sẽ âm thầm cho dashboard
    /// ghi vào ký ức của bot mà KHÔNG test nào đỏ.
    #[test]
    fn mo_chi_doc_thi_moi_lenh_ghi_bi_sqlite_tu_choi() {
        let dir = temp_dir("readonly");
        let path = dir.join("probe.db");
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE cycles (cycle_id TEXT PRIMARY KEY);")
                .unwrap();
            conn.execute("INSERT INTO cycles (cycle_id) VALUES ('c1')", [])
                .unwrap();
        }

        let conn = open_read_only(&path).expect("file DB thật phải mở được chỉ-đọc");
        // Đọc thì phải chạy.
        let total: i64 = conn
            .query_row("SELECT COUNT(*) FROM cycles", [], |r| r.get(0))
            .unwrap();
        assert_eq!(total, 1);
        // GHI thì phải bị TỪ CHỐI (đây là răng).
        let insert = conn.execute("INSERT INTO cycles (cycle_id) VALUES ('c2')", []);
        assert!(insert.is_err(), "ghi qua kết nối chỉ-đọc phải lỗi");
        assert!(conn
            .execute("UPDATE cycles SET cycle_id = 'x'", [])
            .is_err());
        assert!(conn.execute("CREATE TABLE evil (a TEXT)", []).is_err());
        drop(conn);

        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn doc_snapshot_va_dem_hoat_dong_tren_db_that_do_test_tao() {
        let dir = temp_dir("snapshot");
        let path = dir.join("probe.db");
        let _ = std::fs::remove_file(&path);
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                r#"
                CREATE TABLE cycles (cycle_id TEXT PRIMARY KEY, symbol TEXT NOT NULL, opened_ms INTEGER, closed_ms INTEGER, state TEXT NOT NULL);
                CREATE TABLE intents (intent_id TEXT PRIMARY KEY, created_ms INTEGER NOT NULL, intent_type TEXT NOT NULL, state TEXT NOT NULL);
                CREATE TABLE txs (tx_hash TEXT PRIMARY KEY, intent_id TEXT, nonce INTEGER, state TEXT NOT NULL, created_ms INTEGER NOT NULL);
                INSERT INTO cycles VALUES ('c1','WETH/USDT0',100,200,'CLOSED');
                INSERT INTO intents VALUES ('i1',150,'ENTRY','LOCKED');
                INSERT INTO txs VALUES ('0xaaa','i1',1,'PENDING',160);
                "#,
            )
            .unwrap();
        }

        let read = read_db_snapshot(&path, 50);
        let snapshot = read.snapshot.expect("DB hợp lệ phải đọc được");
        assert_eq!(read.note, None);
        assert_eq!(snapshot.cycles_total, 1);
        assert_eq!(snapshot.txs_total, 1);
        assert_eq!(
            snapshot.pending_tx_count, 1,
            "PENDING phải bị tính là chưa giải quyết"
        );
        assert_eq!(snapshot.cycles[0].closed_ms, Some(200));
        assert_eq!(snapshot.intents[0].state, "LOCKED");
        assert_eq!(snapshot.txs[0].tx_hash, "0xaaa");

        // Cửa sổ tính theo MỐC MỞ của chu kỳ (`COALESCE(opened_ms, closed_ms, 0)`) — đúng SQL của oracle
        // `dashboard/store.ts:240`. Chu kỳ trong DB test mở ở 100 ms nên: since=100 ⇒ 0? KHÔNG: 100 ≥ 100 ⇒ 1;
        // since=120 ⇒ 0 (đã mở TRƯỚC cửa sổ) — đây là hành vi đúng, test cũ (chưa từng chạy) đòi `1` là sai.
        let activity = read_activity_counts(&path, 100);
        assert_eq!(
            activity.cycles_in_window,
            Some(1),
            "chu kỳ mở ở 100 ms nằm TRONG cửa sổ [100, ∞)"
        );
        assert_eq!(
            activity.txs_in_window,
            Some(1),
            "tx tạo ở 160 ms nằm trong cửa sổ"
        );
        assert_eq!(activity.cycles_total, Some(1));

        let after_open = read_activity_counts(&path, 120);
        assert_eq!(
            after_open.cycles_in_window,
            Some(0),
            "cửa sổ tính theo mốc MỞ ⇒ chu kỳ mở ở 100 ms KHÔNG tính vào [120, ∞)"
        );
        assert_eq!(after_open.txs_in_window, Some(1));
        // Cửa sổ hẹp hơn ⇒ 0 (đọc được và thật sự không có), KHÁC với `None` khi không đọc được DB.
        let none_in_window = read_activity_counts(&path, 500);
        assert_eq!(none_in_window.cycles_in_window, Some(0));

        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn db_khong_ton_tai_thi_note_chu_khong_bia_so_0() {
        let missing = std::env::temp_dir().join("argx-p9-4-khong-ton-tai-xyz.db");
        let _ = std::fs::remove_file(&missing);
        let read = read_db_snapshot(&missing, 10);
        assert!(read.snapshot.is_none());
        assert!(read
            .note
            .as_deref()
            .unwrap_or_default()
            .starts_with("db_unavailable"));
        let activity = read_activity_counts(&missing, 0);
        assert_eq!(
            activity.cycles_in_window, None,
            "không đọc được ⇒ None, KHÔNG phải 0"
        );
        assert_eq!(activity.cycles_total, None);
    }

    #[test]
    fn read_report_thieu_file_thi_note_khong_nem() {
        let missing = std::env::temp_dir().join("argx-p9-4-report-khong-co.json");
        let _ = std::fs::remove_file(&missing);
        let read = read_report(&missing);
        assert!(read.report.is_none());
        assert!(read
            .note
            .as_deref()
            .unwrap_or_default()
            .starts_with("report_unreadable"));
    }

    /// RĂNG: cổng phục hồi đọc qua **CHÍNH hàm của runner** — có hàng ⇒ `Some(gate)`; DB chưa có bảng
    /// `events` ⇒ `None` + `note` (KHÔNG suy ra "cổng mở", KHÔNG panic).
    #[test]
    fn doc_cong_phuc_hoi_bang_dung_ham_cua_runner() {
        let dir = temp_dir("recovery-gate");
        let path = dir.join("probe.db");
        let _ = std::fs::remove_file(&path);

        // (a) DB chưa có bảng `events` (schema v1 đời đầu) ⇒ note, KHÔNG lỗi cứng.
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch("CREATE TABLE cycles (cycle_id TEXT PRIMARY KEY);")
                .unwrap();
        }
        let read = read_recovery_gate(&path);
        assert!(read.gate.is_none());
        assert!(
            read.note
                .as_deref()
                .unwrap_or_default()
                .starts_with("recovery_gate_unreadable"),
            "phải nói rõ lý do không đọc được: {:?}",
            read.note
        );

        // (b) Có hàng RECOVERY_GATE do chính `persist_recovery_gate` ghi ⇒ đọc ra đúng trạng thái.
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE events (id INTEGER PRIMARY KEY AUTOINCREMENT, at_ms INTEGER NOT NULL, \
                 event TEXT NOT NULL, payload TEXT NOT NULL);",
            )
            .unwrap();
            let kind = engine::recovery::RecoveryKind::Nothing;
            let compliance =
                engine::recovery::recovery_compliance(&engine::recovery::RecoveryResult {
                    kind,
                    resolved: 0,
                    unknown: Vec::new(),
                    actions: Vec::new(),
                    plan: engine::recovery::recovery_plan(kind),
                    breaker: engine::breaker::BREAKER_IDLE,
                });
            engine::recovery::persist_recovery_gate(&conn, 4_242, &compliance, true, &[]).unwrap();
        }
        let read = read_recovery_gate(&path);
        assert_eq!(read.note, None);
        let gate = read.gate.expect("hàng RECOVERY_GATE phải đọc được");
        assert_eq!(gate.at_ms, 4_242);
        assert!(gate.entry_allowed(), "phục hồi NOTHING ⇒ cổng ENTRY mở");
        assert_eq!(gate.block_code_for(engine::gates::IntentType::Entry), None);

        // (c) File KHÔNG tồn tại ⇒ note `db_unavailable`, KHÔNG bịa cổng mở.
        let missing = dir.join("khong-co.db");
        let read = read_recovery_gate(&missing);
        assert!(read.gate.is_none());
        assert!(read
            .note
            .as_deref()
            .unwrap_or_default()
            .starts_with("db_unavailable"));

        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
    }

    #[test]
    fn read_report_that_cua_oracle_doc_duoc_va_khong_sua_gi() {
        let dir = std::env::temp_dir().join("ath_bot_store_report_test");
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("paper-summary.json");
        let sample = r#"{
            "mode": "PAPER",
            "cyclesRun": 2,
            "cycles": [
                { "cycle": 1, "ts": "2026-12-17T00:00:00Z", "decision": "WAIT", "reason": "no_signal" }
            ]
        }"#;
        std::fs::write(&path, sample).expect("ghi fixture paper-summary.json");
        let read = read_report(&path);
        let report = read
            .report
            .expect("paper-summary.json fixture phải đọc được");
        assert_eq!(report.mode, "PAPER");
        assert!(report.cycles_run.unwrap_or(0) > 0);
        assert!(
            !report.cycles.is_empty(),
            "báo cáo phải có ít nhất 1 quyết định"
        );
        let _ = std::fs::remove_file(&path);
    }
}
