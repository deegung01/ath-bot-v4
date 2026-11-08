/**
 * Feed giá OKX + Kraken (public endpoints, không key).
 * §100: validation — staleness 15s, deviation 100 bps.
 * Lịch sử: >= 400 nến đóng mỗi khung (5m, 15m, 1h).
 */
import type { Timeframe } from '../tiers/tier.js';

export const FEEDS = {
  okx: { base: 'https://www.okx.com', name: 'OKX' },
  kraken: { base: 'https://api.kraken.com', name: 'Kraken' }
} as const;

export type FeedName = keyof typeof FEEDS;

export interface Candle {
  readonly ts: number;        // ms, mở nến
  readonly open: number;
  readonly high: number;
  readonly low: number;
  readonly close: number;
  readonly volume: number;
}

export interface FeedTick {
  readonly price: number;      // mid
  readonly ts: number;
  readonly source: FeedName;
}

export interface FeedStatus {
  readonly ok: boolean;
  readonly lastTs: number;
  readonly stale: boolean;
  readonly source: FeedName;
}

/** Số NẾN **ĐÃ ĐÓNG** tối thiểu mỗi khung (§100 + §5148: ">= 400 closed bars per timeframe
 *  (EMA200 warm-up)"). Đây là ngưỡng để được PHÉP GIAO DỊCH, không phải ngưỡng tính chỉ báo. */
export const MIN_HISTORY_BARS = 400;

/** OKX trả tối đa 300 nến mỗi lần gọi (đo 2026-10-08: xin `limit=400` -> nhận đúng **300**). */
export const OKX_MAX_ROWS_PER_REQUEST = 300;

/** Độ dài một nến (ms) theo khung — dùng cho staleness, không suy diễn mặc định. */
export const TIMEFRAME_MS: Readonly<Record<Timeframe, number>> = {
  '5m': 5 * 60_000,
  '15m': 15 * 60_000,
  '1H': 60 * 60_000,
  '4H': 4 * 60 * 60_000,
  '1D': 24 * 60 * 60_000
};

/**
 * Nến OKX đã đóng chưa? Trường thứ 9 (index 8) là `confirm`: '1' = đã đóng, '0' = ĐANG CHẠY.
 * Đo 2026-10-08: dòng mới nhất của `/market/candles` luôn có `confirm='0'`
 * (nến 1H mới nhất mở cách đây 11,8 phút) — lấy nó vào chỉ báo là look-ahead/repaint.
 */
export function isClosedOkxRow(row: readonly unknown[]): boolean {
  return row[8] === '1';
}

/**
 * Parse dữ liệu OKX -> Candle[], CHỈ GIỮ NẾN ĐÃ ĐÓNG (spec §5148: "Closed candles only"),
 * trả về thứ tự cũ -> mới (OKX trả mới nhất trước).
 */
export function parseOkxCandles(data: readonly (readonly string[])[]): Candle[] {
  const out: Candle[] = [];
  for (const r of data) {
    if (!isClosedOkxRow(r)) continue;
    out.push({
      ts: parseInt(r[0] ?? '0'),
      open: parseFloat(r[1] ?? '0'),
      high: parseFloat(r[2] ?? '0'),
      low: parseFloat(r[3] ?? '0'),
      close: parseFloat(r[4] ?? '0'),
      volume: parseFloat(r[5] ?? '0')
    });
  }
  return out.reverse();
}

/**
 * Parse OHLC Kraken -> Candle[], LUÔN BỎ DÒNG CUỐI: tài liệu Kraken nói dòng cuối là nến đang chạy
 * (đo 2026-10-08: dòng cuối mở cách 11,8 phút, `count=17` so với 183/108 của nến đã đóng).
 */
export function parseKrakenRows(rows: readonly (readonly string[])[]): Candle[] {
  const closed = rows.slice(0, Math.max(0, rows.length - 1));
  return closed.map((r) => ({
    ts: Number(r[0]) * 1000,
    open: parseFloat(r[1] ?? '0'),
    high: parseFloat(r[2] ?? '0'),
    low: parseFloat(r[3] ?? '0'),
    close: parseFloat(r[4] ?? '0'),
    volume: parseFloat(r[6] ?? '0')
  }));
}

/** Kiểm tra độ lệch giữa 2 nguồn giá (bps). */
export function deviationBps(a: number, b: number): number {
  if (a <= 0 || b <= 0) return Number.NaN;
  return ((a - b) / b) * 10_000;
}

