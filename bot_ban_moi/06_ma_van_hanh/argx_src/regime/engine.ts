/**
 * Chỉ báo chế độ thị trường (Regime) — §32-39, Part C.
 * Tính từ nến đóng: ADX, +DI, -DI, ATR, Bollinger width, độ dốc EMA50, biên độ 50 nến.
 * Kết quả: trend_up | trend_down | sideways | volatile | quiet.
 *
 * Lưu ý kỹ thuật: mọi truy cập mảng đều có fallback `?? 0` vì tsconfig bật
 * noUncheckedIndexedAccess — chỉ báo thiếu dữ liệu phải trả 0, KHÔNG được ném lỗi
 * (nến thiếu là chuyện thường khi feed vừa khởi động).
 */
import { MIN_HISTORY_BARS, type Candle } from '../feeds/feed.js';

export type Regime = 'trend_up' | 'trend_down' | 'sideways' | 'volatile' | 'quiet';

export interface RegimeMetrics {
  readonly adx: number;
  readonly plusDI: number;
  readonly minusDI: number;
  readonly atrPct: number;       // ATR / close * 100
  readonly bbWidth: number;      // (upper - lower) / middle * 100
  readonly ema50Slope: number;   // % thay đổi EMA50 giữa 2 nến
  readonly range50: number;      // (max - min) / close * 100 trong 50 nến
  readonly regime: Regime;
  /**
   * Đã đủ dữ liệu để KẾT LUẬN chưa (>= `MIN_HISTORY_BARS` = 400 NẾN ĐÃ ĐÓNG, §100/§5148).
   * `false` => KHÔNG được giao dịch. Khi đó `regime` chỉ là giá trị an toàn để không vỡ kiểu dữ liệu,
   * KHÔNG phải một kết luận về thị trường (bài học: mặc định 'quiet' từng bị hiểu thành "yên ắng").
   */
  readonly dataSufficient: boolean;
  readonly scores: {
    readonly trendStrength: number;
    readonly panicScore: number;
    readonly rangeScore: number;
  };
}

/** Số cuối cùng của mảng, hoặc 0 nếu rỗng. */
export function lastOf(arr: readonly number[]): number {
  if (arr.length === 0) return 0;
  return arr[arr.length - 1] ?? 0;
}

export function sma(values: readonly number[], period: number): number[] {
  const out: number[] = [];
  for (let i = period - 1; i < values.length; i++) {
    let sum = 0;
    for (let k = i - period + 1; k <= i; k++) sum += values[k] ?? 0;
    out.push(sum / period);
  }
  return out;
}

export function ema(values: readonly number[], period: number): number[] {
  if (values.length < period || period <= 0) return [];
  const alpha = 2 / (period + 1);
  let cur = 0;
  for (let i = 0; i < period; i++) cur += values[i] ?? 0;
  cur /= period;
  const out: number[] = [cur];
  for (let i = period; i < values.length; i++) {
    cur = alpha * (values[i] ?? 0) + (1 - alpha) * cur;
    out.push(cur);
  }
  return out;
}

/** Làm mượt Wilder (dùng cho ATR/DI/ADX). */
export function wilder(values: readonly number[], period: number): number[] {
  if (values.length < period || period <= 0) return [];
  let sum = 0;
  for (let i = 0; i < period; i++) sum += values[i] ?? 0;
  let avg = sum / period;
  const out: number[] = [avg];
  for (let i = period; i < values.length; i++) {
    avg = (avg * (period - 1) + (values[i] ?? 0)) / period;
    out.push(avg);
  }
  return out;
}

export function trueRange(candles: readonly Candle[]): number[] {
  const out: number[] = [];
  for (let i = 1; i < candles.length; i++) {
    const c = candles[i];
    const prev = candles[i - 1];
    if (!c || !prev) continue;
    const hl = c.high - c.low;
    const hc = Math.abs(c.high - prev.close);
    const lc = Math.abs(c.low - prev.close);
    out.push(Math.max(hl, hc, lc));
  }
  return out;
}

