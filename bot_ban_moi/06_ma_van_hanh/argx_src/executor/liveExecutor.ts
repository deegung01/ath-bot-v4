/**
 * Executor LIVE — dựng `PipelinePorts` cho MODE=LIVE.
 *
 * Vì sao cần lớp này: `Pipeline` cố tình không biết gì về chain thật — nó chỉ nói chuyện qua `ports`.
 * Chạy LIVE nghĩa là phải dựng đúng bộ ports đó từ: đọc chain, làn nonce, bộ ký, và **một** đường ghi
 * duy nhất là `broadcast` (§117). Lớp này KHÔNG tự quyết định gì về giao dịch, nó chỉ:
 *   1) từ chối dựng ports nếu chưa đủ điều kiện chạy LIVE (fail-closed), và
 *   2) nối các mảnh đã có (`NonceLane`, `makeSigner`, `ChainReader`) vào hợp đồng ports.
 *
 * Hai thứ cố tình ĐỂ Ở NGOÀI (tầng gọi truyền vào) vì chúng là chính sách, không phải wiring:
 *  - `obtainQuote`  — chọn pool/quote (§45, P2)
 *  - `waitReceipt` / `reconcileInventory` — chính sách chờ & đối soát (§121–123)
 *  - `broadcast`    — đường ghi duy nhất, phải do tầng gọi cung cấp để không có cửa thứ hai.
 */
import type { Address, ChainReader, WalletSnapshot } from '../chain/types.js';
import type { Db } from '../db/db.js';
import { assertEoa, assertSignerMatches } from '../chain/wallet.js';
import { makeSigner } from '../engine/signer.js';
import { NonceLane } from '../chain/nonce.js';
import type { BreakerState } from '../engine/breaker.js';
import type { Mode, PipelineConfig, PipelinePorts } from '../engine/pipeline.js';

/** Dựng ports LIVE khi chưa đủ điều kiện -> ném lỗi này (không bao giờ chạy nửa vời). */
export class LiveNotReadyError extends Error {
  constructor(readonly reason: string) {
    super(`chưa đủ điều kiện chạy LIVE: ${reason}`);
    this.name = 'LiveNotReadyError';
  }
}

/** Điều kiện tối thiểu để một tiến trình được phép chạy LIVE. */
export interface LivePreconditions {
  readonly mode: Mode;
  readonly walletAddress: string;
  readonly privateKey: string;
  /** Snapshot ví thật — dùng để chặn ví hợp đồng / EIP-7702 (§Part F). */
  readonly snapshot: WalletSnapshot;
  readonly hasNonceLane: boolean;
  readonly hasBroadcast: boolean;
  readonly hasWaitReceipt: boolean;
  readonly hasReconcile: boolean;
}

export type LiveReadiness = { readonly ok: true } | { readonly ok: false; readonly reason: string };

/**
 * Kiểm đủ điều kiện LIVE. Thứ tự kiểm = thứ tự nghiêm trọng: sai MODE trước, rồi tới khoá/ví,
 * rồi tới các port bắt buộc. Mọi nhánh thiếu đều trả lý do ĐỌC ĐƯỢC (không im lặng).
 *
 * Tái dùng đúng hai hàm đã có test: `assertSignerMatches` (khoá phải khớp WALLET_ADDRESS) và
 * `assertEoa` (ví phải là EOA thuần — không phải ví hợp đồng hay tài khoản EIP-7702).
 */
export function assertLiveReady(p: LivePreconditions): LiveReadiness {
  if (p.mode !== 'LIVE') return { ok: false, reason: `MODE=${p.mode}, cần LIVE` };
  if (!p.walletAddress) return { ok: false, reason: 'thiếu WALLET_ADDRESS' };
  if (!p.privateKey) return { ok: false, reason: 'thiếu PRIVATE_KEY' };
  try {
    assertSignerMatches(p.privateKey, p.walletAddress);
  } catch (e) {
    return { ok: false, reason: (e as Error).message };
  }
  try {
    assertEoa(p.snapshot);
  } catch (e) {
    return { ok: false, reason: (e as Error).message };
  }
  if (!p.hasNonceLane) return { ok: false, reason: 'thiếu làn nonce' };
  if (!p.hasBroadcast) return { ok: false, reason: 'thiếu đường broadcast (§117)' };
  if (!p.hasWaitReceipt) return { ok: false, reason: 'thiếu port waitReceipt (§121)' };
  if (!p.hasReconcile) return { ok: false, reason: 'thiếu port reconcileInventory (§122)' };
  return { ok: true };
}

