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

/// Giới hạn WAL size trên đĩa: 16 MB (phù hợp SSD 120 GB của N6000).
pub const PRAGMA_JOURNAL_SIZE_LIMIT_BYTES: i64 = 16_777_216;

/// Giới hạn page cache SQLite: 8 MB (số âm = KiB, phù hợp 4 GB RAM của N6000).
pub const PRAGMA_CACHE_SIZE_KIB: i64 = -8_000;

/// Trần số nến lưu trong `candles_cache` cho mỗi `(network_pair, tf)` (R3 / §2).
pub const CANDLES_CACHE_MAX_BARS: usize = 20_000;

/// Trần số nến 1D lưu trong `daily_candles_cache` cho mỗi `symbol` (>= 2,500 để đủ 5+ năm).
pub const DAILY_CANDLES_CACHE_MAX_BARS: usize = 3_000;

/// PRAGMA bắt buộc cho MỌI kết nối mới.
pub fn apply_pragmas(conn: &Connection) -> rusqlite::Result<()> {
    // Khoá ngoại phải bật THỦ CÔNG trong SQLite; tắt = xoá dữ liệu mồ côi im lặng.
    conn.pragma_update(None, "foreign_keys", "ON")?;
    conn.busy_timeout(BUSY_TIMEOUT)?;
    conn.execute_batch(&format!(
        "PRAGMA synchronous = NORMAL;\n\
         PRAGMA journal_size_limit = {PRAGMA_JOURNAL_SIZE_LIMIT_BYTES};\n\
         PRAGMA cache_size = {PRAGMA_CACHE_SIZE_KIB};\n\
         PRAGMA auto_vacuum = INCREMENTAL;"
    ))?;
    // `PRAGMA journal_mode` trả về một dòng chứ không phải số hàng bị ảnh hưởng; in-memory giữ "memory".
    let _mode: String = conn.query_row("PRAGMA journal_mode=WAL", [], |row| row.get(0))?;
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
    Ok(conn)
}

// ───────────────────────────── BACKUP TRƯỚC REBALANCE (Phase 3.2) ──────────────────────────────

/// Số bản backup DB tối đa được giữ (xoay vòng bản cũ nhất).
pub const BACKUP_KEEP_MAX: usize = 7;
/// Thư mục con trong `DATA_DIR` chứa backup DB.
pub const BACKUP_DIR_NAME: &str = "backups";

/// Chuẩn hoá `now_ms` thành `YYYYMMDD` theo ngày UTC (dùng tên file `argx-YYYYMMDD.db`).
pub fn utc_date_compact(now_ms: i64) -> String {
    let days = now_ms.div_euclid(86_400_000);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    format!("{year:04}{m:02}{d:02}")
}

fn backup_day_from_name(name: &str) -> Option<&str> {
    let middle = name.strip_prefix("argx-")?.strip_suffix(".db")?;
    if middle.len() == 8 && middle.bytes().all(|b| b.is_ascii_digit()) {
        Some(middle)
    } else {
        None
    }
}

/// Xoá các bản backup cũ hơn, chỉ giữ `keep` bản mới nhất (theo ngày trong tên file).
/// Trả số file đã xoá; thư mục chưa tồn tại ⇒ `Ok(0)`.
pub fn prune_backups(backup_dir: &Path, keep: usize) -> Result<usize, String> {
    let keep = keep.max(1);
    let entries = match std::fs::read_dir(backup_dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(err) => return Err(format!("BACKUP_READ_DIR: {err}")),
    };
    let mut backups: Vec<(String, std::path::PathBuf)> = Vec::new();
    for entry in entries.flatten() {
        let is_file = entry.file_type().map(|t| t.is_file()).unwrap_or(false);
        if !is_file {
            continue;
        }
        let Some(name) = entry.file_name().to_str().map(str::to_string) else {
            continue;
        };
        if let Some(day) = backup_day_from_name(&name) {
            backups.push((day.to_string(), entry.path()));
        }
    }
    // Mới nhất trước (YYYYMMDD so sánh chuỗi = so sánh thời gian).
    backups.sort_by(|a, b| b.0.cmp(&a.0));
    let mut removed = 0usize;
    for (_, path) in backups.into_iter().skip(keep) {
        if std::fs::remove_file(&path).is_ok() {
            removed += 1;
        }
    }
    Ok(removed)
}

/// Chạy `PRAGMA wal_checkpoint(TRUNCATE)` và kiểm tra kết quả `(busy, log, checkpointed)`.
/// Lỗi SQL hoặc `busy != 0` ⇒ `Err`: caller KHÔNG được copy file DB khi WAL chưa gộp/truncate xong.
fn checkpoint_wal_truncate(conn: &Connection) -> Result<(), String> {
    let (busy, log, checkpointed): (i64, i64, i64) = conn
        .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
            Ok((row.get(0)?, row.get(1)?, row.get(2)?))
        })
        .map_err(|e| format!("BACKUP_WAL_CHECKPOINT: {e}"))?;
    if busy != 0 {
        return Err(format!(
            "BACKUP_WAL_CHECKPOINT_BUSY: busy={busy} log={log} checkpointed={checkpointed}"
        ));
    }
    Ok(())
}

/// Fallback khi `VACUUM INTO` lỗi: checkpoint WAL TRUNCATE phải thành công rồi mới copy DB chính.
fn copy_db_after_checkpoint(
    source: &Connection,
    db_path: &Path,
    tmp: &Path,
    vacuum_err: &str,
) -> Result<(), String> {
    checkpoint_wal_truncate(source)?;
    std::fs::copy(db_path, tmp)
        .map(|_| ())
        .map_err(|e| format!("BACKUP_COPY: {e} (vacuum: {vacuum_err})"))
}

