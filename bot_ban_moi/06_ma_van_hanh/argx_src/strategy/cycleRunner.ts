/**
 * Runner chu kỳ DRY_RUN (§85) — ghép chuỗi quyết định của tầng chiến lược:
 * features (§100/§5148) → regime (§31-39) → lưới (§28-30) → vốn/cỡ lệnh (§42-44) → cổng kinh tế (§61)
 * → ENTRY / EXIT / HOLD, LUÔN kèm mã lý do SCREAMING_SNAKE (§108) — kể cả khi HOLD.
 *
 * THUẦN & TẤT ĐỊNH: không I/O, không đọc đồng hồ (`nowMs` truyền vào), không tự sinh id;
 * cùng (state, inputs) => cùng CycleDecision — đây là điều kiện replay của P4 GATE.
 *
 * KHÔNG PHẢI TẦNG THỰC THI (Rule 3): không gọi `Pipeline.run`, không dựng `PipelinePorts`,
 * không ký/gửi gì. Việc nối sang pipeline là của P5/P6, qua `intent` trả về.
 *
 * Biên giới trách nhiệm (đọc trước khi "bổ sung" cổng vào đây):
 *  - cổng chi phí/chất lượng §68 (gas trần, impact, lệch feed, kinh tế quote) nằm ở
 *    `src/engine/gates.ts` — runner KHÔNG lặp lại; lệnh thoát không bị BỎ cổng mà được NỚI trần
 *    (PROTECTIVE x hệ số, TRAIL đầy đủ — Part D dòng 5127-5128).
 *  - `requiredTargetBps` do tầng gọi tính từ quote+gas THẬT (§45/§61 — "strategy chỉ tiêu thụ");
 *    runner không bịa chi phí khi không có dữ liệu quote. Cổng kinh tế ở đây đúng một phép so sánh
 *    §61: `plannedSpacingBps >= requiredTargetBps` mới được ENTRY (dòng 1993 của spec).
 *  - §44 OBSERVE_ONLY dùng `minViableCapital`; ở mặc định §169 hai ngưỡng bằng nhau nên
 *    `orderSizeUsd` phủ luôn (xem notes_C) — operator tách ngưỡng thì tầng gọi kiểm trước.
 */
import type { Candle } from '../feeds/feed.js';
import { classifyRegime, regimeAllowsEntry, type Regime } from '../regime/engine.js';
import { computeFeatures } from './features.js';
import {
  buyLevel,
  decideRecenter,
  GRID_DEFAULTS,
  planGrid,
  type GridConfig,
  type RecenterReason
} from './grid.js';
import {
  decideExit,
  decideProtectiveOnly,
  FLAT_STATE,
  markPrice,
  onFill,
  type ExitConfig,
  type ExitReasonCode,
  type FillEvent,
  type PositionState
} from './exits.js';
import { orderSizeUsd, sellSizeRaw, toRawAmountUsd, type OrderSizeCode, type SellSizeCode } from './capital.js';
import type { IntentType, Side } from '../engine/gates.js';
import type { TradeIntent } from '../engine/pipeline.js';

/**
 * Bộ nhớ của runner GIỮA các tick (§86 — persist state, không resume từ trí nhớ cũ):
 * vị thế micro, tâm lưới + regime lúc dựng tâm (§30), mốc dựng tâm, và biên độ lúc vào lệnh
 * (đầu vào `ExitCtx.plannedSpacingBps` — target của vị thế không được đổi theo lưới đang trôi).
 */
export interface RunnerState {
  readonly position: PositionState;
  /** Tâm lưới đang hoạt động; 0 = chưa từng dựng (§30 "center invalid"). */
  readonly gridCenter: number;
  /** Regime lúc dựng tâm (`prevRegime` của §30). */
  readonly gridRegime: Regime;
  /** Mốc dựng lại tâm gần nhất (ms); 0 = chưa từng dựng. */
  readonly lastRecenterMs: number;
  /** Biên độ lưới KẾ HOẠCH lúc vào lệnh (bps); 0 khi chưa vào. `applyFill` ghi lại khi BUY khớp. */
  readonly entrySpacingBps: number;
}

/** Trạng thái khởi đầu — FLAT, chưa có lưới. */
export const RUNNER_INIT: RunnerState = {
  position: FLAT_STATE,
  gridCenter: 0,
  gridRegime: 'quiet',
  lastRecenterMs: 0,
  entrySpacingBps: 0
};

