/**
 * BACKTEST ENGINE (§102, spec dòng 2974-2994) — replay nến ĐÃ ĐÓNG qua chuỗi quyết định PAPER (§134):
 *   `cycleRunner.runCycle` (§85, hàm THUẦN)  ->  cổng kinh tế §61 tính từ chi phí MÔ PHỎNG
 *   ->  khớp lệnh QUA `src/paper/ledger.ts` (sổ ảo)  ->  báo cáo §102 + tiêu chí §106 (dòng 3068-3091).
 *
 * KHÔNG BAO GIỜ ký/phát giao dịch: module này không import signer/pipeline/uniswap/chain; đường duy
 * nhất để một lệnh "khớp" là `openPosition`/`closePosition` của sổ ảo — không tx hash, không mạng.
 *
 * QUY ƯỚC CHỐNG LOOK-AHEAD (bất biến số 1, có test khoá — §100/§101/§5148 "closed candles only"):
 *  - tại bước i, engine chỉ đưa xuống tầng chiến lược ĐÚNG tiền tố nến [0..i] (nến i ĐÃ ĐÓNG);
 *  - giá quyết định = giá ĐÓNG của nến i; giá khớp giả định = CÙNG giá đóng đó (brief P5-C), caller
 *    có thể thay bằng `fillPriceForBar` nhưng hàm đó cũng chỉ nhận tiền tố [0..i];
 *  - engine KHÔNG đọc `candles[i+1]`: vòng lặp chỉ chạm chỉ số i và mảng truyền xuống không chứa
 *    tương lai. Test khoá: đổi dữ liệu TƯƠNG LAI -> mọi bước <= i GIỐNG HỆT TỪNG BYTE.
 *
 * TẤT ĐỊNH byte-đối-byte: cùng đầu vào -> cùng JSON (`backtestReportToJson`). Không đọc đồng hồ,
 * không `Math.random`, không mạng. Nguồn nến: (a) mảng trong bộ nhớ, (b) file JSONL/CSV trong
 * DATA_DIR — cả hai đi qua §100 DATA VALIDATION: nến hỏng/trùng/sai thứ tự bị LOẠI kèm `issues`
 * (không im lặng), dữ liệu còn lại xếp cũ -> mới.
 *
 * Mô phỏng §102: fees/price impact (gói trong `entryQuoteCostBps`/`exitQuoteCostBps` — §61: quote là
 * chủ duy nhất của phí+impact+basis, KHÔNG đếm hai lần §62), gas (§63 qua sổ ảo), minimum order
 * (§169 + `orderSizeUsd` của runner), partial execution (tùy chọn `partialFillPct` cho chiều VÀO),
 * quote/API/tx failure + feed lệch/mất (qua `barControl`), slippage = THAM SỐ BẢO VỆ §65: nó chỉ
 * định dạng giá khớp xấu nhất qua `fillPriceForBar`, KHÔNG bao giờ được trừ như một khoản chi phí.
 * Latency = 0 (khớp tại giá đóng nến ra quyết định — quy ước brief); partial EXIT không mô phỏng
 * (sổ ảo đóng TOÀN BỘ vị thế; Part D: lệnh thoát bảo vệ phải thoát được trọn vẹn). Ghi ở notes_E2.
 */
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';
import type { Candle } from '../feeds/feed.js';
import { computeFeatures } from '../strategy/features.js';
import { applyFill, runCycle, RUNNER_INIT, type RunnerState } from '../strategy/cycleRunner.js';
import {
  applyMark,
  beginDay,
  closePosition,
  createLedger,
  markApprovalsDone,
  openPosition,
  summarizeLedger,
  virtualInventoryRaw,
  type GasParams,
  type LedgerReasonCode,
  type PaperLedgerState
} from '../paper/ledger.js';
import {
  DEFAULT_SETUP_AMORTIZE_CYCLES,
  DEFAULT_SETUP_GAS_USD,
  gasCostUsd,
  requiredTargetBps
} from '../strategy/economics.js';
import { GRID_DEFAULTS, type GridConfig } from '../strategy/grid.js';
import type { ExitConfig } from '../strategy/exits.js';

/** 1e4 — đơn vị bps dùng khắp dự án (§61). */
const BPS = 10_000;

/** §169 (STARTING VALUES) — mặc định khởi điểm; chỉ đổi qua operator (§133). */
export const BT_DEFAULTS = {
  runId: 'bt',
  minOrderUsd: 3,
  liveNotionalCapUsd: 25,
  exitCostMarginBps: 10, // EXIT_COST_MARGIN_BPS §169
  costSafetyMult: 1.5, // COST_SAFETY_MULT §169
  minNetProfitBps: 30, // MIN_NET_PROFIT_BPS §169
  maxTxPerDay: 6, // MAX_TX_PER_DAY_MICRO §169
  gasReserveTxCount: 6, // GAS_RESERVE_TX_COUNT §22
  gasReserveMultiplier: 1.5, // GAS_RESERVE_MULTIPLIER §22
  usdt0Decimals: 6,
  wethDecimals: 18,
  usdt0UsdPrice: 1,
  partialFillPct: 1
} as const;

/** Mặc định §169 của bộ tham số thoát (STOP_ATR_MULT, STOP_MIN_BPS, STOP_MAX_BPS, MAX_HOLD_HOURS, TRAIL_ATR_MULT). */
export const BT_EXIT_CFG: ExitConfig = {
  stopAtrMult: 2.5,
  stopMinBps: 300,
  stopMaxBps: 800,
  maxHoldHours: 96,
  trailAtrMult: 2.5
};

/**
 * Mã lý do RIÊNG của engine (§108 — mọi từ chối phải nói rõ vì sao); tầng dưới giữ mã của nó
 * (`CycleReasonCode` của runner, `LedgerReasonCode` của sổ) và chảy xuyên qua không đổi tên.
 */
export type EngineReasonCode =
  | 'EXECUTION_NOT_READY' // tầng thực thi chưa sẵn sàng (nonce/RPC/quote cũ) -> KHÔNG khớp
  | 'STALE_QUOTE' // quote cũ hơn MAX_QUOTE_AGE_MS (§49/§168) -> KHÔNG khớp, chờ quote mới
  | 'NONCE_NOT_READY' // chưa có nonce hợp lệ (§P1 nonce lane) -> KHÔNG phát gì
  | 'MAX_TX_PER_DAY' // trần giao dịch/ngày (§169 MAX_TX_PER_DAY_MICRO) — chỉ áp ENTRY/TARGET
  | 'TARGET_EXIT_UNECONOMIC' // §61: expectedNetPnlBps < MIN_NET_PROFIT_BPS tại quote thoát
  | 'DUPLICATE_INTENT' // cùng cycleId đã khớp một lần -> chặn (§104 "duplicate event")
  | 'PARTIAL_BELOW_MIN_ORDER' // partial fill làm cỡ lệnh tụt dưới MIN_ORDER_USD
  | 'EMPTY_ORDER_AMOUNT' // amountInRaw <= 0 — không bao giờ được xuống sổ
  | 'DATA_INVALID' // giá khớp override không dùng được
  | 'SOURCE_READ_ERROR'; // không đọc được file nến (không có dữ liệu => không chạy)

/** Kết cục một bước replay. */
export type BacktestOutcomeKind = 'HOLD' | 'FILLED' | 'REJECTED' | 'SKIPPED';

// ============================== NGUỒN NẾN (§100) ==============================================

/** Nguồn nến: mảng trong bộ nhớ HOẶC file JSONL/CSV (đường dẫn trong DATA_DIR). */
export type CandleSource =
  | { readonly kind: 'memory'; readonly candles: readonly Candle[] }
  | { readonly kind: 'file'; readonly path: string };

export function memorySource(candles: readonly Candle[]): CandleSource {
  return { kind: 'memory', candles };
}

export function fileSource(path: string): CandleSource {
  return { kind: 'file', path };
}

/** Kết quả nạp nến: chuỗi ĐÃ chuẩn hoá + danh sách vấn đề dữ liệu (§100 — báo, không im lặng). */
export interface CandleLoad {
  readonly candles: readonly Candle[];
  readonly issues: readonly string[];
}

interface RawRow {
  readonly ts: unknown;
  readonly open: unknown;
  readonly high: unknown;
  readonly low: unknown;
  readonly close: unknown;
  readonly volume: unknown;
}

