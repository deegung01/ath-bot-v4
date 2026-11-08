/**
 * CAPITAL SCALING §105 (spec dòng 3036-3067) — bảng chi phí vòng lệnh / ngưỡng requiredTargetBps /
 * biên độ lưới khả dụng theo từng mức vốn ($3 -> $100, nhận MỌI danh sách mức khác).
 *
 * Hàm THUẦN, tất định, KHÔNG I/O, KHÔNG mạng: cùng đầu vào -> cùng đầu ra (P5 GATE so 2 lần chạy).
 * Mọi con số kinh tế tái dùng đúng MỘT nguồn, không tự bịa:
 *  - cỡ lệnh: `strategy/capital.ts` (§42-44) — không tính lại;
 *  - chi phí: `strategy/economics.ts` (§61/§63) với số gas ĐO ĐƯỢC (§61 probe read-only 2026-10-06:
 *    96.318 gas units, 0,02 gwei, ETH $2.714 — đúng PIN của `tests/strategy.economics.test.ts`);
 *  - biên độ: `strategy/grid.ts` `spacingBps` (§29);
 *  - tier: `tiers/tier.ts` `resolveTier` (Part J.2, ngưỡng §169);
 *  - dự trữ gas: §22 = GAS_RESERVE_TX_COUNT × 1 swap × GAS_RESERVE_MULTIPLIER.
 *
 * Cột theo §105 "Measure" (dòng 3052-3064), giữ đúng thứ tự spec:
 *   grid levels -> order size -> gas reserve -> required edge -> fees -> gas
 *   -> trade count -> rejected trade count -> economic rejection rate,
 * cộng các cột brief P5-B yêu cầu (tier, chi phí vòng lệnh bps, requiredTargetBps, biên độ theo
 * ATR%, kết luận `spacing >= requiredTargetBps` — §61 dòng 1993: điều kiện ENTRY duy nhất).
 *
 * "trade count / rejected trade count / economic rejection rate" là KẾT QUẢ CHẠY backtest (§102),
 * bảng thuần không chạy nến: chỉ điền khi caller truyền `tradeStats`; vắng mặt -> null ("chưa đo").
 *
 * §42: deployableUsd = totalEquity − gasReserve; tier + dải mức lưới xét trên deployable (MICRO_MODE
 * định nghĩa theo deployable capital). D11: cỡ lệnh bị trần LIVE_NOTIONAL_CAP_USD ($25) — bảng phản
 * ánh ĐÚNG lệnh sẽ đặt (và vì thế requiredTargetBps chững lại quanh ~69 bps khi vốn đủ lớn; bỏ trần
 * qua tùy chọn `liveNotionalCapUsd` để thấy sàn ~60 bps của Part J.2).
 */
import { MEASURED_SWAP_GAS_UNITS } from '../chain/gas.js';
import { orderSizeUsd, type OrderSizeCode } from '../strategy/capital.js';
import {
  gasBpsOfNotional,
  gasCostUsd,
  requiredTargetBps,
  roundTripCostBps,
  setupBpsOfNotional
} from '../strategy/economics.js';
import { GRID_DEFAULTS, spacingBps, type GridConfig } from '../strategy/grid.js';
import { resolveTier, type Tier, type TierThresholds } from '../tiers/tier.js';

// --- hằng số đo được / §169 (STARTING VALUES — chỉ đổi qua operator §133) ---------------------

/** §61 probe 2026-10-06: giá gas 0,02 gwei (wei) — số ĐO, không phải hằng số vĩnh viễn. */
export const MEASURED_GAS_PRICE_WEI = 20_000_000n;
/** §61 probe 2026-10-06: ETH $2.714 (nghìn USD — §61 dòng 2020 xác nhận ~$2.719). */
export const MEASURED_ETH_USD = 2714;
/** §61 probe: pool 0,05% -> round trip 4 USDT0 = 10 bps all-in -> entry (nửa phí 2,5 + impact 2,5) = 5 bps. */
export const MEASURED_ENTRY_QUOTE_COST_BPS = 5;

