import { readFileSync } from 'node:fs';
import { getAddress } from 'viem';
import type { ChainReader, TokenMetadata, TokenSpec } from './types.js';

export interface AllowlistTokenEntry {
  readonly address: string;
  readonly decimals: number;
  readonly tradable: boolean;
  /** Nguồn giá (Rule 4): 'eth' | 'usd' | 'other'. Thiếu = 'other' ⇒ không quy được USD (fail-safe). */
  readonly pricing?: 'eth' | 'usd' | 'other';
}

export interface AllowlistFile {
  readonly chainId: number;
  readonly routers?: Readonly<Record<string, string>>;
  readonly routersV3?: Readonly<Record<string, string>>;
  readonly quoterV2?: string;
  readonly permit2?: string;
  readonly tokens: Readonly<Record<string, AllowlistTokenEntry>>;
}

export class AllowlistError extends Error {}

export function parseAllowlist(json: unknown): AllowlistFile {
  const a = json as Partial<AllowlistFile> | null;
  if (!a || typeof a !== 'object') throw new AllowlistError('allowlist không phải object');
  if (typeof a.chainId !== 'number') throw new AllowlistError('allowlist thiếu chainId');
  if (!a.tokens || typeof a.tokens !== 'object') throw new AllowlistError('allowlist thiếu tokens');
  for (const [k, v] of Object.entries(a.tokens)) {
    if (!v || typeof v.address !== 'string' || !/^0x[0-9a-fA-F]{40}$/.test(v.address)) {
      throw new AllowlistError(`token ${k}: địa chỉ sai định dạng (T-G: địa chỉ hỏng -> FAIL STARTUP)`);
    }
    if (typeof v.decimals !== 'number' || v.decimals < 0 || v.decimals > 36) {
      throw new AllowlistError(`token ${k}: decimals không hợp lệ`);
    }
  }
  return a as AllowlistFile;
}

export function loadAllowlist(path: string): AllowlistFile {
  return parseAllowlist(JSON.parse(readFileSync(path, 'utf8')));
}

/** Registry Tier-1: key + địa chỉ + decimals kỳ vọng (từ allowlist, không tự bịa). */
export function tokenSpecsFromAllowlist(al: AllowlistFile): TokenSpec[] {
  return Object.entries(al.tokens).map(([key, v]) => ({
    key,
    address: getAddress(v.address),
    decimals: v.decimals,
    symbol: key,
    tradable: v.tradable,
    pricing: v.pricing ?? 'other'
  }));
}

/** Tra token theo ĐỊA CHỈ (§137: symbol không bao giờ là danh tính). */
export function findSpecByAddress(specs: readonly TokenSpec[], address: string): TokenSpec | null {
  const target = address.toLowerCase();
  for (const s of specs) if (s.address.toLowerCase() === target) return s;
  return null;
}

export type TokenVerdict =
  | { readonly ok: true; readonly meta: TokenMetadata; readonly warnings: readonly string[] }
  | { readonly ok: false; readonly reason: string };

/**
 * Xác minh token trên chain KHỚP allowlist. Không khớp -> từ chối, KHÔNG tự chấp nhận (§17, §137).
 * Lý do trả về là machine-readable để đưa vào log/reason code.
 */
export async function verifyToken(reader: ChainReader, spec: TokenSpec): Promise<TokenVerdict> {
  const code = await reader.getCode(spec.address);
  if (!code || code === '0x') return { ok: false, reason: 'TOKEN_NO_CODE' };
  let meta: TokenMetadata;
  try {
    meta = await reader.getTokenMetadata(spec.address);
  } catch {
    return { ok: false, reason: 'TOKEN_METADATA_UNREADABLE' };
  }
  // decimals là thứ ảnh hưởng trực tiếp tới số học bigint -> lệch là dừng.
  if (meta.decimals !== spec.decimals) {
    return { ok: false, reason: `TOKEN_DECIMALS_MISMATCH on-chain=${meta.decimals} allowlist=${spec.decimals}` };
  }
  // Symbol CHỈ là cảnh báo mềm, KHÔNG BAO GIỜ là cớ từ chối:
  //  - danh tính là chainId + address (Rule 4), và địa chỉ đã được allowlist kiểm
  //  - Tether đổi tên in-place: "USDT" -> "USD₮0" trên CÙNG một địa chỉ (§12). So symbol mà chặn
  //    thì bot từ chối chính tài sản chính của mình — đúng lỗi mà test online đã bắt được.
  const warnings: string[] = [];
  if (meta.symbol.toUpperCase() !== spec.symbol.toUpperCase()) {
    warnings.push(
      `TOKEN_SYMBOL_MISMATCH on-chain=${meta.symbol} allowlist=${spec.symbol} (địa chỉ khớp -> chấp nhận, chỉ cảnh báo)`
    );
  }
  return { ok: true, meta, warnings };
}
