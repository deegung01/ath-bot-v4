/**
 * P8-1 — NGUỒN ĐỌC của dashboard: báo cáo lượt chạy (`paper-summary.json`) + SQLite **CHỈ-ĐỌC**.
 *
 * Bất biến:
 *  - **KHÔNG BAO GIỜ dùng `src/db/db.ts::openDb`** ở đây: nó chạy `migrate()` (GHI schema) — dashboard
 *    là bên ĐỌC, không được ghi vào ký ức của bot. Ta mở `node:sqlite` với `{ readOnly: true }`, nên
 *    mọi lệnh ghi sẽ bị SQLite từ chối ở tầng engine (test khoá điều này).
 *  - Hỏng/thiếu nguồn ⇒ trả `null` + `note` (KHÔNG ném ở thời điểm request, KHÔNG bịa số 0).
 *  - Hàm parse báo cáo là THUẦN (`parseReportSummary`) ⇒ test được không cần file.
 */
import { readFileSync } from 'node:fs';
import { DatabaseSync } from 'node:sqlite';
import { z } from 'zod';
import type { CycleRow, TradeRow } from './types.js';

/** Một quyết định của một chu kỳ trong báo cáo (chỉ lấy trường cần cho §108). */
const reportCycleSchema = z.object({
  atMs: z.number().optional(),
  cycleId: z.string().optional(),
  reason: z.string(),
  intentType: z.string().nullish()
});

/**
 * Hình dạng TỐI THIỂU của `paper-summary.json` (`PaperCliReport` của `src/cli/paper.ts`).
 * Mọi trường tuỳ chọn: báo cáo do lượt chạy khác phiên bản tạo ra vẫn đọc được, thiếu thì `null`.
 */
export const reportSummarySchema = z.object({
  mode: z.string(),
  runId: z.string().optional(),
  startedAtMs: z.number().optional(),
  finishedAtMs: z.number().optional(),
  stoppedBy: z.string().optional(),
  cyclesRun: z.number().optional(),
  decisions: z.record(z.string(), z.number()).optional(),
  alerts: z.number().optional(),
  alertCodes: z.record(z.string(), z.number()).optional(),
  wroteCycles: z.number().optional(),
  initialEquityUsd: z.number().optional(),
  finalEquityUsd: z.number().optional(),
  trades: z.number().optional(),
  wins: z.number().optional(),
  losses: z.number().optional(),
  cycles: z.array(reportCycleSchema).optional()
});

export type ReportSummary = z.infer<typeof reportSummarySchema>;

/** Parse báo cáo từ chuỗi JSON. Trả `null` khi JSON hỏng/không đúng hình dạng (không ném). */
export function parseReportSummary(text: string): ReportSummary | null {
  let raw: unknown;
  try {
    raw = JSON.parse(text);
  } catch {
    return null;
  }
  const parsed = reportSummarySchema.safeParse(raw);
  return parsed.success ? parsed.data : null;
}

export interface ReportRead {
  readonly report: ReportSummary | null;
  readonly note: string | null;
}

/** Đọc báo cáo từ đĩa. Thiếu file/hỏng ⇒ `{ report: null, note: '<lý do>' }`. */
export function readReport(path: string): ReportRead {
  let text: string;
  try {
    text = readFileSync(path, 'utf8');
  } catch (err) {
    return { report: null, note: `report_unreadable: ${(err as Error).name} (${path})` };
  }
  const report = parseReportSummary(text);
  return report === null
    ? { report: null, note: `report_invalid_json_or_shape: ${path}` }
    : { report, note: null };
}

export interface PendingTxRow {
  readonly txHash: string;
  readonly intentId: string | null;
  readonly nonce: number | null;
  readonly state: string;
}

/** Ảnh chụp SQLite chỉ-đọc cho dashboard. */
export interface DbSnapshot {
  readonly cycles: readonly CycleRow[];
  readonly closedCycles: readonly TradeRow[];
  /** Vế đã khớp của sổ lệnh (§4). Rỗng khi DB cũ CHƯA có bảng `trades` (xem `tradesNote`). */
  readonly trades: readonly TradeRecordRow[];
  readonly tradesNote: string | null;
  readonly cyclesTotal: number;
  readonly pendingTxCount: number;
  readonly pending: readonly PendingTxRow[];
}