/** §169 EXIT_COST_MARGIN_BPS — ước lượng phía RA khi chưa có quote thật (§61). */
export const DEFAULT_EXIT_COST_MARGIN_BPS = 10;
/** §169 COST_SAFETY_MULT. */
export const DEFAULT_COST_SAFETY_MULT = 1.5;
/** §169 MIN_NET_PROFIT_BPS. */
export const DEFAULT_MIN_NET_PROFIT_BPS = 30;
/** §169 MIN_ORDER_USD — sàn lệnh. */
export const DEFAULT_MIN_ORDER_USD = 3;
/** §169/D11 LIVE_NOTIONAL_CAP_USD — trần per-trade (chỉ CẮT cỡ lệnh, không chặn giao dịch). */
export const DEFAULT_LIVE_NOTIONAL_CAP_USD = 25;
/** §169 MICRO_MODE_THRESHOLD_USD — biên MICRO_MODE (theo deployable capital, §25). */
export const DEFAULT_MICRO_MODE_THRESHOLD_USD = 25;
/** §169/§22 GAS_RESERVE_TX_COUNT — 2 approve + entry + exit + 1 protective retry + spare = 6. */
export const DEFAULT_GAS_RESERVE_TX_COUNT = 6;
/** §169/§22 GAS_RESERVE_MULTIPLIER. */
export const DEFAULT_GAS_RESERVE_MULTIPLIER = 1.5;

/** Ngưỡng tier §169 (TIER_T1_MAX_USD=25, T2=250, T3=2500) — cùng nguồn với `src/config/schema.ts`. */
export const DEFAULT_TIER_THRESHOLDS: TierThresholds = {
  minOrderUsd: 3,
  t1MaxUsd: 25,
  t2MaxUsd: 250,
  t3MaxUsd: 2500
};

/** Mức vốn mặc định của brief P5-B ($3 -> $100). Truyền danh sách khác để đổi. */
export const DEFAULT_SCALING_LEVELS: readonly number[] = [3, 4, 10, 25, 100];

/** Danh sách "Test" nguyên văn của §105 (dòng 3041-3049) — dùng khi muốn tái hiện đúng spec. */
export const SPEC_105_SCALING_LEVELS: readonly number[] = [3.9, 5, 10, 25, 50, 100, 500, 1000, 5000];

// --- kịch bản ATR% (§105 "biên độ lưới khả dụng theo vài mức ATR%") ---------------------------

export interface ScalingAtrScenarioSpec {
  readonly label: string;
  /** ATR% của khung (số phần trăm; 1.507 nghĩa là 1,507%). */
  readonly atrPct: number;
}

/**
 * Kịch bản mặc định — trung vị ĐO ĐƯỢC của Part J.2 (300 nến đóng OKX ETH/USDT, 2026-10-06):
 * 15m 0,158% -> kẹp sàn 40 bps (vì sao 15m bị vô hiệu); 1H "median spacing 46 bps" -> 0,575%;
 * 4H "median 1.507% -> spacing 121 bps". Thêm một nến 4H vượt ngưỡng §61 ("ATR% >= 1.57% for
 * spacing >= 126": 40,9% số nến 4H đo được) để thấy khung rộng qua cổng khi biến động cao.
 */
export const DEFAULT_ATR_SCENARIOS: readonly ScalingAtrScenarioSpec[] = [
  { label: '15m', atrPct: 0.158 },
  { label: '1H', atrPct: 0.575 },
  { label: '4H', atrPct: 1.507 },
  { label: '4H-spike', atrPct: 1.6 }
];

export interface ScalingSpacingLine {
  readonly label: string;
  readonly atrPct: number;
  /** `grid.spacingBps(atrPct)` — biên độ lưới khả dụng (§29). */
  readonly spacingBps: number;
  /** §61 dòng 1993: `spacingBps >= requiredTargetBps` — cổng kinh tế cho phép ENTRY. */
  readonly tradable: boolean;
}

// --- đầu vào -----------------------------------------------------------------------------------

/** Thống kê giao dịch của MỘT mức vốn — lấy từ backtest §102, caller truyền vào (không tự bịa). */
export interface ScalingTradeStats {
  readonly tradeCount: number;
  /** Số lệnh bị TỪ CHỐI vì kinh tế (§61) — "rejected trade count" của §105. */
  readonly rejectedTradeCount: number;
}

/** Một mức vốn: số thuần, hoặc kèm thống kê backtest nếu đã chạy. */
export interface ScalingLevelSpec {
  readonly capitalUsd: number;
  readonly tradeStats?: ScalingTradeStats | null;
}

export type ScalingLevel = number | ScalingLevelSpec;

