/**
 * P8-5 — KHỐI "THỊ TRƯỜNG" của dashboard theo **SPEC 10 mục** (`build/p9/DASHBOARD_SPEC.md`, 15/10):
 * độ trễ · pool hiện tại · giá tham chiếu + giá từng nguồn · khối lượng 24h · TVL/thanh khoản pool
 * (spot) · chi tiết một lệnh swap — TẤT CẢ đọc **CHỈ-ĐỌC** (ví read-only + feed công khai + `eth_call`).
 *
 * Vì sao file này tồn tại (thay vì nhét vào `sources.ts`): mọi con số phải **đo được** và **giải thích
 * được**. Ở đây là các hàm có đầu vào tường minh ⇒ test tiêm được (không cần mạng) và khẳng định
 * được *từng* con số, đúng lối `stopReason`/`buildStatus` của P8-1.
 *
 * Bất biến (đều được test khoá):
 *  - **KHÔNG ký, KHÔNG phát**: đường duy nhất chạm chain ở đây là `eth_call` (`call`/`simulate`).
 *  - **KHÔNG bịa số**: kênh không đo được ⇒ `ms = null` + lý do (KHÔNG hiện `0`); pool không chọn
 *    được ⇒ mã lý do (`NO_POOL`/`ZERO_LIQUIDITY`); trường không có nguồn ⇒ `null` + `note`.
 *  - **MỘT mô hình chi phí** (§61/§63): chi tiết swap lấy giá từ QUOTE (`entryQuoteCostBps`), gas từ
 *    `chain/gas.ts` (`swapCostUsd` = quote + overhead tx + L1) và ngưỡng từ `strategy/economics.ts`
 *    (`roundTripCostBps`/`requiredTargetBps`) — KHÔNG tự ráp lại thành bản thứ hai (không đếm trùng).
 *  - **MỘT nguồn danh tính**: địa chỉ factory/quoter/router lấy từ `config/allowlist.arbitrum.json`
 *    (Rule 5/§171), trừ địa chỉ factory + precompile ArbGasInfo — hai hằng số của CHAIN, khai tại đây
 *    kèm test đối chiếu với `src/cli/paper.ts` và `src/runner/paperRunner.ts` để không lệch.
 */
import { decodeAbiParameters, encodeFunctionData, getAddress } from 'viem';
import type { Address, ChainReader, TokenSpec } from '../chain/types.js';
import { L1_GAS_UNITS_PER_SWAP, gasPerSwapUsd, l1FeeUsd, swapCostUsd } from '../chain/gas.js';
import { feedsAgree, deviationBps, type Candle, type FeedTick } from '../feeds/feed.js';
import { computeFeatures } from '../strategy/features.js';
import { gasBpsOfNotional, requiredTargetBps, roundTripCostBps } from '../strategy/economics.js';
import { spacingBps, type GridConfig } from '../strategy/grid.js';
import { computeAmountOutMinimum } from '../uniswap/encode.js';
import { V3_FACTORY_ABI, V3_POOL_ABI, ZERO_ADDRESS } from '../uniswap/abis.js';
import {
  execPriceStr,
  pickBestQuoteNet,
  quoteCostBps,
  quoteSingle,
  type BestQuote,
  type QuoteSet,
  type TierQuote,
  type TierRejection
} from '../uniswap/quoter.js';
import type {
  LatencyPayload,
  LatencyReading,
  LiquidityPayload,
  MarketPayload,
  PoolCandidate,
  PoolPayload,
  PricesPayload,
  SourcePrice,
  SwapDetailPayload,
  Volume24hPayload
} from './types.js';

/* ─────────────────────────── hằng số của CHAIN (đối chiếu bằng test) ─────────────────────────── */

/**
 * `UniswapV3Factory` canonical — GIỐNG NHAU trên Arbitrum One và mainnet. Khai lại ở đây (thay vì
 * import `src/cli/paper.ts`) vì dashboard không được kéo cả tầng CLI vào tiến trình đọc; test
 * `dashboard.market.test.ts` đối chiếu hằng số này với `V3_FACTORY_ADDRESS` của paper.ts ⇒ lệch là ĐỎ.
 * (NỢ đã ghi từ P7: địa chỉ này phải vào allowlist theo §171/Rule 5 — lượt này `config/**` ngoài vùng sửa.)
 */
export const V3_FACTORY_ADDRESS: Address = '0x1F98431c8aD98523631AE4a59f267346ea31F984';

/** Precompile ArbGasInfo của Arbitrum Nitro (chỉ ĐỌC L1 base fee). Đối chiếu ở test với paperRunner. */
export const ARB_GAS_INFO_ADDRESS: Address = '0x000000000000000000000000000000000000006c';

/** `ArbGasInfo.getL1BaseFeeEstimate()` — selector đo thật ở `build/probe/probe_l1_fee2.mjs`. */
export const GET_L1_BASE_FEE_ESTIMATE_SELECTOR = '0xf5d6ded7';

