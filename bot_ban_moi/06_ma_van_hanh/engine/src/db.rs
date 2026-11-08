//! Tầng SQLite (rusqlite, feature `bundled`).
//!
//! Quyết định đã chốt (BRIEF_P9 quyết định 3): **giữ NGUYÊN schema** §87/§120 + `argx/src/db/db.ts`.
//! P9-0 mới chỉ mở kết nối + PRAGMA + `user_version`; **P9-2 tạo bảng** (`migrate`) và port các hàm ghi mà
//! pipeline/recovery tiêu thụ (`record_intent`, `record_tx`, `update_tx_state`, `release_lock_if_held`,
//! `list_pending_txs`) — schema port **NGUYÊN** từ `argx/src/db/db.ts` để bản Rust đọc được chính file DB
//! mà bot TS đã ghi (đổi schema = mất ký ức: state, nonce, intent, PnL).
//!
//! Vì sao có `user_version` ngay từ P9-0: bot TS đã ghi dữ liệu thật vào file DB; bản Rust phải **phát hiện
//! được file của schema cũ** thay vì mở lên rồi ghi sai chỗ.

use std::path::Path;
use std::time::Duration;

use rusqlite::Connection;

/// Thời gian chờ tối đa khi DB bị tiến trình khác giữ khoá (api + engine cùng mở file).
const BUSY_TIMEOUT: Duration = Duration::from_millis(5_000);

/// PRAGMA bắt buộc cho MỌI kết nối mới.
pub fn apply_pragmas(conn: &Connection) -> rusqlite::Result<()> {
    // Khoá ngoại phải bật THỦ CÔNG trong SQLite; tắt = xoá dữ liệu mồ côi im lặng.
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    Ok(())
}

/// Kết nối trong bộ nhớ (dùng cho test + tính toán thuần, không chạm đĩa).
pub fn open_in_memory() -> rusqlite::Result<Connection> {
    let conn = Connection::open_in_memory()?;
    apply_pragmas(&conn)?;
    Ok(conn)
}

/// Mở/tạo file DB. Bật WAL vì `api` và `engine` có thể cùng đọc trong lúc một bên ghi.
pub fn open_file(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(path)?;
    apply_pragmas(&conn)?;
    // `PRAGMA journal_mode` trả về một dòng chứ không phải số hàng bị ảnh hưởng.
    let _mode: String = conn.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
    Ok(conn)
}

/// Phiên bản SQLite đang liên kết (kiểm tra `bundled` có thật sự biên dịch kèm, không mượn của hệ điều hành).
pub fn sqlite_version(conn: &Connection) -> rusqlite::Result<String> {
    conn.query_row("SELECT sqlite_version()", [], |row| row.get(0))
}

/// Số hiệu schema (`PRAGMA user_version`).
pub fn schema_version(conn: &Connection) -> rusqlite::Result<i64> {
    conn.query_row("PRAGMA user_version", [], |row| row.get(0))
}

/// Ghi số hiệu schema. `PRAGMA` **không nhận tham số bind**, nên giá trị phải là số đã kiểm tra kiểu —
/// tuyệt đối không nội suy chuỗi tự do từ cấu hình vào đây.
pub fn set_schema_version(conn: &Connection, version: i64) -> rusqlite::Result<()> {
    conn.execute_batch(&format!("PRAGMA user_version = {version}"))
}

/// Số hiệu schema — mirror `SCHEMA_VERSION = 2` của `argx/src/db/db.ts`.
///
/// v2: thêm bảng `trades` (§4 — số tiền của sổ lệnh). `migrate` dùng `CREATE TABLE IF NOT EXISTS`
/// nên DB v1 (file bot TS đã ghi) lên v2 mà không mất hàng nào.
pub const SCHEMA_VERSION: i64 = 2;

