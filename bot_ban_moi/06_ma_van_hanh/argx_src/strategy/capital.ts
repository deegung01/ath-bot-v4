/**
 * Động cơ vốn §42-44 + §43 ORDER SIZE — hàm THUẦN, không I/O (test được mọi nhánh từ chối).
 *
 * Phạm vi có chủ đích: §43 đòi orderSize = min(capitalBasedSize, riskBasedSize, inventoryBasedSize,
 * liquidityBasedSize, venueMinimum, venueMaximum). Đây là PHẦN LÕI vốn + sàn + trần:
 *  - capitalBasedSize = vốn triển khai được (§42: micro mode -> đúng 1 chu kỳ mở, cỡ lệnh lấy từ vốn);
 *  - venueMinimum     = MIN_ORDER_USD (sàn lệnh, §169);
 *  - venueMaximum     = LIVE_NOTIONAL_CAP_USD (trần per-trade, D11);
 *  - các ràng buộc còn lại (risk/inventory/liquidity/MAX_ORDER_PCT_OF_DEPLOYABLE_MICRO) do tầng gọi
 *    áp thêm — chúng chỉ được phép LÀM NHỎ hơn kết quả ở đây, không bao giờ làm lớn hơn.
 * §44: vốn dưới sàn lệnh -> CAPITAL_TOO_LOW = OBSERVE_ONLY (vẫn đo/thu thập, KHÔNG swap thật).
 */

export interface OrderSizeInput {
  /** §42: totalEquity - gasReserve. */
  readonly deployableUsd: number;
  /** MIN_ORDER_USD — sàn lệnh (và ở micro, mặc định cũng là ngưỡng vốn tối thiểu §44). */
  readonly minOrderUsd: number;
  /** LIVE_NOTIONAL_CAP_USD — trần per-trade (D11); chỉ CẮT cỡ lệnh, không chặn giao dịch. */
  readonly liveNotionalCapUsd: number;
}

export type OrderSizeCode = 'CAPITAL_TOO_LOW' | 'ORDER_BELOW_MIN_ORDER' | 'ABOVE_LIVE_CAP';

export interface OrderSizeDecision {
  /** Cỡ lệnh USD hợp lệ để đưa xuống tầng dưới; 0 = TỪ CHỐI (khi đó `reason` luôn khác null). */
  readonly usd: number;
  /** null = không có gì phải báo; khác null = mã lý do SCREAMING_SNAKE (§108). Không có nhánh im lặng. */
  readonly reason: OrderSizeCode | null;
}

/**
 * §43/§44: cỡ lệnh tối đa đặt được từ vốn triển khai.
 * - vốn < sàn lệnh -> CAPITAL_TOO_LOW (§44 OBSERVE_ONLY);
 * - min(vốn, trần LIVE): nếu sau khi áp trần mà cỡ tụt dưới sàn -> ORDER_BELOW_MIN_ORDER (§43 "invalid -> REJECT");
 * - vốn > trần -> cỡ = trần kèm mã ABOVE_LIVE_CAP để nói rõ vì sao lệnh nhỏ hơn vốn (D11: cap là trần
 *   per-trade "until asset-change simulation", không phải lệnh cấm giao dịch — lệnh vẫn được đặt, ở mức trần).
 */
export function orderSizeUsd(input: OrderSizeInput): OrderSizeDecision {
  if (input.deployableUsd < input.minOrderUsd) return { usd: 0, reason: 'CAPITAL_TOO_LOW' };
  const usd = Math.min(input.deployableUsd, input.liveNotionalCapUsd);
  if (usd < input.minOrderUsd) return { usd: 0, reason: 'ORDER_BELOW_MIN_ORDER' };
  return { usd, reason: input.deployableUsd > input.liveNotionalCapUsd ? 'ABOVE_LIVE_CAP' : null };
}

export type SellSizeCode = 'SELL_NO_INVENTORY';

export interface SellSizeInput {
  /** Raw amount đang giữ của token sẽ bán (WETH: 18 decimals). */
  readonly inventoryRaw: bigint;
  /** decimals của token — dùng để trả kèm `units` đọc được cho log/audit (§167); số học tiền luôn bằng bigint. */
  readonly decimals: number;
}

export interface SellSizeDecision {
  /** Raw amount sẽ bán; 0 = không bán được. */
  readonly raw: bigint;
  /** raw / 10^decimals, chỉ để log — không dùng cho số học tiền. */
  readonly units: number;
  readonly reason: SellSizeCode | null;
}

/**
 * Spot long-only: lệnh thoát BÁN đúng phần đang giữ (toàn bộ tồn kho) — không bao giờ bán quá tồn kho.
 * Muốn bán một phần (chốt lời từng mức lưới) thì tầng gọi truyền `inventoryRaw` đã cắt bớt.
 * §P4 GATE: tồn kho = 0 -> từ chối SELL_NO_INVENTORY, không im lặng phát lệnh bán rỗng (§108).
 */
export function sellSizeRaw(input: SellSizeInput): SellSizeDecision {
  if (input.inventoryRaw <= 0n) return { raw: 0n, units: 0, reason: 'SELL_NO_INVENTORY' };
  return { raw: input.inventoryRaw, units: Number(input.inventoryRaw) / 10 ** input.decimals, reason: null };
}

/**
 * Floor CHÍNH XÁC (BigInt) của value x 10^decimals, tính trên biểu diễn thập phân của double.
 * Lý do không dùng floor((usd/price) x 10**decimals) bằng Number: phép nhân hụt vài ulp
 * (vd 3.54/1 x 1e6 = 3539999.9999999995) rồi floor mất oan 1 đơn vị nhỏ nhất;
 * còn BigInt trên chuỗi thập phân thì không bao giờ hụt và không bao giờ làm tròn LÊN.
 */
function floorScaledDecimal(value: number, decimals: number): bigint {
  const [mantissaRaw = '0', expRaw = '0'] = value.toString().split(/[eE]/);
  const exp = Number(expRaw);
  const [intRaw = '0', fracRaw = ''] = mantissaRaw.split('.');
  const digits = intRaw + fracRaw; // toàn chữ số, không dấu
  const fracDigits = fracRaw.length - exp; // số chữ số sau dấu chấm của giá trị đầy đủ
  const n = BigInt(digits.length > 0 ? digits : '0');
  const shift = decimals - fracDigits;
  if (shift >= 0) return n * 10n ** BigInt(shift);
  return n / 10n ** BigInt(-shift); // chia nguyên với n >= 0 chính là floor
}

/**
 * Quy số USD -> raw amount của token (giá USD trên 1 token), FLOOR xuống đơn vị nhỏ nhất:
 * không bao giờ tiêu quá số USD cho phép. Trả 0n khi tham số vô nghĩa (usd <= 0, price <= 0,
 * decimals không hợp lệ) — tầng gọi phải tự từ chối theo §108, hàm này không giả vờ thành công.
 */
export function toRawAmountUsd(usd: number, priceUsdPerToken: number, decimals: number): bigint {
  if (!(usd > 0) || !(priceUsdPerToken > 0) || !Number.isInteger(decimals) || decimals < 0 || decimals > 36) return 0n;
  const units = usd / priceUsdPerToken;
  if (!Number.isFinite(units) || units <= 0) return 0n;
  return floorScaledDecimal(units, decimals);
}