/** Khung nến dùng cho khối KL24h + ATR% (nến 1H ĐÃ ĐÓNG — §6 của spec). */
export const VOLUME_TIMEFRAME = '1H' as const;
/** Số nến 1H đã đóng dùng cho đối chiếu/ATR (≥ `GRID_CENTER_WINDOW` để kế hoạch lưới có nghĩa). */
export const VOLUME_BARS = 96;
/** Cửa sổ KL24h theo GIỜ — spec §6: "cộng volume 24 nến 1H đã đóng". */
export const VOLUME_WINDOW_HOURS = 24;

export const MARKET_PRICES_SOURCE = 'feed công khai 2 nguồn: OKX ticker + Kraken ticker (§114)';
export const MARKET_POOL_SOURCE =
  'chain chỉ-đọc: V3Factory.getPool + pool.liquidity() + QuoterV2.quoteExactInputSingle + pickBestQuoteNet (§61)';
export const MARKET_LATENCY_SOURCE = 'đo TRỰC TIẾP trong tiến trình dashboard (một mẫu mỗi lần thăm dò)';
export const MARKET_LIQUIDITY_SOURCE = 'chain chỉ-đọc: pool.liquidity() + ERC20.balanceOf(pool) 2 bên + slot0';
export const MARKET_SWAP_SOURCE =
  'quote Thật (QuoterV2) + mô hình gas §63 (chain/gas.ts) + ngưỡng §61 (strategy/economics.ts) + config .env';
export const MARKET_VOLUME_SOURCE = 'nến 1H ĐÃ ĐÓNG (OKX là chuẩn, Kraken đối chiếu §114) + SQLite chỉ-đọc (bảng txs/cycles)';

/** Khai báo cách chọn pool ĐANG dùng — chữ ký của `pickBestQuoteNet` (không phải một mô hình mới). */
export const POOL_PICK_EXPLAIN =
  'chọn theo GIÁ TRỊ RÒNG = amountOut − chi phí gas của chính quote đó (pickBestQuoteNet), bằng nhau thì fee thấp hơn';

/* ─────────────────────────── thời gian đo ─────────────────────────── */

export interface Timed<T> {
  readonly value: T | null;
  readonly reading: LatencyReading;
}

/**
 * Đo MỘT lần gọi (ms) và KHÔNG bao giờ trả `0` cho "không đo được":
 *  - lỗi ⇒ `{ ms: null, reason: '<label>: <ErrorName>' }`;
 *  - đồng hồ không nhích (`0` ms) ⇒ `{ ms: null, reason: '<label>: 0 ms (dưới độ phân giải đồng hồ)' }`
 *    — spec §1 cấm hiện `0`; `0` thật và "chưa đo" không phân biệt được ở độ phân giải ms nên
 *    ta KHÔNG kết luận, thay vì in một con số có thể là giả.
 */
export async function timed<T>(
  label: string,
  fn: () => Promise<T>,
  nowMs: () => number
): Promise<Timed<T>> {
  const t0 = nowMs();
  try {
    const value = await fn();
    const ms = nowMs() - t0;
    if (!Number.isFinite(ms) || ms <= 0) {
      return { value, reading: { ms: null, reason: `${label}: 0 ms (dưới độ phân giải đồng hồ)` } };
    }
    return { value, reading: { ms: Math.round(ms), reason: null } };
  } catch (err) {
    return { value: null, reading: { ms: null, reason: `${label}: ${(err as Error).name}` } };
  }
}

/* ─────────────────────────── vòng quote (dùng chung logic với paper.ts) ─────────────────────────── */

export interface QuoteRoundInput {
  readonly reader: ChainReader;
  readonly feeTiers: readonly number[];
  readonly quoter: string;
  readonly tokenIn: TokenSpec;
  readonly tokenOut: TokenSpec;
  readonly amountInRaw: bigint;
  readonly side: string;
  /** Mid ĐỒNG THUẬN quy về ĐƠN VỊ của quote (tokenOut trên 1 tokenIn). */
  readonly midExecPrice: number;
  readonly gasPriceWei: bigint;
  readonly ethUsd: number;
  /** Giá USD của 1 đơn vị tokenOut — thiếu ⇒ `pickBestQuoteNet` không chạy được (KHÔNG đoán). */
  readonly outTokenUsdPerUnit: number | undefined;
  /** `now()` tại lúc bắt đầu vòng quote (tính `ageMs` = tuổi quote). */
  readonly startedAtMs: number;
  /**
   * ĐỒNG HỒ đọc SAU khi vòng quote xong (không phải một con số chốt trước) — nhờ vậy `ageMs` là **thời lượng
   * thật của vòng quote** (đo thật: cả vòng ~2.9 s ⇒ tuổi quote ~2.9 s, KHÔNG phải `0`), đúng nghĩa
   * "tuổi của quote" mà cổng `STALE_QUOTE` dùng, và khớp cách `src/cli/paper.ts` tính (`now() - startedAt`).
   */
  readonly nowMs: () => number;
}

