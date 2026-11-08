/**
 * Sổ ảo PAPER (§134: "DRY_RUN + a virtual ledger ... Never signs or broadcasts").
 *
 * Mở/đóng vị thế theo giá khớp GIẢ ĐỊNH do caller truyền (caller chịu trách nhiệm truyền
 * giá thoát an toàn tối thiểu của quote — §134), áp cost model §61/§63/§59 từ
 * `src/strategy/economics.ts`, giữ đúng các con số rủi ro cho breaker (`RiskInput` của
 * `src/engine/breaker.ts`) và xuất trade log kèm mã lý do §108 do tầng chiến lược truyền.
 *
 * THUẦN & TẤT ĐỊNH: không I/O, không đọc đồng hồ (mọi mốc thời gian qua `nowMs` của caller),
 * không tự sinh id (`cycleId` của caller), không bao giờ ký/phát giao dịch.
 * Cùng chuỗi thao tác ⇒ cùng state, cùng `ledgerToJson` từng byte.
 *
 * Luật chi phí (mỗi khoản đúng MỘT chủ, không đếm hai lần — §61/§62):
 *  - phí pool + impact + basis: bps do caller truyền từ quote thật (`entryQuoteCostBps` lúc mở,
 *    `exitQuoteCostBps` lúc đóng), quy USD theo notional: bps/1e4 x notionalUsd;
 *  - gas: mô hình §63 qua `gasCostUsd` — tính MỘT lần, áp cho CẢ HAI chiều (giống pipeline);
 *    caller có thể override mô hình gas phía thoát (gas sốt) khi gọi `closePosition`;
 *  - setup/approval (§59): `setupBpsOfNotional` phân bổ MỘT lần mỗi vòng lệnh khi chưa
 *    `approvalsDone`; đã đủ 2 approval -> 0.
 *  - SLIPPAGE KHÔNG BAO GIỜ LÀ CHI PHÍ (§65): API cố ý KHÔNG có tham số slippage — không có
 *    đường nào để trừ nó như một khoản chi phí.
 *
 * Kế toán: chi phí ghi nhận KHI PHÁT SINH — phí vào + gas vào + setup trừ `realizedEquityUsd`
 * lúc mở; phí ra + gas ra trừ lúc đóng. Bất biến (test khoá): sau một vòng lệnh,
 * equity = vốn ban đầu + netPnlUsd. `equityUsd` là bản nhìn cho breaker: mặc định bằng sổ gốc,
 * `applyMark` cập nhật theo giá đánh dấu; `peakEquityUsd` chỉ tăng (high-water, §90).
 * USD dùng number có chốt (mọi phép chia guard > 0, không NaN); lượng token ảo giữ bằng bigint
 * (floor qua `toRawAmountUsd` — không bao giờ tiêu quá notional).
 *
 * Vòng dùng chuẩn của engine: openPosition -> applyMark(mỗi tick) -> toRiskInput -> closePosition
 * -> beginDay (mốc UTC mới) -> markApprovalsDone (một lần, khi đủ 2 approval).
 */
import {
  DEFAULT_SETUP_AMORTIZE_CYCLES,
  DEFAULT_SETUP_GAS_USD,
  gasCostUsd,
  setupBpsOfNotional
} from '../strategy/economics.js';
import { toRawAmountUsd } from '../strategy/capital.js';
import type { RiskInput } from '../engine/breaker.js';

/** §61: mọi giá trị chi phí tính theo bps của notional. */
const BPS = 10_000;

/** Mã lý do §108 của sổ (SCREAMING_SNAKE, không có nhánh im lặng). */
export type LedgerReasonCode =
  | 'LEDGER_INVALID_INPUT'
  | 'INVALID_EXIT_REASON'
  | 'POSITION_ALREADY_OPEN'
  | 'NO_POSITION'
  | 'INSUFFICIENT_EQUITY';

/** §63: mô hình gas một chiều; `gasCostUsd` quy đổi (nhận cả bigint từ chain). */
export interface GasParams {
  readonly gasUnits: number | bigint;
  readonly gasPriceWei: number | bigint;
  readonly ethUsd: number;
}