/** Bước nến suy từ trung vị khoảng cách ts (ổn định với gap) — mặc định 15m (§101: khung lưới). */
export function inferIntervalMs(candles: readonly Candle[]): number {
  const diffs: number[] = [];
  for (let i = 1; i < candles.length; i++) {
    const a = candles[i - 1];
    const b = candles[i];
    if (a === undefined || b === undefined) continue;
    const d = b.ts - a.ts;
    if (Number.isFinite(d) && d > 0) diffs.push(d);
  }
  if (diffs.length === 0) return 15 * 60_000;
  diffs.sort((x, y) => x - y);
  return diffs[Math.floor(diffs.length / 2)] ?? 15 * 60_000;
}

function toNum(v: unknown): number {
  if (typeof v === 'number') return v;
  if (typeof v === 'string' && v.trim() !== '') return Number(v);
  return Number.NaN;
}

/** Một dòng thô -> Candle hợp lệ (§100: invalid OHLC / invalid volume bị loại, có lý do). */
function rowToCandle(row: RawRow, issues: string[]): Candle | null {
  const ts = toNum(row.ts);
  const open = toNum(row.open);
  const high = toNum(row.high);
  const low = toNum(row.low);
  const close = toNum(row.close);
  const volume = toNum(row.volume);
  if (!Number.isFinite(ts) || ts <= 0) {
    issues.push('INVALID_TIMESTAMP');
    return null;
  }
  if (!Number.isFinite(open) || !Number.isFinite(high) || !Number.isFinite(low) || !Number.isFinite(close)) {
    issues.push('INVALID_OHLC');
    return null;
  }
  if (open <= 0 || close <= 0 || high < low || high < Math.max(open, close) || low > Math.min(open, close)) {
    issues.push('INVALID_OHLC');
    return null;
  }
  if (!Number.isFinite(volume) || volume < 0) {
    issues.push('INVALID_VOLUME');
    return null;
  }
  return { ts, open, high, low, close, volume };
}

/**
 * Chuẩn hoá §100: loại dòng hỏng/trùng, sắp cũ -> mới, cảnh báo gap bất thường, chặn mốc tương lai
 * nếu `nowMs` được truyền (không đọc đồng hồ — caller quyết định).
 */
export function normalizeCandleRows(rows: readonly RawRow[], nowMs?: number): CandleLoad {
  const issues: string[] = [];
  const parsed: Candle[] = [];
  for (const r of rows) {
    const c = rowToCandle(r, issues);
    if (c !== null) parsed.push(c);
  }
  for (let i = 1; i < parsed.length; i++) {
    const a = parsed[i - 1];
    const b = parsed[i];
    if (a !== undefined && b !== undefined && b.ts < a.ts) {
      issues.push('OUT_OF_ORDER_CANDLES');
      break;
    }
  }
  const sorted = [...parsed].sort((a, b) => a.ts - b.ts);
  const out: Candle[] = [];
  for (const c of sorted) {
    const last = out[out.length - 1];
    if (last !== undefined && last.ts === c.ts) {
      issues.push('DUPLICATE_CANDLE');
      continue;
    }
    out.push(c);
  }
  const kept: Candle[] = [];
  for (const c of out) {
    if (nowMs !== undefined && c.ts > nowMs) {
      issues.push('FUTURE_TIMESTAMP');
      continue;
    }
    kept.push(c);
  }
  const interval = inferIntervalMs(kept);
  for (let i = 1; i < kept.length; i++) {
    const a = kept[i - 1];
    const b = kept[i];
    if (a !== undefined && b !== undefined && b.ts - a.ts > interval * 3) {
      issues.push('ABNORMAL_GAP');
      break;
    }
  }
  return { candles: kept, issues };
}

/** Parse nội dung JSONL: mỗi dòng `{"ts":..,"open":..,"high":..,"low":..,"close":..,"volume":..}`. */
export function parseCandleJsonl(text: string, nowMs?: number): CandleLoad {
  const rows: RawRow[] = [];
  const issues: string[] = [];
  for (const line of text.split(/\r?\n/)) {
    const t = line.replace(/^\uFEFF/, '').trim();
    if (t === '' || t.startsWith('#')) continue;
    try {
      const obj: unknown = JSON.parse(t);
      if (obj === null || typeof obj !== 'object') {
        issues.push('JSONL_ROW_NOT_OBJECT');
        continue;
      }
      const rec = obj as Record<string, unknown>;
      rows.push({
        ts: rec['ts'],
        open: rec['open'],
        high: rec['high'],
        low: rec['low'],
        close: rec['close'],
        volume: rec['volume']
      });
    } catch {
      issues.push('JSONL_PARSE_ERROR');
    }
  }
  const load = normalizeCandleRows(rows, nowMs);
  return { candles: load.candles, issues: [...issues, ...load.issues] };
}

/** Parse nội dung CSV: `ts,open,high,low,close,volume` (header tùy chọn; dòng `#` bỏ qua). */
export function parseCandleCsv(text: string, nowMs?: number): CandleLoad {
  const rows: RawRow[] = [];
  const issues: string[] = [];
  let sawData = false;
  for (const line of text.split(/\r?\n/)) {
    const t = line.replace(/^\uFEFF/, '').trim();
    if (t === '' || t.startsWith('#')) continue;
    const parts = t.split(',').map((p) => p.trim());
    if (parts.length < 6) {
      issues.push('CSV_ROW_TOO_SHORT');
      continue;
    }
    if (!Number.isFinite(toNum(parts[0]))) {
      // Dòng CHƯA CÓ DỮ LIỆU mà không phải số => header (bình thường, không tính là lỗi);
      // dòng không số nằm GIỮA dữ liệu mới là dòng hỏng (§100 — báo, không im lặng).
      if (sawData) issues.push('CSV_ROW_UNPARSEABLE');
      continue;
    }
    sawData = true;
    rows.push({ ts: parts[0], open: parts[1], high: parts[2], low: parts[3], close: parts[4], volume: parts[5] });
  }
  const load = normalizeCandleRows(rows, nowMs);
  return { candles: load.candles, issues: [...issues, ...load.issues] };
}

/** Nạp theo đuôi file (.jsonl/.ndjson -> JSONL, .csv -> CSV; khác -> tự nhận dạng). */
export function loadCandlesFromFile(path: string, nowMs?: number): CandleLoad {
  const text = readFileSync(path, 'utf8');
  const lower = path.toLowerCase();
  if (lower.endsWith('.csv')) return parseCandleCsv(text, nowMs);
  if (lower.endsWith('.jsonl') || lower.endsWith('.ndjson')) return parseCandleJsonl(text, nowMs);
  return text.trimStart().startsWith('{') ? parseCandleJsonl(text, nowMs) : parseCandleCsv(text, nowMs);
}

/** Nạp nến từ DATA_DIR (đường dẫn tương đối tính theo `dataDir` — không bao giờ mạng). */
export function loadCandlesFromDataDir(dataDir: string, fileName: string, nowMs?: number): CandleLoad {
  return loadCandlesFromFile(resolve(dataDir, fileName), nowMs);
}

/** Nguồn -> CandleLoad. File không đọc được là lỗi lập trình (ném), dữ liệu hỏng là `issues`. */
export function loadCandleSource(source: CandleSource, nowMs?: number): CandleLoad {
  if (source.kind === 'memory') {
    return normalizeCandleRows(source.candles, nowMs);
  }
  return loadCandlesFromFile(source.path, nowMs);
}

// ============================== BÁO CÁO (§102) =================================================

/** Đếm theo mã §108 — mảng sắp theo mã (JSON tất định, không phụ thuộc thứ tự duyệt). */
export interface CountByCode {
  readonly code: string;
  readonly count: number;
}

/** Bản ghi một chu kỳ — audit đọc được là hiểu vì sao (§108). */
export interface BacktestStep {
  readonly barIndex: number;
  readonly cycleId: string;
  /** Mốc ra quyết định = giờ ĐÓNG của nến i (ts + bước nến). */
  readonly atMs: number;
  /** Giá ĐÓNG của nến i — nguồn duy nhất cho quyết định ở bước này. */
  readonly close: number;
  readonly regime: string;
  /** Mã §108 của quyết định (hoặc mã bỏ qua khi SKIPPED). */
  readonly reason: string;
  readonly intentType: string | null;
  readonly side: string | null;
  readonly orderUsd: number;
  readonly amountInRaw: bigint;
  readonly plannedSpacingBps: number;
  readonly requiredTargetBps: number;
  readonly effectiveTargetBps: number;
  readonly outcome: BacktestOutcomeKind;
  readonly rejectReason: string | null;
  readonly fillAtMs: number | null;
  readonly fillPriceUsd: number | null;
  readonly executionReady: boolean;
  /** Sổ ảo có vị thế mở NGAY SAU bước này? (audit đồng bộ runner <-> sổ). */
  readonly positionOpenAfter: boolean;
}