export interface QuoteRoundResult {
  readonly quotes: readonly TierQuote[];
  readonly rejected: readonly TierRejection[];
  readonly pools: ReadonlyMap<number, Address>;
  readonly liquidityByFee: ReadonlyMap<number, bigint>;
  readonly best: BestQuote | null;
  readonly netScored: readonly { readonly fee: number; readonly amountOut: bigint; readonly netOut: bigint; readonly gasCostUsd: number; readonly execPrice: string }[];
  /** Chi phí giá so với mid (bps, CÓ DẤU theo chiều) — `quoteCostBps` của §61, không phải mô hình mới. */
  readonly costBps: number | null;
  readonly deviationBps: number | null;
  readonly priceImpactBps: number | null;
  readonly reasonCode: string | null;
  readonly reason: string | null;
  /** Tuổi quote (ms) — §166 `QUOTE_AGE`, thứ cổng `STALE_QUOTE` dùng. */
  readonly ageMs: number;
}

/** 1 fee tier: `getPool` → `liquidity()` → `quoteExactInputSingle`. Cùng thứ tự và cùng mã lỗi như `paper.ts`. */
async function quoteFeeTier(
  i: QuoteRoundInput,
  fee: number,
  quotes: TierQuote[],
  rejected: TierRejection[],
  pools: Map<number, Address>,
  liquidityByFee: Map<number, bigint>
): Promise<void> {
  let pool: Address;
  try {
    const raw = await i.reader.call(
      V3_FACTORY_ADDRESS,
      encodeFunctionData({ abi: V3_FACTORY_ABI, functionName: 'getPool', args: [i.tokenIn.address, i.tokenOut.address, fee] })
    );
    pool = getAddress(`0x${raw.slice(-40)}`);
  } catch (err) {
    rejected.push({ fee, reason: 'NO_POOL', detail: `getPool lỗi: ${(err as Error).name}` });
    return;
  }
  if (pool === ZERO_ADDRESS) {
    rejected.push({ fee, reason: 'NO_POOL', detail: 'factory không có pool cho (tokenIn, tokenOut, fee)' });
    return;
  }
  pools.set(fee, pool);
  try {
    const liqRaw = await i.reader.call(pool, encodeFunctionData({ abi: V3_POOL_ABI, functionName: 'liquidity' }));
    const liquidity = decodeAbiParameters([{ type: 'uint128' }], liqRaw as `0x${string}`)[0] as bigint;
    if (liquidity === 0n) {
      rejected.push({ fee, reason: 'ZERO_LIQUIDITY', detail: `${pool} liquidity=0` });
      return;
    }
    liquidityByFee.set(fee, liquidity);
    const q = await quoteSingle(i.reader, i.quoter, i.tokenIn.address, i.tokenOut.address, fee, i.amountInRaw);
    quotes.push({ fee, pool, amountIn: i.amountInRaw, amountOut: q.amountOut, gasEstimate: q.gasEstimate, ticksCrossed: q.ticksCrossed });
  } catch (err) {
    rejected.push({ fee, reason: 'QUOTE_REVERTED', detail: (err as Error).message.slice(0, 120) });
  }
}

/**
 * MỘT vòng quote đầy đủ qua MỌI fee tier của `config.execution.feeTiers`, rồi chọn pool theo
 * `pickBestQuoteNet` (net sau gas). Không bao giờ ném: hỏng ⇒ `reasonCode` + `reason`.
 */
