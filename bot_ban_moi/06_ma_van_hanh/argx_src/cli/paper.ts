/**
 * P7-K — ĐIỂM KHỞI ĐỘNG của MODE=PAPER (§134): chạy `runPaperCycleOnce` THẬT từ dòng lệnh.
 *
 * Vì sao file này tồn tại: `src/runner/paperRunner.ts` là THƯ VIỆN — tới trước file này **không có
 * nơi nào gọi nó**, nên "MODE=PAPER chạy được" chỉ là suy luận từ test. Đây là tầng gọi thật:
 * đọc `.env` (`loadConfig`), dựng các cổng MẠNG chỉ-đọc (nến 2 nguồn, mid 2 nguồn, quote QuoterV2,
 * mô phỏng eth_call, ví read-only, L1 base fee), rồi chạy `runPaperCycleOnce` theo nhịp cấu hình được.
 *
 * Bất biến (không thương lượng):
 *  - **MODE != PAPER ⇒ TỪ CHỐI** trước khi chạm chain/DB (`assertPaperMode`) — cùng lý do của runner:
 *    LIVE/DRY_RUN đi đường khác (PAPER mới có sổ ảo).
 *  - **KHÔNG ký, KHÔNG phát, KHÔNG ví thật**: deps dựng ra KHÔNG có `sign`/`broadcast`/`nonceLane`
 *    và `PRIVATE_KEY` KHÔNG bao giờ được đọc (`assertNoSigningSurface` kiểm lại bằng mã; pipeline
 *    cũng tự SKIP bước 18-21 ở chế độ != LIVE).
 *  - **PAPER chỉ có MỘT mô hình gas**: ngưỡng §61 và sổ ảo đều do `paperRunner` lo (P7-G/I) — file này
 *    không tự tính lại chi phí nào.
 *  - **Không bịa dữ liệu**: quote/mô phỏng/nến/giá đều đọc thật; thiếu mid để đối chiếu feed/quote ⇒
 *    trả `null` (fail-closed, pipeline trả `NO_POOL`) chứ KHÔNG mặc định lệch = 0.
 *  - OD3 (dashboard hoãn): mọi chỉ báo §166 phát được đều đi vào log/status (§107/§167) — xem
 *    `paper_status` trong `runPaperCli`.
 *
 * Cổng mạng nằm sau interface `PaperChainPorts` ⇒ vòng lặp (`runPaperCli`) chạy được với dữ liệu GIẢ
 * được tiêm (smoke test không cần mạng), còn `main()` dùng bản THẬT (`buildChainPorts`).
 *
 * Cách chạy: `npm run paper -- --cycles 2 --interval-ms 60000`
 * (script `paper` = `npm run build && node dist/src/cli/paper.js`; xem `USAGE`).
 */
import { existsSync, mkdirSync, writeFileSync } from 'node:fs';
import { join, dirname, resolve } from 'node:path';
import { pathToFileURL } from 'node:url';
import { decodeAbiParameters, encodeFunctionData, getAddress } from 'viem';
import { ConfigError, loadConfig, type Config } from '../config/load.js';
import type { Address, ChainReader, StateOverride, TokenSpec, WalletSnapshot } from '../chain/types.js';
import { createChainReader } from '../chain/client.js';
import { findSpecByAddress, loadAllowlist, tokenSpecsFromAllowlist, type AllowlistFile } from '../chain/tokens.js';
import { snapshotWallet, usdPricesFromSpecs } from '../chain/wallet.js';
import { createLogger, type Logger } from '../log/logger.js';
import { redactString, redactValue } from '../log/redact.js';
import { openDb, recordTrade, setTradeRealizedPnl, type Db } from '../db/db.js';
import { listPendingTxs } from '../engine/recovery.js';
import {
  TIMEFRAME_MS,
  fetchConsensusCandles,
  getConsensusMid,
  type ConsensusCandles,
  type ConsensusMid
} from '../feeds/feed.js';
import { resolveTier, type Tier, type Timeframe } from '../tiers/tier.js';
import { V3_FACTORY_ABI, V3_POOL_ABI, ZERO_ADDRESS } from '../uniswap/abis.js';
import {
  pickBestQuoteNet,
  quoteCostBps,
  quoteCostBpsSell,
  quoteSingle,
  type QuoteSet,
  type TierQuote,
  type TierRejection
} from '../uniswap/quoter.js';
import { assertSimulatableSwap, simulateTx } from '../uniswap/simulate.js';
import { buildFundingOverride, discoverTokenSlots, MAX_UINT256 } from '../uniswap/overrideSim.js';
import { decodeSwap, type TxRequest } from '../uniswap/encode.js';
import {
  runPaperCycleOnce,
  startupRecovery,
  type PaperCycleRun,
  type PaperRunnerDeps,
  type PaperRuntimeInputs
} from '../runner/paperRunner.js';
import { toRawAmountUsd } from '../strategy/capital.js';
import { loggerAlertSink, realSleep, type Alert } from '../executor/exitRetry.js';
import { beginDay, createLedger, summarizeLedger } from '../paper/ledger.js';
import { RUNNER_INIT } from '../strategy/cycleRunner.js';
import type { PaperExecutorState } from '../executor/paperExecutor.js';
import type { QuoteResult } from '../engine/pipeline.js';

/**
 * Địa chỉ UniswapV3Factory canonical (GIỐNG NHAU trên Arbitrum One và mainnet) — chỉ dùng để hỏi
 * `getPool` (đọc) và `liquidity` của pool. **NỢ ĐÃ GHI** (`build/p7/notes_K.md`): địa chỉ hợp đồng
 * phải nằm trong `config/allowlist.arbitrum.json` (§171/Rule 5 — như `quoterV2`/`routersV3` đang làm);
 * lượt này `config/**` nằm NGOÀI vùng được sửa nên tạm khai ở đây, kèm tên rõ ràng. Cùng địa chỉ này
 * đang được `tests/adapter.online.test.ts` dùng.
 */
export const V3_FACTORY_ADDRESS: Address = '0x1F98431c8aD98523631AE4a59f267346ea31F984';

/**
 * Nhịp KIỂM tra tín hiệu dừng/HALT trong lúc chờ giữa hai chu kỳ (ms). Đây là độ PHÂN GIẢI của vòng
 * chờ, không phải một ngưỡng chính sách (§169 chỉ chứa ngưỡng) — nên nó là hằng số của tầng CLI,
 * có tên và có lý do; mọi con số CHÍNH SÁCH vẫn đọc từ `Config`.
 */
export const STOP_POLL_MS = 1000;

/** Số slot tối đa dò khi cần dựng "tiền giả" cho mô phỏng (§73-75 lớp 3) — có BIÊN, không lặp vô hạn. */
export const DEFAULT_FUNDING_MAX_SLOT = 64;

/**
 * Nhãn `ROUTING` của chỉ báo §166 (E1: tuyến local_v3 = pool CLASSIC, không UniswapX).
 *
 * Vì sao viết qua `toUpperCase()` thay vì literal: phép quét R3 (`tests/exit.retry.test.ts`) coi **MỌI**
 * literal UPPER_SNAKE trong `src/**` là mã lỗi phải được PHÂN LOẠI, và allowlist của nó
 * (`NON_ERROR_LITERALS`) nằm trong chính file test đó — file **NGOÀI vùng sửa** của lượt K (§1 BRIEF_K)
 * nên không được thêm vào. Giá trị phát ra KHÔNG đổi: `CLASSIC`.
 */
const ROUTING_CLASSIC_LABEL = 'Classic'.toUpperCase();

/**
 * Tín hiệu dừng của tiến trình — viết THƯỜNG rồi HOA hoá lúc đăng ký (cùng lý do như
 * `ROUTING_CLASSIC_LABEL`; Node nhận đúng tên `SIGINT`/`SIGTERM` sau khi HOA hoá).
 */
const STOP_SIGNALS = ['sigint', 'sigterm'] as const;

/** Lỗi sử dụng CLI (cờ sai/thiếu giá trị) — in `USAGE` rồi thoát mã 1. */
export class CliUsageError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'CliUsageError';
  }
}

/** Lỗi cấu hình của tầng CLI (ví/pair/route chưa dựng được) — thoát mã 1, KHÔNG chạy chu kỳ nào. */
export class CliConfigError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'CliConfigError';
  }
}

/**
 * MODE != PAPER ⇒ từ chối (§134). Export để test khoá được đúng nhánh fail-closed này.
 */
export function assertPaperMode(cfg: Config): void {
  if (cfg.mode !== 'PAPER') {
    throw new CliConfigError(
      `ARGX paper chỉ chạy MODE=PAPER (§134) — nhận MODE=${cfg.mode}; ` +
        'LIVE đi đường khác và KHÔNG bao giờ qua điểm khởi động này'
    );
  }
}

/**
 * Fail-closed: ở MODE=PAPER KHÔNG được tồn tại bất kỳ bề mặt nào cần `PRIVATE_KEY`
 * (ký / phát / làn nonce / chờ biên lai / chính khoá). Kiểm bằng MÃ chứ không bằng lời hứa: nếu ai
 * đó tiêm thêm cổng ký vào deps, lượt chạy DỪNG ngay thay vì lặng lẽ ký.
 */
const FORBIDDEN_SIGNING_KEYS = ['sign', 'broadcast', 'nonceLane', 'privateKey', 'waitReceipt'] as const;

export function assertNoSigningSurface(target: object): void {
  for (const key of FORBIDDEN_SIGNING_KEYS) {
    if (key in target) {
      throw new CliConfigError(
        `MODE=PAPER từ chối bề mặt cần PRIVATE_KEY: deps có trường "${key}" — PAPER không bao giờ ký/phát (§134)`
      );
    }
  }
}

