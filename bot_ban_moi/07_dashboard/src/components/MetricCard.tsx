/**
 * MetricCard — thẻ số liệu NHỎ, ĐẶC (Panel 1): nhãn chữ hoa 12px + số mono `tabular-nums` + lý do.
 *
 * Bất biến:
 *  - số LUÔN là `Value` của `format.ts` ⇒ giá trị thiếu hiện `—` kèm LÝ DO (không bao giờ `0` giả);
 *  - trạng thái (`normal`/`warning`/`critical`) đổi MÀU VIỀN + MÀU SỐ **và** được đọc trong `aria-label`
 *    (DESIGN_RULES §1: màu không phải kênh thông tin duy nhất);
 *  - độ rộng số ổn định (`tabular-nums`) ⇒ số đổi không đẩy bố cục (DESIGN_RULES §3, CLS).
 */

import type { ReactNode } from 'react';

import type { Value } from '../format';

/** Sắc thái của thẻ → token `--metric-*`. */
export type MetricState = 'normal' | 'warning' | 'critical';

const STATE_WORD: Readonly<Record<MetricState, string>> = {
  normal: 'bình thường',
  warning: 'cần chú ý',
  critical: 'nghiêm trọng'
};

export interface MetricCardProps {
  /** Nhãn ngắn, chữ hoa (vd `MODE`, `GAS`, `EQUITY`, `TIER`, `RISK`). */
  readonly label: string;
  /** Giá trị đã định dạng sẵn (dùng `format.ts` để có `—` + lý do). */
  readonly value: Value;
  readonly state?: MetricState;
  /** Ghi chú thêm (vd lý do gas). Không thay thế `value.reason`. */
  readonly hint?: string | null;
}

export function MetricCard({ label, value, state = 'normal', hint }: MetricCardProps): ReactNode {
  const why = value.reason;
  return (
    <div
      className="metric"
      data-state={state}
      title={value.title ?? why ?? undefined}
      role="group"
      aria-label={`${label}: ${value.text} — ${STATE_WORD[state]}${why === null ? '' : ` (lý do: ${why})`}`}
      data-testid="metric-card"
    >
      <span className="metric-label">{label}</span>
      <span className="metric-value">{value.text}</span>
      {why !== null ? <span className="metric-hint">{why}</span> : hint === null || hint === undefined ? null : <span className="metric-hint">{hint}</span>}
    </div>
  );
}