/** Tùy chọn ghi đè — mọi trường mặc định lấy số đo §61 / §169 ở trên. */
export interface ScalingOptions {
  readonly gasUnits?: number | bigint;
  readonly gasPriceWei?: number | bigint;
  readonly ethUsd?: number;
  readonly entryQuoteCostBps?: number;
  readonly exitCostMarginBps?: number;
  readonly costSafetyMult?: number;
  readonly minNetProfitBps?: number;
  readonly setupGasUsd?: number;
  readonly setupAmortizeCycles?: number;
  /** §59: đã đủ 2 approval -> setupBps = 0. */
  readonly approvalsDone?: boolean;
  readonly minOrderUsd?: number;
  readonly liveNotionalCapUsd?: number;
  readonly microModeThresholdUsd?: number;
  readonly tierThresholds?: TierThresholds;
  readonly gasReserveTxCount?: number;
  readonly gasReserveMultiplier?: number;
  readonly gridCfg?: GridConfig;
  readonly atrScenarios?: readonly ScalingAtrScenarioSpec[];
}

// --- đầu ra ------------------------------------------------------------------------------------

/** Dải số mức lưới §42 (rỗng min=max=0 nghĩa là không có lưới — T0 observe-only). */
export interface GridLevelBand {
  readonly min: number;
  readonly max: number;
}

export interface ScalingRow {
  /** Mức vốn của §105 "Test" (totalEquity — CHƯA trừ gas reserve). */
  readonly capitalUsd: number;
  /** Tier Part J.2 suy từ deployableUsd (`tiers/tier.ts`). */
  readonly tier: Tier;
  /** §105 "grid levels" (§42; trần khởi điểm — thanh khoản/kinh tế chỉ thu hẹp thêm). */
  readonly gridLevels: GridLevelBand;
  /** §42: capitalUsd − gasReserveUsd. */
  readonly deployableUsd: number;
  /** §105 "order size" (§43/§44 qua `capital.ts`); 0 = TỪ CHỐI, khi đó `orderReason` khác null. */
  readonly orderUsd: number;
  readonly orderReason: OrderSizeCode | null;
  /** §105 "gas reserve" (§22: txCount × 1 swap §63 × multiplier) — USD, cùng giả định gas. */
  readonly gasReserveUsd: number;
  /** §105 "required edge" — requiredTargetBps (§61). null khi chưa có lệnh hợp lệ để tính bps. */
  readonly requiredTargetBps: number | null;
  /** §105 "fees" — chi phí phía QUOTE (§61: entry + exit, exit = entry + EXIT_COST_MARGIN_BPS). */
  readonly feesBps: number | null;
  /** §105 "gas" — 2 chiều §61, mỗi chiều gasBps = gasUsd / notional × 1e4 (§63). */
  readonly gasBps: number | null;
  /** §59 — setup (approve một lần / SETUP_AMORTIZATION_TRADES); 0 khi approvalsDone. */
  readonly setupBps: number | null;
  /** Chi phí vòng lệnh §61 = feesBps + gasBps + setupBps (không đếm hai lần — §62). */
  readonly roundTripCostBps: number | null;
  /** §105 "trade count" — chỉ có khi caller truyền tradeStats (§102). */
  readonly tradeCount: number | null;
  /** §105 "rejected trade count". */
  readonly rejectedTradeCount: number | null;
  /** §105 "economic rejection rate" = rejected / (trades + rejected); 0 khi chưa thử lần nào. */
  readonly economicRejectionRate: number | null;
  /** Biên độ lưới khả dụng theo từng mức ATR%. */
  readonly spacingByAtr: readonly ScalingSpacingLine[];
  /** Kết luận: có ÍT NHẤT một khung spacing >= requiredTargetBps và cỡ lệnh hợp lệ. */
  readonly tradable: boolean;
}

// --- kiểm tra tiền đề (chặn NaN từ trước khi nó đầu độc bảng) ---------------------------------

function requireAtLeast(name: string, v: number, min: number): number {
  if (!Number.isFinite(v) || v < min) throw new Error(`${name} không hợp lệ: ${String(v)} (cần >= ${min})`);
  return v;
}

function requireAbove(name: string, v: number, min: number): number {
  if (!Number.isFinite(v) || v <= min) throw new Error(`${name} không hợp lệ: ${String(v)} (cần > ${min})`);
  return v;
}

function requireAtomicNonNegative(name: string, v: number | bigint): number | bigint {
  if (typeof v === 'bigint') {
    if (v < 0n) throw new Error(`${name} không hợp lệ: ${v.toString()} (cần >= 0)`);
    return v;
  }
  return requireAtLeast(name, v, 0);
}