/** Vị thế ảo đang mở — đúng MỘT tại một thời điểm (§87 long-only micro). */
export interface OpenPosition {
  readonly cycleId: string;
  readonly entryPriceUsd: number;
  readonly entryAtMs: number;
  readonly notionalUsd: number;
  /** Lượng WETH ảo đang giữ (raw, bigint; floor — không vượt notional). */
  readonly qtyWethRaw: bigint;
  readonly entryQuoteCostBps: number;
  /** Tổng chi phí phía VÀO đã trừ equity lúc mở (phí + gas + setup). */
  readonly costEntryUsd: number;
  readonly costEntryFeeUsd: number;
  readonly costGasEntryUsd: number;
  readonly costSetupUsd: number;
  /** Mô hình gas lúc mở — dùng lại cho chiều thoát nếu caller không override. */
  readonly gas: GasParams;
}

/** Bản ghi một vòng lệnh đã đóng — audit đọc được là hiểu vì sao (§108). */
export interface ClosedTrade {
  readonly cycleId: string;
  readonly entryAtMs: number;
  readonly exitAtMs: number;
  /** Thời gian giữ (ms). */
  readonly heldMs: number;
  readonly entryPriceUsd: number;
  readonly exitPriceUsd: number;
  readonly notionalUsd: number;
  readonly qtyWethRaw: bigint;
  readonly entryQuoteCostBps: number;
  readonly exitQuoteCostBps: number;
  readonly grossPnlUsd: number;
  /** Tổng chi phí vòng lệnh: phí x2 + gas x2 + setup (khi chưa approvalsDone). */
  readonly costUsd: number;
  readonly costEntryUsd: number;
  readonly costExitUsd: number;
  /** Gas của CẢ vòng lệnh (vào + ra). */
  readonly costGasUsd: number;
  /** Gas RIÊNG vế VÀO (cho sổ lệnh §4 ghi từng vế — số đã đo lúc mở, không suy lại). */
  readonly costGasEntryUsd: number;
  /** Gas RIÊNG vế RA. */
  readonly costGasExitUsd: number;
  readonly costSetupUsd: number;
  readonly netPnlUsd: number;
  /** netPnlUsd / notionalUsd x 1e4 (§61: bps của notional). */
  readonly netPnlBps: number;
  /** netPnlUsd > 0. */
  readonly win: boolean;
  /** Mã lý do §108 do tầng chiến lược truyền (vd TARGET_HIT / STOP_ATR / TRAIL_GIVEBACK). */
  readonly exitReason: string;
}

/**
 * State sổ ảo. Các trường breaker cần khớp 1-1 `RiskInput` (qua `toRiskInput`).
 * `realizedEquityUsd` = sổ gốc (chỉ đổi khi mở/đóng); `equityUsd` = bản nhìn mới nhất cho
 * breaker (mặc định bằng sổ gốc; `applyMark` thay bằng giá đánh dấu).
 */
export interface PaperLedgerState {
  readonly realizedEquityUsd: number;
  readonly equityUsd: number;
  /** Vốn đầu ngày (UTC) — chốt bằng `beginDay` tại ranh giới ngày, caller gọi. */
  readonly dayStartEquityUsd: number;
  /** Đỉnh vốn từ trước tới nay (high-water) — chỉ tăng. */
  readonly peakEquityUsd: number;
  readonly consecutiveLosses: number;
  /** Lần đóng lệnh thua gần nhất (cooldown §92); null = chưa từng thua. */
  readonly lastLossAtMs: number | null;
  /** §59: đã có đủ 2 approval -> setupBps = 0. Do `markApprovalsDone` bật, một chiều. */
  readonly approvalsDone: boolean;
  readonly openPosition: OpenPosition | null;
  readonly closedTrades: readonly ClosedTrade[];
}

export interface OpenResult {
  readonly state: PaperLedgerState;
  readonly opened: boolean;
  readonly reason: LedgerReasonCode | null;
}

export interface CloseResult {
  readonly state: PaperLedgerState;
  readonly trade: ClosedTrade | null;
  readonly reason: LedgerReasonCode | null;
}