/// Backup DB an toàn vào `<data_dir>/backups/argx-YYYYMMDD.db` trước kỳ rebalance, xoay vòng giữ tối
/// đa [`BACKUP_KEEP_MAX`] bản gần nhất.
///
/// - DB chưa tồn tại ⇒ `Ok(None)` (không tạo file rỗng, không lỗi).
/// - Dùng `VACUUM INTO` (snapshot nhất quán kể cả khi WAL đang có dữ liệu); nếu không khả dụng thì
///   fallback `wal_checkpoint(TRUNCATE)` + copy file chính — **bắt buộc** checkpoint không lỗi và
///   `busy == 0`, nếu không trả `Err` và không copy DB chưa checkpoint.
/// - Ghi ra file tạm rồi rename/copy sang đích để không để lại bản backup cụt khi lỗi giữa đường.
pub fn backup_database(
    db_path: &Path,
    data_dir: &Path,
    now_ms: i64,
) -> Result<Option<std::path::PathBuf>, String> {
    if !db_path.is_file() {
        return Ok(None);
    }
    let backup_dir = data_dir.join(BACKUP_DIR_NAME);
    std::fs::create_dir_all(&backup_dir).map_err(|e| format!("BACKUP_MKDIR: {e}"))?;
    let date = utc_date_compact(now_ms);
    let dest = backup_dir.join(format!("argx-{date}.db"));
    let tmp = backup_dir.join(format!(
        ".argx-{date}.db.tmp-{}-{}",
        std::process::id(),
        now_ms.unsigned_abs()
    ));
    let _ = std::fs::remove_file(&tmp);

    {
        let source = Connection::open(db_path).map_err(|e| format!("BACKUP_OPEN: {e}"))?;
        apply_pragmas(&source).map_err(|e| format!("BACKUP_PRAGMA: {e}"))?;
        let tmp_sql = tmp.to_string_lossy().replace('\'', "''");
        match source.execute_batch(&format!("VACUUM INTO '{tmp_sql}'")) {
            Ok(()) => {}
            Err(vacuum_err) => {
                // Fallback: checkpoint WAL (TRUNCATE) phải trả busy == 0 rồi mới copy file chính.
                let vacuum_err = vacuum_err.to_string();
                if let Err(ckpt_err) =
                    copy_db_after_checkpoint(&source, db_path, &tmp, &vacuum_err)
                {
                    let _ = std::fs::remove_file(&tmp);
                    return Err(ckpt_err);
                }
            }
        }
    }

    if dest.exists() {
        std::fs::remove_file(&dest).map_err(|e| format!("BACKUP_REPLACE: {e}"))?;
    }
    if std::fs::rename(&tmp, &dest).is_err() {
        std::fs::copy(&tmp, &dest).map_err(|e| format!("BACKUP_FINALIZE: {e}"))?;
        let _ = std::fs::remove_file(&tmp);
    }
    prune_backups(&backup_dir, BACKUP_KEEP_MAX)?;
    Ok(Some(dest))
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

/// Số hiệu schema V4 — nâng cấp từ v2/v3 lên v4 (multi-pair state, 12-state Order FSM,
/// `candles_cache` WITHOUT ROWID, `runtime_config`, `wfo_runs`).
///
/// `migrate` dùng `CREATE TABLE IF NOT EXISTS` + `INSERT OR IGNORE` nên DB cũ nâng cấp mà không mất dữ liệu.
pub const SCHEMA_VERSION: i64 = 4;

/// Tạo bảng + chỉ mục + nâng cấp DB cũ lên v4. Idempotent — gọi lại nhiều lần hoàn toàn an toàn.
pub fn migrate(conn: &Connection) -> rusqlite::Result<()> {
    // `PRAGMA auto_vacuum = INCREMENTAL` (giá trị 2) chỉ đổi được trên DB đã có bảng khi chạy `VACUUM` ngoài transaction.
    let auto_vacuum: i64 = conn.query_row("PRAGMA auto_vacuum", [], |row| row.get(0))?;
    if auto_vacuum != 2 && conn.is_autocommit() {
        conn.execute_batch("PRAGMA auto_vacuum = INCREMENTAL; VACUUM;")?;
    }

    let prev_version = schema_version(conn).unwrap_or(0);
    let old_idx_sql: Option<String> = conn
        .query_row(
            "SELECT sql FROM sqlite_master WHERE type='index' AND name='idx_cycles_single_open'",
            [],
            |r| r.get(0),
        )
        .ok()
        .flatten();
    if old_idx_sql.as_deref().is_some_and(|sql| !sql.contains("symbol")) {
        conn.execute_batch("DROP INDEX IF EXISTS idx_cycles_single_open;")?;
    }

    conn.execute_batch(
        r#"
        SAVEPOINT ath_migrate_v4;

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

        -- B8 FIX (P4) + V4 multi-pair: "1 vị thế = 1 cycle" cho từng symbol đang OPEN.
        CREATE UNIQUE INDEX IF NOT EXISTS idx_cycles_single_open ON cycles(symbol) WHERE state = 'OPEN';

        -- ATH BOT V3 persistent state (giữ tương thích ngược với v3_engine/api).
        CREATE TABLE IF NOT EXISTS v3_state (
          id         INTEGER PRIMARY KEY CHECK (id = 1),
          state_json TEXT NOT NULL,
          updated_ms INTEGER NOT NULL
        );

        -- ── V4 SCHEMA (R3) ──────────────────────────────────────────────────────────────

        -- Trạng thái từng cặp theo (network, pair), thay thế nút cổ chai id = 1 của V3.
        CREATE TABLE IF NOT EXISTS pair_states (
          network    TEXT NOT NULL,
          pair       TEXT NOT NULL,
          state_json TEXT NOT NULL,
          updated_ms INTEGER NOT NULL,
          PRIMARY KEY (network, pair)
        );

        -- 12-state Order FSM với tối đa 1 lệnh đang hoạt động trên mỗi (network, pair).
        CREATE TABLE IF NOT EXISTS orders (
          id                      TEXT PRIMARY KEY,
          client_order_id         TEXT UNIQUE NOT NULL,
          network                 TEXT NOT NULL,
          pair                    TEXT NOT NULL,
          side                    TEXT NOT NULL,
          status                  TEXT NOT NULL,
          amount_in               TEXT NOT NULL,
          min_amount_out          TEXT NOT NULL,
          amount_out              TEXT,
          tx_hash                 TEXT,
          fee_tier                INTEGER,
          nonce                   INTEGER,
          last_valid_block_height INTEGER,
          error_code              TEXT,
          error_message           TEXT,
          created_ms              INTEGER NOT NULL,
          updated_ms              INTEGER NOT NULL
        );

        CREATE UNIQUE INDEX IF NOT EXISTS idx_orders_active_per_pair
          ON orders(network, pair)
          WHERE status IN ('CREATED','QUOTED','APPROVED','SIGNED','BROADCAST','CONFIRMING','UNKNOWN');

        CREATE INDEX IF NOT EXISTS idx_orders_pair_updated
          ON orders(network, pair, updated_ms DESC);

        -- Bộ nhớ đệm nến OHLCV (clustered WITHOUT ROWID, giới hạn 20,000 nến mỗi (network_pair, tf)).
        CREATE TABLE IF NOT EXISTS candles_cache (
          network_pair TEXT NOT NULL,
          tf           TEXT NOT NULL,
          ts           INTEGER NOT NULL,
          open         REAL NOT NULL,
          high         REAL NOT NULL,
          low          REAL NOT NULL,
          close        REAL NOT NULL,
          volume       REAL NOT NULL,
          PRIMARY KEY (network_pair, tf, ts)
        ) WITHOUT ROWID;

        -- Bộ nhớ đệm nến 1D UTC cho đa tài sản (Crypto/OKX + Tech/Yahoo), key theo symbol.
        CREATE TABLE IF NOT EXISTS daily_candles_cache (
          symbol     TEXT NOT NULL,
          ts_utc     INTEGER NOT NULL,
          open       REAL NOT NULL,
          high       REAL NOT NULL,
          low        REAL NOT NULL,
          close      REAL NOT NULL,
          volume     REAL NOT NULL,
          updated_at INTEGER NOT NULL,
          PRIMARY KEY (symbol, ts_utc)
        ) WITHOUT ROWID;

        -- Cấu hình runtime bền vững qua restart.
        CREATE TABLE IF NOT EXISTS runtime_config (
          key        TEXT PRIMARY KEY,
          value_json TEXT NOT NULL,
          updated_ms INTEGER NOT NULL
        );

        -- Lịch sử chạy Walk-Forward Optimization & DSR.
        CREATE TABLE IF NOT EXISTS wfo_runs (
          job_id      TEXT PRIMARY KEY,
          pair        TEXT NOT NULL,
          status      TEXT NOT NULL,
          params_json TEXT NOT NULL,
          result_json TEXT,
          error       TEXT,
          created_ms  INTEGER NOT NULL,
          updated_ms  INTEGER NOT NULL
        );

        CREATE INDEX IF NOT EXISTS idx_wfo_runs_created
          ON wfo_runs(created_ms DESC);

        RELEASE ath_migrate_v4;
        "#,
    )?;
    if prev_version < SCHEMA_VERSION {
        conn.execute(
            "INSERT OR IGNORE INTO pair_states (network, pair, state_json, updated_ms) \
             SELECT 'arbitrum', 'ETH-USDT', state_json, updated_ms \
             FROM v3_state \
             WHERE id = 1",
            [],
        )?;
    }
    conn.execute(
        "INSERT OR REPLACE INTO schema_meta (k, v) VALUES (?1, ?2)",
        rusqlite::params!["version", SCHEMA_VERSION.to_string()],
    )?;
    set_schema_version(conn, SCHEMA_VERSION)
}

/// Load persistent `V3State` from SQLite (returns `V3State::default()` if no row exists yet).
pub fn load_v3_state(conn: &Connection) -> rusqlite::Result<crate::legacy_v3::V3State> {
    use rusqlite::OptionalExtension;
    let raw: Option<String> = conn
        .query_row("SELECT state_json FROM v3_state WHERE id = 1", [], |row| {
            row.get(0)
        })
        .optional()?;
    match raw {
        Some(json_str) => serde_json::from_str(&json_str).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        }),
        None => Ok(crate::legacy_v3::V3State::default()),
    }
}

/// Persist `V3State` atomically to SQLite before finishing a candle cycle.
pub fn save_v3_state(
    conn: &Connection,
    state: &crate::legacy_v3::V3State,
    now_ms: i64,
) -> rusqlite::Result<()> {
    let json_str = serde_json::to_string(state).map_err(|e| {
        rusqlite::Error::ToSqlConversionFailure(Box::new(e))
    })?;
    conn.execute(
        "INSERT INTO v3_state (id, state_json, updated_ms) VALUES (1, ?1, ?2) \
         ON CONFLICT(id) DO UPDATE SET state_json = excluded.state_json, updated_ms = excluded.updated_ms",
        rusqlite::params![json_str, now_ms],
    )?;
    Ok(())
}

/// Record or update an equity snapshot at `at_ms`. Rejects non-finite `total_usd`.
pub fn record_equity(conn: &Connection, at_ms: i64, total_usd: f64) -> rusqlite::Result<()> {
    if !total_usd.is_finite() {
        return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "equity total_usd must be finite",
            ),
        )));
    }
    conn.execute(
        "INSERT INTO equity (at_ms, total_usd) VALUES (?1, ?2) \
         ON CONFLICT(at_ms) DO UPDATE SET total_usd = excluded.total_usd",
        rusqlite::params![at_ms, total_usd],
    )?;
    Ok(())
}

/// Read the latest recorded `(at_ms, total_usd)` equity snapshot, if any.
pub fn latest_equity(conn: &Connection) -> rusqlite::Result<Option<(i64, f64)>> {
    use rusqlite::OptionalExtension;
    conn.query_row(
        "SELECT at_ms, total_usd FROM equity ORDER BY at_ms DESC LIMIT 1",
        [],
        |row| Ok((row.get(0)?, row.get(1)?)),
    )
    .optional()
}

