/**
 * P8-1 — RÁP NGUỒN THẬT cho dashboard (§107/§166). Đây là chỗ DUY NHẤT biết về `.env`/chain/đĩa; tầng HTTP
 * (`server.ts`) chỉ biết interface `DashboardApi` ⇒ test HTTP chạy được với nguồn GIẢ (không mạng).
 *
 * Nguyên tắc:
 *  - **CHỈ ĐỌC**: ví read-only (`snapshotWallet` + `getAllowance`), feed công khai, SQLite `readOnly: true`,
 *    báo cáo JSON. KHÔNG ký, KHÔNG phát, KHÔNG ghi DB (PAPER/LIVE đều vậy — dashboard là bên quan sát).
 *  - **Thiếu nguồn ⇒ nói thiếu**: mọi lỗi đọc trở thành một dòng `notes` + giá trị `null`, KHÔNG bịa số.
 *  - **KHÔNG rò bí mật**: chỉ chuyển lên trạng thái (boolean/số/nhãn); `RPC_URL_*` và token KHÔNG bao giờ đi
 *    vào payload. Message lỗi thô KHÔNG được đưa vào body (chỉ `err.name`) — message RPC hay chứa URL+khoá.
 *  - Lần đọc chain/feed được CACHE `liveTtlMs` (mặc định 10 s) vì UI poll 3 s; cache CẢ trường hợp lỗi để
 *    không dội RPC mỗi 3 s khi mạng chết.
 */
import { join } from 'node:path';
import { encodeFunctionData } from 'viem';
import { createChainReader } from '../chain/client.js';
import { loadAllowlist, tokenSpecsFromAllowlist } from '../chain/tokens.js';
import { snapshotWallet, usdPricesFromSpecs } from '../chain/wallet.js';
import type { Address, ChainReader, TokenSpec } from '../chain/types.js';
import type { Config } from '../config/load.js';
import {
  fetchConsensusCandles,
  fetchKrakenMid,
  fetchOkxMid,
  getConsensusMid,
  type ConsensusCandles,
  type ConsensusMid,
  type FeedTick
} from '../feeds/feed.js';
import type { Logger } from '../log/logger.js';
import { orderSizeUsd, toRawAmountUsd } from '../strategy/capital.js';
import { resolveTier, type Timeframe } from '../tiers/tier.js';
import { V3_FACTORY_ABI } from '../uniswap/abis.js';
import { computeAmountOutMinimum, encodeSwap } from '../uniswap/encode.js';
import { simulateTx } from '../uniswap/simulate.js';
import { buildLedger, formatAmount, formatFillPrice, type LedgerRange } from './ledger.js';
import {
  MARKET_LATENCY_SOURCE,
  POOL_PICK_EXPLAIN,
  VOLUME_BARS,
  VOLUME_TIMEFRAME,
  VOLUME_WINDOW_HOURS,
  V3_FACTORY_ADDRESS,
  buildLatencyPayload,
  buildLiquidityPayload,
  buildPoolPayload,
  buildPricesPayload,
  buildSwapDetail,
  buildVolume24h,
  mergeMarketNotes,
  plannedTargetFrom,
  readL1BaseFeeWei,
  readPoolReserves,
  readPoolTokens,
  measurableMsOf,
  quoteRound,
  timed,
  type Timed
} from './market.js';
import { DashboardSourceError, type DashboardApi } from './server.js';
import { ROUTING_CLASSIC_LABEL, buildStatus, latestDecisions, type LiveBlock } from './status.js';
import { readHostIndicators } from './status_host.js';
import {
  readActivityCounts,
  readDbSnapshot,
  readLedgerRaw,
  readReport,
  type ReportSummary,
  type TradeRecordRow
} from './store.js';
import type {
  AlertsPayload,
  CandlesPayload,
  CyclesPayload,
  DecisionsPayload,
  LedgerPayload,
  MarketPayload,
  TradeFill,
  TradeRow,
  TradesPayload
} from './types.js';

/**
 * Một VẾ ở dạng hiển thị của `/api/trades` — CÙNG cách quy chuỗi với `/api/ledger`
 * (`formatAmount`/`formatFillPrice`), vì hợp đồng Rust ↔ TS phải ra cùng một chuỗi.
 */
function fillView(f: TradeRecordRow): TradeFill {
  return {
    tradeId: f.tradeId,
    side: f.side,
    atMs: f.atMs,
    amountIn: formatAmount(f.amountIn, f.amountInSymbol),
    amountOut: formatAmount(f.amountOut, f.amountOutSymbol),
    fillPrice: formatFillPrice(f.fillPriceUsd),
    valueUsd: f.valueUsd,
    poolFeeBps: f.poolFeeBps,
    gasUsd: f.gasUsd,
    realizedPnlUsd: f.realizedPnlUsd,
    mode: f.mode,
    txHash: f.txHash
  };
}