export async function quoteRound(i: QuoteRoundInput): Promise<QuoteRoundResult> {
  const quotes: TierQuote[] = [];
  const rejected: TierRejection[] = [];
  const pools = new Map<number, Address>();
  const liquidityByFee = new Map<number, bigint>();
  for (const fee of i.feeTiers) {
    await quoteFeeTier(i, fee, quotes, rejected, pools, liquidityByFee);
  }
  const ageMs = Math.max(0, i.nowMs() - i.startedAtMs);
  const set: QuoteSet = { tokenIn: i.tokenIn, tokenOut: i.tokenOut, quotes, rejected };

  const noQuoteReason = (): { code: string; reason: string } => {
    const zero = rejected.find((r) => r.reason === 'ZERO_LIQUIDITY');
    if (zero !== undefined) return { code: 'ZERO_LIQUIDITY', reason: `liquidity()=0 ở fee ${zero.fee} (${zero.detail})` };
    const noPool = rejected.find((r) => r.reason === 'NO_POOL');
    if (noPool !== undefined) return { code: 'NO_POOL', reason: `không pool nào dùng được (fee ${noPool.fee}: ${noPool.detail})` };
    const reverted = rejected[0];
    if (reverted !== undefined) return { code: reverted.reason, reason: `fee ${reverted.fee}: ${reverted.detail}` };
    return { code: 'QUOTE_ERROR', reason: 'không fee tier nào được cấu hình để hỏi (config execution.feeTiers)' };
  };

  if (quotes.length === 0) {
    const r = noQuoteReason();
    return {
      quotes, rejected, pools, liquidityByFee, best: null, netScored: [],
      costBps: null, deviationBps: null, priceImpactBps: null,
      reasonCode: r.code, reason: r.reason, ageMs
    };
  }
  if (i.outTokenUsdPerUnit === undefined || !(i.outTokenUsdPerUnit > 0)) {
    return {
      quotes, rejected, pools, liquidityByFee, best: null, netScored: [],
      costBps: null, deviationBps: null, priceImpactBps: null,
      reasonCode: 'QUOTE_ERROR', reason: 'thiếu giá USD của tokenOut ⇒ không chọn được pool theo net sau gas (KHÔNG đoán)', ageMs
    };
  }

  // `netOut` = amountOut − chi phí gas quy về tokenOut. GIỐNG `pickBestQuoteNet` (cùng công thức gas).
  const netScored = quotes
    .map((q) => {
      const usd = gasPerSwapUsd(q.gasEstimate, i.gasPriceWei, i.ethUsd);
      const gasInOutUnits =
        i.outTokenUsdPerUnit !== undefined && i.outTokenUsdPerUnit > 0
          ? BigInt(Math.round((usd / i.outTokenUsdPerUnit) * 10 ** i.tokenOut.decimals))
          : 0n;
      return {
        fee: q.fee,
        amountOut: q.amountOut,
        netOut: q.amountOut > gasInOutUnits ? q.amountOut - gasInOutUnits : 0n,
        gasCostUsd: usd,
        execPrice: execPriceOf(i.tokenIn.decimals, i.tokenOut.decimals, q.amountIn, q.amountOut)
      };
    })
    .sort((a, b) => (a.netOut === b.netOut ? a.fee - b.fee : a.netOut > b.netOut ? -1 : 1));

  const best = pickBestQuoteNet(set, { gasPriceWei: i.gasPriceWei, ethUsd: i.ethUsd, outTokenUsdPerUnit: i.outTokenUsdPerUnit });
  if (best === null) {
    const r = noQuoteReason();
    return {
      quotes, rejected, pools, liquidityByFee, best: null, netScored,
      costBps: null, deviationBps: null, priceImpactBps: null, reasonCode: r.code, reason: r.reason, ageMs
    };
  }
  const costBps = i.side === 'BUY' ? quoteCostBps(best.execPrice, i.midExecPrice) : -quoteCostBps(best.execPrice, i.midExecPrice);
  if (!Number.isFinite(costBps)) {
    return {
      quotes, rejected, pools, liquidityByFee, best, netScored,
      costBps: null, deviationBps: null, priceImpactBps: null,
      reasonCode: 'QUOTE_ERROR', reason: 'giá thực thi không quy được (mid/quote vô nghĩa)', ageMs
    };
  }
  const deviation = Math.abs(costBps);
  return {
    quotes,
    rejected,
    pools,
    liquidityByFee,
    best,
    netScored,
    costBps,
    deviationBps: deviation,
    // §61 (như `paper.ts`): impact = |cost so với mid| − nửa phí pool.
    priceImpactBps: Math.max(0, deviation - best.fee / 100 / 2),
    reasonCode: null,
    reason: null,
    ageMs
  };
}

/**
 * Giá thực thi dạng chuỗi — dùng LẠI `execPriceStr` của `quoter.ts` (MỘT nguồn duy nhất; trước đây
 * bản nháp của file này chép lại hàm đó, test đối chiếu đã bắt được ⇒ nay import thẳng).
 */
export const execPriceOf = execPriceStr;

/* ─────────────────────────── các khối dựng payload (THUẦN) ─────────────────────────── */

/**
 * Một số ĐO ĐƯỢC theo ms: `0` (hoặc không hữu hạn) nghĩa là **dưới độ phân giải đồng hồ** ⇒ trả `null`
 * để UI in `—` + lý do. Luật §1 của spec: KHÔNG hiện `0` — `0` thật và "chưa đo" không phân biệt được.
 */
export function measurableMsOf(value: number | null): number | null {
  return value !== null && Number.isFinite(value) && value > 0 ? Math.round(value) : null;
}

/** §2 — vì sao pool NÀY được chọn: xếp hạng net + chênh net so với pool kế tiếp (bps). */
export function buildPoolPayload(p: {
  readonly round: QuoteRoundResult;
  readonly side: string;
  readonly tokenIn: TokenSpec | null;
  readonly tokenOut: TokenSpec | null;
  readonly notes: readonly string[];
}): PoolPayload {
  const { round } = p;
  const chosen = round.best;
  const selected =
    chosen === null
      ? null
      : {
          pool: chosen.pool,
          fee: chosen.fee,
          feeBps: chosen.fee / 100,
          liquidity: (round.liquidityByFee.get(chosen.fee) ?? 0n).toString(),
          execPrice: chosen.execPrice,
          amountOut: chosen.amountOut.toString(),
          gasEstimate: chosen.gasEstimate.toString(),
          ticksCrossed: chosen.ticksCrossed,
          decisionBps: null
        };
  const candidates: PoolCandidate[] = round.netScored.map((s) => ({
    fee: s.fee,
    feeBps: s.fee / 100,
    pool: round.pools.get(s.fee) ?? '',
    liquidity: round.liquidityByFee.has(s.fee) ? (round.liquidityByFee.get(s.fee) ?? 0n).toString() : null,
    amountOut: s.amountOut.toString(),
    gasEstimate: round.quotes.find((q) => q.fee === s.fee)?.gasEstimate.toString() ?? null,
    ticksCrossed: round.quotes.find((q) => q.fee === s.fee)?.ticksCrossed ?? null,
    execPrice: s.execPrice,
    netOutRaw: s.netOut.toString(),
    gasCostUsd: s.gasCostUsd,
    chosen: chosen !== null && chosen.fee === s.fee
  }));
  return {
    pair:
      p.tokenIn === null || p.tokenOut === null
        ? null
        : {
            side: p.side,
            symbolIn: p.tokenIn.symbol,
            symbolOut: p.tokenOut.symbol,
            tokenIn: p.tokenIn.address,
            tokenOut: p.tokenOut.address
          },
    selected,
    reasonCode: chosen === null ? (round.reasonCode ?? 'NO_POOL') : null,
    reason: chosen === null ? (round.reason ?? 'chưa chọn được pool') : POOL_PICK_EXPLAIN,
    candidates,
    rejected: round.rejected.map((r) => ({ fee: r.fee, reason: r.reason, detail: r.detail })),
    source: MARKET_POOL_SOURCE,
    notes: [...p.notes, ...(round.liquidityByFee.size === 0 ? ['pool: chưa đọc được liquidity() cho tier nào ⇒ cột liquidity để trống'] : [])]
  };
}

