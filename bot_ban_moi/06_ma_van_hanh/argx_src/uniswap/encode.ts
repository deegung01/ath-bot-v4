import { decodeFunctionData, encodeFunctionData, getAddress, size } from 'viem';
import { ERC20_ABI, SELECTOR, SWAP_ROUTER_02_ABI } from './abis.js';
import type { Address } from '../chain/types.js';

export interface TxRequest {
  readonly to: Address;
  readonly data: `0x${string}`;
  readonly value: bigint;
}

export interface SwapParams {
  readonly tokenIn: Address;
  readonly tokenOut: Address;
  readonly fee: number;
  readonly recipient: Address;
  readonly amountIn: bigint;
  readonly amountOutMinimum: bigint;
  readonly sqrtPriceLimitX96?: bigint;
}

/** amountOutMinimum = amountOut x (1 - slippage), làm tròn XUỐNG, chỉ số nguyên (§47, §65). */
export function computeAmountOutMinimum(amountOut: bigint, slippageBps: number): bigint {
  if (!Number.isInteger(slippageBps) || slippageBps < 0 || slippageBps > 9999) {
    throw new Error(`slippageBps không hợp lệ: ${slippageBps}`);
  }
  return (amountOut * BigInt(10000 - slippageBps)) / 10000n;
}

/** approve(spender, cap) — gửi tới chính token, value = 0 (E3). */
export function encodeApprove(token: Address, spender: Address, cap: bigint): TxRequest {
  if (cap < 0n) throw new Error('cap không được âm');
  const data = encodeFunctionData({
    abi: ERC20_ABI,
    functionName: 'approve',
    args: [getAddress(spender), cap]
  });
  if (!data.startsWith(SELECTOR.approve)) throw new Error('selector approve sai');
  return { to: getAddress(token), data, value: 0n };
}

/** exactInputSingle cho SwapRouter02 — một hop, một selector duy nhất (E4). */
export function encodeSwap(router: Address, p: SwapParams): TxRequest {
  const data = encodeFunctionData({
    abi: SWAP_ROUTER_02_ABI,
    functionName: 'exactInputSingle',
    args: [
      {
        tokenIn: getAddress(p.tokenIn),
        tokenOut: getAddress(p.tokenOut),
        fee: p.fee,
        recipient: getAddress(p.recipient),
        amountIn: p.amountIn,
        amountOutMinimum: p.amountOutMinimum,
        sqrtPriceLimitX96: p.sqrtPriceLimitX96 ?? 0n
      }
    ]
  });
  if (!data.startsWith(SELECTOR.exactInputSingle)) throw new Error('selector exactInputSingle sai');
  return { to: getAddress(router), data, value: 0n };
}

/** Giải mã calldata trở lại thành tham số (dùng cho bước kiểm trước khi ký, E4). */
export function decodeSwap(data: string): SwapParams {
  const decoded = decodeFunctionData({ abi: SWAP_ROUTER_02_ABI, data: data as `0x${string}` });
  const a = decoded.args as unknown as [
    { tokenIn: Address; tokenOut: Address; fee: number; recipient: Address; amountIn: bigint; amountOutMinimum: bigint; sqrtPriceLimitX96: bigint }
  ];
  const p = a[0];
  return {
    tokenIn: getAddress(p.tokenIn),
    tokenOut: getAddress(p.tokenOut),
    fee: Number(p.fee),
    recipient: getAddress(p.recipient),
    amountIn: p.amountIn,
    amountOutMinimum: p.amountOutMinimum,
    sqrtPriceLimitX96: p.sqrtPriceLimitX96
  };
}

export interface SwapExpectation {
  readonly router: Address;
  readonly wallet: Address;
  readonly tokenIn: Address;
  readonly tokenOut: Address;
  readonly fee: number;
  readonly amountIn: bigint;
  readonly amountOutMinimum: bigint;
}

export interface VerifyResult {
  readonly ok: boolean;
  readonly problems: readonly string[];
}

const eq = (a: string, b: string): boolean => a.trim().toLowerCase() === b.trim().toLowerCase();

/**
 * Kiểm tra TRƯỚC KHI KÝ (E4). Bất kỳ sai lệch nào -> KHÔNG ký.
 * Đây là chốt bù cho việc calldata được dựng cục bộ thay vì do API trả về.
 */
export function verifyEncodedSwap(tx: TxRequest, expected: SwapExpectation): VerifyResult {
  const problems: string[] = [];
  if (!eq(tx.to, expected.router)) problems.push(`đích ${tx.to} khác router trong allowlist ${expected.router}`);
  if (tx.value !== 0n) problems.push(`value = ${tx.value} nhưng §72 bắt buộc value == 0`);
  if (!tx.data.startsWith(SELECTOR.exactInputSingle)) problems.push(`selector ${tx.data.slice(0, 10)} không phải exactInputSingle`);
  if (size(tx.data) < 4 + 32 * 7) problems.push(`calldata quá ngắn (${size(tx.data)} bytes)`);
  let p: SwapParams;
  try {
    p = decodeSwap(tx.data);
  } catch (err) {
    return { ok: false, problems: [...problems, `giải mã calldata lỗi: ${(err as Error).message}`] };
  }
  if (!eq(p.tokenIn, expected.tokenIn)) problems.push(`tokenIn ${p.tokenIn} != ${expected.tokenIn}`);
  if (!eq(p.tokenOut, expected.tokenOut)) problems.push(`tokenOut ${p.tokenOut} != ${expected.tokenOut}`);
  if (p.fee !== expected.fee) problems.push(`fee ${p.fee} != ${expected.fee}`);
  if (!eq(p.recipient, expected.wallet)) problems.push(`recipient ${p.recipient} != ví ${expected.wallet}`);
  if (p.amountIn !== expected.amountIn) problems.push(`amountIn ${p.amountIn} != ${expected.amountIn}`);
  if (p.amountOutMinimum !== expected.amountOutMinimum) {
    problems.push(`amountOutMinimum ${p.amountOutMinimum} != ${expected.amountOutMinimum}`);
  }
  if (p.sqrtPriceLimitX96 !== undefined && p.sqrtPriceLimitX96 !== 0n) {
    problems.push(`sqrtPriceLimitX96 phải là 0, đang là ${p.sqrtPriceLimitX96}`);
  }
  return { ok: problems.length === 0, problems };
}
