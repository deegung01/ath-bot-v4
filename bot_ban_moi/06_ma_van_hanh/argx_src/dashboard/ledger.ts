/**
 * P8-5 §4 — SỔ LỆNH kiểu MetaMask (activity list) từ SQLite **CHỈ-ĐỌC**.
 *
 * Nguồn thật của lượt này: `cycles` (1 hàng = 1 vị thế ⇒ 1 dòng BUY khi mở, 1 dòng EXIT khi đóng),
 * `txs` (tx ĐÃ PHÁT ⇒ có tx hash để bấm ra explorer) và `intents` (loại lệnh + mã §108 ở `state`).
 *
 * ⚠️ **NỢ ĐÃ GHI (không bịa số)**: schema §119 của `src/db/db.ts` CHỈ lưu id/trạng thái/thời gian —
 * KHÔNG có `amountIn`/`amountOut`/giá khớp/USD/phí pool/gas. Sổ ảo PAPER giữ những số đó **trong bộ nhớ**
 * (`src/paper/ledger.ts`), chỉ ra đĩa ở dạng TỔNG (`paper-summary.json`). Vì vậy 6 cột đó hiện `null`
 * kèm `missing` (KHÔNG suy từ đâu khác) và nguồn nào sẽ cấp chúng được ghi ngay trong `note` của dòng.
 * Bịt nợ này cần một bảng `trades` (§4 nói tới nó) hoặc đọc receipt theo `tx_hash` — cả hai nằm NGOÀI
 * vùng sửa của lượt P8-5 (`src/engine/**`, `src/db/**`).
 *
 * Luật cứng vẫn giữ: **chỉ-đọc** (mở DB bằng `readOnly: true` trong `store.ts`), token không vào URL,
 * tx hash là dữ liệu CÔNG KHAI (điều hướng ra explorer bằng LINK trong JSON, KHÔNG nhúng URL vào HTML/JS
 * ⇒ dashboard vẫn 0 tài nguyên ngoài).
 */
import type { IntentRow, LedgerRawSnapshot, RawTxRow, ReportSummary, TradeRecordRow } from './store.js';
import type { CycleRow } from './types.js';
import type { LedgerPayload, LedgerRow } from './types.js';

/** Ba bộ lọc của spec §4: hôm nay / 7 ngày / tất cả. */
export type LedgerRange = 'today' | '7d' | 'all';

/** Nhãn khi không suy được loại lệnh (viết qua `toUpperCase()` như `status.ts` — nhãn, không phải mã lỗi). */
const UNKNOWN_KIND = 'Unknown'.toUpperCase();
/** Nhãn cho tx KHÔNG gắn ý định: đường duy nhất như vậy là approve (§59-§60). */
const APPROVE_KIND = 'Approve'.toUpperCase();
/** Trạng thái hiển thị của chu kỳ đã đóng khi dòng "mở" đứng cạnh nó (DB để `state` là 'OPEN'). */
const CLOSED_LABEL = 'Closed'.toUpperCase();

export function isLedgerRange(value: string): value is LedgerRange {
  return value === 'today' || value === '7d' || value === 'all';
}

/** Cửa sổ thời gian của bộ lọc. `today` = từ 00:00 GIỜ ĐỊA PHƯƠNG của máy đang xem. */
export function rangeWindow(range: LedgerRange, nowMs: number): { readonly fromMs: number | null; readonly toMs: number | null } {
  if (range === 'all') return { fromMs: null, toMs: null };
  if (range === '7d') return { fromMs: nowMs - 7 * 24 * 3_600_000, toMs: nowMs };
  const d = new Date(nowMs);
  d.setHours(0, 0, 0, 0);
  return { fromMs: d.getTime(), toMs: nowMs };
}

/** Loại lệnh hiển thị từ `intents.intent_type` (§108): ENTRY ⇒ BUY, mọi loại thoát ⇒ EXIT. */
export function kindOfIntentType(intentType: string): string {
  switch (intentType) {
    case 'ENTRY':
      return 'BUY';
    case 'TARGET_EXIT':
    case 'TRAIL_EXIT':
    case 'PROTECTIVE_EXIT':
      return 'EXIT';
    default:
      return intentType === '' ? UNKNOWN_KIND : intentType;
  }
}