/** Đầu vào một chu kỳ — mọi thứ đến từ ngoài (caller), runner không tự đi lấy. */
export interface CycleInputs {
  /** Mốc thời gian chu kỳ (ms) — caller truyền, runner KHÔNG đọc đồng hồ. */
  readonly nowMs: number;
  /** Nến ĐÃ ĐÓNG của khung chính (Part C — "Grid (15m)"). < MIN_HISTORY_BARS => không giao dịch. */
  readonly candles: readonly Candle[];
  /** Giá hiện tại (feed mid) — trigger lưới / trail / recenter; KHÔNG thay thế nến. */
  readonly price: number;
  /** ATR14(1h)/close × 100 (%) — đúng đơn vị `ExitCtx` (Part D; khung khác với `candles`). */
  readonly atrPct1h: number;
  /** Số nến ĐÃ ĐÓNG liên tiếp trong regime xấu — debounce thoát theo regime (Part D). */
  readonly adverseRegimeBars: number;

  /** §42: totalEquity − gasReserve. */
  readonly deployableUsd: number;
  /** MIN_ORDER_USD (§169) — sàn lệnh; runner KHÔNG BAO GIỜ phát lệnh dưới mức này. */
  readonly minOrderUsd: number;
  /** LIVE_NOTIONAL_CAP_USD (D11) — trần per-trade, chỉ CẮT cỡ lệnh, không chặn giao dịch. */
  readonly liveNotionalCapUsd: number;

  /** §61: ngưỡng lợi nhuận cần (bps) — tầng gọi tính từ quote+gas thật (§45), runner tiêu thụ. */
  readonly requiredTargetBps: number;

  /** Tồn kho WETH thô — SELL chỉ được phát khi > 0 (P4 GATE: không bao giờ SELL rỗng). */
  readonly inventoryWethRaw: bigint;
  /** Decimals USDT0 (allowlist Arbitrum: 6) — cho `toRawAmountUsd` của chiều BUY. */
  readonly usdt0Decimals: number;
  /** Decimals WETH (allowlist Arbitrum: 18) — cho `sellSizeRaw` của chiều SELL. */
  readonly wethDecimals: number;
  /** Giá USD của 1 USDT0 (§46: BUY = USDT0 -> WETH, giao dịch giá theo USD). */
  readonly usdt0UsdPrice: number;

  /** Tham số thoát (§169: STOP_ATR_MULT, STOP_MIN_BPS, MAX_HOLD_HOURS, TRAIL_ATR_MULT). */
  readonly exitCfg: ExitConfig;
  /** Tham số lưới; mặc định `GRID_DEFAULTS` (§169). */
  readonly gridCfg?: GridConfig;

  /** Id chu kỳ / id ý định — tầng gọi sinh; replay tất định thì dùng lại id đã ghi (§87). */
  readonly cycleId: string;
  readonly intentId: string;
}

/**
 * Mã lý do của runner (§108) — HỢP của mã riêng với mã chảy xuyên từ các module con
 * (một nguồn sự thật: `orderSizeUsd`, `sellSizeRaw`, `decideExit`), không chép lại chuỗi.
 */
export type CycleReasonCode =
  | 'DATA_INSUFFICIENT'
  | 'REGIME_BLOCKED'
  | 'CENTER_INVALID'
  | 'INSUFFICIENT_ECONOMIC_EDGE'
  | 'WAIT_BUY_LEVEL'
  | 'INVALID_AMOUNT'
  | 'ENTRY_READY'
  | OrderSizeCode // CAPITAL_TOO_LOW | ORDER_BELOW_MIN_ORDER | ABOVE_LIVE_CAP
  | SellSizeCode // SELL_NO_INVENTORY
  | ExitReasonCode; // DATA_INVALID | WAIT_EXIT | STOP_ATR | TIME_STOP | REGIME_EXIT | TRAIL_GIVEBACK | TARGET_HIT | NO_POSITION

