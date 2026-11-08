/**
 * R1 (P7) — vòng chạy MỘT chu kỳ ở MODE=PAPER: dây nối runtime cho các module "đúng nhưng 0 consumer".
 *
 * §134 (MODE): PAPER = DRY_RUN + sổ ảo — đi ĐÚNG đường code của LIVE, chỉ bỏ bước ký/phát;
 * **không bao giờ ký, không bao giờ phát**. Vì vậy ở đây KHÔNG có `sign`/`broadcast`/`nonceLane`/`waitReceipt`
 * và pipeline tự bỏ bước 18-21 (mode guard). Bằng chứng "0 ký/0 phát" nằm ở `wrote` (=
 * `PipelineResult.broadcasts > 0` của cổng R2) và ở bảng `txs` luôn rỗng.
 *
 * Những mối nối mà tới trước file này KHÔNG có nơi gọi runtime (nợ R1 của PHASE_REPORT_P6 §11):
 *  - `fetchConsensusCandles` (B6 — nến 2 nguồn + `degraded`): (a) dưới đây;
 *  - `snapshotWallet` + `usdPricesFromSpecs` (B4 — bảng giá theo ĐỊA CHỈ, Rule 4): (b);
 *  - `assessGas` với `l1BaseFeeWei` đọc từ precompile ArbGasInfo (B7 — phí L1): (c);
 *  - `pipelineGateWithExitRetry` (R1 — retry/backoff/alert của Part D dòng 5128): (e);
 *  - `runPaperCycleGated` (cổng trước, ghi sổ sau): (f);
 *  - `recoverOnStartup` + `recoveryPlan`/`entryAllowedAfterRecovery` (B9 — §88): (g).
 *
 * Quyết định wiring (ghi rõ để không ai đoán; các mục ★ nằm ở `build/p7/notes_F.md` §CẦN XÁC MINH):
 *  - ★ Nến `degraded` (§114 — 1 nguồn chết / 2 nguồn lệch quá trần) ⇒ chu kỳ chạy với `candles: []`:
 *    đi ĐÚNG nhánh "thiếu dữ liệu" có sẵn của `cycleRunner` (DATA_INSUFFICIENT khi FLAT; khi LONG thì
 *    `decideProtectiveOnly` — stop ATR + time-stop, không regime/trail/target). Không tự viết lại chuỗi
 *    quyết định; đây là "SỬA 2" đã chốt ở P6 (PHASE_REPORT_P6 §2).
 *  - ★ Tồn kho WETH cho quyết định = tồn kho ẢO khi sổ đang mở vị thế, ngược lại đọc chain — đúng
 *    tiền lệ `backtest/engine.ts` (`virtualInventoryRaw(ledger)`): PAPER phải chạy được "full cycle"
 *    kể cả khi ví thật không giữ WETH.
 *  - ★ `deployableUsd` cho quyết định lấy từ snapshot CHAIN (§130 ví là nguồn sự thật; PAPER = DRY_RUN
 *    + sổ ảo, phần DRY_RUN đọc chain thật).
 *  - ★ `requiredTargetBps` §61 tính từ một quote THẬT trước quyết định (BUY, cỡ lệnh tham chiếu =
 *    min(deployable, trần LIVE), sàn = MIN_ORDER_USD — đúng công thức tham chiếu của backtest);
 *    không có quote ⇒ `NO_EDGE_BPS` (hữu hạn — `+∞` bị `exits.ts:inputsValid` từ chối và sẽ CHE
 *    stop của vị thế LONG; với ENTRY giá trị này tương đương "+∞" ⇒ INSUFFICIENT_ECONOMIC_EDGE).
 *  - ★ Chi phí sổ ảo (`entryQuoteCostBps`) = `priceImpactBps + (fee/100)/2` — ĐÚNG số hạng mà
 *    `pipeline.requiredTargetBps` dùng (§61), để quyết định và cổng kinh tế nói cùng một ngôn ngữ.
 *  - ★ P7-G (1): **MỘT mô hình gas cho CẢ chu kỳ** (§62 "mỗi khoản một chủ"). Ngưỡng §61 và SỔ ẢO dùng
 *    cùng một `CycleGasModel` (cùng `gasUnits` quote, cùng overhead tx thật, cùng phí L1) — sổ chỉ khác
 *    cách BIỂU DIỄN (ĐƠN VỊ GAS TƯƠNG ĐƯƠNG ở cùng `gasPriceWei`). Trước đây ngưỡng đếm quote+overhead+L1
 *    còn sổ chỉ đếm quote ⇒ PnL/win-rate PAPER LẠC QUAN so với chính ngưỡng đã dùng để vào lệnh (bug F2).
 *  - ★ P7-G (1b): `exitQuoteCostBps` lấy từ quote **SELL** mà CỔNG vừa lấy (nếu có) — chỉ khi chưa từng
 *    có quote thoát nào mới dùng `entry + EXIT_COST_MARGIN_BPS` (§61: "quote thoát thật thay thế ước lượng").
 *  - ★ P7-G (2): tồn kho tra theo **ĐỊA CHỈ** (Rule 4): `inventoryRaw` đánh khoá bằng địa chỉ lowercase
 *    của token vào; pipeline tra y hệt (xem `engine/pipeline.ts` bước 6). Đổi tên khoá allowlist KHÔNG
 *    còn làm mọi SELL chết `INSUFFICIENT_INVENTORY` (bug F1).
 *  - ★ P7-G (3): mọi ngưỡng §169 đọc từ **`Config`** — `cfg.limits` (8 trần/ngưỡng), `cfg.gasReserve`,
 *    `cfg.exits`, `cfg.grid` — KHÔNG nhận từ tham số tầng gọi ⇒ operator đổi `.env` là có tác dụng (F3).
 *  - ★ P7-G (4): `pendingTx` (§87 `noPendingTx`) đọc **TỪ DB** (`listPendingTxs`), không suy từ `compliance`:
 *    một tx có thể được ghi SAU lần phục hồi khởi động (nó là lớp bảo vệ THỨ HAI, độc lập với cổng §88).
 *
 * KHÔNG ký, KHÔNG phát, KHÔNG tự bịa quote/mô phỏng: `obtainQuote` và `simulate` là cổng TIÊM vào
 * (test dùng bản giả; production nối quoter/simulator thật ở tầng gọi — X4 của review P7 vẫn mở).
 */