export interface DbRead {
  readonly snapshot: DbSnapshot | null;
  readonly note: string | null;
}

function asRows(value: unknown): Array<Record<string, unknown>> {
  return Array.isArray(value) ? (value as Array<Record<string, unknown>>) : [];
}

function numOrNull(v: unknown): number | null {
  return typeof v === 'number' && Number.isFinite(v) ? v : null;
}

function strOrNull(v: unknown): string | null {
  return typeof v === 'string' ? v : null;
}

function countOf(db: DatabaseSync, sql: string): number {
  const row = asRows(db.prepare(sql).all())[0];
  const n = row === undefined ? null : numOrNull(row['n']);
  return n ?? 0;
}

/* ─────────────────── P8-5: đọc CHỈ-ĐỌC cho sổ lệnh + đếm hoạt động (§4/§6 spec) ─────────────────── */

/** Một ý định trong bảng `intents` (mã §108 nằm ở `state`; loại ở `intent_type`). */
export interface IntentRow {
  readonly intentId: string;
  readonly createdMs: number;
  readonly intentType: string;
  readonly state: string;
}

/** Một hàng tx ĐÃ PHÁT (bảng `txs`) — kèm tx hash để bấm ra explorer. */
export interface RawTxRow {
  readonly txHash: string;
  readonly intentId: string | null;
  readonly nonce: number | null;
  readonly state: string;
  readonly createdMs: number;
}

/**
 * Một hàng của bảng `trades` (§4 — vế ĐÃ KHỚP: lượng vào/ra, giá khớp, USD, phí pool, gas, PnL ròng).
 * `null` = chưa đo được (ví dụ vị thế còn mở) — KHÔNG bao giờ là `0` giả.
 */
export interface TradeRecordRow {
  readonly tradeId: string;
  readonly cycleId: string | null;
  readonly intentId: string | null;
  readonly txHash: string | null;
  readonly side: string;
  readonly atMs: number;
  readonly amountIn: string | null;
  readonly amountOut: string | null;
  readonly amountInSymbol: string | null;
  readonly amountOutSymbol: string | null;
  readonly fillPriceUsd: number | null;
  readonly valueUsd: number | null;
  readonly poolFeeBps: number | null;
  readonly gasUsd: number | null;
  readonly realizedPnlUsd: number | null;
  readonly mode: string;
  readonly note: string | null;
}

/** Ảnh chụp CHỈ-ĐỌC phục vụ `/api/ledger` + đếm hoạt động 24h cho `/api/market`. */
export interface LedgerRawSnapshot {
  readonly cycles: readonly CycleRow[];
  readonly intents: readonly IntentRow[];
  readonly txs: readonly RawTxRow[];
  /** Vế đã khớp của sổ lệnh (§4). Rỗng khi DB cũ CHƯA có bảng `trades` (xem `tradesNote`). */
  readonly trades: readonly TradeRecordRow[];
  /** Lý do KHÔNG đọc được bảng `trades` (thường là DB schema cũ chưa có bảng) — `null` khi đọc tốt. */
  readonly tradesNote: string | null;
  readonly cyclesTotal: number;
  readonly txsTotal: number;
  readonly pendingTxCount: number;
}

export interface LedgerRawRead {
  readonly snapshot: LedgerRawSnapshot | null;
  readonly note: string | null;
}

/**
 * Mở `dbPath` **CHỈ-ĐỌC** và đọc `cycles`/`intents`/`txs` cho sổ lệnh. Cùng luật với `readDbSnapshot`:
 * KHÔNG `openDb` (không `migrate()`), KHÔNG ghi, thiếu/hỏng ⇒ `snapshot: null` + `note`.
 */