/** Quyết định một chu kỳ — bản ghi audit: đọc được là hiểu vì sao (§108). */
export interface CycleDecision {
  /** Ý định thật của pipeline (§45) — null khi HOLD. */
  readonly intent: TradeIntent | null;
  readonly intentType: IntentType | null;
  readonly side: Side | null;
  /** Raw token-unit bigint (BUY: USDT0; SELL: WETH); 0n khi HOLD. */
  readonly amountInRaw: bigint;
  /** LUÔN có mã SCREAMING_SNAKE (§108) — không nhánh im lặng. */
  readonly reason: CycleReasonCode;
  /** State kế tiếp để persist (§86): đỉnh giá, tâm lưới, regime lưới. */
  readonly state: RunnerState;
  readonly regime: Regime;
  /** Tâm lưới đang dùng (0 = chưa dựng). */
  readonly gridCenter: number;
  /** Mức MUA của lưới (0 khi không áp dụng — nhánh LONG không đánh giá trigger vào). */
  readonly buyLevel: number;
  /** Biên độ lưới ATR (§29); với LONG là biên độ đã vào lệnh. */
  readonly plannedSpacingBps: number;
  /** §61 — ngưỡng cần (tầng gọi tính sẵn). */
  readonly requiredTargetBps: number;
  /** max(plannedSpacingBps, requiredTargetBps) — target hiệu dụng (§61). */
  readonly effectiveTargetBps: number;
  /** Cỡ lệnh USD đã duyệt cho ENTRY (0 với HOLD/EXIT). */
  readonly orderUsd: number;
  /** Lý do của lần xét dựng lại tâm (§30) — null khi nhánh LONG không xét. */
  readonly recenter: RecenterReason | null;
}

/** Tham số dựng CycleDecision — các trường vắng mặt lấy mặc định "không áp dụng". */
interface BuildArgs {
  readonly state: RunnerState;
  readonly reason: CycleReasonCode;
  readonly regime: Regime;
  readonly gridCenter: number;
  readonly buyLevel: number;
  readonly plannedSpacingBps: number;
  readonly requiredTargetBps: number;
  readonly orderUsd: number;
  readonly recenter: RecenterReason | null;
  readonly intent: TradeIntent | null;
  readonly intentType: IntentType | null;
  readonly side: Side | null;
  readonly amountInRaw: bigint;
}

function buildDecision(a: Pick<BuildArgs, 'state' | 'reason' | 'regime'> & Partial<BuildArgs>): CycleDecision {
  const planned = a.plannedSpacingBps ?? 0;
  const required = a.requiredTargetBps ?? 0;
  return {
    intent: a.intent ?? null,
    intentType: a.intentType ?? null,
    side: a.side ?? null,
    amountInRaw: a.amountInRaw ?? 0n,
    reason: a.reason,
    state: a.state,
    regime: a.regime,
    gridCenter: a.gridCenter ?? a.state.gridCenter,
    buyLevel: a.buyLevel ?? 0,
    plannedSpacingBps: planned,
    requiredTargetBps: required,
    effectiveTargetBps: Math.max(planned, required),
    orderUsd: a.orderUsd ?? 0,
    recenter: a.recenter ?? null
  };
}

/** Cấu hình lưới hợp lệ? (NaN trong cfg sẽ đầu độc spacing -> phải chặn TRƯỚC khi tính, §108.) */
function validGridCfg(c: GridConfig): boolean {
  if (!Number.isFinite(c.atrMult) || c.atrMult < 0) return false;
  if (!Number.isFinite(c.minSpacingBps) || c.minSpacingBps <= 0) return false;
  if (!Number.isFinite(c.maxSpacingBps) || c.maxSpacingBps < c.minSpacingBps) return false;
  if (!Number.isFinite(c.recenterAtrMult) || c.recenterAtrMult < 0) return false;
  if (!Number.isFinite(c.minRecenterIntervalMin) || c.minRecenterIntervalMin < 0) return false;
  return true;
}

/**
 * Mọi số đầu vào dùng được chưa (§100 tinh thần). NaN lọt qua so sánh (NaN < x luôn false)
 * là lỗi im lặng nguy hiểm nhất — nên chặn ở cửa, trả DATA_INVALID thay vì quyết định bừa.
 * `requiredTargetBps` cho phép +Infinity (chi phí vô hạn = không đủ biên -> từ chối ở cổng kinh tế),
 * nhưng KHÔNG cho NaN/số âm.
 */