import type { Config } from '../config/load.js';
import type { Address, ChainReader, TokenSpec, WalletSnapshot } from '../chain/types.js';
import { snapshotWallet, usdPricesFromSpecs } from '../chain/wallet.js';
import {
  assessGas,
  gasPerSwapUsd,
  swapCostUsd,
  L1_GAS_UNITS_PER_SWAP,
  RESERVE_SWAP_GAS_UNITS,
  TX_OVERHEAD_GAS_UNITS
} from '../chain/gas.js';
import { findSpecByAddress } from '../chain/tokens.js';
import {
  entryAllowedAfterRecovery,
  listPendingTxs,
  recoverOnStartup,
  type RecoveryKind,
  type RecoveryResult,
  type RecoveryStep
} from '../engine/recovery.js';
import { BREAKER_IDLE } from '../engine/breaker.js';
import type { IntentType } from '../engine/gates.js';
import type { PipelinePorts, QuoteResult, TradeIntent } from '../engine/pipeline.js';
import type { Db } from '../db/db.js';
import {
  pipelineGateWithExitRetry,
  runPaperCycleGated,
  type IntentGate,
  type PaperExecutorConfig,
  type PaperExecutorState,
  type PaperFill
} from '../executor/paperExecutor.js';
import {
  loggerAlertSink,
  protectiveExitGate,
  realSleep,
  retryPolicyFromConfig,
  type AlertSink,
  type GateVerdict,
  type RetryDeps
} from '../executor/exitRetry.js';
import { requiredTargetBps as economicsRequiredTargetBps } from '../strategy/economics.js';
import { orderSizeUsd, toRawAmountUsd } from '../strategy/capital.js';
import { virtualInventoryRaw, type GasParams } from '../paper/ledger.js';
import { computeFeatures } from '../strategy/features.js';
import type { CycleDecision, CycleInputs } from '../strategy/cycleRunner.js';
import type { ExitConfig } from '../strategy/exits.js';
import type { GridConfig } from '../strategy/grid.js';
import { fetchConsensusCandles, getConsensusMid, MIN_HISTORY_BARS, type ConsensusCandles, type ConsensusMid } from '../feeds/feed.js';
import type { Timeframe, Tier } from '../tiers/tier.js';
import type { Logger } from '../log/logger.js';
import { pipelineConfigFromConfig, type PipelineRuntimeInputs } from './pipelineConfig.js';

/** Precompile ArbGasInfo của Arbitrum Nitro (đọc L1 base fee — chỉ ĐỌC, không gửi gì). */
export const ARB_GAS_INFO_ADDRESS: Address = '0x000000000000000000000000000000000000006c';
/** `ArbGasInfo.getL1BaseFeeEstimate()` — selector `0xf5d6ded7` (đo thật ở `build/probe/probe_l1_fee2.mjs`). */
export const GET_L1_BASE_FEE_ESTIMATE_SELECTOR = '0xf5d6ded7';

/**
 * §61 — giá trị "không đủ biên" khi KHÔNG có quote tham chiếu (nguồn quote chết). Cố ý dùng số
 * **HỮU HẠN** lớn thay vì `+∞`: `strategy/exits.ts` (`inputsValid`) từ chối `requiredTargetBps`
 * không hữu hạn ⇒ vị thế LONG sẽ rơi vào `DATA_INVALID` và **STOP bị CHE** — trái Part D
 * ("risk-REDUCING exits must never be blocked"). Với ENTRY, giá trị này tương đương `+∞`
 * (không biên độ lưới nào phủ nổi ⇒ `INSUFFICIENT_ECONOMIC_EDGE`), nên hành vi từ chối giữ nguyên.
 */
const NO_EDGE_BPS = Number.MAX_SAFE_INTEGER;

/**
 * Phần "runtime" CHỈ có ở chain/allowlist (không có trong `Config`): địa chỉ + giá + gas price + tier.
 *
 * P7-G (mục 3): các TRẦN §169 KHÔNG còn nằm ở đây — chúng đọc từ `Config` (`cfg.limits`) để operator
 * sửa `.env` là có tác dụng; trước đây tầng gọi phải truyền tay nên `.env` bị vô hiệu (review P7 mục F3).
 */
export interface PaperRuntimeInputs {
  /** Đích approve/broadcast — allowlist `routersV3.swapRouter02` (E2/E3). */
  readonly router: Address;
  readonly tokens: { readonly usdt0: Address; readonly weth: Address };
  /** Giá ETH/USD từ feed (§114). */
  readonly ethUsd: number;
  /** Gas price L2 hiện hành (wei) — đọc từ chain ở tầng gọi. */
  readonly gasPriceWei: bigint;
  /** Tier ĐÃ SUY từ vốn triển khai (Part J.2 — `resolveTier`). */
  readonly tier: Tier;
}

/**
 * §61/§62/§63 — MÔ HÌNH GAS của MỘT chu kỳ: nguồn DUY NHẤT cho CẢ HAI nơi cần gas.
 *  - `cycleGasUsd` → ngưỡng kinh tế §61 (`gasUsdEntry` = `gasUsdExit` = chi phí 1 swap);
 *  - `cycleLedgerGas` → sổ ảo (cùng con số, biểu diễn theo `GasParams` của sổ).
 * Không nơi nào khác được tự ráp lại `quote.gasEstimate`/overhead/L1 (§62: mỗi khoản một chủ).
 */
export interface CycleGasModel {
  /** Gas của lần MÔ PHỎNG quote (QuoterV2) — KHÔNG phải chi phí tx thật (xem `chain/gas.ts`). */
  readonly quoteGasUnits: bigint;
  /** Overhead tx thật (calldata + router + transfer ERC-20) — `TX_OVERHEAD_GAS_UNITS`. */
  readonly overheadGasUnits: bigint;
  /** `gasUsedForL1` một swap — `L1_GAS_UNITS_PER_SWAP`. */
  readonly l1GasUnits: bigint;
  /** L1 base fee (wei) đọc từ ArbGasInfo; `null` = không đọc được ⇒ cận dưới (đã có warn ở chỗ đọc). */
  readonly l1BaseFeeWei: bigint | null;
  readonly gasPriceWei: bigint;
  readonly ethUsd: number;
}

