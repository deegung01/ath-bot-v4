/** Chuẩn hoá + kiểm tra địa chỉ (§Rule 4/5). Không bao giờ suy đoán từ symbol. */
import { isAddress, getAddress } from 'viem';
import { StartupError, type Address } from '../chain/types.js';

export function robustAddress(input: string): Address {
  const s = input.trim();
  if (!isAddress(s)) {
    throw new StartupError('BAD_ADDRESS', `Địa chỉ không hợp lệ: "${s.slice(0, 12)}..." (cần 0x + 40 hex).`);
  }
  return getAddress(s) as Address;
}

export function sameAddress(a: string, b: string): boolean {
  return a.trim().toLowerCase() === b.trim().toLowerCase();
}