/// Append a bot event row and return its SQLite `rowid`.
pub fn insert_event(
    conn: &Connection,
    at_ms: i64,
    event: &str,
    payload: &str,
) -> rusqlite::Result<i64> {
    conn.execute(
        "INSERT INTO events (at_ms, event, payload) VALUES (?1, ?2, ?3)",
        rusqlite::params![at_ms, event, payload],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Open a new trade cycle (enforces single `OPEN` cycle via `idx_cycles_single_open`).
pub fn open_cycle(
    conn: &Connection,
    cycle_id: &str,
    symbol: &str,
    opened_ms: i64,
) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO cycles (cycle_id, symbol, opened_ms, closed_ms, state) VALUES (?1, ?2, ?3, NULL, 'OPEN')",
        rusqlite::params![cycle_id, symbol, opened_ms],
    )?;
    Ok(())
}

/// Close an existing `OPEN` cycle. Returns updated row count (`1` if closed, `0` otherwise).
pub fn close_cycle(
    conn: &Connection,
    cycle_id: &str,
    closed_ms: i64,
) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE cycles SET state = 'CLOSED', closed_ms = ?1 WHERE cycle_id = ?2 AND state = 'OPEN'",
        rusqlite::params![closed_ms, cycle_id],
    )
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

// ───────────────────────────── V4 MULTI-PAIR STATE ─────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairStateRow {
    pub network: String,
    pub pair: String,
    pub state_json: String,
    pub updated_ms: i64,
}

pub fn normalize_network(network: &str) -> String {
    network.trim().to_ascii_lowercase()
}

pub fn normalize_pair(pair: &str) -> String {
    pair.trim().to_ascii_uppercase()
}

pub fn load_pair_state_raw(
    conn: &Connection,
    network: &str,
    pair: &str,
) -> rusqlite::Result<Option<PairStateRow>> {
    use rusqlite::OptionalExtension;
    let net = normalize_network(network);
    let p = normalize_pair(pair);
    conn.query_row(
        "SELECT network, pair, state_json, updated_ms FROM pair_states WHERE network = ?1 AND pair = ?2",
        rusqlite::params![net, p],
        |row| {
            Ok(PairStateRow {
                network: row.get(0)?,
                pair: row.get(1)?,
                state_json: row.get(2)?,
                updated_ms: row.get(3)?,
            })
        },
    )
    .optional()
}

pub fn save_pair_state_raw(
    conn: &Connection,
    network: &str,
    pair: &str,
    state_json: &str,
    now_ms: i64,
) -> rusqlite::Result<()> {
    let net = normalize_network(network);
    let p = normalize_pair(pair);
    conn.execute(
        "INSERT INTO pair_states (network, pair, state_json, updated_ms) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT(network, pair) DO UPDATE SET state_json = excluded.state_json, updated_ms = excluded.updated_ms",
        rusqlite::params![net, p, state_json, now_ms],
    )?;
    Ok(())
}

pub fn load_pair_state<T: serde::de::DeserializeOwned + Default>(
    conn: &Connection,
    network: &str,
    pair: &str,
) -> rusqlite::Result<T> {
    match load_pair_state_raw(conn, network, pair)? {
        Some(row) => serde_json::from_str(&row.state_json).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        }),
        None => Ok(T::default()),
    }
}

pub fn save_pair_state<T: serde::Serialize>(
    conn: &Connection,
    network: &str,
    pair: &str,
    state: &T,
    now_ms: i64,
) -> rusqlite::Result<()> {
    let json_str = serde_json::to_string(state)
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    save_pair_state_raw(conn, network, pair, &json_str, now_ms)
}

pub fn list_pair_states(conn: &Connection) -> rusqlite::Result<Vec<PairStateRow>> {
    let mut stmt = conn.prepare(
        "SELECT network, pair, state_json, updated_ms FROM pair_states ORDER BY network ASC, pair ASC",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok(PairStateRow {
            network: row.get(0)?,
            pair: row.get(1)?,
            state_json: row.get(2)?,
            updated_ms: row.get(3)?,
        })
    })?;
    rows.collect()
}

pub fn delete_pair_state(conn: &Connection, network: &str, pair: &str) -> rusqlite::Result<usize> {
    let net = normalize_network(network);
    let p = normalize_pair(pair);
    conn.execute(
        "DELETE FROM pair_states WHERE network = ?1 AND pair = ?2",
        rusqlite::params![net, p],
    )
}

// ───────────────────────────── V4 12-STATE ORDERS ──────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OrderRow {
    pub id: String,
    pub client_order_id: String,
    pub network: String,
    pub pair: String,
    pub side: String,
    pub status: String,
    pub amount_in: String,
    pub min_amount_out: String,
    pub amount_out: Option<String>,
    pub tx_hash: Option<String>,
    pub fee_tier: Option<i64>,
    pub nonce: Option<i64>,
    pub last_valid_block_height: Option<i64>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub created_ms: i64,
    pub updated_ms: i64,
}

/// Optional field updates applied during an order FSM transition (`None` preserves existing column,
/// unless `clear_error` is `true`, which clears `error_code` and `error_message` to `NULL`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OrderPatch {
    pub min_amount_out: Option<String>,
    pub amount_out: Option<String>,
    pub tx_hash: Option<String>,
    pub fee_tier: Option<i64>,
    pub nonce: Option<i64>,
    pub last_valid_block_height: Option<i64>,
    pub error_code: Option<String>,
    pub error_message: Option<String>,
    pub clear_error: bool,
}

fn map_order_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<OrderRow> {
    Ok(OrderRow {
        id: row.get(0)?,
        client_order_id: row.get(1)?,
        network: row.get(2)?,
        pair: row.get(3)?,
        side: row.get(4)?,
        status: row.get(5)?,
        amount_in: row.get(6)?,
        min_amount_out: row.get(7)?,
        amount_out: row.get(8)?,
        tx_hash: row.get(9)?,
        fee_tier: row.get(10)?,
        nonce: row.get(11)?,
        last_valid_block_height: row.get(12)?,
        error_code: row.get(13)?,
        error_message: row.get(14)?,
        created_ms: row.get(15)?,
        updated_ms: row.get(16)?,
    })
}

pub fn insert_order(conn: &Connection, order: &OrderRow) -> rusqlite::Result<()> {
    let net = normalize_network(&order.network);
    let pair = normalize_pair(&order.pair);
    conn.execute(
        "INSERT INTO orders (
           id, client_order_id, network, pair, side, status,
           amount_in, min_amount_out, amount_out, tx_hash, fee_tier, nonce,
           last_valid_block_height, error_code, error_message, created_ms, updated_ms
         ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17)",
        rusqlite::params![
            order.id,
            order.client_order_id,
            net,
            pair,
            order.side,
            order.status,
            order.amount_in,
            order.min_amount_out,
            order.amount_out,
            order.tx_hash,
            order.fee_tier,
            order.nonce,
            order.last_valid_block_height,
            order.error_code,
            order.error_message,
            order.created_ms,
            order.updated_ms,
        ],
    )?;
    Ok(())
}

pub fn get_order(conn: &Connection, id: &str) -> rusqlite::Result<Option<OrderRow>> {
    use rusqlite::OptionalExtension;
    conn.query_row(
        "SELECT id, client_order_id, network, pair, side, status, amount_in, min_amount_out, \
         amount_out, tx_hash, fee_tier, nonce, last_valid_block_height, error_code, \
         error_message, created_ms, updated_ms FROM orders WHERE id = ?1",
        rusqlite::params![id],
        map_order_row,
    )
    .optional()
}

pub fn get_order_by_client_id(
    conn: &Connection,
    client_order_id: &str,
) -> rusqlite::Result<Option<OrderRow>> {
    use rusqlite::OptionalExtension;
    conn.query_row(
        "SELECT id, client_order_id, network, pair, side, status, amount_in, min_amount_out, \
         amount_out, tx_hash, fee_tier, nonce, last_valid_block_height, error_code, \
         error_message, created_ms, updated_ms FROM orders WHERE client_order_id = ?1",
        rusqlite::params![client_order_id],
        map_order_row,
    )
    .optional()
}

pub fn get_active_order(
    conn: &Connection,
    network: &str,
    pair: &str,
) -> rusqlite::Result<Option<OrderRow>> {
    use rusqlite::OptionalExtension;
    let net = normalize_network(network);
    let p = normalize_pair(pair);
    conn.query_row(
        "SELECT id, client_order_id, network, pair, side, status, amount_in, min_amount_out, \
         amount_out, tx_hash, fee_tier, nonce, last_valid_block_height, error_code, \
         error_message, created_ms, updated_ms FROM orders \
         WHERE network = ?1 AND pair = ?2 \
           AND status IN ('CREATED','QUOTED','APPROVED','SIGNED','BROADCAST','CONFIRMING','UNKNOWN') \
         LIMIT 1",
        rusqlite::params![net, p],
        map_order_row,
    )
    .optional()
}