/** Chi phí 1 swap theo mô hình (L2 = quote + overhead; L1 khi biết) — MỘT hàm, mọi nơi gọi nó. */
export function cycleGasUsd(m: CycleGasModel): number {
  return swapCostUsd({
    quoteGasUnits: m.quoteGasUnits,
    txOverheadGasUnits: m.overheadGasUnits,
    l1GasUnits: m.l1GasUnits,
    ...(m.l1BaseFeeWei === null ? {} : { l1BaseFeeWei: m.l1BaseFeeWei }),
    gasPriceWei: m.gasPriceWei,
    ethUsd: m.ethUsd
  });
}

/**
 * CÙNG mô hình đó dưới dạng `GasParams` mà sổ ảo hiểu (§63): sổ chỉ biết `gasUnits × gasPriceWei`
 * (`gasCostUsd`), nên overhead tx thật và phí L1 được quy về **đơn vị gas tương đương** ở CHÍNH
 * `gasPriceWei` của chu kỳ. Nhờ vậy `gasCostUsd(cycleLedgerGas(m)) === cycleGasUsd(m)` (test khoá bất
 * biến) — sổ ảo không còn là "bản thứ hai rẻ hơn" của mô hình gas (bug F2).
 */
export function cycleLedgerGas(m: CycleGasModel): GasParams {
  const l2Units = Number(m.quoteGasUnits + m.overheadGasUnits);
  const l1EquivalentUnits =
    m.l1BaseFeeWei === null ? 0 : Number(m.l1GasUnits * m.l1BaseFeeWei) / Number(m.gasPriceWei);
  return { gasUnits: l2Units + l1EquivalentUnits, gasPriceWei: m.gasPriceWei, ethUsd: m.ethUsd };
}

export interface PaperRunnerDeps {
  readonly cfg: Config;
  /** Chain/allowlist runtime (địa chỉ, giá, gas price, tier). Trần §169 đi qua `cfg`, KHÔNG qua đây. */
  readonly runtime: PaperRuntimeInputs;
  readonly reader: ChainReader;
  readonly db: Db;
  readonly logger: Logger;
  /** Allowlist token (B4: bảng giá theo địa chỉ; decimals dùng cho số học bigint). */
  readonly specs: readonly TokenSpec[];
  readonly now: () => number;
  /** §165: chờ THẬT giữa các lần thử của vòng retry; test tiêm bản giả (tất định, không chờ). */
  readonly sleep?: (ms: number) => Promise<void>;
  /** Chuông của vòng retry; mặc định `loggerAlertSink(logger)` (§167-168 — log đã che bí mật). */
  readonly alert?: AlertSink;
  /** §128 bước 7: quote thật (QuoterV2 + pickBestQuoteNet) — PAPER không tự bịa quote. */
  readonly obtainQuote: PipelinePorts['obtainQuote'];
  /** §73-75: mô phỏng cục bộ (eth_call [+ tiền giả]) — PAPER không tự bịa kết quả mô phỏng. */
  readonly simulate: PipelinePorts['simulate'];
  /** Nguồn nến 2 sàn; mặc định `fetchConsensusCandles` (B6). */
  readonly fetchCandles?: (tf: Timeframe, bars: number) => Promise<ConsensusCandles>;
  /** Mid 2 nguồn; mặc định `getConsensusMid` (§114). */
  readonly fetchMid?: (maxDeviationBps: number) => Promise<ConsensusMid>;
  /** Chọn khung chính; mặc định khung ĐẦU của tier hiện hành (Part J.4 — cổng kinh tế chọn ở tầng lưới). */
  readonly timeframe?: Timeframe;
  /**
   * §59/§60: trần lượng approve (allowlist token units). PAPER **không bao giờ** đi qua nhánh approve
   * (chỉ LIVE): 0n là fail-closed, không phải giá trị chính sách.
   */
  readonly approveCapRaw?: bigint;
  /**
   * Tiêm lớp PIPELINE của cổng (test/bản giả). **Không** thay vòng retry/backoff/alert: cổng tiêm vẫn
   * được bọc bởi `protectiveExitGate` như production ⇒ đường code của `wrote` (R2) và của vòng retry
   * không bị rẽ nhánh.
   *
   * Vì sao cần: ở MODE=PAPER cổng THẬT **không bao giờ** trả `wrote=true` (§134: không ký, không phát),
   * nên không có cách nào khoá dây nối `wrote` bằng cổng thật. Test tiêm cổng giả trả `wrote=true` để
   * chứng minh cờ đó chảy tới `PaperCycleRun.wrote` và DỪNG vòng retry (mục 4 của brief P7-G).
   */
  readonly gate?: (intent: TradeIntent) => Promise<GateVerdict>;
}

/** Kết quả PHỤC HỒI đã được "tiêu thụ" (§88) — tầng runner chỉ được mở rủi ro mới khi được phép. */
export interface RecoveryCompliance {
  readonly kind: RecoveryKind;
  readonly plan: readonly RecoveryStep[];
  readonly actions: readonly string[];
  /** §88: chỉ được vào lệnh mới khi phục hồi đã XÁC ĐỊNH XONG trạng thái (`entryAllowedAfterRecovery`). */
  readonly allowEntry: boolean;
  /** Kế hoạch có bước `PROTECTIVE_EXIT` ⇒ được phép THOÁT vị thế; UNKNOWN/MIXED thì không (recovery.ts). */
  readonly allowExits: boolean;
  /** Mã §108 khi phải TỪ CHỐI vì trạng thái tx chưa xác định (§123) — null khi được phép. */
  readonly blockCode: 'UNKNOWN_TX_STATE' | null;
}