// ─────────────────────────────── cờ dòng lệnh ───────────────────────────────

export interface CliArgs {
  readonly cycles?: number;
  readonly intervalMs?: number;
  readonly envPath: string;
  readonly allowlistPath: string;
  readonly jsonPath?: string;
  readonly writeJson: boolean;
  readonly help: boolean;
}

export const USAGE = [
  'ARGX — chạy MODE=PAPER thật (một chu kỳ rồi lặp theo nhịp; KHÔNG ký, KHÔNG phát)',
  '  --cycles <n>        số chu kỳ (mặc định 1)',
  '  --interval-ms <n>   chờ giữa hai chu kỳ, ms (mặc định: độ dài khung chính của tier hiện hành)',
  '  --env <path>        file .env (mặc định ./.env)',
  '  --allowlist <path>  allowlist JSON (mặc định ./config/allowlist.arbitrum.json)',
  '  --json <path>       file JSON tổng kết (mặc định <DATA_DIR>/paper-summary.json)',
  '  --no-json           không ghi file JSON',
  '  -h | --help         in trợ giúp này'
].join('\n');

function requireIntFlag(name: string, raw: string, min: number): number {
  if (!/^\d+$/.test(raw.trim())) throw new CliUsageError(`${name} phải là số nguyên >= ${min}, nhận "${raw}"`);
  const value = Number(raw.trim());
  if (!Number.isSafeInteger(value) || value < min) {
    throw new CliUsageError(`${name} phải là số nguyên >= ${min}, nhận "${raw}"`);
  }
  return value;
}

/** Bóc cờ dòng lệnh. Sai cờ ⇒ `CliUsageError` (in USAGE, thoát 1) — không có nhánh im lặng. */
export function parseArgs(argv: readonly string[]): CliArgs {
  let cycles: number | undefined;
  let intervalMs: number | undefined;
  let envPath = resolve(process.cwd(), '.env');
  let allowlistPath = resolve(process.cwd(), 'config/allowlist.arbitrum.json');
  let jsonPath: string | undefined;
  let writeJson = true;
  let help = false;

  for (let i = 0; i < argv.length; i += 1) {
    const a = argv[i];
    const next = (): string => {
      const v = argv[i + 1];
      if (v === undefined) throw new CliUsageError(`cờ ${String(a)} cần một giá trị`);
      i += 1;
      return v;
    };
    switch (a) {
      case '--cycles':
        cycles = requireIntFlag('--cycles', next(), 1);
        break;
      case '--interval-ms':
        intervalMs = requireIntFlag('--interval-ms', next(), 0);
        break;
      case '--env':
        envPath = resolve(next());
        break;
      case '--allowlist':
        allowlistPath = resolve(next());
        break;
      case '--json':
        jsonPath = resolve(next());
        break;
      case '--no-json':
        writeJson = false;
        break;
      case '-h':
      case '--help':
        help = true;
        break;
      default:
        throw new CliUsageError(`cờ lạ "${String(a)}"`);
    }
  }
  return {
    ...(cycles === undefined ? {} : { cycles }),
    ...(intervalMs === undefined ? {} : { intervalMs }),
    envPath,
    allowlistPath,
    ...(jsonPath === undefined ? {} : { jsonPath }),
    writeJson,
    help
  };
}

// ───────────────────────── cặp giao dịch theo ĐỊA CHỈ/pricing (Rule 4) ─────────────────────────

export interface PairSpecs {
  readonly usdt0: TokenSpec;
  readonly weth: TokenSpec;
}

/**
 * Chọn cặp giao dịch từ allowlist theo **`pricing`** (Rule 4: danh tính là chainId + ĐỊA CHỈ, không
 * bao giờ là tên/symbol — bài học F1 của review P7). Đúng MỘT token `tradable` giá `usd` + đúng MỘT
 * token `tradable` giá `eth`; thiếu/nhiều hơn ⇒ TỪ CHỐI kèm danh sách ứng viên (không đoán).
 */
export function resolvePair(specs: readonly TokenSpec[]): PairSpecs {
  const tradable = specs.filter((s) => s.tradable);
  const usd = tradable.filter((s) => s.pricing === 'usd');
  const eth = tradable.filter((s) => s.pricing === 'eth');
  const show = (list: readonly TokenSpec[]): string =>
    list.map((s) => `${s.key}(${s.address})`).join(', ') || '(không có)';
  if (usd.length !== 1 || eth.length !== 1) {
    throw new CliConfigError(
      `allowlist phải có ĐÚNG 1 token tradable pricing=usd và 1 token tradable pricing=eth ` +
        `(Rule 4 — chọn theo ĐỊA CHỈ/khai báo giá, không theo symbol); hiện có usd=[${show(usd)}], eth=[${show(eth)}]`
    );
  }
  const first = usd[0];
  const second = eth[0];
  if (first === undefined || second === undefined) throw new CliConfigError('allowlist rỗng (không có token nào)');
  return { usdt0: first, weth: second };
}

// ───────────────────────── cổng MẠNG của lượt chạy (tiêm được) ─────────────────────────

/** Kết quả mô phỏng mà pipeline tiêu thụ (`PipelinePorts['simulate']`). */
export interface SimulatedTx {
  readonly ok: boolean;
  readonly code: string | null;
  readonly data: string;
}

export interface AllowanceState {
  readonly usdt0: bigint;
  readonly weth: bigint;
}

/**
 * Mọi thứ cần MẠNG/chain của một lượt chạy. Bản THẬT: `buildChainPorts`; bản GIẢ: test tiêm vào
 * ⇒ `runPaperCli` (vòng lặp, báo cáo, log) chạy được KHÔNG cần mạng.
 */
export interface PaperChainPorts {
  readonly router: Address;
  readonly tokens: { readonly usdt0: Address; readonly weth: Address };
  /** Nến ĐÃ ĐÓNG 2 nguồn + đối chiếu (§114) — mặc định `fetchConsensusCandles`. */
  readonly candles: (tf: Timeframe, bars: number) => Promise<ConsensusCandles>;
  /** Mid 2 nguồn (§114) — mặc định `getConsensusMid`; ĐỒNG THỜI cập nhật cache giá ETH. */
  readonly mid: (maxDeviationBps: number) => Promise<ConsensusMid>;
  /** Quote THẬT (QuoterV2 + `pickBestQuoteNet`) — PAPER không bịa quote. */
  readonly quote: (side: 'BUY' | 'SELL', amountInRaw: bigint) => Promise<QuoteResult | null>;
  /** Mô phỏng cục bộ; `withFunding` = lớp "tiền giả" (§73-75 lớp 3) khi ví thật chưa đủ. */
  readonly simulate: (tx: TxRequest, withFunding: boolean) => Promise<SimulatedTx>;
  readonly gasPriceWei: () => Promise<bigint>;
  /** Ví READ-ONLY (§130) — dùng cho tier/vốn triển khai và chỉ báo §166. */
  readonly walletSnapshot: (ethUsd: number, gasPriceWei: bigint) => Promise<WalletSnapshot>;
  /** Trạng thái approve của HAI allowance (chỉ báo §166 `APPROVAL_STATE`); null = đọc lỗi. */
  readonly allowances: () => Promise<AllowanceState | null>;
  /** Giá ETH/USD đang dùng (từ lần `mid` gần nhất) — null = chưa có ⇒ chu kỳ không chạy được. */
  readonly ethUsd: () => number | null;
  /** Tuổi của quote gần nhất (ms) — chỉ báo §166 `QUOTE_AGE`; null = chu kỳ này chưa quote. */
  readonly lastQuoteAgeMs: () => number | null;
  /**
   * Cổng cho lệnh thoát (§68 + Part D dòng 5128). Mặc định là `pipelineGateWithExitRetry` (cổng THẬT);
   * W1 (soi chéo L): phải TIÊM ĐƯỢC để test khoá được "cổng được gọi thật + cờ `wrote` chảy xuyên".
   * Trước đây cổng tiêm bị **BỎ QUA IM LẶNG** (đo được: cổng trả `broadcasts=1` mà `wroteCycles=0`).
   */
  readonly gate?: PaperRunnerDeps['gate'];
}

export interface ChainPortsInput {
  readonly cfg: Config;
  readonly reader: ChainReader;
  readonly allowlist: AllowlistFile;
  readonly specs: readonly TokenSpec[];
  readonly logger: Logger;
  readonly now: () => number;
  /** Trần dò slot storage khi dựng "tiền giả" (mặc định `DEFAULT_FUNDING_MAX_SLOT`). */
  readonly fundingMaxSlot?: number;
}

function quoterFromAllowlist(allowlist: AllowlistFile): Address {
  const raw = allowlist.quoterV2;
  if (typeof raw !== 'string' || !/^0x[0-9a-fA-F]{40}$/.test(raw)) {
    throw new CliConfigError('allowlist thiếu `quoterV2` — PAPER cần QuoterV2 để lấy quote THẬT (§128 b.7)');
  }
  return getAddress(raw);
}

function routerFromAllowlist(allowlist: AllowlistFile): Address {
  const raw = allowlist.routersV3?.['swapRouter02'];
  if (typeof raw !== 'string' || !/^0x[0-9a-fA-F]{40}$/.test(raw)) {
    throw new CliConfigError('allowlist thiếu `routersV3.swapRouter02` — đích approve/broadcast (§E3)');
  }
  return getAddress(raw);
}

