/**
 * Ma trận cổng §68 + các cổng riêng lẻ. Hàm THUẦN: mọi thứ cần thiết truyền vào qua `GateCtx`.
 * Không đọc mạng, không đọc DB -> test được tất cả các nhánh.
 *
 * Dưới E1, hai cổng liên quan tới API đổi nguồn nhưng KHÔNG đổi ý nghĩa:
 *  - quoteValid: quote tươi từ QuoterV2 cho ĐÚNG một pool V3
 *  - routeValid: pool tồn tại và liquidity > 0
 */
import type { Address } from '../chain/types.js';

export type IntentType = 'ENTRY' | 'TARGET_EXIT' | 'TRAIL_EXIT' | 'PROTECTIVE_EXIT';
export type Side = 'BUY' | 'SELL';

export interface GateInput {
  readonly intentType: IntentType;
  readonly side: Side;
  readonly amountInRaw: bigint;
  /** Dữ liệu quote đã chọn (từ adapter local). */
  readonly quote: {
    readonly pool: Address;
    readonly fee: number;
    readonly amountOut: bigint;
    readonly gasEstimate: bigint;
    readonly ageMs: number;
    readonly liquidity: bigint;
    readonly priceImpactBps: number;
    readonly feedQuoteDeviationBps: number;
  } | null;
  readonly tokensAllowed: boolean;
  readonly targetInAllowlist: boolean;
  readonly valueZero: boolean;
  readonly gas: { readonly ready: boolean };
  /** Chi phí gas của lệnh này tính theo bps của notional (tính ở tầng trên, KHÔNG hardcode giá trong gate). */
  readonly gasCostBps: number;
  readonly slippage: { readonly requestedBps: number; readonly maxBps: number };
  readonly simulation: { readonly attempted: boolean; readonly ok: boolean };
  readonly duplicate: boolean;
  readonly pendingTx: boolean;
  readonly risk: { readonly breakerActive: boolean; readonly breakerClass: 'INTEGRITY' | 'OPERATIONAL' | null; readonly dailyLossBreached: boolean; readonly cooldownActive: boolean };
  readonly regimeAllowed: boolean;
  readonly capital: { readonly deployableUsd: number; readonly notionalUsd: number; readonly minOrderUsd: number; readonly minViableUsd: number };
  readonly inventory: { readonly enough: boolean };
  readonly economics: { readonly requiredTargetBps: number; readonly plannedTargetBps: number; readonly valid: boolean };
  readonly exitReadiness: { readonly ready: boolean };
  readonly limits: {
    readonly maxQuoteAgeMs: number;
    readonly maxPriceImpactBps: number;
    readonly maxFeedDeviationBps: number;
    readonly maxGasBpsOfNotional: number;
    readonly minNetProfitBps: number;
    /**
     * Part D (spec dòng 5127): trần impact ĐÃ NHÂN SẴN cho lệnh PROTECTIVE_EXIT
     * (= MAX_PRICE_IMPACT_BPS x PROTECTIVE_PRICE_IMPACT_MULT) — tầng gọi tính, gate chỉ tiêu thụ.
     */
    readonly maxPriceImpactBpsProtective: number;
    /**
     * Part D (spec dòng 5128): trần lệch feed ĐÃ NHÂN SẴN cho lệnh PROTECTIVE_EXIT
     * (= MAX_FEED_QUOTE_DEVIATION_BPS x PROTECTIVE_FEED_DEVIATION_MULT, "cap x3").
     */
    readonly maxFeedDeviationBpsProtective: number;
  };
}

export interface GateVerdict {
  readonly ok: boolean;
  readonly code: string | null;
  readonly detail: string;
}

const OK: GateVerdict = { ok: true, code: null, detail: '' };
const no = (code: string, detail: string): GateVerdict => ({ ok: false, code, detail });