/**
 * Tiêu thụ `recoveryPlan` (§88) — THUẦN, test được: `plan` chính là thứ tự phục hồi; thiếu bước
 * `PROTECTIVE_EXIT` (chỉ xảy ra với UNKNOWN/MIXED) nghĩa là "chưa biết chain đang có gì" ⇒ cấm
 * CẢ vào lẫn thoát (recovery.ts: "không có chuyện 'thoát vị thế' hay 'vào lệnh mới'").
 */
export function recoveryCompliance(result: RecoveryResult): RecoveryCompliance {
  const allowEntry = entryAllowedAfterRecovery(result.kind);
  const allowExits = result.plan.includes('PROTECTIVE_EXIT');
  return {
    kind: result.kind,
    plan: result.plan,
    actions: result.actions,
    allowEntry,
    allowExits,
    blockCode: allowEntry && allowExits ? null : 'UNKNOWN_TX_STATE'
  };
}

export interface PaperStartupDeps {
  readonly cfg: Config;
  readonly db: Db;
  readonly reader: ChainReader;
  readonly now: () => number;
  readonly logger?: Logger;
}

/**
 * (g) Phục hồi lúc KHỞI ĐỘNG (§88): đọc tx chưa giải quyết trong DB, đối chiếu biên lai, chốt
 * `kind`/`plan`. KHÔNG phát lại gì (recovery.ts lo phần đó). Kết quả PHẢI được truyền vào
 * `runPaperCycleOnce` — đó là cơ chế "tiêu thụ" kế hoạch phục hồi, không phải một hàm chỉ để log.
 */
export async function startupRecovery(deps: PaperStartupDeps): Promise<RecoveryResult> {
  assertPaperMode(deps.cfg);
  const result = await recoverOnStartup({
    db: deps.db,
    reader: deps.reader,
    wallet: deps.cfg.walletAddress as Address,
    now: deps.now,
    idleBreaker: BREAKER_IDLE
  });
  deps.logger?.info('startup_recovery', {
    kind: result.kind,
    resolved: result.resolved,
    unknown: result.unknown.length,
    plan: result.plan.join(' -> '),
    actions: result.actions.join(' | ')
  });
  return result;
}

export interface PaperCycleInput {
  readonly state: PaperExecutorState;
  /** Kết quả `startupRecovery` — bắt buộc truyền xuống (nếu không, kế hoạch phục hồi bị bỏ qua). */
  readonly recovery: RecoveryResult;
  readonly cycleId: string;
  readonly intentId: string;
  /** §86/Part D: caller GIỮ đếm nến regime xấu liên tiếp giữa các tick (backtest giữ trong state của nó). */
  readonly adverseRegimeBars: number;
}

export interface PaperCycleRun {
  readonly cycleId: string;
  /** null khi chu kỳ DỪNG trước khi có quyết định (không có dữ liệu thị trường — `FEED_UNAVAILABLE`). */
  readonly decision: CycleDecision | null;
  /** Sổ + runner sau chu kỳ; dừng sớm ⇒ NGUYÊN TRẠNG (mọi nhánh từ chối đều không đụng sổ). */
  readonly state: PaperExecutorState;
  /** Mã §108 của chu kỳ — LUÔN có, mọi nhánh. */
  readonly reason: string;
  readonly fill: PaperFill | null;
  readonly closedTrade: boolean;
  /** Cổng THẬT (pipeline) đã được gọi cho intent này chưa (false khi HOLD hoặc bị phục hồi chặn). */
  readonly gateCalled: boolean;
  /**
   * R2: cổng đã PHÁT tx nào chưa (`PipelineResult.broadcasts > 0`).
   *
   * R_J NIT #4 (doc drift — sửa ở lượt K): KHÔNG phải "PAPER LUÔN false". Ở MODE=PAPER **đường code
   * production** không bao giờ phát (pipeline SKIP bước 18-21 theo mode guard §134) ⇒ điều đó ĐÚNG cho
   * cổng THẬT; nhưng cờ này là dây nối có thể được TIÊM BẰNG cổng giả trả `wrote=true` (`deps.gate`,
   * mục 4b của P7-G) để chứng minh cờ chảy tới đây và DỪNG vòng retry. Nói cách khác: `wrote=true` là
   * bất khả thi với cổng thật ở PAPER, KHÔNG phải bất khả thi với API này.
   */
  readonly wrote: boolean;
  readonly degraded: boolean;
  readonly blockedByRecovery: boolean;
  readonly recovery: RecoveryCompliance;
  readonly snapshot: WalletSnapshot;
  /** L1 base fee đã đọc (B7); null = không đọc được ⇒ `assessGas` chạy cận dưới, có warn. */
  readonly l1BaseFeeWei: bigint | null;
  /** §61 — ngưỡng lợi nhuận chu kỳ này đã tiêu thụ (giá trị HỮU HẠN lớn khi không có quote — `NO_EDGE_BPS`). */
  readonly requiredTargetBps: number;
}

function assertPaperMode(cfg: Config): void {
  if (cfg.mode !== 'PAPER') {
    throw new Error(`runner PAPER chỉ chạy MODE=PAPER (§134) — nhận MODE=${cfg.mode}; LIVE/DRY_RUN đi đường khác`);
  }
}

/**
 * Đọc L1 base fee từ ArbGasInfo (chỉ đọc chain). Không đọc được ⇒ `null` (KHÔNG im lặng: caller ghi
 * warn; `assessGas` khi đó bỏ phí L1 = CẬN DƯỚI như thiết kế gas.ts — không chặn chu kỳ).
 */
export async function readL1BaseFeeWei(reader: ChainReader): Promise<bigint | null> {
  try {
    const raw = await reader.call(ARB_GAS_INFO_ADDRESS, GET_L1_BASE_FEE_ESTIMATE_SELECTOR);
    if (!/^0x[0-9a-fA-F]+$/.test(raw)) return null;
    const value = BigInt(raw);
    return value > 0n ? value : null;
  } catch {
    return null;
  }
}

/** §61: chi phí phía VÀO lấy từ quote — đúng số hạng `pipeline.requiredTargetBps` dùng (impact + nửa phí pool). */
function quoteCostBpsEntry(q: QuoteResult): number {
  return Math.max(0, q.priceImpactBps + q.fee / 100 / 2);
}