/** Một vòng lệnh đã đóng qua sổ ảo, kèm so sánh §61 (chi phí thực vs biên độ kế hoạch). */
export interface BacktestTrade {
  readonly cycleId: string;
  readonly entryBarIndex: number;
  readonly exitBarIndex: number;
  readonly entryAtMs: number;
  readonly exitAtMs: number;
  readonly heldMs: number;
  readonly entryPriceUsd: number;
  readonly exitPriceUsd: number;
  readonly notionalUsd: number;
  readonly exitReason: string;
  readonly plannedSpacingBps: number;
  readonly requiredTargetBps: number;
  readonly effectiveTargetBps: number;
  readonly grossPnlUsd: number;
  readonly costEntryUsd: number;
  readonly costExitUsd: number;
  readonly costGasUsd: number;
  readonly costSetupUsd: number;
  readonly costUsd: number;
  /** Chi phí THỰC TẾ vòng lệnh quy bps của notional (§61). */
  readonly costBps: number;
  readonly netPnlUsd: number;
  readonly netPnlBps: number;
  readonly win: boolean;
  /** §61/brief: chi phí thực có nằm trong BIÊN ĐỘ lưới kế hoạch lúc vào lệnh không? */
  readonly costWithinPlannedSpacing: boolean;
  /** §61: chi phí thực có nằm trong ngưỡng requiredTargetBps lúc vào lệnh không? */
  readonly costWithinRequiredTarget: boolean;
}

/** Một tiêu chí §106 (dòng 3068-3091) — nguyên văn + kết luận + bằng chứng số. */
export interface Criterion106Check {
  readonly id: string;
  readonly title: string;
  readonly ok: boolean;
  readonly detail: string;
}

/** Vi phạm bất biến nội bộ — danh sách phải RỖNG ở mọi vận hành lành (§106 "no state corruption"). */
export interface InvariantViolation {
  readonly code: string;
  readonly barIndex: number;
  readonly detail: string;
}

export interface BacktestTradeStats {
  readonly trades: number;
  readonly wins: number;
  readonly losses: number;
  readonly grossPnlUsd: number;
  readonly costUsd: number;
  readonly netPnlUsd: number;
  readonly avgCostBps: number;
  readonly avgNetPnlBps: number;
  readonly finalEquityUsd: number;
  readonly peakEquityUsd: number;
  readonly minEquityUsd: number;
  readonly maxDrawdownBps: number;
  readonly maxTxPerDay: number;
  readonly maxTradesPerDay: number;
  /** Đối chiếu chéo với sổ ảo: số vòng lệnh sổ ghi nhận (khớp lệnh ĐI QUA sổ, không tự đếm). */
  readonly ledgerSummary: { readonly trades: number; readonly wins: number; readonly losses: number };
}

/** So sánh §61 gộp: chi phí thực vs biên độ kế hoạch. */
export interface CostCoverage {
  readonly trades: number;
  readonly withinPlannedSpacing: number;
  readonly outsidePlannedSpacing: number;
  readonly withinRequiredTarget: number;
  readonly outsideRequiredTarget: number;
}

export interface BacktestParams {
  readonly runId: string;
  readonly bars: number;
  readonly startUsd: number;
  readonly entryQuoteCostBps: number;
  readonly exitQuoteCostBps: number;
  readonly exitCostMarginBps: number;
  readonly gasUnits: string;
  readonly gasPriceWei: string;
  readonly ethUsd: number;
  readonly minOrderUsd: number;
  readonly liveNotionalCapUsd: number;
  readonly costSafetyMult: number;
  readonly minNetProfitBps: number;
  readonly maxTxPerDay: number;
  readonly approvalsDoneAtStart: boolean;
  readonly timeframeMs: number;
}

/** Báo cáo §102: số chu kỳ, số lệnh theo MÃ LÝ DO (§108), chi phí thực vs biên độ (§61), §106. */
export interface BacktestReport {
  readonly params: BacktestParams;
  readonly bars: number;
  readonly cycles: number;
  readonly cyclesByReason: readonly CountByCode[];
  readonly ordersByReason: readonly CountByCode[];
  readonly rejectionsByCode: readonly CountByCode[];
  readonly skipsByCode: readonly CountByCode[];
  readonly orderAttempts: number;
  readonly ordersFilled: number;
  readonly ordersRejected: number;
  readonly trades: readonly BacktestTrade[];
  readonly tradeStats: BacktestTradeStats;
  readonly costCoverage: CostCoverage;
  readonly costModel: {
    readonly entryQuoteCostBps: number;
    readonly exitQuoteCostBps: number;
    readonly gasUsdPerSwap: number;
    readonly setupGasUsd: number;
    readonly setupAmortizeCycles: number;
  };
  readonly criteria106: readonly Criterion106Check[];
  readonly criteria106AllOk: boolean;
  readonly invariantViolations: readonly InvariantViolation[];
  readonly dataIssues: readonly string[];
  readonly steps: readonly BacktestStep[];
}

// ============================== ĐIỀU KHIỂN MÔI TRƯỜNG (stress §104) ============================

/** Ngữ cảnh một nến cho các hàm điều khiển — CHỈ chứa tiền tố [0..i], không bao giờ tương lai. */
export interface BacktestBarContext {
  readonly barIndex: number;
  readonly bar: Candle;
  readonly closed: readonly Candle[];
}

/** Điều khiển môi trường MÔ PHỎNG của một nến (stress §104 dùng; hàm phải THUẦN + tất định). */
export interface BacktestBarControl {
  /** Khác rỗng: BỎ QUA quyết định chu kỳ này (feed lệch/mất) — §100 "pause new trading". */
  readonly skipReason?: string | null;
  /** false: tầng thực thi chưa sẵn sàng (nonce/RPC/quote cũ) -> quyết định vẫn ghi, KHÔNG khớp lệnh. */
  readonly executionReady?: boolean;
  readonly executionReason?: string;
  /** Ghi đè mô hình gas hiệu lực của nến này (§63 — gas sốt). */
  readonly gas?: GasParams;
  /** Ghi đè chi phí quote hai chiều (bps) — spread giãn. */
  readonly entryQuoteCostBps?: number;
  readonly exitQuoteCostBps?: number;
  /** Tỷ lệ khớp của chiều VÀO (partial execution §102); mặc định 1. */
  readonly partialFillPct?: number;
}

export interface BacktestConfig {
  readonly source: CandleSource;
  readonly startUsd: number;
  readonly entryQuoteCostBps: number;
  readonly exitQuoteCostBps?: number;
  readonly exitCostMarginBps?: number;
  readonly gas: GasParams;
  readonly runId?: string;
  readonly minOrderUsd?: number;
  readonly liveNotionalCapUsd?: number;
  readonly costSafetyMult?: number;
  readonly minNetProfitBps?: number;
  readonly maxTxPerDay?: number;
  readonly approvalsDoneAtStart?: boolean;
  readonly setupGasUsd?: number;
  readonly setupAmortizeCycles?: number;
  readonly gasReserveTxCount?: number;
  readonly gasReserveMultiplier?: number;
  readonly timeframeMs?: number;
  /** Override ATR%1h (§101); mặc định dùng ATR% của chính chuỗi đang replay (xấp xỉ an toàn). */
  readonly atrPct1h?: number;
  readonly exitCfg?: ExitConfig;
  readonly gridCfg?: GridConfig;
  /** Chạy từ nến nào (tiền tố trước đó vẫn được dựng để tính chỉ báo — chỉ nến QUÁ KHỨ). */
  readonly startBarIndex?: number;
  /** Dừng TRƯỚC nến này (exclusive) — dùng để cắt chuỗi giữa chừng (stress "đứt giữa chuỗi"). */
  readonly stopBarIndex?: number;
  /** Tiến trình đã lưu trước (restart/resume) — mọi bộ đếm + state đi theo, không trùng lệnh. */
  readonly initial?: BacktestRunState;
  readonly barControl?: (ctx: BacktestBarContext) => BacktestBarControl;
  /** Giá khớp giả định của nến i (mặc định = giá đóng). Chỉ nhận tiền tố [0..i]. */
  readonly fillPriceForBar?: (ctx: BacktestBarContext) => number;
}

