import type { DatabaseSync } from 'node:sqlite';
import type * as NodeSqlite from 'node:sqlite';
import { createRequire } from 'node:module';
import { mkdirSync } from 'node:fs';
import { dirname } from 'node:path';

/**
 * Nạp `node:sqlite` **LƯỜI** (chỉ khi thật sự mở DB).
 *
 * Vì sao: Node phát `ExperimentalWarning: SQLite is an experimental feature…` ra **stderr ngay khi module được
 * NẠP** (không phải khi mở DB — đã đo: `node --input-type=module -e "import 'node:sqlite'"` là có cảnh báo).
 * `paper.ts` nạp `db.ts` tĩnh, nên TRƯỚC bản sửa này mọi nhánh CLI — kể cả `--help` và lỗi cấu hình, tức
 * những nhánh chưa từng mở DB — đều in cảnh báo ⇒ phá bất biến **"stderr phải TRỐNG"** (§134 + B2: không có
 * đầu ra nào thoát khỏi logger/một-cửa) và làm ồn log người vận hành.
 *
 * Kiểu chỉ `import type` (bị xoá lúc biên dịch) nên KHÔNG kéo module vào; constructor lấy qua `createRequire`
 * trong `openDb`. Giữ nguyên hành vi đồng bộ (không biến `openDb` thành async).
 */
const nodeRequire = createRequire(import.meta.url);
let sqliteModule: typeof NodeSqlite | null = null;
function requireSqlite(): typeof NodeSqlite {
  sqliteModule ??= nodeRequire('node:sqlite') as typeof NodeSqlite;
  return sqliteModule;
}

/**
 * Lớp SQLite (§119, §120). Dùng `node:sqlite` có sẵn của Node >= 22.5
 * (xem SPEC_CONFLICTS.md: lệch so với D1 là better-sqlite3 - cùng engine SQLite, bỏ được
 *  bước biên dịch native trên Node 26).
 *
 * Bất biến:
 *  - WAL + synchronous=NORMAL (bền vừa đủ, nhanh hơn cho bot 1 tiến trình)
 *  - Ràng buộc UNIQUE trên intent_id / cycle_id / execution_id / tx_hash (§87, §120)
 *  - Mọi thay đổi trạng thái quan trọng đi qua transaction
 */

export type Db = DatabaseSync;

export interface OpenDbOptions {
  readonly path: string;
  readonly busyTimeoutMs?: number;
}

export function openDb(opts: OpenDbOptions): Db {
  const dir = dirname(opts.path);
  if (dir && dir !== '.' && dir !== '') mkdirSync(dir, { recursive: true });
  const db = new (requireSqlite().DatabaseSync)(opts.path);
  db.exec('PRAGMA journal_mode = WAL');
  db.exec('PRAGMA synchronous = NORMAL');
  db.exec(`PRAGMA busy_timeout = ${opts.busyTimeoutMs ?? 5000}`);
  db.exec('PRAGMA foreign_keys = ON');
  migrate(db);
  return db;
}

/**
 * Phiên bản schema. **v2 (P9 §4)**: thêm bảng `trades` — sổ lệnh kiểu MetaMask cần SỐ TIỀN
 * (lượng vào/ra, giá khớp, USD, phí pool, gas, PnL ròng), thứ mà `cycles`/`txs` của §119 KHÔNG có.
 * `migrate()` là `CREATE TABLE IF NOT EXISTS` nên DB cũ lên v2 mà không mất hàng nào.
 */
export const SCHEMA_VERSION = 2;