export interface OpenPositionInput {
  /** Id chu kỳ do caller sinh (§87 — sổ không tự sinh id). */
  readonly cycleId: string;
  readonly nowMs: number;
  /** Giá khớp GIẢ ĐỊNH phía vào (từ quote, minimum-safe output — §134). */
  readonly entryPriceUsd: number;
  readonly notionalUsd: number;
  /** §61: chi phí phía vào từ quote (phí pool + impact + lệch feed/pool). */
  readonly entryQuoteCostBps: number;
  readonly gas: GasParams;
  /** Decimals WETH (allowlist Arbitrum: 18) — cho lượng ảo bigint. */
  readonly wethDecimals: number;
  /** §59: chi phí approve một lần; mặc định DEFAULT_SETUP_GAS_USD (B10). */
  readonly setupGasUsd?: number;
  /** §59: số kỳ phân bổ; mặc định DEFAULT_SETUP_AMORTIZE_CYCLES (B10). */
  readonly setupAmortizeCycles?: number;
}

export interface ClosePositionInput {
  readonly nowMs: number;
  /** Giá khớp GIẢ ĐỊNH phía ra (quote thoát; minimum-safe output — §134). */
  readonly exitPriceUsd: number;
  /** §61: chi phí phía ra từ quote thật lúc thoát. */
  readonly exitQuoteCostBps: number;
  /** Mã lý do §108 từ tầng chiến lược — SCREAMING_SNAKE. */
  readonly exitReason: string;
  /** Mô hình gas lúc thoát; bỏ trống -> dùng mô hình lúc mở. */
  readonly gas?: GasParams;
}

export interface LedgerSummary {
  readonly trades: number;
  readonly wins: number;
  readonly losses: number;
  readonly grossPnlUsd: number;
  readonly costUsd: number;
  readonly netPnlUsd: number;
}

/** Mã SCREAMING_SNAKE hợp lệ (§108) — kiểm hình dạng, không bắt thuộc một union cố định. */
const EXIT_REASON_RE = /^[A-Z][A-Z0-9_]*$/;

function validGas(g: GasParams): boolean {
  const units = Number(g.gasUnits);
  const price = Number(g.gasPriceWei);
  return (
    Number.isFinite(units) &&
    units >= 0 &&
    Number.isFinite(price) &&
    price >= 0 &&
    Number.isFinite(g.ethUsd) &&
    g.ethUsd >= 0
  );
}

/**
 * Khởi tạo sổ. Vốn không dùng được (NaN/âm) -> 0 kèm hành vi OBSERVE_ONLY tự nhiên:
 * mọi lệnh mở sau đó bị INSUFFICIENT_EQUITY (§44 tinh thần) — không có NaN trong sổ.
 */
export function createLedger(initialEquityUsd: number, approvalsDone = false): PaperLedgerState {
  const equityUsd = Number.isFinite(initialEquityUsd) && initialEquityUsd > 0 ? initialEquityUsd : 0;
  return {
    realizedEquityUsd: equityUsd,
    equityUsd,
    dayStartEquityUsd: equityUsd,
    peakEquityUsd: equityUsd,
    consecutiveLosses: 0,
    lastLossAtMs: null,
    approvalsDone,
    openPosition: null,
    closedTrades: []
  };
}

function openInputProblem(input: OpenPositionInput): LedgerReasonCode | null {
  if (typeof input.cycleId !== 'string' || input.cycleId.length === 0) return 'LEDGER_INVALID_INPUT';
  if (!Number.isFinite(input.nowMs) || input.nowMs < 0) return 'LEDGER_INVALID_INPUT';
  if (!Number.isFinite(input.entryPriceUsd) || input.entryPriceUsd <= 0) return 'LEDGER_INVALID_INPUT';
  if (!Number.isFinite(input.notionalUsd) || input.notionalUsd <= 0) return 'LEDGER_INVALID_INPUT';
  if (!Number.isFinite(input.entryQuoteCostBps) || input.entryQuoteCostBps < 0) return 'LEDGER_INVALID_INPUT';
  if (!validGas(input.gas)) return 'LEDGER_INVALID_INPUT';
  if (!Number.isInteger(input.wethDecimals) || input.wethDecimals < 0 || input.wethDecimals > 36) {
    return 'LEDGER_INVALID_INPUT';
  }
  const setupGas = input.setupGasUsd;
  if (setupGas !== undefined && (!Number.isFinite(setupGas) || setupGas < 0)) return 'LEDGER_INVALID_INPUT';
  const amortize = input.setupAmortizeCycles;
  if (amortize !== undefined && (!Number.isFinite(amortize) || amortize <= 0)) return 'LEDGER_INVALID_INPUT';
  return null;
}

