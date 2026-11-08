import { getAddress } from 'viem';
import type { ChainReader } from '../chain/types.js';
import { tokenSpecsFromAllowlist, type AllowlistFile } from '../chain/tokens.js';

export interface AllowlistCheck {
  readonly step: string;
  readonly name: string;
  readonly pass: boolean;
  readonly detail: string;
}

export interface AllowlistReport {
  readonly ok: boolean;
  readonly checks: readonly AllowlistCheck[];
  readonly warnings: readonly string[];
}

const CHAIN_ARBITRUM = 42161;

/**
 * verify-allowlist — Part G. Đây là DỮ LIỆU ĐỂ KIỂM CHỨNG, không phải chân lý:
 * file allowlist có thể sai, chain là thứ quyết định.
 *
 *  1. chainId == 42161
 *  2. bytecode khác rỗng cho router V3, QuoterV2, Permit2 và MỌI token
 *  3. decimals() khớp file; symbol()/name() được ghi lại
 *  4. WETH: symbol == "WETH" và decimals == 18
 *  6. CẢNH BÁO (không fail) nếu có nhiều hơn 1 mục router -> cần review tay
 */
export async function verifyAllowlist(reader: ChainReader, al: AllowlistFile): Promise<AllowlistReport> {
  const checks: AllowlistCheck[] = [];
  const warnings: string[] = [];

  // 1. chain
  const onChainChainId = await reader.getChainId();
  checks.push({
    step: '1',
    name: 'chainId',
    pass: onChainChainId === CHAIN_ARBITRUM && al.chainId === CHAIN_ARBITRUM,
    detail: `RPC=${onChainChainId} allowlist=${al.chainId} yêu cầu=${CHAIN_ARBITRUM}`
  });

  // 2. bytecode
  const named: [string, string][] = [];
  if (al.routersV3) for (const [k, v] of Object.entries(al.routersV3)) named.push([`routersV3.${k}`, v]);
  if (al.quoterV2) named.push(['quoterV2', al.quoterV2]);
  if (al.permit2) named.push(['permit2', al.permit2]);
  for (const s of tokenSpecsFromAllowlist(al)) named.push([`token ${s.key}`, s.address]);

  for (const [label, addr] of named) {
    let code: string | undefined;
    try {
      code = await reader.getCode(getAddress(addr));
    } catch (err) {
      checks.push({ step: '2', name: label, pass: false, detail: `đọc code lỗi: ${(err as Error).message}` });
      continue;
    }
    const bytes = code && code !== '0x' ? (code.length - 2) / 2 : 0;
    checks.push({ step: '2', name: label, pass: bytes > 0, detail: `${addr} -> ${bytes} bytes` });
  }

  // 3 + 4. metadata token
  for (const spec of tokenSpecsFromAllowlist(al)) {
    try {
      const meta = await reader.getTokenMetadata(spec.address);
      const decOk = meta.decimals === spec.decimals;
      const isWeth = spec.key.toUpperCase() === 'WETH';
      const wethOk = !isWeth || (meta.symbol.toUpperCase() === 'WETH' && meta.decimals === 18);
      checks.push({
        step: '3',
        name: `token ${spec.key} metadata`,
        pass: decOk && wethOk,
        detail: `symbol=${meta.symbol} name="${meta.name}" decimals=${meta.decimals} (allowlist=${spec.decimals})`
      });
      if (!decOk) warnings.push(`${spec.key}: decimals lệch — PHẢI sửa allowlist trước khi dùng.`);
    } catch (err) {
      checks.push({ step: '3', name: `token ${spec.key} metadata`, pass: false, detail: `không đọc được: ${(err as Error).message}` });
    }
  }

  // 6. cảnh báo router nhiều phiên bản
  const routerCount = Object.keys(al.routers ?? {}).length + Object.keys(al.routersV3 ?? {}).length;
  if (routerCount > 1) {
    warnings.push(
      `${routerCount} địa chỉ router trong allowlist — cần review tay: theo E2 chỉ routersV3.swapRouter02 được dùng làm đích broadcast.`
    );
  }
  checks.push({ step: '6', name: 'số router trong allowlist', pass: true, detail: `${routerCount} (chỉ swapRouter02 là đích broadcast)` });

  return { ok: checks.every((c) => c.pass), checks, warnings };
}
