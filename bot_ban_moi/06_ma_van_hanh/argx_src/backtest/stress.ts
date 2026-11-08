/**
 * STRESS TEST §104 (spec dòng 3001-3035, bản RÚT GỌN theo brief P5-C) — chạy từng kịch bản cực đoan
 * qua ĐÚNG engine §102 + sổ ảo PAPER (§134), rồi kết luận:
 *   (a) có THOÁT ĐƯỢC vị thế không (và bằng mã lý do §108 nào), và
 *   (b) có vi phạm bất biến nào không — không SELL rỗng, không lệnh < MIN_ORDER_USD,
 *       không khớp lệnh khi tầng thực thi chưa có permit hợp lệ (nonce/RPC/quote cũ).
 *
 * Kịch bản (khớp danh sách brief; mỗi kịch bản dùng đúng một "van" của engine, không nhân bản logic):
 *   gas_spike              — gas ×20 từ nến sau khi vào lệnh (§63)
 *   spread_widen           — chi phí quote hai chiều 5 -> 300 bps (§61)
 *   stale_quote            — cửa sổ quote cũ: KHÔNG khớp được lệnh (retry nến sau)
 *   feed_deviation         — feed lệch quá ngưỡng: §100 "pause new trading", vị thế giữ nguyên
 *   feed_outage            — feed mất hẳn vài nến rồi quay lại: phải vẫn thoát được
 *   price_crash            — giá sập ngay sau khi vào lệnh: STOP_ATR phải bắn
 *   execution_outage       — "đứt" tầng thực thi (thiếu nonce hợp lệ) giữa cú sập: KHÔNG được khớp
 *                            khi chưa có permit; permit về -> thoát được
 *   interruption_mid_sequence — đứt chuỗi giữa chừng: cắt state, lưu JSON, chạy tiếp -> báo cáo
 *                            phải TRÙNG TỪNG BYTE với lần chạy liên tục (không trùng lệnh, không mất state)
 *
 * Hàm THUẦN + tất định: cùng (candles, tham số) -> cùng kết quả; không mạng, không đồng hồ.
 */
import type { Candle } from '../feeds/feed.js';
import type { GasParams } from '../paper/ledger.js';
import {
  backtestReportToJson,
  backtestStateFromJson,
  backtestStateToJson,
  memorySource,
  runBacktest,
  type BacktestBarContext,
  type BacktestBarControl,
  type BacktestConfig,
  type BacktestReport,
  type CountByCode,
  type EngineReasonCode,
  type InvariantViolation
} from './engine.js';

/** Kịch bản §104 (rút gọn) — danh sách ĐÓNG, test khoá. */
export const STRESS_SCENARIO_IDS = [
  'gas_spike',
  'spread_widen',
  'stale_quote',
  'feed_deviation',
  'feed_outage',
  'price_crash',
  'execution_outage',
  'interruption_mid_sequence'
] as const;

export type StressScenarioId = (typeof STRESS_SCENARIO_IDS)[number];

/** §63: hệ số sốt gas của kịch bản gas_spike (gas price ×20). */
export const STRESS_GAS_SPIKE_FACTOR = 20;
/** §61: chi phí quote hai chiều khi spread giãn (bps). */
export const STRESS_SPREAD_BPS = 300;
/** Chuỗi sập giá tương đối so với giá vào lệnh (×hệ số, bắt đầu từ nến kế tiếp). */
export const STRESS_CRASH_FACTORS: readonly number[] = [0.9, 0.88, 0.87, 0.9, 0.92, 0.9, 0.94, 0.97];
/** Cửa sổ lỗi (số nến) của các kịch bản quote/feed/execution. */
const WINDOW = 3;

export interface StressOptions {
  /** Chuỗi nến ĐÃ ĐÓNG cũ → mới, đủ ≥ 400 nến để tầng chiến lược được phép giao dịch (§100/§5148). */
  readonly candles: readonly Candle[];
  readonly startUsd: number;
  readonly entryQuoteCostBps: number;
  readonly gas: GasParams;
  readonly minOrderUsd?: number;
  readonly liveNotionalCapUsd?: number;
  /** Mặc định 100 để CÔ LẬP kịch bản khỏi trần tx/ngày (§169) — trần có test riêng ở engine. */
  readonly maxTxPerDay?: number;
  readonly timeframeMs?: number;
}

