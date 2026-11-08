/**
 * Phục hồi sau restart (§88, §121-122, §123).
 *
 * Nguyên tắc: ví là nguồn sự thật (§130). Với mỗi giao dịch chưa giải quyết:
 *  - có receipt, thành công  -> FILLED   (đối soát ở tầng trên)
 *  - có receipt, thất bại    -> REVERTED (đóng cycle)
 *  - KHÔNG xác định được     -> UNKNOWN_TX_STATE: dừng làn, kéo breaker INTEGRITY, báo người.
 * KHÔNG BAO GIỜ phát lại giao dịch cũ, KHÔNG bao giờ tự "thay thế" giao dịch (§123).
 */
import { BREAKER, trip, type BreakerState } from './breaker.js';
import { updateTxState, type Db } from '../db/db.js';
import type { Address, ChainReader } from '../chain/types.js';

export interface PendingTxRow {
  readonly txHash: string;
  readonly intentId: string | null;
  readonly nonce: number | null;
  readonly state: string;
}

export type RecoveryKind = 'NOTHING' | 'FILLED' | 'REVERTED' | 'UNKNOWN_TX_STATE' | 'MIXED';

/**
 * THỨ TỰ PHỤC HỒI (§88) — trước đây chỉ là một CÂU MÔ TẢ trong `actions`, không có gì ép tầng runner làm
 * theo (review P4 mục B9). Nay nó là dữ liệu CÓ KIỂU để tầng gọi tiêu thụ được.
 */
export const RECOVERY_ORDER = ['PROTECT', 'RECONCILE', 'PROTECTIVE_EXIT', 'ALLOW_ENTRY'] as const;
export type RecoveryStep = (typeof RECOVERY_ORDER)[number];

/**
 * Kế hoạch phục hồi theo trạng thái đã phát hiện.
 * Chưa xác định được trạng thái tx (UNKNOWN/MIXED) ⇒ DỪNG ở PROTECT + RECONCILE: không có chuyện
 * "thoát vị thế" hay "vào lệnh mới" khi còn chưa biết chain đang có gì (§123).
 */
export function recoveryPlan(kind: RecoveryKind): readonly RecoveryStep[] {
  if (kind === 'UNKNOWN_TX_STATE' || kind === 'MIXED') return ['PROTECT', 'RECONCILE'];
  return RECOVERY_ORDER;
}

/** Cổng cho tầng runner: chỉ được phép vào lệnh MỚI khi phục hồi đã XÁC ĐỊNH XONG trạng thái (§88). */
export function entryAllowedAfterRecovery(kind: RecoveryKind): boolean {
  return kind === 'NOTHING' || kind === 'FILLED' || kind === 'REVERTED';
}

export interface RecoveryResult {
  readonly kind: RecoveryKind;
  readonly resolved: number;
  readonly unknown: readonly string[];
  readonly actions: readonly string[];
  /** Thứ tự phải thực hiện, có kiểu — xem `recoveryPlan`. */
  readonly plan: readonly RecoveryStep[];
  readonly breaker: BreakerState;
}

export interface RecoveryPorts {
  readonly db: Db;
  readonly reader: ChainReader;
  readonly wallet: Address;
  readonly now: () => number;
  readonly idleBreaker: BreakerState;
}

export function listPendingTxs(db: Db): PendingTxRow[] {
  return db
    .prepare("SELECT tx_hash AS txHash, intent_id AS intentId, nonce, state FROM txs WHERE state IN ('PENDING','BROADCAST','UNKNOWN') ORDER BY created_ms ASC")
    .all() as unknown as PendingTxRow[];
}

export async function recoverOnStartup(p: RecoveryPorts): Promise<RecoveryResult> {
  const pending = listPendingTxs(p.db);
  const actions: string[] = [];
  if (pending.length === 0) {
    return {
      kind: 'NOTHING',
      resolved: 0,
      unknown: [],
      actions: ['RECONCILED: không có giao dịch chưa giải quyết'],
      plan: recoveryPlan('NOTHING'),
      breaker: p.idleBreaker
    };
  }

  const unknown: string[] = [];
  let filled = 0;
  let reverted = 0;
  let breaker = p.idleBreaker;

  for (const row of pending) {
    const receipt = await p.reader.getTxReceipt(row.txHash);
    if (!receipt.found) {
      // Chưa thấy receipt: KHÔNG kết luận, KHÔNG phát lại.
      unknown.push(row.txHash);
      updateTxState(p.db, row.txHash, 'UNKNOWN');
      actions.push(`UNKNOWN_TX_STATE: ${row.txHash} (không thấy receipt) -> dừng làn, chờ người kiểm tra`);
      breaker = trip(BREAKER.UNKNOWN_TX_STATE, `tx ${row.txHash} không xác định được`, p.now());
      continue;
    }
    if (receipt.status === 'success') {
      filled++;
      updateTxState(p.db, row.txHash, 'FILLED');
      actions.push(`FILLED: ${row.txHash} -> đối soát số dư thật của ví`);
    } else {
      reverted++;
      updateTxState(p.db, row.txHash, 'REVERTED');
      actions.push(`REVERTED: ${row.txHash} -> đóng cycle, không phát lại`);
    }
  }

  const kind: RecoveryKind =
    unknown.length > 0 ? (filled + reverted > 0 ? 'MIXED' : 'UNKNOWN_TX_STATE')
    : reverted > 0 && filled === 0 ? 'REVERTED'
    : 'FILLED';

  actions.push(
    'THỨ TỰ PHỤC HỒI: ' +
      recoveryPlan(kind)
        .map((s, i) => `${i + 1} ${s}`)
        .join(' -> ')
  );
  return { kind, resolved: filled + reverted, unknown, actions, plan: recoveryPlan(kind), breaker };
}