function requireCount(name: string, v: number): number {
  if (!Number.isFinite(v) || !Number.isInteger(v) || v < 0) {
    throw new Error(`${name} không hợp lệ: ${String(v)} (cần số nguyên >= 0)`);
  }
  return v;
}

/** Cùng tinh thần `validGridCfg` của cycleRunner: NaN trong cfg sẽ đầu độc spacing -> chặn TRƯỚC. */
function requireGridCfg(c: GridConfig): GridConfig {
  if (!Number.isFinite(c.atrMult) || c.atrMult < 0) throw new Error(`gridCfg.atrMult không hợp lệ: ${String(c.atrMult)}`);
  if (!Number.isFinite(c.minSpacingBps) || c.minSpacingBps <= 0) throw new Error(`gridCfg.minSpacingBps không hợp lệ: ${String(c.minSpacingBps)}`);
  if (!Number.isFinite(c.maxSpacingBps) || c.maxSpacingBps < c.minSpacingBps) throw new Error(`gridCfg.maxSpacingBps không hợp lệ: ${String(c.maxSpacingBps)}`);
  if (!Number.isFinite(c.recenterAtrMult) || c.recenterAtrMult < 0) throw new Error(`gridCfg.recenterAtrMult không hợp lệ: ${String(c.recenterAtrMult)}`);
  if (!Number.isFinite(c.minRecenterIntervalMin) || c.minRecenterIntervalMin < 0) {
    throw new Error(`gridCfg.minRecenterIntervalMin không hợp lệ: ${String(c.minRecenterIntervalMin)}`);
  }
  return c;
}

/** Ngưỡng tier NaN/đảo thứ tự sẽ đổi tier MỘT CÁCH ÂM THẦM (so sánh với NaN luôn false) -> chặn. */
function requireTierThresholds(th: TierThresholds): TierThresholds {
  const vals = [th.minOrderUsd, th.t1MaxUsd, th.t2MaxUsd, th.t3MaxUsd];
  if (vals.some((v) => !Number.isFinite(v) || v <= 0)) throw new Error(`tierThresholds không hợp lệ: ${vals.join(', ')}`);
  if (!(th.minOrderUsd <= th.t1MaxUsd && th.t1MaxUsd <= th.t2MaxUsd && th.t2MaxUsd <= th.t3MaxUsd)) {
    throw new Error(`tierThresholds không tăng dần: ${vals.join(', ')}`);
  }
  return th;
}

// --- ruột --------------------------------------------------------------------------------------

interface ResolvedOptions {
  readonly gasUnits: number | bigint;
  readonly gasPriceWei: number | bigint;
  readonly ethUsd: number;
  readonly entryQuoteCostBps: number;
  readonly exitCostMarginBps: number;
  readonly costSafetyMult: number;
  readonly minNetProfitBps: number;
  readonly setupGasUsd: number;
  readonly setupAmortizeCycles: number;
  readonly approvalsDone: boolean;
  readonly minOrderUsd: number;
  readonly liveNotionalCapUsd: number;
  readonly microModeThresholdUsd: number;
  readonly tierThresholds: TierThresholds;
  readonly gasReserveTxCount: number;
  readonly gasReserveMultiplier: number;
  readonly gridCfg: GridConfig;
  readonly atrScenarios: readonly ScalingAtrScenarioSpec[];
}

