import { SELECTOR } from './abis.js';
import type { Address, ChainReader, StateOverride } from '../chain/types.js';
import type { TxRequest } from './encode.js';

export type SimOutcome =
  | { readonly kind: 'SUCCESS'; readonly data: string }
  | { readonly kind: 'REVERT'; readonly reasonCode: string; readonly raw: string };

/**
 * Phân loại lý do revert thành mã đọc được (§108: mọi từ chối có mã).
 * Các chuỗi này là những gì router/pool thực sự ném ra — giữ NGUYÊN VĂN để đối chiếu.
 */
export function classifyRevert(message: string): string {
  const m = message.toLowerCase();
  if (m.includes('stf')) return 'INSUFFICIENT_ALLOWANCE_OR_BALANCE';       // Safe Transfer From failed
  if (m.includes('too little received')) return 'SLIPPAGE_TOO_TIGHT';
  if (m.includes('spl')) return 'SQUARE_ROOT_PRICE_LIMIT_REACHED';
  if (m.includes('transaction reverted')) return 'EXECUTION_REVERTED';
  if (m.includes('exceeds max') || m.includes('gas required')) return 'GAS_LIMIT';
  if (m.includes('nonce')) return 'NONCE_ERROR';
  if (m.includes('insufficient funds')) return 'INSUFFICIENT_NATIVE_FOR_GAS';
  return 'UNKNOWN_REVERT';
}

/**
 * Mô phỏng một giao dịch hoàn toàn CỤC BỘ (§73-75, §128 b.17) — không gửi gì lên chain.
 * Dùng `from` tường minh vì mô phỏng không cần chữ ký.
 */
export async function simulateTx(
  reader: ChainReader,
  tx: TxRequest,
  from: Address,
  stateOverride?: readonly StateOverride[]
): Promise<SimOutcome> {
  const res = await reader.simulate(from, tx.to, tx.data, stateOverride);
  if (res.ok) return { kind: 'SUCCESS', data: res.data };
  return { kind: 'REVERT', reasonCode: classifyRevert(res.rawError ?? res.revertReason ?? ''), raw: res.rawError ?? res.revertReason ?? 'không rõ' };
}

/** Bất biến cứng trước khi mô phỏng/ký: value == 0 và đúng selector (§72, E4). */
export function assertSimulatableSwap(tx: TxRequest): void {
  if (tx.value !== 0n) throw new Error(`§72: value phải == 0, đang là ${tx.value}`);
  if (!tx.data.startsWith(SELECTOR.exactInputSingle)) {
    throw new Error(`E4: chỉ cho phép selector exactInputSingle, đang là ${tx.data.slice(0, 10)}`);
  }
}