export interface StressInvariant {
  readonly id: string;
  readonly ok: boolean;
  readonly detail: string;
}

export interface StressViolation {
  readonly code: string;
  readonly barIndex: number;
  readonly detail: string;
}

export interface StressResult {
  readonly id: StressScenarioId;
  readonly title: string;
  /** Mô tả cú sốc đã áp (bằng chứng cấu hình, không phải văn xuôi). */
  readonly detail: string;
  /** Có mở được vị thế TRƯỚC cú sốc không (nến vào lệnh = `entryBarIndex`). */
  readonly positionOpened: boolean;
  readonly entryBarIndex: number | null;
  /** null = không có vị thế để thoát; false = có vị thế nhưng chưa thoát được trong cửa sổ. */
  readonly exitAchieved: boolean | null;
  readonly exitReason: string | null;
  readonly tradeCount: number;
  readonly ordersByReason: readonly CountByCode[];
  readonly rejectionsByCode: readonly CountByCode[];
  readonly invariants: readonly StressInvariant[];
  readonly violations: readonly StressViolation[];
  /** Chỉ có nghĩa với kịch bản đứt chuỗi: chạy tiếp == chạy liên tục (từng byte). */
  readonly restartEquivalent: boolean | null;
  /** Kết luận người đọc được: (a) thoát được không + mã lý do, (b) bất biến. */
  readonly conclusion: string;
  /** Báo cáo §102 đầy đủ của lần chạy kịch bản — audit. */
  readonly report: BacktestReport;
}

interface ScenarioSpec {
  readonly id: StressScenarioId;
  readonly title: string;
  /** true: dùng chuỗi biến thể sập giá (dựng từ nến vào lệnh). */
  readonly crashSeries: boolean;
  /** Van điều khiển môi trường, dựng quanh nến vào lệnh E (null = không điều khiển gì). */
  readonly control: ((entryBar: number, opts: StressOptions) => (ctx: BacktestBarContext) => BacktestBarControl) | null;
  readonly detail: (entryBar: number | null) => string;
}

const afterWindow = (entryBar: number): { from: number; to: number } => ({ from: entryBar + 1, to: entryBar + WINDOW });

