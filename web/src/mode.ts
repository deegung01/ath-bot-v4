/**
 * Nhãn chế độ chạy dùng CHUNG toàn Dashboard (khớp launcher `MODE_META` và README):
 *  - PAPER   → "Mô phỏng (PAPER)"
 *  - DRY_RUN → "Chạy thử (DRY_RUN)"
 *  - LIVE    → "Tiền thật (LIVE)"
 * Chưa biết/mode lạ ⇒ `null` để UI hiện "—" thay vì đoán bừa.
 */
export function modeLabel(mode?: string | null): string | null {
  const raw = (mode ?? '').trim().toUpperCase();
  if (raw === '') return null;
  if (raw === 'PAPER') return 'Mô phỏng (PAPER)';
  if (raw === 'DRY_RUN' || raw === 'DRY') return 'Chạy thử (DRY_RUN)';
  if (raw === 'LIVE') return 'Tiền thật (LIVE)';
  return raw;
}

/** `true` khi mode là tiền thật (dùng cho màu cảnh báo). */
export function isLiveMode(mode?: string | null): boolean {
  return (mode ?? '').trim().toUpperCase() === 'LIVE';
}