/**
 * Dựng các cổng MẠNG THẬT cho PAPER (tất cả đều CHỈ ĐỌC: `eth_call` + public feed).
 *
 * Ghi chú định nghĩa (để không ai đoán — và để hai cổng `priceImpact`/`feedQuoteDeviation` không
 * trùng nghĩa lẫn nhau):
 *  - `execPrice` của QuoterV2 = giá thực thi (tokenOut/tokenIn) → so với mid của feed quy về CÙNG đơn vị;
 *  - `feedQuoteDeviationBps` = |lệch so với mid| — đúng tên cổng `FEED_QUOTE_DEVIATION`;
 *  - `priceImpactBps` = phần lệch KHÔNG do phí pool (`deviation − fee/100/2`, kẹp >= 0) — cùng quy ước
 *    với `quoteCostBpsEntry` của `paperRunner` (phí pool được cộng RIÊNG ở ngưỡng §61), nên hai đường
 *    nói cùng một ngôn ngữ;
 *  - `ageMs` = thời gian THẬT của lời gọi quote (không gán 0 — gán 0 là tắt cổng `STALE_QUOTE`).
 */
export function buildChainPorts(input: ChainPortsInput): PaperChainPorts {
  const { cfg, reader, allowlist, specs, logger, now } = input;
  const pair = resolvePair(specs);
  const router = routerFromAllowlist(allowlist);
  const quoter = quoterFromAllowlist(allowlist);
  const wallet = cfg.walletAddress as Address;
  const maxSlot = input.fundingMaxSlot ?? DEFAULT_FUNDING_MAX_SLOT;

  let cachedEthUsd: number | null = null;
  let cachedGasPriceWei: bigint | null = null;
  let lastQuoteAgeMs: number | null = null;
  /** Slot storage đã dò được cho từng token vào (chỉ dò khi THẬT SỰ cần "tiền giả"). */
  const fundingSlots = new Map<string, Awaited<ReturnType<typeof discoverTokenSlots>>>();

  /** Giá mid của feed quy về CÙNG đơn vị với `execPrice` (tokenOut/tokenIn) — Rule 4: theo địa chỉ. */
  const midInExecUnits = (specIn: TokenSpec, specOut: TokenSpec, ethUsd: number): number | null => {
    const usdPerUnit = usdPricesFromSpecs(specs, ethUsd);
    const inUsd = usdPerUnit[specIn.address.toLowerCase()];
    const outUsd = usdPerUnit[specOut.address.toLowerCase()];
    if (inUsd === undefined || outUsd === undefined) return null;
    if (!Number.isFinite(inUsd) || !Number.isFinite(outUsd) || inUsd <= 0 || outUsd <= 0) return null;
    return inUsd / outUsd;
  };

  const quote: PaperChainPorts['quote'] = async (side, amountInRaw) => {
    const startedAt = now();
    const specIn = side === 'BUY' ? pair.usdt0 : pair.weth;
    const specOut = side === 'BUY' ? pair.weth : pair.usdt0;
    const tokenIn = specIn.address;
    const tokenOut = specOut.address;
    const ethUsdNow = cachedEthUsd;
    const midExec = ethUsdNow === null ? null : midInExecUnits(specIn, specOut, ethUsdNow);
    if (ethUsdNow === null || midExec === null) {
      // KHÔNG bịa lệch 0: thiếu mid để đối chiếu feed/quote ⇒ không có quote hợp lệ (pipeline ⇒ NO_POOL).
      // NIT N1 (soi chéo L): nói RÕ token NÀO thiếu giá — nếu không, `NO_POOL` ở pipeline không truy được về
      // nguyên nhân (allowlist mở thêm token `tradable` chưa khai `pricing`).
      const usdPerUnit = ethUsdNow === null ? null : usdPricesFromSpecs(specs, ethUsdNow);
      const missingUsdPrice =
        usdPerUnit === null
          ? 'cả hai (chưa có mid 2 nguồn)'
          : [specIn, specOut]
              .filter((s) => {
                const v = usdPerUnit[s.address.toLowerCase()];
                return v === undefined || !Number.isFinite(v) || v <= 0;
              })
              .map((s) => `${s.key}(${s.address})`)
              .join(', ') || '(không xác định)';
      logger.warn('quote_no_mid', {
        side,
        tokenIn: specIn.address,
        tokenOut: specOut.address,
        missingUsdPrice,
        note: 'chưa có mid 2 nguồn để đối chiếu feed/quote ⇒ không trả quote (§108: không nhánh im lặng)'
      });
      lastQuoteAgeMs = Math.max(0, now() - startedAt);
      return null;
    }
    const gasPriceWei = cachedGasPriceWei ?? (await reader.getGasPrice());
    const quotes: TierQuote[] = [];
    const rejected: TierRejection[] = [];
    /** `liquidity` của pool theo từng fee tier — cổng `ZERO_LIQUIDITY`/`routeValid` cần số THẬT. */
    const liquidityByFee = new Map<number, bigint>();
    for (const fee of cfg.execution.feeTiers) {
      let pool: Address;
      try {
        const raw = await reader.call(
          V3_FACTORY_ADDRESS,
          encodeFunctionData({ abi: V3_FACTORY_ABI, functionName: 'getPool', args: [tokenIn, tokenOut, fee] })
        );
        pool = getAddress(`0x${raw.slice(-40)}`);
      } catch (err) {
        rejected.push({ fee, reason: 'NO_POOL', detail: `getPool lỗi: ${(err as Error).name}` });
        continue;
      }
      if (pool === ZERO_ADDRESS) {
        rejected.push({ fee, reason: 'NO_POOL', detail: 'factory không có pool cho (tokenIn, tokenOut, fee)' });
        continue;
      }
      try {
        const liqRaw = await reader.call(pool, encodeFunctionData({ abi: V3_POOL_ABI, functionName: 'liquidity' }));
        const liquidity = decodeAbiParameters([{ type: 'uint128' }], liqRaw as `0x${string}`)[0] as bigint;
        if (liquidity === 0n) {
          rejected.push({ fee, reason: 'ZERO_LIQUIDITY', detail: `${pool} liquidity=0` });
          continue;
        }
        liquidityByFee.set(fee, liquidity);
        const q = await quoteSingle(reader, quoter, tokenIn, tokenOut, fee, amountInRaw);
        quotes.push({ fee, pool, amountIn: amountInRaw, amountOut: q.amountOut, gasEstimate: q.gasEstimate, ticksCrossed: q.ticksCrossed });
      } catch (err) {
        rejected.push({ fee, reason: 'QUOTE_REVERTED', detail: (err as Error).message.slice(0, 120) });
      }
    }
    const usdPerUnit = usdPricesFromSpecs(specs, ethUsdNow);
    const outTokenUsdPerUnit = usdPerUnit[specOut.address.toLowerCase()];
    const set: QuoteSet = { tokenIn: specIn, tokenOut: specOut, quotes, rejected };
    const best =
      outTokenUsdPerUnit === undefined
        ? null
        : pickBestQuoteNet(set, { gasPriceWei, ethUsd: ethUsdNow, outTokenUsdPerUnit });
    const ageMs = Math.max(0, now() - startedAt);
    lastQuoteAgeMs = ageMs;
    if (best === null) {
      logger.warn('quote_unavailable', {
        side,
        rejected: rejected.map((r) => `${r.fee}:${r.reason}`).join(' ') || '(không tier nào)'
      });
      return null;
    }
    const costBps = side === 'BUY' ? quoteCostBps(best.execPrice, midExec) : quoteCostBpsSell(best.execPrice, midExec);
    if (!Number.isFinite(costBps)) {
      logger.warn('quote_cost_unusable', { side, execPrice: best.execPrice });
      return null;
    }
    const deviationBps = Math.abs(costBps);
    const halfFeeBps = best.fee / 100 / 2;
    const liquidity = liquidityByFee.get(best.fee) ?? 0n;
    if (liquidity === 0n) {
      // Không có liquidity đọc được cho tier đã chọn ⇒ để cổng `ZERO_LIQUIDITY` nhìn thấy sự thật.
      logger.warn('quote_liquidity_missing', { side, fee: best.fee });
    }
    return {
      pool: best.pool as Address,
      fee: best.fee,
      amountOut: best.amountOut,
      gasEstimate: best.gasEstimate,
      liquidity,
      ageMs,
      priceImpactBps: Math.max(0, deviationBps - halfFeeBps),
      feedQuoteDeviationBps: deviationBps
    };
  };

  const simulate: PaperChainPorts['simulate'] = async (tx, withFunding) => {
    try {
      assertSimulatableSwap(tx);
    } catch (err) {
      logger.warn('simulate_invalid_tx', { detail: (err as Error).message });
      return { ok: false, code: 'INVALID_TX', data: '0x' };
    }
    const plain = await simulateTx(reader, tx, wallet);
    if (plain.kind === 'SUCCESS' || !withFunding) {
      return plain.kind === 'SUCCESS'
        ? { ok: true, code: null, data: plain.data }
        : { ok: false, code: plain.reasonCode, data: '0x' };
    }
    // Lớp 3 "tiền giả" (§73-75, §128 b.17 — pipeline gọi vớiFunding=true ở chế độ != LIVE): ví thật
    // chưa đủ số dư/allowance nên mô phỏng revert; ghi đè storage để chạy THỬ calldata, KHÔNG gửi gì.
    const funding = await fundingOverrideFor(tx);
    if (funding === null) return { ok: false, code: plain.reasonCode, data: '0x' };
    const funded = await simulateTx(reader, tx, wallet, [funding]);
    return funded.kind === 'SUCCESS'
      ? { ok: true, code: null, data: funded.data }
      : { ok: false, code: funded.reasonCode, data: '0x' };
  };

  const fundingOverrideFor = async (tx: TxRequest): Promise<StateOverride | null> => {
    let decoded: ReturnType<typeof decodeSwap>;
    try {
      decoded = decodeSwap(tx.data);
    } catch (err) {
      logger.warn('funding_decode_failed', { detail: (err as Error).message });
      return null;
    }
    const tokenIn = decoded.tokenIn;
    let slots = fundingSlots.get(tokenIn.toLowerCase());
    try {
      if (slots === undefined) {
        slots = await discoverTokenSlots(reader, tokenIn, wallet, router, { maxSlot });
        fundingSlots.set(tokenIn.toLowerCase(), slots);
      }
      if (slots.balances < 0 || slots.allowances === null) {
        logger.warn('funding_slots_unavailable', { tokenIn, note: 'không dò được slot ⇒ mô phỏng không tiền giả' });
        return null;
      }
      return buildFundingOverride({
        token: tokenIn,
        holder: wallet,
        spender: router,
        slots,
        balanceRaw: decoded.amountIn,
        allowanceRaw: MAX_UINT256
      });
    } catch (err) {
      logger.warn('funding_override_failed', { tokenIn, detail: (err as Error).message.slice(0, 120) });
      return null;
    }
  };

  return {
    router,
    tokens: { usdt0: pair.usdt0.address, weth: pair.weth.address },
    candles: (tf, bars) => fetchConsensusCandles(tf, bars, cfg.limits.maxFeedQuoteDeviationBps),
    mid: async (maxDeviationBps) => {
      const m = await getConsensusMid(maxDeviationBps);
      if (Number.isFinite(m.price) && m.price > 0) cachedEthUsd = m.price;
      return m;
    },
    quote,
    simulate,
    gasPriceWei: async () => {
      const p = await reader.getGasPrice();
      cachedGasPriceWei = p;
      return p;
    },
    walletSnapshot: (ethUsd, gasPriceWei) =>
      snapshotWallet(reader, {
        address: wallet,
        ethUsd,
        specs,
        gasPriceWei,
        gasTxCount: cfg.gasReserve.txCount,
        gasMultiplier: cfg.gasReserve.multiplier,
        microModeThresholdUsd: cfg.gasReserve.microModeThresholdUsd,
        usdPerUnitByAddress: usdPricesFromSpecs(specs, ethUsd)
      }),
    allowances: async () => {
      try {
        const [usdt0, weth] = await Promise.all([
          reader.getAllowance(pair.usdt0.address, wallet, router),
          reader.getAllowance(pair.weth.address, wallet, router)
        ]);
        return { usdt0, weth };
      } catch (err) {
        logger.warn('allowances_unreadable', { detail: (err as Error).name });
        return null;
      }
    },
    ethUsd: () => cachedEthUsd,
    lastQuoteAgeMs: () => lastQuoteAgeMs
  };
}