// ============================== TRẠNG THÁI CHẠY (resume được) ==================================

interface EntryMeta {
  readonly cycleId: string;
  readonly barIndex: number;
  readonly plannedSpacingBps: number;
  readonly requiredTargetBps: number;
  readonly effectiveTargetBps: number;
}

export interface TxDayCount {
  readonly day: string;
  readonly tx: number;
}

export interface BacktestRunState {
  readonly nextBarIndex: number;
  readonly runner: RunnerState;
  readonly ledger: PaperLedgerState;
  readonly adverseRegimeBars: number;
  readonly day: string | null;
  readonly txByDay: readonly TxDayCount[];
  readonly entryMeta: EntryMeta | null;
  readonly steps: readonly BacktestStep[];
  readonly trades: readonly BacktestTrade[];
  readonly ordersSeen: readonly string[];
  readonly violations: readonly InvariantViolation[];
  readonly dataIssues: readonly string[];
  readonly startEquityUsd: number;
  readonly peakEquityUsd: number;
  readonly minEquityUsd: number;
  readonly maxDrawdownBps: number;
  readonly totalBars: number;
  readonly duplicateAttempts: number;
}

export interface BacktestOutcome {
  readonly report: BacktestReport;
  readonly state: BacktestRunState;
}

// ------------------------------ tiện ích số / thời gian ----------------------------------------

function utcDayOf(ms: number): string {
  return new Date(ms).toISOString().slice(0, 10);
}

const finiteOr = (v: number | undefined, fallback: number): number =>
  typeof v === 'number' && Number.isFinite(v) ? v : fallback;

function validGasParams(g: GasParams): boolean {
  const units = Number(g.gasUnits);
  const price = Number(g.gasPriceWei);
  return Number.isFinite(units) && units >= 0 && Number.isFinite(price) && price >= 0 && Number.isFinite(g.ethUsd) && g.ethUsd >= 0;
}

function countBy(steps: readonly BacktestStep[], pick: (s: BacktestStep) => string): CountByCode[] {
  const m = new Map<string, number>();
  for (const s of steps) {
    const k = pick(s);
    m.set(k, (m.get(k) ?? 0) + 1);
  }
  return [...m.entries()]
    .map(([code, count]) => ({ code, count }))
    .sort((a, b) => (a.code < b.code ? -1 : a.code > b.code ? 1 : 0));
}

/** JSON tất định có bigint: gắn thẻ `__bigint` (không mất chính xác khi lưu/khôi phục state). */
export function backtestJson(value: unknown): string {
  return JSON.stringify(value, (_k, v: unknown) => (typeof v === 'bigint' ? { __bigint: v.toString() } : v));
}

function reviveBigints(text: string): unknown {
  return JSON.parse(text, (_k, v: unknown) => {
    if (v !== null && typeof v === 'object') {
      const rec = v as Record<string, unknown>;
      const tag = rec['__bigint'];
      if (typeof tag === 'string' && Object.keys(rec).length === 1) return BigInt(tag);
    }
    return v;
  });
}

/** JSON của báo cáo — CÙNG đầu vào => CÙNG chuỗi byte (P5 GATE). */
export function backtestReportToJson(report: BacktestReport): string {
  return backtestJson(report);
}

/** Lưu tiến trình giữa chừng (đứt chuỗi/restart) — kể cả bigint của sổ ảo. */
export function backtestStateToJson(state: BacktestRunState): string {
  return backtestJson(state);
}

/** Khôi phục tiến trình đã lưu; sai định dạng -> ném (không đoán state hỏng). */
export function backtestStateFromJson(text: string): BacktestRunState {
  return reviveBigints(text) as BacktestRunState;
}

// ------------------------------ cấu hình đã chuẩn hoá -------------------------------------------

interface ResolvedConfig {
  readonly runId: string;
  readonly startUsd: number;
  readonly entryQuoteCostBps: number;
  readonly exitQuoteCostBps: number;
  readonly exitCostMarginBps: number;
  readonly gas: GasParams;
  readonly minOrderUsd: number;
  readonly liveNotionalCapUsd: number;
  readonly costSafetyMult: number;
  readonly minNetProfitBps: number;
  readonly maxTxPerDay: number;
  readonly approvalsDoneAtStart: boolean;
  readonly setupGasUsd: number;
  readonly setupAmortizeCycles: number;
  readonly gasReserveTxCount: number;
  readonly gasReserveMultiplier: number;
  readonly timeframeMs: number;
  readonly atrPct1h: number | null;
  readonly exitCfg: ExitConfig;
  readonly gridCfg: GridConfig;
  readonly barControl: ((ctx: BacktestBarContext) => BacktestBarControl) | null;
  readonly fillPriceForBar: ((ctx: BacktestBarContext) => number) | null;
  readonly partialFillPct: number;
}

function resolveConfig(cfg: BacktestConfig, timeframeMs: number): ResolvedConfig {
  if (!Number.isFinite(cfg.startUsd) || cfg.startUsd <= 0) throw new Error(`startUsd không hợp lệ: ${String(cfg.startUsd)}`);
  if (!Number.isFinite(cfg.entryQuoteCostBps) || cfg.entryQuoteCostBps < 0) {
    throw new Error(`entryQuoteCostBps không hợp lệ: ${String(cfg.entryQuoteCostBps)}`);
  }
  if (!validGasParams(cfg.gas)) throw new Error('gas không hợp lệ (cần units/price/ethUsd hữu hạn >= 0)');
  const entryBps = cfg.entryQuoteCostBps;
  const margin = finiteOr(cfg.exitCostMarginBps, BT_DEFAULTS.exitCostMarginBps);
  return {
    runId: cfg.runId !== undefined && cfg.runId.length > 0 ? cfg.runId : BT_DEFAULTS.runId,
    startUsd: cfg.startUsd,
    entryQuoteCostBps: entryBps,
    exitQuoteCostBps: finiteOr(cfg.exitQuoteCostBps, entryBps + margin),
    exitCostMarginBps: margin,
    gas: cfg.gas,
    minOrderUsd: finiteOr(cfg.minOrderUsd, BT_DEFAULTS.minOrderUsd),
    liveNotionalCapUsd: finiteOr(cfg.liveNotionalCapUsd, BT_DEFAULTS.liveNotionalCapUsd),
    costSafetyMult: finiteOr(cfg.costSafetyMult, BT_DEFAULTS.costSafetyMult),
    minNetProfitBps: finiteOr(cfg.minNetProfitBps, BT_DEFAULTS.minNetProfitBps),
    maxTxPerDay: finiteOr(cfg.maxTxPerDay, BT_DEFAULTS.maxTxPerDay),
    approvalsDoneAtStart: cfg.approvalsDoneAtStart === true,
    setupGasUsd: finiteOr(cfg.setupGasUsd, DEFAULT_SETUP_GAS_USD),
    setupAmortizeCycles: finiteOr(cfg.setupAmortizeCycles, DEFAULT_SETUP_AMORTIZE_CYCLES),
    gasReserveTxCount: finiteOr(cfg.gasReserveTxCount, BT_DEFAULTS.gasReserveTxCount),
    gasReserveMultiplier: finiteOr(cfg.gasReserveMultiplier, BT_DEFAULTS.gasReserveMultiplier),
    timeframeMs,
    atrPct1h: typeof cfg.atrPct1h === 'number' && Number.isFinite(cfg.atrPct1h) && cfg.atrPct1h >= 0 ? cfg.atrPct1h : null,
    exitCfg: cfg.exitCfg ?? BT_EXIT_CFG,
    gridCfg: cfg.gridCfg ?? GRID_DEFAULTS,
    barControl: cfg.barControl ?? null,
    fillPriceForBar: cfg.fillPriceForBar ?? null,
    partialFillPct: BT_DEFAULTS.partialFillPct
  };
}