pub fn list_orders(
    conn: &Connection,
    pair: Option<&str>,
    limit: usize,
) -> rusqlite::Result<Vec<OrderRow>> {
    let lim = i64::try_from(limit.max(1)).unwrap_or(100);
    if let Some(p) = pair.map(str::trim).filter(|s| !s.is_empty()) {
        let norm = normalize_pair(p);
        let mut stmt = conn.prepare(
            "SELECT id, client_order_id, network, pair, side, status, amount_in, min_amount_out, \
             amount_out, tx_hash, fee_tier, nonce, last_valid_block_height, error_code, \
             error_message, created_ms, updated_ms FROM orders \
             WHERE pair = ?1 ORDER BY updated_ms DESC, rowid DESC LIMIT ?2",
        )?;
        let rows = stmt.query_map(rusqlite::params![norm, lim], map_order_row)?;
        rows.collect()
    } else {
        let mut stmt = conn.prepare(
            "SELECT id, client_order_id, network, pair, side, status, amount_in, min_amount_out, \
             amount_out, tx_hash, fee_tier, nonce, last_valid_block_height, error_code, \
             error_message, created_ms, updated_ms FROM orders \
             ORDER BY updated_ms DESC, rowid DESC LIMIT ?1",
        )?;
        let rows = stmt.query_map(rusqlite::params![lim], map_order_row)?;
        rows.collect()
    }
}

pub fn list_recoverable_orders(conn: &Connection) -> rusqlite::Result<Vec<OrderRow>> {
    let mut stmt = conn.prepare(
        "SELECT id, client_order_id, network, pair, side, status, amount_in, min_amount_out, \
         amount_out, tx_hash, fee_tier, nonce, last_valid_block_height, error_code, \
         error_message, created_ms, updated_ms FROM orders \
         WHERE status IN ('SIGNED','BROADCAST','CONFIRMING','UNKNOWN') \
         ORDER BY created_ms ASC, rowid ASC",
    )?;
    let rows = stmt.query_map([], map_order_row)?;
    rows.collect()
}

/// Optimistic compare-and-swap transition for an order row.
pub fn update_order_status_cas(
    conn: &Connection,
    id: &str,
    from_status: &str,
    to_status: &str,
    patch: &OrderPatch,
    now_ms: i64,
) -> rusqlite::Result<bool> {
    let changes = conn.execute(
        "UPDATE orders SET
           status = ?1,
           min_amount_out = COALESCE(?13, min_amount_out),
           amount_out = COALESCE(?2, amount_out),
           tx_hash = COALESCE(?3, tx_hash),
           fee_tier = COALESCE(?4, fee_tier),
           nonce = COALESCE(?5, nonce),
           last_valid_block_height = COALESCE(?6, last_valid_block_height),
           error_code = CASE WHEN ?12 = 1 THEN NULL ELSE COALESCE(?7, error_code) END,
           error_message = CASE WHEN ?12 = 1 THEN NULL ELSE COALESCE(?8, error_message) END,
           updated_ms = ?9
         WHERE id = ?10 AND status = ?11",
        rusqlite::params![
            to_status,
            patch.amount_out,
            patch.tx_hash,
            patch.fee_tier,
            patch.nonce,
            patch.last_valid_block_height,
            patch.error_code,
            patch.error_message,
            now_ms,
            id,
            from_status,
            patch.clear_error,
            patch.min_amount_out,
        ],
    )?;
    Ok(changes == 1)
}

// ───────────────────────────── V4 CANDLES CACHE ────────────────────────────────

#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct CachedCandle {
    pub ts: i64,
    pub open: f64,
    pub high: f64,
    pub low: f64,
    pub close: f64,
    pub volume: f64,
}

fn validate_cached_candle(c: &CachedCandle) -> rusqlite::Result<()> {
    if !c.open.is_finite()
        || !c.high.is_finite()
        || !c.low.is_finite()
        || !c.close.is_finite()
        || !c.volume.is_finite()
        || c.open <= 0.0
        || c.high <= 0.0
        || c.low <= 0.0
        || c.close <= 0.0
        || c.volume < 0.0
        || c.low > c.high
    {
        return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "invalid OHLCV candle values in candles_cache",
            ),
        )));
    }
    Ok(())
}

/// Upsert OHLCV bars and evict oldest bars beyond `CANDLES_CACHE_MAX_BARS` per `(network_pair, tf)`.
pub fn upsert_candles_cache(
    conn: &Connection,
    network_pair: &str,
    tf: &str,
    candles: &[CachedCandle],
) -> rusqlite::Result<usize> {
    for c in candles {
        validate_cached_candle(c)?;
    }
    let key = network_pair.trim();
    let tf = tf.trim();
    conn.execute_batch("SAVEPOINT ath_candles_upsert")?;
    let res = (|| -> rusqlite::Result<usize> {
        let mut count = 0usize;
        {
            let mut stmt = conn.prepare_cached(
                "INSERT INTO candles_cache (network_pair, tf, ts, open, high, low, close, volume) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
                 ON CONFLICT(network_pair, tf, ts) DO UPDATE SET \
                   open = excluded.open, high = excluded.high, low = excluded.low, \
                   close = excluded.close, volume = excluded.volume",
            )?;
            for c in candles {
                stmt.execute(rusqlite::params![
                    key, tf, c.ts, c.open, c.high, c.low, c.close, c.volume
                ])?;
                count += 1;
            }
        }
        conn.execute(
            "DELETE FROM candles_cache WHERE network_pair = ?1 AND tf = ?2 AND ts NOT IN ( \
               SELECT ts FROM candles_cache WHERE network_pair = ?1 AND tf = ?2 \
               ORDER BY ts DESC LIMIT ?3 \
             )",
            rusqlite::params![key, tf, CANDLES_CACHE_MAX_BARS as i64],
        )?;
        Ok(count)
    })();
    match res {
        Ok(n) => {
            conn.execute_batch("RELEASE ath_candles_upsert")?;
            Ok(n)
        }
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK TO ath_candles_upsert; RELEASE ath_candles_upsert;");
            Err(e)
        }
    }
}

/// Load the latest `limit` bars ordered ascending by `ts`.
pub fn load_candles_cache(
    conn: &Connection,
    network_pair: &str,
    tf: &str,
    limit: usize,
) -> rusqlite::Result<Vec<CachedCandle>> {
    let key = network_pair.trim();
    let tf = tf.trim();
    let lim = i64::try_from(limit.max(1)).unwrap_or(CANDLES_CACHE_MAX_BARS as i64);
    let mut stmt = conn.prepare(
        "SELECT ts, open, high, low, close, volume FROM ( \
           SELECT ts, open, high, low, close, volume FROM candles_cache \
           WHERE network_pair = ?1 AND tf = ?2 ORDER BY ts DESC LIMIT ?3 \
         ) ORDER BY ts ASC",
    )?;
    let rows = stmt.query_map(rusqlite::params![key, tf, lim], |row| {
        Ok(CachedCandle {
            ts: row.get(0)?,
            open: row.get(1)?,
            high: row.get(2)?,
            low: row.get(3)?,
            close: row.get(4)?,
            volume: row.get(5)?,
        })
    })?;
    rows.collect()
}

pub fn count_candles_cache(
    conn: &Connection,
    network_pair: &str,
    tf: &str,
) -> rusqlite::Result<usize> {
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM candles_cache WHERE network_pair = ?1 AND tf = ?2",
        rusqlite::params![network_pair.trim(), tf.trim()],
        |row| row.get(0),
    )?;
    Ok(usize::try_from(n.max(0)).unwrap_or(0))
}

// ───────────────────────────── V4 DAILY CANDLES CACHE ──────────────────────────

fn validate_daily_symbol(symbol: &str) -> rusqlite::Result<String> {
    let sym = normalize_pair(symbol);
    if sym.is_empty() {
        return Err(rusqlite::Error::ToSqlConversionFailure(Box::new(
            std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "daily_candles_cache symbol must not be empty",
            ),
        )));
    }
    Ok(sym)
}

/// Upsert daily UTC OHLCV bars for `symbol`, evicting oldest bars beyond
/// [`DAILY_CANDLES_CACHE_MAX_BARS`]. Returns the number of rows processed.
pub fn upsert_daily_candles_cache(
    conn: &Connection,
    symbol: &str,
    candles: &[CachedCandle],
    updated_at_ms: i64,
) -> rusqlite::Result<usize> {
    let sym = validate_daily_symbol(symbol)?;
    for c in candles {
        validate_cached_candle(c)?;
    }
    conn.execute_batch("SAVEPOINT ath_daily_candles_upsert")?;
    let res = (|| -> rusqlite::Result<usize> {
        let mut count = 0usize;
        {
            let mut stmt = conn.prepare_cached(
                "INSERT INTO daily_candles_cache \
                   (symbol, ts_utc, open, high, low, close, volume, updated_at) \
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8) \
                 ON CONFLICT(symbol, ts_utc) DO UPDATE SET \
                   open = excluded.open, high = excluded.high, low = excluded.low, \
                   close = excluded.close, volume = excluded.volume, \
                   updated_at = excluded.updated_at",
            )?;
            for c in candles {
                stmt.execute(rusqlite::params![
                    sym,
                    c.ts,
                    c.open,
                    c.high,
                    c.low,
                    c.close,
                    c.volume,
                    updated_at_ms
                ])?;
                count += 1;
            }
        }
        conn.execute(
            "DELETE FROM daily_candles_cache WHERE symbol = ?1 AND ts_utc NOT IN ( \
               SELECT ts_utc FROM daily_candles_cache WHERE symbol = ?1 \
               ORDER BY ts_utc DESC LIMIT ?2 \
             )",
            rusqlite::params![sym, DAILY_CANDLES_CACHE_MAX_BARS as i64],
        )?;
        Ok(count)
    })();
    match res {
        Ok(n) => {
            conn.execute_batch("RELEASE ath_daily_candles_upsert")?;
            Ok(n)
        }
        Err(e) => {
            let _ = conn.execute_batch(
                "ROLLBACK TO ath_daily_candles_upsert; RELEASE ath_daily_candles_upsert;",
            );
            Err(e)
        }
    }
}