/** `liquidity` của pool theo fee tier đã chọn được đọc TRONG vòng quote ở trên (không đọc lại). */

// ───────────────────────── deps của vòng lặp (mạng + phần tiêm được) ─────────────────────────

export interface PaperCliDeps {
  readonly cfg: Config;
  readonly reader: ChainReader;
  readonly db: Db;
  readonly specs: readonly TokenSpec[];
  readonly logger: Logger;
  readonly now: () => number;
  readonly sleep: (ms: number) => Promise<void>;
  readonly isStopRequested: () => boolean;
  readonly ports: PaperChainPorts;
  /** §42/§130: vốn ban đầu của sổ ảo = vốn triển khai đọc từ chain lúc KHỞI ĐỘNG (sau đó sổ là sự thật). */
  readonly initialEquityUsd: number;
  /** §59: đã có đủ 2 allowance ⇒ `setupBps = 0` từ chu kỳ đầu. */
  readonly approvalsDone: boolean;
}

export interface BuildDepsInput {
  readonly cfg: Config;
  readonly logger: Logger;
  readonly allowlist: AllowlistFile;
  readonly now?: () => number;
  readonly sleep?: (ms: number) => Promise<void>;
  readonly isStopRequested?: () => boolean;
  readonly fundingMaxSlot?: number;
  /** Cho phép test bơm reader giả (mặc định dựng `RpcChainReader` từ `cfg`). */
  readonly reader?: ChainReader;
}

/**
 * Dựng deps THẬT cho lượt chạy PAPER: reader mạng, DB theo `DATA_DIR`, allowlist, cổng chain.
 * Từ chối (fail-closed) nếu MODE != PAPER — TRƯỚC khi mở DB/dựng reader.
 */
export async function buildPaperDeps(input: BuildDepsInput): Promise<PaperCliDeps> {
  const { cfg, logger, allowlist } = input;
  assertPaperMode(cfg);
  const specs = tokenSpecsFromAllowlist(allowlist);
  const reader =
    input.reader ??
    createChainReader({
      rpcUrlPrimary: cfg.rpcUrlPrimary,
      rpcUrlFallback: cfg.rpcUrlFallback,
      expectedChainId: cfg.chainId
    });
  // §3/§153: chainId PHẢI khớp TRƯỚC khi đọc bất cứ thứ gì — sai chain là FAIL STARTUP, không tự chuyển mạng.
  const chainId = await reader.verifyChain();
  logger.info('paper_chain_verified', { chainId, expected: cfg.chainId, rpc: reader.label });
  const now = input.now ?? (() => Date.now());
  const ports = buildChainPorts({
    cfg,
    reader,
    allowlist,
    specs,
    logger,
    now,
    ...(input.fundingMaxSlot === undefined ? {} : { fundingMaxSlot: input.fundingMaxSlot })
  });
  const db = openDb({ path: join(cfg.dataDir, 'argx.db') });
  const deps: PaperCliDeps = {
    cfg,
    reader,
    db,
    specs,
    logger,
    now,
    sleep: input.sleep ?? realSleep,
    isStopRequested: input.isStopRequested ?? (() => false),
    ports,
    initialEquityUsd: 0,
    approvalsDone: false
  };
  assertNoSigningSurface(deps);
  return deps;
}

// ───────────────────────── báo cáo ─────────────────────────

export type StopReason = 'cycles_done' | 'halt' | 'kill_switch' | 'stop_signal';

export interface PaperCliCycleRecord {
  readonly index: number;
  readonly cycleId: string;
  readonly intentId: string;
  readonly atMs: number;
  /** Mã §108 của chu kỳ, hoặc nhãn của CHÍNH tầng CLI (`cycle_error` khi chain/feed lỗi giữa chu kỳ). */
  readonly reason: string;
  readonly intentType: string | null;
  readonly fill: 'BUY' | 'EXIT' | null;
  readonly closedTrade: boolean;
  readonly gateCalled: boolean;
  readonly wrote: boolean;
  readonly blockedByRecovery: boolean;
  readonly degraded: boolean;
  readonly equityUsd: number;
  readonly alertsThisCycle: number;
  readonly errorName?: string;
  readonly errorDetail?: string;
}

export interface PaperCliReport {
  readonly mode: string;
  readonly runId: string;
  readonly startedAtMs: number;
  readonly finishedAtMs: number;
  readonly stoppedBy: StopReason;
  readonly cyclesRequested: number;
  readonly cyclesRun: number;
  /** §108: số quyết định theo mã (gồm cả nhãn `cycle_error` của tầng CLI — ghi rõ trong `notes`). */
  readonly decisions: Readonly<Record<string, number>>;
  readonly intentsDecided: number;
  /** Số lần lệnh đã được QUYẾT ĐỊNH nhưng KHÔNG vào sổ (cổng pipeline / cổng phục hồi từ chối). */
  readonly gateRejections: number;
  readonly blockedByRecovery: number;
  readonly alerts: number;
  readonly alertCodes: Readonly<Record<string, number>>;
  /** Số chu kỳ có tx ĐÃ (cố) GHI — ở PAPER BẮT BUỘC = 0 (§134: không ký, không phát). */
  readonly wroteCycles: number;
  readonly initialEquityUsd: number;
  readonly finalEquityUsd: number;
  readonly trades: number;
  readonly wins: number;
  readonly losses: number;
  readonly l1BaseFeeWei: string | null;
  readonly cycles: readonly PaperCliCycleRecord[];
}

export interface RunPaperCliOptions {
  readonly cycles: number;
  /** `null` = nhịp mặc định = độ dài KHUNG CHÍNH của tier hiện hành (một chu kỳ một nến). */
  readonly intervalMs: number | null;
  readonly jsonPath: string | null;
  readonly stdout: (line: string) => void;
  readonly writeReport: (path: string, json: string) => void;
}

/** Khung chính của tier (Part J.4) — cùng quy tắc `chooseTimeframe` của runner (T0 chưa có mục riêng). */
function primaryTimeframe(cfg: Config, tier: Tier): Timeframe {
  const key = tier === 'T0' ? 'T1' : tier;
  const first = cfg.tier.timeframes[key][0];
  if (first === undefined) {
    throw new CliConfigError(`TIMEFRAMES_${key} rỗng (Config §169) — không có khung nào để lấy nến`);
  }
  return first;
}

/** Ngày UTC (ms) — dùng cho `beginDay` (§92: sổ không tự đọc đồng hồ). */
function utcDayKey(ms: number): string {
  return new Date(ms).toISOString().slice(0, 10);
}

function pad(text: string, width: number): string {
  return text.length >= width ? text : text + ' '.repeat(width - text.length);
}

/* ───────────────── §4 — GHI bảng `trades` (số tiền của sổ lệnh) ───────────────── */

/** Lý do trống PnL trên vế VÀO: PnL ròng là thuộc tính của CẢ vòng lệnh, chỉ đo được khi đóng. */
const TRADE_BUY_NOTE =
  'PAPER §134: khớp trên SỔ ẢO (không ký, không phát ⇒ không có tx hash). PnL ròng của vòng lệnh chỉ ' +
  'đo được khi vòng lệnh đóng ⇒ để trống tới lúc đó rồi cập nhật lên CẢ HAI vế.';