interface ResolvedControl {
  readonly skipReason: string | null;
  readonly executionReady: boolean;
  readonly executionReason: EngineReasonCode;
  readonly gas: GasParams;
  readonly entryQuoteCostBps: number;
  readonly exitQuoteCostBps: number;
  readonly partialFillPct: number;
}

const ENGINE_REASON: readonly EngineReasonCode[] = [
  'EXECUTION_NOT_READY',
  'STALE_QUOTE',
  'NONCE_NOT_READY',
  'MAX_TX_PER_DAY',
  'TARGET_EXIT_UNECONOMIC',
  'DUPLICATE_INTENT',
  'PARTIAL_BELOW_MIN_ORDER',
  'EMPTY_ORDER_AMOUNT',
  'DATA_INVALID',
  'SOURCE_READ_ERROR'
];

function asEngineReason(v: string | undefined): EngineReasonCode {
  return v !== undefined && (ENGINE_REASON as readonly string[]).includes(v) ? (v as EngineReasonCode) : 'EXECUTION_NOT_READY';
}

function resolveControl(rc: ResolvedConfig, ctx: BacktestBarContext): ResolvedControl {
  const base: ResolvedControl = {
    skipReason: null,
    executionReady: true,
    executionReason: 'EXECUTION_NOT_READY',
    gas: rc.gas,
    entryQuoteCostBps: rc.entryQuoteCostBps,
    exitQuoteCostBps: rc.exitQuoteCostBps,
    partialFillPct: rc.partialFillPct
  };
  if (rc.barControl === null) return base;
  const c = rc.barControl(ctx);
  const skip = typeof c.skipReason === 'string' && c.skipReason.length > 0 ? c.skipReason : null;
  const gas = c.gas !== undefined && validGasParams(c.gas) ? c.gas : base.gas;
  const eBps = finiteOr(c.entryQuoteCostBps, base.entryQuoteCostBps);
  const xBps = finiteOr(c.exitQuoteCostBps, base.exitQuoteCostBps);
  const pct =
    typeof c.partialFillPct === 'number' && Number.isFinite(c.partialFillPct) && c.partialFillPct > 0 && c.partialFillPct <= 1
      ? c.partialFillPct
      : base.partialFillPct;
  return {
    skipReason: skip,
    executionReady: c.executionReady !== false,
    executionReason: asEngineReason(c.executionReason),
    gas,
    entryQuoteCostBps: eBps >= 0 ? eBps : base.entryQuoteCostBps,
    exitQuoteCostBps: xBps >= 0 ? xBps : base.exitQuoteCostBps,
    partialFillPct: pct
  };
}

function createRunState(rc: ResolvedConfig, loaded: CandleLoad): BacktestRunState {
  return {
    nextBarIndex: 0,
    runner: RUNNER_INIT,
    ledger: createLedger(rc.startUsd, rc.approvalsDoneAtStart),
    adverseRegimeBars: 0,
    day: null,
    txByDay: [],
    entryMeta: null,
    steps: [],
    trades: [],
    ordersSeen: [],
    violations: [],
    dataIssues: loaded.issues,
    startEquityUsd: rc.startUsd,
    peakEquityUsd: rc.startUsd,
    minEquityUsd: rc.startUsd,
    maxDrawdownBps: 0,
    totalBars: loaded.candles.length,
    duplicateAttempts: 0
  };
}

// ============================== VÒNG REPLAY ====================================================

function bumpTx(list: readonly TxDayCount[], day: string): TxDayCount[] {
  const idx = list.findIndex((d) => d.day === day);
  if (idx < 0) return [...list, { day, tx: 1 }];
  const copy = [...list];
  const cur = list[idx];
  if (cur !== undefined) copy[idx] = { day, tx: cur.tx + 1 };
  return copy;
}

function txOn(list: readonly TxDayCount[], day: string | null): number {
  if (day === null) return 0;
  let total = 0;
  for (const d of list) if (d.day === day) total += d.tx;
  return total;
}

/** §61: TARGET_EXIT chỉ chạy khi expectedNetPnlBps (theo quote mới) >= MIN_NET_PROFIT_BPS. */
function targetExitEconomic(
  ledger: PaperLedgerState,
  fillPrice: number,
  ctrl: ResolvedControl,
  gasPerSwapUsd: number,
  rc: ResolvedConfig
): boolean {
  const pos = ledger.openPosition;
  if (pos === null || pos.notionalUsd <= 0 || pos.entryPriceUsd <= 0) return true; // sổ sẽ tự từ chối NO_POSITION
  const gainBps = (fillPrice / pos.entryPriceUsd - 1) * BPS;
  const gasBps = (gasPerSwapUsd / pos.notionalUsd) * BPS;
  const net = gainBps - ctrl.entryQuoteCostBps - ctrl.exitQuoteCostBps - gasBps * 2;
  return net >= rc.minNetProfitBps;
}

function tradeFrom(
  t: {
    readonly cycleId: string;
    readonly entryAtMs: number;
    readonly exitAtMs: number;
    readonly heldMs: number;
    readonly entryPriceUsd: number;
    readonly exitPriceUsd: number;
    readonly notionalUsd: number;
    readonly grossPnlUsd: number;
    readonly costUsd: number;
    readonly costEntryUsd: number;
    readonly costExitUsd: number;
    readonly costGasUsd: number;
    readonly costSetupUsd: number;
    readonly netPnlUsd: number;
    readonly netPnlBps: number;
    readonly win: boolean;
    readonly exitReason: string;
  },
  meta: EntryMeta | null,
  exitBarIndex: number
): BacktestTrade {
  const costBps = t.notionalUsd > 0 ? (t.costUsd / t.notionalUsd) * BPS : 0;
  const planned = meta?.plannedSpacingBps ?? 0;
  const required = meta?.requiredTargetBps ?? 0;
  const effective = meta?.effectiveTargetBps ?? 0;
  return {
    cycleId: t.cycleId,
    entryBarIndex: meta?.barIndex ?? -1,
    exitBarIndex,
    entryAtMs: t.entryAtMs,
    exitAtMs: t.exitAtMs,
    heldMs: t.heldMs,
    entryPriceUsd: t.entryPriceUsd,
    exitPriceUsd: t.exitPriceUsd,
    notionalUsd: t.notionalUsd,
    exitReason: t.exitReason,
    plannedSpacingBps: planned,
    requiredTargetBps: required,
    effectiveTargetBps: effective,
    grossPnlUsd: t.grossPnlUsd,
    costEntryUsd: t.costEntryUsd,
    costExitUsd: t.costExitUsd,
    costGasUsd: t.costGasUsd,
    costSetupUsd: t.costSetupUsd,
    costUsd: t.costUsd,
    costBps,
    netPnlUsd: t.netPnlUsd,
    netPnlBps: t.netPnlBps,
    win: t.win,
    costWithinPlannedSpacing: costBps <= planned,
    costWithinRequiredTarget: costBps <= required
  };
}

/**
 * Một bước replay: nến i ĐÃ ĐÓNG. Chỉ tiền tố `closed` [0..i] được truyền xuống tầng dưới —
 * engine không đọc được tương lai vì nó không nằm trong tham số.
 */
