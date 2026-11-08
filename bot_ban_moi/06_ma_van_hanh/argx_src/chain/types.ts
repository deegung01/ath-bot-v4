/** Kiểu dùng chung cho tầng chain (P1). Interface hẹp để test được bằng bản giả, không cần mạng. */

export type Address = `0x${string}`;

/** Danh tính tài sản. Rule 4: danh tính = chainId + address, KHÔNG BAO GIỜ là symbol. */
export interface AssetIdentity {
  readonly chainId: number;
  /** Với native ETH dùng địa chỉ sentinel 0x0 (theo quy ước Uniswap); WETH là ERC-20 riêng. */
  readonly address: Address;
  readonly kind: 'native' | 'erc20';
}

export const NATIVE_ETH_SENTINEL: Address = '0x0000000000000000000000000000000000000000';

/** Ghi đè trạng thái cho mô phỏng (không gửi lên chain, chỉ ảnh hưởng eth_call). */
export interface StateOverride {
  readonly address: Address;
  readonly code?: string;
  readonly balance?: bigint;
  /** Ghi đè storage: mảng {slot, value} — đúng dạng viem/JSON-RPC yêu cầu. */
  readonly stateDiff?: readonly { readonly slot: string; readonly value: string }[];
}

export interface TxReceipt {
  readonly found: boolean;
  readonly status: 'success' | 'reverted' | null;
  readonly blockNumber: number | null;
}

export interface SimResult {
  readonly ok: boolean;
  readonly data: string;
  readonly revertReason: string | null;
  readonly rawError: string | null;
}

/** Đọc dữ liệu chain — mọi thứ P1/P2 cần, không hơn. */
export interface ChainReader {
  readonly label: string;
  /** Kiểm tra chainId đúng với chain mục tiêu; ném StartupError('WRONG_CHAIN') nếu sai (§153). */
  verifyChain(): Promise<number>;
  getChainId(): Promise<number>;
  /** '0x' hoặc undefined = EOA (không có code). */
  getCode(address: Address): Promise<string | undefined>;
  getBalance(address: Address): Promise<bigint>;
  getTransactionCount(address: Address): Promise<number>;
  getGasPrice(): Promise<bigint>;
  getTokenMetadata(token: Address): Promise<TokenMetadata>;
  getTokenBalance(token: Address, holder: Address): Promise<bigint>;
  getAllowance(token: Address, owner: Address, spender: Address): Promise<bigint>;
  /** Gọi thô (dùng cho getPool/QuoterV2 ở P2 và verify ở P1). */
  call(to: Address, data: string): Promise<string>;
  /** Trạng thái giao dịch đã phát — dùng cho phục hồi sau restart (§88, §121-122). */
  getTxReceipt(txHash: string): Promise<TxReceipt>;
  /** Mô phỏng cục bộ, không gửi lên chain. `from` tường minh vì không cần chữ ký. */
  simulate(from: Address, to: Address, data: string, stateOverride?: readonly StateOverride[]): Promise<SimResult>;
}

export interface TokenMetadata {
  readonly symbol: string;
  readonly name: string;
  readonly decimals: number;
}

/** Một tài sản Tier-1 trong allowlist. */
export interface TokenSpec {
  readonly key: string;
  readonly address: Address;
  readonly decimals: number;
  readonly symbol: string;
  readonly tradable: boolean;
  /**
   * NGUỒN GIÁ để quy ra USD — khai báo TƯỜNG MINH, không suy từ symbol (Rule 4).
   *  - `'eth'`  : định giá theo giá ETH (WETH)
   *  - `'usd'`  : neo 1 USD (stablecoin)
   *  - `'other'`/thiếu: KHÔNG biết giá ⇒ `usd = null`, KHÔNG cộng vào vốn triển khai (fail-safe)
   *
   * Vì sao bắt buộc phải có: bản trước suy giá bằng `key.includes('WETH') ? ethUsd : 1` — thêm token
   * thứ ba (vd ARB) là **âm thầm** định giá nó $1 và làm sai vốn triển khai (review P4, mục B4).
   */
  readonly pricing?: 'eth' | 'usd' | 'other';
}

export interface AssetBalance {
  readonly key: string;
  readonly identity: AssetIdentity;
  readonly raw: bigint;
  readonly decimals: number;
  readonly human: string;
  readonly usd: number | null;
}

export interface GasAssessment {
  readonly gasPerSwapUsd: number;
  readonly reserveUsd: number;
  readonly haveUsd: number;
  readonly ready: boolean;
  readonly reason: string | null;
}

export interface WalletSnapshot {
  readonly address: Address;
  readonly isEoa: boolean;
  readonly nonce: number;
  readonly nativeEthWei: bigint;
  readonly ethUsd: number;
  readonly assets: readonly AssetBalance[];
  readonly rejected: readonly { readonly address: Address; readonly reason: string }[];
  /** Cảnh báo mềm (vd symbol khác allowlist do hợp đồng đổi tên) — KHÔNG chặn giao dịch. */
  readonly warnings: readonly string[];
  readonly gas: GasAssessment;
  readonly deployableUsd: number;
  readonly microMode: boolean;
  readonly tradableNow: readonly string[];
}

/** Lỗi khởi động: sai chain, sai ví, allowlist hỏng (§153, §170). */
export class StartupError extends Error {
  readonly code: string;
  constructor(code: string, message: string) {
    // Mã lỗi nằm ngay trong message: log đọc được bằng máy (grep) và bằng người.
    super(`[${code}] ${message}`);
    this.name = 'StartupError';
    this.code = code;
  }
}