/// Load the latest `limit` daily candles for `symbol`, ordered ascending by `ts`.
pub fn load_daily_candles_cache(
    conn: &Connection,
    symbol: &str,
    limit: usize,
) -> rusqlite::Result<Vec<CachedCandle>> {
    let sym = normalize_pair(symbol);
    let lim = if limit == 0 {
        DAILY_CANDLES_CACHE_MAX_BARS as i64
    } else {
        i64::try_from(limit).unwrap_or(DAILY_CANDLES_CACHE_MAX_BARS as i64)
    };
    let mut stmt = conn.prepare(
        "SELECT ts_utc, open, high, low, close, volume FROM ( \
           SELECT ts_utc, open, high, low, close, volume FROM daily_candles_cache \
           WHERE symbol = ?1 ORDER BY ts_utc DESC LIMIT ?2 \
         ) ORDER BY ts_utc ASC",
    )?;
    let rows = stmt.query_map(rusqlite::params![sym, lim], |row| {
        Ok(CachedCandle {
            ts: row.get(0)?,
            open: row.get(1)?,
            high: row.get(2)?,
            low: row.get(3)?,
            close: row.get(4)?,
            volume: row.get(5)?,
        })
    })?;
    rows.collect()
}

pub fn count_daily_candles_cache(conn: &Connection, symbol: &str) -> rusqlite::Result<usize> {
    let sym = normalize_pair(symbol);
    let n: i64 = conn.query_row(
        "SELECT COUNT(*) FROM daily_candles_cache WHERE symbol = ?1",
        rusqlite::params![sym],
        |row| row.get(0),
    )?;
    Ok(usize::try_from(n.max(0)).unwrap_or(0))
}

// ───────────────────────────── V4 RUNTIME CONFIG ───────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeConfigRow {
    pub key: String,
    pub value_json: String,
    pub updated_ms: i64,
}

pub fn set_runtime_config(
    conn: &Connection,
    key: &str,
    value_json: &str,
    now_ms: i64,
) -> rusqlite::Result<()> {
    let _: serde_json::Value = serde_json::from_str(value_json)
        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
    conn.execute(
        "INSERT INTO runtime_config (key, value_json, updated_ms) VALUES (?1, ?2, ?3) \
         ON CONFLICT(key) DO UPDATE SET value_json = excluded.value_json, updated_ms = excluded.updated_ms",
        rusqlite::params![key.trim(), value_json, now_ms],
    )?;
    Ok(())
}

pub fn get_runtime_config(
    conn: &Connection,
    key: &str,
) -> rusqlite::Result<Option<RuntimeConfigRow>> {
    use rusqlite::OptionalExtension;
    conn.query_row(
        "SELECT key, value_json, updated_ms FROM runtime_config WHERE key = ?1",
        rusqlite::params![key.trim()],
        |row| {
            Ok(RuntimeConfigRow {
                key: row.get(0)?,
                value_json: row.get(1)?,
                updated_ms: row.get(2)?,
            })
        },
    )
    .optional()
}

pub fn list_runtime_config(conn: &Connection) -> rusqlite::Result<Vec<RuntimeConfigRow>> {
    let mut stmt =
        conn.prepare("SELECT key, value_json, updated_ms FROM runtime_config ORDER BY key ASC")?;
    let rows = stmt.query_map([], |row| {
        Ok(RuntimeConfigRow {
            key: row.get(0)?,
            value_json: row.get(1)?,
            updated_ms: row.get(2)?,
        })
    })?;
    rows.collect()
}

pub fn delete_runtime_config(conn: &Connection, key: &str) -> rusqlite::Result<usize> {
    conn.execute(
        "DELETE FROM runtime_config WHERE key = ?1",
        rusqlite::params![key.trim()],
    )
}

// ───────────────────────────── V4 WFO RUNS ─────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WfoRunRow {
    pub job_id: String,
    pub pair: String,
    pub status: String,
    pub params_json: String,
    pub result_json: Option<String>,
    pub error: Option<String>,
    pub created_ms: i64,
    pub updated_ms: i64,
}

pub fn insert_wfo_run(conn: &Connection, run: &WfoRunRow) -> rusqlite::Result<()> {
    conn.execute(
        "INSERT INTO wfo_runs (job_id, pair, status, params_json, result_json, error, created_ms, updated_ms) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        rusqlite::params![
            run.job_id,
            normalize_pair(&run.pair),
            run.status,
            run.params_json,
            run.result_json,
            run.error,
            run.created_ms,
            run.updated_ms,
        ],
    )?;
    Ok(())
}

pub fn update_wfo_run(
    conn: &Connection,
    job_id: &str,
    status: &str,
    result_json: Option<&str>,
    error: Option<&str>,
    now_ms: i64,
) -> rusqlite::Result<usize> {
    conn.execute(
        "UPDATE wfo_runs SET status = ?1, result_json = ?2, error = ?3, updated_ms = ?4 WHERE job_id = ?5",
        rusqlite::params![status, result_json, error, now_ms, job_id],
    )
}

pub fn get_wfo_run(conn: &Connection, job_id: &str) -> rusqlite::Result<Option<WfoRunRow>> {
    use rusqlite::OptionalExtension;
    conn.query_row(
        "SELECT job_id, pair, status, params_json, result_json, error, created_ms, updated_ms \
         FROM wfo_runs WHERE job_id = ?1",
        rusqlite::params![job_id],
        |row| {
            Ok(WfoRunRow {
                job_id: row.get(0)?,
                pair: row.get(1)?,
                status: row.get(2)?,
                params_json: row.get(3)?,
                result_json: row.get(4)?,
                error: row.get(5)?,
                created_ms: row.get(6)?,
                updated_ms: row.get(7)?,
            })
        },
    )
    .optional()
}