/** Cổng dùng chung cho MỌI loại intent. */
export const commonGates: Readonly<Record<string, (c: GateInput) => GateVerdict>> = {
  validData: (c) =>
    c.amountInRaw > 0n ? OK : no('INVALID_INTENT', 'amountIn phải > 0'),
  quoteValid: (c) => {
    if (!c.quote) return no('QUOTE_ERROR', 'chưa có quote');
    if (c.quote.ageMs > c.limits.maxQuoteAgeMs) {
      return no('STALE_QUOTE', `tuổi quote ${c.quote.ageMs}ms > ${c.limits.maxQuoteAgeMs}ms`);
    }
    if (c.quote.amountOut <= 0n) return no('QUOTE_ERROR', 'amountOut = 0');
    return OK;
  },
  routeValid: (c) => {
    if (!c.quote) return no('NO_POOL', 'chưa chọn được pool');
    if (c.quote.liquidity === 0n) return no('ZERO_LIQUIDITY', `pool ${c.quote.pool} liquidity = 0`);
    return OK;
  },
  tokenAllowed: (c) => (c.tokensAllowed ? OK : no('TOKEN_NOT_ALLOWED', 'token không nằm trong allowlist')),
  gasAllowed: (c) => {
    if (!c.gas.ready) return no('GAS_STARVED', 'dự trữ gas không đủ');
    return c.gasCostBps <= c.limits.maxGasBpsOfNotional
      ? OK
      : no('GAS_TOO_EXPENSIVE', `gas ${c.gasCostBps.toFixed(0)} bps > trần ${c.limits.maxGasBpsOfNotional} bps`);
  },
  liquidityValid: (c) => {
    if (!c.quote) return no('NO_POOL', 'chưa có pool');
    return c.quote.liquidity > 0n ? OK : no('ZERO_LIQUIDITY', 'pool rỗng');
  },
  priceImpactValid: (c) => {
    if (!c.quote) return no('QUOTE_ERROR', 'chưa có quote');
    // Part D (spec dòng 5127): PROTECTIVE được NỚI trần x PROTECTIVE_PRICE_IMPACT_MULT (trần đã nhân sẵn
    // ở tầng gọi — gate thuần); ENTRY/TARGET/TRAIL giữ trần đầy đủ.
    const cap = c.intentType === 'PROTECTIVE_EXIT' ? c.limits.maxPriceImpactBpsProtective : c.limits.maxPriceImpactBps;
    return c.quote.priceImpactBps <= cap
      ? OK
      : no('PRICE_IMPACT_TOO_HIGH', `${c.quote.priceImpactBps.toFixed(1)} bps > ${cap} bps`);
  },
  slippageValid: (c) =>
    c.slippage.requestedBps <= c.slippage.maxBps
      ? OK
      : no('SLIPPAGE_TOO_HIGH', `${c.slippage.requestedBps} bps > ${c.slippage.maxBps} bps`),
  feedQuoteDeviationValid: (c) => {
    if (!c.quote) return no('QUOTE_ERROR', 'chưa có quote');
    // Part D (spec dòng 5128): PROTECTIVE dùng trần nới ("cap x3", đã nhân sẵn ở tầng gọi); vượt trần
    // nới vẫn trả FEED_QUOTE_DEVIATION — tầng thực thi retry có backoff + alert, KHÔNG bỏ im lặng.
    const cap = c.intentType === 'PROTECTIVE_EXIT' ? c.limits.maxFeedDeviationBpsProtective : c.limits.maxFeedDeviationBps;
    return c.quote.feedQuoteDeviationBps <= cap
      ? OK
      : no('FEED_QUOTE_DEVIATION', `${c.quote.feedQuoteDeviationBps.toFixed(1)} bps > ${cap} bps`);
  },
  simulationSuccess: (c) => {
    if (!c.simulation.attempted) return no('SIMULATION_NOT_RUN', 'chưa mô phỏng');
    return c.simulation.ok ? OK : no('SIMULATION_FAILED', 'mô phỏng thất bại');
  },
  noDuplicate: (c) => (c.duplicate ? no('DUPLICATE_INTENT', 'intentId đã chạy') : OK),
  noPendingTx: (c) => (c.pendingTx ? no('PENDING_TX_EXISTS', 'đang có giao dịch chưa giải quyết') : OK),
  targetAllowed: (c) => (c.targetInAllowlist ? OK : no('TARGET_NOT_ALLOWED', 'đích không nằm trong allowlist')),
  valueZero: (c) => (c.valueZero ? OK : no('VALUE_NOT_ZERO', 'value phải bằng 0 (§72)'))
};