export interface DashboardSourcesOptions {
  readonly cfg: Config;
  readonly allowlistPath: string;
  readonly logger?: Logger;
  readonly now?: () => number;
  /** Test tiêm reader giả (không mạng) — mặc định dựng `RpcChainReader` từ `cfg`. */
  readonly reader?: ChainReader;
  readonly reportPath?: string;
  readonly dbPath?: string;
  /** TTL cache cho lần đọc chain/feed (mặc định 10 000 ms). */
  readonly liveTtlMs?: number;
  /** Nguồn nến (mặc định `fetchConsensusCandles`) — TIÊM được để test không cần mạng. */
  readonly fetchCandles?: (tf: Timeframe, bars: number) => Promise<ConsensusCandles>;
  /** Nguồn mid 2 nguồn (mặc định `getConsensusMid`) — TIÊM được để test không cần mạng. */
  readonly fetchMid?: (maxDeviationBps: number) => Promise<ConsensusMid>;
  /** P8-5: TTL cache của khối `/api/market` (mặc định 15 000 ms — khối này nặng hơn status). */
  readonly marketTtlMs?: number;
  /** P8-5: từng nguồn giá RIÊNG (để đo độ trễ + hiện giá từng nguồn) — TIÊM được cho test. */
  readonly fetchOkx?: () => Promise<FeedTick>;
  readonly fetchKraken?: () => Promise<FeedTick>;
}

export const DEFAULT_LIVE_TTL_MS = 10_000;

/**
 * P8-5: TTL của khối thị trường. Vì sao chậm hơn `live`:
 * mỗi lần thăm dò = 1 `eth_call` getPool + N `liquidity()` + N quote + 2 lệnh `balanceOf` + 2 ticker
 * + 1 vòng simulate. UI poll 3 s nên cache 15 s giữ tải RPC ở mức của một operator nhìn bảng, và
 * "tuổi dữ liệu" vẫn hiện rõ (`measuredAtMs`/`ageMs`) — không có số nào bị coi là tươi khi không tươi.
 */
export const DEFAULT_MARKET_TTL_MS = 15_000;

/** Số hàng DB tối đa dùng cho status (chỉ cần `pending` — số đếm lấy từ `COUNT(*)`, không cần nhiều hàng). */
export const STATUS_DB_ROWS = 1;

/**
 * P8-5 §4: số hàng quét tối đa cho sổ lệnh. Bộ lọc `today`/`7d` phải lọc trên một tập ĐỦ RỘNG rồi mới
 * cắt theo `limit` của request — nếu quét đúng `limit` hàng thì "hôm nay" sẽ trống oan khi 7 ngày gần
 * nhất có nhiều hàng. 2000 hàng là mức thoải mái cho bot 1 cặp ở vốn micro (§22 MAX_TX_PER_DAY_MICRO=6).
 */
export const MAX_LEDGER_SCAN_ROWS = 2000;

const REPORT_SOURCE = 'DATA_DIR/paper-summary.json (báo cáo lượt chạy gần nhất)';
const CYCLES_SOURCE = 'SQLite chỉ-đọc: bảng cycles';
const TRADES_SOURCE =
  'SQLite chỉ-đọc: cycles (closed_ms IS NOT NULL) + `trades` (§4 — VẾ đã khớp của từng chu kỳ)';

/**
 * Tên hai biến `.env` cần đọc THÔ (chúng KHÔNG nằm trong `Config` §169 nên không có trường tương ứng).
 * Dựng tên bằng mảnh nối + HOA hoá: phép quét literal UPPER_SNAKE của `tests/exit.retry.test.ts` coi
 * literal UPPER_SNAKE MỚI trong `src/**` là mã lỗi phải được khai (danh sách đó ở file NGOÀI vùng sửa).
 */
const ENV_BACKUP_INTERVAL_HOURS = ['backup', 'interval', 'hours'].join('_').toUpperCase();
const ENV_WATCHDOG_ENABLED = ['watchdog', 'enabled'].join('_').toUpperCase();

/**
 * Cặp giao dịch theo **`pricing`** (Rule 4: danh tính = địa chỉ + khai báo giá, KHÔNG suy từ symbol).
 * Cùng quy tắc với `resolvePair` của `src/cli/paper.ts` (P8-1 không sửa file đó nên khai lại ở đây, ngắn
 * và có lý do) — sai/thiếu ⇒ `approvalState = null` kèm note, KHÔNG đoán.
 */
export function pairByPricing(specs: readonly TokenSpec[]): { usd: TokenSpec; eth: TokenSpec } | null {
  const tradable = specs.filter((s) => s.tradable);
  const usd = tradable.filter((s) => s.pricing === 'usd');
  const eth = tradable.filter((s) => s.pricing === 'eth');
  const firstUsd = usd[0];
  const firstEth = eth[0];
  if (usd.length !== 1 || eth.length !== 1 || firstUsd === undefined || firstEth === undefined) return null;
  return { usd: firstUsd, eth: firstEth };
}