/// Tạo bảng + chỉ mục — port **NGUYÊN** khối `migrate(db)` của `argx/src/db/db.ts` (§87/§120).
pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        r#"
        CREATE TABLE IF NOT EXISTS schema_meta (
          k TEXT PRIMARY KEY,
          v TEXT NOT NULL
        );

        -- Ý định giao dịch: UNIQUE để chống chạy trùng (§87)
        CREATE TABLE IF NOT EXISTS intents (
          intent_id   TEXT PRIMARY KEY,
          created_ms  INTEGER NOT NULL,
          intent_type TEXT NOT NULL,
          state       TEXT NOT NULL
        );

        -- Vòng lưới: 1 vị thế = 1 cycle
        CREATE TABLE IF NOT EXISTS cycles (
          cycle_id   TEXT PRIMARY KEY,
          symbol     TEXT NOT NULL,
          opened_ms  INTEGER,
          closed_ms  INTEGER,
          state      TEXT NOT NULL
        );

        -- Một lần thực thi thuộc một intent
        CREATE TABLE IF NOT EXISTS executions (
          execution_id TEXT PRIMARY KEY,
          intent_id    TEXT NOT NULL REFERENCES intents(intent_id),
          created_ms   INTEGER NOT NULL
        );

        -- Giao dịch đã phát: UNIQUE trên tx_hash; ghi TRƯỚC khi chờ receipt (§128 b.21)
        CREATE TABLE IF NOT EXISTS txs (
          tx_hash    TEXT PRIMARY KEY,
          intent_id  TEXT,
          nonce      INTEGER,
          state      TEXT NOT NULL,
          created_ms INTEGER NOT NULL
        );

        -- Chi phí route thực tế -> cửa sổ chống lệch (Part J.3)
        CREATE TABLE IF NOT EXISTS route_costs (
          id                INTEGER PRIMARY KEY AUTOINCREMENT,
          at_ms             INTEGER NOT NULL,
          expected_cost_bps REAL    NOT NULL,
          routing           TEXT    NOT NULL
        );

        CREATE TABLE IF NOT EXISTS equity (
          at_ms     INTEGER PRIMARY KEY,
          total_usd REAL NOT NULL
        );

        CREATE TABLE IF NOT EXISTS events (
          id      INTEGER PRIMARY KEY AUTOINCREMENT,
          at_ms   INTEGER NOT NULL,
          event   TEXT NOT NULL,
          payload TEXT NOT NULL
        );

        -- §4 SỔ LỆNH kiểu MetaMask: MỘT hàng cho MỖI VẾ ĐÃ KHỚP (BUY khi mở, EXIT khi đóng).
        -- Vì sao có bảng này: cycles/txs của §119 chỉ giữ id/trạng thái/thời gian — KHÔNG có lượng
        -- vào/ra, giá khớp, USD, phí pool, gas ⇒ dashboard không thể hiện được số tiền nào (§4 nói
        -- sổ lệnh đọc cycles, trades, txs). Không hàng nào bị bịa: hàng chỉ sinh khi CÓ khớp lệnh.
        CREATE TABLE IF NOT EXISTS trades (
          trade_id          TEXT PRIMARY KEY,
          cycle_id          TEXT,
          intent_id         TEXT,
          tx_hash           TEXT,
          side              TEXT NOT NULL,       -- BUY | SELL | EXIT
          at_ms             INTEGER NOT NULL,
          amount_in         TEXT,                -- RAW (đơn vị nhỏ nhất) của token VÀO
          amount_out        TEXT,                -- RAW của token RA
          amount_in_symbol  TEXT,
          amount_out_symbol TEXT,
          fill_price_usd    REAL,                -- giá khớp của vế (USD/WETH)
          value_usd         REAL,                -- giá trị USD của vế
          pool_fee_bps      REAL,                -- chi phí phía quote theo §61
          gas_usd           REAL,                -- gas của vế (§63)
          realized_pnl_usd  REAL,                -- PnL RÒNG vòng lệnh (§61); vế BUY cập nhật khi đóng
          mode              TEXT NOT NULL,       -- PAPER | LIVE — nguồn của số
          note              TEXT
        );

        CREATE INDEX IF NOT EXISTS idx_txs_state ON txs(state);
        CREATE INDEX IF NOT EXISTS idx_route_costs_at ON route_costs(at_ms);
        CREATE INDEX IF NOT EXISTS idx_trades_at ON trades(at_ms);
        CREATE INDEX IF NOT EXISTS idx_trades_cycle ON trades(cycle_id);

        -- B8 FIX (P4): "1 vị thế = 1 cycle" là RÀNG BUỘC của DB, không chỉ là comment.
        -- Partial UNIQUE index: tối đa MỘT hàng cycles ở trạng thái OPEN (bot chỉ có 1 cặp giao dịch).
        CREATE UNIQUE INDEX IF NOT EXISTS idx_cycles_single_open ON cycles(state) WHERE state = 'OPEN';
        "#,
    )?;
    conn.execute(
        "INSERT OR REPLACE INTO schema_meta (k, v) VALUES (?1, ?2)",
        rusqlite::params!["version", SCHEMA_VERSION.to_string()],
    )?;
    set_schema_version(conn, SCHEMA_VERSION)
}