/**
 * "Còn ETH trả phí không" — TÁCH khỏi trần bps (`gasAllowed`).
 * Lệnh thoát không bị chặn vì gas ĐẮT, nhưng phải biết khi mình không trả nổi phí:
 * mã lý do `GAS_STARVED` phải nói đúng sự thật, chứ không phải im lặng rồi thất bại ở tầng broadcast.
 */
export const gasReserveOk = (c: GateInput): GateVerdict =>
  c.gas.ready ? OK : no('GAS_STARVED', 'dự trữ gas không đủ để trả phí — không thể thoát vị thế');

/**
 * Danh sách cổng cho TRAIL/PROTECTIVE exit: giữ NGUYÊN bộ cổng chung — Part D (dòng 5125-5128)
 * áp cả impact + lệch feed cho MỌI loại thoát — chỉ thay `gasAllowed` (trần bps của gas)
 * bằng `gasReserveOk`: lệnh thoát không bị chặn vì gas ĐẮT, nhưng vẫn phải biết khi hết ETH trả phí.
 * PROTECTIVE không hề bị BỎ cổng impact/feed — chỉ được NỚI trần x hệ số (chọn trong
 * `priceImpactValid`/`feedQuoteDeviationValid` theo `intentType`); TRAIL giữ trần đầy đủ.
 * GIỮ `quoteValid` (STALE_QUOTE) và `simulationSuccess`: một tx chắc chắn revert thì không phải "thoát".
 */
const exitGateList: readonly (readonly [string, (c: GateInput) => GateVerdict])[] = Object.entries(
  commonGates
).map(([name, fn]) => (name === 'gasAllowed' ? (['gasReserveOk', gasReserveOk] as const) : ([name, fn] as const)));

/** Cổng chỉ áp cho ENTRY. */
export const entryGates: Readonly<Record<string, (c: GateInput) => GateVerdict>> = {
  regimeAllowed: (c) => (c.regimeAllowed ? OK : no('REGIME_BLOCKED', 'regime không cho phép mở lệnh')),
  capitalAllowed: (c) =>
    c.capital.deployableUsd >= c.capital.minViableUsd
      ? OK
      : no('CAPITAL_TOO_LOW', `vốn ${c.capital.deployableUsd} < ${c.capital.minViableUsd}`),
  inventoryAllowed: (c) => (c.inventory.enough ? OK : no('INSUFFICIENT_INVENTORY', 'tồn kho không đủ cho lệnh này')),
  riskAllowed: (c) => {
    // §108: phải nói ĐÚNG nguyên nhân, không nói chung chung.
    if (c.risk.dailyLossBreached) return no('DAILY_LOSS_LIMIT', 'đã chạm hạn mức lỗ ngày');
    if (c.risk.cooldownActive) return no('COOLDOWN', 'đang trong thời gian chờ sau lệnh thua');
    if (c.risk.breakerActive && c.risk.breakerClass === 'OPERATIONAL') {
      return no('CIRCUIT_BREAKER', 'breaker vận hành đang bật (drawdown/chuỗi thua)');
    }
    return OK;
  },
  economicsValid: (c) =>
    c.economics.valid && c.economics.plannedTargetBps >= c.economics.requiredTargetBps
      ? OK
      : no(
          'INSUFFICIENT_ECONOMIC_EDGE',
          `cần ${c.economics.requiredTargetBps.toFixed(0)} bps, kế hoạch ${c.economics.plannedTargetBps.toFixed(0)} bps${c.economics.valid ? '' : ' (kinh tế không hợp lệ)'}`
        ),
  exitReadiness: (c) => (c.exitReadiness.ready ? OK : no('EXIT_NOT_READY', 'chưa bảo đảm thoát được vị thế')),
  noCircuitBreaker: (c) => (c.risk.breakerActive ? no('CIRCUIT_BREAKER', 'circuit breaker đang bật') : OK)
};

/**
 * Ma trận §68. Thứ tự cổng trong mảng = thứ tự kiểm; lần từ chối ĐẦU TIÊN thắng
 * (và được ghi lại, không dừng im lặng).
 */