function resolveOptions(opts?: ScalingOptions): ResolvedOptions {
  return {
    gasUnits: requireAtomicNonNegative('gasUnits', opts?.gasUnits ?? MEASURED_SWAP_GAS_UNITS),
    gasPriceWei: requireAtomicNonNegative('gasPriceWei', opts?.gasPriceWei ?? MEASURED_GAS_PRICE_WEI),
    ethUsd: requireAbove('ethUsd', opts?.ethUsd ?? MEASURED_ETH_USD, 0),
    entryQuoteCostBps: requireAtLeast('entryQuoteCostBps', opts?.entryQuoteCostBps ?? MEASURED_ENTRY_QUOTE_COST_BPS, 0),
    exitCostMarginBps: requireAtLeast('exitCostMarginBps', opts?.exitCostMarginBps ?? DEFAULT_EXIT_COST_MARGIN_BPS, 0),
    costSafetyMult: requireAtLeast('costSafetyMult', opts?.costSafetyMult ?? DEFAULT_COST_SAFETY_MULT, 1),
    minNetProfitBps: requireAtLeast('minNetProfitBps', opts?.minNetProfitBps ?? DEFAULT_MIN_NET_PROFIT_BPS, 0),
    setupGasUsd: requireAtLeast('setupGasUsd', opts?.setupGasUsd ?? 0.05, 0),
    setupAmortizeCycles: requireAtLeast('setupAmortizeCycles', opts?.setupAmortizeCycles ?? 10, 1),
    approvalsDone: opts?.approvalsDone ?? false,
    minOrderUsd: requireAbove('minOrderUsd', opts?.minOrderUsd ?? DEFAULT_MIN_ORDER_USD, 0),
    liveNotionalCapUsd: requireAbove('liveNotionalCapUsd', opts?.liveNotionalCapUsd ?? DEFAULT_LIVE_NOTIONAL_CAP_USD, 0),
    microModeThresholdUsd: requireAbove('microModeThresholdUsd', opts?.microModeThresholdUsd ?? DEFAULT_MICRO_MODE_THRESHOLD_USD, 0),
    tierThresholds: requireTierThresholds(opts?.tierThresholds ?? DEFAULT_TIER_THRESHOLDS),
    gasReserveTxCount: requireAtLeast('gasReserveTxCount', opts?.gasReserveTxCount ?? DEFAULT_GAS_RESERVE_TX_COUNT, 1),
    gasReserveMultiplier: requireAtLeast('gasReserveMultiplier', opts?.gasReserveMultiplier ?? DEFAULT_GAS_RESERVE_MULTIPLIER, 1),
    gridCfg: requireGridCfg(opts?.gridCfg ?? GRID_DEFAULTS),
    atrScenarios: opts?.atrScenarios ?? DEFAULT_ATR_SCENARIOS
  };
}

/**
 * Dải số mức lưới theo §42 (dòng 1563-1572) + Part J.2, xét trên VỐN TRIỂN KHAI ĐƯỢC
 * (MICRO_MODE định nghĩa theo deployable capital — §25/§4965). T0 = observe-only (§44) -> 0 mức.
 */
export function gridLevelBandFor(
  tier: Tier,
  deployableUsd: number,
  microModeThresholdUsd: number = DEFAULT_MICRO_MODE_THRESHOLD_USD
): GridLevelBand {
  if (tier === 'T0') return { min: 0, max: 0 };
  if (deployableUsd < microModeThresholdUsd) return { min: 1, max: 2 }; // MICRO: maxActiveGridLevels=2; J.2 "1-2 grid levels"
  if (deployableUsd < 100) return { min: 3, max: 6 }; // §42 "$25-$100"
  if (deployableUsd < 1000) return { min: 5, max: 12 }; // §42 "$100-$1,000"
  return { min: 8, max: 24 }; // §42 "$1,000+"
}