/** §8+§9 — giá tham chiếu (mid 2 nguồn) + giá từng nguồn + lệch vs trần + giá pool. */
export function buildPricesPayload(p: {
  readonly ticks: readonly FeedTick[];
  readonly missing: readonly string[];
  readonly capBps: number;
  readonly nowMs: number;
  readonly execPrice: string | null;
  readonly fee: number | null;
  readonly pool: string | null;
  readonly midExecPrice: number | null;
  readonly notes: readonly string[];
}): PricesPayload {
  const perSource: SourcePrice[] = p.ticks.map((t) => ({
    source: t.source,
    price: t.price,
    tsMs: t.ts,
    ageMs: Math.max(0, p.nowMs - t.ts)
  }));
  const first = p.ticks[0];
  const second = p.ticks[1];
  let deviation: number | null = null;
  let agreed: boolean | null = null;
  if (first !== undefined && second !== undefined) {
    deviation = Math.abs(deviationBps(first.price, second.price));
    agreed = feedsAgree(first.price, second.price, p.capBps);
  }
  const price =
    p.ticks.length === 0 ? null : p.ticks.reduce((acc, t) => acc + t.price, 0) / p.ticks.length;
  const atMs = p.ticks.length === 0 ? null : Math.max(...p.ticks.map((t) => t.ts));
  const diffBps =
    p.execPrice !== null && p.midExecPrice !== null && p.midExecPrice > 0
      ? ((Number(p.execPrice) - p.midExecPrice) / p.midExecPrice) * 10_000
      : null;
  const notes = [...p.notes];
  if (p.missing.length > 0) notes.push(`feed: thiếu nguồn ${p.missing.join(', ')} ⇒ giá tham chiếu chỉ từ 1 nguồn (degraded)`);
  if (deviation === null) notes.push('lệch 2 nguồn: cần ĐỦ 2 nguồn mới đo được ⇒ để trống (không hiện 0)');
  return {
    reference: {
      price,
      atMs,
      ageMs: atMs === null ? null : Math.max(0, p.nowMs - atMs),
      degraded: p.ticks.length === 0 ? null : p.missing.length > 0,
      sources: p.ticks.map((t) => t.source),
      missing: p.missing
    },
    capBps: p.capBps,
    deviationBps: deviation,
    agreed,
    perSource,
    pool: {
      execPrice: p.execPrice,
      price: p.execPrice === null ? null : Number(p.execPrice),
      diffBps,
      fee: p.fee,
      pool: p.pool
    },
    source: MARKET_PRICES_SOURCE,
    notes
  };
}

/** §6 — cộng volume N nến 1H ĐÃ ĐÓNG gần nhất + cửa sổ thời gian thật của chúng. */
export function buildVolume24h(p: {
  readonly candles: readonly Candle[];
  readonly sources: readonly string[];
  readonly degraded: boolean | null;
  readonly hours: number;
  readonly orders24h: number | null;
  readonly cycles24h: number | null;
  readonly cyclesTotal: number | null;
  readonly notes: readonly string[];
}): Volume24hPayload {
  const closed = [...p.candles].sort((a, b) => a.ts - b.ts).slice(-p.hours);
  const last = closed[closed.length - 1];
  const first = closed[0];
  const notes = [...p.notes];
  if (closed.length === 0) notes.push('KL24h: không có nến 1H đã đóng nào ⇒ volume = null (không hiện 0)');
  if (closed.length > 0 && closed.length < p.hours) {
    notes.push(`KL24h: chỉ có ${closed.length}/${p.hours} nến 1H đã đóng ⇒ volume là TỔNG của ${closed.length} nến (thiếu so với 24h trọn)`);
  }
  return {
    timeframe: VOLUME_TIMEFRAME,
    windowHours: p.hours,
    bars: closed.length,
    fromMs: first?.ts ?? null,
    toMs: last === undefined ? null : last.ts,
    volume: closed.length === 0 ? null : closed.reduce((acc, c) => acc + c.volume, 0),
    sources: p.sources,
    degraded: p.degraded,
    orders24h: p.orders24h,
    cycles24h: p.cycles24h,
    cyclesTotal: p.cyclesTotal,
    source: MARKET_VOLUME_SOURCE,
    notes
  };
}