export function readLedgerRaw(dbPath: string, limit: number): LedgerRawRead {
  let db: DatabaseSync;
  try {
    db = new DatabaseSync(dbPath, { readOnly: true });
  } catch (err) {
    return { snapshot: null, note: `db_unavailable: ${(err as Error).name} (${dbPath})` };
  }
  try {
    const cycles = asRows(
      db
        .prepare(
          'SELECT cycle_id, symbol, opened_ms, closed_ms, state FROM cycles ORDER BY COALESCE(closed_ms, opened_ms, 0) DESC, cycle_id DESC LIMIT ?'
        )
        .all(limit)
    ).map(
      (r): CycleRow => ({
        cycleId: strOrNull(r['cycle_id']) ?? '',
        symbol: strOrNull(r['symbol']) ?? '',
        openedMs: numOrNull(r['opened_ms']),
        closedMs: numOrNull(r['closed_ms']),
        state: strOrNull(r['state']) ?? ''
      })
    );
    const intents = asRows(
      db.prepare('SELECT intent_id, created_ms, intent_type, state FROM intents ORDER BY created_ms DESC LIMIT ?').all(limit)
    ).map(
      (r): IntentRow => ({
        intentId: strOrNull(r['intent_id']) ?? '',
        createdMs: numOrNull(r['created_ms']) ?? 0,
        intentType: strOrNull(r['intent_type']) ?? '',
        state: strOrNull(r['state']) ?? ''
      })
    );
    const txs = asRows(
      db.prepare('SELECT tx_hash, intent_id, nonce, state, created_ms FROM txs ORDER BY created_ms DESC LIMIT ?').all(limit)
    ).map(
      (r): RawTxRow => ({
        txHash: strOrNull(r['tx_hash']) ?? '',
        intentId: strOrNull(r['intent_id']),
        nonce: numOrNull(r['nonce']),
        state: strOrNull(r['state']) ?? '',
        createdMs: numOrNull(r['created_ms']) ?? 0
      })
    );
    /**
     * Bảng `trades` được đọc RIÊNG và lỗi ở đây KHÔNG làm hỏng cả ảnh chụp: DB do bản bot cũ ghi
     * (schema v1) chưa có bảng này ⇒ vẫn phải hiện được sổ lệnh từ `cycles`/`txs` + nói RÕ lý do
     * vắng số tiền (thay vì 500 hay im lặng).
     */
    let trades: TradeRecordRow[] = [];
    let tradesNote: string | null = null;
    try {
      trades = asRows(
        db
          .prepare(
            `SELECT trade_id, cycle_id, intent_id, tx_hash, side, at_ms, amount_in, amount_out,
                    amount_in_symbol, amount_out_symbol, fill_price_usd, value_usd, pool_fee_bps,
                    gas_usd, realized_pnl_usd, mode, note
             FROM trades ORDER BY at_ms DESC LIMIT ?`
          )
          .all(limit)
      ).map(
        (r): TradeRecordRow => ({
          tradeId: strOrNull(r['trade_id']) ?? '',
          cycleId: strOrNull(r['cycle_id']),
          intentId: strOrNull(r['intent_id']),
          txHash: strOrNull(r['tx_hash']),
          side: strOrNull(r['side']) ?? '',
          atMs: numOrNull(r['at_ms']) ?? 0,
          amountIn: strOrNull(r['amount_in']),
          amountOut: strOrNull(r['amount_out']),
          amountInSymbol: strOrNull(r['amount_in_symbol']),
          amountOutSymbol: strOrNull(r['amount_out_symbol']),
          fillPriceUsd: numOrNull(r['fill_price_usd']),
          valueUsd: numOrNull(r['value_usd']),
          poolFeeBps: numOrNull(r['pool_fee_bps']),
          gasUsd: numOrNull(r['gas_usd']),
          realizedPnlUsd: numOrNull(r['realized_pnl_usd']),
          mode: strOrNull(r['mode']) ?? '',
          note: strOrNull(r['note'])
        })
      );
    } catch (err) {
      tradesNote = `trades_unreadable: ${(err as Error).name} (bảng \`trades\` §4 chưa có trong DB này ⇒ 6 cột tiền để trống)`;
    }
    return {
      snapshot: {
        cycles,
        intents,
        txs,
        trades,
        tradesNote,
        cyclesTotal: countOf(db, 'SELECT COUNT(*) AS n FROM cycles'),
        txsTotal: countOf(db, 'SELECT COUNT(*) AS n FROM txs'),
        pendingTxCount: countOf(db, "SELECT COUNT(*) AS n FROM txs WHERE state IN ('PENDING','BROADCAST','UNKNOWN')")
      },
      note: null
    };
  } catch (err) {
    return { snapshot: null, note: `db_read_failed: ${(err as Error).name} (${dbPath})` };
  } finally {
    try {
      db.close();
    } catch {
      /* đóng lỗi không làm hỏng câu trả lời */
    }
  }
}