function closeInputProblem(input: ClosePositionInput): LedgerReasonCode | null {
  if (typeof input.exitReason !== 'string' || !EXIT_REASON_RE.test(input.exitReason)) return 'INVALID_EXIT_REASON';
  if (!Number.isFinite(input.nowMs) || input.nowMs < 0) return 'LEDGER_INVALID_INPUT';
  if (!Number.isFinite(input.exitPriceUsd) || input.exitPriceUsd <= 0) return 'LEDGER_INVALID_INPUT';
  if (!Number.isFinite(input.exitQuoteCostBps) || input.exitQuoteCostBps < 0) return 'LEDGER_INVALID_INPUT';
  if (input.gas !== undefined && !validGas(input.gas)) return 'LEDGER_INVALID_INPUT';
  return null;
}

/**
 * Mở vị thế ảo tại giá khớp caller truyền. Chi phí phía vào (phí quote + gas + setup) trừ
 * `realizedEquityUsd` ngay. Từ chối §108: input hỏng, đang có vị thế (§87), vượt equity
 * (spot long-only, không đòn bẩy), hoặc cỡ lệnh floor về 0 đơn vị raw.
 */
export function openPosition(state: PaperLedgerState, input: OpenPositionInput): OpenResult {
  const problem = openInputProblem(input);
  if (problem !== null) return { state, opened: false, reason: problem };
  if (state.openPosition !== null) return { state, opened: false, reason: 'POSITION_ALREADY_OPEN' };
  if (input.notionalUsd > state.realizedEquityUsd) return { state, opened: false, reason: 'INSUFFICIENT_EQUITY' };

  const qtyWethRaw = toRawAmountUsd(input.notionalUsd, input.entryPriceUsd, input.wethDecimals);
  if (qtyWethRaw <= 0n) return { state, opened: false, reason: 'LEDGER_INVALID_INPUT' };

  const costGasEntryUsd = gasCostUsd(input.gas.gasUnits, input.gas.gasPriceWei, input.gas.ethUsd);
  const costEntryFeeUsd = (input.entryQuoteCostBps / BPS) * input.notionalUsd;
  const costSetupUsd = state.approvalsDone
    ? 0
    : (setupBpsOfNotional(
        input.setupGasUsd ?? DEFAULT_SETUP_GAS_USD,
        input.setupAmortizeCycles ?? DEFAULT_SETUP_AMORTIZE_CYCLES,
        input.notionalUsd
      ) /
        BPS) *
      input.notionalUsd;
  const costEntryUsd = costEntryFeeUsd + costGasEntryUsd + costSetupUsd;
  const realizedEquityUsd = state.realizedEquityUsd - costEntryUsd;

  if (
    !Number.isFinite(costEntryFeeUsd) ||
    !Number.isFinite(costGasEntryUsd) ||
    !Number.isFinite(costSetupUsd) ||
    !Number.isFinite(costEntryUsd) ||
    !Number.isFinite(realizedEquityUsd)
  ) {
    return { state, opened: false, reason: 'LEDGER_INVALID_INPUT' };
  }

  const openPosition_: OpenPosition = {
    cycleId: input.cycleId,
    entryPriceUsd: input.entryPriceUsd,
    entryAtMs: input.nowMs,
    notionalUsd: input.notionalUsd,
    qtyWethRaw,
    entryQuoteCostBps: input.entryQuoteCostBps,
    costEntryUsd,
    costEntryFeeUsd,
    costGasEntryUsd,
    costSetupUsd,
    gas: input.gas
  };
  const next: PaperLedgerState = {
    ...state,
    realizedEquityUsd,
    equityUsd: realizedEquityUsd,
    peakEquityUsd: Math.max(state.peakEquityUsd, realizedEquityUsd),
    openPosition: openPosition_
  };
  return { state: next, opened: true, reason: null };
}