export function gatesFor(intentType: IntentType): readonly (readonly [string, (c: GateInput) => GateVerdict])[] {
  const common = Object.entries(commonGates);
  switch (intentType) {
    case 'ENTRY':
      return [...common, ...Object.entries(entryGates)];
    case 'TARGET_EXIT':
      // chỉ thêm cổng kinh tế (chốt lời chủ động vẫn phải có lãi).
      // Hàng `Circuit breaker` của TARGET (Part D dòng 5144) nằm ở khối cuối `runGates`:
      // INTEGRITY chặn, OPERATIONAL KHÔNG chặn (B4 FIX — trước đây bị chặn oan).
      return [...common, ['economicsValid', entryGates['economicsValid'] as (c: GateInput) => GateVerdict]];
    case 'TRAIL_EXIT':
    case 'PROTECTIVE_EXIT':
      // KHÔNG cổng kinh tế/regime/hạn mức lỗ ngày: một vị thế đang lỗ vẫn phải thoát được (Part D).
      // Impact/lệch feed: KHÔNG bỏ — PROTECTIVE nới trần x hệ số, TRAIL giữ trần đầy đủ (dòng 5127-5128);
      // gas chỉ giữ "còn ETH trả phí không" (gasReserveOk), không áp trần bps của gas.
      // Chỉ cổng toàn vẹn (INTEGRITY) mới chặn được (xử lý ở cuối runGates).
      return exitGateList;
  }
}

/** Giai đoạn chạy cổng: 'preliminary' (bước 9, chưa mô phỏng) | 'final' (bước 18, đã mô phỏng). */
export type GatePhase = 'preliminary' | 'final';

/** Cổng phụ thuộc kết quả mô phỏng -> chỉ áp ở lần kiểm CUỐI (bước 18). */
const SIMULATION_DEPENDENT = new Set(['simulationSuccess']);

export interface GateRunResult {
  readonly ok: boolean;
  readonly failed: readonly GateVerdict[];
  readonly passed: readonly string[];
}

export function runGates(intentType: IntentType, ctx: GateInput, phase: GatePhase = 'final'): GateRunResult {
  const failed: GateVerdict[] = [];
  const passed: string[] = [];
  for (const [name, fn] of gatesFor(intentType)) {
    if (phase === 'preliminary' && SIMULATION_DEPENDENT.has(name)) continue;
    const v = fn(ctx);
    if (v.ok) passed.push(name);
    else failed.push({ ...v, detail: `${name}: ${v.detail}` });
  }
  // Part D dòng 5144 (hàng `Circuit breaker`, cột TARGET/TRAIL/PROTECTIVE): lớp **INTEGRITY** chặn CẢ BA loại
  // thoát (*"INTEGRITY class blocks"*, §89 dòng 2657-2660) — và phải chặn NGAY Ở CỔNG (trước bước approve/ký/
  // phát), không phải chờ tới lần kiểm cuối của pipeline. Lớp **OPERATIONAL** KHÔNG chặn loại nào trong ba
  // (*"OPERATIONAL class allows with valid quote + simulation"*; chỉ ENTRY bị chặn — xử ở `riskAllowed`).
  // B4 FIX (P7): bổ sung TARGET_EXIT vào hàng này; đồng thời `breakerBlocks` (breaker.ts) thôi chặn TARGET ở
  // lớp OPERATIONAL ⇒ kết quả khớp đúng ma trận, không nới bất kỳ cổng nào khác.
  const integrityBlocksExits =
    intentType !== 'ENTRY' &&
    ctx.risk.breakerClass === 'INTEGRITY' &&
    ctx.risk.breakerActive;
  if (integrityBlocksExits) {
    // Breaker toàn vẹn chặn được cả lệnh thoát -> phải có MÃ LÝ DO để tầng trên ghi log/alert.
    failed.push({
      ok: false,
      code: 'CIRCUIT_BREAKER_INTEGRITY',
      detail: 'breaker toàn vẹn (INTEGRITY) đang bật: chặn tất cả, kể cả lệnh thoát'
    });
  }
  return { ok: failed.length === 0, failed, passed };
}