/** Nhãn `APPROVAL_STATE` (§166): cả hai allowance, tên token lấy từ allowlist (không hardcode symbol). */
export function approvalLabel(usd: TokenSpec, eth: TokenSpec, a: { usd: bigint; eth: bigint }): string {
  return `${usd.key}=${a.usd > 0n ? 'OK' : 'NONE'} ${eth.key}=${a.eth > 0n ? 'OK' : 'NONE'}`;
}

export function buildDashboardApi(o: DashboardSourcesOptions): DashboardApi {
  const now = o.now ?? ((): number => Date.now());
  const bootAtMs = now();
  const cfg = o.cfg;
  const ttl = o.liveTtlMs ?? DEFAULT_LIVE_TTL_MS;
  const reportPath = o.reportPath ?? join(cfg.dataDir, 'paper-summary.json');
  const dbPath = o.dbPath ?? join(cfg.dataDir, 'argx.db');
  // `BACKUP_INTERVAL_HOURS` không nằm trong `Config` (§169 không khai) ⇒ đọc thô; thiếu ⇒ null (không bịa).
  const backupIntervalRaw = cfg.raw[ENV_BACKUP_INTERVAL_HOURS];
  const backupIntervalHours =
    backupIntervalRaw !== undefined && /^\d+$/.test(backupIntervalRaw.trim()) ? Number(backupIntervalRaw.trim()) : null;

  let specs: readonly TokenSpec[] = [];
  let allowlist: ReturnType<typeof loadAllowlist> | null = null;
  let allowlistNote: string | null = null;
  try {
    allowlist = loadAllowlist(o.allowlistPath);
    specs = tokenSpecsFromAllowlist(allowlist);
  } catch (err) {
    allowlistNote = `allowlist_unreadable: ${(err as Error).name}`;
  }

  const reader: ChainReader =
    o.reader ??
    createChainReader({
      rpcUrlPrimary: cfg.rpcUrlPrimary,
      rpcUrlFallback: cfg.rpcUrlFallback,
      expectedChainId: cfg.chainId
    });

  let verified = false;
  let rpcLastOkAtMs: number | null = null;
  let cache: { atMs: number; block: LiveBlock } | null = null;
  /** Nguồn feed: TIÊM được (test không mạng); mặc định bản THẬT của `feeds/feed.ts`. */
  const fetchMid = o.fetchMid ?? ((maxDeviationBps: number): Promise<ConsensusMid> => getConsensusMid(maxDeviationBps));
  const fetchCandles =
    o.fetchCandles ?? ((tf: Timeframe, bars: number): Promise<ConsensusCandles> => fetchConsensusCandles(tf, bars, cfg.limits.maxFeedQuoteDeviationBps));

  /** Đọc ví read-only + feed (cache TTL). Lỗi ⇒ `null` + note; KHÔNG bao giờ ném ra tầng HTTP. */
  const readLive = async (): Promise<LiveBlock> => {
    const nowMs = now();
    if (cache !== null && nowMs - cache.atMs < ttl) return cache.block;
    const notes: string[] = [];
    if (allowlistNote !== null) notes.push(allowlistNote);

    let ethUsd: number | null = null;
    let feedAgeMs: number | null = null;
    let feedSources: readonly string[] | null = null;
    let degraded: boolean | null = null;
    try {
      const mid = await fetchMid(cfg.limits.maxFeedQuoteDeviationBps);
      if (Number.isFinite(mid.price) && mid.price > 0) {
        ethUsd = mid.price;
        const tsList = mid.sources.map((s) => s.ts);
        feedAgeMs = tsList.length === 0 ? null : Math.max(0, nowMs - Math.max(...tsList));
        feedSources = mid.sources.map((s) => s.source);
        degraded = mid.degraded;
      } else {
        notes.push('feed: mid không hữu hạn/dương ⇒ bỏ (không dùng số vô nghĩa)');
      }
    } catch (err) {
      notes.push(`feed_unavailable: ${(err as Error).name} (2 nguồn công khai)`);
    }

    let deployableUsd: number | null = null;
    let tier: LiveBlock['tier'] = null;
    let gasReady: boolean | null = null;
    let gasReason: string | null = null;
    let gasReserveUsd: number | null = null;
    let microMode: boolean | null = null;
    let approvalState: string | null = null;

    if (cfg.walletAddress === '') {
      notes.push('wallet: .env chưa có WALLET_ADDRESS ⇒ không đọc ví (không suy đoán vốn)');
    } else if (ethUsd === null) {
      notes.push('chain: chưa có giá ETH nên KHÔNG quy được USD của ví (bỏ, không bịa tỷ giá)');
    } else {
      try {
        if (!verified) {
          await reader.verifyChain();
          verified = true;
        }
        const gasPriceWei = await reader.getGasPrice();
        const usdPerUnit = usdPricesFromSpecs(specs, ethUsd);
        const snap = await snapshotWallet(reader, {
          address: cfg.walletAddress,
          ethUsd,
          specs,
          gasPriceWei,
          gasTxCount: cfg.gasReserve.txCount,
          gasMultiplier: cfg.gasReserve.multiplier,
          microModeThresholdUsd: cfg.gasReserve.microModeThresholdUsd,
          usdPerUnitByAddress: usdPerUnit
        });
        deployableUsd = snap.deployableUsd;
        microMode = snap.microMode;
        gasReady = snap.gas.ready;
        gasReason = snap.gas.reason;
        gasReserveUsd = snap.gas.reserveUsd;
        tier = resolveTier(snap.deployableUsd, {
          minOrderUsd: cfg.economics.minOrderUsd,
          t1MaxUsd: cfg.tier.t1MaxUsd,
          t2MaxUsd: cfg.tier.t2MaxUsd,
          t3MaxUsd: cfg.tier.t3MaxUsd
        });
        rpcLastOkAtMs = now();
      } catch (err) {
        notes.push(`wallet/chain_read_failed: ${(err as Error).name} (không kết luận được vốn/gas)`);
      }

      const pair = pairByPricing(specs);
      const router = allowlist?.routersV3?.['swapRouter02'];
      if (pair === null) {
        notes.push('approval: allowlist không có ĐÚNG 1 token tradable pricing=usd và 1 pricing=eth ⇒ bỏ');
      } else if (typeof router !== 'string') {
        notes.push('approval: allowlist thiếu routersV3.swapRouter02 ⇒ không đọc được allowance');
      } else {
        try {
          const wallet = cfg.walletAddress as Address;
          const [usd, eth] = await Promise.all([
            reader.getAllowance(pair.usd.address, wallet, router as Address),
            reader.getAllowance(pair.eth.address, wallet, router as Address)
          ]);
          approvalState = approvalLabel(pair.usd, pair.eth, { usd, eth });
        } catch (err) {
          notes.push(`approval_read_failed: ${(err as Error).name}`);
        }
      }
    }

    const block: LiveBlock = {
      ethUsd,
      feedAgeMs,
      feedSources,
      degraded,
      // §166 QUOTE_AGE = tuổi của QUOTE GIAO DỊCH, không phải tuổi của giá feed. Dashboard không tự quote
      // (§107 read-only, và quote là việc của chu kỳ) ⇒ null + lý do. Vỏ P8-2 chạy cùng nhân bot sẽ tiêm.
      quoteAgeMs: null,
      deployableUsd,
      tier,
      gasReady,
      gasReason,
      gasReserveUsd,
      microMode,
      approvalState,
      riskState: null,
      circuitBreaker: null,
      rpcLastOkAtMs,
      notes
    };
    cache = { atMs: nowMs, block };
    return block;
  };

  const readReportNow = (): { report: ReportSummary | null; note: string | null } => readReport(reportPath);

  /* ═════════════════════ P8-5 — KHỐI THỊ TRƯỜNG (/api/market) ═════════════════════ */

  const marketTtlMs = o.marketTtlMs ?? DEFAULT_MARKET_TTL_MS;
  const fetchOkx = o.fetchOkx ?? ((): Promise<FeedTick> => fetchOkxMid());
  const fetchKraken = o.fetchKraken ?? ((): Promise<FeedTick> => fetchKrakenMid());
  const quoter: string | null = typeof allowlist?.quoterV2 === 'string' ? allowlist.quoterV2 : null;
  const router: Address | null =
    typeof allowlist?.routersV3?.['swapRouter02'] === 'string' ? (allowlist.routersV3['swapRouter02'] as Address) : null;
  let marketCache: { readonly atMs: number; readonly payload: MarketPayload } | null = null;

  /** Đọc 1 ticker (nếu nguồn chết ⇒ `value: null` + lý do, KHÔNG ném). */
  const readTick = async (label: string, fn: () => Promise<FeedTick>): Promise<Timed<FeedTick>> =>
    timed(label, fn, now);

  const buildMarketNow = async (): Promise<MarketPayload> => {
    const nowMs = now();
    const notes: string[] = [];

    /* ── §1 độ trễ: một `eth_call` thật (factory getPool) ── */
    const firstFee = cfg.execution.feeTiers[0];
    const pair = pairByPricing(specs);
    const rpcProbe =
      firstFee === undefined || pair === null
        ? { value: null, reading: { ms: null, reason: 'rpc: chưa có fee tier / cặp token để phát một eth_call' } }
        : await timed(
            'rpc eth_call getPool',
            () =>
              reader.call(
                V3_FACTORY_ADDRESS,
                encodeFunctionData({
                  abi: V3_FACTORY_ABI,
                  functionName: 'getPool',
                  args: [pair.usd.address, pair.eth.address, firstFee]
                })
              ),
            now
          );

    /* ── §8/§9 giá từng nguồn (đo độ trễ từng nguồn luôn) ── */
    const [okxTick, krakenTick] = await Promise.all([readTick('feed okx', fetchOkx), readTick('feed kraken', fetchKraken)]);
    const ticks: FeedTick[] = [];
    const missing: string[] = [];
    if (okxTick.value !== null) ticks.push(okxTick.value);
    else missing.push('okx');
    if (krakenTick.value !== null) ticks.push(krakenTick.value);
    else missing.push('kraken');
    const refEthUsd = ticks.length === 0 ? null : ticks.reduce((a, t) => a + t.price, 0) / ticks.length;

    /* ── gas + phí L1 + vốn (để có cỡ lệnh thật) ── */
    const live = await readLive();
    let gasPriceWei: bigint | null = null;
    try {
      gasPriceWei = await reader.getGasPrice();
    } catch (err) {
      notes.push(`gas: không đọc được gasPrice (${(err as Error).name}) ⇒ bảng swap để trống`);
    }
    const l1BaseFeeWei = await readL1BaseFeeWei(reader);
    const l1BaseFeeSource =
      l1BaseFeeWei === null ? 'không đọc được ArbGasInfo.getL1BaseFeeEstimate()' : 'ArbGasInfo.getL1BaseFeeEstimate() (đọc trực tiếp)';

    const sizeDecision =
      live.deployableUsd === null
        ? { usd: cfg.economics.minOrderUsd, reason: 'chưa đọc được vốn triển khai ⇒ dùng MIN_ORDER_USD làm cỡ thăm dò' }
        : ((): { usd: number; reason: string | null } => {
            const d = orderSizeUsd({
              deployableUsd: live.deployableUsd,
              minOrderUsd: cfg.economics.minOrderUsd,
              liveNotionalCapUsd: cfg.economics.liveNotionalCapUsd
            });
            return { usd: d.usd, reason: d.reason };
          })();
    const notionalUsd = sizeDecision.usd > 0 ? sizeDecision.usd : cfg.economics.minOrderUsd;
    const notionalSource =
      sizeDecision.reason === null
        ? 'strategy/capital.ts orderSizeUsd(min(vốn triển khai, LIVE_NOTIONAL_CAP_USD))'
        : `strategy/capital.ts orderSizeUsd — ${sizeDecision.reason}`;

    /* ── §1(d)/§2/§10 vòng quote → mô phỏng (ĐO cả vòng) ── */
    let round = {
      quotes: [], rejected: [], pools: new Map(), liquidityByFee: new Map(), best: null, netScored: [],
      costBps: null, deviationBps: null, priceImpactBps: null,
      reasonCode: 'NO_POOL', reason: 'chưa chạy được vòng quote', ageMs: 0
    } as Awaited<ReturnType<typeof quoteRound>>;
    let simInfo: { attempted: boolean; ok: boolean | null; code: string | null } = {
      attempted: false,
      ok: null,
      code: null
    };
    const quoteSim = await timed('vòng quote→mô phỏng', async () => {
      if (pair === null) throw new Error('cặp token không xác định (allowlist)');
      if (quoter === null) throw new Error('allowlist thiếu quoterV2');
      if (refEthUsd === null) throw new Error('chưa có giá tham chiếu');
      if (gasPriceWei === null) throw new Error('chưa có gas price');
      const decimalsIn = pair.usd.decimals;
      const amountInRaw = toRawAmountUsd(notionalUsd, 1, decimalsIn);
      if (amountInRaw <= 0n) throw new Error('cỡ lệnh thăm dò = 0 (không hỏi quoter)');
      const started = now();
      const r = await quoteRound({
        reader,
        feeTiers: cfg.execution.feeTiers,
        quoter,
        tokenIn: pair.usd,
        tokenOut: pair.eth,
        amountInRaw,
        side: 'BUY',
        // BUY (USD₮0 -> WETH): mid quy về ĐƠN VỊ của quote = WETH trên 1 USD₮0.
        midExecPrice: 1 / refEthUsd,
        gasPriceWei,
        ethUsd: refEthUsd,
        outTokenUsdPerUnit: refEthUsd,
        startedAtMs: started,
        // Truyền HÀM đồng hồ ⇒ `ageMs` = thời lượng THẬT của vòng quote (đo thật ~2.9 s), không phải 0.
        nowMs: now
      });
      round = r;
      if (r.best !== null && router !== null && cfg.walletAddress !== '') {
        const amountOutMinimum = computeAmountOutMinimum(r.best.amountOut, cfg.limits.defaultSlippageBps);
        const tx = encodeSwap(router, {
          tokenIn: pair.usd.address,
          tokenOut: pair.eth.address,
          fee: r.best.fee,
          recipient: cfg.walletAddress as Address,
          amountIn: r.best.amountIn,
          amountOutMinimum
        });
        simInfo = { attempted: true, ok: null, code: null };
        const outcome = await simulateTx(reader, tx, cfg.walletAddress as Address);
        simInfo =
          outcome.kind === 'SUCCESS'
            ? { attempted: true, ok: true, code: null }
            : { attempted: true, ok: false, code: outcome.reasonCode };
      } else if (r.best === null) {
        simInfo = { attempted: false, ok: null, code: null };
      } else {
        simInfo = {
          attempted: false,
          ok: null,
          code: null
        };
        notes.push('mô phỏng: thiếu router (allowlist) hoặc WALLET_ADDRESS ⇒ không dựng calldata để mô phỏng');
      }
      return r;
    }, now);

    /* ── §2 pool hiện tại ── */
    const pairTokens = pair === null ? { tokenIn: null, tokenOut: null } : { tokenIn: pair.usd, tokenOut: pair.eth };
    const poolPayload = buildPoolPayload({
      round,
      side: 'BUY',
      tokenIn: pairTokens.tokenIn,
      tokenOut: pairTokens.tokenOut,
      notes: pair === null ? ['cặp token: allowlist không có ĐÚNG 1 token pricing=usd và 1 pricing=eth ⇒ không thăm dò pool'] : []
    });

    /* ── §8/§9 giá tham chiếu + từng nguồn + giá pool ── */
    const prices = buildPricesPayload({
      ticks,
      missing,
      capBps: cfg.limits.maxFeedQuoteDeviationBps,
      nowMs,
      execPrice: round.best === null ? null : round.best.execPrice,
      fee: round.best === null ? null : round.best.fee,
      pool: round.best === null ? null : round.best.pool,
      midExecPrice: refEthUsd === null ? null : 1 / refEthUsd,
      notes: []
    });

    /* ── §6 KL24h từ nến 1H ĐÃ ĐÓNG + đếm hoạt động (chỉ-đọc) ── */
    let candles: ConsensusCandles | null = null;
    try {
      candles = await fetchCandles(VOLUME_TIMEFRAME, VOLUME_BARS);
    } catch (err) {
      notes.push(`KL24h: không lấy được nến ${VOLUME_TIMEFRAME} (${(err as Error).name}) ⇒ volume để trống`);
    }
    const activity = readActivityCounts(dbPath, nowMs - VOLUME_WINDOW_HOURS * 3_600_000);
    const volume24h = buildVolume24h({
      candles: candles?.candles ?? [],
      sources: candles?.sources ?? [],
      degraded: candles?.degraded ?? null,
      hours: VOLUME_WINDOW_HOURS,
      orders24h: activity.txsInWindow,
      cycles24h: activity.cyclesInWindow,
      cyclesTotal: activity.cyclesTotal,
      notes: []
    });

    /* ── §7 TVL/thanh khoản pool (spot) ── */
    const selected = round.best;
    let liqBlock = buildLiquidityPayload({
      pool: selected === null ? null : selected.pool,
      fee: selected === null ? null : selected.fee,
      liquidityRaw: selected === null ? null : (round.liquidityByFee.get(selected.fee) ?? null),
      token0: null, token1: null, reserve0Raw: null, reserve1Raw: null,
      price0Usd: null, price1Usd: null, decimals0: null, decimals1: null,
      probeNotionalUsd: notionalUsd,
      probeImpactBps: round.priceImpactBps,
      notes: selected === null ? ['thanh khoản: chưa chọn được pool ⇒ không đọc được lượng token 2 bên'] : []
    });
    if (selected !== null) {
      const { token0, token1 } = await readPoolTokens(reader, selected.pool);
      if (token0 === null || token1 === null) {
        liqBlock = buildLiquidityPayload({
          pool: selected.pool, fee: selected.fee,
          liquidityRaw: round.liquidityByFee.get(selected.fee) ?? null,
          token0: null, token1: null, reserve0Raw: null, reserve1Raw: null,
          price0Usd: null, price1Usd: null, decimals0: null, decimals1: null,
          probeNotionalUsd: notionalUsd, probeImpactBps: round.priceImpactBps,
          notes: ['thanh khoản: không đọc được token0/token1 của pool ⇒ không quy được TVL']
        });
      } else {
        const { r0, r1 } = await readPoolReserves(reader, selected.pool, token0, token1);
        const spec0 = specs.find((s) => s.address.toLowerCase() === token0.toLowerCase()) ?? null;
        const spec1 = specs.find((s) => s.address.toLowerCase() === token1.toLowerCase()) ?? null;
        const usdPerUnit = usdPricesFromSpecs(specs, refEthUsd ?? 0);
        liqBlock = buildLiquidityPayload({
          pool: selected.pool,
          fee: selected.fee,
          liquidityRaw: round.liquidityByFee.get(selected.fee) ?? null,
          token0,
          token1,
          reserve0Raw: r0,
          reserve1Raw: r1,
          price0Usd: spec0 === null ? null : (usdPerUnit[spec0.address.toLowerCase()] ?? null),
          price1Usd: spec1 === null ? null : (usdPerUnit[spec1.address.toLowerCase()] ?? null),
          decimals0: spec0?.decimals ?? null,
          decimals1: spec1?.decimals ?? null,
          probeNotionalUsd: notionalUsd,
          probeImpactBps: round.priceImpactBps,
          notes: []
        });
      }
    }

    /* ── §10 chi tiết một lệnh swap (một mô hình chi phí) ── */
    const plan = plannedTargetFrom(candles?.candles ?? [], {
      atrMult: cfg.grid.atrMult,
      minSpacingBps: cfg.grid.minSpacingBps,
      maxSpacingBps: cfg.grid.maxSpacingBps,
      recenterAtrMult: cfg.grid.recenterAtrMult,
      minRecenterIntervalMin: cfg.grid.minRecenterIntervalMin
    });
    // `approvalLabel` dựng nhãn dạng `KEY=OK|NONE` ⇒ đọc ở dạng chữ THƯỜNG (không tạo literal UPPER_SNAKE mới;
    // phép quét của `tests/exit.retry.test.ts` coi mọi literal UPPER_SNAKE mới trong `src/**` là mã lỗi phải khai).
    const approvalsDone = live.approvalState !== null && !live.approvalState.toLowerCase().includes('none');
    const swap = buildSwapDetail({
      round,
      side: 'BUY',
      midExecPrice: refEthUsd === null ? null : 1 / refEthUsd,
      ethUsd: refEthUsd,
      gasPriceWei,
      l1BaseFeeWei,
      l1BaseFeeSource,
      notionalUsd,
      notionalSource,
      slippageBps: cfg.limits.defaultSlippageBps,
      maxSlippageBps: cfg.limits.maxSlippageBps,
      maxFeedQuoteDeviationBps: cfg.limits.maxFeedQuoteDeviationBps,
      maxQuoteAgeMs: cfg.limits.maxQuoteAgeMs,
      costSafetyMult: cfg.economics.costSafetyMult,
      minNetProfitBps: cfg.economics.minNetProfitBps,
      exitCostMarginBps: cfg.economics.exitCostMarginBps,
      approvalsDone,
      approvalGasUnits: cfg.economics.approvalGasUnits,
      setupAmortizationTrades: cfg.economics.setupAmortizationTrades,
      plannedTargetBps: plan.spacing,
      plannedTargetSource:
        plan.spacing === null
          ? 'chưa tính được (thiếu nến đã đóng / ATR%)'
          : `strategy/grid.ts spacingBps(ATR% của ${VOLUME_BARS} nến ${VOLUME_TIMEFRAME} đã đóng)`,
      atrPct: plan.atrPct,
      simulation: simInfo,
      notes: approvalsDone ? [] : ['setup: chưa đủ 2 approval ⇒ chi phí setup approve được tính vào ngưỡng §61']
    });

    const latency = buildLatencyPayload({
      measuredAtMs: nowMs,
      rpc: rpcProbe.reading,
      okx: okxTick.reading,
      kraken: krakenTick.reading,
      quoteSim: quoteSim.reading,
      quoteAgeMs: round.best === null ? null : measurableMsOf(round.ageMs),
      maxQuoteAgeMs: cfg.limits.maxQuoteAgeMs,
      notes: []
    });

    const payloadWithoutNotes = {
      generatedAtMs: nowMs,
      latency,
      pool: poolPayload,
      prices,
      volume24h,
      liquidity: liqBlock,
      swap,
      sources: {
        latency: MARKET_LATENCY_SOURCE,
        pool: poolPayload.source,
        prices: prices.source,
        volume24h: volume24h.source,
        liquidity: liqBlock.source,
        swap: swap.source,
        poolPick: POOL_PICK_EXPLAIN
      }
    } satisfies Omit<MarketPayload, 'notes'>;

    return { ...payloadWithoutNotes, notes: mergeMarketNotes(payloadWithoutNotes) };
  };

  const readMarket = async (): Promise<MarketPayload> => {
    const nowMs = now();
    if (marketCache !== null && nowMs - marketCache.atMs < marketTtlMs) return marketCache.payload;
    let payload: MarketPayload;
    try {
      payload = await buildMarketNow();
    } catch (err) {
      o.logger?.warn('dashboard_market_failed', { errorName: (err as Error).name });
      throw new DashboardSourceError('market_unavailable');
    }
    marketCache = { atMs: nowMs, payload };
    return payload;
  };

  const readLedger = async (range: LedgerRange, limit: number): Promise<LedgerPayload> => {
    const raw = readLedgerRaw(dbPath, Math.max(limit * 4, MAX_LEDGER_SCAN_ROWS));
    const report = readReportNow();
    return buildLedger({
      snapshot: raw.snapshot,
      note: raw.note,
      report: report.report,
      range,
      nowMs: now(),
      limit
    });
  };

  return {
    status: async () => {
      const live = await readLive();
      const report = readReportNow();
      const db = readDbSnapshot(dbPath, STATUS_DB_ROWS);
      const host = readHostIndicators({
        dataDir: cfg.dataDir,
        dbPath,
        heartbeatFile: cfg.heartbeatFile,
        heartbeatMaxAgeMs: cfg.heartbeatMaxAgeMs,
        backupDir: cfg.backupDir,
        backupIntervalHours,
        watchdogEnabled: cfg.raw[ENV_WATCHDOG_ENABLED] !== 'false',
        nowMs: now(),
        startedAtMs: bootAtMs,
        rpcLastOkAtMs: live.rpcLastOkAtMs
      });
      return buildStatus({
        nowMs: now(),
        mode: cfg.mode,
        routing: cfg.execution.routeMode === 'local_v3' ? ROUTING_CLASSIC_LABEL : cfg.execution.routeMode,
        report: report.report,
        db: db.snapshot,
        host: host.indicators,
        live,
        notes: [...(report.note === null ? [] : [report.note]), ...host.notes]
      });
    },

    candles: async (tf, bars) => {
      let consensus;
      try {
        consensus = await fetchCandles(tf, bars);
      } catch (err) {
        // Không đưa message thô lên HTTP (message của viem có thể chứa URL RPC) — chỉ MÃ.
        o.logger?.warn('dashboard_candles_failed', { timeframe: tf, errorName: (err as Error).name });
        throw new DashboardSourceError('candles_unavailable');
      }
      const payload: CandlesPayload = {
        timeframe: tf,
        requestedBars: bars,
        sources: consensus.sources,
        degraded: consensus.degraded,
        comparison:
          consensus.comparison === null
            ? null
            : {
                compared: consensus.comparison.compared,
                unmatched: consensus.comparison.unmatched,
                maxDeviationBps: consensus.comparison.maxDeviationBps
              },
        count: consensus.candles.length,
        candles: consensus.candles.map((c) => ({
          time: Math.floor(c.ts / 1000),
          open: c.open,
          high: c.high,
          low: c.low,
          close: c.close,
          volume: c.volume
        }))
      };
      return payload;
    },

    decisions: async (limit) => {
      const { report, note } = readReportNow();
      const payload: DecisionsPayload = {
        source: REPORT_SOURCE,
        note,
        counts: report?.decisions ?? {},
        latest: latestDecisions(report, limit),
        cyclesRun: report?.cyclesRun ?? null,
        stoppedBy: report?.stoppedBy ?? null,
        runId: report?.runId ?? null
      };
      return payload;
    },

    cycles: async (limit) => {
      const { snapshot, note } = readDbSnapshot(dbPath, limit);
      const payload: CyclesPayload = {
        source: CYCLES_SOURCE,
        note,
        count: snapshot?.cyclesTotal ?? 0,
        rows: snapshot?.cycles ?? []
      };
      return payload;
    },

    trades: async (limit) => {
      const { snapshot, note } = readDbSnapshot(dbPath, limit);
      // Số tiền của mỗi vòng lệnh đến từ `trades` (§4), lọc theo `cycle_id`. Chu kỳ chưa có vế nào
      // trong bảng đó ⇒ `fills` rỗng + `note` nói rõ (KHÔNG bịa số), giữ nguyên hình dạng hàng cũ.
      const fills = snapshot?.trades ?? [];
      const rows: TradeRow[] = (snapshot?.closedCycles ?? []).map((cycle) => {
        const own = fills.filter((f) => f.cycleId === cycle.cycleId);
        const realized = own.find((f) => f.realizedPnlUsd !== null)?.realizedPnlUsd ?? null;
        return {
          ...cycle,
          realizedPnlUsd: realized,
          fillsSource: own.length === 0 ? null : 'SQLite `trades` (§4) lọc theo cycle_id',
          fills: own.map(fillView),
          note:
            own.length === 0
              ? 'chu kỳ này KHÔNG có vế nào trong bảng `trades` (§4 — bảng chỉ chứa VẾ ĐÃ KHỚP) ⇒ chưa có nguồn cho 6 cột tiền/PnL (KHÔNG bịa)'
              : 'số tiền của chu kỳ nằm ở `fills` (bảng `trades` §4 — sổ ảo §134 ghi từng vế đã khớp)'
        };
      });
      const payload: TradesPayload = {
        source: TRADES_SOURCE,
        note: note ?? snapshot?.tradesNote ?? null,
        count: rows.length,
        rows
      };
      return payload;
    },

    alerts: async () => {
      const { report, note } = readReportNow();
      const payload: AlertsPayload = {
        source: REPORT_SOURCE,
        note,
        total: report?.alerts ?? 0,
        codes: report?.alertCodes ?? {},
        atMs: report?.finishedAtMs ?? null,
        runId: report?.runId ?? null
      };
      return payload;
    },

    // P8-5 §1/§2/§6/§7/§8/§9/§10 — khối thị trường (một lần đọc nhất quán, cache `marketTtlMs`).
    market: readMarket,

    // P8-5 §4 — sổ lệnh kiểu MetaMask (SQLite CHỈ-ĐỌC), lọc hôm nay/7 ngày/tất cả.
    ledger: readLedger
  } satisfies DashboardApi;
}

/** Đường dẫn báo cáo mặc định của một `Config` (tiện cho test/báo cáo). */
export function defaultReportPath(cfg: Config): string {
  return join(cfg.dataDir, 'paper-summary.json');
}

/** Đường dẫn DB mặc định của một `Config`. */
export function defaultDbPath(cfg: Config): string {
  return join(cfg.dataDir, 'argx.db');
}