function inputsUsable(inputs: CycleInputs, gridCfg: GridConfig): boolean {
  if (!Number.isFinite(inputs.nowMs) || inputs.nowMs < 0) return false;
  if (!Number.isFinite(inputs.price) || inputs.price <= 0) return false;
  if (!Number.isFinite(inputs.atrPct1h) || inputs.atrPct1h < 0) return false;
  if (!Number.isFinite(inputs.adverseRegimeBars) || inputs.adverseRegimeBars < 0) return false;
  if (!Number.isFinite(inputs.deployableUsd)) return false;
  if (!Number.isFinite(inputs.minOrderUsd) || inputs.minOrderUsd <= 0) return false;
  if (!Number.isFinite(inputs.liveNotionalCapUsd) || inputs.liveNotionalCapUsd <= 0) return false;
  if (Number.isNaN(inputs.requiredTargetBps) || inputs.requiredTargetBps < 0) return false;
  if (!Number.isFinite(inputs.usdt0UsdPrice) || inputs.usdt0UsdPrice <= 0) return false;
  if (!Number.isInteger(inputs.usdt0Decimals) || inputs.usdt0Decimals < 0 || inputs.usdt0Decimals > 36) return false;
  if (!Number.isInteger(inputs.wethDecimals) || inputs.wethDecimals < 0 || inputs.wethDecimals > 36) return false;
  if (typeof inputs.inventoryWethRaw !== 'bigint') return false;
  if (!validGridCfg(gridCfg)) return false;
  if (typeof inputs.cycleId !== 'string' || inputs.cycleId.length === 0) return false;
  if (typeof inputs.intentId !== 'string' || inputs.intentId.length === 0) return false;
  return true;
}

/**
 * Runner chu kỳ — điểm vào duy nhất. Thứ tự ghép đúng chuỗi P4:
 * 1) cửa dữ liệu: inputs hỏng -> DATA_INVALID; thiếu nến (< 400 đóng, §100/§5148) -> HOLD
 *    DATA_INSUFFICIENT (KHÔNG ENTRY — regime lúc này không phải kết luận, xem features.ts); riêng vị thế
 *    đang LONG còn tồn kho thì stop ATR + time stop VẪN chạy (`decideProtectiveOnly`, SỬA 2);
 * 2) đang LONG -> quản lý thoát (Part D): PROTECTIVE trước, không bao giờ SELL khi ví hết WETH;
 * 3) đang FLAT -> tìm điểm vào: regime cổng (§32-39) -> lưới (§28-30) -> vốn (§42-44)
 *    -> cổng kinh tế (§61) -> trigger mức MUA -> ENTRY.
 */