/** Link explorer CHỈ để người bấm (không bao giờ được dashboard tự gọi). */
export const ARBISCAN_TX_BASE = 'https://arbiscan.io/tx/';

export function shortHash(hash: string): string {
  return hash.length <= 14 ? hash : `${hash.slice(0, 8)}…${hash.slice(-6)}`;
}

/** Cột TIỀN mà một hàng sổ lệnh có thể KHÔNG có nguồn — khai tường minh để UI in `—` thay vì số bịa. */
export const LEDGER_MISSING_MONEY_COLUMNS: readonly string[] = [
  'amountIn',
  'amountOut',
  'fillPrice',
  'valueUsd',
  'poolFeeBps',
  'gasUsd'
];

/** Cột PnL TỪNG DÒNG (hợp đồng §4 mở rộng) — `null` khi vị thế còn mở (PnL chưa thực hiện). */
export const LEDGER_PNL_COLUMN = 'realizedPnlUsd';

/**
 * Lý do 6 cột tiền để trống cho hàng KHÔNG có bản ghi trong `trades`: bảng `cycles`/`txs` của §119 chỉ
 * giữ id/trạng thái/thời gian. Nguồn DUY NHẤT của số tiền là bảng `trades` (§4) — và nó chỉ chứa
 * VẾ ĐÃ KHỚP, nên hàng không có bản ghi ở đó thì để trống, KHÔNG suy từ đâu khác.
 */
const MONEY_NOTE_NO_TRADE =
  'hàng này KHÔNG có bản ghi trong bảng `trades` (§4 — bảng chỉ chứa VẾ ĐÃ KHỚP; `cycles`/`txs` của §119 ' +
  'không lưu lượng vào/ra, giá khớp, USD, phí pool, gas) ⇒ 6 cột tiền + PnL để trống (KHÔNG suy từ đâu khác).';

/** Nguồn của MỌI con số trên một hàng đọc từ bảng `trades`. */
const TRADE_SOURCE_NOTE =
  'bảng `trades` (§4 — VẾ ĐÃ KHỚP của sổ ảo §134): amountIn/amountOut là RAW (đơn vị nhỏ nhất) + nhãn ' +
  'token, fillPrice là USD cho 1 WETH, PnL ròng là của CẢ vòng lệnh (§61 netPnlUsd, ghi lên cả hai vế).';

/** Trạng thái của một vế KHÔNG có tx hash (PAPER §134: khớp trên sổ ảo, không ký/không phát). */
const VIRTUAL_FILL_STATE = 'FILLED';
const VIRTUAL_FILL_SOURCE = 'bảng `trades` §4 (PAPER §134: khớp trên sổ ảo — không ký, không phát nên KHÔNG có xác nhận của chain)';

/** Dòng sổ lệnh cho một tx ĐÃ PHÁT (có hash ⇒ bấm ra explorer). Tiền để trống + nói rõ vì sao. */
function txRow(tx: RawTxRow, intent: IntentRow | undefined): LedgerRow {
  const missing = missingColumns({
    amountIn: null,
    amountOut: null,
    fillPrice: null,
    valueUsd: null,
    poolFeeBps: null,
    gasUsd: null,
    realizedPnlUsd: null,
    txHash: tx.txHash
  });
  return {
    atMs: tx.createdMs,
    kind: intent === undefined ? APPROVE_KIND : kindOfIntentType(intent.intentType),
    intentType: intent?.intentType ?? null,
    code: intent?.state ?? null,
    cycleId: null,
    symbol: null,
    state: tx.state,
    stateSource: 'SQLite txs.state (chain là nguồn sự thật §130 — dashboard chỉ đọc lại dấu vết đã ghi)',
    txHash: tx.txHash,
    txHashShort: shortHash(tx.txHash),
    explorerUrl: `${ARBISCAN_TX_BASE}${tx.txHash}`,
    amountIn: null,
    amountOut: null,
    fillPrice: null,
    valueUsd: null,
    poolFeeBps: null,
    gasUsd: null,
    realizedPnlUsd: null,
    missing,
    note: `${MONEY_NOTE_NO_TRADE} Tx này không có vế tương ứng trong bảng \`trades\`.`
  };
}

