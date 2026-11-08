/**
 * Circuit breaker + hạn mức rủi ro (§89-92). Hai LỚP, phân biệt bằng hậu quả:
 *  - OPERATIONAL: chặn mở lệnh MỚI, nhưng vẫn cho PROTECTIVE/TRAIL exit chạy (thoát danh nghĩa).
 *  - INTEGRITY:   chặn TẤT CẢ, kể cả thoát — vì dữ liệu/trạng thái không đáng tin.
 * Hàm thuần; trạng thái do tầng trên giữ.
 */
import type { IntentType } from './gates.js';

export type BreakerClass = 'INTEGRITY' | 'OPERATIONAL';

export const BREAKER = {
  DAILY_LOSS_LIMIT: 'DAILY_LOSS_LIMIT',
  DRAWDOWN_SOFT: 'DRAWDOWN_SOFT',
  DRAWDOWN_HARD: 'DRAWDOWN_HARD',
  DRAWDOWN_EMERGENCY: 'DRAWDOWN_EMERGENCY',
  MAX_CONSECUTIVE_LOSSES: 'MAX_CONSECUTIVE_LOSSES',
  UNKNOWN_TX_STATE: 'UNKNOWN_TX_STATE',
  BALANCE_MISMATCH: 'BALANCE_MISMATCH',
  DATA_INVALID: 'DATA_INVALID',
  DUPLICATE_EXECUTION: 'DUPLICATE_EXECUTION'
} as const;

export type BreakerCode = (typeof BREAKER)[keyof typeof BREAKER];

const INTEGRITY_CODES: readonly BreakerCode[] = [
  BREAKER.UNKNOWN_TX_STATE,
  BREAKER.BALANCE_MISMATCH,
  BREAKER.DATA_INVALID,
  BREAKER.DUPLICATE_EXECUTION
];

export function breakerClass(code: BreakerCode): BreakerClass {
  return INTEGRITY_CODES.includes(code) ? 'INTEGRITY' : 'OPERATIONAL';
}

export interface BreakerState {
  readonly active: boolean;
  readonly code: BreakerCode | null;
  readonly cls: BreakerClass | null;
  readonly sinceMs: number | null;
  readonly detail: string;
}

export const BREAKER_IDLE: BreakerState = { active: false, code: null, cls: null, sinceMs: null, detail: '' };

export function trip(code: BreakerCode, detail: string, nowMs: number): BreakerState {
  return { active: true, code, cls: breakerClass(code), sinceMs: nowMs, detail };
}

/**
 * Breaker có chặn intent này không? — ma trận Part D (spec dòng 5135-5144) + §89 (dòng 2655-2663):
 *
 *  - **INTEGRITY**: chặn **TẤT CẢ** — `block ALL trading including exits` (§89 dòng 2657-2660);
 *    cột `Circuit breaker` của Part D dòng 5144 ghi cho TARGET/TRAIL/PROTECTIVE: *"INTEGRITY class blocks"*.
 *  - **OPERATIONAL**: chặn **MỚI ENTRY**; với TARGET/TRAIL/PROTECTIVE thì *"OPERATIONAL class allows with
 *    valid quote + simulation"* (Part D dòng 5144) / *"entries blocked; exits still allowed"* (§89 dòng 2661-2663).
 *
 * **B4 FIX (P7):** bản cũ trả `true` cho cả `TARGET_EXIT` ở lớp OPERATIONAL ⇒ chặn OAN một lệnh THOÁT
 * (chốt lời) bằng luật chỉ nhằm hạn chế rủi ro MỚI — trái thẳng dòng 5146: *"risk-REDUCING exits must never be
 * blocked by rules whose purpose is to limit NEW risk. Otherwise a losing position can become unsellable."*
 * Ba lệnh thoát (TARGET/TRAIL/PROTECTIVE) đi qua cổng kinh tế + cổng toàn vẹn (quote/simulation) như cũ.
 */
export function breakerBlocks(state: BreakerState, intentType: IntentType): boolean {
  if (!state.active) return false;
  if (state.cls === 'INTEGRITY') return true;
  return intentType === 'ENTRY';
}

export interface RiskLimits {
  readonly dailyLossLimitBps: number;
  readonly drawdownSoftBps: number;
  readonly drawdownHardBps: number;
  readonly drawdownEmergencyBps: number;
  readonly maxConsecutiveLosses: number;
  readonly cooldownHours: number;
}

