/**
 * Đặc trưng cho tầng chiến lược (§28-39) — đầu vào THUẦN cho grid/regime/exit.
 * Xây trên `src/regime/engine.ts`: KHÔNG cài lại chỉ báo, chỉ gom + đổi đơn vị cho tầng trên.
 *
 * Hợp đồng an toàn (bài học C8/S3): `regime` và `dataSufficient` LUÔN lấy từ `classifyRegime` —
 * chỉ báo một mình không phải kết luận về thị trường. Thiếu dữ liệu (dataSufficient=false)
 * => tầng trên KHÔNG được giao dịch, dù các số ở đây trông thế nào.
 *
 * Thuần: không I/O, không đọc đồng hồ; cùng đầu vào => cùng đầu ra (điều kiện replay P4).
 */
import type { Candle } from '../feeds/feed.js';
import {
  atrSeries,
  bollinger,
  classifyRegime,
  diSeries,
  emaSlopeSeries,
  lastOf,
  rangeSeries,
  type Regime
} from '../regime/engine.js';

export interface Features {
  /** ATR14 / close × 100 — đơn vị PHẦN TRĂM (vd 1.507 nghĩa là 1.507%). */
  readonly atrPct: number;
  /** ATR14 theo đơn vị giá — dùng cho ngưỡng recenter (§30: displacement > k × ATR). */
  readonly atrAbs: number;
  /** ADX14 (§33). */
  readonly adx: number;
  readonly plusDI: number;
  readonly minusDI: number;
  /** (upper - lower) / middle × 100 của Bollinger 20/2. */
  readonly bbWidthPct: number;
  /** % thay đổi EMA50 giữa 2 nến liền kề gần nhất. */
  readonly ema50SlopePct: number;
  /** (max - min) / close × 100 trong 50 nến gần nhất. */
  readonly range50Pct: number;
  readonly lastClose: number;
  readonly bars: number;
  /** >= MIN_HISTORY_BARS (400) nến ĐÃ ĐÓNG — lấy từ classifyRegime (§100/§5148). */
  readonly dataSufficient: boolean;
  /** Kết luận của engine; khi dataSufficient=false chỉ là giá trị an toàn, KHÔNG phải kết luận. */
  readonly regime: Regime;
  /** Điểm số (§31-39) — nguồn duy nhất cho quyết định regime là engine, features chỉ chuyển tiếp. */
  readonly scores: {
    readonly trendStrength: number;
    readonly panicScore: number;
    readonly rangeScore: number;
  };
}

/**
 * Tính bộ đặc trưng từ nến ĐÃ ĐÓNG (§100/§5148 — "closed candles only").
 *
 * Chỉ báo vẫn được tính khi chưa đủ 200 nến (replay cần thấy dữ liệu dần về), NHƯNG
 * `regime`/`dataSufficient`/`scores` lấy nguyên từ `classifyRegime` — dưới ngưỡng đó engine
 * coi như "chưa biết gì cả" (regime='quiet' chỉ là giá trị an toàn để không vỡ kiểu dữ liệu).
 * Mọi phép chia đều có chốt `> 0`; mảng rỗng trả bộ số 0 an toàn, không bao giờ NaN.
 */
export function computeFeatures(candles: readonly Candle[]): Features {
  const close = candles.map((c) => c.close);
  const lastClose = lastOf(close);

  const atrAbs = lastOf(atrSeries(candles, 14));
  const di = diSeries(candles, 14);
  const bb = bollinger(close, 20, 2);
  const mid = lastOf(bb.middle);
  const slope = emaSlopeSeries(close, 50);

  // NGUỒN DUY NHẤT cho regime/dataSufficient/scores — không tự phân loại lại ở đây (§31-39, C8/S3).
  const m = classifyRegime(candles);

  return {
    atrPct: lastClose > 0 ? (atrAbs / lastClose) * 100 : 0,
    atrAbs,
    adx: lastOf(di.adx),
    plusDI: lastOf(di.plusDI),
    minusDI: lastOf(di.minusDI),
    bbWidthPct: mid > 0 ? ((lastOf(bb.upper) - lastOf(bb.lower)) / mid) * 100 : 0,
    ema50SlopePct: lastOf(slope),
    range50Pct: lastOf(rangeSeries(candles, 50)),
    lastClose,
    bars: candles.length,
    dataSufficient: m.dataSufficient,
    regime: m.regime,
    scores: m.scores
  };
}