/** Dòng sổ lệnh cho MỘT VẾ của chu kỳ (dùng khi chu kỳ CHƯA có bản ghi nào trong `trades`). */
function cycleRow(cycle: CycleRow, atMs: number, kind: 'BUY' | 'EXIT', state: string, stateSource: string): LedgerRow {
  const missing = missingColumns({
    amountIn: null,
    amountOut: null,
    fillPrice: null,
    valueUsd: null,
    poolFeeBps: null,
    gasUsd: null,
    realizedPnlUsd: null,
    txHash: null
  });
  return {
    atMs,
    kind,
    intentType: null,
    code: null,
    cycleId: cycle.cycleId,
    symbol: cycle.symbol,
    state,
    stateSource,
    txHash: null,
    txHashShort: null,
    explorerUrl: null,
    amountIn: null,
    amountOut: null,
    fillPrice: null,
    valueUsd: null,
    poolFeeBps: null,
    gasUsd: null,
    realizedPnlUsd: null,
    missing,
    note: `${MONEY_NOTE_NO_TRADE} Chu kỳ không gắn mã §108 trong bảng \`cycles\` ⇒ cột mã để trống.`
  };
}

/** Giá khớp dạng chuỗi 6 chữ số thập phân (số ĐO ĐƯỢC, không làm tròn mất mát thêm). */
export function formatFillPrice(value: number | null): string | null {
  return value === null || !Number.isFinite(value) ? null : value.toFixed(6);
}

/** Lượng RAW + nhãn token (`<raw> <SYM>`) — RAW để đối chiếu được với DB, nhãn để biết token nào. */
export function formatAmount(raw: string | null, symbol: string | null): string | null {
  if (raw === null || raw === '') return null;
  return symbol === null || symbol === '' ? raw : `${raw} ${symbol}`;
}

/** Các cột của một hàng còn THIẾU nguồn (UI đọc danh sách này để in `—` kèm lý do). */
export function missingColumns(values: {
  readonly amountIn: string | null;
  readonly amountOut: string | null;
  readonly fillPrice: string | null;
  readonly valueUsd: number | null;
  readonly poolFeeBps: number | null;
  readonly gasUsd: number | null;
  readonly realizedPnlUsd: number | null;
  readonly txHash: string | null;
}): string[] {
  const out: string[] = [];
  for (const column of LEDGER_MISSING_MONEY_COLUMNS) {
    const key = column as 'amountIn' | 'amountOut' | 'fillPrice' | 'valueUsd' | 'poolFeeBps' | 'gasUsd';
    if (values[key] === null) out.push(column);
  }
  if (values[LEDGER_PNL_COLUMN as 'realizedPnlUsd'] === null) out.push(LEDGER_PNL_COLUMN);
  if (values.txHash === null) out.push('txHash');
  return out;
}

export interface BuildLedgerInput {
  readonly snapshot: LedgerRawSnapshot | null;
  readonly note: string | null;
  readonly report: ReportSummary | null;
  readonly range: LedgerRange;
  readonly nowMs: number;
  readonly limit: number;
}

/**
 * Dựng một dòng sổ lệnh từ MỘT bản ghi `trades` (§4) — đây là hàng DUY NHẤT có số tiền thật.
 */
