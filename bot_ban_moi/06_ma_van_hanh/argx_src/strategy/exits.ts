/**
 * Máy trạng thái vị thế + quyết định THOÁT — Part D (§85-86, §99), mã lý do §108.
 *
 * THUẦN: `nowMs` truyền vào; không đọc đồng hồ, không I/O, không DB. Vòng lặp chuẩn của engine:
 *   state = markPrice(state, price);        // §99: đỉnh chỉ tăng — phải lưu giữa các tick
 *   d     = decideExit(state, ctx, cfg);    // { intent, reason } — KHÔNG sửa state
 *   state = onFill(state, fill);            // BUY khớp: FLAT->LONG; exit khớp: LONG->FLAT (reset)
 *
 * Tầng này CỐ Ý không tự áp cổng chi phí/kinh tế (gas trần, impact, lệch feed, economics):
 * các cổng đó nằm ở `src/engine/gates.ts` theo ma trận Part D — TARGET_EXIT còn phải qua
 * `economicsValid` (quote tươi + expectedNetPnlBps >= MIN_NET_PROFIT_BPS); TRAIL/PROTECTIVE
 * được miễn để vị thế đang lỗ luôn thoát được. Ở đây chỉ luật giá/đỉnh/thời gian/regime.
 * Việc xác nhận quote tươi + mô phỏng cũng thuộc tầng cổng, không lặp lại ở đây.
 *
 * Thứ tự xét khi LONG (Part D: "risk-REDUCING exits must never be blocked"; §I.8 "PROTECTIVE
 * exits first"): PROTECTIVE (stop ATR -> time stop -> regime xấu) TRƯỚC, rồi mới tới chế độ:
 *   - regime BULL (`trend_up`): §99 — trailing THAY THẾ target; trail chỉ bật sau khi lãi đỉnh
 *     >= requiredTargetBps, thoát khi giá <= trailPrice;
 *   - còn lại: chốt lời khi giá >= targetPrice = entry x exp(max(plannedSpacingBps, requiredTargetBps)).
 * Mọi nhánh trả mã SCREAMING_SNAKE; không có nhánh im lặng.
 *
 * Đơn vị: `atrPct1h` tính bằng PHẦN TRĂM như `RegimeMetrics.atrPct` (= ATR14(1h)/close x 100);
 * công thức Part D viết atrPct dạng phân số nên trong đây chia 100 trước khi áp.
 * ATR14(1h) quy ra USD (cho trail) theo giá hiện tại — mốc gần nhất với close 1h.
 */
import type { Regime } from '../regime/engine.js';

export type ExitIntent = 'TARGET_EXIT' | 'TRAIL_EXIT' | 'PROTECTIVE_EXIT';

/** Mã lý do (§108) — mọi quyết định đều có mã, kể cả khi KHÔNG thoát. */
export type ExitReasonCode =
  | 'NO_POSITION'
  | 'DATA_INVALID'
  | 'WAIT_EXIT'
  | 'STOP_ATR'
  | 'TIME_STOP'
  | 'REGIME_EXIT'
  | 'TRAIL_GIVEBACK'
  | 'TARGET_HIT';

/** Trạng thái vị thế MICRO (Part D: đúng một vị thế). §85: FLAT<->CLOSED, LONG<->ENTERED/WAIT_EXIT. */
export interface PositionState {
  readonly position: 'FLAT' | 'LONG';
  readonly entryPrice: number;
  readonly entryAtMs: number;
  /** Đỉnh giá kể từ khi vào lệnh (§99) — chỉ tăng; xem `markPrice`. */
  readonly peakPrice: number;
}

/** FLAT không mang dữ liệu cũ: mọi trường = 0. */
export const FLAT_STATE: PositionState = { position: 'FLAT', entryPrice: 0, entryAtMs: 0, peakPrice: 0 };

export interface ExitDecision {
  readonly intent: ExitIntent | null;
  readonly reason: ExitReasonCode;
}

/** Đầu vào thị trường/engine cho một lần quyết định. */
export interface ExitCtx {
  readonly nowMs: number;
  /** Giá hiện tại (feed mid, tươi). */
  readonly price: number;
  /** ATR14(1h)/close x 100 (%) — đúng đơn vị `RegimeMetrics.atrPct`. */
  readonly atrPct1h: number;
  readonly regime: Regime;
  /** Số nến ĐÃ ĐÓNG liên tiếp trong regime xấu (Part D: debounce 1 nến; 0 = chưa xác nhận). */
  readonly adverseRegimeBars: number;
  /** Biên độ lưới lúc vào lệnh — `plannedSpacingBps` (§45, Part C). */
  readonly plannedSpacingBps: number;
  /** §61 — engine tính từ chi phí thực; strategy chỉ tiêu thụ (§45), KHÔNG tự tính. */
  readonly requiredTargetBps: number;
}