export function atrSeries(candles: readonly Candle[], period = 14): number[] {
  return wilder(trueRange(candles), period);
}

export interface DiSeries {
  readonly adx: number[];
  readonly plusDI: number[];
  readonly minusDI: number[];
}

export function diSeries(candles: readonly Candle[], period = 14): DiSeries {
  const plusDM: number[] = [];
  const minusDM: number[] = [];
  for (let i = 1; i < candles.length; i++) {
    const c = candles[i];
    const prev = candles[i - 1];
    if (!c || !prev) continue;
    const up = c.high - prev.high;
    const down = prev.low - c.low;
    plusDM.push(up > down && up > 0 ? up : 0);
    minusDM.push(down > up && down > 0 ? down : 0);
  }
  const tr = wilder(trueRange(candles), period);
  const pS = wilder(plusDM, period);
  const mS = wilder(minusDM, period);
  const plusDI: number[] = [];
  const minusDI: number[] = [];
  for (let i = 0; i < pS.length; i++) {
    const denom = tr[i] ?? 0;
    plusDI.push(denom > 0 ? ((pS[i] ?? 0) / denom) * 100 : 0);
    minusDI.push(denom > 0 ? ((mS[i] ?? 0) / denom) * 100 : 0);
  }
  const dx: number[] = [];
  for (let i = 0; i < plusDI.length; i++) {
    const p = plusDI[i] ?? 0;
    const m = minusDI[i] ?? 0;
    const denom = p + m;
    dx.push(denom > 0 ? (Math.abs(p - m) / denom) * 100 : 0);
  }
  return { adx: wilder(dx, period), plusDI, minusDI };
}

export interface BollingerSeries {
  readonly upper: number[];
  readonly middle: number[];
  readonly lower: number[];
}

export function bollinger(values: readonly number[], period = 20, mult = 2): BollingerSeries {
  const middle = sma(values, period);
  const upper: number[] = [];
  const lower: number[] = [];
  for (let i = 0; i < middle.length; i++) {
    const end = i + period - 1;
    const mean = middle[i] ?? 0;
    let variance = 0;
    for (let k = end - period + 1; k <= end; k++) {
      const v = values[k] ?? 0;
      variance += (v - mean) ** 2;
    }
    const std = Math.sqrt(variance / period);
    upper.push(mean + mult * std);
    lower.push(mean - mult * std);
  }
  return { upper, middle, lower };
}

/** Biên độ (max-min)/close * 100 trên cửa sổ `window` nến, trả về chuỗi theo thời gian. */
export function rangeSeries(candles: readonly Candle[], window = 50): number[] {
  const out: number[] = [];
  for (let i = window - 1; i < candles.length; i++) {
    let hi = -Infinity;
    let lo = Infinity;
    for (let k = i - window + 1; k <= i; k++) {
      const c = candles[k];
      if (!c) continue;
      if (c.high > hi) hi = c.high;
      if (c.low < lo) lo = c.low;
    }
    const close = candles[i]?.close ?? 0;
    out.push(close > 0 && Number.isFinite(hi) && Number.isFinite(lo) ? ((hi - lo) / close) * 100 : 0);
  }
  return out;
}

export function emaSlopeSeries(values: readonly number[], period = 50): number[] {
  const line = ema(values, period);
  const out: number[] = [];
  for (let i = 1; i < line.length; i++) {
    const prev = line[i - 1] ?? 0;
    const cur = line[i] ?? 0;
    out.push(prev > 0 ? ((cur - prev) / prev) * 100 : 0);
  }
  return out;
}

const MIN_BARS = 200;

/**
 * Phân loại regime từ dữ liệu nến đóng (cần >= 200 nến; dưới ngưỡng trả 'quiet' an toàn).
 * Thứ tự phân loại QUAN TRỌNG (§31): xét TREND trước VOLATILE — xu hướng mạnh luôn có BB rộng,
 * nếu xét volatile trước thì mọi xu hướng thật đều bị nuốt.
 */
