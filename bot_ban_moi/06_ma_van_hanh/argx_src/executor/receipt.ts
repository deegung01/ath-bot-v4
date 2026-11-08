/**
 * Receipt, reconcile và nhả khoá intent — tầng thực thi (§87, §121–123).
 *
 * Nguyên tắc (§130 "ví là nguồn sự thật", §123 "không tự phát lại / không thay thế tx"):
 *  - Có receipt + success  -> FILLED
 *  - Có receipt + reverted -> REVERTED (đóng cycle, KHÔNG phát lại)
 *  - KHÔNG thấy receipt    -> UNKNOWN_TX_STATE: không kết luận, chuyển cho tầng trên kéo breaker INTEGRITY
 *
 * Hàm ở đây là hàm THUẦN/ít phụ thuộc: chỉ nhận `Db` và dữ liệu chain đã đọc sẵn, KHÔNG tự gọi mạng,
 * nên test được không cần RPC.
 */
import type { Db } from '../db/db.js';

/** Biên lai giao dịch đã chuẩn hoá (§121). `found=false` nghĩa là chưa biết, KHÔNG phải thất bại. */
export interface TxReceipt {
  readonly found: boolean;
  readonly status: 'success' | 'reverted' | null;
  readonly blockNumber: number | null;
  readonly gasUsed: bigint | null;
  readonly effectiveGasPrice: bigint | null;
}

export type ReconcileAction = 'MARK_FILLED' | 'MARK_REVERTED' | 'UNKNOWN_TX_STATE';

export interface ReconcileOutcome {
  readonly action: ReconcileAction;
  /** true = đã kết luận được trạng thái; false = chưa biết (cần người/breaker xử lý). */
  readonly resolved: boolean;
  readonly detail: string;
}

/**
 * §121–123: từ biên lai suy ra hành động. KHÔNG bao giờ kết luận thất bại khi chưa thấy biên lai —
 * "chưa thấy" và "đã revert" là hai chuyện khác nhau, gộp chúng lại là cách mất tiền.
 */
export function reconcileReceipt(receipt: TxReceipt): ReconcileOutcome {
  if (!receipt.found) {
    return {
      action: 'UNKNOWN_TX_STATE',
      resolved: false,
      detail: 'không thấy receipt -> KHÔNG kết luận, KHÔNG phát lại, chờ đối chiếu (§123)'
    };
  }
  if (receipt.status === 'success') {
    return { action: 'MARK_FILLED', resolved: true, detail: 'receipt success -> FILLED, đối soát số dư thật' };
  }
  if (receipt.status === 'reverted') {
    return { action: 'MARK_REVERTED', resolved: true, detail: 'receipt reverted -> đóng cycle, không phát lại' };
  }
  return { action: 'UNKNOWN_TX_STATE', resolved: false, detail: 'receipt thiếu trường status -> coi như chưa biết' };
}

/**
 * §87: nhả khoá intent đã chiếm ở bước 3 của pipeline.
 *
 * Chỉ cập nhật khi intent đang thực sự ở trạng thái `LOCKED` (điều kiện trong WHERE), nên gọi
 * nhiều lần là vô hại và không ghi đè trạng thái cuối của một lần chạy khác.
 * Trả `true` nếu lần gọi này thực sự nhả được khoá.
 */
export function releaseLockIfHeld(db: Db, intentId: string, finalState: 'DONE' | 'FAILED' = 'FAILED'): boolean {
  const res = db
    .prepare('UPDATE intents SET state = ? WHERE intent_id = ? AND state = ?')
    .run(finalState, intentId, 'LOCKED');
  return Number(res.changes) > 0;
}