/** Kiểm tra 2 nguồn có đồng thuận không (≤ MAX_FEED_QUOTE_DEVIATION_BPS). */
export function feedsAgree(a: number, b: number, maxBps: number): boolean {
  if (!Number.isFinite(a) || !Number.isFinite(b)) return false;
  const dev = Math.abs(deviationBps(a, b));
  return dev <= maxBps;
}

interface OkxTickerResponse {
  code: string;
  msg?: string;
  data: Array<{ bidPx: string; askPx: string }>;
}

interface KrakenTickerResponse {
  error: string[];
  result: Record<string, { b: string[]; a: string[] }>;
}

interface OkxCandleResponse {
  code: string;
  msg?: string;
  data: string[][];
}

interface KrakenOhlcResponse {
  error: string[];
  result: Record<string, Array<[string, string, string, string, string, string, string]>>;
}

/** Nến đã đóng mới nhất đủ tươi không? (§100: quá 3 chu kỳ là cũ) */
export function isCandleFresh(c: Candle, tf: Timeframe, nowMs: number): boolean {
  const intervalMs = TIMEFRAME_MS[tf];
  return nowMs - c.ts <= intervalMs * 3; // <= 3 * interval
}

/** Lấy mid-price từ OKX (spot ETH-USDT). */
export async function fetchOkxMid(symbol = 'ETH-USDT'): Promise<FeedTick> {
  const url = `https://www.okx.com/api/v5/market/ticker?instId=${symbol}`;
  const res = await fetch(url, { headers: { accept: 'application/json' } });
  if (!res.ok) throw new Error(`OKX ${res.status}`);
  const data = (await res.json()) as OkxTickerResponse;
  if (data.code !== '0') throw new Error(`OKX error: ${data.msg}`);
  const t = data.data[0];
  if (!t) throw new Error('OKX: no ticker data');
  const bid = parseFloat(t.bidPx);
  const ask = parseFloat(t.askPx);
  return { price: (bid + ask) / 2, ts: Date.now(), source: 'okx' };
}

/** Lấy mid-price từ Kraken (spot ETH/USDT). */
export async function fetchKrakenMid(pair = 'ETHUSDT'): Promise<FeedTick> {
  const url = `https://api.kraken.com/0/public/Ticker?pair=${pair}`;
  const res = await fetch(url, { headers: { accept: 'application/json' } });
  if (!res.ok) throw new Error(`Kraken ${res.status}`);
  const data = (await res.json()) as KrakenTickerResponse;
  if (data.error.length > 0) throw new Error(`Kraken error: ${data.error.join(', ')}`);
  const keys = Object.keys(data.result);
  if (keys.length === 0) throw new Error('Kraken: no result key');
  const key = String(keys[0]);
  const t = data.result[key];
  if (!t) throw new Error('Kraken: no ticker data');
  const bid = parseFloat(t.b[0] ?? '0');
  const ask = parseFloat(t.a[0] ?? '0');
  return { price: (bid + ask) / 2, ts: Date.now(), source: 'kraken' };
}

/** Một trang nến OKX, đã lọc nến đang chạy, giữ thứ tự cũ -> mới. */
async function okxCandlePage(path: string): Promise<Candle[]> {
  const res = await fetch(`https://www.okx.com${path}`, { headers: { accept: 'application/json' } });
  if (!res.ok) throw new Error(`OKX candles ${res.status}`);
  const data = (await res.json()) as OkxCandleResponse;
  if (data.code !== '0') throw new Error(`OKX candles: ${data.msg}`);
  return parseOkxCandles(data.data);
}

/**
 * Lấy >= `bars` **NẾN ĐÃ ĐÓNG** từ OKX.
 *
 * Phải phân trang vì OKX giới hạn **300 dòng/lần gọi** (đo 2026-10-08: xin `limit=400` -> nhận 300,
 * cả `/market/candles` lẫn `/market/history-candles`). Trang đầu dùng `/market/candles`,
 * các trang sau dùng `/market/history-candles?after=<ts cũ nhất>` (trả dữ liệu CŨ HƠN mốc đó).
 * Nến đang chạy (`confirm='0'`) bị loại ở MỌI trang — spec §5148: "Closed candles only".
 */