/** §7 — TVL/thanh khoản pool SPOT: `liquidity()` + lượng token 2 bên + độ sâu quanh giá. */
export function buildLiquidityPayload(p: {
  readonly pool: string | null;
  readonly fee: number | null;
  readonly liquidityRaw: bigint | null;
  readonly token0: string | null;
  readonly token1: string | null;
  readonly reserve0Raw: bigint | null;
  readonly reserve1Raw: bigint | null;
  readonly price0Usd: number | null;
  readonly price1Usd: number | null;
  readonly decimals0: number | null;
  readonly decimals1: number | null;
  readonly probeNotionalUsd: number | null;
  readonly probeImpactBps: number | null;
  readonly notes: readonly string[];
}): LiquidityPayload {
  const units = (raw: bigint | null, dec: number | null): number | null =>
    raw === null || dec === null ? null : Number(raw) / 10 ** dec;
  const r0 = units(p.reserve0Raw, p.decimals0);
  const r1 = units(p.reserve1Raw, p.decimals1);
  const usd0 = r0 !== null && p.price0Usd !== null ? r0 * p.price0Usd : null;
  const usd1 = r1 !== null && p.price1Usd !== null ? r1 * p.price1Usd : null;
  const notes = [...p.notes];
  if (usd0 === null || usd1 === null) {
    notes.push('TVL: thiếu giá USD của một trong hai token (hoặc thiếu balanceOf) ⇒ TVL để trống, không cộng một nửa');
  }
  return {
    label: 'TVL/thanh khoản pool (spot)',
    pool: p.pool,
    fee: p.fee,
    liquidityRaw: p.liquidityRaw === null ? null : p.liquidityRaw.toString(),
    token0: p.token0,
    token1: p.token1,
    reserve0: p.reserve0Raw === null ? null : p.reserve0Raw.toString(),
    reserve1: p.reserve1Raw === null ? null : p.reserve1Raw.toString(),
    reserve0Units: r0,
    reserve1Units: r1,
    reserveUsd: usd0 === null || usd1 === null ? null : usd0 + usd1,
    depth: {
      notionalUsd: p.probeNotionalUsd,
      impactBps: p.probeImpactBps,
      definition: 'độ sâu quanh giá hiện tại = trượt giá (bps) của chính lệnh thăm dò ở cỡ lệnh đang dùng'
    },
    perpNote:
      'Đây là pool SPOT (AMM): KHÔNG có open interest/funding như perp. Số kiểu perp cần nguồn dữ liệu thứ ba NGOÀI allowlist ⇒ chờ chủ dự án duyệt (đã ghi nợ, không tự thêm nguồn).',
    source: MARKET_LIQUIDITY_SOURCE,
    notes
  };
}