/** Tham số cấu hình thoát — tên theo §169 (STOP_ATR_MULT, STOP_MIN_BPS, ...). */
export interface ExitConfig {
  readonly stopAtrMult: number;
  readonly stopMinBps: number;
  readonly stopMaxBps: number;
  readonly maxHoldHours: number;
  readonly trailAtrMult: number;
}

/** Sự kiện khớp lệnh để chuyển trạng thái. */
export interface FillEvent {
  readonly kind: 'BUY' | 'EXIT';
  /** Giá khớp THỰC TẾ (exec price) — entry ghi theo giá này, không theo giá tín hiệu. */
  readonly price: number;
  readonly atMs: number;
}

const MS_PER_HOUR = 3_600_000;
const BPS = 10_000;
const REGIMES: readonly Regime[] = ['trend_up', 'trend_down', 'sideways', 'volatile', 'quiet'];

const clamp = (v: number, lo: number, hi: number): number => Math.min(Math.max(v, lo), hi);

/**
 * Chế độ TRAIL: BULL_TREND (§35: "exit mode -> TRAIL_EXIT") — trong P3 regime, `trend_up` là ánh xạ.
 * BREAKOUT_UP (§37) cũng đi TRAIL; P3 chưa tách được breakout nên tầng trên truyền `trend_up`.
 */
export function isTrailMode(regime: Regime): boolean {
  return regime === 'trend_up';
}

/**
 * Regime xấu buộc thoát bảo vệ (§36 BEAR_TREND; §38/§39 BREAKOUT_DOWN/PANIC — debounce ở ctx).
 * `volatile` KHÔNG tính: P3 vẫn cho vào lệnh ở volatile (`regimeAllowsEntry`), tức không phải PANIC.
 */
export function isAdverseExitRegime(regime: Regime): boolean {
  return regime === 'trend_down';
}

/** stopPrice (Part D): entry x (1 - clamp(STOP_ATR_MULT x atrPct(1h) x 1e4, STOP_MIN_BPS, STOP_MAX_BPS) / 1e4). */
export function computeStopPrice(entryPrice: number, atrPct1h: number, cfg: ExitConfig): number {
  const rawBps = cfg.stopAtrMult * (atrPct1h / 100) * BPS;
  const bps = clamp(rawBps, cfg.stopMinBps, cfg.stopMaxBps);
  return entryPrice * (1 - bps / BPS);
}

/** trailPrice (§99): đỉnh - TRAIL_ATR_MULT x ATR14(1h); ATR(1h) quy ra USD theo giá hiện tại. */
export function computeTrailPrice(peakPrice: number, atrPct1h: number, price: number, cfg: ExitConfig): number {
  return peakPrice - cfg.trailAtrMult * (atrPct1h / 100) * price;
}

/** targetPrice (Part C): entry x exp(targetSpacingBps/1e4), targetSpacingBps = max(plannedSpacingBps, requiredTargetBps) (§45/§61). */
export function computeTargetPrice(entryPrice: number, targetSpacingBps: number): number {
  return entryPrice * Math.exp(targetSpacingBps / BPS);
}

/**
 * Cập nhật đỉnh (§99): chỉ tăng, chỉ khi LONG, bỏ qua giá không dùng được.
 * Gọi trước `decideExit` mỗi tick để đỉnh sống qua các lần gọi.
 */
export function markPrice(state: PositionState, price: number): PositionState {
  if (state.position !== 'LONG') return state;
  if (!Number.isFinite(price) || price <= 0) return state;
  if (price <= state.peakPrice) return state;
  return { ...state, peakPrice: price };
}

/**
 * Chuyển trạng thái khi lệnh khớp:
 *  - BUY khớp: FLAT -> LONG, ghi entryPrice/entryAtMs/peakPrice theo giá khớp;
 *    nếu đang LONG thì BỎ QUA (một vị thế duy nhất — §87, không ghi đè entry/stop/target đã đặt).
 *  - Exit khớp: LONG -> FLAT, reset sạch mọi trường (kể cả khi đang FLAT — idempotent).
 * Giá BUY không hợp lệ (NaN/<=0) -> giữ nguyên, không mở vị thế bằng dữ liệu rác.
 */