export async function fetchOkxCandles(
  bar: '5m' | '15m' | '1H' | '4H' | '1D',
  bars = MIN_HISTORY_BARS
): Promise<Candle[]> {
  const want = Math.max(1, bars);
  let collected: Candle[] = [];
  let path = `/api/v5/market/candles?instId=ETH-USDT&bar=${bar}&limit=${Math.min(want + 1, OKX_MAX_ROWS_PER_REQUEST)}`;

  // Tối đa 4 trang: 300 x 4 = 1200 nến đóng, thừa cho mọi khung đang dùng.
  for (let page = 0; page < 4 && collected.length < want; page++) {
    const batch = await okxCandlePage(path);
    if (batch.length === 0) break;
    const oldest = batch[0]?.ts ?? 0;
    collected = [...batch, ...collected];
    // Bỏ trùng theo ts (an toàn nếu hai trang chồng nhau) rồi sắp cũ -> mới.
    const seen = new Set<number>();
    collected = collected.filter((c) => !seen.has(c.ts) && (seen.add(c.ts), true)).sort((a, b) => a.ts - b.ts);
    if (collected.length >= want || oldest <= 0) break;
    path = `/api/v5/market/history-candles?instId=ETH-USDT&bar=${bar}&limit=${Math.min(
      want - collected.length + 1,
      OKX_MAX_ROWS_PER_REQUEST
    )}&after=${oldest}`;
  }
  return collected.slice(-want);
}

/** Lấy nến từ Kraken (interval PHÚT: 5, 15, 60, 240 = 4H, 1440 = 1D). CHỈ trả nến ĐÃ ĐÓNG. */
export async function fetchKrakenCandles(
  interval: 5 | 15 | 60 | 240 | 1440,
  bars = MIN_HISTORY_BARS
): Promise<Candle[]> {
  const res = await fetch(`https://api.kraken.com/0/public/OHLC?pair=ETHUSDT&interval=${interval}`);
  if (!res.ok) throw new Error(`Kraken OHLC ${res.status}`);
  const data = (await res.json()) as KrakenOhlcResponse;
  if (data.error.length > 0) throw new Error(`Kraken OHLC: ${data.error.join(', ')}`);
  const keys = Object.keys(data.result);
  if (keys.length === 0) throw new Error('Kraken: no result key');
  const rows = data.result[String(keys[0])] ?? [];
  // Kraken trả tối đa 720 dòng, dòng cuối là nến đang chạy -> parseKrakenRows bỏ nó.
  return parseKrakenRows(rows).slice(-Math.max(1, bars));
}

/**
 * Khung thời gian -> tham số của từng sàn (đủ 5 khung). Trước đây chỉ OKX có đường lấy nến 4H/1D,
 * nên nến (đầu vào của regime) là ĐƠN NGUỒN trong khi giá mid có 2 nguồn (review P4 mục B6).
 */
export const OKX_BAR_BY_TF: Readonly<Record<Timeframe, '5m' | '15m' | '1H' | '4H' | '1D'>> = {
  '5m': '5m',
  '15m': '15m',
  '1H': '1H',
  '4H': '4H',
  '1D': '1D'
};

/** Khung -> interval PHÚT của Kraken (5 / 15 / 60 / 240 / 1440). */
export const KRAKEN_INTERVAL_BY_TF: Readonly<Record<Timeframe, 5 | 15 | 60 | 240 | 1440>> = {
  '5m': 5,
  '15m': 15,
  '1H': 60,
  '4H': 240,
  '1D': 1440
};

/** Giá mid đồng thuận từ 2 nguồn. */
export interface ConsensusMid {
  readonly price: number;
  readonly sources: FeedTick[];
  /**
   * `true` khi CHỈ MỘT nguồn trả lời được (nguồn kia chết). §114 (chất lượng dữ liệu) MẤT tác dụng nếu
   * tầng trên không nhìn thấy trạng thái này — trước đây hàm trả giá "bình thường" mà không nói gì
   * (review P4 mục B5). Cổng/regime phải tự quyết định có cho giao dịch tiếp hay không.
   */
  readonly degraded: boolean;
  readonly missing: readonly FeedName[];
}

/** Đối chiếu hai chuỗi nến ĐÃ ĐÓNG theo `ts` — hàm THUẦN, để test được không cần mạng. */
export interface CandleComparison {
  /** Số mốc thời gian có mặt ở CẢ HAI nguồn. */
  readonly compared: number;
  /** Số mốc chỉ có ở một nguồn (thiếu dữ liệu ở nguồn kia). */
  readonly unmatched: number;
  /** Độ lệch TUYỆT ĐỐI lớn nhất của giá ĐÓNG giữa 2 nguồn (bps); 0 nếu không so được mốc nào. */
  readonly maxDeviationBps: number;
}