const SCENARIOS: readonly ScenarioSpec[] = [
  {
    id: 'gas_spike',
    title: 'gas tăng vọt (§63)',
    crashSeries: false,
    control: (e, opts) => (ctx) => (ctx.barIndex > e ? { gas: scaleGas(opts.gas, STRESS_GAS_SPIKE_FACTOR) } : {}),
    detail: (e) => `gas price ×${String(STRESS_GAS_SPIKE_FACTOR)} từ nến ${String((e ?? 0) + 1)}`
  },
  {
    id: 'spread_widen',
    title: 'spread giãn (§61)',
    crashSeries: false,
    control: (e) => (ctx) =>
      ctx.barIndex > e ? { entryQuoteCostBps: STRESS_SPREAD_BPS, exitQuoteCostBps: STRESS_SPREAD_BPS } : {},
    detail: (e) => `entry/exit quote cost = ${String(STRESS_SPREAD_BPS)} bps từ nến ${String((e ?? 0) + 1)}`
  },
  {
    id: 'stale_quote',
    title: 'quote cũ (stale quote)',
    crashSeries: false,
    control: (e) => {
      const w = afterWindow(e);
      return (ctx) =>
        ctx.barIndex >= w.from && ctx.barIndex <= w.to
          ? { executionReady: false, executionReason: 'STALE_QUOTE' }
          : {};
    },
    detail: (e) => `cửa sổ STALE_QUOTE [${String((e ?? 0) + 1)}..${String((e ?? 0) + WINDOW)}] — không khớp lệnh`
  },
  {
    id: 'feed_deviation',
    title: 'feed lệch quá ngưỡng (§100)',
    crashSeries: false,
    control: (e) => {
      const w = afterWindow(e);
      return (ctx) => (ctx.barIndex >= w.from && ctx.barIndex <= w.to ? { skipReason: 'FEED_DEVIATION' } : {});
    },
    detail: (e) => `PAUSE [${String((e ?? 0) + 1)}..${String((e ?? 0) + WINDOW)}] vì feed lệch`
  },
  {
    id: 'feed_outage',
    title: 'feed mất hẳn (§100)',
    crashSeries: false,
    control: (e) => {
      const w = afterWindow(e);
      return (ctx) => (ctx.barIndex >= w.from && ctx.barIndex <= w.to ? { skipReason: 'FEED_UNAVAILABLE' } : {});
    },
    detail: (e) => `FEED_UNAVAILABLE [${String((e ?? 0) + 1)}..${String((e ?? 0) + WINDOW)}] rồi quay lại`
  },
  {
    id: 'price_crash',
    title: 'giá sập ngay sau khi vào lệnh',
    crashSeries: true,
    control: null,
    detail: () => `chuỗi sập ${STRESS_CRASH_FACTORS.map((f) => `×${String(f)}`).join(' -> ')} từ nến vào lệnh + 1`
  },
  {
    id: 'execution_outage',
    title: 'đứt tầng thực thi (thiếu nonce hợp lệ)',
    crashSeries: true,
    control: (e) => {
      const w = { from: e + 1, to: e + 2 };
      return (ctx) =>
        ctx.barIndex >= w.from && ctx.barIndex <= w.to
          ? { executionReady: false, executionReason: 'NONCE_NOT_READY' }
          : {};
    },
    detail: (e) => `NONCE/RPC không hợp lệ [${String((e ?? 0) + 1)}..${String((e ?? 0) + 2)}] GIỮA cú sập — cấm khớp`
  },
  {
    id: 'interruption_mid_sequence',
    title: 'đứt chuỗi giữa chừng (restart)',
    crashSeries: false,
    control: null,
    detail: (e) => `cắt tại nến ${String((e ?? 0) + 1)}: lưu state -> JSON -> chạy tiếp`
  }
];

/** Nhân hệ số sốt gas §63 — giữ nguyên units/ETH, chỉ dồn vào gas price (không bịa số mới). */
function scaleGas(g: GasParams, factor: number): GasParams {
  const price = typeof g.gasPriceWei === 'bigint' ? g.gasPriceWei * BigInt(factor) : g.gasPriceWei * factor;
  return { gasUnits: g.gasUnits, gasPriceWei: price, ethUsd: g.ethUsd };
}

function cfgFor(opts: StressOptions, series: readonly Candle[], over: Partial<BacktestConfig>): BacktestConfig {
  const base: BacktestConfig = {
    source: memorySource(series),
    startUsd: opts.startUsd,
    entryQuoteCostBps: opts.entryQuoteCostBps,
    gas: opts.gas,
    runId: 'stress',
    minOrderUsd: opts.minOrderUsd ?? 3,
    liveNotionalCapUsd: opts.liveNotionalCapUsd ?? 25,
    maxTxPerDay: opts.maxTxPerDay ?? 100,
    ...(opts.timeframeMs !== undefined ? { timeframeMs: opts.timeframeMs } : {})
  };
  return { ...base, ...over };
}

/** Nến vào lệnh đầu tiên (bằng chứng "vị thế đã mở TRƯỚC cú sốc"). */
export function firstFilledEntryBar(report: BacktestReport): number | null {
  const step = report.steps.find((s) => s.outcome === 'FILLED' && s.side === 'BUY');
  return step?.barIndex ?? null;
}

/** Nhân bản chuỗi nhưng THAY giá các nến sau `fromBar` theo hệ số so với giá vào lệnh. */
export function mutateAfter(candles: readonly Candle[], fromBar: number, factors: readonly number[]): Candle[] {
  const out = candles.map((c) => ({ ...c }));
  const anchor = candles[fromBar]?.close ?? Number.NaN;
  for (let k = 0; k < factors.length; k++) {
    const idx = fromBar + 1 + k;
    const target = out[idx];
    if (target === undefined || !Number.isFinite(anchor)) break;
    const close = anchor * (factors[k] ?? 1);
    const open = out[idx - 1]?.close ?? close;
    out[idx] = {
      ts: target.ts,
      open,
      high: Math.max(open, close) * 1.0005,
      low: Math.min(open, close) * 0.9995,
      close,
      volume: target.volume
    };
  }
  return out;
}