function tradeRow(
  t: TradeRecordRow,
  intent: IntentRow | undefined,
  cycle: CycleRow | undefined,
  tx: RawTxRow | undefined
): LedgerRow {
  const amountIn = formatAmount(t.amountIn, t.amountInSymbol);
  const amountOut = formatAmount(t.amountOut, t.amountOutSymbol);
  const fillPrice = formatFillPrice(t.fillPriceUsd);
  const txHash = t.txHash;
  const missing = missingColumns({
    amountIn,
    amountOut,
    fillPrice,
    valueUsd: t.valueUsd,
    poolFeeBps: t.poolFeeBps,
    gasUsd: t.gasUsd,
    realizedPnlUsd: t.realizedPnlUsd,
    txHash
  });
  const reasons: string[] = [TRADE_SOURCE_NOTE];
  if (txHash === null) {
    reasons.push(`${VIRTUAL_FILL_SOURCE}; cột tx hash để trống vì PAPER không phát giao dịch.`);
  }
  if (t.realizedPnlUsd === null) {
    reasons.push('PnL ròng: vị thế còn MỞ ⇒ chưa thực hiện (được ghi lên CẢ HAI vế khi vòng lệnh đóng).');
  }
  if (t.note !== null && t.note !== '') reasons.push(t.note);
  return {
    atMs: t.atMs,
    kind: t.side === '' ? UNKNOWN_KIND : t.side,
    intentType: intent?.intentType ?? null,
    code: intent?.state ?? null,
    cycleId: t.cycleId,
    symbol: cycle?.symbol ?? null,
    // Trạng thái: PAPER (không tx) ⇒ nhãn khớp của sổ ảo; có tx ⇒ đọc hàng `txs` nếu DB có (chain là
    // nguồn sự thật §130 — nhưng hàng trades không tự hỏi chain, xem `stateSource`).
    state: txHash === null ? VIRTUAL_FILL_STATE : (tx?.state ?? 'UNKNOWN'),
    stateSource:
      txHash === null
        ? VIRTUAL_FILL_SOURCE
        : tx === undefined
          ? 'không có hàng `txs` cho tx_hash này ⇒ CHƯA đối chiếu được trạng thái (§130)'
          : 'SQLite txs.state đối chiếu theo tx_hash của hàng `trades`',
    txHash,
    txHashShort: txHash === null ? null : shortHash(txHash),
    explorerUrl: txHash === null ? null : `${ARBISCAN_TX_BASE}${txHash}`,
    amountIn,
    amountOut,
    fillPrice,
    valueUsd: t.valueUsd,
    poolFeeBps: t.poolFeeBps,
    gasUsd: t.gasUsd,
    realizedPnlUsd: t.realizedPnlUsd,
    missing,
    note: reasons.join(' ')
  };
}

/**
 * Dựng `/api/ledger`. Mới nhất trên cùng; lọc theo `range`; tổng PnL lấy từ báo cáo lượt chạy gần nhất
 * KHI lượt đó nằm trong cửa sổ (ngược lại `null` + lý do — không gán PnL của lượt cũ cho "hôm nay").
 *
 * Thứ tự nguồn (không chồng hàng):
 *  1. `trades` (§4) — vế ĐÃ KHỚP ⇒ có đủ 6 cột tiền + PnL từng dòng;
 *  2. `txs` — tx ĐÃ PHÁT không có vế nào trong `trades` (ví dụ approve §59-§60);
 *  3. `cycles` — chu kỳ CHƯA có vế nào trong `trades` (DB cũ chưa có bảng ⇒ vẫn thấy được chu kỳ).
 */