function buildRow(level: ScalingLevel, o: ResolvedOptions): ScalingRow {
  const capitalUsd = typeof level === 'number' ? level : level.capitalUsd;
  if (!Number.isFinite(capitalUsd)) {
    throw new Error(`capitalUsd không hữu hạn: ${String(capitalUsd)} — 0/âm được xử lý thành T0, còn NaN/Infinity là lỗi lập trình`);
  }
  const stats = typeof level === 'number' ? null : level.tradeStats ?? null;

  // §63/§22: gas 1 swap (USD, số đo) và dự trữ = txCount × 1 swap × multiplier.
  const gasPerSwapUsd = gasCostUsd(o.gasUnits, o.gasPriceWei, o.ethUsd);
  const gasReserveUsd = gasPerSwapUsd * o.gasReserveTxCount * o.gasReserveMultiplier;

  // §42: deployable = totalEquity − gasReserve; tier + dải lưới xét trên deployable.
  const deployableUsd = capitalUsd - gasReserveUsd;
  const tier = resolveTier(deployableUsd, o.tierThresholds);
  const gridLevels = gridLevelBandFor(tier, deployableUsd, o.microModeThresholdUsd);

  // §43/§44: cỡ lệnh hợp lệ (một nguồn sự thật: `orderSizeUsd`).
  const order = orderSizeUsd({
    deployableUsd,
    minOrderUsd: o.minOrderUsd,
    liveNotionalCapUsd: o.liveNotionalCapUsd
  });
  const orderValid = order.usd > 0 && order.usd >= o.minOrderUsd;

  // §61: chi phí vòng lệnh tại đúng notional của lệnh sẽ đặt; chưa có lệnh hợp lệ -> null (không +∞/NaN).
  let feesBps: number | null = null;
  let gasBps: number | null = null;
  let setupBps: number | null = null;
  let roundTripBps: number | null = null;
  let requiredBps: number | null = null;
  if (orderValid) {
    const notionalUsd = order.usd;
    const exitQuoteCostBps = o.entryQuoteCostBps + o.exitCostMarginBps; // §61: exit = entry + margin
    const oneLegGasBps = gasBpsOfNotional(gasPerSwapUsd, notionalUsd); // §61/§63
    feesBps = o.entryQuoteCostBps + exitQuoteCostBps;
    gasBps = oneLegGasBps + oneLegGasBps; // gas MỘT lần, dùng cho CẢ hai chiều (pipeline §61)
    setupBps = o.approvalsDone ? 0 : setupBpsOfNotional(o.setupGasUsd, o.setupAmortizeCycles, notionalUsd); // §59
    roundTripBps = roundTripCostBps({
      entryQuoteCostBps: o.entryQuoteCostBps,
      exitCostMarginBps: o.exitCostMarginBps,
      gasUsdEntry: gasPerSwapUsd,
      gasUsdExit: gasPerSwapUsd,
      notionalUsd,
      setupGasUsd: o.setupGasUsd,
      setupAmortizeCycles: o.setupAmortizeCycles,
      approvalsDone: o.approvalsDone
    });
    requiredBps = requiredTargetBps({
      entryQuoteCostBps: o.entryQuoteCostBps,
      exitCostMarginBps: o.exitCostMarginBps,
      gasUsdEntry: gasPerSwapUsd,
      gasUsdExit: gasPerSwapUsd,
      notionalUsd,
      setupGasUsd: o.setupGasUsd,
      setupAmortizeCycles: o.setupAmortizeCycles,
      approvalsDone: o.approvalsDone,
      costSafetyMult: o.costSafetyMult,
      minNetProfitBps: o.minNetProfitBps
    });
  }

  // §105 "biên độ khả dụng": spacing theo từng ATR%; kết luận §61 dòng 1993.
  const spacingByAtr: ScalingSpacingLine[] = o.atrScenarios.map((s) => {
    const sp = spacingBps(s.atrPct, o.gridCfg);
    return { label: s.label, atrPct: s.atrPct, spacingBps: sp, tradable: requiredBps !== null && sp >= requiredBps };
  });

  // §105 trade count / rejected / rate: chỉ điền từ thống kê caller đo được.
  let tradeCount: number | null = null;
  let rejectedTradeCount: number | null = null;
  let economicRejectionRate: number | null = null;
  if (stats) {
    tradeCount = requireCount('tradeStats.tradeCount', stats.tradeCount);
    rejectedTradeCount = requireCount('tradeStats.rejectedTradeCount', stats.rejectedTradeCount);
    const total = tradeCount + rejectedTradeCount;
    economicRejectionRate = total > 0 ? rejectedTradeCount / total : 0;
  }

  return {
    capitalUsd,
    tier,
    gridLevels,
    deployableUsd,
    orderUsd: orderValid ? order.usd : 0,
    // Hợp đồng `orderSizeUsd`: usd=0 <=> reason khác null (không có nhánh im lặng — §108);
    // lệnh hợp lệ có thể kèm ABOVE_LIVE_CAP (thông tin, KHÔNG phải từ chối — D11).
    orderReason: order.reason,
    gasReserveUsd,
    requiredTargetBps: requiredBps,
    feesBps,
    gasBps,
    setupBps,
    roundTripCostBps: roundTripBps,
    tradeCount,
    rejectedTradeCount,
    economicRejectionRate,
    spacingByAtr,
    tradable: spacingByAtr.some((l) => l.tradable)
  };
}

/** Một dòng §105 cho MỘT mức vốn. */
export function buildScalingRow(level: ScalingLevel, opts?: ScalingOptions): ScalingRow {
  return buildRow(level, resolveOptions(opts));
}

/**
 * Bảng §105 cho danh sách mức vốn (mặc định `DEFAULT_SCALING_LEVELS` = brief P5-B: 3/4/10/25/100;
 * `SPEC_105_SCALING_LEVELS` cho danh sách nguyên văn của spec). Thứ tự đầu vào được giữ nguyên.
 */
export function buildScalingTable(
  levels: readonly ScalingLevel[] = DEFAULT_SCALING_LEVELS,
  opts?: ScalingOptions
): readonly ScalingRow[] {
  const o = resolveOptions(opts);
  return levels.map((l) => buildRow(l, o));
}