export interface RiskInput {
  /** Vốn đầu ngày (UTC) và vốn hiện tại, cùng đơn vị USD. */
  readonly dayStartEquityUsd: number;
  readonly currentEquityUsd: number;
  /** Đỉnh vốn từ trước tới nay (cho drawdown). */
  readonly peakEquityUsd: number;
  readonly consecutiveLosses: number;
  /** Lần đóng lệnh thua gần nhất (để tính cooldown). */
  readonly lastLossAtMs: number | null;
  readonly nowMs: number;
}

export interface RiskVerdict {
  readonly dailyLossBps: number;
  readonly drawdownBps: number;
  readonly dailyLossBreached: boolean;
  readonly cooldownActive: boolean;
  readonly cooldownRemainingMs: number;
  readonly trip: BreakerCode | null;
  readonly detail: string;
}

/**
 * Tỷ lệ sụt tính theo MẪU SỐ là vốn tham chiếu (vốn đầu ngày / đỉnh), không phải vốn hiện tại.
 * Kiểm chứng: vốn đầu ngày 25 -> hiện tại 24,25 phải là 300 bps (0,75/25), không phải 309 bps (0,75/24,25).
 */
const dropBps = (reference: number, current: number): number =>
  reference <= 0 ? 0 : ((reference - current) / reference) * 10000;

/**
 * Đánh giá §90-92. Trả về mức đo + có nên kích breaker không.
 * Thứ tự ưu tiên: khẩn cấp > cứng > mềm > lỗ ngày > chuỗi thua (mức nặng nhất thắng).
 */
export function assessRisk(i: RiskInput, l: RiskLimits): RiskVerdict {
  const dailyLossBps = dropBps(i.dayStartEquityUsd, i.currentEquityUsd); // dương = lỗ
  const drawdownBps = i.peakEquityUsd > i.dayStartEquityUsd ? dropBps(i.peakEquityUsd, i.currentEquityUsd) : dropBps(i.dayStartEquityUsd, i.currentEquityUsd);
  const cooldownMs = l.cooldownHours * 3600_000;
  const cooldownRemainingMs =
    i.lastLossAtMs === null ? 0 : Math.max(0, i.lastLossAtMs + cooldownMs - i.nowMs);
  const cooldownActive = cooldownRemainingMs > 0;

  let trip: BreakerCode | null = null;
  let detail = 'trong hạn mức';
  if (drawdownBps >= l.drawdownEmergencyBps) {
    trip = BREAKER.DRAWDOWN_EMERGENCY;
    detail = `drawdown ${drawdownBps.toFixed(0)} bps >= khẩn cấp ${l.drawdownEmergencyBps}`;
  } else if (drawdownBps >= l.drawdownHardBps) {
    trip = BREAKER.DRAWDOWN_HARD;
    detail = `drawdown ${drawdownBps.toFixed(0)} bps >= cứng ${l.drawdownHardBps}`;
  } else if (drawdownBps >= l.drawdownSoftBps) {
    trip = BREAKER.DRAWDOWN_SOFT;
    detail = `drawdown ${drawdownBps.toFixed(0)} bps >= mềm ${l.drawdownSoftBps}`;
  } else if (dailyLossBps >= l.dailyLossLimitBps) {
    trip = BREAKER.DAILY_LOSS_LIMIT;
    detail = `lỗ ngày ${dailyLossBps.toFixed(0)} bps >= ${l.dailyLossLimitBps}`;
  } else if (i.consecutiveLosses >= l.maxConsecutiveLosses) {
    trip = BREAKER.MAX_CONSECUTIVE_LOSSES;
    detail = `${i.consecutiveLosses} lệnh thua liên tiếp >= ${l.maxConsecutiveLosses}`;
  }

  return {
    dailyLossBps,
    drawdownBps,
    dailyLossBreached: dailyLossBps >= l.dailyLossLimitBps,
    cooldownActive,
    cooldownRemainingMs,
    trip,
    detail
  };
}

/** Hạn mức hiệu lực theo tier (§J.2b): T1 có bps cao hơn nhưng phơi nhiễm USD thì không tăng. */
export function limitsForTier(
  tier: 'T0' | 'T1' | 'T2' | 'T3' | 'T4',
  base: RiskLimits,
  overrides: Readonly<Partial<Record<'T1' | 'T2', { readonly dailyLossLimitBps: number; readonly maxConsecutiveLosses: number; readonly cooldownHours: number }>>>
): RiskLimits {
  const o = tier === 'T1' ? overrides.T1 : tier === 'T2' ? overrides.T2 : undefined;
  return o
    ? { ...base, dailyLossLimitBps: o.dailyLossLimitBps, maxConsecutiveLosses: o.maxConsecutiveLosses, cooldownHours: o.cooldownHours }
    : base;
}