export function onFill(state: PositionState, fill: FillEvent): PositionState {
  if (fill.kind === 'BUY') {
    if (state.position === 'LONG') return state;
    if (!Number.isFinite(fill.price) || fill.price <= 0) return state;
    if (!Number.isFinite(fill.atMs) || fill.atMs < 0) return state;
    return { position: 'LONG', entryPrice: fill.price, entryAtMs: fill.atMs, peakPrice: fill.price };
  }
  return FLAT_STATE;
}

/** Kiểm tra toàn bộ số liệu đầu vào dùng được chưa (§100 tinh thần: dữ liệu hỏng -> không quyết định). */
function inputsValid(state: PositionState, ctx: ExitCtx, cfg: ExitConfig): boolean {
  if (!Number.isFinite(state.entryPrice) || state.entryPrice <= 0) return false;
  if (!Number.isFinite(state.entryAtMs) || state.entryAtMs < 0) return false;
  // Đỉnh không bao giờ thấp hơn entry nếu state còn nguyên vẹn; lệch = state rác (DB hỏng).
  if (!Number.isFinite(state.peakPrice) || state.peakPrice < state.entryPrice) return false;
  if (!Number.isFinite(ctx.nowMs) || ctx.nowMs < state.entryAtMs) return false;
  if (!Number.isFinite(ctx.price) || ctx.price <= 0) return false;
  if (!Number.isFinite(ctx.atrPct1h) || ctx.atrPct1h < 0) return false;
  if (!REGIMES.includes(ctx.regime)) return false;
  if (!Number.isFinite(ctx.adverseRegimeBars) || ctx.adverseRegimeBars < 0) return false;
  if (!Number.isFinite(ctx.plannedSpacingBps) || ctx.plannedSpacingBps < 0) return false;
  if (!Number.isFinite(ctx.requiredTargetBps) || ctx.requiredTargetBps < 0) return false;
  if (!Number.isFinite(cfg.stopAtrMult) || cfg.stopAtrMult < 0) return false;
  if (!Number.isFinite(cfg.stopMinBps) || !Number.isFinite(cfg.stopMaxBps)) return false;
  if (cfg.stopMinBps < 0 || cfg.stopMaxBps < cfg.stopMinBps) return false;
  if (!Number.isFinite(cfg.maxHoldHours) || cfg.maxHoldHours < 0) return false;
  if (!Number.isFinite(cfg.trailAtrMult) || cfg.trailAtrMult < 0) return false;
  return true;
}

/**
 * Quyết định thoát cho một tick. Không sửa `state`/`ctx`/`cfg`; `nowMs` do caller truyền.
 * FLAT -> NO_POSITION (không bao giờ có exit). Dữ liệu không dùng được -> DATA_INVALID (không quyết định).
 * Đỉnh dùng để tính trail là `max(state.peakPrice, ctx.price)` (giá hiện tại cũng là ứng viên đỉnh);
 * muốn đỉnh bền vững giữa các tick thì gọi `markPrice` — decideExit không tự sửa state.
 */
export function decideExit(state: PositionState, ctx: ExitCtx, cfg: ExitConfig): ExitDecision {
  if (state.position !== 'LONG') {
    return state.position === 'FLAT'
      ? { intent: null, reason: 'NO_POSITION' }
      : { intent: null, reason: 'DATA_INVALID' };
  }
  if (!inputsValid(state, ctx, cfg)) return { intent: null, reason: 'DATA_INVALID' };

  // 1) PROTECTIVE — giảm rủi ro trước tiên (Part D; §I.8 "PROTECTIVE exits first").
  const stopPrice = computeStopPrice(state.entryPrice, ctx.atrPct1h, cfg);
  if (ctx.price <= stopPrice) return { intent: 'PROTECTIVE_EXIT', reason: 'STOP_ATR' };

  const holdMs = ctx.nowMs - state.entryAtMs;
  if (holdMs >= cfg.maxHoldHours * MS_PER_HOUR) return { intent: 'PROTECTIVE_EXIT', reason: 'TIME_STOP' };

  if (isAdverseExitRegime(ctx.regime) && ctx.adverseRegimeBars >= 1) {
    return { intent: 'PROTECTIVE_EXIT', reason: 'REGIME_EXIT' };
  }

  // 2) Chế độ thoát theo regime.
  if (isTrailMode(ctx.regime)) {
    // §99: trailing thay thế target; chỉ bật sau khi lãi ĐỈNH >= requiredTargetBps
    // (không khoá lỗ ròng vì phí); trước khi bật, vị thế được bảo vệ bởi stopPrice.
    const peak = Math.max(state.peakPrice, ctx.price);
    const peakGainBps = (peak / state.entryPrice - 1) * BPS;
    if (peakGainBps >= ctx.requiredTargetBps) {
      const trailPrice = computeTrailPrice(peak, ctx.atrPct1h, ctx.price, cfg);
      if (ctx.price <= trailPrice) return { intent: 'TRAIL_EXIT', reason: 'TRAIL_GIVEBACK' };
    }
    return { intent: null, reason: 'WAIT_EXIT' };
  }

  // 3) TARGET — chốt lời theo biên độ (Part C). Xác nhận kinh tế của quote nằm ở tầng cổng.
  const targetPrice = computeTargetPrice(state.entryPrice, Math.max(ctx.plannedSpacingBps, ctx.requiredTargetBps));
  if (ctx.price >= targetPrice) return { intent: 'TARGET_EXIT', reason: 'TARGET_HIT' };
  return { intent: null, reason: 'WAIT_EXIT' };
}