export function classifyRegime(candles: readonly Candle[]): RegimeMetrics {
  const empty: RegimeMetrics = {
    adx: 0, plusDI: 0, minusDI: 0, atrPct: 0, bbWidth: 0, ema50Slope: 0, range50: 0,
    regime: 'quiet', scores: { trendStrength: 0, panicScore: 0, rangeScore: 0 },
    dataSufficient: false
  };
  if (candles.length < MIN_BARS) return empty;

  const close = candles.map((c) => c.close);
  const closeLast = lastOf(close);
  if (closeLast <= 0) return empty;

  const di = diSeries(candles, 14);
  const atr = atrSeries(candles, 14);
  const bb = bollinger(close, 20, 2);
  const slope = emaSlopeSeries(close, 50);
  const range50v = rangeSeries(candles, 50);

  const adxVal = lastOf(di.adx);
  const plusDIv = lastOf(di.plusDI);
  const minusDIv = lastOf(di.minusDI);
  const atrPct = (lastOf(atr) / closeLast) * 100;
  const mid = lastOf(bb.middle);
  const bbWidth = mid > 0 ? ((lastOf(bb.upper) - lastOf(bb.lower)) / mid) * 100 : 0;
  const slopeVal = lastOf(slope);
  const range50Val = lastOf(range50v);

  const trendStrength = Math.max(adxVal, Math.abs(plusDIv - minusDIv));
  const panicScore = Math.max(0, atrPct * 10 - bbWidth);
  const rangeScore = Math.max(0, 100 - Math.max(trendStrength, panicScore));

  let regime: Regime;
  if (trendStrength >= 70 && plusDIv > minusDIv) regime = 'trend_up';
  else if (trendStrength >= 70 && minusDIv > plusDIv) regime = 'trend_down';
  else if (atrPct > 4 && bbWidth > 4) regime = 'volatile';
  else if (range50Val < 2) regime = 'quiet';
  else regime = 'sideways';

  return {
    adx: adxVal,
    plusDI: plusDIv,
    minusDI: minusDIv,
    atrPct,
    bbWidth,
    ema50Slope: slopeVal,
    range50: range50Val,
    regime,
    // §100/§5148: cần >= MIN_HISTORY_BARS (400) NẾN ĐÃ ĐÓNG mới được coi là "đủ dữ liệu để giao dịch".
    // (>= MIN_BARS = 200 thì đã TÍNH được chỉ báo, nhưng chưa đủ sâu theo spec.)
    dataSufficient: candles.length >= MIN_HISTORY_BARS,
    scores: {
      trendStrength: Math.round(trendStrength),
      panicScore: Math.round(panicScore),
      rangeScore: Math.round(rangeScore)
    }
  };
}

/**
 * Map regime -> chiến lược (Part C, §32-39). trend_down -> 'none' vì spot long-only.
 *
 * `dataSufficient` là tham số BẮT BUỘC (không có mặc định) để không thể map regime sang chiến lược
 * mà quên kiểm tra dữ liệu đã đủ chưa. Thiếu dữ liệu => 'none': KHÔNG giao dịch.
 * Đây là bài học từ lỗi "dưới 200 nến trả 'quiet'" — 'quiet' từng bị đọc thành "thị trường yên ắng"
 * trong khi sự thật là "chưa biết gì cả".
 */
export function regimeToStrategy(regime: Regime, dataSufficient: boolean): string {
  if (!dataSufficient) return 'none';
  switch (regime) {
    case 'trend_up': return 'ema_cross';
    case 'sideways': return 'adaptive_grid';
    case 'volatile': return 'rsi_revert';
    case 'quiet': return 'sma_cross';
    case 'trend_down': return 'none';
  }
}

/** Cổng vào lệnh theo regime: phải ĐỦ DỮ LIỆU và không phải xu hướng giảm (long-only, D2). */
export function regimeAllowsEntry(m: RegimeMetrics): boolean {
  return m.dataSufficient && m.regime !== 'trend_down';
}
