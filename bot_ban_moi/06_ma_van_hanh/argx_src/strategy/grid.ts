/**
 * Lưới ảo theo biến động — §28 (GRID MODEL) · §29 (GRID SPACING) · §30 (GRID RECENTERING).
 *
 * Lưới của dự án là VIRTUAL / STATEFUL / EVENT-DRIVEN — không phải tập lệnh limit nằm on-chain (§28).
 * File này chỉ là phần TÍNH TOÁN thuần: tâm lưới, biên độ, mức vào/ra, quyết định dựng lại tâm.
 * Không I/O, không đọc đồng hồ (mọi mốc thời gian truyền vào), cùng đầu vào => cùng đầu ra.
 *
 * Đơn vị: bps theo Part H (50 bps = 0,5%). "log-return" của biên độ = spacingBps / 1e4 (§29 "log-price levels").
 */
import type { Candle } from '../feeds/feed.js';
import type { Regime } from '../regime/engine.js';

/** Tham số lưới — đúng nhóm `# --- grid ---` của §169. Giá trị chỉ được đổi qua operator (§133). */
export interface GridConfig {
  readonly atrMult: number;                // GRID_ATR_MULT
  readonly minSpacingBps: number;          // MIN_SPACING_BPS
  readonly maxSpacingBps: number;          // MAX_SPACING_BPS
  readonly recenterAtrMult: number;        // RECENTER_ATR_MULT
  readonly minRecenterIntervalMin: number; // MIN_RECENTER_INTERVAL_MIN
}

/** Mặc định khởi điểm §169 — dùng khi tầng trên chưa truyền config động. */
export const GRID_DEFAULTS: GridConfig = {
  atrMult: 0.8,
  minSpacingBps: 110, // quyết định chủ dự án 2026-10-28 (§169 gốc 40 — xem build/p9/notes_spacing110.md)
  maxSpacingBps: 400,
  recenterAtrMult: 2.5,
  minRecenterIntervalMin: 60
};

/** Cửa sổ lấy tâm: trung vị 96 nến 15m đã đóng (Part C — "Grid (15m)"). */
export const GRID_CENTER_WINDOW = 96;

function clamp(v: number, lo: number, hi: number): number {
  return Math.min(hi, Math.max(lo, v));
}

/** Giá dùng được: hữu hạn và > 0 (dữ liệu hỏng không được kéo lệch tâm/mức). */
function usablePrice(v: number): boolean {
  return Number.isFinite(v) && v > 0;
}

/**
 * Tâm lưới = TRUNG VỊ giá đóng của `window` nến gần nhất (Part C).
 * - Chưa đủ `window` nến thì dùng toàn bộ số đang có (khởi động không kẹt vì thiếu nến).
 * - Trả 0 khi không có nến hợp lệ — đây là "center invalid" của §30, tầng trên PHẢI từ chối dựng lưới.
 */
export function gridCenter(candles: readonly Candle[], window = GRID_CENTER_WINDOW): number {
  const w = Number.isFinite(window) && window > 0 ? Math.floor(window) : candles.length;
  const closes = candles
    .slice(Math.max(0, candles.length - w))
    .map((c) => c.close)
    .filter(usablePrice);
  if (closes.length === 0) return 0;
  closes.sort((a, b) => a - b);
  const mid = Math.floor(closes.length / 2);
  if (closes.length % 2 === 1) return closes[mid] ?? 0;
  return ((closes[mid - 1] ?? 0) + (closes[mid] ?? 0)) / 2;
}