/**
 * Đóng vị thế tại giá khớp caller truyền, xuất một `ClosedTrade` đầy đủ (có `exitReason` §108).
 * Phí + gas phía RA trừ equity lúc này. Lỗ ròng -> chuỗi thua +1 và ghi `lastLossAtMs`;
 * lời ròng -> chuỗi thua về 0 (mốc thua cũ GIỮ NGUYÊN — cooldown §92 vẫn tính từ đó);
 * hòa đúng 0 -> không phải thua, giữ nguyên chuỗi.
 */
export function closePosition(state: PaperLedgerState, input: ClosePositionInput): CloseResult {
  const problem = closeInputProblem(input);
  if (problem !== null) return { state, trade: null, reason: problem };
  const pos = state.openPosition;
  if (pos === null) return { state, trade: null, reason: 'NO_POSITION' };
  if (input.nowMs < pos.entryAtMs) return { state, trade: null, reason: 'LEDGER_INVALID_INPUT' };
  // Bất biến của vị thế đang mở; state hỏng -> không quyết định bằng dữ liệu rác (§100 tinh thần).
  if (!(pos.entryPriceUsd > 0) || !(pos.notionalUsd > 0)) {
    return { state, trade: null, reason: 'LEDGER_INVALID_INPUT' };
  }

  const gas = input.gas ?? pos.gas;
  const costGasExitUsd = gasCostUsd(gas.gasUnits, gas.gasPriceWei, gas.ethUsd);
  const costExitFeeUsd = (input.exitQuoteCostBps / BPS) * pos.notionalUsd;
  const grossPnlUsd = (input.exitPriceUsd / pos.entryPriceUsd - 1) * pos.notionalUsd;
  const costExitUsd = costExitFeeUsd + costGasExitUsd;
  const costUsd = pos.costEntryUsd + costExitUsd;
  const netPnlUsd = grossPnlUsd - costUsd;
  const netPnlBps = (netPnlUsd / pos.notionalUsd) * BPS;
  const realizedEquityUsd = state.realizedEquityUsd + grossPnlUsd - costExitUsd;

  if (
    !Number.isFinite(costGasExitUsd) ||
    !Number.isFinite(costExitFeeUsd) ||
    !Number.isFinite(costExitUsd) ||
    !Number.isFinite(grossPnlUsd) ||
    !Number.isFinite(costUsd) ||
    !Number.isFinite(netPnlUsd) ||
    !Number.isFinite(netPnlBps) ||
    !Number.isFinite(realizedEquityUsd)
  ) {
    return { state, trade: null, reason: 'LEDGER_INVALID_INPUT' };
  }

  const isLoss = netPnlUsd < 0;
  const isWin = netPnlUsd > 0;
  const trade: ClosedTrade = {
    cycleId: pos.cycleId,
    entryAtMs: pos.entryAtMs,
    exitAtMs: input.nowMs,
    heldMs: input.nowMs - pos.entryAtMs,
    entryPriceUsd: pos.entryPriceUsd,
    exitPriceUsd: input.exitPriceUsd,
    notionalUsd: pos.notionalUsd,
    qtyWethRaw: pos.qtyWethRaw,
    entryQuoteCostBps: pos.entryQuoteCostBps,
    exitQuoteCostBps: input.exitQuoteCostBps,
    grossPnlUsd,
    costUsd,
    costEntryUsd: pos.costEntryUsd,
    costExitUsd,
    costGasUsd: pos.costGasEntryUsd + costGasExitUsd,
    costGasEntryUsd: pos.costGasEntryUsd,
    costGasExitUsd,
    costSetupUsd: pos.costSetupUsd,
    netPnlUsd,
    netPnlBps,
    win: isWin,
    exitReason: input.exitReason
  };

  const next: PaperLedgerState = {
    ...state,
    realizedEquityUsd,
    equityUsd: realizedEquityUsd,
    peakEquityUsd: Math.max(state.peakEquityUsd, realizedEquityUsd),
    consecutiveLosses: isLoss ? state.consecutiveLosses + 1 : isWin ? 0 : state.consecutiveLosses,
    lastLossAtMs: isLoss ? input.nowMs : state.lastLossAtMs,
    openPosition: null,
    closedTrades: [...state.closedTrades, trade]
  };
  return { state: next, trade, reason: null };
}