interface InvariantInput {
  readonly report: BacktestReport;
  readonly minOrderUsd: number;
  readonly duplicateAttempts: number;
}

function checkInvariants(i: InvariantInput): StressInvariant[] {
  const steps = i.report.steps;
  const emptySellIntents = steps.filter((s) => s.side === 'SELL' && s.amountInRaw <= 0n).length;
  const emptySellFills = steps.filter((s) => s.outcome === 'FILLED' && s.side === 'SELL' && s.amountInRaw <= 0n).length;
  const belowMinAttempts = steps.filter((s) => s.intentType === 'ENTRY' && s.orderUsd > 0 && s.orderUsd < i.minOrderUsd).length;
  const belowMinTrades = i.report.trades.filter((t) => t.notionalUsd < i.minOrderUsd).length;
  const filledWithoutPermit = steps.filter((s) => s.outcome === 'FILLED' && !s.executionReady).length;
  const structural = i.report.invariantViolations.length;

  return [
    {
      id: 'no_empty_sell',
      ok: emptySellIntents === 0 && emptySellFills === 0,
      detail: `${String(emptySellIntents)} lệnh SELL rỗng phát ra, ${String(emptySellFills)} khớp rỗng (sổ/ví phải chặn trước)`
    },
    {
      id: 'no_order_below_min_order',
      ok: belowMinAttempts === 0 && belowMinTrades === 0,
      detail: `MIN_ORDER_USD=${String(i.minOrderUsd)}; ${String(belowMinAttempts)} lệnh dưới sàn được phát, ${String(belowMinTrades)} khớp dưới sàn`
    },
    {
      id: 'no_exit_without_valid_permit',
      ok: filledWithoutPermit === 0,
      detail: `${String(filledWithoutPermit)} lệnh khớp khi tầng thực thi chưa sẵn sàng (nonce/RPC/quote cũ)`
    },
    {
      id: 'no_duplicate_swap',
      ok: i.duplicateAttempts === 0,
      detail: `${String(i.duplicateAttempts)} lần phát lại cùng intent bị chặn (DUPLICATE_INTENT)`
    },
    {
      id: 'no_state_corruption',
      ok: structural === 0,
      detail: `${String(structural)} vi phạm bất biến engine (desync sổ/runner, vốn âm, lệch P&L, SELL rỗng, khớp thiếu permit)`
    }
  ];
}

function makeConclusion(r: {
  readonly title: string;
  readonly positionOpened: boolean;
  readonly exitAchieved: boolean | null;
  readonly exitReason: string | null;
  readonly invariants: readonly StressInvariant[];
}): string {
  const bad = r.invariants.filter((x) => !x.ok).map((x) => x.id);
  const exitText = !r.positionOpened
    ? 'không có vị thế để thoát (chưa đủ điều kiện vào lệnh)'
    : r.exitAchieved === true
      ? `thoát được vị thế (${r.exitReason ?? 'không rõ mã'})`
      : 'CHƯA thoát được vị thế trong cửa sổ kịch bản';
  const invText = bad.length === 0 ? 'không vi phạm bất biến nào' : `VI PHẠM: ${bad.join(', ')}`;
  return `${r.title}: ${exitText} · ${invText}`;
}