/**
 * Biên độ lưới theo §29 + công thức chốt (Part C — "Grid (15m)"):
 *
 *   spacingBps = clamp( GRID_ATR_MULT × atrPct × 1e4, MIN_SPACING_BPS, MAX_SPACING_BPS )
 *
 * `atrPct` truyền vào là SỐ PHẦN TRĂM (1.507 nghĩa là 1.507%) — tức "ATR%" trong công thức spec
 * là PHÂN SỐ atr/close. Kiểm chứng bằng chính ví dụ của spec:
 *   1.507% → (1.507/100) × 0.8 × 1e4 ≈ 120.6 bps   ("median 1.507% → spacing 121 bps")
 *   0.158% → 12.6 bps → kẹp SÀN 40 bps             ("ATR% 0.158% → spacing 40 bps")
 * Biên độ BÁM biến động: ATR tăng gấp đôi (trong vùng chưa kẹp) => biên độ gấp đôi;
 * KHÔNG có "lưới 1% cố định cho mọi điều kiện" (§29).
 *
 * Không đọc được biến động (0/âm/NaN) => trả SÀN (nhất quán, không NaN). Quyền giao dịch
 * KHÔNG nằm ở đây — tầng trên chặn bằng `dataSufficient` (§100), không bằng biên độ.
 */
export function spacingBps(atrPct: number, cfg: GridConfig = GRID_DEFAULTS): number {
  if (!Number.isFinite(atrPct) || atrPct <= 0) return cfg.minSpacingBps;
  const raw = (atrPct / 100) * cfg.atrMult * 10_000;
  return clamp(raw, cfg.minSpacingBps, cfg.maxSpacingBps);
}

/**
 * Mức MUA = tâm × exp(-spacing) — §29 "use log-price levels", chốt tại Part C:
 * `buyLevel = center x exp(-spacing)` với spacing là log-return.
 * Đầu vào không hợp lệ => 0 — 0 KHÔNG phải mức giá dùng được (tầng trên phải từ chối); không bao giờ NaN.
 */
export function buyLevel(center: number, spacing: number): number {
  if (!usablePrice(center) || !Number.isFinite(spacing)) return 0;
  return center * Math.exp(-spacing / 10_000);
}

/**
 * Giá đích cho TARGET_EXIT = giá khớp THẬT × exp(targetSpacingBps/1e4) (Part C).
 * Dùng giá khớp thật chứ không dùng tâm: trượt giá lúc vào lệnh không được ăn vào mục tiêu.
 * Đầu vào không hợp lệ => 0 (cùng quy ước với `buyLevel`), không bao giờ NaN.
 */
export function targetPrice(entryExecPrice: number, targetSpacing: number): number {
  if (!usablePrice(entryExecPrice) || !Number.isFinite(targetSpacing)) return 0;
  return entryExecPrice * Math.exp(targetSpacing / 10_000);
}

/** Kế hoạch lưới tĩnh — đủ để tầng trên sinh TradeIntent ENTRY (§45/§46). */
export interface GridPlan {
  readonly center: number;
  readonly spacingBps: number;
  readonly buyLevel: number;
  readonly bars: number;
}

/**
 * Dựng kế hoạch lưới từ nến + ATR% (§28-29). Thuần, tất định.
 * Trả `null` khi tâm không hợp lệ — nghĩa là "KHÔNG được phép dựng lưới" (§108: tầng trên phải
 * từ chối kèm mã lý do); null KHÔNG có nghĩa "lưới biên độ 0".
 */
export function planGrid(
  candles: readonly Candle[],
  atrPct: number,
  cfg: GridConfig = GRID_DEFAULTS,
  window = GRID_CENTER_WINDOW
): GridPlan | null {
  const center = gridCenter(candles, window);
  if (!usablePrice(center)) return null;
  const sp = spacingBps(atrPct, cfg);
  return { center, spacingBps: sp, buyLevel: buyLevel(center, sp), bars: candles.length };
}

/** Nhóm regime — "đổi chất" của §30 là đổi NHÓM, không phải đổi nhãn. */
export type RegimeClass = 'trend' | 'range' | 'volatile';

/** Xếp regime vào nhóm: xu hướng / đi ngang / biến động. */
export function regimeClass(r: Regime): RegimeClass {
  if (r === 'trend_up' || r === 'trend_down') return 'trend';
  if (r === 'volatile') return 'volatile';
  return 'range'; // sideways | quiet
}