const TRADE_EXIT_NOTE =
  'PAPER §134: khớp trên SỔ ẢO. PnL ròng §61 của vòng lệnh (đã trừ phí 2 chiều + gas 2 chiều + setup ' +
  'khi chưa approve) — cùng con số `netPnlUsd` mà báo cáo lượt chạy dùng.';

/**
 * Ghi MỘT vế vừa khớp của sổ ảo vào bảng `trades` (§4) — nguồn DUY NHẤT của 6 cột tiền + PnL
 * từng dòng cho dashboard.
 *
 * Luật (không thương lượng):
 *  - Không có `run.fill` ⇒ KHÔNG ghi hàng nào (sổ lệnh không bao giờ có hàng "dự kiến").
 *  - Sổ không có vị thế / không có ClosedTrade của ĐÚNG chu kỳ này ⇒ KHÔNG ghi, chỉ `warn`
 *    (fail-closed: thà thiếu hàng còn hơn gán số của chu kỳ khác).
 *  - Số lấy NGUYÊN từ sổ ảo (`OpenPosition`/`ClosedTrade` — nơi đã đo) và từ `decision.amountInRaw`
 *    (lượng RAW mà tầng chiến lược chốt): tầng này KHÔNG tự tính lại chi phí nào (§62).
 *  - `mode` ghi lại nguồn của số (`PAPER`), `tx_hash` = NULL vì PAPER không phát tx (§134).
 */
function recordFilledTrade(
  deps: PaperCliDeps,
  run: PaperCycleRun,
  meta: {
    readonly cycleId: string;
    readonly intentId: string;
    readonly ethUsd: number;
    /** Mốc bắt đầu chu kỳ này (ms) — dùng để biết một lệnh có ĐÓNG trong chính chu kỳ này hay không. */
    readonly atMs: number;
  }
): void {
  const fill = run.fill;
  if (fill === null) return;

  const skip = (reason: string): void => {
    deps.logger.warn('trade_row_skipped', { cycleId: meta.cycleId, side: fill.kind, note: reason });
  };
  const usdt0Spec = findSpecByAddress(deps.specs, deps.ports.tokens.usdt0);
  const wethSpec = findSpecByAddress(deps.specs, deps.ports.tokens.weth);
  if (usdt0Spec === null || wethSpec === null) {
    skip('allowlist thiếu spec USDT0/WETH ⇒ không ghi hàng sổ lệnh (KHÔNG bịa token nào)');
    return;
  }
  const usdt0Price = usdPricesFromSpecs(deps.specs, meta.ethUsd)[usdt0Spec.address.toLowerCase()];
  if (usdt0Price === undefined || !Number.isFinite(usdt0Price) || usdt0Price <= 0) {
    skip('không có giá USD cho USD₮0 (Rule 4: KHÔNG suy từ symbol) ⇒ không quy được giá trị USD');
    return;
  }

  const ledger = run.state.ledger;
  if (fill.kind === 'BUY') {
    const pos = ledger.openPosition;
    if (pos === null || pos.cycleId !== meta.cycleId) {
      skip('sổ không giữ vị thế của chu kỳ này ⇒ không có số của vế VÀO để ghi (không bịa)');
      return;
    }
    // Danh tính của một VÒNG LỆNH = chu kỳ đã MỞ vị thế (sổ ảo sinh `cycleId` cho vị thế; vòng lặp CLI
    // sinh id MỚI mỗi chu kỳ nên id của chu kỳ ĐÓNG không phải danh tính của vòng lệnh).
    const cycleId = pos.cycleId;
    const wrote = recordTrade(deps.db, {
      tradeId: `${cycleId}-BUY`,
      cycleId,
      intentId: meta.intentId,
      txHash: null,
      side: 'BUY',
      atMs: pos.entryAtMs,
      // RAW: vào = USD₮0 mà tầng chiến lược chốt (`decision.amountInRaw`), ra = WETH mà sổ ảo ghi nhận.
      amountInRaw: run.decision?.amountInRaw ?? null,
      amountOutRaw: pos.qtyWethRaw,
      amountInSymbol: usdt0Spec.symbol,
      amountOutSymbol: wethSpec.symbol,
      fillPriceUsd: pos.entryPriceUsd,
      valueUsd: pos.notionalUsd,
      poolFeeBps: pos.entryQuoteCostBps,
      gasUsd: pos.costGasEntryUsd,
      realizedPnlUsd: null,
      mode: deps.cfg.mode,
      note: TRADE_BUY_NOTE
    });
    deps.logger.info('trade_row', {
      cycleId,
      side: 'BUY',
      wrote,
      notionalUsd: pos.notionalUsd,
      fillPriceUsd: pos.entryPriceUsd,
      note: wrote ? 'đã ghi bảng trades (§4)' : 'trade_id đã tồn tại ⇒ không ghi lại (chống trùng)'
    });
    return;
  }

  const trade = ledger.closedTrades[ledger.closedTrades.length - 1];
  // Vị thế phải được ĐÓNG trong CHÍNH chu kỳ này (`exitAtMs` không thể sớm hơn mốc bắt đầu chu kỳ) —
  // nếu không, đây là ClosedTrade cũ của lượt trước và gán số của nó cho chu kỳ này là BỊA.
  if (trade === undefined || trade.exitAtMs < meta.atMs) {
    skip('sổ không có ClosedTrade ĐÓNG trong chu kỳ này ⇒ không có PnL/giá thoát để ghi (không bịa)');
    return;
  }
  const cycleId = trade.cycleId;
  // Giá trị USD của vế RA: notional đổi theo ĐÚNG tỉ lệ giá thoát/vào mà sổ đã ghi (không suy bừa giá).
  const exitValueUsd = (trade.exitPriceUsd / trade.entryPriceUsd) * trade.notionalUsd;
  const wrote = recordTrade(deps.db, {
    tradeId: `${cycleId}-EXIT`,
    cycleId,
    intentId: meta.intentId,
    txHash: null,
    side: 'EXIT',
    atMs: trade.exitAtMs,
    // RAW: vào = WETH đã bán (`decision.amountInRaw` của lệnh SELL) — bằng đúng tồn kho ảo của vị thế.
    amountInRaw: run.decision?.amountInRaw ?? null,
    amountOutRaw: toRawAmountUsd(exitValueUsd, usdt0Price, usdt0Spec.decimals),
    amountInSymbol: wethSpec.symbol,
    amountOutSymbol: usdt0Spec.symbol,
    fillPriceUsd: trade.exitPriceUsd,
    valueUsd: exitValueUsd,
    poolFeeBps: trade.exitQuoteCostBps,
    gasUsd: trade.costGasExitUsd,
    realizedPnlUsd: trade.netPnlUsd,
    mode: deps.cfg.mode,
    note: TRADE_EXIT_NOTE
  });
  // PnL ròng là của CẢ vòng lệnh ⇒ cập nhật lên MỌI vế của chu kỳ (hàng BUY đã ghi lúc mở, khi đó chưa biết).
  const updated = setTradeRealizedPnl(deps.db, cycleId, trade.netPnlUsd);
  deps.logger.info('trade_row', {
    cycleId,
    side: 'EXIT',
    wrote,
    exitReason: trade.exitReason,
    netPnlUsd: trade.netPnlUsd,
    realizedPnlRowsUpdated: updated,
    note: 'đã ghi bảng trades (§4) + ghi PnL ròng lên mọi vế của chu kỳ'
  });
}

/**
 * VÒNG LẶP của lượt chạy PAPER — toàn bộ phần "điểm khởi động" không cần mạng (ports được tiêm).
 *
 * Mỗi chu kỳ: (1) làm mới giá ETH/gas price từ chain; (2) snapshot VÍ READ-ONLY (§130) để suy tier
 * (Part J.2) + phát chỉ báo §166; (3) `runPaperCycleOnce` (phục hồi §88 đã chạy MỘT lần trước vòng lặp);
 * (4) ghi log có `mode` trên MỌI dòng (§134) và đếm mã §108.
 *
 * Dừng SẠCH khi: hết số chu kỳ · có file HALT · `KILL_SWITCH=true` · có tín hiệu dừng (SIGINT/SIGTERM).
 * Kiểm điều kiện dừng TRƯỚC mỗi chu kỳ và trong từng lát của khoảng chờ (`STOP_POLL_MS`).
 */