/// Ghi intent; trả `false` nếu đã tồn tại (chống trùng, KHÔNG ném lỗi) — mirror `recordIntent`.
pub fn record_intent(
    conn: &Connection,
    intent_id: &str,
    intent_type: &str,
    state: &str,
    now_ms: i64,
) -> rusqlite::Result<bool> {
    let changes = conn.execute(
        "INSERT OR IGNORE INTO intents (intent_id, created_ms, intent_type, state) VALUES (?1, ?2, ?3, ?4)",
        rusqlite::params![intent_id, now_ms, intent_type, state],
    )?;
    Ok(changes == 1)
}

/// Đổi trạng thái một intent theo điều kiện (dùng cho nhả khoá).
pub fn set_intent_state_if(
    conn: &Connection,
    intent_id: &str,
    from: &str,
    to: &str,
) -> rusqlite::Result<bool> {
    let changes = conn.execute(
        "UPDATE intents SET state = ?1 WHERE intent_id = ?2 AND state = ?3",
        rusqlite::params![to, intent_id, from],
    )?;
    Ok(changes > 0)
}

/// Đọc trạng thái intent (audit/test).
pub fn intent_state(conn: &Connection, intent_id: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT state FROM intents WHERE intent_id = ?1",
        rusqlite::params![intent_id],
        |row| row.get(0),
    )
    .map(Some)
    .or_else(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => Ok(None),
        other => Err(other),
    })
}

/// Ghi tx với ràng buộc UNIQUE tx_hash; trả `false` nếu tx đã được ghi — mirror `recordTx`.
pub fn record_tx(
    conn: &Connection,
    tx_hash: &str,
    intent_id: Option<&str>,
    nonce: Option<i64>,
    state: &str,
    now_ms: i64,
) -> rusqlite::Result<bool> {
    let changes = conn.execute(
        "INSERT OR IGNORE INTO txs (tx_hash, intent_id, nonce, state, created_ms) VALUES (?1, ?2, ?3, ?4, ?5)",
        rusqlite::params![tx_hash, intent_id, nonce, state, now_ms],
    )?;
    Ok(changes == 1)
}

/// Đổi trạng thái một giao dịch đã ghi (phục hồi sau restart) — mirror `updateTxState`.
pub fn update_tx_state(conn: &Connection, tx_hash: &str, state: &str) -> rusqlite::Result<()> {
    conn.execute(
        "UPDATE txs SET state = ?1 WHERE tx_hash = ?2",
        rusqlite::params![state, tx_hash],
    )?;
    Ok(())
}

/// Đọc trạng thái một tx (audit/test).
pub fn tx_state(conn: &Connection, tx_hash: &str) -> rusqlite::Result<Option<String>> {
    conn.query_row(
        "SELECT state FROM txs WHERE tx_hash = ?1",
        rusqlite::params![tx_hash],
        |row| row.get(0),
    )
    .map(Some)
    .or_else(|e| match e {
        rusqlite::Error::QueryReturnedNoRows => Ok(None),
        other => Err(other),
    })
}

/// Giao dịch chưa giải quyết (`PENDING`/`BROADCAST`/`UNKNOWN`), CŨ → MỚI — mirror `listPendingTxs`.
pub fn list_pending_txs(conn: &Connection) -> rusqlite::Result<Vec<crate::recovery::PendingTxRow>> {
    let mut stmt = conn.prepare(
        "SELECT tx_hash, intent_id, nonce, state FROM txs \
         WHERE state IN ('PENDING','BROADCAST','UNKNOWN') ORDER BY created_ms ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(crate::recovery::PendingTxRow {
            tx_hash: row.get(0)?,
            intent_id: row.get(1)?,
            nonce: row.get(2)?,
            state: row.get(3)?,
        })
    })?;
    rows.collect()
}

