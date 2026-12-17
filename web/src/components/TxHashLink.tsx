/**
 * TxHashLink — tx hash rút gọn, bấm ra explorer (Arbiscan) bằng URL **do API trả về**.
 *
 * Bất biến của dự án: mã nguồn dashboard KHÔNG chứa host ngoài (không có `arbiscan.io` trong code) —
 * `explorer`/`row.explorerUrl` là DỮ LIỆU của `/api/ledger`, ở đây chỉ dùng lại (`explorer.ts`).
 *
 * Không có URL ⇒ hiện hash dạng CHỮ + lý do (KHÔNG bịa link). Không có hash ⇒ `—` + lý do.
 */

import type { ReactNode } from 'react';

import { txUrl } from '../explorer';
import { cn } from '../lib/cn';
import type { LedgerRow } from '../types';

export interface TxHashLinkProps {
  /** Base explorer của payload (`/api/ledger` → `explorer`). */
  readonly explorer: string | null;
  readonly row: LedgerRow;
  readonly className?: string;
}

export function TxHashLink({ explorer, row, className }: TxHashLinkProps): ReactNode {
  const text = row.txHashShort ?? row.txHash;
  if (text === null || text === '') {
    return (
      <span className={cn('pnl-flat', className)} title={`không có tx hash cho hàng này (${row.missing.includes('txHash') ? 'schema đang đọc không có cột tx hash' : 'nguồn không trả giá trị'})`}>
        —
      </span>
    );
  }
  const url = txUrl(explorer, row);
  if (url === null) {
    return (
      <span className={cn('pnl-flat', className)} title={`${row.txHash ?? ''} — chưa có link explorer vì /api/ledger không trả \`explorer\` (hash vẫn là thật)`}>
        {text}
      </span>
    );
  }
  return (
    <a
      className={cn('font-mono', className)}
      href={url}
      target="_blank"
      rel="noopener noreferrer"
      title={`${row.txHash ?? ''} — mở explorer trong tab mới (URL do /api/ledger trả về; dashboard KHÔNG tự gọi ra ngoài)`}
      aria-label={`tx ${row.txHash ?? ''} — mở explorer trong tab mới`}
    >
      {text}
    </a>
  );
}