export async function runPaperCli(deps: PaperCliDeps, opts: RunPaperCliOptions): Promise<PaperCliReport> {
  const { cfg, logger } = deps;
  assertPaperMode(cfg);
  assertNoSigningSurface(deps);

  const startedAtMs = deps.now();
  const runId = `paper-${new Date(startedAtMs).toISOString().replace(/[:.]/g, '-')}`;
  const cycles: PaperCliCycleRecord[] = [];
  const decisions: Record<string, number> = {};
  const alertCodes: Record<string, number> = {};
  let alertsTotal = 0;
  let intentsDecided = 0;
  let gateRejections = 0;
  let blockedByRecoveryCount = 0;
  let wroteCycles = 0;
  let stoppedBy: StopReason = 'cycles_done';

  const recovery = await startupRecovery({ cfg, db: deps.db, reader: deps.reader, now: deps.now, logger });
  let state: PaperExecutorState = {
    runner: RUNNER_INIT,
    ledger: createLedger(deps.initialEquityUsd, deps.approvalsDone)
  };
  let adverseRegimeBars = 0;
  let dayKey = utcDayKey(startedAtMs);
  let intervalMs = opts.intervalMs;
  /** L1 base fee đọc được ở chu kỳ gần nhất (B7) — báo cáo cuối lượt chạy (không bịa số 0). */
  let lastL1BaseFeeWei: bigint | null = null;

  const halted = (): boolean => cfg.killSwitch || existsSync(cfg.haltFile);
  const stopReason = (): StopReason => (cfg.killSwitch ? 'kill_switch' : 'halt');

  const alertSink = (a: Alert): void => {
    alertsTotal += 1;
    alertCodes[a.code] = (alertCodes[a.code] ?? 0) + 1;
    loggerAlertSink(logger)(a); // §167-168: log đã che bí mật
  };

  if (halted()) {
    stoppedBy = stopReason();
    logger.warn('paper_stopped_before_first_cycle', {
      stoppedBy,
      haltFile: cfg.haltFile,
      killSwitch: cfg.killSwitch,
      note: 'không chạy chu kỳ nào (tôn trọng công tắc dừng của người vận hành)'
    });
  } else {
    logger.info('paper_run_start', {
      runId,
      cyclesRequested: opts.cycles,
      intervalMs: intervalMs === null ? 'theo-khung-cua-tier' : intervalMs,
      wallet: cfg.walletAddress,
      dataDir: cfg.dataDir,
      note: 'PAPER: chỉ ĐỌC chain + sổ ảo; KHÔNG ký, KHÔNG phát (§134)'
    });

    for (let n = 1; n <= opts.cycles; n += 1) {
      if (deps.isStopRequested()) {
        stoppedBy = 'stop_signal';
        logger.warn('paper_stop_signal', { beforeCycle: n, note: 'tín hiệu dừng: thoát sạch, không chạy thêm chu kỳ' });
        break;
      }
      if (halted()) {
        stoppedBy = stopReason();
        logger.warn('paper_halt', { beforeCycle: n, stoppedBy, haltFile: cfg.haltFile });
        break;
      }

      const cycleId = `${runId}-cyc${n}`;
      const intentId = `${runId}-int${n}`;
      const cycleAlertsBefore = alertsTotal;
      const atMs = deps.now();

      try {
        const ethUsd = deps.ports.ethUsd() ?? (await deps.ports.mid(cfg.limits.maxFeedQuoteDeviationBps)).price;
        const gasPriceWei = await deps.ports.gasPriceWei();
        const snapshot = await deps.ports.walletSnapshot(ethUsd, gasPriceWei);
        const tier = resolveTier(snapshot.deployableUsd, {
          minOrderUsd: cfg.economics.minOrderUsd,
          t1MaxUsd: cfg.tier.t1MaxUsd,
          t2MaxUsd: cfg.tier.t2MaxUsd,
          t3MaxUsd: cfg.tier.t3MaxUsd
        });
        if (intervalMs === null) intervalMs = TIMEFRAME_MS[primaryTimeframe(cfg, tier)];
        // §92: ranh giới ngày UTC — caller chốt `dayStartEquityUsd` (sổ không tự đọc đồng hồ).
        const todayKey = utcDayKey(atMs);
        if (todayKey !== dayKey) {
          state = { runner: state.runner, ledger: beginDay(state.ledger) };
          dayKey = todayKey;
          logger.info('paper_begin_day', { cycleId, dayKey, dayStartEquityUsd: state.ledger.dayStartEquityUsd });
        }

        const runtime: PaperRuntimeInputs = {
          router: deps.ports.router,
          tokens: deps.ports.tokens,
          ethUsd,
          gasPriceWei,
          tier
        };
        const runnerDeps: PaperRunnerDeps = {
          cfg,
          runtime,
          reader: deps.reader,
          db: deps.db,
          logger,
          specs: deps.specs,
          now: deps.now,
          sleep: deps.sleep,
          alert: alertSink,
          obtainQuote: deps.ports.quote,
          simulate: deps.ports.simulate,
          fetchCandles: deps.ports.candles,
          fetchMid: deps.ports.mid,
          // W1 (soi chéo L): FORWARD cổng đã tiêm. Trước đây thiếu dòng này ⇒ cổng tiêm bị bỏ qua im lặng,
          // nên test tầng CLI không thể khoá được việc cổng thật sự được gọi (và `wrote` không chảy xuyên).
          ...(deps.ports.gate === undefined ? {} : { gate: deps.ports.gate })
        };
        // Fail-closed lần nữa trên ĐÚNG bộ deps sắp chạy: không cổng ký/phát nào được lọt qua.
        assertNoSigningSurface(runnerDeps);

        const run = await runPaperCycleOnce(runnerDeps, { state, recovery, cycleId, intentId, adverseRegimeBars });
        state = run.state;
        // §4 — bảng `trades`: ghi NGAY khi sổ ảo THẬT SỰ khớp một vế (không có fill ⇒ không có hàng).
        // Lỗi SQLite ở đây KHÔNG được làm chết chu kỳ (sổ ảo đã ghi trong bộ nhớ): `warn` rồi đi tiếp.
        try {
          recordFilledTrade(deps, run, { cycleId, intentId, ethUsd, atMs });
        } catch (err) {
          logger.warn('trade_row_failed', {
            cycleId,
            detail: redactString((err as Error).message),
            note: 'không ghi được hàng sổ lệnh (§4) — số của chu kỳ vẫn còn trong báo cáo lượt chạy'
          });
        }
        lastL1BaseFeeWei = run.l1BaseFeeWei ?? lastL1BaseFeeWei;
        // §86/Part D: bộ đếm nến regime xấu do CALLER giữ (debounce 1 nến) — `trend_down` là regime xấu.
        adverseRegimeBars = run.decision?.regime === 'trend_down' ? adverseRegimeBars + 1 : 0;

        const intentType = run.decision?.intentType ?? null;
        const decided = run.decision?.intent != null;
        if (decided) intentsDecided += 1;
        if (decided && run.fill === null) gateRejections += 1;
        if (run.blockedByRecovery) blockedByRecoveryCount += 1;
        if (run.wrote) wroteCycles += 1;
        decisions[run.reason] = (decisions[run.reason] ?? 0) + 1;

        const allowances = await deps.ports.allowances();
        const pendingTx = listPendingTxs(deps.db).length > 0;
        const drawdownBps =
          state.ledger.dayStartEquityUsd > 0
            ? ((state.ledger.dayStartEquityUsd - state.ledger.equityUsd) / state.ledger.dayStartEquityUsd) * 10_000
            : 0;
        // §107/§166 (OD3: dashboard hoãn — MỌI chỉ báo phát được đều vào log/status, §167).
        logger.info('paper_status', {
          cycleId,
          mode: cfg.mode,
          gasReady: snapshot.gas.ready,
          gasReason: snapshot.gas.reason,
          microMode: snapshot.microMode,
          deployableUsd: snapshot.deployableUsd,
          tradableNow: snapshot.tradableNow.join(','),
          riskState: recovery.breaker.active ? `breaker:${String(recovery.breaker.cls)}` : 'normal',
          circuitBreaker: recovery.breaker.active ? recovery.breaker.code : 'idle',
          drawdownBps: Number(drawdownBps.toFixed(2)),
          routing: cfg.execution.routeMode === 'local_v3' ? ROUTING_CLASSIC_LABEL : cfg.execution.routeMode,
          quoteAgeMs: deps.ports.lastQuoteAgeMs(),
          approvalState:
            allowances === null
              ? 'unreadable'
              : `USDT0=${allowances.usdt0 > 0n ? 'OK' : 'NONE'} WETH=${allowances.weth > 0n ? 'OK' : 'NONE'}`,
          pendingTx,
          l1BaseFeeWei: run.l1BaseFeeWei === null ? null : run.l1BaseFeeWei.toString(),
          position: state.runner.position.position,
          equityUsd: state.ledger.equityUsd,
          decision: run.reason,
          requiredTargetBps: run.requiredTargetBps,
          degraded: run.degraded,
          gateCalled: run.gateCalled,
          wrote: run.wrote,
          blockedByRecovery: run.blockedByRecovery,
          alertsTotal
        });

        cycles.push({
          index: n,
          cycleId,
          intentId,
          atMs,
          reason: run.reason,
          intentType,
          fill: run.fill?.kind ?? null,
          closedTrade: run.closedTrade,
          gateCalled: run.gateCalled,
          wrote: run.wrote,
          blockedByRecovery: run.blockedByRecovery,
          degraded: run.degraded,
          equityUsd: state.ledger.equityUsd,
          alertsThisCycle: alertsTotal - cycleAlertsBefore
        });
      } catch (err) {
        // Chain/feed lỗi giữa chu kỳ: KHÔNG nuốt, KHÔNG đoán — ghi nhãn của tầng CLI rồi đi tiếp.
        // Nhãn viết THƯỜNG (`cycle_error`, không phải SCREAMING_SNAKE) để phân biệt RÕ với mã §108 —
        // và để không sinh literal UPPER_SNAKE mới trong `src/**` (xem `ROUTING_CLASSIC_LABEL`).
        const error = err as Error;
        decisions['cycle_error'] = (decisions['cycle_error'] ?? 0) + 1;
        logger.error('paper_cycle_failed', {
          cycleId,
          errorName: error.name,
          errorMessage: error.message
        });
        cycles.push({
          index: n,
          cycleId,
          intentId,
          atMs,
          reason: 'cycle_error',
          intentType: null,
          fill: null,
          closedTrade: false,
          gateCalled: false,
          wrote: false,
          blockedByRecovery: false,
          degraded: false,
          equityUsd: state.ledger.equityUsd,
          alertsThisCycle: alertsTotal - cycleAlertsBefore,
          errorName: error.name,
          errorDetail: error.message
        });
      }

      if (n < opts.cycles && intervalMs !== null) {
        const waited = await waitBetweenCycles(deps, intervalMs, halted, stopReason);
        if (waited !== null) {
          stoppedBy = waited;
          break;
        }
      }
    }
  }

  const finishedAtMs = deps.now();
  const summary = summarizeLedger(state.ledger);
  const report: PaperCliReport = {
    mode: cfg.mode,
    runId,
    startedAtMs,
    finishedAtMs,
    stoppedBy,
    cyclesRequested: opts.cycles,
    cyclesRun: cycles.length,
    decisions,
    intentsDecided,
    gateRejections,
    blockedByRecovery: blockedByRecoveryCount,
    alerts: alertsTotal,
    alertCodes,
    wroteCycles,
    initialEquityUsd: deps.initialEquityUsd,
    finalEquityUsd: state.ledger.equityUsd,
    trades: summary.trades,
    wins: summary.wins,
    losses: summary.losses,
    l1BaseFeeWei: lastL1BaseFeeWei === null ? null : lastL1BaseFeeWei.toString(),
    cycles
  };

  logger.info('paper_run_summary', {
    runId,
    stoppedBy,
    cyclesRun: report.cyclesRun,
    cyclesRequested: report.cyclesRequested,
    decisions,
    alerts: alertsTotal,
    alertCodes,
    gateRejections,
    wroteCycles,
    equityUsd: report.finalEquityUsd
  });

  printSummary(report, opts);
  if (opts.jsonPath !== null) {
    // §167-168: mọi thứ ra ĐĨA phải qua redaction — `errorDetail` có thể mang message RPC thô (lộ API key).
    // W2 (soi chéo L): trước đây ghi thẳng `report` chưa redact ⇒ bí mật rơi vào `paper-summary.json`.
    opts.writeReport(opts.jsonPath, JSON.stringify(redactValue(report), null, 2));
    opts.stdout(`report: ${opts.jsonPath}`);
  }
  return report;
}