export function migrate(db: Db): void {
  db.exec(`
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
    -- vào/ra, giá khớp, USD, phí pool, gas ⇒ dashboard không thể hiện được số tiền nào (§4 đã nói
    -- sổ lệnh đọc cycles, trades, txs). Không có hàng nào bị bịa: hàng chỉ sinh khi sổ ảo THẬT SỰ
    -- khớp một vế (PAPER: khớp trên sổ ảo §134 — không ký, không phát).
    CREATE TABLE IF NOT EXISTS trades (
      trade_id          TEXT PRIMARY KEY,
      cycle_id          TEXT,
      intent_id         TEXT,
      tx_hash           TEXT,
      side              TEXT NOT NULL,       -- BUY | SELL | EXIT
      at_ms             INTEGER NOT NULL,
      amount_in         TEXT,                -- RAW (đơn vị nhỏ nhất) của token VÀO
      amount_out        TEXT,                -- RAW của token RA
      amount_in_symbol  TEXT,                -- nhãn token vào (USDT0/WETH)
      amount_out_symbol TEXT,                -- nhãn token ra
      fill_price_usd    REAL,                -- giá khớp của vế (USD/WETH) — giá sổ ảo dùng
      value_usd         REAL,                -- giá trị USD của vế
      pool_fee_bps      REAL,                -- chi phí phía quote theo §61 (impact + 1/2 phí pool)
      gas_usd           REAL,                -- gas của vế (§63, CÙNG mô hình với ngưỡng §61)
      realized_pnl_usd  REAL,                -- PnL RÒNG của vòng lệnh (§61 netPnlUsd); vế BUY được
                                             -- cập nhật khi vòng lệnh đóng (xem setTradeRealizedPnl)
      mode              TEXT NOT NULL,       -- PAPER | LIVE — nguồn của số
      note              TEXT
    );

    CREATE INDEX IF NOT EXISTS idx_txs_state ON txs(state);
    CREATE INDEX IF NOT EXISTS idx_route_costs_at ON route_costs(at_ms);
    CREATE INDEX IF NOT EXISTS idx_trades_at ON trades(at_ms);
    CREATE INDEX IF NOT EXISTS idx_trades_cycle ON trades(cycle_id);

    -- B8 FIX (review P4): "1 vị thế = 1 cycle" là RÀNG BUỘC của DB, không chỉ là comment.
    -- Partial UNIQUE index: tối đa MỘT hàng cycles ở trạng thái OPEN (bot chỉ có 1 cặp giao dịch).
    CREATE UNIQUE INDEX IF NOT EXISTS idx_cycles_single_open ON cycles(state) WHERE state = 'OPEN';
  `);
  db.prepare('INSERT OR REPLACE INTO schema_meta (k, v) VALUES (?, ?)').run('version', String(SCHEMA_VERSION));
}

/** Ghi intent; trả false nếu đã tồn tại (chống trùng, không ném lỗi). */
export function recordIntent(
  db: Db,
  intentId: string,
  intentType: string,
  state: string,
  nowMs = Date.now()
): boolean {
  const res = db
    .prepare('INSERT OR IGNORE INTO intents (intent_id, created_ms, intent_type, state) VALUES (?, ?, ?, ?)')
    .run(intentId, nowMs, intentType, state);
  return Number(res.changes) === 1;
}

/** Ghi tx với ràng buộc UNIQUE tx_hash; trả false nếu tx đã được ghi. */
export function recordTx(
  db: Db,
  txHash: string,
  intentId: string | null,
  nonce: number | null,
  state: string,
  nowMs = Date.now()
): boolean {
  const res = db
    .prepare('INSERT OR IGNORE INTO txs (tx_hash, intent_id, nonce, state, created_ms) VALUES (?, ?, ?, ?, ?)')
    .run(txHash, intentId, nonce, state, nowMs);
  return Number(res.changes) === 1;
}

/** Đổi trạng thái một giao dịch đã ghi (phục hồi sau restart). */
export function updateTxState(db: Db, txHash: string, state: string): void {
  db.prepare('UPDATE txs SET state = ? WHERE tx_hash = ?').run(state, txHash);
}

/* ───────────────────────── §4 — bảng `trades` (số tiền của sổ lệnh) ───────────────────────── */

/**
 * Một vế ĐÃ KHỚP của sổ lệnh (§4). Mọi trường TIỀN đều `number | null`: `null` = chưa đo được
 * (ví dụ vị thế còn mở ⇒ chưa có PnL thực hiện) — KHÔNG bao giờ điền `0` thay cho "chưa biết".
 */