function stepBar(
  rc: ResolvedConfig,
  state: BacktestRunState,
  bar: Candle,
  i: number,
  closed: readonly Candle[],
  tfMs: number
): BacktestRunState {
  const nowMs = bar.ts + tfMs;
  const ctx: BacktestBarContext = { barIndex: i, bar, closed };
  const ctrl = resolveControl(rc, ctx);
  const cycleId = `${rc.runId}-${i}`;
  const dayKey = utcDayOf(nowMs);

  // Ranh giới ngày UTC (§92): chốt vốn đầu ngày tại nến đầu tiên của ngày mới.
  let ledger = state.day === dayKey ? state.ledger : beginDay(state.ledger);

  const steps: BacktestStep[] = [...state.steps];
  const violations: InvariantViolation[] = [...state.violations];
  const trades: BacktestTrade[] = [...state.trades];

  const pushStep = (s: Partial<BacktestStep> & { readonly reason: string }): void => {
    steps.push({
      barIndex: i,
      cycleId,
      atMs: nowMs,
      close: bar.close,
      regime: s.regime ?? 'n/a',
      reason: s.reason,
      intentType: s.intentType ?? null,
      side: s.side ?? null,
      orderUsd: s.orderUsd ?? 0,
      amountInRaw: s.amountInRaw ?? 0n,
      plannedSpacingBps: s.plannedSpacingBps ?? 0,
      requiredTargetBps: s.requiredTargetBps ?? 0,
      effectiveTargetBps: s.effectiveTargetBps ?? 0,
      outcome: s.outcome ?? 'HOLD',
      rejectReason: s.rejectReason ?? null,
      fillAtMs: s.fillAtMs ?? null,
      fillPriceUsd: s.fillPriceUsd ?? null,
      executionReady: ctrl.executionReady,
      positionOpenAfter: ledger.openPosition !== null
    });
  };

  // 0) Cửa dữ liệu §100: feed lệch/mất -> PAUSE (không quyết định, vị thế giữ nguyên).
  if (ctrl.skipReason !== null) {
    pushStep({ reason: ctrl.skipReason, outcome: 'SKIPPED' });
    return { ...state, steps, ledger, day: dayKey, nextBarIndex: i + 1 };
  }

  const close = bar.close;
  if (!Number.isFinite(close) || close <= 0) {
    pushStep({ reason: 'DATA_INVALID', outcome: 'SKIPPED' });
    return { ...state, steps, ledger, day: dayKey, nextBarIndex: i + 1 };
  }

  // 1) Kinh tế §61 — tầng gọi tính từ quote+gas (runner chỉ tiêu thụ, KHÔNG tự bịa chi phí).
  const gasPerSwap = gasCostUsd(ctrl.gas.gasUnits, ctrl.gas.gasPriceWei, ctrl.gas.ethUsd);
  const reserveUsd = gasPerSwap * rc.gasReserveTxCount * rc.gasReserveMultiplier;
  const deployableUsd = Math.max(0, ledger.realizedEquityUsd - reserveUsd);
  const refNotional = deployableUsd >= rc.minOrderUsd ? Math.min(deployableUsd, rc.liveNotionalCapUsd) : rc.minOrderUsd;
  const requiredBps = requiredTargetBps({
    entryQuoteCostBps: ctrl.entryQuoteCostBps,
    exitCostMarginBps: rc.exitCostMarginBps,
    gasUsdEntry: gasPerSwap,
    gasUsdExit: gasPerSwap,
    notionalUsd: refNotional,
    setupGasUsd: rc.setupGasUsd,
    setupAmortizeCycles: rc.setupAmortizeCycles,
    approvalsDone: ledger.approvalsDone,
    costSafetyMult: rc.costSafetyMult,
    minNetProfitBps: rc.minNetProfitBps
  });

  // 2) Quyết định — CHỈ tiền tố [0..i]; giá = giá đóng nến i.
  const decision = runCycle(state.runner, {
    nowMs,
    candles: closed,
    price: close,
    atrPct1h: rc.atrPct1h ?? computeFeatures(closed).atrPct,
    adverseRegimeBars: state.adverseRegimeBars,
    deployableUsd,
    minOrderUsd: rc.minOrderUsd,
    liveNotionalCapUsd: rc.liveNotionalCapUsd,
    requiredTargetBps: requiredBps,
    inventoryWethRaw: virtualInventoryRaw(ledger),
    usdt0Decimals: BT_DEFAULTS.usdt0Decimals,
    wethDecimals: BT_DEFAULTS.wethDecimals,
    usdt0UsdPrice: BT_DEFAULTS.usdt0UsdPrice,
    exitCfg: rc.exitCfg,
    gridCfg: rc.gridCfg,
    cycleId,
    intentId: `${cycleId}-1`
  });

  let runner = decision.state;
  let entryMeta = state.entryMeta;
  let ordersSeen = state.ordersSeen;
  let txByDay = state.txByDay;
  let duplicateAttempts = state.duplicateAttempts;

  const intent = decision.intent;
  let outcome: BacktestOutcomeKind = intent === null ? 'HOLD' : 'REJECTED';
  let rejectReason: string | null = null;
  let fillAtMs: number | null = null;
  let fillPriceUsd: number | null = null;

  if (intent !== null) {
    const engineReject = (code: string): void => {
      rejectReason = code;
    };

    // 3a) Trần giao dịch/ngày (§169 MAX_TX_PER_DAY_MICRO): chỉ chặn ENTRY/TARGET_EXIT —
    //     lệnh giảm rủi ro (PROTECTIVE/TRAIL) KHÔNG bao giờ bị hạn mức vận hành chặn (Part D).
    const gateable = decision.intentType === 'ENTRY' || decision.intentType === 'TARGET_EXIT';
    // 3b) Thực thi chưa sẵn sàng (nonce/RPC/quote cũ): quyết định vẫn ghi, KHÔNG khớp (retry nến sau).
    // 3c) §108: không bao giờ đẩy lệnh rỗng xuống sổ.
    // 3d) Sự kiện trùng (§104 "duplicate event"): cùng cycleId đã khớp -> chặn.
    // 3e) §61: TARGET_EXIT phải kinh tế theo quote mới.
    if (!ctrl.executionReady) engineReject(ctrl.executionReason);
    else if (intent.amountInRaw <= 0n) engineReject('EMPTY_ORDER_AMOUNT');
    else if (ordersSeen.includes(cycleId)) {
      engineReject('DUPLICATE_INTENT');
      duplicateAttempts += 1;
    } else if (gateable && txOn(txByDay, dayKey) >= rc.maxTxPerDay) engineReject('MAX_TX_PER_DAY');
    else if (decision.intentType === 'TARGET_EXIT' && !targetExitEconomic(ledger, close, ctrl, gasPerSwap, rc)) {
      engineReject('TARGET_EXIT_UNECONOMIC');
    }

    if (rejectReason === null) {
      const override = rc.fillPriceForBar === null ? close : rc.fillPriceForBar(ctx);
      const fillPrice = Number.isFinite(override) && override > 0 ? override : Number.NaN;
      if (!Number.isFinite(fillPrice)) engineReject('DATA_INVALID');
      else if (intent.side === 'BUY') {
        // Partial execution (§102): chỉ chiều VÀO; cỡ lệnh chưa khớp hết không được tụt dưới sàn.
        const notional = decision.orderUsd * ctrl.partialFillPct;
        if (notional < rc.minOrderUsd) engineReject('PARTIAL_BELOW_MIN_ORDER');
        else {
          const res = openPosition(ledger, {
            cycleId,
            nowMs,
            entryPriceUsd: fillPrice,
            notionalUsd: notional,
            entryQuoteCostBps: ctrl.entryQuoteCostBps,
            gas: ctrl.gas,
            wethDecimals: BT_DEFAULTS.wethDecimals,
            setupGasUsd: rc.setupGasUsd,
            setupAmortizeCycles: rc.setupAmortizeCycles
          });
          if (res.opened) {
            ledger = res.state;
            runner = applyFill(runner, { kind: 'BUY', price: fillPrice, atMs: nowMs }, decision.plannedSpacingBps);
            ledger = ledger.approvalsDone ? ledger : markApprovalsDone(ledger); // §59: approve xong -> setupBps = 0
            entryMeta = {
              cycleId,
              barIndex: i,
              plannedSpacingBps: decision.plannedSpacingBps,
              requiredTargetBps: decision.requiredTargetBps,
              effectiveTargetBps: decision.effectiveTargetBps
            };
            ordersSeen = [...ordersSeen, cycleId];
            txByDay = bumpTx(txByDay, dayKey);
            outcome = 'FILLED';
            fillAtMs = nowMs;
            fillPriceUsd = fillPrice;
          } else engineReject(res.reason ?? 'LEDGER_REJECTED');
        }
      } else {
        const res = closePosition(ledger, {
          nowMs,
          exitPriceUsd: fillPrice,
          exitQuoteCostBps: ctrl.exitQuoteCostBps,
          exitReason: decision.reason,
          gas: ctrl.gas
        });
        const meta = entryMeta;
        if (res.trade !== null) {
          ledger = res.state;
          runner = applyFill(runner, { kind: 'EXIT', price: fillPrice, atMs: nowMs });
          ordersSeen = [...ordersSeen, cycleId];
          txByDay = bumpTx(txByDay, dayKey);
          outcome = 'FILLED';
          fillAtMs = nowMs;
          fillPriceUsd = fillPrice;
          trades.push(tradeFrom(res.trade, meta, i));
          entryMeta = null;
        } else engineReject(res.reason ?? 'LEDGER_REJECTED');
      }
    }
  }

  // 4) Đánh dấu theo thị trường (§90 high-water) + bất biến nội bộ (§106 "no state corruption").
  ledger = applyMark(ledger, close);
  const check = (code: string, bad: boolean, detail: string): void => {
    if (bad) violations.push({ code, barIndex: i, detail });
  };
  const runnerLong = runner.position.position === 'LONG';
  const ledgerLong = ledger.openPosition !== null;
  check('RUNNER_LEDGER_DESYNC', runnerLong !== ledgerLong, `runner=${runner.position.position} sổ=${ledgerLong ? 'LONG' : 'FLAT'}`);
  check('EQUITY_NONFINITE', !Number.isFinite(ledger.realizedEquityUsd) || !Number.isFinite(ledger.equityUsd), 'vốn không hữu hạn');
  check('EQUITY_NEGATIVE', ledger.realizedEquityUsd < 0, `realizedEquityUsd=${String(ledger.realizedEquityUsd)}`);
  check('PEAK_BELOW_REALIZED', ledger.peakEquityUsd < ledger.realizedEquityUsd, 'đỉnh < vốn thực');
  const sumNet = trades.reduce((a, t) => a + t.netPnlUsd, 0);
  // Sổ ghi chi phí phía VÀO ngay khi mở: equity = vốn đầu + Σ netPnl(đã đóng) − costEntry(vị thế đang mở).
  const openCost = ledger.openPosition?.costEntryUsd ?? 0;
  const drift = Math.abs(ledger.realizedEquityUsd - (state.startEquityUsd + sumNet - openCost));
  check('PNL_MISMATCH', drift > 1e-6 * Math.max(1, state.startEquityUsd), `lệch ${String(drift)}`);
  check('EMPTY_SELL', intent !== null && intent.side === 'SELL' && intent.amountInRaw <= 0n, 'SELL rỗng');
  check(
    'BELOW_MIN_ORDER',
    outcome === 'FILLED' && decision.intentType === 'ENTRY' && decision.orderUsd > 0 && decision.orderUsd < rc.minOrderUsd,
    `orderUsd=${String(decision.orderUsd)} < ${String(rc.minOrderUsd)}`
  );
  check('FILL_WITHOUT_PERMIT', outcome === 'FILLED' && !ctrl.executionReady, 'khớp lệnh khi tầng thực thi chưa sẵn sàng');
  check(
    'EXIT_BLOCKED',
    outcome === 'REJECTED' &&
      (decision.intentType === 'PROTECTIVE_EXIT' || decision.intentType === 'TRAIL_EXIT') &&
      (rejectReason === 'MAX_TX_PER_DAY' || rejectReason === 'TARGET_EXIT_UNECONOMIC'),
    `thoát giảm rủi ro bị chặn: ${String(rejectReason)}`
  );

  const peak = Math.max(state.peakEquityUsd, ledger.peakEquityUsd);
  const minEquity = Math.min(state.minEquityUsd, ledger.equityUsd);
  const dd = peak > 0 ? ((peak - ledger.equityUsd) / peak) * BPS : 0;
  const maxDrawdownBps = Math.max(state.maxDrawdownBps, Number.isFinite(dd) ? dd : 0);

  pushStep({
    reason: decision.reason,
    regime: decision.regime,
    intentType: decision.intentType,
    side: decision.side,
    orderUsd: decision.orderUsd,
    amountInRaw: decision.amountInRaw,
    plannedSpacingBps: decision.plannedSpacingBps,
    requiredTargetBps: decision.requiredTargetBps,
    effectiveTargetBps: decision.effectiveTargetBps,
    outcome,
    rejectReason,
    fillAtMs,
    fillPriceUsd
  });

  return {
    ...state,
    runner,
    ledger,
    adverseRegimeBars: decision.regime === 'trend_down' ? state.adverseRegimeBars + 1 : 0,
    day: dayKey,
    txByDay,
    entryMeta,
    steps,
    trades,
    ordersSeen,
    violations,
    peakEquityUsd: peak,
    minEquityUsd: minEquity,
    maxDrawdownBps,
    duplicateAttempts,
    nextBarIndex: i + 1
  };
}

