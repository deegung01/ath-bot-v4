import { privateKeyToAccount } from 'viem/accounts';
import { robustAddress } from '../util/address.js';
import { assessGas, type GasParams } from './gas.js';
import { verifyToken } from './tokens.js';
import {
  NATIVE_ETH_SENTINEL,
  StartupError,
  type Address,
  type AssetBalance,
  type ChainReader,
  type TokenSpec,
  type WalletSnapshot
} from './types.js';

export interface WalletSnapshotOptions {
  readonly address: string;
  readonly ethUsd: number;
  readonly specs: readonly TokenSpec[];
  readonly gasPriceWei: bigint;
  readonly gasTxCount: number;
  readonly gasMultiplier: number;
  readonly microModeThresholdUsd: number;
  /**
   * Giá USD cho MỘT đơn vị nguyên của từng token, KHOÁ THEO ĐỊA CHỈ (lowercase) — Rule 4: giá trị không
   * bao giờ suy từ symbol. Token không có trong bảng ⇒ `usd = null` và KHÔNG được cộng vào vốn triển khai.
   * Dựng bảng này bằng `usdPricesFromSpecs(specs, ethUsd)` khi muốn theo đúng `pricing` của allowlist.
   */
  readonly usdPerUnitByAddress: Readonly<Record<string, number>>;
}

/**
 * Dựng bảng giá theo ĐỊA CHỈ từ `pricing` khai báo trong allowlist (`TokenSpec.pricing`).
 * Token có `pricing` thiếu hoặc `'other'` sẽ KHÔNG có giá (usd = null) — cố ý: thà không biết giá còn hơn
 * định giá sai rồi đem số sai đó đi tính vốn triển khai.
 */
export function usdPricesFromSpecs(
  specs: readonly TokenSpec[],
  ethUsd: number
): Record<string, number> {
  const out: Record<string, number> = {};
  for (const s of specs) {
    if (s.pricing === 'eth') out[s.address.toLowerCase()] = ethUsd;
    else if (s.pricing === 'usd') out[s.address.toLowerCase()] = 1;
  }
  return out;
}

function toUsd(raw: bigint, decimals: number, usdPerUnit: number | null): number | null {
  if (usdPerUnit === null) return null;
  return (Number(raw) / 10 ** decimals) * usdPerUnit;
}

/**
 * Đọc ví và phân loại (§136-§139, §155).
 * - native ETH: CHỈ gas, danh tính tách hẳn khỏi WETH (không bao giờ cộng gộp)
 * - token: phải qua verifyToken (địa chỉ + decimals), không khớp -> vào `rejected`, không dùng để giao dịch
 */
export async function snapshotWallet(reader: ChainReader, opts: WalletSnapshotOptions): Promise<WalletSnapshot> {
  const address = robustAddress(opts.address);
  const code = await reader.getCode(address);
  const isEoa = !code || code === '0x';

  const [nonce, nativeEthWei] = await Promise.all([
    reader.getTransactionCount(address),
    reader.getBalance(address)
  ]);

  const rejected: { address: Address; reason: string }[] = [];
  const warnings: string[] = [];
  const assets: AssetBalance[] = [];

  // native ETH trước: danh tính riêng, không tradable, không cộng vào vốn triển khai
  assets.push({
    key: 'NATIVE_ETH',
    identity: { chainId: 42161, address: NATIVE_ETH_SENTINEL, kind: 'native' },
    raw: nativeEthWei,
    decimals: 18,
    human: (Number(nativeEthWei) / 1e18).toFixed(18),
    usd: toUsd(nativeEthWei, 18, opts.ethUsd)
  });

  for (const spec of opts.specs) {
    const verdict = await verifyToken(reader, spec);
    if (!verdict.ok) {
      rejected.push({ address: spec.address, reason: verdict.reason });
      continue;
    }
    for (const warn of verdict.warnings) warnings.push(`${spec.key}: ${warn}`);
    const raw = await reader.getTokenBalance(spec.address, address);
    // B4 FIX: giá tra theo ĐỊA CHỈ từ bảng do tầng gọi cung cấp — KHÔNG suy từ symbol.
    const usdPerUnit = opts.usdPerUnitByAddress[spec.address.toLowerCase()] ?? null;
    if (usdPerUnit === null && spec.tradable) {
      warnings.push(
        `${spec.key}: không có nguồn giá (pricing) -> usd=null, KHÔNG cộng vào vốn triển khai`
      );
    }
    assets.push({
      key: spec.key,
      identity: { chainId: 42161, address: spec.address, kind: 'erc20' },
      raw,
      decimals: spec.decimals,
      human: (Number(raw) / 10 ** spec.decimals).toFixed(spec.decimals),
      usd: toUsd(raw, spec.decimals, usdPerUnit)
    });
  }

  const gasParams: GasParams = {
    nativeEthWei,
    gasPriceWei: opts.gasPriceWei,
    ethUsd: opts.ethUsd,
    txCount: opts.gasTxCount,
    multiplier: opts.gasMultiplier
  };
  const gas = assessGas(gasParams);

  // vốn triển khai = tài sản tradable (KHÔNG gồm native ETH dùng cho gas)
  let deployableUsd = 0;
  const tradableNow: string[] = [];
  for (const a of assets) {
    const spec = opts.specs.find((s) => s.key === a.key);
    if (!spec || !spec.tradable) continue;
    deployableUsd += a.usd ?? 0;
    if (a.raw > 0n) tradableNow.push(a.key);
  }

  return {
    address,
    isEoa,
    nonce,
    nativeEthWei,
    ethUsd: opts.ethUsd,
    assets,
    rejected,
    warnings,
    gas,
    deployableUsd,
    microMode: deployableUsd < opts.microModeThresholdUsd,
    tradableNow
  };
}