export interface TradeRecord {
  readonly tradeId: string;
  readonly cycleId: string | null;
  readonly intentId: string | null;
  readonly txHash: string | null;
  readonly side: 'BUY' | 'SELL' | 'EXIT';
  readonly atMs: number;
  /** RAW (đơn vị nhỏ nhất) của token vào — chuỗi bigint, không bao giờ qua `number`. */
  readonly amountInRaw: bigint | null;
  readonly amountOutRaw: bigint | null;
  readonly amountInSymbol: string | null;
  readonly amountOutSymbol: string | null;
  readonly fillPriceUsd: number | null;
  readonly valueUsd: number | null;
  readonly poolFeeBps: number | null;
  readonly gasUsd: number | null;
  readonly realizedPnlUsd: number | null;
  /** `PAPER` | `LIVE` — nguồn của các con số trên hàng này. */
  readonly mode: string;
  readonly note: string | null;
}

/** Ghi một vế đã khớp; trả `false` nếu `trade_id` đã có (chống ghi trùng, KHÔNG ném). */
export function recordTrade(db: Db, t: TradeRecord): boolean {
  const res = db
    .prepare(
      `INSERT OR IGNORE INTO trades (
         trade_id, cycle_id, intent_id, tx_hash, side, at_ms,
         amount_in, amount_out, amount_in_symbol, amount_out_symbol,
         fill_price_usd, value_usd, pool_fee_bps, gas_usd, realized_pnl_usd, mode, note
       ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`
    )
    .run(
      t.tradeId,
      t.cycleId,
      t.intentId,
      t.txHash,
      t.side,
      t.atMs,
      t.amountInRaw === null ? null : t.amountInRaw.toString(),
      t.amountOutRaw === null ? null : t.amountOutRaw.toString(),
      t.amountInSymbol,
      t.amountOutSymbol,
      t.fillPriceUsd,
      t.valueUsd,
      t.poolFeeBps,
      t.gasUsd,
      t.realizedPnlUsd,
      t.mode,
      t.note
    );
  return Number(res.changes) === 1;
}

/**
 * Ghi PnL RÒNG của vòng lệnh lên MỌI vế của chu kỳ đó (vế BUY mở trước, vế EXIT đóng sau):
 * PnL chỉ ĐO ĐƯỢC khi vòng lệnh đóng, nên đây là bước cập nhật — không phải suy diễn.
 * Trả số hàng đã cập nhật.
 */
export function setTradeRealizedPnl(db: Db, cycleId: string, realizedPnlUsd: number): number {
  const res = db
    .prepare('UPDATE trades SET realized_pnl_usd = ? WHERE cycle_id = ?')
    .run(realizedPnlUsd, cycleId);
  return Number(res.changes);
}

export function pushRouteCost(db: Db, expectedCostBps: number, routing: string, nowMs = Date.now()): void {
  db.prepare('INSERT INTO route_costs (at_ms, expected_cost_bps, routing) VALUES (?, ?, ?)').run(
    nowMs,
    expectedCostBps,
    routing
  );
}

/** N chi phí gần nhất (cũ -> mới) để nạp vào RouteCostWindow. */
export function recentRouteCosts(db: Db, limit: number): number[] {
  const rows = db
    .prepare('SELECT expected_cost_bps AS bps FROM route_costs ORDER BY at_ms DESC, id DESC LIMIT ?')
    .all(limit) as { bps: number }[];
  return rows.map((r) => r.bps).reverse();
}

/** Chạy một hàm trong transaction; rollback nếu ném lỗi. */
export function inTransaction<T>(db: Db, fn: () => T): T {
  db.exec('BEGIN IMMEDIATE');
  try {
    const out = fn();
    db.exec('COMMIT');
    return out;
  } catch (err) {
    db.exec('ROLLBACK');
    throw err;
  }
}