export interface LiveDeps {
  readonly reader: ChainReader;
  readonly db: Db;
  readonly now: () => number;
  /** `cfg.mode` PHẢI là 'LIVE' — nếu không, `buildLivePorts` từ chối. */
  readonly cfg: PipelineConfig;
  readonly chainId: number;
  readonly walletAddress: string;
  readonly privateKey: string;
  readonly snapshot: WalletSnapshot;
  readonly breaker: BreakerState;
  readonly equity: PipelinePorts['equity'];
  readonly inventoryRaw: Readonly<Record<string, bigint>>;
  readonly nonceLane: NonceLane;
  /** §63: phí EIP-1559 dùng để ký. Tầng gọi tính từ chain (baseFee + priority). */
  readonly gasFees: { readonly maxFeePerGas: bigint; readonly maxPriorityFeePerGas: bigint };
  /** Hạn mức approve (E3): approve trực tiếp cho router, cap do tầng gọi quyết định. */
  readonly approveCapRaw: bigint;
  readonly obtainQuote: PipelinePorts['obtainQuote'];
  readonly simulate: PipelinePorts['simulate'];
  /** §117: ĐƯỜNG GHI DUY NHẤT ra chain. Không có cửa thứ hai nào khác trong dự án. */
  readonly broadcast: (raw: string) => Promise<string>;
  readonly waitReceipt: NonNullable<PipelinePorts['waitReceipt']>;
  readonly reconcileInventory: NonNullable<PipelinePorts['reconcileInventory']>;
  /** Cho phép test bơm bộ ký giả; mặc định dựng từ PRIVATE_KEY. */
  readonly signer?: ReturnType<typeof makeSigner>;
}

/**
 * Dựng `PipelinePorts` cho LIVE. Ném `LiveNotReadyError` nếu chưa đủ điều kiện — KHÔNG trả ports nửa vời.
 */
export function buildLivePorts(d: LiveDeps): PipelinePorts {
  const ready = assertLiveReady({
    mode: d.cfg.mode,
    walletAddress: d.walletAddress,
    privateKey: d.privateKey,
    snapshot: d.snapshot,
    hasNonceLane: d.nonceLane instanceof NonceLane,
    hasBroadcast: typeof d.broadcast === 'function',
    hasWaitReceipt: typeof d.waitReceipt === 'function',
    hasReconcile: typeof d.reconcileInventory === 'function'
  });
  if (!ready.ok) throw new LiveNotReadyError(ready.reason);

  const signer = d.signer ?? makeSigner(d.privateKey);
  const owner = d.walletAddress as Address;

  return {
    reader: d.reader,
    db: d.db,
    now: d.now,
    cfg: d.cfg,
    obtainQuote: d.obtainQuote,
    simulate: d.simulate,
    // allowance luôn hỏi cho CHÍNH ví này, người chi tiêu là router (§E3) — không nhận owner từ ngoài.
    getAllowance: (token: Address, spender: Address) => d.reader.getAllowance(token, owner, spender),
    approveCapRaw: d.approveCapRaw,
    // Hợp đồng port chỉ có (tx, nonce, gas); phí EIP-1559 lấy từ `deps.gasFees` đã tính sẵn.
    sign: (tx, nonce, gas) =>
      signer.sign(tx, {
        chainId: d.chainId,
        nonce,
        gas,
        maxFeePerGas: d.gasFees.maxFeePerGas,
        maxPriorityFeePerGas: d.gasFees.maxPriorityFeePerGas
      }),
    broadcast: d.broadcast,
    snapshot: d.snapshot,
    breaker: d.breaker,
    equity: d.equity,
    inventoryRaw: d.inventoryRaw,
    // §87 noPendingTx: có tx đang bay thì cổng chung chặn mở lệnh mới.
    pendingTx: d.nonceLane.hasInFlight(),
    nonceLane: {
      acquire: () => d.nonceLane.acquire(),
      peekNext: () => d.nonceLane.peekNext(),
      markUsed: (nonce: number, ok: boolean) => d.nonceLane.markUsed(nonce, ok)
    },
    waitReceipt: d.waitReceipt,
    reconcileInventory: d.reconcileInventory
  };
}