export function runCycle(state: RunnerState, inputs: CycleInputs): CycleDecision {
  const gridCfg = inputs.gridCfg ?? GRID_DEFAULTS;
  const f = computeFeatures(inputs.candles);
  const metrics = classifyRegime(inputs.candles);

  // 1) Cửa dữ liệu — trước mọi quyết định.
  if (!inputsUsable(inputs, gridCfg)) {
    return buildDecision({
      state,
      reason: 'DATA_INVALID',
      regime: metrics.regime,
      requiredTargetBps: Number.isFinite(inputs.requiredTargetBps) ? inputs.requiredTargetBps : 0
    });
  }
  if (!metrics.dataSufficient) {
    // §100 ("pause new trading") + §5148: chưa đủ 400 nến đóng => KHÔNG mở lệnh mới (chỉ báo/regime lúc này
    // chỉ là giá trị an toàn, KHÔNG phải kết luận). NHƯNG (SỬA 2, operator duyệt 2026-10-10) vị thế đang
    // LONG còn tồn kho vẫn phải THOÁT ĐƯỢC: stop ATR + time stop không phụ thuộc chỉ báo — chạy qua
    // `decideProtectiveOnly`; không xét lại regime/trail/target khi dữ liệu chưa đáng tin.
    if (state.position.position === 'LONG' && inputs.inventoryWethRaw > 0n) {
      const guard = decideProtectiveOnly(
        state.position,
        { nowMs: inputs.nowMs, price: inputs.price, atrPct1h: inputs.atrPct1h },
        inputs.exitCfg
      );
      if (guard.intent === 'PROTECTIVE_EXIT') {
        const sell = sellSizeRaw({ inventoryRaw: inputs.inventoryWethRaw, decimals: inputs.wethDecimals });
        if (sell.reason === null && sell.raw > 0n) {
          const intent: TradeIntent = {
            intentId: inputs.intentId,
            cycleId: inputs.cycleId,
            type: 'PROTECTIVE_EXIT',
            side: 'SELL',
            amountInRaw: sell.raw,
            plannedSpacingBps: state.entrySpacingBps,
            createdAtMs: inputs.nowMs
          };
          return buildDecision({
            state,
            reason: guard.reason,
            regime: metrics.regime,
            gridCenter: state.gridCenter,
            buyLevel: 0,
            plannedSpacingBps: state.entrySpacingBps,
            requiredTargetBps: inputs.requiredTargetBps,
            recenter: null,
            intent,
            intentType: 'PROTECTIVE_EXIT',
            side: 'SELL',
            amountInRaw: sell.raw
          });
        }
      }
    }
    // FLAT (hoặc kho WETH = 0, hoặc stop/time chưa bắn): như cũ — HOLD, KHÔNG ENTRY,
    // KHÔNG exit theo regime (regime lúc này không phải kết luận).
    return buildDecision({ state, reason: 'DATA_INSUFFICIENT', regime: metrics.regime });
  }

  // 2) Đang LONG — quản lý vị thế. Cổng chi phí không có mặt ở đây (Part D).
  if (state.position.position === 'LONG') {
    const marked = markPrice(state.position, inputs.price);
    const base: RunnerState = { ...state, position: marked };
    const common: Pick<
      BuildArgs,
      'state' | 'regime' | 'gridCenter' | 'buyLevel' | 'plannedSpacingBps' | 'requiredTargetBps' | 'recenter'
    > = {
      state: base,
      regime: metrics.regime,
      gridCenter: state.gridCenter,
      buyLevel: 0,
      plannedSpacingBps: state.entrySpacingBps,
      requiredTargetBps: inputs.requiredTargetBps,
      recenter: null
    };

    if (inputs.inventoryWethRaw <= 0n) {
      // Ví không còn WETH mà state nói LONG: bất đối xứng trạng thái — rung chuông (§88),
      // tuyệt đối không phát SELL rỗng (P4 GATE).
      return buildDecision({ ...common, reason: 'SELL_NO_INVENTORY' });
    }

    const ex = decideExit(
      marked,
      {
        nowMs: inputs.nowMs,
        price: inputs.price,
        atrPct1h: inputs.atrPct1h,
        regime: metrics.regime,
        adverseRegimeBars: inputs.adverseRegimeBars,
        plannedSpacingBps: state.entrySpacingBps,
        requiredTargetBps: inputs.requiredTargetBps
      },
      inputs.exitCfg
    );
    if (ex.intent === null) return buildDecision({ ...common, reason: ex.reason });

    const sell = sellSizeRaw({ inventoryRaw: inputs.inventoryWethRaw, decimals: inputs.wethDecimals });
    if (sell.reason !== null || sell.raw <= 0n) return buildDecision({ ...common, reason: 'SELL_NO_INVENTORY' });

    const intent: TradeIntent = {
      intentId: inputs.intentId,
      cycleId: inputs.cycleId,
      type: ex.intent,
      side: 'SELL',
      amountInRaw: sell.raw,
      plannedSpacingBps: state.entrySpacingBps,
      createdAtMs: inputs.nowMs
    };
    return buildDecision({
      ...common,
      reason: ex.reason,
      intent,
      intentType: ex.intent,
      side: 'SELL',
      amountInRaw: sell.raw
    });
  }

  // 3) FLAT — tìm điểm vào.
  // 3a) Cổng regime (§32-39; regimeAllowsEntry đòi đủ dữ liệu + không phải trend_down — long-only D2).
  if (!regimeAllowsEntry(metrics)) {
    return buildDecision({ state, reason: 'REGIME_BLOCKED', regime: metrics.regime });
  }

  // 3b) Lưới (§28-30): kế hoạch tính từ nến; tâm là TRẠNG THÁI — chỉ đổi khi decideRecenter cho phép.
  const plan = planGrid(inputs.candles, f.atrPct, gridCfg);
  if (plan === null) {
    return buildDecision({ state, reason: 'CENTER_INVALID', regime: metrics.regime });
  }
  const rc = decideRecenter(
    {
      center: state.gridCenter,
      price: inputs.price,
      atrAbs: f.atrAbs,
      regime: metrics.regime,
      prevRegime: state.gridRegime,
      lastRecenterMs: state.lastRecenterMs,
      nowMs: inputs.nowMs
    },
    gridCfg
  );
  const center = rc.recenter ? plan.center : state.gridCenter;
  const nextState: RunnerState = rc.recenter
    ? { ...state, gridCenter: plan.center, gridRegime: metrics.regime, lastRecenterMs: inputs.nowMs }
    : state;
  if (!Number.isFinite(center) || center <= 0) {
    // Tâm chưa dựng được (hoặc đang trong cooldown dựng lại — §30 "never recenter on every tick").
    return buildDecision({ state: nextState, reason: 'CENTER_INVALID', regime: metrics.regime, recenter: rc.reason });
  }
  const buy = buyLevel(center, plan.spacingBps);
  const common: Pick<
    BuildArgs,
    'state' | 'regime' | 'gridCenter' | 'buyLevel' | 'plannedSpacingBps' | 'requiredTargetBps' | 'recenter'
  > = {
    state: nextState,
    regime: metrics.regime,
    gridCenter: center,
    buyLevel: buy,
    plannedSpacingBps: plan.spacingBps,
    requiredTargetBps: inputs.requiredTargetBps,
    recenter: rc.reason
  };

  // 3c) Vốn + cỡ lệnh (§42-44). Mã từ chối lấy NGUYÊN từ orderSizeUsd (một nguồn sự thật).
  const os = orderSizeUsd({
    deployableUsd: inputs.deployableUsd,
    minOrderUsd: inputs.minOrderUsd,
    liveNotionalCapUsd: inputs.liveNotionalCapUsd
  });
  if (os.usd <= 0 || os.usd < inputs.minOrderUsd) {
    return buildDecision({ ...common, reason: os.reason ?? 'ORDER_BELOW_MIN_ORDER' });
  }

  // 3d) Cổng kinh tế §61: biên độ lưới phải phủ được chi phí vòng tròn + lợi nhuận tối thiểu.
  if (plan.spacingBps < inputs.requiredTargetBps) {
    return buildDecision({ ...common, reason: 'INSUFFICIENT_ECONOMIC_EDGE' });
  }

  // 3e) Trigger (§28 "Price Trigger"): chỉ vào khi giá đã chạm/duới mức MUA — không đuổi giá.
  if (inputs.price > buy) {
    return buildDecision({ ...common, reason: 'WAIT_BUY_LEVEL' });
  }

  // 3f) Cỡ lệnh raw — số học tiền bằng bigint (`toRawAmountUsd` floor, không bao giờ tiêu quá USD cho phép).
  const amountRaw = toRawAmountUsd(os.usd, inputs.usdt0UsdPrice, inputs.usdt0Decimals);
  if (amountRaw <= 0n) {
    return buildDecision({ ...common, reason: 'INVALID_AMOUNT' });
  }
  const intent: TradeIntent = {
    intentId: inputs.intentId,
    cycleId: inputs.cycleId,
    type: 'ENTRY',
    side: 'BUY',
    amountInRaw: amountRaw,
    plannedSpacingBps: plan.spacingBps,
    createdAtMs: inputs.nowMs
  };
  return buildDecision({
    ...common,
    reason: 'ENTRY_READY',
    intent,
    intentType: 'ENTRY',
    side: 'BUY',
    amountInRaw: amountRaw,
    orderUsd: os.usd
  });
}

/**
 * Áp sự kiện khớp lệnh vào state (§86): BUY -> LONG (ghi biên độ lúc vào lệnh nếu caller đưa),
 * EXIT -> FLAT (reset sạch). BUY khi đang LONG bị bỏ qua (§87 — một vị thế duy nhất).
 * Caller NÊN truyền biên độ từ quyết định ENTRY để target của vị thế không trôi theo lưới.
 */
export function applyFill(state: RunnerState, fill: FillEvent, entrySpacingBps?: number): RunnerState {
  const position = onFill(state.position, fill);
  if (fill.kind === 'BUY' && state.position.position === 'FLAT' && position.position === 'LONG') {
    return { ...state, position, entrySpacingBps: entrySpacingBps ?? state.entrySpacingBps };
  }
  if (fill.kind === 'EXIT' && position.position === 'FLAT') {
    return { ...state, position, entrySpacingBps: 0 };
  }
  return { ...state, position };
}
