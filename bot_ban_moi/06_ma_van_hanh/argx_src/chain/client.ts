import { createPublicClient, http, getAddress, parseAbi, type PublicClient } from 'viem';
import { arbitrum } from 'viem/chains';
import { StartupError, type Address, type ChainReader, type SimResult, type StateOverride, type TokenMetadata, type TxReceipt } from './types.js';

const ERC20 = parseAbi([
  'function symbol() view returns (string)',
  'function name() view returns (string)',
  'function decimals() view returns (uint8)',
  'function balanceOf(address) view returns (uint256)',
  'function allowance(address,address) view returns (uint256)'
]);

export interface ChainClientOptions {
  readonly rpcUrlPrimary: string;
  readonly rpcUrlFallback?: string;
  readonly expectedChainId: number;
  readonly timeoutMs?: number;
  /** Cho phép test bơm client giả. */
  readonly clientFactory?: (url: string, timeoutMs: number) => PublicClient;
}

/**
 * Đọc chain qua viem với 1 RPC dự phòng.
 * Bất biến: chainId PHẢI khớp, nếu không -> FAIL STARTUP (§3, §153). Không bao giờ tự chuyển mạng.
 */
export class RpcChainReader implements ChainReader {
  private readonly primary: PublicClient;
  private readonly fallback: PublicClient | null;
  private active: 'primary' | 'fallback' = 'primary';
  private readonly expected: number;
  private verified = false;

  constructor(opts: ChainClientOptions) {
    const timeout = opts.timeoutMs ?? 10_000;
    const make =
      opts.clientFactory ??
      ((url: string, t: number) => createPublicClient({ chain: arbitrum, transport: http(url, { timeout: t }) }) as PublicClient);
    this.primary = make(opts.rpcUrlPrimary, timeout);
    this.fallback = opts.rpcUrlFallback && opts.rpcUrlFallback.length > 0 ? make(opts.rpcUrlFallback, timeout) : null;
    this.expected = opts.expectedChainId;
  }

  get label(): string {
    return this.active;
  }

  private get client(): PublicClient {
    return this.active === 'fallback' && this.fallback ? this.fallback : this.primary;
  }

  private async withFailover<T>(fn: (c: PublicClient) => Promise<T>): Promise<T> {
    try {
      return await fn(this.client);
    } catch (err) {
      if (this.active === 'primary' && this.fallback) {
        this.active = 'fallback';
        return await fn(this.fallback);
      }
      throw err;
    }
  }

  /** Kiểm tra chain đúng; gọi 1 lần ở startup. */
  async verifyChain(): Promise<number> {
    const id = await this.getChainId();
    if (id !== this.expected) {
      throw new StartupError('WRONG_CHAIN', `RPC trả chainId=${id}, cần ${this.expected}. FAIL STARTUP (§3).`);
    }
    this.verified = true;
    return id;
  }

  private assertVerified(): void {
    if (!this.verified) throw new StartupError('CHAIN_NOT_VERIFIED', 'Phải gọi verifyChain() trước khi đọc dữ liệu.');
  }

  getChainId(): Promise<number> {
    return this.withFailover(async (c) => Number(await c.getChainId()));
  }

  async getCode(address: Address): Promise<string | undefined> {
    this.assertVerified();
    return this.withFailover((c) => c.getCode({ address: getAddress(address) }));
  }

  async getBalance(address: Address): Promise<bigint> {
    this.assertVerified();
    return this.withFailover((c) => c.getBalance({ address: getAddress(address) }));
  }

  async getTransactionCount(address: Address): Promise<number> {
    this.assertVerified();
    return this.withFailover((c) => c.getTransactionCount({ address: getAddress(address) }));
  }

  async getGasPrice(): Promise<bigint> {
    this.assertVerified();
    return this.withFailover((c) => c.getGasPrice());
  }

  async getTokenMetadata(token: Address): Promise<TokenMetadata> {
    this.assertVerified();
    const a = getAddress(token);
    return this.withFailover(async (c) => {
      const [symbol, name, decimals] = await Promise.all([
        c.readContract({ address: a, abi: ERC20, functionName: 'symbol' }),
        c.readContract({ address: a, abi: ERC20, functionName: 'name' }),
        c.readContract({ address: a, abi: ERC20, functionName: 'decimals' })
      ]);
      return { symbol: String(symbol), name: String(name), decimals: Number(decimals) };
    });
  }

  async getTokenBalance(token: Address, holder: Address): Promise<bigint> {
    this.assertVerified();
    return this.withFailover((c) =>
      c.readContract({ address: getAddress(token), abi: ERC20, functionName: 'balanceOf', args: [getAddress(holder)] })
    );
  }

  async getAllowance(token: Address, owner: Address, spender: Address): Promise<bigint> {
    this.assertVerified();
    return this.withFailover((c) =>
      c.readContract({
        address: getAddress(token),
        abi: ERC20,
        functionName: 'allowance',
        args: [getAddress(owner), getAddress(spender)]
      })
    );
  }

  async getTxReceipt(txHash: string): Promise<TxReceipt> {
    this.assertVerified();
    return this.withFailover(async (c) => {
      try {
        const r = await c.getTransactionReceipt({ hash: txHash as `0x${string}` });
        if (!r) return { found: false, status: null, blockNumber: null };
        return {
          found: true,
          status: r.status === 'success' ? 'success' : 'reverted',
          blockNumber: r.blockNumber === null ? null : Number(r.blockNumber)
        };
      } catch {
        // Chưa có receipt (hoặc RPC không biết tx) -> KHÔNG kết luận là thất bại.
        return { found: false, status: null, blockNumber: null };
      }
    });
  }

  async simulate(
    from: Address,
    to: Address,
    data: string,
    stateOverride?: readonly StateOverride[]
  ): Promise<SimResult> {
    this.assertVerified();
    // Ghi chú: revert KHÔNG phải lỗi RPC -> không failover, mà trả về ok=false để tầng trên phân loại.
    return this.withFailover(async (c) => {
      try {
        const res = await c.call({
          account: getAddress(from),
          to: getAddress(to),
          data: data as `0x${string}`,
          ...(stateOverride && stateOverride.length > 0
            ? {
                stateOverride: stateOverride.map((o) => ({
                  address: getAddress(o.address),
                  ...(o.code !== undefined ? { code: o.code as `0x${string}` } : {}),
                  ...(o.balance !== undefined ? { balance: o.balance } : {}),
                  ...(o.stateDiff !== undefined
                    ? {
                        stateDiff: o.stateDiff.map((d) => ({
                          slot: d.slot as `0x${string}`,
                          value: d.value as `0x${string}`
                        }))
                      }
                    : {})
                }))
              }
            : {})
        });
        return { ok: true, data: res.data ?? '0x', revertReason: null, rawError: null };
      } catch (err) {
        const e = err as { message?: string; shortMessage?: string; details?: string };
        return {
          ok: false,
          data: '0x',
          revertReason: e.shortMessage ?? e.details ?? null,
          rawError: `${e.shortMessage ?? ''} ${e.details ?? ''} ${e.message ?? ''}`.trim()
        };
      }
    });
  }

  async call(to: Address, data: string): Promise<string> {
    this.assertVerified();
    return this.withFailover(async (c) => (await c.call({ to: getAddress(to), data: data as `0x${string}` })).data ?? '0x');
  }
}

export function createChainReader(opts: ChainClientOptions): RpcChainReader {
  return new RpcChainReader(opts);
}