function specByAddress(specs: readonly TokenSpec[], address: Address, label: string): TokenSpec {
  const spec = findSpecByAddress(specs, address);
  if (spec === null) {
    throw new Error(`allowlist thiếu token ${label} (${address}) — dựng cycle từ ĐỊA CHỈ, không suy từ symbol (§137)`);
  }
  return spec;
}

/**
 * Tồn kho của một token theo **ĐỊA CHỈ** (Rule 4: danh tính token = chainId + địa chỉ hợp đồng) —
 * KHÔNG tra theo tên/symbol (§137; review P7 mục F1). `snapshot` do `snapshotWallet` dựng từ chính
 * allowlist này nên vẫn là dữ liệu ví THẬT (§130).
 */
function assetRawByAddress(snap: WalletSnapshot, address: Address): bigint {
  const lower = address.toLowerCase();
  return snap.assets.find((a) => a.identity.address.toLowerCase() === lower)?.raw ?? 0n;
}

/** Khung chính của chu kỳ: khung đầu của tier (Part J.4); T0 chưa có mục riêng trong `Config` ⇒ dùng T1 + warn. */
function chooseTimeframe(deps: PaperRunnerDeps): Timeframe {
  if (deps.timeframe !== undefined) return deps.timeframe;
  const tierKey = deps.runtime.tier === 'T0' ? 'T1' : deps.runtime.tier;
  const first = deps.cfg.tier.timeframes[tierKey][0];
  if (first === undefined) {
    throw new Error(`TIMEFRAMES_${tierKey} rỗng (Config §169) — không có khung nào để lấy nến`);
  }
  if (deps.runtime.tier === 'T0') {
    deps.logger.warn('tier_t0_timeframe_fallback', { used: tierKey, note: 'Config chưa có TIMEFRAMES_T0; xem notes_F' });
  }
  return first;
}

function recoveryBlockCode(type: IntentType, c: RecoveryCompliance): 'UNKNOWN_TX_STATE' | null {
  if (type === 'ENTRY') return c.allowEntry ? null : c.blockCode;
  // TARGET/TRAIL/PROTECTIVE đều là lệnh THOÁT giảm rủi ro; khi trạng thái chưa biết thì không thoát (§123).
  return c.allowExits ? null : c.blockCode;
}

function abortedRun(
  input: PaperCycleInput,
  compliance: RecoveryCompliance,
  snapshot: WalletSnapshot,
  l1BaseFeeWei: bigint | null
): PaperCycleRun {
  return {
    cycleId: input.cycleId,
    decision: null,
    state: input.state,
    reason: 'FEED_UNAVAILABLE',
    fill: null,
    closedTrade: false,
    gateCalled: false,
    wrote: false,
    degraded: false,
    blockedByRecovery: false,
    recovery: compliance,
    snapshot,
    l1BaseFeeWei,
    requiredTargetBps: NO_EDGE_BPS
  };
}

/**
 * Chạy MỘT chu kỳ ở MODE=PAPER. Thứ tự (số trong ngoặc = mục của brief R1):
 *  (g) tiêu thụ phục hồi → (b) snapshot ví (+bảng giá B4) → (c) L1 base fee → assessGas (B7)
 *  → (a) nến đã đóng 2 nguồn + mid (B6/§114, tôn trọng degraded) → quote tham chiếu + §61
 *  → (d) `cycleRunner` → (e) cổng THẬT `pipelineGateWithExitRetry` → (f) `runPaperCycleGated`.
 * Mọi nhánh từ chối đều có mã §108; không nhánh nào đụng sổ khi cổng không cho qua.
 */