/// Một vế ĐÃ KHỚP của sổ lệnh (§4) — mirror `TradeRecord` của `argx/src/db/db.ts`.
///
/// Mọi trường TIỀN đều `Option`: `None` = chưa đo được (vị thế còn mở ⇒ chưa có PnL thực hiện) —
/// KHÔNG bao giờ điền `0` thay cho "chưa biết".
#[derive(Debug, Clone, PartialEq)]
pub struct TradeRecord {
    pub trade_id: String,
    pub cycle_id: Option<String>,
    pub intent_id: Option<String>,
    pub tx_hash: Option<String>,
    /// `BUY` | `SELL` | `EXIT`
    pub side: String,
    pub at_ms: i64,
    /// RAW (đơn vị nhỏ nhất) của token vào — chuỗi bigint, không bao giờ qua `f64`.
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

/// Ghi một vế đã khớp; trả `false` nếu `trade_id` đã có (chống ghi trùng, KHÔNG ném lỗi) —
/// mirror `recordTrade` của oracle TS.
pub fn record_trade(conn: &Connection, t: &TradeRecord) -> rusqlite::Result<bool> {
    let changes = conn.execute(
        "INSERT OR IGNORE INTO trades (
           trade_id, cycle_id, intent_id, tx_hash, side, at_ms,
           amount_in, amount_out, amount_in_symbol, amount_out_symbol,
           fill_price_usd, value_usd, pool_fee_bps, gas_usd, realized_pnl_usd, mode, note
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        rusqlite::params![
            t.trade_id,
            t.cycle_id,
            t.intent_id,
            t.tx_hash,
            t.side,
            t.at_ms,
            t.amount_in,
            t.amount_out,
            t.amount_in_symbol,
            t.amount_out_symbol,
            t.fill_price_usd,
            t.value_usd,
            t.pool_fee_bps,
            t.gas_usd,
            t.realized_pnl_usd,
            t.mode,
            t.note
        ],
    )?;
    Ok(changes == 1)
}

/// Ghi PnL RÒNG của vòng lệnh lên MỌI vế của chu kỳ đó (vế BUY mở trước, vế EXIT đóng sau) —
/// mirror `setTradeRealizedPnl`. Trả số hàng đã cập nhật.
pub fn set_trade_realized_pnl(
    conn: &Connection,
    cycle_id: &str,
    realized_pnl_usd: f64,
) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE trades SET realized_pnl_usd = ?1 WHERE cycle_id = ?2",
        rusqlite::params![realized_pnl_usd, cycle_id],
    )
}