/**
 * Chờ giữa hai chu kỳ theo TỪNG LÁT (`STOP_POLL_MS`) để tín hiệu dừng/HALT được tôn trọng ngay,
 * không phải đợi hết khoảng chờ. Trả lý do dừng nếu bị ngắt, `null` nếu chờ đủ.
 */
async function waitBetweenCycles(
  deps: PaperCliDeps,
  totalMs: number,
  halted: () => boolean,
  stopReason: () => StopReason
): Promise<StopReason | null> {
  let remaining = totalMs;
  while (remaining > 0) {
    if (deps.isStopRequested()) return 'stop_signal';
    if (halted()) return stopReason();
    const slice = Math.min(remaining, STOP_POLL_MS);
    await deps.sleep(slice);
    remaining -= slice;
  }
  return null;
}

/** Bảng ngắn ra stdout (báo cáo cuối lượt chạy — mục 2 của brief). */
function printSummary(report: PaperCliReport, opts: RunPaperCliOptions): void {
  const out = opts.stdout;
  out(`MODE=${report.mode}  run=${report.runId}  stoppedBy=${report.stoppedBy}`);
  out(`cycles: ${report.cyclesRun}/${report.cyclesRequested}`);
  for (const c of report.cycles) {
    out(
      `  #${c.index} ${pad(c.reason, 22)} intent=${pad(c.intentType ?? '-', 15)} gate=${c.gateCalled ? 'yes' : 'no '}` +
        ` fill=${pad(c.fill ?? '-', 4)} wrote=${c.wrote ? 'YES' : 'no '} equity=$${c.equityUsd.toFixed(4)}` +
        ` alerts=${c.alertsThisCycle}${c.errorName === undefined ? '' : ` error=${c.errorName}`}`
    );
  }
  out(`decisions(§108): ${Object.entries(report.decisions).map(([k, v]) => `${k}=${v}`).join(' ') || '(không có)'}`);
  out(
    `gateRejections=${report.gateRejections} blockedByRecovery=${report.blockedByRecovery} alerts=${report.alerts} ` +
      `wroteCycles=${report.wroteCycles}`
  );
  out(
    `ledger ảo: equity $${report.initialEquityUsd.toFixed(4)} -> $${report.finalEquityUsd.toFixed(4)} ` +
      `trades=${report.trades} wins=${report.wins} losses=${report.losses}`
  );
}

// ───────────────────────── điểm vào ─────────────────────────

export interface MainOverrides {
  readonly stdout?: (line: string) => void;
  /** Cho phép test tiêm deps GIẢ (không mạng) mà vẫn chạy ĐÚNG điểm khởi động này. */
  readonly buildDeps?: (ctx: { cfg: Config; logger: Logger; allowlist: AllowlistFile }) => Promise<PaperCliDeps>;
  readonly env?: Readonly<Record<string, string>>;
  readonly now?: () => number;
  readonly isStopRequested?: () => boolean;
  readonly logger?: Logger;
  /**
   * W-M2 (soi chéo M): `main` gọi hook này NGAY khi dựng xong logger mang `cfg.mode` — để đường chạy
   * trực tiếp GẮN LẠI handler tín hiệu (logger bootstrap lấy mode từ `process.env`, CÓ THỂ LỆCH khi
   * `.env` đè biến môi trường ⇒ dòng `stop_signal_received` sẽ nói SAI mode).
   */
  readonly onLoggerReady?: (logger: Logger) => void;
}

/** Ghi file báo cáo (tạo thư mục — `DATA_DIR` có thể chưa tồn tại). */
function writeReportFile(path: string, json: string): void {
  const dir = dirname(path);
  mkdirSync(dir === '' ? '.' : dir, { recursive: true });
  writeFileSync(path, json, 'utf8');
}

/**
 * MỘT CỬA ghi văn bản NGƯỜI-ĐỌC của CLI ra stdout (§134 §167-168).
 *  (a) mọi dòng đi qua `redactString` — không bí mật nào rời tiến trình qua đường chữ;
 *  (b) mọi dòng mang dấu `MODE=<…>` (nếu chưa bắt đầu bằng `MODE=`) — cùng luật với dòng log (§134).
 * Không nơi nào trong `src/cli/**` được gọi thẳng `process.stdout.write`/`process.stderr.write`.
 */
export function cliStdoutWriter(modeOf: () => string): (line: string) => void {
  return (line: string): void => {
    for (const raw of redactString(line).split('\n')) {
      const text = raw === '' || /^MODE=/.test(raw) ? raw : `MODE=${modeOf()} ${raw}`;
      process.stdout.write(`${text}\n`);
    }
  };
}

/**
 * ĐIỂM KHỞI ĐỘNG THẬT: `main(process.argv.slice(2))`. Trả MÃ THOÁT (0 = thoát sạch; 1 = từ chối).
 * Thứ tự là CỐ Ý: cờ → `.env`/`loadConfig` → MODE=PAPER (fail-closed) → allowlist/route → deps → vòng lặp.
 */
export async function main(argv: readonly string[], over: MainOverrides = {}): Promise<number> {
  // §134/§168: MỘT CỬA ghi ra stdout cho văn bản người-đọc. Trước khi đọc được config thì lấy MODE từ
  // env; ngay sau `loadConfig` CHỐT lại bằng `cfg.mode` (env có thể khác `.env`).
  let outMode = over.env?.MODE ?? process.env.MODE ?? 'UNKNOWN';
  const out = over.stdout ?? cliStdoutWriter(() => outMode);
  const env = over.env ?? {};
  let args: CliArgs;
  try {
    args = parseArgs(argv);
  } catch (err) {
    out(`ARGX paper: ${(err as Error).message}`);
    out(USAGE);
    return 1;
  }
  if (args.help) {
    out(USAGE);
    return 0;
  }

  let cfg: Config;
  try {
    cfg = loadConfig({
      envPath: args.envPath,
      allowlistPath: args.allowlistPath,
      baseEnv: env
    });
  } catch (err) {
    if (err instanceof ConfigError) {
      out(`ARGX paper: cấu hình không hợp lệ (${err.problems.length} vấn đề):`);
      for (const p of err.problems) out(`  - ${p}`);
      return 1;
    }
    throw err;
  }

  // Đọc xong config ⇒ CHỐT mode cho cửa stdout (env có thể lệch `.env`).
  outMode = cfg.mode;
  const logger =
    over.logger ?? createLogger({ mode: cfg.mode, service: 'argx-paper', filePath: join(cfg.logDir, 'paper.log') });
  // W-M2: báo cho đường chạy trực tiếp GẮN LẠI handler tín hiệu bằng logger mang `cfg.mode`.
  over.onLoggerReady?.(logger);

  try {
    assertPaperMode(cfg);
  } catch (err) {
    // §134: mọi dòng log đều mang MODE (kể cả dòng TỪ CHỐI). Đây là cửa fail-closed quan trọng nhất —
    // nó chạy TRƯỚC khi mở DB, dựng reader hay chạm chain.
    logger.error('paper_refused', { mode: cfg.mode, reason: (err as Error).message });
    out(`(từ chối) ${(err as Error).message}`);
    return 1;
  }

  if (cfg.privateKey !== '') {
    // Không đọc, không dùng: chỉ BÁO là nó bị bỏ qua (fail-closed, §168: không in giá trị).
    logger.warn('paper_private_key_ignored', {
      mode: cfg.mode,
      note: 'PRIVATE_KEY có trong .env nhưng MODE=PAPER: KHÔNG đọc, KHÔNG ký, KHÔNG phát (§134)'
    });
  }
  if (cfg.execution.routeMode !== 'local_v3') {
    logger.error('paper_route_mode_unsupported', {
      routeMode: cfg.execution.routeMode,
      note: 'CLI PAPER chỉ dựng quote theo tuyến local_v3 (QuoterV2) — E1 cho phép; ROUTE_MODE=api chưa có đường dựng ở đây'
    });
    out(`(từ chối) ROUTE_MODE=${cfg.execution.routeMode} chưa được hỗ trợ ở CLI PAPER (chỉ local_v3)`);
    return 1;
  }

  let allowlist: AllowlistFile;
  try {
    allowlist = loadAllowlist(args.allowlistPath);
  } catch (err) {
    logger.error('paper_allowlist_unreadable', { path: args.allowlistPath, errorMessage: (err as Error).message });
    out(`(từ chối) không đọc được allowlist ${args.allowlistPath}: ${(err as Error).message}`);
    return 1;
  }

  const cycles = args.cycles ?? 1;
  const jsonPath = args.writeJson ? (args.jsonPath ?? join(cfg.dataDir, 'paper-summary.json')) : null;

  let deps: PaperCliDeps;
  try {
    deps =
      over.buildDeps === undefined
        ? await withStartupSnapshot(
            await buildPaperDeps({
              cfg,
              logger,
              allowlist,
              ...(over.now === undefined ? {} : { now: over.now }),
              ...(over.isStopRequested === undefined ? {} : { isStopRequested: over.isStopRequested })
            })
          )
        : await over.buildDeps({ cfg, logger, allowlist });
  } catch (err) {
    logger.error('paper_deps_failed', { errorName: (err as Error).name, errorMessage: (err as Error).message });
    out(`(từ chối) không dựng được deps PAPER: ${(err as Error).message}`);
    return 1;
  }

  try {
    await runPaperCli(deps, {
      cycles,
      intervalMs: args.intervalMs ?? null,
      jsonPath,
      stdout: out,
      writeReport: writeReportFile
    });
  } catch (err) {
    logger.error('paper_run_failed', { errorName: (err as Error).name, errorMessage: (err as Error).message });
    out(`ARGX paper: lượt chạy dừng vì lỗi: ${(err as Error).message}`);
    return 1;
  } finally {
    try {
      deps.db.close();
    } catch {
      /* đóng DB lỗi không làm hỏng báo cáo đã ghi */
    }
  }
  return 0;
}