pub fn list_wfo_runs(conn: &Connection, limit: usize) -> rusqlite::Result<Vec<WfoRunRow>> {
    let lim = i64::try_from(limit.max(1)).unwrap_or(50);
    let mut stmt = conn.prepare(
        "SELECT job_id, pair, status, params_json, result_json, error, created_ms, updated_ms \
         FROM wfo_runs ORDER BY created_ms DESC, rowid DESC LIMIT ?1",
    )?;
    let rows = stmt.query_map(rusqlite::params![lim], |row| {
        Ok(WfoRunRow {
            job_id: row.get(0)?,
            pair: row.get(1)?,
            status: row.get(2)?,
            params_json: row.get(3)?,
            result_json: row.get(4)?,
            error: row.get(5)?,
            created_ms: row.get(6)?,
            updated_ms: row.get(7)?,
        })
    })?;
    rows.collect()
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

    #[test]
    fn equity_upsert_va_doc_moi_nhat() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        assert_eq!(latest_equity(&conn).unwrap(), None);
        assert!(record_equity(&conn, 1_000, f64::NAN).is_err());

        record_equity(&conn, 1_000, 1_000.0).unwrap();
        record_equity(&conn, 1_000, 1_012.5).unwrap();
        record_equity(&conn, 2_000, 1_045.25).unwrap();

        assert_eq!(latest_equity(&conn).unwrap(), Some((2_000, 1_045.25)));
        let at_1000: f64 = conn
            .query_row("SELECT total_usd FROM equity WHERE at_ms = 1000", [], |r| {
                r.get(0)
            })
            .unwrap();
        assert!((at_1000 - 1_012.5).abs() < 1e-9);
    }

    #[test]
    fn events_va_cycles_helpers() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();

        let id1 = insert_event(&conn, 100, "V3_BUY", r#"{"px":2500}"#).unwrap();
        let id2 = insert_event(&conn, 200, "V3_EXIT", r#"{"px":2600}"#).unwrap();
        assert!(id2 > id1);

        open_cycle(&conn, "cyc-1", "WETH/USDT0", 100).unwrap();
        assert!(
            open_cycle(&conn, "cyc-2", "WETH/USDT0", 150).is_err(),
            "single OPEN cycle constraint must reject second OPEN cycle"
        );
        assert_eq!(close_cycle(&conn, "cyc-1", 200).unwrap(), 1);
        assert_eq!(close_cycle(&conn, "cyc-1", 205).unwrap(), 0);
        open_cycle(&conn, "cyc-2", "WETH/USDT0", 210).unwrap();
    }

    #[test]
    fn pragmas_v4_applied_on_open_file_and_in_memory() {
        let mem = open_in_memory().unwrap();
        let fk: i64 = mem.query_row("PRAGMA foreign_keys", [], |r| r.get(0)).unwrap();
        let sync: i64 = mem.query_row("PRAGMA synchronous", [], |r| r.get(0)).unwrap();
        let jlim: i64 = mem
            .query_row("PRAGMA journal_size_limit", [], |r| r.get(0))
            .unwrap();
        let cache: i64 = mem.query_row("PRAGMA cache_size", [], |r| r.get(0)).unwrap();
        let av: i64 = mem.query_row("PRAGMA auto_vacuum", [], |r| r.get(0)).unwrap();
        assert_eq!(fk, 1);
        assert_eq!(sync, 1);
        assert_eq!(jlim, PRAGMA_JOURNAL_SIZE_LIMIT_BYTES);
        assert_eq!(cache, PRAGMA_CACHE_SIZE_KIB);
        assert_eq!(av, 2);

        let dir = std::env::temp_dir().join(format!("argx-v4-pragmas-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("v4_pragmas.sqlite");
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        {
            let conn = open_file(&path).unwrap();
            migrate(&conn).unwrap();
            let mode: String = conn
                .query_row("PRAGMA journal_mode", [], |r| r.get(0))
                .unwrap();
            let av_file: i64 = conn.query_row("PRAGMA auto_vacuum", [], |r| r.get(0)).unwrap();
            let jlim_file: i64 = conn
                .query_row("PRAGMA journal_size_limit", [], |r| r.get(0))
                .unwrap();
            let cache_file: i64 = conn.query_row("PRAGMA cache_size", [], |r| r.get(0)).unwrap();
            assert_eq!(mode.to_ascii_lowercase(), "wal");
            assert_eq!(av_file, 2);
            assert_eq!(jlim_file, PRAGMA_JOURNAL_SIZE_LIMIT_BYTES);
            assert_eq!(cache_file, PRAGMA_CACHE_SIZE_KIB);
        }
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn migrate_v2_to_v4_preserves_v3_state_and_upgrades_auto_vacuum() {
        let dir = std::env::temp_dir().join(format!("argx-v2-to-v4-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("legacy_v2.sqlite");
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        let sample_state = r#"{"active":true,"entryPrice":2500.0,"peakEquityUsd":1234.5}"#;
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "PRAGMA auto_vacuum = NONE;
                 CREATE TABLE v3_state (id INTEGER PRIMARY KEY CHECK (id = 1), state_json TEXT NOT NULL, updated_ms INTEGER NOT NULL);
                 INSERT INTO v3_state (id, state_json, updated_ms) VALUES (1, '{\"active\":true,\"entryPrice\":2500.0,\"peakEquityUsd\":1234.5}', 999000);
                 PRAGMA user_version = 2;",
            )
            .unwrap();
            let av_before: i64 = conn.query_row("PRAGMA auto_vacuum", [], |r| r.get(0)).unwrap();
            assert_eq!(av_before, 0);
        }
        {
            let conn = open_file(&path).unwrap();
            migrate(&conn).unwrap();
            assert_eq!(schema_version(&conn).unwrap(), 4);
            let av_after: i64 = conn.query_row("PRAGMA auto_vacuum", [], |r| r.get(0)).unwrap();
            assert_eq!(av_after, 2);
            let migrated = load_pair_state_raw(&conn, "arbitrum", "ETH-USDT")
                .unwrap()
                .expect("v3_state row must migrate into pair_states");
            assert_eq!(migrated.state_json, sample_state);
            assert_eq!(migrated.updated_ms, 999_000);

            // Modify pair_states and re-run migrate() -> INSERT OR IGNORE must NOT overwrite newer data.
            save_pair_state_raw(&conn, "arbitrum", "ETH-USDT", r#"{"active":false}"#, 1_000_000)
                .unwrap();
            migrate(&conn).unwrap();
            let after_remigrate = load_pair_state_raw(&conn, "arbitrum", "ETH-USDT")
                .unwrap()
                .unwrap();
            assert_eq!(after_remigrate.state_json, r#"{"active":false}"#);
            assert_eq!(after_remigrate.updated_ms, 1_000_000);
        }
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", path.display()));
        }
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn pair_states_multi_pair_isolation() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        save_pair_state_raw(&conn, "Arbitrum", "eth-usdt", r#"{"a":1}"#, 100).unwrap();
        save_pair_state_raw(&conn, "arbitrum", "BTC-USDT", r#"{"b":2}"#, 200).unwrap();
        save_pair_state_raw(&conn, "SOLANA", "sol-usdt", r#"{"c":3}"#, 300).unwrap();

        let list = list_pair_states(&conn).unwrap();
        assert_eq!(list.len(), 3);
        assert_eq!(
            load_pair_state_raw(&conn, "arbitrum", "BTC-USDT")
                .unwrap()
                .unwrap()
                .state_json,
            r#"{"b":2}"#
        );
        assert_eq!(delete_pair_state(&conn, "arbitrum", "BTC-USDT").unwrap(), 1);
        assert_eq!(list_pair_states(&conn).unwrap().len(), 2);
    }

    fn sample_order(id: &str, client_id: &str, network: &str, pair: &str, status: &str) -> OrderRow {
        OrderRow {
            id: id.to_string(),
            client_order_id: client_id.to_string(),
            network: network.to_string(),
            pair: pair.to_string(),
            side: "BUY".to_string(),
            status: status.to_string(),
            amount_in: "1000000".to_string(),
            min_amount_out: "500000".to_string(),
            amount_out: None,
            tx_hash: None,
            fee_tier: Some(500),
            nonce: None,
            last_valid_block_height: None,
            error_code: None,
            error_message: None,
            created_ms: 1_000,
            updated_ms: 1_000,
        }
    }

    #[test]
    fn orders_partial_unique_active_index_and_cas() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();

        let o1 = sample_order("ord-1", "cid-1", "arbitrum", "ETH-USDT", "CREATED");
        insert_order(&conn, &o1).unwrap();

        // Second active order on same (network, pair) MUST fail via idx_orders_active_per_pair.
        let o2 = sample_order("ord-2", "cid-2", "arbitrum", "ETH-USDT", "QUOTED");
        assert!(insert_order(&conn, &o2).is_err());

        // Different pair on same network or different network succeeds concurrently.
        let o_btc = sample_order("ord-btc", "cid-btc", "arbitrum", "BTC-USDT", "CREATED");
        let o_sol = sample_order("ord-sol", "cid-sol", "solana", "SOL-USDT", "CREATED");
        insert_order(&conn, &o_btc).unwrap();
        insert_order(&conn, &o_sol).unwrap();

        // Stale CAS fails; valid CAS succeeds and preserves earlier fields.
        assert!(!update_order_status_cas(
            &conn,
            "ord-1",
            "QUOTED",
            "APPROVED",
            &OrderPatch::default(),
            1_100
        )
        .unwrap());
        assert!(update_order_status_cas(
            &conn,
            "ord-1",
            "CREATED",
            "CONFIRMED",
            &OrderPatch {
                tx_hash: Some("0xabc".to_string()),
                amount_out: Some("510000".to_string()),
                ..Default::default()
            },
            1_200
        )
        .unwrap());

        let got = get_order_by_client_id(&conn, "cid-1").unwrap().unwrap();
        assert_eq!(got.status, "CONFIRMED");
        assert_eq!(got.tx_hash.as_deref(), Some("0xabc"));
        assert_eq!(got.fee_tier, Some(500));

        // Now a new active order on ('arbitrum', 'ETH-USDT') is permitted.
        insert_order(&conn, &o2).unwrap();
        assert_eq!(
            get_active_order(&conn, "arbitrum", "ETH-USDT")
                .unwrap()
                .unwrap()
                .id,
            "ord-2"
        );

        // Error metadata is preserved when clear_error=false and cleared when clear_error=true.
        assert!(update_order_status_cas(
            &conn,
            "ord-2",
            "QUOTED",
            "UNKNOWN",
            &OrderPatch {
                error_code: Some("UNKNOWN_TX_STATE".to_string()),
                error_message: Some("rpc timeout".to_string()),
                ..Default::default()
            },
            1_300
        )
        .unwrap());
        let with_err = get_order(&conn, "ord-2").unwrap().unwrap();
        assert_eq!(with_err.error_code.as_deref(), Some("UNKNOWN_TX_STATE"));
        assert!(update_order_status_cas(
            &conn,
            "ord-2",
            "UNKNOWN",
            "CONFIRMING",
            &OrderPatch::default(),
            1_350
        )
        .unwrap());
        assert_eq!(
            get_order(&conn, "ord-2")
                .unwrap()
                .unwrap()
                .error_code
                .as_deref(),
            Some("UNKNOWN_TX_STATE")
        );
        assert!(update_order_status_cas(
            &conn,
            "ord-2",
            "CONFIRMING",
            "CONFIRMED",
            &OrderPatch {
                clear_error: true,
                ..Default::default()
            },
            1_400
        )
        .unwrap());
        let cleared = get_order(&conn, "ord-2").unwrap().unwrap();
        assert_eq!(cleared.error_code, None);
        assert_eq!(cleared.error_message, None);
    }

    #[test]
    fn candles_cache_without_rowid_and_20k_cap() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();

        // Verify WITHOUT ROWID via sqlite_master SQL.
        let sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='table' AND name='candles_cache'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(sql.to_ascii_uppercase().contains("WITHOUT ROWID"));

        // Reject non-finite candle.
        let bad = CachedCandle {
            ts: 1,
            open: f64::NAN,
            high: 1.0,
            low: 1.0,
            close: 1.0,
            volume: 1.0,
        };
        assert!(upsert_candles_cache(&conn, "arbitrum:ETH-USDT", "1h", &[bad]).is_err());

        // Insert 20,500 bars and verify oldest 500 are evicted leaving exactly 20,000.
        let bars: Vec<CachedCandle> = (0..20_500i64)
            .map(|i| CachedCandle {
                ts: 1_700_000_000 + i * 3600,
                open: 2000.0,
                high: 2010.0,
                low: 1990.0,
                close: 2005.0,
                volume: 100.0,
            })
            .collect();
        assert_eq!(
            upsert_candles_cache(&conn, "arbitrum:ETH-USDT", "1h", &bars).unwrap(),
            20_500
        );
        assert_eq!(
            count_candles_cache(&conn, "arbitrum:ETH-USDT", "1h").unwrap(),
            CANDLES_CACHE_MAX_BARS
        );
        let loaded = load_candles_cache(&conn, "arbitrum:ETH-USDT", "1h", 25_000).unwrap();
        assert_eq!(loaded.len(), CANDLES_CACHE_MAX_BARS);
        assert_eq!(loaded.first().unwrap().ts, 1_700_000_000 + 500 * 3600);
        assert_eq!(loaded.last().unwrap().ts, 1_700_000_000 + 20_499 * 3600);
    }

    #[test]
    fn daily_candles_cache_roundtrip_without_rowid_sorting_and_cap() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();
        // Idempotent migrate keeps existing rows/table intact.
        migrate(&conn).unwrap();

        let sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='table' AND name='daily_candles_cache'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(sql.to_ascii_uppercase().contains("WITHOUT ROWID"));
        assert!(sql.to_ascii_uppercase().contains("PRIMARY KEY (SYMBOL, TS_UTC)")
            || sql.to_ascii_uppercase().contains("PRIMARY KEY(SYMBOL, TS_UTC)")
            || sql.to_ascii_uppercase().contains("PRIMARY KEY (symbol, ts_utc)")
            || sql.to_ascii_uppercase().contains("PRIMARY KEY(symbol, ts_utc)"));
        // Verify PRIMARY KEY columns via table_info pragma (robust to SQL whitespace).
        let mut pk_cols: Vec<(i64, String)> = conn
            .prepare("PRAGMA table_info(daily_candles_cache)")
            .unwrap()
            .query_map([], |r| Ok((r.get::<_, i64>(5)?, r.get::<_, String>(1)?)))
            .unwrap()
            .filter_map(|r| r.ok())
            .filter(|(pk, _)| *pk > 0)
            .collect();
        pk_cols.sort_by_key(|(pk, _)| *pk);
        assert_eq!(
            pk_cols,
            vec![(1, "symbol".to_string()), (2, "ts_utc".to_string())],
            "PK(symbol, ts_utc)"
        );

        // Roundtrip out-of-order bars; loader sorts ascending; symbol normalized to uppercase.
        let candles = vec![
            CachedCandle { ts: 300, open: 110.0, high: 115.0, low: 105.0, close: 112.0, volume: 10.0 },
            CachedCandle { ts: 100, open: 100.0, high: 105.0, low: 95.0, close: 102.0, volume: 11.0 },
            CachedCandle { ts: 200, open: 102.0, high: 108.0, low: 101.0, close: 107.0, volume: 12.0 },
        ];
        assert_eq!(upsert_daily_candles_cache(&conn, "nvda", &candles, 1_700_000_000_000).unwrap(), 3);
        let loaded = load_daily_candles_cache(&conn, "NVDA", 100).unwrap();
        assert_eq!(loaded.len(), 3);
        assert_eq!(loaded.iter().map(|c| c.ts).collect::<Vec<_>>(), vec![100, 200, 300]);
        assert_eq!(loaded[0].close, 102.0);
        assert_eq!(loaded[2].high, 115.0);
        assert_eq!(count_daily_candles_cache(&conn, "NVDA").unwrap(), 3);

        // Upsert conflict updates OHLCV + updated_at.
        let update = vec![CachedCandle { ts: 200, open: 102.0, high: 109.0, low: 101.0, close: 108.5, volume: 13.0 }];
        upsert_daily_candles_cache(&conn, "NVDA", &update, 1_700_000_999_000).unwrap();
        let loaded = load_daily_candles_cache(&conn, "NVDA", 2).unwrap();
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded.iter().map(|c| c.ts).collect::<Vec<_>>(), vec![200, 300]);
        assert_eq!(loaded[0].close, 108.5);
        let updated_at: i64 = conn
            .query_row(
                "SELECT updated_at FROM daily_candles_cache WHERE symbol='NVDA' AND ts_utc=200",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(updated_at, 1_700_000_999_000);

        // Validation: bad candle and empty symbol rejected; other symbol isolated.
        let bad = CachedCandle { ts: 1, open: f64::NAN, high: 1.0, low: 1.0, close: 1.0, volume: 1.0 };
        assert!(upsert_daily_candles_cache(&conn, "NVDA", &[bad], 1).is_err());
        assert!(upsert_daily_candles_cache(&conn, "   ", &candles, 1).is_err());
        assert_eq!(load_daily_candles_cache(&conn, "BTC-USDT", 10).unwrap().len(), 0);

        // Cap: 3,100 bars -> keep latest DAILY_CANDLES_CACHE_MAX_BARS (>= 2,500) sorted ascending.
        let bulk: Vec<CachedCandle> = (1..=3_100i64)
            .map(|i| CachedCandle {
                ts: i,
                open: 1.0,
                high: 2.0,
                low: 0.5,
                close: 1.5,
                volume: 1.0,
            })
            .collect();
        assert_eq!(upsert_daily_candles_cache(&conn, "BTC-USDT", &bulk, 42).unwrap(), 3_100);
        assert!(DAILY_CANDLES_CACHE_MAX_BARS >= 2_500);
        assert_eq!(
            count_daily_candles_cache(&conn, "BTC-USDT").unwrap(),
            DAILY_CANDLES_CACHE_MAX_BARS
        );
        let all = load_daily_candles_cache(&conn, "BTC-USDT", 10_000).unwrap();
        assert_eq!(all.len(), DAILY_CANDLES_CACHE_MAX_BARS);
        assert_eq!(all.first().unwrap().ts, 101);
        assert_eq!(all.last().unwrap().ts, 3_100);
        let tail = load_daily_candles_cache(&conn, "BTC-USDT", 3).unwrap();
        assert_eq!(tail.iter().map(|c| c.ts).collect::<Vec<_>>(), vec![3_098, 3_099, 3_100]);
        // Existing NVDA rows untouched by BTC cap.
        assert_eq!(count_daily_candles_cache(&conn, "NVDA").unwrap(), 3);
    }

    #[test]
    fn runtime_config_and_wfo_runs_crud() {
        let conn = open_in_memory().unwrap();
        migrate(&conn).unwrap();

        assert!(set_runtime_config(&conn, "bad", "{not-json", 10).is_err());
        set_runtime_config(&conn, "v4.targetVolPct", "18.5", 100).unwrap();
        set_runtime_config(&conn, "v4.jitoEnabled", "false", 101).unwrap();
        assert_eq!(
            get_runtime_config(&conn, "v4.targetVolPct")
                .unwrap()
                .unwrap()
                .value_json,
            "18.5"
        );
        assert_eq!(list_runtime_config(&conn).unwrap().len(), 2);
        assert_eq!(delete_runtime_config(&conn, "v4.jitoEnabled").unwrap(), 1);

        let r1 = WfoRunRow {
            job_id: "wfo-1".to_string(),
            pair: "eth-usdt".to_string(),
            status: "RUNNING".to_string(),
            params_json: r#"{"bars":8760}"#.to_string(),
            result_json: None,
            error: None,
            created_ms: 1_000,
            updated_ms: 1_000,
        };
        insert_wfo_run(&conn, &r1).unwrap();
        update_wfo_run(
            &conn,
            "wfo-1",
            "COMPLETED",
            Some(r#"{"dsr":0.99}"#),
            None,
            2_000,
        )
        .unwrap();
        let got = get_wfo_run(&conn, "wfo-1").unwrap().unwrap();
        assert_eq!(got.pair, "ETH-USDT");
        assert_eq!(got.status, "COMPLETED");
        assert_eq!(got.result_json.as_deref(), Some(r#"{"dsr":0.99}"#));
        assert_eq!(list_wfo_runs(&conn, 10).unwrap().len(), 1);
    }

    #[test]
    fn cycles_multi_pair_index_migration_and_order_patch_min_amount_out() {
        let conn = open_in_memory().unwrap();
        // Simulate legacy DB with global single-OPEN index on cycles(state)
        conn.execute_batch(
            "CREATE TABLE cycles (
               cycle_id TEXT PRIMARY KEY,
               symbol TEXT NOT NULL,
               opened_ms INTEGER,
               closed_ms INTEGER,
               state TEXT NOT NULL
             );
             CREATE UNIQUE INDEX idx_cycles_single_open ON cycles(state) WHERE state = 'OPEN';",
        )
        .unwrap();

        migrate(&conn).unwrap();
        assert_eq!(schema_version(&conn).unwrap(), SCHEMA_VERSION);

        let idx_sql: String = conn
            .query_row(
                "SELECT sql FROM sqlite_master WHERE type='index' AND name='idx_cycles_single_open'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            idx_sql.contains("symbol"),
            "migrated idx_cycles_single_open must scope by symbol: {idx_sql}"
        );

        // Distinct pairs can hold concurrent OPEN cycles, while duplicate same-pair OPEN fails
        open_cycle(&conn, "cyc-eth-1", "ETH-USDT", 100).unwrap();
        open_cycle(&conn, "cyc-btc-1", "BTC-USDT", 101).unwrap();
        assert!(open_cycle(&conn, "cyc-eth-2", "ETH-USDT", 102).is_err());

        // OrderPatch::min_amount_out persists on CAS transition
        let ord = sample_order("ord-m", "cid-m", "arbitrum", "ETH-USDT", "CREATED");
        insert_order(&conn, &ord).unwrap();
        let patched = update_order_status_cas(
            &conn,
            "ord-m",
            "CREATED",
            "QUOTED",
            &OrderPatch {
                min_amount_out: Some("99500000000000000".to_string()),
                amount_out: Some("100000000000000000".to_string()),
                ..Default::default()
            },
            2_000,
        )
        .unwrap();
        assert!(patched);
        let row = get_order(&conn, "ord-m").unwrap().unwrap();
        assert_eq!(row.min_amount_out, "99500000000000000");
        assert_eq!(row.amount_out.as_deref(), Some("100000000000000000"));
    }

    #[test]
    fn open_file_applies_wal_synchronous_busy_timeout_foreign_keys() {
        let dir = std::env::temp_dir().join(format!("argx-v4-pragma-all-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("all_pragmas.sqlite");
        {
            let conn = open_file(&path).unwrap();
            let journal: String = conn
                .query_row("PRAGMA journal_mode", [], |r| r.get(0))
                .unwrap();
            let synchronous: i64 = conn
                .query_row("PRAGMA synchronous", [], |r| r.get(0))
                .unwrap();
            let busy_timeout: i64 = conn
                .query_row("PRAGMA busy_timeout", [], |r| r.get(0))
                .unwrap();
            let foreign_keys: i64 = conn
                .query_row("PRAGMA foreign_keys", [], |r| r.get(0))
                .unwrap();
            assert_eq!(journal.to_ascii_lowercase(), "wal");
            assert_eq!(synchronous, 1, "PRAGMA synchronous = NORMAL (1)");
            assert_eq!(busy_timeout, 5_000, "PRAGMA busy_timeout = 5000ms");
            assert_eq!(foreign_keys, 1, "PRAGMA foreign_keys = ON");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_checkpoint_rejects_busy_and_never_copies_uncheckpointed_db() {
        let dir = std::env::temp_dir().join(format!("argx-v4-backup-busy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db_path = dir.join("argx.db");
        let conn = open_file(&db_path).unwrap();
        migrate(&conn).unwrap();
        insert_event(&conn, 1, "pre_backup_event", "{}").unwrap();

        // Reader giữ snapshot cũ ⇒ WAL có frame mới nhưng chưa thể checkpoint TRUNCATE.
        let reader = Connection::open(&db_path).unwrap();
        reader.busy_timeout(Duration::from_millis(0)).unwrap();
        reader.execute_batch("begin").unwrap();
        let _: i64 = reader
            .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
            .unwrap();
        insert_event(&conn, 2, "post_backup_event", "{}").unwrap();

        // Fail-fast trong test (không chờ BUSY_TIMEOUT 5 giây).
        conn.busy_timeout(Duration::from_millis(0)).unwrap();
        let err = checkpoint_wal_truncate(&conn).unwrap_err();
        assert!(
            err.to_ascii_lowercase().contains("backup_wal_checkpoint_busy"),
            "{err}"
        );

        let tmp = dir.join("fallback-copy.db");
        let copy_err = copy_db_after_checkpoint(&conn, &db_path, &tmp, "forced-fallback").unwrap_err();
        assert!(
            copy_err
                .to_ascii_lowercase()
                .contains("backup_wal_checkpoint_busy"),
            "{copy_err}"
        );
        assert!(
            !tmp.exists(),
            "không được copy DB khi wal_checkpoint(TRUNCATE) busy"
        );

        // Nhả reader ⇒ checkpoint thành công; bản copy phải chứa cả dữ liệu mới trong WAL.
        reader.execute_batch("rollback").unwrap();
        drop(reader);
        checkpoint_wal_truncate(&conn).unwrap();
        copy_db_after_checkpoint(&conn, &db_path, &tmp, "forced-fallback").unwrap();
        assert!(tmp.is_file());
        let copy = Connection::open(&tmp).unwrap();
        let n: i64 = copy
            .query_row("SELECT COUNT(*) FROM events", [], |r| r.get(0))
            .unwrap();
        assert_eq!(n, 2, "backup fallback phải chứa dữ liệu mới nhất sau checkpoint");

        drop(copy);
        drop(conn);
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", tmp.display()));
            let _ = std::fs::remove_file(format!("{}{suffix}", db_path.display()));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn backup_database_rotates_to_7_newest_and_is_safe_without_file() {
        let dir = std::env::temp_dir().join(format!("argx-v4-backup-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let data_dir = dir.join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let db_path = data_dir.join("argx.db");

        // Không có file DB ⇒ Ok(None), không tạo backup rỗng, không panic.
        let missing = backup_database(&dir.join("missing.db"), &data_dir, 1_704_067_200_000).unwrap();
        assert!(missing.is_none());
        assert!(!data_dir.join(BACKUP_DIR_NAME).exists());

        {
            let conn = open_file(&db_path).unwrap();
            migrate(&conn).unwrap();
            insert_event(&conn, 123, "RECOVERY_GATE", r#"{"ok":true}"#).unwrap();
        }

        let day_ms = 86_400_000_i64;
        let base_ms = 1_704_067_200_000_i64; // 2024-01-01 00:00 UTC
        assert_eq!(utc_date_compact(base_ms + 12 * 3_600_000), "20240101");
        for i in 0..9i64 {
            let now_ms = base_ms + i * day_ms + 12 * 3_600_000;
            let dest = backup_database(&db_path, &data_dir, now_ms)
                .unwrap()
                .expect("phải tạo backup");
            let expected_name = format!("argx-{}.db", utc_date_compact(now_ms));
            assert_eq!(dest.file_name().unwrap().to_str().unwrap(), expected_name);
            assert!(dest.is_file(), "backup {expected_name} phải tồn tại");
        }

        let backup_dir = data_dir.join(BACKUP_DIR_NAME);
        let mut names: Vec<String> = std::fs::read_dir(&backup_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter_map(|e| e.file_name().to_str().map(str::to_string))
            .filter(|n| n.ends_with(".db"))
            .collect();
        names.sort();
        assert_eq!(names.len(), BACKUP_KEEP_MAX, "chỉ giữ tối đa 7 bản: {names:?}");
        assert_eq!(
            names,
            vec![
                "argx-20240103.db",
                "argx-20240104.db",
                "argx-20240105.db",
                "argx-20240106.db",
                "argx-20240107.db",
                "argx-20240108.db",
                "argx-20240109.db",
            ]
        );

        // Backup mới nhất mở được, có dữ liệu đã ghi trước đó.
        {
            let conn = open_file(&backup_dir.join("argx-20240109.db")).unwrap();
            let n: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM events WHERE event = 'RECOVERY_GATE'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(n, 1, "backup phải chứa dữ liệu DB tại thời điểm backup");
        }

        // Cùng ngày backup lại ⇒ ghi đè, vẫn giữ đúng 7 bản.
        let same_day = backup_database(&db_path, &data_dir, base_ms + 8 * day_ms + 18 * 3_600_000)
            .unwrap()
            .unwrap();
        assert_eq!(same_day.file_name().unwrap().to_str().unwrap(), "argx-20240109.db");
        let count = std::fs::read_dir(&backup_dir)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| {
                e.file_name()
                    .to_str()
                    .is_some_and(|n| backup_day_from_name(n).is_some())
            })
            .count();
        assert_eq!(count, BACKUP_KEEP_MAX);

        let _ = std::fs::remove_dir_all(&dir);
    }
}