/// §87: nhả khoá intent đã chiếm ở bước 3 của pipeline.
///
/// Chỉ cập nhật khi intent đang thực sự ở trạng thái `LOCKED` (điều kiện trong WHERE), nên gọi nhiều lần là
/// vô hại và KHÔNG ghi đè trạng thái cuối của một lần chạy khác. Trả `true` nếu lần gọi này thực sự nhả được.
pub fn release_lock_if_held(
    conn: &Connection,
    intent_id: &str,
    final_state: &str,
) -> rusqlite::Result<bool> {
    set_intent_state_if(conn, intent_id, "LOCKED", final_state)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Phiên bản SQLite tối thiểu mà `rusqlite 0.31`/`libsqlite3-sys 0.28` đóng gói (xem Cargo.lock).
    /// Chỉ là chốt "không tụt hậu", không phải ngưỡng nghiệp vụ.
    const SQLITE_MINOR_TOI_THIEU: u32 = 40;

    #[test]
    fn migrate_tao_du_bang_va_ghi_so_hieu_schema() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        // Gọi lại lần hai phải VÔ HẠI (CREATE TABLE IF NOT EXISTS) — bot restart nhiều lần.
        migrate(&conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);
        for table in [
            "schema_meta",
            "intents",
            "cycles",
            "executions",
            "txs",
            "route_costs",
            "equity",
            "events",
            "trades",
        ] {
            let n: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name=?1",
                    rusqlite::params![table],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "thiếu bảng {table}");
        }
        // B8 (P4): ràng buộc "1 vị thế = 1 cycle" là ràng buộc CỦA DB, không chỉ là comment.
        conn.execute(
            "INSERT INTO cycles (cycle_id, symbol, state) VALUES ('c1','WETH/USDT0','OPEN')",
            [],
        )
        .unwrap();
        let second = conn.execute(
            "INSERT INTO cycles (cycle_id, symbol, state) VALUES ('c2','WETH/USDT0','OPEN')",
            [],
        );
        assert!(
            second.is_err(),
            "hai cycle OPEN cùng lúc phải bị DB từ chối"
        );
    }

    #[test]
    fn record_intent_chong_trung_va_khoa_intent() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        assert!(record_intent(&conn, "i-1", "ENTRY", "LOCKED", 1).unwrap());
        assert!(!record_intent(&conn, "i-1", "ENTRY", "LOCKED", 2).unwrap());
        assert_eq!(
            intent_state(&conn, "i-1").unwrap().as_deref(),
            Some("LOCKED")
        );
        assert!(release_lock_if_held(&conn, "i-1", "DONE").unwrap());
        assert_eq!(intent_state(&conn, "i-1").unwrap().as_deref(), Some("DONE"));
        // Gọi lại: khoá KHÔNG còn ở LOCKED ⇒ false, và KHÔNG ghi đè trạng thái cuối.
        assert!(!release_lock_if_held(&conn, "i-1", "FAILED").unwrap());
        assert_eq!(intent_state(&conn, "i-1").unwrap().as_deref(), Some("DONE"));
        assert_eq!(intent_state(&conn, "khong-co").unwrap(), None);
    }

    #[test]
    fn txs_ghi_truoc_khi_cho_va_loc_dung_trang_thai_chua_giai_quyet() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        assert!(record_tx(&conn, "0xaaa", Some("i1"), Some(5), "PENDING", 10).unwrap());
        assert!(!record_tx(&conn, "0xaaa", Some("i1"), Some(5), "PENDING", 11).unwrap());
        record_tx(&conn, "0xbbb", Some("i1"), Some(6), "FILLED", 20).unwrap();
        record_tx(&conn, "0xccc", Some("i1"), Some(7), "UNKNOWN", 30).unwrap();
        let pending = list_pending_txs(&conn).unwrap();
        assert_eq!(
            pending
                .iter()
                .map(|r| r.tx_hash.as_str())
                .collect::<Vec<_>>(),
            vec!["0xaaa", "0xccc"],
            "chỉ PENDING/BROADCAST/UNKNOWN, CŨ → MỚI"
        );
        update_tx_state(&conn, "0xaaa", "FILLED").unwrap();
        assert_eq!(tx_state(&conn, "0xaaa").unwrap().as_deref(), Some("FILLED"));
        assert_eq!(list_pending_txs(&conn).unwrap().len(), 1);
    }

    /// RĂNG (§4): bảng `trades` phải ghi được ĐÚNG các con số của sổ ảo, `NULL` phải ở lại `NULL`
    /// (không thành `0`), `trade_id` trùng bị chặn, và PnL ròng ghi được lên MỌI vế của chu kỳ.
    /// Không có răng này thì một lần "tiện tay" đổi `None` thành `Some(0.0)` sẽ làm dashboard hiện
    /// `$0.00` cho một con số CHƯA ĐO ĐƯỢC mà không test nào đỏ.
    #[test]
    fn trades_ghi_so_that_giu_null_va_chan_trung() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        let buy = TradeRecord {
            trade_id: "cyc1-BUY".to_string(),
            cycle_id: Some("cyc1".to_string()),
            intent_id: Some("int1".to_string()),
            tx_hash: None,
            side: "BUY".to_string(),
            at_ms: 1_000,
            amount_in: Some("3000000".to_string()),
            amount_out: Some("1204000000000000".to_string()),
            amount_in_symbol: Some("USDT0".to_string()),
            amount_out_symbol: Some("WETH".to_string()),
            fill_price_usd: Some(2490.5),
            value_usd: Some(3.0),
            pool_fee_bps: Some(7.5),
            gas_usd: Some(0.0021),
            realized_pnl_usd: None, // vị thế còn mở ⇒ CHƯA đo được (không được thành 0)
            mode: "PAPER".to_string(),
            note: Some("PAPER: khớp trên sổ ảo".to_string()),
        };
        assert!(record_trade(&conn, &buy).unwrap());
        assert!(
            !record_trade(&conn, &buy).unwrap(),
            "cùng trade_id ⇒ không ghi lại (chống trùng)"
        );

        let row: (Option<f64>, Option<f64>, String, Option<String>) = conn
            .query_row(
                "SELECT realized_pnl_usd, value_usd, side, amount_in FROM trades WHERE trade_id = 'cyc1-BUY'",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .unwrap();
        assert_eq!(row.0, None, "PnL chưa đo được phải là NULL, KHÔNG phải 0");
        assert_eq!(row.1, Some(3.0));
        assert_eq!(row.2, "BUY");
        assert_eq!(row.3.as_deref(), Some("3000000"));

        // Đóng vòng lệnh ⇒ PnL ròng ghi lên MỌI vế của chu kỳ (cả hàng BUY đã ghi lúc mở).
        let exit = TradeRecord {
            trade_id: "cyc1-EXIT".to_string(),
            side: "EXIT".to_string(),
            at_ms: 2_000,
            realized_pnl_usd: Some(-0.0125),
            fill_price_usd: Some(2480.0),
            amount_in: Some("1204000000000000".to_string()),
            amount_out: Some("2986000".to_string()),
            amount_in_symbol: Some("WETH".to_string()),
            amount_out_symbol: Some("USDT0".to_string()),
            ..buy.clone()
        };
        assert!(record_trade(&conn, &exit).unwrap());
        assert_eq!(
            set_trade_realized_pnl(&conn, "cyc1", -0.0125).unwrap(),
            2,
            "cả hai vế của chu kỳ phải nhận PnL ròng"
        );
        let pnl: f64 = conn
            .query_row(
                "SELECT realized_pnl_usd FROM trades WHERE trade_id = 'cyc1-BUY'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!((pnl + 0.0125).abs() < 1e-12, "PnL vế BUY: {pnl}");
    }

    #[test]
    fn sqlite_bundled_du_moi() {
        let conn = open_in_memory().unwrap();
        let version = sqlite_version(&conn).unwrap();
        let mut parts = version.split('.');
        assert_eq!(parts.next(), Some("3"), "SQLite phải là họ 3.x: {version}");
        let minor: u32 = parts
            .next()
            .and_then(|m| m.parse().ok())
            .unwrap_or_else(|| panic!("không đọc được minor từ {version}"));
        assert!(
            minor >= SQLITE_MINOR_TOI_THIEU,
            "SQLite bundled quá cũ: {version}"
        );
    }

    #[test]
    fn apply_pragmas_dat_lai_cac_bat_bien_bat_chap_mac_dinh_cua_thu_vien() {
        // ĐỌC LẠI BÀI HỌC ĐÃ TRẢ GIÁ: test "đọc thẳng giá trị PRAGMA" là test MÙ ở đây, vì
        //   · `libsqlite3-sys 0.28.0` biên dịch SQLite bundled với `-DSQLITE_DEFAULT_FOREIGN_KEYS=1`
        //     (build.rs:123) ⇒ `foreign_keys` đã là 1 sẵn;
        //   · `rusqlite` tự đặt `sqlite3_busy_timeout(db, 5000)` cho MỌI kết nối mới
        //     (inner_connection.rs:121) ⇒ trùng đúng giá trị `BUSY_TIMEOUT` của ta.
        // Bằng chứng: đột biến m3 (bỏ foreign_keys) và m5 (bỏ busy_timeout) đều KHÔNG làm test cũ đỏ
        // (build/p9/_P9-0_teeth_m3.txt, _P9-0_teeth_m5.txt).
        // ⇒ Cách có răng: TỰ ĐẢO về trạng thái sai trước, rồi bắt `apply_pragmas` phải sửa lại.
        let conn = open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", "OFF").unwrap();
        conn.busy_timeout(Duration::from_millis(0)).unwrap();

        apply_pragmas(&conn).unwrap();

        let fk: i64 = conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .unwrap();
        let timeout: i64 = conn
            .query_row("PRAGMA busy_timeout", [], |row| row.get(0))
            .unwrap();
        assert_eq!(fk, 1, "apply_pragmas phải BẬT lại foreign_keys");
        assert_eq!(
            timeout,
            BUSY_TIMEOUT.as_millis() as i64,
            "apply_pragmas phải đặt lại busy_timeout theo BUSY_TIMEOUT"
        );
    }

    #[test]
    fn user_version_doc_ghi_duoc() {
        let conn = open_in_memory().unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 0, "DB mới phải là 0");
        set_schema_version(&conn, 3).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), 3);
    }

    #[test]
    fn mo_file_that_bat_duoc_wal_va_tu_don() {
        let dir = std::env::temp_dir().join(format!("argx-p9-0-db-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("probe.sqlite");
        // Dọn tàn dư của lần chạy trước (nếu có) để test không phụ thuộc trạng thái cũ.
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }

        let mode: String = {
            let conn = open_file(&path).unwrap();
            conn.query_row("PRAGMA journal_mode", [], |row| row.get(0))
                .unwrap()
        }; // connection drop ở đây trước khi xoá file (Windows khoá file đang mở)
        assert_eq!(mode.to_ascii_lowercase(), "wal");
        assert!(path.exists(), "file DB phải được tạo thật");

        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        let _ = std::fs::remove_dir(&dir);
        assert!(!path.exists(), "test phải tự dọn file tạm");
    }
}
