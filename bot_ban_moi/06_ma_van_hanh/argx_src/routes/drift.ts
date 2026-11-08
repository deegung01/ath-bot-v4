/** Theo dõi độ lệch chi phí route (Part J.3). Hàm thuần: không đọc mạng, không đọc file. */

/** Trung vị của mảng số. Mảng rỗng -> 0 (và caller phải kiểm tra `samples`). */
export function median(xs: readonly number[]): number {
  if (xs.length === 0) return 0;
  const s = [...xs].sort((a, b) => a - b);
  const mid = s.length >> 1;
  const hi = s[mid] ?? 0;
  if (s.length % 2 === 1) return hi;
  const lo = s[mid - 1] ?? 0;
  return (lo + hi) / 2;
}

/** Cần tối thiểu bao nhiêu mẫu mới dám kết luận "lệch" (tránh kết luận từ 1-2 lệnh). */
export const MIN_SAMPLES = 5;

export interface DriftVerdict {
  readonly drift: boolean;
  readonly samples: number;
  readonly medianBps: number;
  readonly thresholdBps: number;
  /** Số bps cần nới thêm cho biên độ lệnh mới để phủ phần chi phí vượt trung vị. */
  readonly extraBps: number;
}

/**
 * Cửa sổ trượt chi phí vòng lệnh thực tế (bps). Khi pool/route thay đổi (thanh khoản chuyển nhà,
 * pool cũ chết, V4 xuất hiện) chi phí sẽ lệch khỏi trung vị -> cảnh báo + nới biên độ (KHÔNG tự hạ cổng).
 */
export class RouteCostWindow {
  private readonly buf: number[] = [];
  constructor(private readonly size: number) {
    if (size < 1) throw new Error('RouteCostWindow size phải >= 1');
  }

  push(costBps: number): void {
    if (!Number.isFinite(costBps) || costBps < 0) throw new Error(`chi phí bps không hợp lệ: ${costBps}`);
    this.buf.push(costBps);
    while (this.buf.length > this.size) this.buf.shift();
  }

  values(): readonly number[] {
    return [...this.buf];
  }

  get samples(): number {
    return this.buf.length;
  }

  /** currentBps cao hơn trung vị quá alertPct% -> drift. Chưa đủ mẫu -> không kết luận. */
  verdict(currentBps: number, alertPct: number): DriftVerdict {
    if (!Number.isFinite(currentBps) || currentBps < 0) throw new Error(`chi phí hiện tại không hợp lệ: ${currentBps}`);
    if (alertPct <= 0) throw new Error('alertPct phải > 0');
    const med = median(this.buf);
    const threshold = med * (1 + alertPct / 100);
    const enough = this.buf.length >= Math.min(MIN_SAMPLES, this.size);
    return {
      drift: enough && currentBps > threshold,
      samples: this.buf.length,
      medianBps: med,
      thresholdBps: threshold,
      extraBps: Math.max(0, currentBps - med)
    };
  }
}