/**
 * Đánh dấu theo giá thị trường (cho breaker giữa các lệnh): `equityUsd` = sổ gốc + lãi/lỗ
 * chưa thực hiện của vị thế đang mở; đỉnh high-water cập nhật theo. Không đụng sổ gốc,
 * không ghi trade. Giá không dùng được (NaN/<=0) -> giữ nguyên state (như `markPrice` của exits).
 */
export function applyMark(state: PaperLedgerState, priceUsd: number): PaperLedgerState {
  if (!Number.isFinite(priceUsd) || priceUsd <= 0) return state;
  const pos = state.openPosition;
  const equityUsd =
    pos !== null && pos.entryPriceUsd > 0
      ? state.realizedEquityUsd + (priceUsd / pos.entryPriceUsd - 1) * pos.notionalUsd
      : state.realizedEquityUsd;
  if (!Number.isFinite(equityUsd)) return state;
  return { ...state, equityUsd, peakEquityUsd: Math.max(state.peakEquityUsd, equityUsd) };
}

/** §92: chốt vốn đầu ngày (UTC) tại ranh giới ngày — caller gọi, sổ không tự đọc đồng hồ. */
export function beginDay(state: PaperLedgerState): PaperLedgerState {
  return { ...state, dayStartEquityUsd: state.equityUsd };
}

/** §59: đủ 2 approval -> setupBps = 0 từ đây (idempotent). */
export function markApprovalsDone(state: PaperLedgerState): PaperLedgerState {
  return state.approvalsDone ? state : { ...state, approvalsDone: true };
}

/** Đầu vào đúng các trường `RiskInput` của breaker — nguồn duy nhất cho tầng rủi ro. */
export function toRiskInput(state: PaperLedgerState, nowMs: number): RiskInput {
  return {
    dayStartEquityUsd: state.dayStartEquityUsd,
    currentEquityUsd: state.equityUsd,
    peakEquityUsd: state.peakEquityUsd,
    consecutiveLosses: state.consecutiveLosses,
    lastLossAtMs: state.lastLossAtMs,
    nowMs
  };
}

/** Tồn kho WETH ảo (raw) cho `CycleInputs.inventoryWethRaw` — 0n khi FLAT (không SELL rỗng). */
export function virtualInventoryRaw(state: PaperLedgerState): bigint {
  return state.openPosition?.qtyWethRaw ?? 0n;
}

/** Tổng hợp trade log cho báo cáo §102/§106 — không phải state, chỉ đọc `closedTrades`. */
export function summarizeLedger(state: PaperLedgerState): LedgerSummary {
  let wins = 0;
  let losses = 0;
  let grossPnlUsd = 0;
  let costUsd = 0;
  let netPnlUsd = 0;
  for (const trade of state.closedTrades) {
    if (trade.netPnlUsd > 0) wins += 1;
    else if (trade.netPnlUsd < 0) losses += 1;
    grossPnlUsd += trade.grossPnlUsd;
    costUsd += trade.costUsd;
    netPnlUsd += trade.netPnlUsd;
  }
  return { trades: state.closedTrades.length, wins, losses, grossPnlUsd, costUsd, netPnlUsd };
}

/**
 * JSON tất định của state (bigint -> chuỗi) — cùng chuỗi thao tác cho cùng chuỗi byte,
 * dùng để so test tất định và ghi DB; không thay thế bản ghi DB có id riêng của engine.
 */
export function ledgerToJson(state: PaperLedgerState): string {
  return JSON.stringify(state, (_key, value: unknown) => (typeof value === 'bigint' ? value.toString() : value));
}
