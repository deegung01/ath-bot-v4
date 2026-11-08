import type { Address, ChainReader } from './types.js';

/**
 * Làn nonce (§77). Bất biến:
 *  - mỗi nonce chỉ được cấp MỘT LẦN cho một giao dịch đang bay (acquire tuần tự hoá)
 *  - giao dịch không dùng được (ký lỗi, broadcast lỗi) -> release(used=false) trả nonce lại
 *  - lệch với chain -> resync() đọc lại từ chain, KHÔNG tự đoán
 *  Chưa cài đặt replace/speed-up (§123: Arbitrum không có mempool công khai).
 */
export class NonceLane {
  private next: number | null = null;
  private tail: Promise<void> = Promise.resolve();
  private outstanding = new Set<number>();

  constructor(
    private readonly reader: ChainReader,
    private readonly address: Address
  ) {}

  get expected(): number | null {
    return this.next;
  }

  get inFlight(): readonly number[] {
    return [...this.outstanding].sort((a, b) => a - b);
  }

  async init(): Promise<number> {
    const onChain = await this.reader.getTransactionCount(this.address);
    this.next = onChain;
    this.outstanding.clear();
    return onChain;
  }

  /** Cấp nonce kế tiếp; tuần tự hoá nên 2 lời gọi song song luôn nhận 2 nonce khác nhau. */
  async acquire(): Promise<number> {
    let release!: () => void;
    const prev = this.tail;
    this.tail = new Promise<void>((r) => (release = r));
    await prev;
    try {
      if (this.next === null) this.next = await this.reader.getTransactionCount(this.address);
      const n = this.next;
      this.next = n + 1;
      this.outstanding.add(n);
      return n;
    } finally {
      release();
    }
  }

  /** Trả nonce lại nếu giao dịch chưa được gửi (used=false). */
  release(nonce: number, used: boolean): void {
    this.outstanding.delete(nonce);
    if (!used && this.next !== null && nonce === this.next - 1) {
      this.next = nonce;
    }
  }

  /** Đọc lại nonce từ chain (khi nghi ngờ trạng thái). */
  async resync(): Promise<number> {
    return this.init();
  }

  /** Có giao dịch chưa giải quyết -> KHÔNG được mở làn mới (§87 noPendingTx). */
  hasInFlight(): boolean {
    return this.outstanding.size > 0;
  }

  /** Lấy nonce kế tiếp KHÔNG mark used (dùng để peek). */
  async peekNext(): Promise<number> {
    if (this.next === null) {
      this.next = await this.reader.getTransactionCount(this.address);
    }
    return this.next;
  }

  /** Mark nonce đã dùng (success) hoặc trả lại (failure). */
  markUsed(nonce: number, success: boolean): void {
    if (success) {
      this.outstanding.delete(nonce);
    } else {
      this.release(nonce, false);
    }
  }
}