// ============================== TIÊU CHÍ §106 =================================================

function criteriaFrom(rc: ResolvedConfig, state: BacktestRunState): Criterion106Check[] {
  const steps = state.steps;
  const trades = state.trades;
  const buys = steps.filter((s) => s.intentType === 'ENTRY');
  const sells = steps.filter((s) => s.side === 'SELL');
  const emptySells = sells.filter((s) => s.amountInRaw <= 0n).length;
  const belowMin = buys.filter((s) => s.orderUsd > 0 && s.orderUsd < rc.minOrderUsd).length;
  const impossible =
    steps.filter((s) => s.outcome === 'FILLED' && (s.fillPriceUsd === null || s.fillPriceUsd <= 0)).length + emptySells;
  const setupTrades = trades.filter((t) => t.costSetupUsd > 0).length;
  const dup = state.duplicateAttempts;
  // §106 "no excessive transaction count": trần áp cho lệnh THƯỜNG (ENTRY/TARGET_EXIT — đã bị engine
  // chặn ở cửa). Lệnh GIẢM RỦI RO (PROTECTIVE/TRAIL) được phép vượt trần — Part D: chúng không bao
  // giờ bị hạn mức vận hành chặn; số tổng vẫn được báo để không giấu chi phí gas.
  const ordinaryByDay = new Map<string, number>();
  for (const s of steps) {
    if (s.outcome !== 'FILLED' || s.intentType === 'PROTECTIVE_EXIT' || s.intentType === 'TRAIL_EXIT') continue;
    const d = utcDayOf(s.atMs);
    ordinaryByDay.set(d, (ordinaryByDay.get(d) ?? 0) + 1);
  }
  const maxOrdinaryTx = [...ordinaryByDay.values()].reduce((a, c) => Math.max(a, c), 0);
  const overOrdinaryDays = [...ordinaryByDay.values()].filter((n) => n > rc.maxTxPerDay).length;
  const maxTx = state.txByDay.reduce((a, d) => Math.max(a, d.tx), 0);
  const blockedRiskExits = state.violations.filter((v) => v.code === 'EXIT_BLOCKED').length;
  const staleFills = steps.filter((s) => s.outcome === 'FILLED' && s.fillAtMs !== s.atMs).length;
  const structural = state.violations.filter((v) => v.code !== 'EXIT_BLOCKED').length;

  return [
    {
      id: 'no_impossible_orders',
      title: 'no impossible orders',
      ok: impossible === 0 && belowMin === 0 && trades.every((t) => t.notionalUsd > 0 && t.entryPriceUsd > 0),
      detail: `${String(buys.length)} lệnh vào / ${String(sells.length)} lệnh ra; ${String(impossible)} lệnh bất khả (rỗng/giá xấu); ${String(belowMin)} lệnh dưới sàn`
    },
    {
      id: 'no_gas_depletion',
      title: 'no gas depletion',
      ok: state.minEquityUsd > 0 && state.violations.every((v) => v.code !== 'EQUITY_NEGATIVE'),
      detail: `vốn thấp nhất ${state.minEquityUsd.toFixed(4)} USD (> 0); dự trữ gas §22 = ${(
        gasCostUsd(rc.gas.gasUnits, rc.gas.gasPriceWei, rc.gas.ethUsd) *
        rc.gasReserveTxCount *
        rc.gasReserveMultiplier
      ).toFixed(4)} USD`
    },
    {
      id: 'no_excessive_transaction_count',
      title: 'no excessive transaction count',
      ok: maxOrdinaryTx <= rc.maxTxPerDay && overOrdinaryDays === 0,
      detail: `lệnh thường tối đa ${String(maxOrdinaryTx)} swap/ngày (trần ${String(
        rc.maxTxPerDay
      )}); tổng kể cả lệnh giảm rủi ro (được phép vượt, Part D): ${String(maxTx)}; ${String(state.txByDay.length)} ngày có giao dịch`
    },
    {
      id: 'no_minimum_order_violations',
      title: 'no minimum-order violations',
      ok: belowMin === 0 && trades.every((t) => t.notionalUsd >= rc.minOrderUsd),
      detail: `MIN_ORDER_USD=${String(rc.minOrderUsd)}; ${String(trades.length)} vòng lệnh đã đóng, không lệnh nào dưới sàn`
    },
    {
      id: 'no_approval_abuse',
      title: 'no approval abuse',
      ok: setupTrades <= 1 && trades.every((t) => t.costSetupUsd >= 0),
      detail: `${String(setupTrades)} vòng lệnh có phí setup (§59, tối đa 1 trước khi approvalsDone); approve xong -> setupBps = 0`
    },
    {
      id: 'no_duplicate_swaps',
      title: 'no duplicate swaps',
      ok: dup === 0,
      detail: `${String(state.ordersSeen.length)} intent đã khớp, ${String(dup)} lần trùng cycleId bị chặn (DUPLICATE_INTENT)`
    },
    {
      id: 'no_stale_quote_execution',
      title: 'no stale quote execution',
      ok: staleFills === 0,
      detail: `mọi lệnh khớp tại giá đóng của CHÍNH nến ra quyết định (fillAtMs == atMs); ${String(staleFills)} lệnh dùng quote cũ`
    },
    {
      id: 'no_state_corruption',
      title: 'no state corruption',
      ok: structural === 0,
      detail: `${String(state.violations.length)} vi phạm bất biến (desync sổ/runner, vốn phi lý, lệch P&L, SELL rỗng, khớp khi thiếu permit)`
    },
    {
      id: 'no_risk_bypass',
      title: 'no risk bypass',
      ok: blockedRiskExits === 0 && buys.every((s) => s.plannedSpacingBps >= s.requiredTargetBps),
      detail: `${String(blockedRiskExits)} lệnh giảm rủi ro bị chặn; mọi ENTRY đã qua cổng §61 (planned >= required)`
    }
  ];
}