/** Số chu kỳ + số tx MỞ/GHI trong một cửa sổ thời gian (cho khối KL24h của §6). */
export interface ActivityCounts {
  readonly cyclesInWindow: number | null;
  readonly txsInWindow: number | null;
  readonly cyclesTotal: number | null;
}

/** Đếm hoạt động trong `[sinceMs, ∞)` — CHỈ-ĐỌC, thiếu DB ⇒ mọi trường `null` (không hiện 0 giả). */
export function readActivityCounts(dbPath: string, sinceMs: number): ActivityCounts {
  let db: DatabaseSync;
  try {
    db = new DatabaseSync(dbPath, { readOnly: true });
  } catch {
    return { cyclesInWindow: null, txsInWindow: null, cyclesTotal: null };
  }
  try {
    const cyclesRow = asRows(
      db.prepare('SELECT COUNT(*) AS n FROM cycles WHERE COALESCE(opened_ms, closed_ms, 0) >= ?').all(sinceMs)
    )[0];
    const txsRow = asRows(db.prepare('SELECT COUNT(*) AS n FROM txs WHERE created_ms >= ?').all(sinceMs))[0];
    const totalRow = asRows(db.prepare('SELECT COUNT(*) AS n FROM cycles').all())[0];
    return {
      cyclesInWindow: cyclesRow === undefined ? null : numOrNull(cyclesRow['n']),
      txsInWindow: txsRow === undefined ? null : numOrNull(txsRow['n']),
      cyclesTotal: totalRow === undefined ? null : numOrNull(totalRow['n'])
    };
  } catch {
    return { cyclesInWindow: null, txsInWindow: null, cyclesTotal: null };
  } finally {
    try {
      db.close();
    } catch {
      /* ignore */
    }
  }
}

/**
 * Mở `dbPath` **chỉ-đọc** và đọc các hàng cần cho `/api/cycles`, `/api/trades`, `PENDING_TX`.
 * `limit` được kẹp ở `[1, 500]` bởi tầng gọi; ở đây chỉ bind tham số.
 */
