import { encodeFunctionData, decodeAbiParameters, getAddress, size } from 'viem';
import { QUOTER_V2_ABI, QUOTER_V2_OUTPUTS } from './abis.js';
import type { TokenSpec } from '../chain/types.js';

export interface PoolRef {
  readonly fee: number;
  readonly pool: string;
  readonly liquidity: bigint;
}

export interface TierQuote {
  readonly fee: number;
  readonly pool: string;
  readonly amountIn: bigint;
  readonly amountOut: bigint;
  readonly gasEstimate: bigint;
  readonly ticksCrossed: number;
}

export interface TierRejection {
  readonly fee: number;
  readonly reason: string;
  readonly detail: string;
}

export interface QuoteSet {
  readonly tokenIn: TokenSpec;
  readonly tokenOut: TokenSpec;
  readonly quotes: readonly TierQuote[];
  readonly rejected: readonly TierRejection[];
}

export interface BestQuote extends TierQuote {
  /** Giá thực thi: đơn vị của tokenOut trên 1 đơn vị tokenIn (số học bigint -> chuỗi thập phân). */
  readonly execPrice: string;
  readonly decimalsIn: number;
  readonly decimalsOut: number;
}

/** Gọi QuoterV2 cho 1 fee tier. Không dùng API, không cần khoá. */
export async function quoteSingle(
  reader: { call(to: string, data: string): Promise<string> },
  quoter: string,
  tokenIn: string,
  tokenOut: string,
  fee: number,
  amountIn: bigint
): Promise<{ amountOut: bigint; gasEstimate: bigint; ticksCrossed: number }> {
  const data = encodeFunctionData({
    abi: QUOTER_V2_ABI,
    functionName: 'quoteExactInputSingle',
    args: [
      {
        tokenIn: getAddress(tokenIn),
        tokenOut: getAddress(tokenOut),
        amountIn,
        fee,
        sqrtPriceLimitX96: 0n
      }
    ]
  });
  const raw = await reader.call(getAddress(quoter), data);
  // eth_call trả về OUTPUT thuần (không kèm selector) -> phải giải mã theo outputs.
  if (!raw || raw === '0x' || size(raw as `0x${string}`) < 32 * 4) {
    throw new Error(`QUOTE_DECODE_ERROR: quoter trả về ${raw === '0x' ? 'rỗng' : `${size(raw as `0x${string}`)} bytes`}`);
  }
  const out = decodeAbiParameters(QUOTER_V2_OUTPUTS, raw as `0x${string}`);
  return { amountOut: out[0], gasEstimate: out[3], ticksCrossed: Number(out[2]) };
}

/** Chọn quote tốt nhất: amountOut lớn nhất; bằng nhau thì chọn fee THẤP hơn (rẻ hơn khi thoát). */
export function pickBestQuote(qs: QuoteSet): BestQuote | null {
  if (qs.quotes.length === 0) return null;
  const sorted = [...qs.quotes].sort((a, b) => {
    if (a.amountOut === b.amountOut) return a.fee - b.fee;
    return a.amountOut > b.amountOut ? -1 : 1;
  });
  const best = sorted[0];
  if (!best) return null;
  return {
    ...best,
    execPrice: execPriceStr(qs.tokenIn.decimals, qs.tokenOut.decimals, best.amountIn, best.amountOut),
    decimalsIn: qs.tokenIn.decimals,
    decimalsOut: qs.tokenOut.decimals
  };
}

export interface GasAwarePickParams {
  readonly gasPriceWei: bigint;
  readonly ethUsd: number;
  /** Giá USD của 1 đơn vị tokenOut (WETH -> ethUsd; stablecoin -> 1). */
  readonly outTokenUsdPerUnit: number;
}

/**
 * Chọn quote theo GIÁ TRỊ RÒNG = amountOut trừ chi phí gas (§61, hợp đồng adapter mục 2).
 *
 * Vì sao không chọn theo amountOut thô: đo thật ngày 2026-10-07 — pool 0,01% cho out cao hơn
 * 507.068.531.522 wei WETH (~$0,0014) nhưng tốn thêm 38.755 gas (~$0,0021) so với pool 0,05%.
 * Chọn thô sẽ chọn đúng pool ĐẮT HƠN. Đây là lỗi đã bị dữ liệu thật bắt được.
 */
export function pickBestQuoteNet(qs: QuoteSet, p: GasAwarePickParams): BestQuote | null {
  if (qs.quotes.length === 0) return null;
  const gasCostUsd = (gasUnits: bigint): number => (Number(gasUnits * p.gasPriceWei) / 1e18) * p.ethUsd;
  const scored = qs.quotes.map((q) => {
    const usd = gasCostUsd(q.gasEstimate);
    const gasInOutUnits =
      p.outTokenUsdPerUnit > 0 ? BigInt(Math.round((usd / p.outTokenUsdPerUnit) * 10 ** qs.tokenOut.decimals)) : 0n;
    const netOut = q.amountOut > gasInOutUnits ? q.amountOut - gasInOutUnits : 0n;
    return { q, netOut };
  });
  scored.sort((a, b) => {
    if (a.netOut === b.netOut) return a.q.fee - b.q.fee;
    return a.netOut > b.netOut ? -1 : 1;
  });
  const best = scored[0];
  if (!best) return null;
  return {
    ...best.q,
    execPrice: execPriceStr(qs.tokenIn.decimals, qs.tokenOut.decimals, best.q.amountIn, best.q.amountOut),
    decimalsIn: qs.tokenIn.decimals,
    decimalsOut: qs.tokenOut.decimals
  };
}

/** Giá thực thi dạng chuỗi (không dùng float cho tiền). */
export function execPriceStr(inDec: number, outDec: number, amountIn: bigint, amountOut: bigint): string {
  if (amountIn === 0n) return '0';
  const scale = 10n ** 18n;
  const num = amountOut * 10n ** BigInt(inDec) * scale;
  const den = amountIn * 10n ** BigInt(outDec);
  const q = num / den;
  return `${q / scale}.${(q % scale).toString().padStart(18, '0')}`;
}

/**
 * entryQuoteCostBps theo §61: (quotedExecPrice - mid)/mid x 1e4.
 * Dấu: chiều BUY — trả NHIỀU hơn mid => dương (chi phí). Người gọi đảo dấu cho chiều SELL.
 * mid cùng đơn vị với execPrice (tokenOut trên 1 tokenIn).
 */
export function quoteCostBps(execPrice: string, midPrice: number): number {
  const exec = Number(execPrice);
  if (!Number.isFinite(exec) || exec <= 0 || !Number.isFinite(midPrice) || midPrice <= 0) return Number.NaN;
  return ((exec - midPrice) / midPrice) * 10000;
}

/** Chiều SELL: nhận ÍT hơn mid => dương. */
export function quoteCostBpsSell(execPrice: string, midPrice: number): number {
  const buy = quoteCostBps(execPrice, midPrice);
  return Number.isNaN(buy) ? buy : -buy;
}