/** §10 — bảng chi tiết MỘT lệnh swap. Mọi số hạng lấy từ ĐÚNG một nguồn (không đếm trùng). */
export function buildSwapDetail(p: {
  readonly round: QuoteRoundResult;
  readonly side: string;
  readonly midExecPrice: number | null;
  readonly ethUsd: number | null;
  readonly gasPriceWei: bigint | null;
  readonly l1BaseFeeWei: bigint | null;
  readonly l1BaseFeeSource: string;
  readonly notionalUsd: number | null;
  readonly notionalSource: string;
  readonly slippageBps: number;
  readonly maxSlippageBps: number;
  readonly maxFeedQuoteDeviationBps: number;
  readonly maxQuoteAgeMs: number;
  readonly costSafetyMult: number;
  readonly minNetProfitBps: number;
  readonly exitCostMarginBps: number;
  readonly approvalsDone: boolean;
  readonly approvalGasUnits: number;
  readonly setupAmortizationTrades: number;
  readonly plannedTargetBps: number | null;
  readonly plannedTargetSource: string;
  readonly atrPct: number | null;
  readonly simulation: { readonly attempted: boolean; readonly ok: boolean | null; readonly code: string | null };
  readonly notes: readonly string[];
}): SwapDetailPayload {
  const { round } = p;
  const best = round.best;
  const notes = [...p.notes];

  if (best === null || p.notionalUsd === null || p.gasPriceWei === null || p.ethUsd === null) {
    const missing = best === null ? (round.reason ?? 'chưa chọn được pool') : 'thiếu cỡ lệnh hoặc gas/giá ETH';
    notes.push(`swap: ${missing} ⇒ bảng chi tiết để trống (không dựng số từ dữ liệu thiếu)`);
    return {
      available: false,
      reason: missing,
      side: p.side,
      notionalUsd: p.notionalUsd,
      notionalSource: p.notionalSource,
      amountIn: null, amountOut: null, amountOutMinimum: null,
      decimalsIn: null, decimalsOut: null,
      poolFeeBps: null, priceImpactBps: null,
      gasUsd: null, gasBps: null, gasUnits: null, l1FeeUsd: null, l1BaseFeeWei: null,
      slippageBps: null, maxSlippageBps: null,
      feedQuoteDeviationBps: null, maxFeedQuoteDeviationBps: null,
      requiredTargetBps: null, plannedTargetBps: p.plannedTargetBps, plannedTargetSource: p.plannedTargetSource,
      atrPct: p.atrPct,
      quoteAgeMs: null, maxQuoteAgeMs: p.maxQuoteAgeMs,
      totalCostBps: null, totalCostUsd: null, expectedNetPnlUsd: null,
      simulation: p.simulation,
      costModel: '§61/§63 — entryQuoteCostBps (quote) + exitQuoteCostBps (= entry + EXIT_COST_MARGIN) + gas x2 (chain/gas.ts, ĐÃ gồm overhead tx + phí L1) + setupBps (chỉ khi còn phải approve)',
      source: MARKET_SWAP_SOURCE,
      notes
    };
  }

  const entryQuoteCostBps = round.priceImpactBps === null ? null : round.priceImpactBps + best.fee / 100 / 2;
  if (entryQuoteCostBps === null) {
    notes.push('swap: không quy được chi phí giá so với mid ⇒ bảng để trống');
  }
  const gasUnits = best.gasEstimate;
  const gasUsd = swapCostUsd({
    quoteGasUnits: gasUnits,
    gasPriceWei: p.gasPriceWei,
    ethUsd: p.ethUsd,
    ...(p.l1BaseFeeWei === null ? {} : { l1BaseFeeWei: p.l1BaseFeeWei })
  });
  const l1 = p.l1BaseFeeWei === null ? null : l1FeeUsd(L1_GAS_UNITS_PER_SWAP, p.l1BaseFeeWei, p.ethUsd);
  const gasBps = gasBpsOfNotional(gasUsd, p.notionalUsd);
  const approvalGasUsd = gasPerSwapUsd(BigInt(p.approvalGasUnits), p.gasPriceWei, p.ethUsd);
  const costInput = {
    entryQuoteCostBps: entryQuoteCostBps ?? 0,
    exitCostMarginBps: p.exitCostMarginBps,
    gasUsdEntry: gasUsd,
    gasUsdExit: gasUsd,
    notionalUsd: p.notionalUsd,
    setupGasUsd: approvalGasUsd,
    setupAmortizeCycles: p.setupAmortizationTrades,
    approvalsDone: p.approvalsDone
  };
  const totalCostBps = roundTripCostBps(costInput);
  const requiredBps = requiredTargetBps({ ...costInput, costSafetyMult: p.costSafetyMult, minNetProfitBps: p.minNetProfitBps });
  const planned = p.plannedTargetBps;
  if (p.l1BaseFeeWei === null) notes.push(`phí L1: ${p.l1BaseFeeSource} ⇒ số gas USD ở trên CHƯA gồm phí L1 (cận dưới)`);
  if (planned === null) notes.push('kế hoạch: chưa tính được spacingBps (thiếu nến/ATR) ⇒ không so được với ngưỡng cần');
  if (measurableMsOf(round.ageMs) === null) notes.push('tuổi quote: 0 ms (dưới độ phân giải đồng hồ) ⇒ không kết luận');

  return {
    available: true,
    reason: null,
    side: p.side,
    notionalUsd: p.notionalUsd,
    notionalSource: p.notionalSource,
    amountIn: best.amountIn.toString(),
    amountOut: best.amountOut.toString(),
    amountOutMinimum: computeAmountOutMinimum(best.amountOut, p.slippageBps).toString(),
    decimalsIn: best.decimalsIn,
    decimalsOut: best.decimalsOut,
    poolFeeBps: best.fee / 100,
    priceImpactBps: round.priceImpactBps,
    gasUsd,
    gasBps,
    gasUnits: gasUnits.toString(),
    l1FeeUsd: l1,
    l1BaseFeeWei: p.l1BaseFeeWei === null ? null : p.l1BaseFeeWei.toString(),
    slippageBps: p.slippageBps,
    maxSlippageBps: p.maxSlippageBps,
    feedQuoteDeviationBps: round.deviationBps,
    maxFeedQuoteDeviationBps: p.maxFeedQuoteDeviationBps,
    requiredTargetBps: requiredBps,
    plannedTargetBps: planned,
    plannedTargetSource: p.plannedTargetSource,
    atrPct: p.atrPct,
    quoteAgeMs: measurableMsOf(round.ageMs),
    maxQuoteAgeMs: p.maxQuoteAgeMs,
    totalCostBps,
    totalCostUsd: (totalCostBps / 10_000) * p.notionalUsd,
    expectedNetPnlUsd: planned === null ? null : ((planned - totalCostBps) / 10_000) * p.notionalUsd,
    simulation: p.simulation,
    costModel:
      '§61/§63 — entryQuoteCostBps (quote) + exitQuoteCostBps (= entry + EXIT_COST_MARGIN) + gas x2 (chain/gas.ts, ĐÃ gồm overhead tx + phí L1) + setupBps (chỉ khi còn phải approve)',
    source: MARKET_SWAP_SOURCE,
    notes
  };
}

