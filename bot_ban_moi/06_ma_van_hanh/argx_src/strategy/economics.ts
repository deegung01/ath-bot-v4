/**
 * Kinh tế học giao dịch §61 (ECONOMICS GATE) + §63 (GAS COST) + §59 (APPROVAL ECONOMICS).
 * Hàm THUẦN, không I/O: mọi phụ thuộc (quote, giá gas, ETH/USD) truyền vào qua tham số,
 * để tầng chiến lược test được mọi nhánh mà không cần mạng.
 *
 * Luật sở hữu chi phí (§61/§62 — KHÔNG bao giờ đếm hai lần):
 *  - phí pool + price impact + lệch feed/pool: đến từ QUOTE, gói sẵn trong `entryQuoteCostBps`;
 *  - gas: chỉ đến từ mô hình gas (§63) qua `gasCostUsd`;
 *  - slippage: là tham số BẢO VỆ, KHÔNG phải chi phí (§65) — module cố ý KHÔNG nhận tham số slippage,
 *    nên không có đường nào để trừ nó như một khoản chi phí.
 *
 * Tương thích số học với bản đang chạy: cùng thứ tự phép tính như `requiredTargetBps` trong
 * `src/engine/pipeline.ts` (khoảng dòng 337-346) -> cùng kết quả; test PIN ở
 * `tests/strategy.economics.test.ts` khoá lại bằng `toBeCloseTo(..., 10)`.
 * Hai hằng số cũ 0.05 / 10 nay là tham số tường minh `setupGasUsd` / `setupAmortizeCycles` (B10).
 */

/** §59: approval gas ước tính một lần (USD) — giá trị mặc định của bản đang chạy, giữ nguyên để không đổi hành vi. */
export const DEFAULT_SETUP_GAS_USD = 0.05;
/** §59/§169: SETUP_AMORTIZATION_TRADES — số kỳ phân bổ chi phí approve một lần. */
export const DEFAULT_SETUP_AMORTIZE_CYCLES = 10;

/**
 * §63: expectedGasUsd = gasUnits x (baseFee + priorityFee) x ETHUSD(feed).
 * Nhận number | bigint vì gasEstimate / gasPriceWei từ chain là bigint; quy đổi Number
 * giống hệt pipeline để đảm bảo cùng kết quả.
 */
export function gasCostUsd(gasUnits: number | bigint, gasPriceWei: number | bigint, ethUsd: number): number {
  return (Number(gasUnits) * Number(gasPriceWei) / 1e18) * ethUsd;
}

/**
 * §61: gasBps(tx) = expectedGasUsd / notionalUsd x 1e4.
 * notional <= 0 -> +∞, KHÔNG chia 0 im lặng: không có giao dịch notional 0 nào hợp lệ
 * (pipeline bước 9 cũng dùng đúng quy ước này cho gasCostBps).
 */
export function gasBpsOfNotional(gasUsd: number, notionalUsd: number): number {
  return notionalUsd > 0 ? (gasUsd / notionalUsd) * 1e4 : Number.POSITIVE_INFINITY;
}

/**
 * §59: setupBps = approvalGasUsd / SETUP_AMORTIZATION_TRADES / notionalUsd x 1e4.
 * Khi đã có đủ 2 approval, tầng gọi truyền `approvalsDone: true` cho roundTripCostBps -> setupBps = 0
 * ("0 once both approvals exist").
 * notional <= 0 hoặc số kỳ <= 0 -> 0 (không có gì để phân bổ; không chia 0 im lặng).
 */
export function setupBpsOfNotional(setupGasUsd: number, amortizeTrades: number, notionalUsd: number): number {
  return notionalUsd > 0 && amortizeTrades > 0 ? (setupGasUsd / amortizeTrades / notionalUsd) * 1e4 : 0;
}

/** Đầu vào roundTripCostBps — đúng các số hạng §61, mỗi thứ đúng MỘT nguồn (không double-count). */
export interface RoundTripCostInput {
  /**
   * Chi phí phía VÀO (bps), LẤY TỪ QUOTE (§61: (quotedExecPrice - mid)/mid x 1e4);
   * đã gồm phí pool + price impact + lệch feed/pool — tầng gọi KHÔNG cộng thêm các khoản đó lần nữa.
   */
  readonly entryQuoteCostBps: number;
  /** EXIT_COST_MARGIN_BPS (§61): ước lượng phía RA khi chưa có quote thật; quote thật sẽ thay ở lúc thoát. */
  readonly exitCostMarginBps: number;
  /** expectedGasUsd (§63) của chiều vào — dùng gasCostUsd() để quy đổi. */
  readonly gasUsdEntry: number;
  /** expectedGasUsd (§63) của chiều ra. Pipeline tính gas MỘT lần: truyền cùng giá trị cho cả hai chiều. */
  readonly gasUsdExit: number;
  readonly notionalUsd: number;
  /** §59: chi phí setup (approve) một lần, USD; mặc định DEFAULT_SETUP_GAS_USD (B10 — hết magic 0.05). */
  readonly setupGasUsd?: number;
  /** §59: số kỳ amortize; mặc định DEFAULT_SETUP_AMORTIZE_CYCLES (B10 — hết magic 10). */
  readonly setupAmortizeCycles?: number;
  /** true khi đã có đủ 2 approval -> setupBps = 0 (§59). */
  readonly approvalsDone?: boolean;
}

/**
 * §61:
 *   roundTripCostBps = entryQuoteCostBps + exitQuoteCostBps + gasBps(entry) + gasBps(exit) + setupBps
 * với exitQuoteCostBps = entryQuoteCostBps + EXIT_COST_MARGIN_BPS.
 */
export function roundTripCostBps(input: RoundTripCostInput): number {
  const exit = input.entryQuoteCostBps + input.exitCostMarginBps;
  const gasEntry = gasBpsOfNotional(input.gasUsdEntry, input.notionalUsd);
  const gasExit = gasBpsOfNotional(input.gasUsdExit, input.notionalUsd);
  const setup = input.approvalsDone
    ? 0
    : setupBpsOfNotional(
        input.setupGasUsd ?? DEFAULT_SETUP_GAS_USD,
        input.setupAmortizeCycles ?? DEFAULT_SETUP_AMORTIZE_CYCLES,
        input.notionalUsd
      );
  return input.entryQuoteCostBps + exit + gasEntry + gasExit + setup;
}

/** §61: requiredTargetBps = roundTripCostBps x COST_SAFETY_MULT + MIN_NET_PROFIT_BPS. */
export interface RequiredTargetInput extends RoundTripCostInput {
  readonly costSafetyMult: number;
  readonly minNetProfitBps: number;
}

/**
 * Ngưỡng lợi nhuận tối thiểu (bps) mà plannedTargetBps (biên độ lưới) phải đạt được thì ENTRY mới hợp lệ.
 * Ở vốn micro, sàn chi phí này chi phối: lưới rộng ra và giao dịch thưa đi — đúng hành vi §61 mong muốn.
 */
export function requiredTargetBps(input: RequiredTargetInput): number {
  return roundTripCostBps(input) * input.costSafetyMult + input.minNetProfitBps;
}