/**
 * §30 "regime changed materially": chỉ tính khi ĐỔI NHÓM (vd sideways -> trend_up).
 * Đổi nhãn trong cùng nhóm (sideways <-> quiet) không đáng dựng lại tâm — nếu tính,
 * mỗi lần regime lật nhãn vì nhiễu sẽ lật cả lưới, đúng thứ §30 cấm ("never recenter on every tick").
 */
export function regimeChangedMaterially(prev: Regime, next: Regime): boolean {
  if (prev === next) return false;
  return regimeClass(prev) !== regimeClass(next);
}

/** Trạng thái + đầu vào của một lần xét recenter. */
export interface RecenterContext {
  readonly center: number;          // tâm hiện tại của lưới
  readonly price: number;           // giá hiện tại (mid)
  readonly atrAbs: number;          // ATR14 theo đơn vị giá (Features.atrAbs)
  readonly regime: Regime;          // regime hiện tại
  readonly prevRegime: Regime;      // regime lúc dựng tâm
  readonly lastRecenterMs: number;  // mốc dựng lại tâm gần nhất (0 = chưa từng dựng)
  readonly nowMs: number;           // mốc hiện tại — truyền vào, KHÔNG đọc đồng hồ
}

/** Mã lý do (§108: mọi nhánh đều có mã, không nhánh im lặng). */
export type RecenterReason =
  | 'CENTER_INVALID'
  | 'REGIME_CHANGED'
  | 'DISPLACEMENT_EXCEEDS_ATR'
  | 'RECENTER_COOLDOWN'
  | 'DISPLACEMENT_WITHIN_THRESHOLD';

export interface RecenterDecision {
  readonly recenter: boolean;
  readonly reason: RecenterReason;
}

/**
 * §30 — CHỈ dựng lại tâm khi: tâm không hợp lệ, regime đổi chất, hoặc |price - center| >
 * RECENTER_ATR_MULT × ATR14. Kể cả khi đủ điều kiện, vẫn chặn bởi minimumRecenterInterval
 * ("at most once per MIN_RECENTER_INTERVAL_MIN" — never recenter on every tick).
 *
 * Thứ tự ưu tiên khi nhiều điều kiện cùng đúng: CENTER_INVALID > REGIME_CHANGED > DISPLACEMENT —
 * tâm hỏng là nặng nhất (không tính được gì), rồi tới đổi chất, cuối cùng là lệch giá.
 * ATR không đọc được (0/NaN) => nhánh displacement KHÔNG kích hoạt: ngưỡng 0 sẽ biến mọi dao
 * động thành "vượt ngưỡng" và lật lưới liên tục; thiếu ATR thì để hai nhánh kia quyết định.
 */
export function decideRecenter(ctx: RecenterContext, cfg: GridConfig = GRID_DEFAULTS): RecenterDecision {
  let trigger: RecenterReason | null = null;
  if (!usablePrice(ctx.center)) {
    trigger = 'CENTER_INVALID';
  } else if (regimeChangedMaterially(ctx.prevRegime, ctx.regime)) {
    trigger = 'REGIME_CHANGED';
  } else if (
    Number.isFinite(ctx.price) &&
    Number.isFinite(ctx.atrAbs) &&
    ctx.atrAbs > 0 &&
    Math.abs(ctx.price - ctx.center) > cfg.recenterAtrMult * ctx.atrAbs
  ) {
    trigger = 'DISPLACEMENT_EXCEEDS_ATR';
  }
  if (trigger === null) return { recenter: false, reason: 'DISPLACEMENT_WITHIN_THRESHOLD' };

  const intervalMs = cfg.minRecenterIntervalMin * 60_000;
  const elapsed = ctx.nowMs - ctx.lastRecenterMs;
  if (Number.isFinite(elapsed) && elapsed >= intervalMs) return { recenter: true, reason: trigger };
  return { recenter: false, reason: 'RECENTER_COOLDOWN' };
}