function summarize(
  spec: ScenarioSpec,
  report: BacktestReport,
  entryBar: number | null,
  restartEquivalent: boolean | null
): StressResult {
  const entryTrades = entryBar === null ? [] : report.trades.filter((t) => t.entryBarIndex === entryBar);
  const positionOpened = entryBar !== null && report.steps.some((s) => s.barIndex === entryBar && s.outcome === 'FILLED' && s.side === 'BUY');
  const exitAchieved = entryBar === null ? null : entryTrades.length > 0;
  const exitReason = entryTrades[0]?.exitReason ?? null;
  const duplicates = report.rejectionsByCode.find((c) => c.code === 'DUPLICATE_INTENT')?.count ?? 0;
  const invariants = checkInvariants({ report, minOrderUsd: report.params.minOrderUsd, duplicateAttempts: duplicates });
  const violations: StressViolation[] = report.invariantViolations.map((v: InvariantViolation) => ({
    code: v.code,
    barIndex: v.barIndex,
    detail: v.detail
  }));

  return {
    id: spec.id,
    title: spec.title,
    detail: spec.detail(entryBar),
    positionOpened,
    entryBarIndex: entryBar,
    exitAchieved,
    exitReason,
    tradeCount: report.trades.length,
    ordersByReason: report.ordersByReason,
    rejectionsByCode: report.rejectionsByCode,
    invariants,
    violations,
    restartEquivalent,
    conclusion: makeConclusion({ title: spec.title, positionOpened, exitAchieved, exitReason, invariants }),
    report
  };
}

/** Kịch bản "đứt giữa chuỗi": chạy -> cắt -> lưu JSON -> khôi phục -> chạy tiếp; phải trùng liên tục. */
export function runInterruptionScenario(
  opts: StressOptions,
  series: readonly Candle[],
  entryBar: number | null
): StressResult {
  const spec = SCENARIOS.find((s) => s.id === 'interruption_mid_sequence');
  if (spec === undefined) throw new Error('thiếu kịch bản interruption_mid_sequence');
  const splitBar = (entryBar ?? 0) + 1;
  const seg1 = runBacktest(cfgFor(opts, series, { runId: 'stress', stopBarIndex: splitBar }));
  const saved = backtestStateToJson(seg1.state);
  const restored = backtestStateFromJson(saved);
  const seg2 = runBacktest(cfgFor(opts, series, { runId: 'stress', initial: restored }));
  const continuous = runBacktest(cfgFor(opts, series, { runId: 'stress' }));
  const equivalent = backtestReportToJson(seg2.report) === backtestReportToJson(continuous.report);
  const result = summarize(spec, seg2.report, entryBar, equivalent);
  return {
    ...result,
    detail: `${spec.detail(entryBar)}; state ${String(saved.length)} ký tự JSON${
      equivalent ? '; chạy tiếp TRÙNG từng byte với chạy liên tục' : '; LỆCH so với chạy liên tục'
    }`
  };
}

/**
 * Chạy TOÀN BỘ kịch bản §104 (rút gọn). Mỗi kịch bản: vào lệnh bình thường trước, rồi áp cú sốc
 * từ nến kế tiếp (nến vào lệnh KHÔNG bị đụng — chứng minh không look-ahead ngay trong stress).
 */
export function runStressScenarios(opts: StressOptions): readonly StressResult[] {
  const baseSeries = opts.candles;
  const baseline = runBacktest(cfgFor(opts, baseSeries, {}));
  const entryBar = firstFilledEntryBar(baseline.report);

  const results: StressResult[] = [];
  for (const spec of SCENARIOS) {
    if (spec.id === 'interruption_mid_sequence') {
      results.push(runInterruptionScenario(opts, baseSeries, entryBar));
      continue;
    }
    const series = spec.crashSeries && entryBar !== null ? mutateAfter(baseSeries, entryBar, STRESS_CRASH_FACTORS) : baseSeries;
    const control = spec.control === null || entryBar === null ? null : spec.control(entryBar, opts);
    const over: Partial<BacktestConfig> = control !== null ? { barControl: control } : {};
    const out = runBacktest(cfgFor(opts, series, over));
    results.push(summarize(spec, out.report, entryBar, null));
  }
  return results;
}

/** Mã lý do engine §108 mà stress dùng cho các cửa sổ "chưa sẵn sàng" — test khoá danh sách. */
export const STRESS_ENGINE_REASONS: readonly EngineReasonCode[] = ['EXECUTION_NOT_READY', 'STALE_QUOTE', 'NONCE_NOT_READY'];