export function candleSeriesDeviation(a: readonly Candle[], b: readonly Candle[]): CandleComparison {
  const byTs = new Map<number, number>();
  for (const c of b) byTs.set(c.ts, c.close);
  let compared = 0;
  let unmatched = 0;
  let maxBps = 0;
  const seen = new Set<number>();
  for (const c of a) {
    if (seen.has(c.ts)) continue;
    seen.add(c.ts);
    const other = byTs.get(c.ts);
    if (other === undefined) {
      unmatched += 1;
      continue;
    }
    compared += 1;
    const dev = Math.abs(deviationBps(c.close, other));
    if (Number.isFinite(dev) && dev > maxBps) maxBps = dev;
  }
  for (const ts of byTs.keys()) if (!seen.has(ts)) unmatched += 1;
  return { compared, unmatched, maxDeviationBps: maxBps };
}

export interface ConsensusCandles {
  readonly candles: Candle[];
  readonly sources: readonly FeedName[];
  /** `true` khi chỉ một nguồn trả nến — tầng trên phải coi đây là dữ liệu suy giảm (§114), không im lặng. */
  readonly degraded: boolean;
  /** Kết quả đối chiếu 2 nguồn (unmatched/maxDeviationBps); null khi chỉ có 1 nguồn. */
  readonly comparison: CandleComparison | null;
}

/**
 * Lấy nến ĐÃ ĐÓNG từ CẢ HAI sàn và ĐỐI CHIẾU nhau (§114 + review P4 mục B6).
 *
 * Vì sao cần: ATR/ADX/BB của regime trước đây chỉ đọc OKX. Một nguồn sai (hoặc sập giữa chừng) là toàn bộ
 * biên độ lưới đi theo — trong khi giá mid đã có 2 nguồn. Hàm này trả chuỗi của OKX làm CHUẨN kèm kết quả
 * đối chiếu để tầng gọi quyết định (không tự "sửa" giá: lệch quá lớn thì phải hỏi người, không đoán).
 *
 * Chỉ gọi mạng khi có mạng; test đối chiếu dùng `candleSeriesDeviation` (thuần).
 */
export async function fetchConsensusCandles(
  tf: Timeframe,
  bars = MIN_HISTORY_BARS,
  maxDeviationBps = 100
): Promise<ConsensusCandles> {
  const [okx, kraken] = await Promise.allSettled([
    fetchOkxCandles(OKX_BAR_BY_TF[tf], bars),
    fetchKrakenCandles(KRAKEN_INTERVAL_BY_TF[tf], bars)
  ]);
  const okxCandles = okx.status === 'fulfilled' ? okx.value : [];
  const krakenCandles = kraken.status === 'fulfilled' ? kraken.value : [];
  const sources: FeedName[] = [];
  if (okxCandles.length > 0) sources.push('okx');
  if (krakenCandles.length > 0) sources.push('kraken');
  if (okxCandles.length === 0 && krakenCandles.length === 0) {
    throw new Error(`Không sàn nào trả nến ${tf}`);
  }
  if (okxCandles.length === 0) {
    return { candles: krakenCandles, sources, degraded: true, comparison: null };
  }
  if (krakenCandles.length === 0) {
    return { candles: okxCandles, sources, degraded: true, comparison: null };
  }
  const comparison = candleSeriesDeviation(okxCandles.slice(-bars), krakenCandles.slice(-bars));
  return {
    candles: okxCandles,
    sources,
    degraded: comparison.maxDeviationBps > maxDeviationBps,
    comparison
  };
}

/**
 * Giá mid đồng thuận từ 2 nguồn; lệch quá lớn -> ném lỗi (không đoán).
 * Trả thêm `degraded`/`missing` để tầng trên biết mình đang chạy bằng một nguồn.
 */
export async function getConsensusMid(maxDeviationBps = 100): Promise<ConsensusMid> {
  const [okx, kraken] = await Promise.allSettled([fetchOkxMid(), fetchKrakenMid()]);
  const okxVal = okx.status === 'fulfilled' ? okx.value : null;
  const krakenVal = kraken.status === 'fulfilled' ? kraken.value : null;
  const sources: FeedTick[] = [];
  const missing: FeedName[] = [];
  if (okxVal) sources.push(okxVal);
  else missing.push('okx');
  if (krakenVal) sources.push(krakenVal);
  else missing.push('kraken');
  if (sources.length === 0) throw new Error('Cả 2 nguồn đều lỗi');
  const first = sources[0] as FeedTick;
  if (sources.length === 1) return { price: first.price, sources, degraded: true, missing };
  const a = first;
  const b = sources[1] as FeedTick;
  if (!feedsAgree(a.price, b.price, maxDeviationBps)) {
    const dev = Math.abs(deviationBps(a.price, b.price)).toFixed(1);
    throw new Error(`Feed lệch quá lớn: OKX=${a.price} vs Kraken=${b.price} (${dev} bps > ${maxDeviationBps})`);
  }
  return { price: (a.price + b.price) / 2, sources, degraded: false, missing: [] };
}