export async function runPaperCycleOnce(deps: PaperRunnerDeps, input: PaperCycleInput): Promise<PaperCycleRun> {
  assertPaperMode(deps.cfg);
  const { cfg, runtime, logger } = deps;
  const wallet = cfg.walletAddress as Address;
  const nowMs = deps.now();

  // §169 — MỘT nguồn chính sách (P7-G mục 3): mọi trần/ngưỡng của chu kỳ đọc từ `Config`, KHÔNG từ tham
  // số tầng gọi (trước đây operator sửa `.env` vô hiệu — review P7 mục F3). `runtime` chỉ giữ giá trị của
  // chain/allowlist (địa chỉ, giá, gas price, tier). Tên trường của `cfg.limits` TRÙNG tên trường của
  // `PipelineRuntimeInputs` nên phép hợp nhất dưới đây là tường minh, không ép kiểu.
  // (P7-I mục 6: `l1BaseFeeWei` được gắn SAU khi đọc được — xem ngay dưới `readL1BaseFeeWei`.)
  const exitCfg: ExitConfig = cfg.exits;
  const gridCfg: GridConfig = cfg.grid;
  const gasReserve = cfg.gasReserve;
  // §87 `noPendingTx` — lớp bảo vệ THỨ HAI (lớp thứ nhất là cổng phục hồi §88): "có giao dịch chưa giải
  // quyết" là câu hỏi về DB TẠI THỜI ĐIỂM CHẠY, không phải hệ quả của `kind` phục hồi (một tx có thể được
  // ghi SAU lần phục hồi khởi động) ⇒ đọc thẳng từ DB.
  const hasUnresolvedTx = listPendingTxs(deps.db).length > 0;

  // (g) §88 — kế hoạch phục hồi được TIÊU THỤ, không chỉ để log.
  const compliance = recoveryCompliance(input.recovery);
  if (compliance.blockCode !== null) {
    logger.warn('recovery_limits_cycle', {
      kind: compliance.kind,
      plan: compliance.plan.join(' -> '),
      note: 'trạng thái tx chưa xác định: cấm VÀO lệnh mới và mọi lệnh thoát (§123)'
    });
  }

  // (c) L1 base fee (B7) — đọc TRƯỚC snapshot để assessGas bên dưới đếm được phí L1.
  const l1BaseFeeWei = await readL1BaseFeeWei(deps.reader);
  if (l1BaseFeeWei === null) {
    logger.warn('l1_base_fee_unavailable', { note: 'ArbGasInfo 0x..6c không trả số — assessGas chạy KHÔNG phí L1 (cận dưới)' });
  }
  // P7-I mục 6: ngưỡng §61 nội bộ pipeline cũng phải đếm phí L1 — truyền base fee đã đọc vào mapper
  // (`swapCostUsd`), CÙNG mô hình gas của runner. `null` ⇒ bỏ trường (cận dưới, không bịa 0).
  const pipelineRuntime: PipelineRuntimeInputs = {
    ...runtime,
    ...cfg.limits,
    ...(l1BaseFeeWei === null ? {} : { l1BaseFeeWei })
  };

  // (b) Ví là nguồn sự thật (§130) — B4: bảng giá USD theo ĐỊA CHỈ, không bao giờ suy từ symbol (Rule 4).
  const usdt0Spec = specByAddress(deps.specs, runtime.tokens.usdt0, 'USDT0');
  const wethSpec = specByAddress(deps.specs, runtime.tokens.weth, 'WETH');
  const usdPerUnit = usdPricesFromSpecs(deps.specs, runtime.ethUsd);
  const usdt0UsdPrice = usdPerUnit[usdt0Spec.address.toLowerCase()];
  if (usdt0UsdPrice === undefined || !Number.isFinite(usdt0UsdPrice) || usdt0UsdPrice <= 0) {
    throw new Error(`allowlist thiếu pricing cho USD₮0 (${usdt0Spec.address}) — không suy giá từ symbol (Rule 4, B4)`);
  }

  const walletSnap = await snapshotWallet(deps.reader, {
    address: wallet,
    ethUsd: runtime.ethUsd,
    specs: deps.specs,
    gasPriceWei: runtime.gasPriceWei,
    gasTxCount: gasReserve.txCount,
    gasMultiplier: gasReserve.multiplier,
    microModeThresholdUsd: gasReserve.microModeThresholdUsd,
    usdPerUnitByAddress: usdPerUnit
  });

  // (c) §22 + B7: dự trữ gas PHẢI đếm phí L1 (`gasUsedForL1 × L1 base fee`). `snapshotWallet` không nhận
  // `l1BaseFeeWei` (API của nó không có tham số đó), nên tầng wiring tính LẠI bằng ĐÚNG hàm `assessGas`
  // với tham số L1 rồi dùng bản có L1 cho mọi cổng phía sau (pipeline `gasReserveOk`/GAS_STARVED).
  const gasWithL1 = assessGas({
    nativeEthWei: walletSnap.nativeEthWei,
    gasPriceWei: runtime.gasPriceWei,
    ethUsd: runtime.ethUsd,
    txCount: gasReserve.txCount,
    multiplier: gasReserve.multiplier,
    ...(l1BaseFeeWei === null ? {} : { l1BaseFeeWei })
  });
  const snapshot: WalletSnapshot = { ...walletSnap, gas: gasWithL1 };

  // (a) Nến ĐÃ ĐÓNG 2 nguồn + mid 2 nguồn (§100/§5148 + §114). Lỗi mạng/nguồn = chu kỳ DỪNG có mã,
  // không im lặng và không đoán giá.
  const tf = chooseTimeframe(deps);
  const fetchCandles = deps.fetchCandles ?? ((t: Timeframe, bars: number) => fetchConsensusCandles(t, bars, pipelineRuntime.maxFeedQuoteDeviationBps));
  const fetchMid = deps.fetchMid ?? ((maxDeviationBps: number) => getConsensusMid(maxDeviationBps));
  let candles: ConsensusCandles;
  let candles1h: ConsensusCandles;
  let mid: ConsensusMid;
  try {
    candles = await fetchCandles(tf, MIN_HISTORY_BARS);
    candles1h = tf === '1H' ? candles : await fetchCandles('1H', MIN_HISTORY_BARS);
    mid = await fetchMid(pipelineRuntime.maxFeedQuoteDeviationBps);
  } catch (err) {
    logger.warn('cycle_feed_unavailable', { detail: (err as Error).message });
    return abortedRun(input, compliance, snapshot, l1BaseFeeWei);
  }
  const degraded = candles.degraded || candles1h.degraded || mid.degraded;
  if (degraded) {
    logger.warn('cycle_degraded', {
      timeframe: tf,
      candleSources: candles.sources.join(','),
      missing: mid.missing.join(','),
      note: 'dữ liệu suy giảm (§114): KHÔNG mở lệnh mới; đang LONG thì chỉ stop ATR/time-stop chạy'
    });
  }

  // Cổng pipeline THẬT + vòng retry/backoff/alert của PROTECTIVE_EXIT (R1 — Part D dòng 5128).
  // §61: chi phí phía RA phải lấy từ quote **SELL** THẬT mà CỔNG vừa lấy ("quote thoát thật thay thế
  // ước lượng"), và cổng chạy SAU khi `paperCfg` được dựng ⇒ GHI LẠI quote SELL cuối cùng đi qua cổng,
  // đọc lại đúng lúc sổ ảo ghi (xem `exitQuoteCostBps` bên dưới).
  let lastSellQuote: QuoteResult | null = null;
  const pipelineCfg = pipelineConfigFromConfig(cfg, pipelineRuntime);
  const portsBase: Omit<PipelinePorts, 'snapshot' | 'inventoryRaw' | 'pendingTx' | 'breaker' | 'equity' | 'approveCapRaw'> = {
    reader: deps.reader,
    db: deps.db,
    now: deps.now,
    cfg: pipelineCfg,
    obtainQuote: async (side, amountInRaw) => {
      const q = await deps.obtainQuote(side, amountInRaw);
      if (side === 'SELL' && q !== null) lastSellQuote = q;
      return q;
    },
    simulate: deps.simulate,
    getAllowance: (token: Address, spender: Address) => deps.reader.getAllowance(token, wallet, spender)
  };

  // §59: "0 once both approvals exist" — chỉ khi CẢ HAI allowance đã có thì mới bỏ phân bổ setup.
  // Đọc lỗi ⇒ coi như CHƯA có (hướng thận trọng: vẫn phân bổ chi phí setup), có warn.
  let approvalsDone = false;
  try {
    const [allowUsdt0, allowWeth] = await Promise.all([
      deps.reader.getAllowance(runtime.tokens.usdt0, wallet, runtime.router),
      deps.reader.getAllowance(runtime.tokens.weth, wallet, runtime.router)
    ]);
    approvalsDone = allowUsdt0 > 0n && allowWeth > 0n;
  } catch (err) {
    logger.warn('allowances_unreadable', { detail: (err as Error).message, note: 'coi như chưa approve (§59 thận trọng)' });
  }

  // ★ Tồn kho WETH: ưu tiên tồn kho ẢO khi sổ mở vị thế (tiền lệ backtest) — nếu không, PAPER không
  // bao giờ đóng được vị thế ảo trên ví thật không giữ WETH. FLAT ⇒ đọc chain (không SELL rỗng).
  const virtualWethRaw = virtualInventoryRaw(input.state.ledger);
  const inventoryWethRaw = virtualWethRaw > 0n ? virtualWethRaw : assetRawByAddress(snapshot, runtime.tokens.weth);

  const ports: PipelinePorts = {
    ...portsBase,
    approveCapRaw: deps.approveCapRaw ?? 0n,
    snapshot,
    breaker: input.recovery.breaker,
    equity: {
      dayStartUsd: input.state.ledger.dayStartEquityUsd,
      peakUsd: input.state.ledger.peakEquityUsd,
      currentUsd: input.state.ledger.equityUsd,
      consecutiveLosses: input.state.ledger.consecutiveLosses,
      lastLossAtMs: input.state.ledger.lastLossAtMs
    },
    // Rule 4 (§137, review P7 F1): khoá là ĐỊA CHỈ LOWERCASE của token, KHÔNG phải `spec.key` — trước
    // đây pipeline tra hằng số `'USDT0'`/`'WETH'` còn runner đánh khoá theo tên allowlist ⇒ đổi tên khoá
    // là MỌI SELL chết `INSUFFICIENT_INVENTORY` (vị thế không thoát được). Nay hai bên nói cùng một ngôn ngữ.
    inventoryRaw: {
      [runtime.tokens.usdt0.toLowerCase()]: assetRawByAddress(snapshot, runtime.tokens.usdt0),
      [runtime.tokens.weth.toLowerCase()]: inventoryWethRaw
    },
    // §87 `noPendingTx`: có tx chưa giải quyết trong DB (PENDING/BROADCAST/UNKNOWN) ⇒ lớp bảo vệ thứ hai
    // bật; cổng phục hồi §88 ở ngay dưới là lớp thứ nhất (chặn CẢ vào lẫn thoát khi trạng thái chưa rõ).
    pendingTx: hasUnresolvedTx || !compliance.allowEntry
  };

  // ★ Quote THAM CHIẾU (§61/§45): cỡ lệnh = min(deployable, trần LIVE), sàn = MIN_ORDER_USD (công thức
  // tham chiếu của backtest). Quote lỗi/không có ⇒ requiredTargetBps = +∞ (không mở lệnh mới), vẫn để
  // cổng xử lý tiếp — vòng retry của PROTECTIVE_EXIT phải có cơ hội chạy (NO_POOL/SIMULATION_FAILED…).
  const refOrder = orderSizeUsd({
    deployableUsd: snapshot.deployableUsd,
    minOrderUsd: cfg.economics.minOrderUsd,
    liveNotionalCapUsd: cfg.economics.liveNotionalCapUsd
  });
  const refNotional = refOrder.usd > 0 ? refOrder.usd : cfg.economics.minOrderUsd;
  const refAmountIn = toRawAmountUsd(refNotional, usdt0UsdPrice, usdt0Spec.decimals);
  let preQuote: QuoteResult | null = null;
  if (!degraded && refAmountIn > 0n) {
    try {
      preQuote = await deps.obtainQuote('BUY', refAmountIn);
    } catch (err) {
      logger.warn('pre_quote_failed', { detail: (err as Error).message });
      preQuote = null;
    }
    if (preQuote === null) {
      logger.warn('pre_quote_unavailable', { refAmountIn: refAmountIn.toString(), note: 'quote tham chiếu §61 không có ⇒ không đủ biên cho ENTRY; STOP/TIME của vị thế LONG KHÔNG bị che' });
    }
  }

  // §61/§62 (P7-G mục 1): MỘT MÔ HÌNH GAS cho CẢ chu kỳ. `gasModel` là nguồn DUY NHẤT:
  //  - ngưỡng §61 đọc qua `cycleGasUsd(gasModel)`;
  //  - sổ ảo đọc qua `cycleLedgerGas(gasModel)` (cùng số gas/overhead/L1, khác cách biểu diễn).
  // Trước đây ngưỡng đếm quote + overhead + L1 còn sổ chỉ đếm quote ⇒ PnL/win-rate PAPER lạc quan so với
  // chính ngưỡng đã dùng để vào lệnh (bug F2, trái §62 "mỗi khoản một chủ").
  const gasModel: CycleGasModel = {
    quoteGasUnits: preQuote?.gasEstimate ?? RESERVE_SWAP_GAS_UNITS,
    overheadGasUnits: TX_OVERHEAD_GAS_UNITS,
    l1GasUnits: L1_GAS_UNITS_PER_SWAP,
    l1BaseFeeWei,
    gasPriceWei: runtime.gasPriceWei,
    ethUsd: runtime.ethUsd
  };
  const gasUsdSwap = cycleGasUsd(gasModel);
  const requiredTargetBps =
    preQuote === null
      ? NO_EDGE_BPS
      : economicsRequiredTargetBps({
          entryQuoteCostBps: quoteCostBpsEntry(preQuote),
          exitCostMarginBps: cfg.economics.exitCostMarginBps,
          gasUsdEntry: gasUsdSwap,
          gasUsdExit: gasUsdSwap,
          notionalUsd: refNotional,
          setupGasUsd: gasPerSwapUsd(BigInt(cfg.economics.approvalGasUnits), runtime.gasPriceWei, runtime.ethUsd),
          setupAmortizeCycles: cfg.economics.setupAmortizationTrades,
          approvalsDone,
          costSafetyMult: cfg.economics.costSafetyMult,
          minNetProfitBps: cfg.economics.minNetProfitBps
        });

  // ★ Chi phí phía VÀO cho sổ ảo = ĐÚNG số hạng mà `pipeline.requiredTargetBps` dùng (§61). Không có quote
  // tham chiếu (hiếm; chỉ khi nguồn quote chết) ⇒ dùng CẬN TRÊN thận trọng (trần impact §169 + biên thoát)
  // — hướng làm PnL KHÔNG bị thổi phồng; đã có warn ở trên.
  const entryCostBps = preQuote !== null ? quoteCostBpsEntry(preQuote) : pipelineRuntime.maxPriceImpactBps;

  // (e) Cổng THẬT: pipeline + vòng retry/backoff/alert của PROTECTIVE_EXIT (R1). Mặc định của tầng
  // production đúng như brief: sleep=realSleep (§165), now, alert=loggerAlertSink(logger) (§167-168).
  const retryDeps: RetryDeps = {
    sleep: deps.sleep ?? realSleep,
    now: deps.now,
    alert: deps.alert ?? loggerAlertSink(logger)
  };
  const retryPolicy = retryPolicyFromConfig(cfg.exitRetry);
  const realGate: IntentGate =
    deps.gate === undefined
      ? pipelineGateWithExitRetry(ports, retryPolicy, retryDeps)
      : // Cổng TIÊM (test): thay ĐÚNG lớp pipeline, vẫn đi qua vòng retry/backoff/alert như production ⇒
        // đường code của `wrote` (R2) không bị rẽ nhánh.
        protectiveExitGate(deps.gate, retryPolicy, retryDeps);

  let gateCalled = false;
  let wrote = false;
  let blockedByRecovery = false;
  // Cổng phục hồi (§88) bọc NGOÀI cổng thật: bị chặn ⇒ sổ không đụng, mã §108 rõ ràng.
  const guardedGate: IntentGate = async (intent) => {
    const blockCode = recoveryBlockCode(intent.type, compliance);
    if (blockCode !== null) {
      blockedByRecovery = true;
      logger.warn('intent_blocked_by_recovery', {
        cycleId: input.cycleId,
        intentId: intent.intentId,
        intentType: intent.type,
        code: blockCode,
        kind: compliance.kind,
        plan: compliance.plan.join(' -> ')
      });
      return { ok: false, reason: blockCode };
    }
    gateCalled = true;
    const verdict = await realGate(intent);
    if (verdict.wrote === true) wrote = true;
    return verdict;
  };

  // (d) Quyết định của runner. `degraded` ⇒ đi nhánh "thiếu dữ liệu" có sẵn (xem doc đầu file).
  const features1h = computeFeatures(candles1h.candles);
  const inputs: CycleInputs = {
    nowMs,
    candles: degraded ? [] : candles.candles,
    price: mid.price,
    atrPct1h: features1h.atrPct,
    adverseRegimeBars: input.adverseRegimeBars,
    deployableUsd: snapshot.deployableUsd,
    minOrderUsd: cfg.economics.minOrderUsd,
    liveNotionalCapUsd: cfg.economics.liveNotionalCapUsd,
    requiredTargetBps,
    inventoryWethRaw,
    usdt0Decimals: usdt0Spec.decimals,
    wethDecimals: wethSpec.decimals,
    usdt0UsdPrice,
    exitCfg,
    gridCfg,
    cycleId: input.cycleId,
    intentId: input.intentId
  };

  const paperCfg: PaperExecutorConfig = {
    // Chỉ dùng khi TẠO sổ mới; runner không tạo sổ — state do caller giữ (§86).
    initialEquityUsd: input.state.ledger.realizedEquityUsd,
    approvalsDone,
    wethDecimals: wethSpec.decimals,
    entryQuoteCostBps: entryCostBps,
    /**
     * §61 (P7-G 1b): chi phí phía RA lấy từ quote **SELL** THẬT mà cổng vừa lấy; CHỈ khi chu kỳ này chưa
     * từng có quote thoát nào mới dùng ước lượng `entry + EXIT_COST_MARGIN_BPS`.
     *
     * Là GETTER có chủ ý: `runPaperCycleGated` đọc nó SAU khi cổng đã chạy — chính lúc `lastSellQuote`
     * được điền. Đọc sớm (như bản trước) là lấy quote BUY của ngưỡng §61 cho cả phía RA ⇒ phía thoát bị
     * lạc quan khi giá thoát tệ hơn.
     */
    get exitQuoteCostBps(): number {
      return lastSellQuote !== null
        ? quoteCostBpsEntry(lastSellQuote)
        : entryCostBps + cfg.economics.exitCostMarginBps;
    },
    // §62: sổ ảo dùng ĐÚNG mô hình gas của ngưỡng §61 (`cycleLedgerGas`) — không còn "bản thứ hai" rẻ hơn.
    gas: cycleLedgerGas(gasModel)
  };

  // (f) Cổng TRƯỚC, ghi sổ SAU — chỉ khi cổng cho qua mới có fill/ClosedTrade.
  const outcome = await runPaperCycleGated(input.state, inputs, paperCfg, guardedGate);

  logger.info('paper_cycle', {
    cycleId: input.cycleId,
    intentId: input.intentId,
    reason: outcome.reason,
    intentType: outcome.decision.intentType,
    side: outcome.decision.side,
    amountInRaw: outcome.decision.amountInRaw.toString(),
    // `String(...)` giữ nguyên giá trị hữu hạn lớn của §61 khi không có quote (JSON.stringify giữ số).
    requiredTargetBps: String(requiredTargetBps),
    degraded,
    gateCalled,
    wrote,
    blockedByRecovery,
    fill: outcome.fill?.kind ?? null,
    closedTrade: outcome.closedTrade
  });

  return {
    cycleId: input.cycleId,
    decision: outcome.decision,
    state: outcome.state,
    reason: outcome.reason,
    fill: outcome.fill,
    closedTrade: outcome.closedTrade,
    gateCalled,
    wrote,
    degraded,
    blockedByRecovery,
    recovery: compliance,
    snapshot,
    l1BaseFeeWei,
    requiredTargetBps
  };
}