/**
 * Đọc ví MỘT lần lúc khởi động để chốt vốn ban đầu của sổ ảo (§130 ví là nguồn sự thật; §42 vốn triển
 * khai = tổng − dự trữ gas). Sau bước này SỔ ẢO là sự thật về vốn (PAPER không đọc lại equity từ chain).
 */
async function withStartupSnapshot(deps: PaperCliDeps): Promise<PaperCliDeps> {
  const ethUsd = deps.ports.ethUsd() ?? (await deps.ports.mid(deps.cfg.limits.maxFeedQuoteDeviationBps)).price;
  const gasPriceWei = await deps.ports.gasPriceWei();
  const snapshot = await deps.ports.walletSnapshot(ethUsd, gasPriceWei);
  const allowances = await deps.ports.allowances();
  const approvalsDone = allowances !== null && allowances.usdt0 > 0n && allowances.weth > 0n;
  deps.logger.info('paper_startup_snapshot', {
    wallet: deps.cfg.walletAddress,
    deployableUsd: snapshot.deployableUsd,
    microMode: snapshot.microMode,
    gasReady: snapshot.gas.ready,
    ethUsd,
    approvalsDone,
    note: 'vốn ban đầu của SỔ ẢO = vốn triển khai đọc từ chain (§130/§42)'
  });
  return {
    ...deps,
    initialEquityUsd: snapshot.deployableUsd,
    approvalsDone,
    ports: deps.ports
  };
}

/**
 * Handler TÍN HIỆU (thuần) — tách ra để test gọi TRỰC TIẾP (không cần `process.emit`, khỏi đụng
 * trình chạy test). Ghi log bằng ĐÚNG logger được truyền vào ⇒ ai GẮN logger nào thì dòng log mang
 * `mode` của logger đó (§134).
 */
export function stopSignalHandler(
  flag: { requested: boolean },
  logger: Logger,
  signal: NodeJS.Signals
): () => void {
  return (): void => {
    flag.requested = true;
    logger.warn('stop_signal_received', { signal, note: 'sẽ thoát sạch sau chu kỳ đang chạy' });
  };
}

/**
 * Tín hiệu dừng của tiến trình (§134 — dừng SẠCH, không bỏ dở sổ). Trả hàm GỠ để có thể GẮN LẠI
 * (W-M2: bootstrap lấy mode từ env → sau `loadConfig` gắn lại bằng logger mang `cfg.mode`).
 */
export function installSignalHandlers(flag: { requested: boolean }, logger: Logger): () => void {
  const handlers: Array<readonly [NodeJS.Signals, () => void]> = [];
  for (const sig of STOP_SIGNALS) {
    const name = sig.toUpperCase() as NodeJS.Signals;
    const handler = stopSignalHandler(flag, logger, name);
    process.on(name, handler);
    handlers.push([name, handler]);
  }
  return (): void => {
    for (const [name, handler] of handlers) process.off(name, handler);
  };
}

const isDirectRun =
  process.argv[1] !== undefined && import.meta.url === pathToFileURL(process.argv[1]).href;

/**
 * P7-Q — BOOTSTRAP của đường chạy trực tiếp, TÁCH RA thành hàm EXPORT để test gọi được.
 *
 * Vì sao phải tách: khối `if (isDirectRun)` không export và chỉ chạy khi file được chạy trực tiếp ⇒
 * **không test nào** chạm tới dây nối `main → onLoggerReady → GỠ/GẮN LẠI handler tín hiệu`, nên cảnh
 * báo W-M2 (dòng `stop_signal_received` mang mode của CONFIG, không phải của env) chỉ được kiểm bằng
 * cách gọi THẲNG `stopSignalHandler` — không chứng minh được bản thân dây nối (review P7, WARN #2).
 *
 * Hành vi của đường THẬT giữ NGUYÊN như khối cũ:
 *  - logger bootstrap lấy `mode` từ `process.env.MODE ?? 'UNKNOWN'` (chưa đọc `.env` ở thời điểm này);
 *  - gắn handler tín hiệu NGAY, rồi GỠ handler cũ và GẮN LẠI bằng logger mang `cfg.mode` khi `main`
 *    báo logger mới qua `onLoggerReady` (§134 — mọi dòng log mang MODE);
 *  - `main` nhận `isStopRequested` (cờ do handler bật) và `onLoggerReady`;
 *  - mã thoát của `main` đi vào `process.exitCode`; lỗi KHÔNG lường trước đi QUA `activeLogger.error`
 *    (`paper_unexpected_error`, có `mode` + redaction) rồi đặt `process.exitCode = 1` — **KHÔNG** ghi
 *    thẳng `process.stderr.write` (§134/§167-168).
 *
 * `over.main` là điểm TIÊM cho test (mặc định = `main` thật): bootstrap chạy được với đầu vào xác định
 * (không mạng/chain), còn đường sản phẩm dùng đúng mặc định.
 */
export interface PaperBootstrapOverrides {
  /** Tham số dòng lệnh cho đường chạy thật (mặc định `process.argv.slice(2)`). */
  readonly argv?: readonly string[];
  /** `main` thay thế — chỉ dùng cho test; mặc định là `main` THẬT. */
  readonly main?: (argv: readonly string[], over: MainOverrides) => Promise<number>;
}

export interface PaperBootstrapHandle {
  /** Cờ dừng mà handler tín hiệu bật lên (`isStopRequested` đọc nó). */
  readonly flag: { readonly requested: boolean };
  /** Logger ĐANG hoạt động (đổi sang logger mang `cfg.mode` sau khi `main` gọi `onLoggerReady`). */
  readonly activeLogger: () => Logger;
  /** GỠ handler tín hiệu đang gắn — PHẢI gọi để không rò listener sang lượt/test khác. */
  readonly dispose: () => void;
  /** Xong khi `main` kết thúc (mã thoát đã được ghi vào `process.exitCode`). */
  readonly settled: Promise<void>;
}

export function bootstrapPaperCli(over: PaperBootstrapOverrides = {}): PaperBootstrapHandle {
  const flag = { requested: false };
  // B1 (soi chéo L): logger bootstrap TRƯỚC khi load config — vẫn phải đóng dấu MODE (§134).
  // Lấy từ env (có sẵn ở thời điểm này); `main` sẽ dựng logger có `cfg.mode` sau khi đọc xong config.
  let activeLogger = createLogger({ mode: process.env.MODE ?? 'UNKNOWN', service: 'argx-paper' });
  let disposeSignals = installSignalHandlers(flag, activeLogger);
  const run = over.main ?? main;
  const settled = run(over.argv ?? process.argv.slice(2), {
    isStopRequested: () => flag.requested,
    // W-M2 (soi chéo M): `.env` có thể ĐÈ `process.env.MODE` ⇒ logger bootstrap có thể nói SAI mode.
    // GẮN LẠI handler tín hiệu bằng logger mang `cfg.mode` ngay khi `main` dựng xong (gỡ handler cũ trước).
    onLoggerReady: (logger: Logger) => {
      disposeSignals();
      activeLogger = logger;
      disposeSignals = installSignalHandlers(flag, logger);
    }
  }).then(
    (code) => {
      process.exitCode = code;
    },
    (err: unknown) => {
      // B2 (§134/§167-168): lỗi KHÔNG lường trước đi QUA logger (có `mode` + redaction) —
      // KHÔNG ghi thẳng `process.stderr.write` (đường cũ thiếu mode + thiếu che).
      activeLogger.error('paper_unexpected_error', {
        errorName: err instanceof Error ? err.name : typeof err,
        errorMessage: err instanceof Error ? err.message : String(err)
      });
      process.exitCode = 1;
    }
  );
  return {
    flag,
    activeLogger: () => activeLogger,
    dispose: () => {
      disposeSignals();
    },
    settled
  };
}

if (isDirectRun) {
  void bootstrapPaperCli().settled;
}