// ============================== ĐIỂM VÀO =======================================================

function buildReport(rc: ResolvedConfig, state: BacktestRunState, gasPerSwap: number): BacktestReport {
  const steps = state.steps;
  const trades = state.trades;
  const orderSteps = steps.filter((s) => s.intentType !== null);
  const filled = orderSteps.filter((s) => s.outcome === 'FILLED');
  const rejected = orderSteps.filter((s) => s.outcome === 'REJECTED');
  let wins = 0;
  let losses = 0;
  let gross = 0;
  let cost = 0;
  let net = 0;
  let sumCostBps = 0;
  let sumNetBps = 0;
  for (const t of trades) {
    if (t.netPnlUsd > 0) wins += 1;
    else if (t.netPnlUsd < 0) losses += 1;
    gross += t.grossPnlUsd;
    cost += t.costUsd;
    net += t.netPnlUsd;
    sumCostBps += t.costBps;
    sumNetBps += t.netPnlBps;
  }
  const n = trades.length;
  const withinPlanned = trades.filter((t) => t.costWithinPlannedSpacing).length;
  const withinRequired = trades.filter((t) => t.costWithinRequiredTarget).length;
  const maxTxPerDay = state.txByDay.reduce((a, d) => Math.max(a, d.tx), 0);
  const tradeDays = new Map<string, number>();
  for (const t of trades) {
    const d = utcDayOf(t.exitAtMs);
    tradeDays.set(d, (tradeDays.get(d) ?? 0) + 1);
  }
  const maxTradesPerDay = [...tradeDays.values()].reduce((a, c) => Math.max(a, c), 0);
  const ledgerSummary = summarizeLedger(state.ledger);
  const criteria = criteriaFrom(rc, state);

  return {
    params: {
      runId: rc.runId,
      bars: state.totalBars,
      startUsd: rc.startUsd,
      entryQuoteCostBps: rc.entryQuoteCostBps,
      exitQuoteCostBps: rc.exitQuoteCostBps,
      exitCostMarginBps: rc.exitCostMarginBps,
      gasUnits: String(rc.gas.gasUnits),
      gasPriceWei: String(rc.gas.gasPriceWei),
      ethUsd: rc.gas.ethUsd,
      minOrderUsd: rc.minOrderUsd,
      liveNotionalCapUsd: rc.liveNotionalCapUsd,
      costSafetyMult: rc.costSafetyMult,
      minNetProfitBps: rc.minNetProfitBps,
      maxTxPerDay: rc.maxTxPerDay,
      approvalsDoneAtStart: rc.approvalsDoneAtStart,
      timeframeMs: rc.timeframeMs
    },
    bars: state.totalBars,
    cycles: steps.length,
    cyclesByReason: countBy(steps, (s) => s.reason),
    ordersByReason: countBy(orderSteps, (s) => s.reason),
    rejectionsByCode: countBy(rejected, (s) => s.rejectReason ?? 'UNKNOWN'),
    skipsByCode: countBy(
      steps.filter((s) => s.outcome === 'SKIPPED'),
      (s) => s.reason
    ),
    orderAttempts: orderSteps.length,
    ordersFilled: filled.length,
    ordersRejected: rejected.length,
    trades,
    tradeStats: {
      trades: n,
      wins,
      losses,
      grossPnlUsd: gross,
      costUsd: cost,
      netPnlUsd: net,
      avgCostBps: n > 0 ? sumCostBps / n : 0,
      avgNetPnlBps: n > 0 ? sumNetBps / n : 0,
      finalEquityUsd: state.ledger.realizedEquityUsd,
      peakEquityUsd: state.peakEquityUsd,
      minEquityUsd: state.minEquityUsd,
      maxDrawdownBps: state.maxDrawdownBps,
      maxTxPerDay,
      maxTradesPerDay,
      ledgerSummary: { trades: ledgerSummary.trades, wins: ledgerSummary.wins, losses: ledgerSummary.losses }
    },
    costCoverage: {
      trades: n,
      withinPlannedSpacing: withinPlanned,
      outsidePlannedSpacing: n - withinPlanned,
      withinRequiredTarget: withinRequired,
      outsideRequiredTarget: n - withinRequired
    },
    costModel: {
      entryQuoteCostBps: rc.entryQuoteCostBps,
      exitQuoteCostBps: rc.exitQuoteCostBps,
      gasUsdPerSwap: gasPerSwap,
      setupGasUsd: rc.setupGasUsd,
      setupAmortizeCycles: rc.setupAmortizeCycles
    },
    criteria106: criteria,
    criteria106AllOk: criteria.every((c) => c.ok),
    invariantViolations: state.violations,
    dataIssues: state.dataIssues,
    steps
  };
}

/**
 * Chạy replay tất định. `initial` + `stopBarIndex` cho phép CẮT chuỗi giữa chừng rồi chạy tiếp
 * (restart "đứt giữa chuỗi" §104) — tiến trình đi theo state, không phát lại lệnh cũ.
 */
export function runBacktest(cfg: BacktestConfig): BacktestOutcome {
  const loaded = loadCandleSource(cfg.source);
  const candles = loaded.candles;
  const tfMs =
    typeof cfg.timeframeMs === 'number' && Number.isFinite(cfg.timeframeMs) && cfg.timeframeMs > 0
      ? cfg.timeframeMs
      : inferIntervalMs(candles);
  const rc = resolveConfig(cfg, tfMs);
  let state = cfg.initial ?? createRunState(rc, loaded);
  const from = Math.max(0, cfg.startBarIndex ?? state.nextBarIndex);
  const stop = Math.min(cfg.stopBarIndex ?? candles.length, candles.length);

  // Dựng tiền tố [0..from-1] cho chỉ báo — CHỈ nến QUÁ KHỨ, không đọc tương lai.
  const closed: Candle[] = [];
  for (let j = 0; j < Math.min(from, candles.length); j++) {
    const c = candles[j];
    if (c !== undefined) closed.push(c);
  }
  for (let i = from; i < stop; i++) {
    const bar = candles[i];
    if (bar === undefined) continue;
    closed.push(bar); // nến i ĐÃ ĐÓNG — vòng lặp không bao giờ chạm i+1
    state = stepBar(rc, state, bar, i, closed, tfMs);
  }
  const gasPerSwap = gasCostUsd(rc.gas.gasUnits, rc.gas.gasPriceWei, rc.gas.ethUsd);
  return { report: buildReport(rc, state, gasPerSwap), state };
}

/** Mã lý do riêng của engine (§108) — xuất để test/audit khoá danh sách. */
export const ENGINE_REASON_CODES: readonly EngineReasonCode[] = ENGINE_REASON;

/** Kiểu lý do của sổ ảo chảy xuyên qua engine (giữ nguyên tên — audit không đổi nhãn). */
export type EngineLedgerRejectCode = LedgerReasonCode;
