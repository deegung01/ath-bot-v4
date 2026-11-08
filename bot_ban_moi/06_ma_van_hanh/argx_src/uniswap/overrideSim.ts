import { encodeAbiParameters, keccak256, pad, toHex, encodeFunctionData, decodeAbiParameters } from 'viem';
import { ERC20_ABI } from './abis.js';
import type { Address, ChainReader, StateOverride } from '../chain/types.js';

/**
 * Mô phỏng swap CÓ "tiền giả" bằng ghi đè storage (§73-75 layer 3) — KHÔNG cần anvil, KHÔNG gửi gì.
 *
 * Vì sao: P3 cần chạy thử round-trip và kiểm tra các cổng trước khi ký. Cài Foundry là một cách;
 * cách này dùng RPC công khai (đã xác nhận hỗ trợ stateOverride) nên giữ được nguyên tắc
 * "không phụ thuộc công cụ ngoài" — xem SPEC_CONFLICTS C6.
 *
 * Cách làm: ghi đè balances[ví] và allowances[ví][router] của token đầu vào, rồi eth_call lệnh swap.
 * Đây là MÔ PHỎNG: không tạo giao dịch, không đổi state thật, không dùng tiền thật.
 */

/** Khoá slot cho mapping[holder] theo chuẩn Solidity: keccak256(abi.encode(holder, slot)). */
export function mappingSlotKey(holder: Address, slot: number): `0x${string}` {
  return keccak256(encodeAbiParameters([{ type: 'address' }, { type: 'uint256' }], [holder, BigInt(slot)]));
}

/** Khoá slot cho mapping[owner][spender] (lồng nhau). */
export function nestedMappingSlotKey(owner: Address, spender: Address, slot: number): `0x${string}` {
  const inner = mappingSlotKey(owner, slot);
  return keccak256(encodeAbiParameters([{ type: 'address' }, { type: 'bytes32' }], [spender, inner]));
}

export function storageWord(value: bigint): `0x${string}` {
  return pad(toHex(value), { size: 32 });
}

export interface TokenSlots {
  readonly balances: number;
  readonly allowances: number | null;
  readonly probes: number;
}

export interface DiscoverOptions {
  /** Slot đã biết trước (dùng cache để khỏi quét). */
  readonly balancesHint?: number;
  readonly maxSlot?: number;
}

const SENTINEL = 0x5eed_1234_5678n;

async function readUintWithOverride(
  reader: ChainReader,
  token: Address,
  fn: 'balanceOf' | 'allowance',
  args: readonly Address[],
  override: StateOverride
): Promise<bigint | null> {
  const data = encodeFunctionData({ abi: ERC20_ABI, functionName: fn, args: args as never });
  const res = await reader.simulate(token, token, data, [override]);
  if (!res.ok || !res.data || res.data === '0x') return null;
  try {
    return decodeAbiParameters([{ type: 'uint256' }], res.data as `0x${string}`)[0] as bigint;
  } catch {
    return null;
  }
}

/**
 * Tìm slot của balances/allowances bằng cách ghi đè từng slot ứng viên rồi ĐỌC LẠI qua chính
 * hàm của token (không phụ thuộc layout proxy, không cần getStorageAt).
 */
export async function discoverTokenSlots(
  reader: ChainReader,
  token: Address,
  holder: Address,
  spender: Address,
  opts: DiscoverOptions = {}
): Promise<TokenSlots> {
  const max = opts.maxSlot ?? 64;
  let probes = 0;
  let balances = -1;

  const hint = opts.balancesHint;
  const candidates = hint !== undefined ? [hint, ...Array.from({ length: max + 1 }, (_v, i) => i).filter((i) => i !== hint)] : Array.from({ length: max + 1 }, (_v, i) => i);

  for (const slot of candidates) {
    probes++;
    const key = mappingSlotKey(holder, slot);
    const got = await readUintWithOverride(
      reader, token, 'balanceOf', [holder],
      { address: token, stateDiff: [{ slot: key, value: storageWord(SENTINEL) }] }
    );
    if (got === SENTINEL) {
      balances = slot;
      break;
    }
  }
  if (balances < 0) return { balances: -1, allowances: null, probes };

  let allowances: number | null = null;
  const around = [balances + 1, balances + 2, balances + 3, balances - 1, balances + 4, balances + 5];
  for (const slot of around) {
    if (slot < 0) continue;
    probes++;
    const key = nestedMappingSlotKey(holder, spender, slot);
    const got = await readUintWithOverride(
      reader, token, 'allowance', [holder, spender],
      { address: token, stateDiff: [{ slot: key, value: storageWord(SENTINEL) }] }
    );
    if (got === SENTINEL) {
      allowances = slot;
      break;
    }
  }
  return { balances, allowances, probes };
}

export interface FundingOverrideInput {
  readonly token: Address;
  readonly holder: Address;
  readonly spender: Address;
  readonly slots: TokenSlots;
  readonly balanceRaw: bigint;
  readonly allowanceRaw: bigint;
}

/** Dựng stateOverride "có tiền": balances[ví] = balanceRaw, allowances[ví][spender] = allowanceRaw. */
export function buildFundingOverride(input: FundingOverrideInput): StateOverride {
  if (input.slots.balances < 0) throw new Error('chưa biết slot balances');
  if (input.slots.allowances === null) throw new Error('chưa biết slot allowances');
  return {
    address: input.token,
    stateDiff: [
      { slot: mappingSlotKey(input.holder, input.slots.balances), value: storageWord(input.balanceRaw) },
      { slot: nestedMappingSlotKey(input.holder, input.spender, input.slots.allowances), value: storageWord(input.allowanceRaw) }
    ]
  };
}

export const MAX_UINT256 = (1n << 256n) - 1n;
