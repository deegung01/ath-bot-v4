/**
 * StatusBadge — chấm 8px + chữ 12px + màu NGỮ NGHĨA (token lớp 2/3 trong `styles.css`).
 *
 * Bất biến (DESIGN_RULES §1): trạng thái **không bao giờ chỉ bằng màu** — chấm màu luôn đi kèm CHỮ,
 * và `aria-label` đọc đủ cặp `nhãn: giá trị` cho trình đọc màn hình. Không có nhánh im lặng:
 * `state = 'idle'` nghĩa là CHƯA BIẾT (chữ phải nói rõ vì sao), KHÁC 'online'.
 */

import type { ReactNode } from 'react';

/** Trạng thái của badge → ánh xạ sang token `--badge-*` trong `styles.css`. */
export type BadgeState = 'online' | 'offline' | 'warning' | 'pending' | 'idle';

const STATE_WORD: Readonly<Record<BadgeState, string>> = {
  online: 'đạt',
  offline: 'không đạt',
  warning: 'cảnh báo',
  pending: 'đang chờ',
  idle: 'chưa biết'
};

export interface StatusBadgeProps {
  readonly state: BadgeState;
  /** Chữ hiện ra (bắt buộc) — vd `GAS_READY`, `/health ok`, `QUOTE TRONG TRẦN`. */
  readonly label: string;
  /** Nhãn dài cho trình đọc màn hình khi `label` đã quá ngắn để hiểu một mình. */
  readonly srLabel?: string;
  /** Lý do / giá trị thô — hiện qua `title` (không phải nguồn thông tin DUY NHẤT: `label` luôn có). */
  readonly hint?: string | null;
}

export function StatusBadge({ state, label, srLabel, hint }: StatusBadgeProps): ReactNode {
  return (
    <span className="badge" data-state={state} title={hint ?? undefined} aria-label={`${srLabel ?? label} — ${STATE_WORD[state]}`}>
      <span className="badge-dot" aria-hidden="true" />
      {label}
    </span>
  );
}