/** Ví không phải EOA (ví hợp đồng / EIP-7702) -> bot hiện tại không dùng được (§Part F, xem C-note). */
export function assertEoa(snapshot: WalletSnapshot): void {
  if (!snapshot.isEoa) {
    throw new StartupError(
      'NOT_AN_EOA',
      `Ví ${snapshot.address} có CODE trên chain (ví hợp đồng hoặc EIP-7702). Bot cần EOA thuần để ký. FAIL STARTUP.`
    );
  }
}

/**
 * Signer phải khớp WALLET_ADDRESS (§Part F, §3). Chạy offline, không cần mạng.
 * Không bao giờ ghi log private key — chỉ so địa chỉ dẫn xuất ra.
 */
export function assertSignerMatches(privateKey: string, walletAddress: string): Address {
  const expected = robustAddress(walletAddress);
  let derived: Address;
  try {
    derived = privateKeyToAccount(privateKey as `0x${string}`).address;
  } catch {
    throw new StartupError('BAD_PRIVATE_KEY', 'PRIVATE_KEY không dẫn xuất được địa chỉ (không phải khoá secp256k1 hợp lệ).');
  }
  if (derived.toLowerCase() !== expected.toLowerCase()) {
    throw new StartupError('SIGNER_MISMATCH', `PRIVATE_KEY dẫn xuất ${derived} nhưng WALLET_ADDRESS=${expected}. FAIL STARTUP.`);
  }
  return derived;
}

/**
 * Native ETH KHÔNG BAO GIỜ được bán/mua (D2: native ETH = gas only, value == 0 trên mọi tx).
 * Dùng cho §139 (SELL ETH khi ETH = 0) và §155 (native ETH phải là danh tính TÁCH BIỆT với WETH).
 */
export function assertNotNativeEth(key: string): void {
  if (/^(native_eth|eth)$/i.test(key.trim())) {
    throw new StartupError(
      'NATIVE_ETH_NOT_TRADABLE',
      `Không được giao dịch "${key}": native ETH chỉ dùng trả gas (D2). Muốn giao dịch ETH thì dùng WETH (${WETH_HINT}).`
    );
  }
}

const WETH_HINT = 'allowlist.tokens.WETH';

/** Tài sản native (ETH) KHÔNG BAO GIỜ được bán/mua (D2). Dùng cho §139. */
export function assertTradableKey(specs: readonly TokenSpec[], key: string): TokenSpec {
  const spec = specs.find((s) => s.key.toUpperCase() === key.toUpperCase());
  if (!spec) throw new StartupError('UNKNOWN_ASSET', `Không có tài sản nào tên "${key}" trong allowlist.`);
  if (!spec.tradable) throw new StartupError('ASSET_NOT_TRADABLE', `Tài sản "${spec.key}" không được phép giao dịch (allowlist tradable=false).`);
  return spec;
}