export function buildLedger(i: BuildLedgerInput): LedgerPayload {
  const { fromMs, toMs } = rangeWindow(i.range, i.nowMs);
  const inRange = (atMs: number): boolean =>
    (fromMs === null || atMs >= fromMs) && (toMs === null || atMs <= toMs);

  const rows: LedgerRow[] = [];
  const notes: string[] = [];

  if (i.snapshot === null) {
    notes.push(i.note ?? 'db: không đọc được SQLite chỉ-đọc ⇒ sổ lệnh trống (KHÔNG bịa dòng nào)');
  } else {
    const snapshot = i.snapshot;
    const intentById = new Map(snapshot.intents.map((x) => [x.intentId, x]));
    const cycleById = new Map(snapshot.cycles.map((x) => [x.cycleId, x]));
    const txByHash = new Map(snapshot.txs.map((x) => [x.txHash, x]));
    const cyclesWithTrades = new Set(snapshot.trades.map((t) => t.cycleId).filter((id): id is string => id !== null));
    const hashesWithTrades = new Set(snapshot.trades.map((t) => t.txHash).filter((h): h is string => h !== null));

    // (1) VẾ ĐÃ KHỚP — nguồn duy nhất có số tiền.
    for (const t of snapshot.trades) {
      if (!inRange(t.atMs)) continue;
      rows.push(tradeRow(t, t.intentId === null ? undefined : intentById.get(t.intentId), t.cycleId === null ? undefined : cycleById.get(t.cycleId), t.txHash === null ? undefined : txByHash.get(t.txHash)));
    }

    // (2) Tx ĐÃ PHÁT chưa có vế nào trong `trades` (approve, hoặc DB do bản chưa ghi trades).
    for (const tx of snapshot.txs) {
      if (!inRange(tx.createdMs)) continue;
      if (hashesWithTrades.has(tx.txHash)) continue;
      const intent = tx.intentId === null ? undefined : intentById.get(tx.intentId);
      rows.push(txRow(tx, intent));
    }

    // (3) Chu kỳ CHƯA có vế nào trong `trades` — giữ nguyên hành vi cũ (6 cột tiền để trống).
    for (const c of snapshot.cycles) {
      if (cyclesWithTrades.has(c.cycleId)) continue;
      if (c.openedMs !== null && inRange(c.openedMs)) {
        rows.push(cycleRow(c, c.openedMs, 'BUY', c.closedMs === null ? c.state : CLOSED_LABEL, 'SQLite cycles (opened_ms + state)'));
      }
      if (c.closedMs !== null && inRange(c.closedMs)) {
        rows.push(cycleRow(c, c.closedMs, 'EXIT', c.state, 'SQLite cycles (closed_ms + state)'));
      }
    }

    if (snapshot.tradesNote !== null) notes.push(snapshot.tradesNote);
    if (snapshot.cycles.length === 0 && snapshot.txs.length === 0 && snapshot.trades.length === 0) {
      notes.push('sổ lệnh: DB đọc được nhưng CHƯA có chu kỳ/tx/vế khớp nào trong DB ⇒ bảng trống (không phải lỗi)');
    }
    if (snapshot.trades.length === 0 && snapshot.tradesNote === null) {
      notes.push(
        'bảng `trades` (§4) đọc được nhưng TRỐNG ⇒ chưa có vế nào khớp (bot chưa vào/không thoát lệnh nào) ⇒ 6 cột tiền để trống, KHÔNG bịa'
      );
    }
  }

  rows.sort((a, b) => b.atMs - a.atMs);
  const limited = rows.slice(0, i.limit);

  // Tổng PnL: CHỈ từ báo cáo lượt chạy gần nhất, và chỉ khi lượt đó nằm trong cửa sổ đang lọc.
  const finishedAt = i.report?.finishedAtMs ?? i.report?.startedAtMs ?? null;
  const pnlInWindow = finishedAt !== null && inRange(finishedAt);
  const initial = i.report?.initialEquityUsd;
  const final = i.report?.finalEquityUsd;
  const pnlUsd =
    pnlInWindow && initial !== undefined && final !== undefined ? final - initial : null;
  if (pnlUsd === null) {
    notes.push(
      i.report === null
        ? 'PnL: chưa có báo cáo lượt chạy (paper-summary.json) ⇒ để trống, không hiện 0'
        : 'PnL: báo cáo gần nhất nằm NGOÀI cửa sổ đang lọc ⇒ để trống (không gán PnL của lượt cũ cho khoảng này)'
    );
  }

  return {
    generatedAtMs: i.nowMs,
    range: i.range,
    rangeFromMs: fromMs,
    rangeToMs: toMs,
    source: 'SQLite chỉ-đọc: `trades` (§4 — 6 cột tiền + PnL từng dòng) + txs + cycles + intents; PnL tổng từ DATA_DIR/paper-summary.json',
    note: i.note,
    explorer: ARBISCAN_TX_BASE,
    count: limited.length,
    rows: limited,
    totals: {
      pnlUsd,
      pnlSource: 'paper-summary.json (finalEquityUsd − initialEquityUsd của lượt chạy gần nhất trong cửa sổ)',
      cycles: i.snapshot === null ? null : rows.filter((r) => r.kind === 'EXIT').length,
      txs: i.snapshot === null ? null : limited.filter((r) => r.txHash !== null).length,
      pending: i.snapshot === null ? null : i.snapshot.pendingTxCount
    },
    notes
  };
}