/**
 * Ngữ cảnh TỐI THIỂU cho thoát bảo vệ khi THIẾU DỮ LIỆU (SỬA 2, operator duyệt 2026-10-10):
 * chỉ `nowMs` + `price` + `atrPct1h` — không regime, không spacing, không requiredTargetBps.
 */
export interface ProtectiveExitCtx {
  readonly nowMs: number;
  /** Giá hiện tại (feed mid); cửa dữ liệu tầng trên đã kiểm finite/positive trước khi gọi. */
  readonly price: number;
  /** ATR14(1h)/close x 100 (%) — đúng đơn vị `RegimeMetrics.atrPct`; stop vẫn kẹp STOP_MIN/MAX_BPS. */
  readonly atrPct1h: number;
}

/**
 * Chỉ kiểm thứ hàm THỰC SỰ dùng (khác `inputsValid` của decideExit: không peak, không regime,
 * không spacing/trail). Cố ý KHÔNG kiểm `peakPrice`: chặn thoát bảo vệ vì một trường thừa đang hỏng
 * là khoá vị thế đang lỗ — đúng thứ Part D rationale cấm.
 */
function protectiveInputsValid(state: PositionState, ctx: ProtectiveExitCtx, cfg: ExitConfig): boolean {
  if (!Number.isFinite(state.entryPrice) || state.entryPrice <= 0) return false;
  if (!Number.isFinite(state.entryAtMs) || state.entryAtMs < 0) return false;
  if (!Number.isFinite(ctx.nowMs) || ctx.nowMs < state.entryAtMs) return false;
  if (!Number.isFinite(ctx.price) || ctx.price <= 0) return false;
  if (!Number.isFinite(ctx.atrPct1h) || ctx.atrPct1h < 0) return false;
  if (!Number.isFinite(cfg.stopAtrMult) || cfg.stopAtrMult < 0) return false;
  if (!Number.isFinite(cfg.stopMinBps) || !Number.isFinite(cfg.stopMaxBps)) return false;
  if (cfg.stopMinBps < 0 || cfg.stopMaxBps < cfg.stopMinBps) return false;
  if (!Number.isFinite(cfg.maxHoldHours) || cfg.maxHoldHours < 0) return false;
  return true;
}

/**
 * SỬA 2 — thoát bảo vệ khi THIẾU DỮ LIỆU (dataSufficient=false) mà đang LONG: CHỈ xét STOP_ATR
 * trước, rồi TIME_STOP. KHÔNG xét regime (lúc này regime chỉ là giá trị an toàn, không phải kết luận),
 * KHÔNG trail, KHÔNG target — tất cả đều đọc dữ liệu không đáng tin.
 * Hàm THUẦN như `decideExit`; mã lý do §108: STOP_ATR / TIME_STOP / WAIT_EXIT / NO_POSITION / DATA_INVALID.
 */
export function decideProtectiveOnly(state: PositionState, ctx: ProtectiveExitCtx, cfg: ExitConfig): ExitDecision {
  if (state.position !== 'LONG') {
    return state.position === 'FLAT'
      ? { intent: null, reason: 'NO_POSITION' }
      : { intent: null, reason: 'DATA_INVALID' };
  }
  if (!protectiveInputsValid(state, ctx, cfg)) return { intent: null, reason: 'DATA_INVALID' };

  const stopPrice = computeStopPrice(state.entryPrice, ctx.atrPct1h, cfg);
  if (ctx.price <= stopPrice) return { intent: 'PROTECTIVE_EXIT', reason: 'STOP_ATR' };

  const holdMs = ctx.nowMs - state.entryAtMs;
  if (holdMs >= cfg.maxHoldHours * MS_PER_HOUR) return { intent: 'PROTECTIVE_EXIT', reason: 'TIME_STOP' };

  return { intent: null, reason: 'WAIT_EXIT' };
}