export function readDbSnapshot(dbPath: string, limit: number): DbRead {
  let db: DatabaseSync;
  try {
    db = new DatabaseSync(dbPath, { readOnly: true });
  } catch (err) {
    return { snapshot: null, note: `db_unavailable: ${(err as Error).name} (${dbPath})` };
  }
  try {
    const cycles = asRows(
      db
        .prepare(
          'SELECT cycle_id, symbol, opened_ms, closed_ms, state FROM cycles ORDER BY COALESCE(opened_ms, 0) DESC, cycle_id DESC LIMIT ?'
        )
        .all(limit)
    ).map(
      (r): CycleRow => ({
        cycleId: strOrNull(r['cycle_id']) ?? '',
        symbol: strOrNull(r['symbol']) ?? '',
        openedMs: numOrNull(r['opened_ms']),
        closedMs: numOrNull(r['closed_ms']),
        state: strOrNull(r['state']) ?? ''
      })
    );
    const closedCycles = asRows(
      db
        .prepare(
          'SELECT cycle_id, symbol, opened_ms, closed_ms, state FROM cycles WHERE closed_ms IS NOT NULL ORDER BY closed_ms DESC, cycle_id DESC LIMIT ?'
        )
        .all(limit)
    ).map((r): TradeRow => {
      const openedMs = numOrNull(r['opened_ms']);
      const closedMs = numOrNull(r['closed_ms']);
      return {
        cycleId: strOrNull(r['cycle_id']) ?? '',
        symbol: strOrNull(r['symbol']) ?? '',
        openedMs,
        closedMs,
        state: strOrNull(r['state']) ?? '',
        heldMs: openedMs !== null && closedMs !== null ? Math.max(0, closedMs - openedMs) : null
      };
    });
    const pending = asRows(
      db
        .prepare(
          "SELECT tx_hash, intent_id, nonce, state FROM txs WHERE state IN ('PENDING','BROADCAST','UNKNOWN') ORDER BY created_ms ASC LIMIT ?"
        )
        .all(limit)
    ).map(
      (r): PendingTxRow => ({
        txHash: strOrNull(r['tx_hash']) ?? '',
        intentId: strOrNull(r['intent_id']),
        nonce: numOrNull(r['nonce']),
        state: strOrNull(r['state']) ?? ''
      })
    );
    /**
     * Bảng `trades` (§4) đọc RIÊNG: DB do bản bot cũ ghi (schema v1) chưa có bảng này ⇒ lỗi ở đây
     * KHÔNG làm hỏng cả ảnh chụp; `/api/trades` vẫn hiện được chu kỳ + nói rõ lý do vắng số tiền.
     */
    let trades: TradeRecordRow[] = [];
    let tradesNote: string | null = null;
    try {
      trades = asRows(
        db
          .prepare(
            `SELECT trade_id, cycle_id, intent_id, tx_hash, side, at_ms, amount_in, amount_out,
                    amount_in_symbol, amount_out_symbol, fill_price_usd, value_usd, pool_fee_bps,
                    gas_usd, realized_pnl_usd, mode, note
             FROM trades ORDER BY at_ms DESC LIMIT ?`
          )
          .all(limit)
      ).map(
        (r): TradeRecordRow => ({
          tradeId: strOrNull(r['trade_id']) ?? '',
          cycleId: strOrNull(r['cycle_id']),
          intentId: strOrNull(r['intent_id']),
          txHash: strOrNull(r['tx_hash']),
          side: strOrNull(r['side']) ?? '',
          atMs: numOrNull(r['at_ms']) ?? 0,
          amountIn: strOrNull(r['amount_in']),
          amountOut: strOrNull(r['amount_out']),
          amountInSymbol: strOrNull(r['amount_in_symbol']),
          amountOutSymbol: strOrNull(r['amount_out_symbol']),
          fillPriceUsd: numOrNull(r['fill_price_usd']),
          valueUsd: numOrNull(r['value_usd']),
          poolFeeBps: numOrNull(r['pool_fee_bps']),
          gasUsd: numOrNull(r['gas_usd']),
          realizedPnlUsd: numOrNull(r['realized_pnl_usd']),
          mode: strOrNull(r['mode']) ?? '',
          note: strOrNull(r['note'])
        })
      );
    } catch (err) {
      tradesNote = `trades_unreadable: ${(err as Error).name} (bảng \`trades\` §4 chưa có trong DB này ⇒ 6 cột tiền để trống)`;
    }
    return {
      snapshot: {
        cycles,
        closedCycles,
        trades,
        tradesNote,
        cyclesTotal: countOf(db, 'SELECT COUNT(*) AS n FROM cycles'),
        pendingTxCount: countOf(
          db,
          "SELECT COUNT(*) AS n FROM txs WHERE state IN ('PENDING','BROADCAST','UNKNOWN')"
        ),
        pending
      },
      note: null
    };
  } catch (err) {
    return { snapshot: null, note: `db_read_failed: ${(err as Error).name} (${dbPath})` };
  } finally {
    try {
      db.close();
    } catch {
      /* đóng lỗi không làm hỏng câu trả lời */
    }
  }
}
