/**
 * Skeleton — khung chờ cho khối NGUỒN CHẬM (bảng giao dịch, biểu đồ nến).
 *
 * Luật:
 *  - khi CHƯA có bản đọc ĐẦU TIÊN (`data === null` + `loading`) thì hiện khung chờ, KHÔNG hiện bảng rỗng
 *    (bảng rỗng dễ bị đọc thành "không có lệnh nào" — SAI);
 *  - khung chờ có CHỮ nói đang tải gì + `role="status"` để trình đọc màn hình đọc;
 *  - nhấp nháy bằng ĐỘ MỜ (không gradient, không đổ bóng — ràng buộc chủ dự án) và tắt khi
 *    `prefers-reduced-motion` (xem `styles.css`);
 *  - số hàng cố định ⇒ không nhảy bố cục (CLS) khi dữ liệu về.
 */

import type { ReactNode } from 'react';

export interface SkeletonProps {
  /** Số dòng khung (mặc định 4). */
  readonly rows?: number;
  /** Chữ mô tả đang tải gì (bắt buộc — không có khung chờ im lặng). */
  readonly label: string;
}

export function Skeleton({ rows = 4, label }: SkeletonProps): ReactNode {
  return (
    <div className="flex flex-col gap-xs" role="status" aria-live="polite" data-testid="skeleton">
      <span className="text-label text-muted-fg">{label}</span>
      {Array.from({ length: rows }, (_, i) => (
        <span key={i} className="skeleton" aria-hidden="true" />
      ))}
    </div>
  );
}
