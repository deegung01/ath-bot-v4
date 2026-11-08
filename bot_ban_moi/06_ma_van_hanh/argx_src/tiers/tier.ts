/** Bậc thang vốn T0-T4 (Part J.2) + chuyển tier có trễ (Part J.5). Hàm thuần, không I/O. */

export type Timeframe = '5m' | '15m' | '1H' | '4H' | '1D';
export type Tier = 'T0' | 'T1' | 'T2' | 'T3' | 'T4';

export const TIER_ORDER: readonly Tier[] = ['T0', 'T1', 'T2', 'T3', 'T4'];

export function tierRank(t: Tier): number {
  const i = TIER_ORDER.indexOf(t);
  if (i < 0) throw new Error(`Tier không hợp lệ: ${t}`);
  return i;
}

export interface TierThresholds {
  readonly minOrderUsd: number;
  readonly t1MaxUsd: number;
  readonly t2MaxUsd: number;
  readonly t3MaxUsd: number;
}

/** Suy tier từ số vốn triển khai được. T0 = dưới MIN_ORDER_USD -> không vào lệnh. */
export function resolveTier(deployableUsd: number, th: TierThresholds): Tier {
  if (deployableUsd < th.minOrderUsd) return 'T0';
  if (deployableUsd <= th.t1MaxUsd) return 'T1';
  if (deployableUsd <= th.t2MaxUsd) return 'T2';
  if (deployableUsd <= th.t3MaxUsd) return 'T3';
  return 'T4';
}

/** Trạng thái khởi động: nhận ngay tier suy ra từ số dư.
 *  Trễ (hysteresis) chỉ áp cho việc LÊN tier trong lúc chạy, không áp cho lần boot đầu. */
export function initialTierState(deployableUsd: number, th: TierThresholds): TierState {
  return { tier: resolveTier(deployableUsd, th), upgradeStreak: 0 };
}

export interface TierState {
  readonly tier: Tier;
  readonly upgradeStreak: number;
}

export const INITIAL_TIER_STATE: TierState = { tier: 'T0', upgradeStreak: 0 };

export type TierChangeReason = 'DOWNGRADE_IMMEDIATE' | 'UPGRADE_CONFIRMED';

export interface TierChange {
  readonly from: Tier;
  readonly to: Tier;
  readonly reason: TierChangeReason;
}

export interface TierStep {
  readonly state: TierState;
  readonly change: TierChange | null;
}

/**
 * Tính trạng thái tier cho chu kỳ kế tiếp.
 * - Xuống tier: áp dụng NGAY (an toàn trước, Part J.5).
 * - Lên tier: cần `requiredStreak` chu kỳ liên tiếp đủ điều kiện.
 * - Về đúng tier hiện tại: reset streak (không tích luỹ qua lần tụt).
 */
export function nextTierState(
  prev: TierState,
  deployableUsd: number,
  th: TierThresholds,
  requiredStreak: number
): TierStep {
  const desired = resolveTier(deployableUsd, th);
  const prevRank = tierRank(prev.tier);
  const wantRank = tierRank(desired);

  if (wantRank < prevRank) {
    return { state: { tier: desired, upgradeStreak: 0 }, change: { from: prev.tier, to: desired, reason: 'DOWNGRADE_IMMEDIATE' } };
  }
  if (wantRank > prevRank) {
    const streak = prev.upgradeStreak + 1;
    if (streak >= requiredStreak) {
      return { state: { tier: desired, upgradeStreak: 0 }, change: { from: prev.tier, to: desired, reason: 'UPGRADE_CONFIRMED' } };
    }
    return { state: { tier: prev.tier, upgradeStreak: streak }, change: null };
  }
  return { state: { tier: prev.tier, upgradeStreak: 0 }, change: null };
}

/**
 * Khung dùng được ở tier hiện tại, theo thứ tự ưu tiên rộng -> hẹp.
 * Việc CHỌN khung thật vẫn do cổng kinh tế quyết định (Part J.4), hàm này chỉ lọc danh sách.
 */
export function allowedTimeframes(tier: Tier, map: Readonly<Record<Tier, readonly Timeframe[]>>): readonly Timeframe[] {
  return map[tier];
}