/**
 * §10 — kế hoạch (plannedTargetBps) = `spacingBps(ATR%)` của nến ĐÃ ĐÓNG (§29), dùng CHÍNH hàm của
 * chiến lược. Thiếu nến ⇒ `null` (KHÔNG bịa một biên độ mặc định nào).
 */
export function plannedTargetFrom(candles: readonly Candle[], grid: GridConfig): { readonly atrPct: number | null; readonly spacing: number | null } {
  if (candles.length === 0) return { atrPct: null, spacing: null };
  const f = computeFeatures(candles);
  if (!Number.isFinite(f.atrPct) || f.atrPct <= 0) return { atrPct: null, spacing: null };
  return { atrPct: f.atrPct, spacing: spacingBps(f.atrPct, grid) };
}

/** Đọc `ArbGasInfo.getL1BaseFeeEstimate()` (chỉ ĐỌC). `null` = không đọc được (KHÔNG đoán). */
export async function readL1BaseFeeWei(reader: ChainReader): Promise<bigint | null> {
  try {
    const raw = await reader.call(ARB_GAS_INFO_ADDRESS, GET_L1_BASE_FEE_ESTIMATE_SELECTOR);
    if (raw === '0x' || raw.length < 66) return null;
    return decodeAbiParameters([{ type: 'uint256' }], raw as `0x${string}`)[0] as bigint;
  } catch {
    return null;
  }
}

/** Lượng token 2 bên pool (`balanceOf(pool)`) — lượng THẬT đang nằm trong pool, không phải `liquidity()`. */
export async function readPoolReserves(
  reader: ChainReader,
  pool: string,
  token0: Address,
  token1: Address
): Promise<{ readonly r0: bigint | null; readonly r1: bigint | null }> {
  const one = async (token: Address): Promise<bigint | null> => {
    try {
      return await reader.getTokenBalance(token, pool as Address);
    } catch {
      return null;
    }
  };
  const [r0, r1] = await Promise.all([one(token0), one(token1)]);
  return { r0, r1 };
}

/** `token0()`/`token1()` của pool (thứ tự CỦA POOL, không suy từ symbol). */
export async function readPoolTokens(
  reader: ChainReader,
  pool: string
): Promise<{ readonly token0: Address | null; readonly token1: Address | null }> {
  const one = async (fn: 'token0' | 'token1'): Promise<Address | null> => {
    try {
      const raw = await reader.call(pool as Address, encodeFunctionData({ abi: V3_POOL_ABI, functionName: fn }));
      if (raw === '0x' || raw.length < 42) return null;
      return getAddress(`0x${raw.slice(-40)}`);
    } catch {
      return null;
    }
  };
  const [token0, token1] = await Promise.all([one('token0'), one('token1')]);
  return { token0, token1 };
}

export const MARKET_LATENCY_NOTES = [
  'độ trễ (ms) là MỘT MẪU đo trong tiến trình dashboard; tuổi quote (quoteAgeMs) là thứ cổng STALE_QUOTE dùng — hai đại lượng khác nhau',
  'kênh không đo được ⇒ hiện "—" kèm lý do; KHÔNG hiện 0'
] as const;

/** Gói độ trễ của một lần thăm dò + tuổi quote (nếu vòng quote chạy được). */
export function buildLatencyPayload(p: {
  readonly measuredAtMs: number;
  readonly rpc: LatencyReading;
  readonly okx: LatencyReading;
  readonly kraken: LatencyReading;
  readonly quoteSim: LatencyReading;
  readonly quoteAgeMs: number | null;
  readonly maxQuoteAgeMs: number;
  readonly notes: readonly string[];
}): LatencyPayload {
  return {
    measuredAtMs: p.measuredAtMs,
    rpc: p.rpc,
    okx: p.okx,
    kraken: p.kraken,
    quoteSim: p.quoteSim,
    quoteAgeMs: p.quoteAgeMs,
    maxQuoteAgeMs: p.maxQuoteAgeMs,
    source: MARKET_LATENCY_SOURCE,
    notes: [...p.notes, ...MARKET_LATENCY_NOTES]
  };
}

/** Hợp nhất ghi chú của mọi khối (một chỗ cho UI/người vận hành đọc). */
export function mergeMarketNotes(payload: Omit<MarketPayload, 'notes'>): readonly string[] {
  const out: string[] = [];
  const push = (label: string, notes: readonly string[]): void => {
    for (const n of notes) out.push(`${label}: ${n}`);
  };
  push('độ trễ', payload.latency.notes);
  push('pool', payload.pool.notes);
  push('giá', payload.prices.notes);
  push('KL24h', payload.volume24h.notes);
  push('thanh khoản', payload.liquidity.notes);
  push('swap', payload.swap.notes);
  return out;
}

/** Địa chỉ quy về dạng hiển thị ngắn (không che, KHÔNG phải bí mật — địa chỉ CÔNG KHAI). */
export function shortAddress(a: string): string {
  return a.length <= 12 ? a : `${a.slice(0, 6)}…${a.slice(-4)}`;
}
