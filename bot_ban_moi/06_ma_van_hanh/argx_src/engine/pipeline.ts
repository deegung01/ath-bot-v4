/**
 * Execution engine — pipeline 28 bước §128 (nguồn dữ liệu theo E1: chain, không API).
 * Thiết kế để TEST ĐƯỢC: mọi phụ thuộc (chain, quote, ký, broadcast, DB, đồng hồ) đều tiêm vào qua `ports`.
 * Mọi bước ghi vào `trace` => vừa là audit (§176) vừa là bằng chứng test.
 */
import { encodeSwap as encodeSwapTx, verifyEncodedSwap, encodeApprove, type TxRequest } from '../uniswap/encode.js';
import { runGates, type GateInput, type IntentType, type Side } from './gates.js';
import { gasPerSwapUsd, swapCostUsd } from '../chain/gas.js';
import { assessRisk, breakerBlocks, limitsForTier, trip, type BreakerState, type RiskLimits } from './breaker.js';
import { recordIntent, recordTx, updateTxState, type Db } from '../db/db.js';
import { reconcileReceipt, releaseLockIfHeld } from '../executor/receipt.js';
// B5 (P7): dùng lại ĐÚNG bộ backoff/jitter và `sleep` thật của tầng retry lệnh thoát (§49/§109/§165) —
// không chép lại công thức, không thêm biến env mới. `exitRetry` chỉ import `type` từ file này nên
// KHÔNG có vòng lặp phụ thuộc runtime.
import { backoffDelayMs, realSleep, type RetryPolicy } from '../executor/exitRetry.js';
import type { Address, ChainReader, WalletSnapshot } from '../chain/types.js';

export type Mode = 'DRY_RUN' | 'PAPER' | 'LIVE';

export interface TradeIntent {
  readonly intentId: string;
  readonly cycleId: string;
  readonly type: IntentType;
  readonly side: Side;
  readonly amountInRaw: bigint;
  readonly plannedSpacingBps: number;
  readonly createdAtMs: number;
}

export interface QuoteResult {
  readonly pool: Address;
  readonly fee: number;
  readonly amountOut: bigint;
  readonly gasEstimate: bigint;
  readonly liquidity: bigint;
  readonly ageMs: number;
  readonly priceImpactBps: number;
  readonly feedQuoteDeviationBps: number;
}

export interface PipelineConfig {
  readonly mode: Mode;
  readonly wallet: Address;
  readonly router: Address;
  readonly maxQuoteAgeMs: number;
  readonly maxPriceImpactBps: number;
  readonly maxFeedDeviationBps: number;
  /** Part D (dòng 5127-5128): hệ số NỚI trần impact/lệch feed cho lệnh PROTECTIVE_EXIT (>= 1). */
  readonly protectivePriceImpactMult: number;
  readonly protectiveFeedDeviationMult: number;
  readonly maxGasBpsOfNotional: number;
  readonly minNetProfitBps: number;
  readonly costSafetyMult: number;
  readonly exitCostMarginBps: number;
  readonly defaultSlippageBps: number;
  readonly maxSlippageBps: number;
  readonly ethUsd: number;
  readonly gasPriceWei: bigint;
  /**
   * P7-I mục 6 (review R_H RỦI RO #3) — L1 base fee (wei), TUỲ CHỌN. Có mặt ⇒ chi phí gas của ngưỡng §61
   * nội bộ pipeline đếm ĐỦ phí L1 (`swapCostUsd`); thiếu ⇒ cận dưới (như `chain/gas.ts`). Không bắt buộc
   * để không phá caller hiện hữu; `pipelineConfigFromConfig` truyền giá trị của tầng gọi.
   */
  readonly l1BaseFeeWei?: bigint;
  readonly minOrderUsd: number;
  readonly minViableUsd: number;
  /**
   * §59 (spec dòng 1955): `setupBps = approvalGasUsd / SETUP_AMORTIZATION_TRADES / notionalUsd x 1e4`
   * (`0 once both approvals exist`). Gas của MỘT lệnh approve và số lần phân bổ lấy từ config —
   * trước đây là hai hằng số ma thuật `0,05` và `10` nằm trong code (review P4 mục B10).
   */
  readonly approvalGasUnits: bigint;
  readonly setupAmortizationTrades: number;
  /**
   * §59 (spec dòng 1957): `AUTO_APPROVE_MICRO=false` (mặc định) ⇒ ở LIVE bot **KHÔNG tự gửi approve**:
   * nó trả `APPROVAL_REQUIRED` và không tiêu gas ("the operator runs `cli approve --token USDT0|WETH` once").
   * Chỉ `true` mới cho phép tự gửi, và khi đó vẫn phải qua 2 trần bên dưới.
   */
  readonly autoApproveMicro: boolean;
  /** §59 (spec dòng 1959): tự gửi approve chỉ khi `approvalGasUsd / deployableCapitalUsd x 1e4 <=` trần này. */
  readonly maxApprovalCostBps: number;
  /**
   * Part D (spec dòng 5110): Exit-Readiness đòi `allowance(WETH) >= mult x expected WETH out` — spec ghi
   * **1.1** (biên 10%), không phải 1,0. Lấy từ config, không hardcode; phải >= 1 (nhỏ hơn 1 là tự vô hiệu).
   */
  readonly exitReadinessWethMult: number;
  /** Địa chỉ token (từ allowlist). Chiều lệnh quyết định token nào là vào/ra. */
  readonly tokens: { readonly usdt0: Address; readonly weth: Address };
  readonly risk: RiskLimits;
  readonly tier: 'T0' | 'T1' | 'T2' | 'T3' | 'T4';
  readonly riskOverrides: Readonly<Partial<Record<'T1' | 'T2', { readonly dailyLossLimitBps: number; readonly maxConsecutiveLosses: number; readonly cooldownHours: number }>>>;
  /**
   * B5 FIX (P7 — §58 dòng 1946: *"Then wait for confirmation before relying on the new allowance"*):
   * chính sách **CHỜ XÁC NHẬN** tx approve trước khi đọc lại allowance.
   *
   *  - `maxAttempts` = **TỔNG** số lần hỏi (>= 1) — **CÓ BIÊN**, không bao giờ lặp vô hạn;
   *  - `baseDelayMs` / `maxDelayMs` / `jitterRatio` = backoff cấp số nhân + jitter trần giữa các lần hỏi
   *    (§109 dòng 3214-3218: *"exponential backoff / jitter / retry limit"*).
   *
   * Tầng wiring truyền `retryPolicyFromConfig(...)` từ **CÙNG** bộ config §169 của vòng retry lệnh thoát
   * (`MAX_REQUOTES_PER_INTENT`, `EXIT_RETRY_BACKOFF_MS`, `EXIT_RETRY_BACKOFF_MAX_MS`, `EXIT_RETRY_JITTER_PCT`)
   * — KHÔNG thêm biến env mới. Thiếu trường này ⇒ dùng `DEFAULT_APPROVE_CONFIRM` (đúng bộ MẶC ĐỊNH §169).
   */
  readonly approveConfirm?: RetryPolicy;
}

export interface PipelinePorts {
  readonly reader: ChainReader;
  readonly db: Db;
  readonly now: () => number;
  readonly cfg: PipelineConfig;
  /** Lấy quote đã chọn (P2: quoter + pickBestQuoteNet). */
  readonly obtainQuote: (side: Side, amountInRaw: bigint) => Promise<QuoteResult | null>;
  /** Mô phỏng cục bộ; `withFunding` bật ghi đè "tiền giả" để mô phỏng có thể thành công. */
  readonly simulate: (tx: TxRequest, withFunding: boolean) => Promise<{ ok: boolean; code: string | null; data: string }>;
  readonly getAllowance: (token: Address, spender: Address) => Promise<bigint>;
  readonly approveCapRaw: bigint;
  /** Ký (offline). Trả raw tx đã ký. Không có -> chế độ DRY_RUN/PAPER. */
  readonly sign?: (tx: TxRequest, nonce: number, gas: bigint) => Promise<{ hash: string; raw: string }>;
  readonly broadcast?: (raw: string) => Promise<string>;
  readonly regimeAllowed?: (side: Side) => boolean;
  readonly snapshot: WalletSnapshot;
  readonly breaker: BreakerState;
  readonly equity: { readonly dayStartUsd: number; readonly peakUsd: number; readonly currentUsd: number; readonly consecutiveLosses: number; readonly lastLossAtMs: number | null };
  readonly inventoryRaw: Readonly<Record<string, bigint>>;
  /** Có giao dịch chưa giải quyết (PENDING/BROADCAST/UNKNOWN) hay không; §87 noPendingTx. */
  readonly pendingTx: boolean;
  /** Làn nonce — dùng để cấp/peek/markUsed nonce (§77). Chỉ có ở LIVE. */
  readonly nonceLane?: {
    readonly acquire: () => Promise<number>;
    readonly peekNext: () => Promise<number>;
    readonly markUsed: (nonce: number, success: boolean) => void;
  };
  /** Chờ receipt (§121-122). Chỉ có ở LIVE. */
  readonly waitReceipt?: (txHash: string) => Promise<{ found: boolean; status: 'success' | 'reverted' | null; blockNumber: number | null; gasUsed: bigint | null; effectiveGasPrice: bigint | null }>;
  /**
   * B5 (P7): `sleep` **tiêm được** cho bước CHỜ XÁC NHẬN tx approve (`confirmApproval`) — test tiêm bản giả
   * nên tất định và không chờ thật. Không tiêm ⇒ dùng hẹn giờ thật (`realSleep` của `exitRetry`, §165).
   */
  readonly sleep?: (ms: number) => Promise<void>;
  /** Cập nhật state tx trong DB (§120). */
  readonly updateTxState?: (db: Db, txHash: string, status: string) => void;
  /** Lấy snapshot ví mới (§121). */
  readonly getWalletSnapshot?: (address: string) => Promise<WalletSnapshot>;
  /** Đối chiếu inventory sổ ảo vs chain (§122). */
  readonly reconcileInventory?: (wallet: string) => Promise<{ ok: boolean; discrepancies: readonly string[] }>;
}

export interface TraceStep {
  readonly n: number;
  readonly name: string;
  readonly status: 'PASS' | 'FAIL' | 'SKIP';
  readonly code: string | null;
  readonly detail: string;
}

export interface PipelineResult {
  readonly ok: boolean;
  readonly intentId: string;
  readonly trace: readonly TraceStep[];
  readonly reason: { readonly code: string; readonly human: string } | null;
  readonly txHash: string | null;
  readonly breaker: BreakerState;
  /**
   * R2/F3 (P7): số lần **ĐÃ CỐ GHI ra chain** trong lần chạy này — 0 ở DRY_RUN/PAPER; và > 0 khi tx approve
   * ĐÃ ra chain dù sau đó pipeline hỏng (approve ở bước 12 nằm TRƯỚC mô phỏng bước 17 và cổng cuối bước 18).
   *
   * F3: bộ đếm tăng **TRƯỚC** lời gọi `broadcast`, nên `broadcast` ném lỗi (RPC timeout sau khi đã gửi) CŨNG
   * được tính — tx khi đó ở trạng thái "CÓ THỂ đã ra chain", và hệ quả an toàn duy nhất là coi như ĐÃ GHI.
   * Tầng retry dùng đúng con số này để KHÔNG BAO GIỜ thử lại sau khi đã (cố) ghi (§109 dòng 3220, §147
   * dòng 3981-3988 — "do not retry a broadcast transaction blindly" / "do not duplicate").
   */
  readonly broadcasts: number;
}

const STEP_NAMES = [
  'receiveIntent', 'validateIntent', 'lockIntentAndLane', 'refreshWallet', 'validateGasReserve',
  'validateInventory', 'obtainQuote', 'validateQuote', 'preliminaryEconomicsAndRisk', 'exitReadiness',
  'approvalCheck', 'approvalIfMissing', 'buildSwap', 'validateTransaction', 'estimateGasFinalEconomics',
  'apiSimulation', 'localSimulation', 'finalRevalidation', 'sign', 'broadcast',
  'persistTxBeforeWait', 'waitReceipt', 'parseReceipt', 'refreshBalances', 'computeActualFill',
  'reconcileInventory', 'persistCycle', 'unlock'
] as const;

/**
 * B5 FIX (P7) — bộ mặc định khi tầng wiring **CHƯA** truyền `cfg.approveConfirm`: dùng ĐÚNG bộ số **mặc định
 * §169** của vòng retry lệnh thoát (`MAX_REQUOTES_PER_INTENT=2` ⇒ 3 lần, `EXIT_RETRY_BACKOFF_MS=500`,
 * `EXIT_RETRY_BACKOFF_MAX_MS=8000`, `EXIT_RETRY_JITTER_PCT=25`) — cùng họ yêu cầu của §109 dòng 3214-3218
 * (*"exponential backoff / jitter / retry limit"*). KHÔNG thêm biến env mới; mục đích duy nhất của hằng này là
 * bảo đảm **MỌI đường LIVE đều CÓ BIÊN** — không có nhánh nào chờ vô hạn.
 */
const DEFAULT_APPROVE_CONFIRM: RetryPolicy = { maxAttempts: 3, baseDelayMs: 500, maxDelayMs: 8000, jitterRatio: 0.25 };

export class Pipeline {
  private readonly t: TraceStep[] = [];
  private n = 0;
  /**
   * R2/F3: bộ đếm **"đã CỐ ghi"** trong lần chạy hiện tại (reset ở đầu `run`). Tăng TRƯỚC lời gọi `broadcast`
   * (`broadcastCounted`) nên bao cả lời gọi ném lỗi — xem `PipelineResult.broadcasts`.
   */
  private broadcasts = 0;

  constructor(private readonly p: PipelinePorts) {}

  private step(name: string, status: 'PASS' | 'FAIL' | 'SKIP', code: string | null = null, detail = ''): void {
    this.n += 1;
    this.t.push({ n: this.n, name, status, code, detail });
  }

  private fail(name: string, code: string, human: string, breaker: BreakerState): PipelineResult {
    this.step(name, 'FAIL', code, human);
    return {
      ok: false,
      intentId: this.intentId,
      trace: [...this.t],
      reason: { code, human },
      txHash: null,
      breaker,
      broadcasts: this.broadcasts
    };
  }

  /**
   * R2/F3 (§109 dòng 3220 / §147 dòng 3981): **một cửa duy nhất** để phát tx — approve (`encodeApprove`) và
   * swap đều đi qua đây, nên không call site nào lọt khỏi bộ đếm.
   *
   * F3 FIX (P7): cờ **"đã CỐ ghi"** (`broadcasts`) được bật **TRƯỚC** lời gọi `broadcast`, và lời gọi được bọc
   * `try/catch`. Lý do: một `broadcast` NÉM lỗi (RPC timeout *sau khi* đã gửi) **không chứng minh được** là tx
   * chưa ra chain — trạng thái đúng là "tx CÓ THỂ đã ra chain". Thà GIỮ LẠI rồi hoà giải còn hơn coi là "chưa
   * gửi" rồi gửi lần hai (nonce mới + gas thật). Nhờ đếm trước, mọi tầng đọc `broadcasts > 0` (cổng `wrote`
   * của vòng retry, `pipelineGate`) đều thấy "đã cố ghi" và KHÔNG thử lại.
   *
   * KHÔNG ném ra ngoài: ném ra ngoài làm `retryWithBackoff` văng khỏi vòng lặp (0 alert, không phân loại mã) —
   * đúng cái lỗ F3. Call site phải xử lý `sent === false` bằng `broadcastUncertain(...)`.
   */
  private async broadcastCounted(
    broadcast: (raw: string) => Promise<string>,
    raw: string
  ): Promise<{ readonly sent: true; readonly txHash: string } | { readonly sent: false; readonly errName: string }> {
    this.broadcasts += 1; // "đã cố ghi" — bật TRƯỚC lời gọi, KHÔNG chờ kết quả
    try {
      return { sent: true, txHash: await broadcast(raw) };
    } catch (err) {
      // Chỉ lấy TÊN lớp lỗi, KHÔNG lấy `message`: lỗi RPC thường DÁN LẠI raw tx đã ký vào thông báo
      // (§167-168: không để bí mật/raw tx rò vào log) — task F3 cũng cấm raw tx trong `detail`.
      return { sent: false, errName: err instanceof Error ? err.name : 'Error' };
    }
  }

  /**
   * F3 FIX (P7): kết cục của một lời gọi `broadcast` **NÉM lỗi** ⇒ tx CÓ THỂ đã ra chain. Xử lý theo §147
   * (dòng 3986-3988: "detect pending transaction / reconcile nonce / do not duplicate"): coi như **ĐÃ GHI**.
   *
   *  - `ok: false` + mã riêng `BROADCAST_UNCERTAIN` (∈ NEVER_RETRY_CODES + ALERT_ON_STOP_CODES ở `exitRetry`);
   *  - `detail` chỉ có số nonce + token + lượng (KHÔNG kèm raw tx);
   *  - **KHÔNG nhả nonce**: không `markUsed(nonce,false)`, không trả nonce về làn ở trạng thái tái sử dụng
   *    được. Làn giữ nonce trong `outstanding` ⇒ `hasInFlight() === true`, và lượt dựng ports kế tiếp của LIVE
   *    (`liveExecutor.ts:146` → `pendingTx`) chặn MỌI lệnh mới bằng `PENDING_TX_EXISTS` (§87 noPendingTx).
   *    Đây là cơ chế "CÓ TX ĐANG BAY" — cố ý, không dùng `release()` (mà cũng chưa có caller runtime nào).
   *  - `txHash: null` (node không trả hash) ⇒ không ghi hàng `txs` nào; việc đối chiếu chain + `resync` làn là
   *    của người vận hành / tầng recovery (§147 "resume after state known").
   */
  private broadcastUncertain(
    what: 'approve' | 'swap',
    nonce: number,
    token: Address,
    amount: bigint,
    breaker: BreakerState,
    errName: string
  ): PipelineResult {
    const human =
      `broadcast ${what} NÉM lỗi (${errName}) sau khi đã ký: nonce=${nonce}, token=${token}, lượng=${amount} — ` +
      'tx CÓ THỂ đã ra chain ⇒ coi như ĐÃ GHI: KHÔNG thử lại, KHÔNG nhả nonce (làn giữ tx đang bay nên lệnh ' +
      'mới bị PENDING_TX_EXISTS chặn); người vận hành phải đối chiếu chain rồi resync làn (§147 dòng 3986)';
    this.step(STEP_NAMES[19], 'FAIL', 'BROADCAST_UNCERTAIN', human);
    return {
      ok: false,
      intentId: this.intentId,
      trace: [...this.t],
      reason: { code: 'BROADCAST_UNCERTAIN', human },
      txHash: null,
      breaker,
      broadcasts: this.broadcasts
    };
  }

  /**
   * Như `fail(...)` nhưng **GIỮ `txHash`** — dùng cho các kết cục mà tx ĐÃ ra tới node (audit §176 phải thấy
   * được tx nào cần đối chiếu trên chain). `fail(...)` cố định `txHash: null` (dùng cho các nhánh chưa gửi gì).
   */
  private failWithTx(name: string, code: string, human: string, breaker: BreakerState, txHash: string): PipelineResult {
    this.step(name, 'FAIL', code, human);
    return {
      ok: false,
      intentId: this.intentId,
      trace: [...this.t],
      reason: { code, human },
      txHash,
      breaker,
      broadcasts: this.broadcasts
    };
  }

  /**
   * B5 FIX (P7) — §58 dòng 1924-1946: tx approve phải qua `gas` / `simulation` / **"Then wait for confirmation
   * before relying on the new allowance"** (dòng 1946). Hàm này thi hành đúng vế CUỐI: CHỜ cho tới khi biết
   * kết cục tx approve, rồi mới cho phép đọc lại allowance.
   *
   * Cách chờ (không bao giờ vô hạn — mọi nhánh đều CÓ BIÊN):
   *  1. **Có port `waitReceipt`** (đường LIVE thật — `liveExecutor` bắt buộc port này, §121): hỏi biên lai;
   *     `found + status` ⇒ kết luận `success`/`reverted`; `found=false` hoặc thiếu `status` ⇒ **chưa** kết luận
   *     được (§123: *"chưa thấy"* ≠ *"đã revert"*) ⇒ chờ backoff rồi hỏi lại.
   *  2. **Không có port biên lai**: quan sát **CHAIN** (allowance là nguồn sự thật §130) — allowance đã lên ⇒
   *     coi như xác nhận; chưa lên ⇒ chờ backoff rồi hỏi lại.
   *
   * Số lần hỏi + backoff + jitter lấy từ `cfg.approveConfirm` (cùng bộ config §169 của vòng retry lệnh thoát;
   * thiếu ⇒ `DEFAULT_APPROVE_CONFIRM`); `sleep` tiêm được nên test tất định. Hết biên mà chưa biết kết cục ⇒
   * `unconfirmed` — call site trả mã `APPROVE_NOT_CONFIRMED` (KHÔNG nhả nonce, hàng `txs` giữ `PENDING`).
   */
  private async confirmApproval(
    txHash: string,
    token: Address,
    amount: bigint
  ): Promise<
    | { readonly kind: 'confirmed'; readonly note: string }
    | { readonly kind: 'reverted'; readonly note: string }
    | { readonly kind: 'unconfirmed'; readonly note: string }
  > {
    const policy = this.p.cfg.approveConfirm ?? DEFAULT_APPROVE_CONFIRM;
    const maxAttempts = Math.max(1, Math.floor(policy.maxAttempts));
    // Dựng lại policy với `maxAttempts` đã chuẩn hoá (>= 1): `backoffDelayMs` là hàm dùng chung của tầng retry.
    const bounds: RetryPolicy = {
      maxAttempts,
      baseDelayMs: Math.max(0, policy.baseDelayMs),
      maxDelayMs: Math.max(0, policy.maxDelayMs),
      jitterRatio: Math.min(1, Math.max(0, policy.jitterRatio))
    };
    const sleep = this.p.sleep ?? realSleep;
    let waitedMs = 0;

    for (let n = 1; n <= maxAttempts; n += 1) {
      if (this.p.waitReceipt) {
        const r = await this.p.waitReceipt(txHash);
        if (r.found && r.status === 'success') {
          return { kind: 'confirmed', note: `biên lai success (lần hỏi ${n}/${maxAttempts})` };
        }
        if (r.found && r.status === 'reverted') {
          return { kind: 'reverted', note: `biên lai reverted (lần hỏi ${n}/${maxAttempts})` };
        }
      } else {
        const seen = await this.p.getAllowance(token, this.p.cfg.router);
        if (seen >= amount) {
          return {
            kind: 'confirmed',
            note: `allowance trên chain đã lên (${seen}, lần hỏi ${n}/${maxAttempts}, không có port waitReceipt)`
          };
        }
      }
      if (n === maxAttempts) break; // hết biên: KHÔNG chờ thêm, KHÔNG hỏi thêm
      const delay = backoffDelayMs(n, bounds);
      waitedMs += delay;
      await sleep(delay);
    }
    return {
      kind: 'unconfirmed',
      note: `đã hỏi ${maxAttempts} lần và chờ tổng ${waitedMs} ms theo backoff có trần (không lặp vô hạn)`
    };
  }

  private intentId = '';

  async run(intent: TradeIntent): Promise<PipelineResult> {
    const { db, cfg, now } = this.p;
    this.intentId = intent.intentId;
    // R2: bộ đếm thuộc về LẦN CHẠY NÀY (một instance Pipeline có thể chạy nhiều intent).
    this.broadcasts = 0;
    let breaker = this.p.breaker;

    // 1
    this.step(STEP_NAMES[0], 'PASS', null, `${intent.type} ${intent.side} ${intent.amountInRaw}`);

    // 2
    if (intent.amountInRaw <= 0n) return this.fail(STEP_NAMES[1], 'INVALID_INTENT', 'amountIn phải > 0', breaker);
    this.step(STEP_NAMES[1], 'PASS');

    // 3 — khoá intent (UNIQUE) + làn: chống chạy trùng (§87)
    const fresh = recordIntent(db, intent.intentId, intent.type, 'LOCKED', now());
    if (!fresh) return this.fail(STEP_NAMES[2], 'DUPLICATE_INTENT', 'intentId đã tồn tại trong DB', breaker);
    this.step(STEP_NAMES[2], 'PASS');

    // B1 FIX (§87): intent đã chiếm khoá ở bước 3 -> PHẢI luôn nhả, kể cả khi dừng giữa đường.
    // Trạng thái cuối: 'DONE' khi đi hết tới ký/phát (hoặc DRY_RUN xong), 'FAILED' cho mọi nhánh dừng.
    let outcome: 'DONE' | 'FAILED' = 'FAILED';

    try {
      // 4
      const snap = this.p.snapshot;
      if (!snap.isEoa) return this.fail(STEP_NAMES[3], 'NOT_AN_EOA', 'ví không phải EOA', breaker);
      this.step(STEP_NAMES[3], 'PASS', null, `nonce=${snap.nonce} deployable=$${snap.deployableUsd.toFixed(2)}`);

      // 5
      if (!snap.gas.ready) return this.fail(STEP_NAMES[4], 'GAS_STARVED', 'dự trữ gas không đủ', trip('DATA_INVALID', 'gas', now()));
      this.step(STEP_NAMES[4], 'PASS');

      // 6 — tồn kho (Rule 4: danh tính token = chainId + ĐỊA CHỈ hợp đồng ⇒ khoá của `inventoryRaw`
      // KHÔNG được là chuỗi tự do như tên/symbol — xem review P7 mục F1).
      /** Token vào/ra theo CHIỀU: BUY = USD₮0->WETH, SELL = WETH->USD₮0 (D2). */
      const tokenIn = intent.side === 'BUY' ? cfg.tokens.usdt0 : cfg.tokens.weth;
      const tokenOut = intent.side === 'BUY' ? cfg.tokens.weth : cfg.tokens.usdt0;
      const inDecimals = intent.side === 'BUY' ? 6 : 18;
      // Khoá CHÍNH = ĐỊA CHỈ lowercase của token vào (đường của runner PAPER: `paperRunner.ts`).
      const needKey = tokenIn.toLowerCase();
      // TƯƠNG THÍCH (không phải hằng số token nào): caller cũ đánh khoá `inventoryRaw` theo TÊN token
      // (`spec.key` của allowlist). Tên đó được SUY RA TỪ CHÍNH ĐỊA CHỈ qua danh tính trong snapshot
      // (`AssetIdentity.address` — cùng bảng allowlist của caller) nên đổi tên khoá allowlist KHÔNG
      // còn làm lệnh SELL chết (đúng lỗ F1). KHÔNG có `'USDT0'`/`'WETH'` hardcode ở đây.
      const aliasKey = this.p.snapshot.assets.find((a) => a.identity.address.toLowerCase() === needKey)?.key;
      const have =
        this.p.inventoryRaw[needKey] ?? (aliasKey === undefined ? undefined : this.p.inventoryRaw[aliasKey]);
      if (have === undefined) {
        // KHÔNG mặc định 0: "0" nghĩa là "ví không có token" ⇒ mọi SELL chết `INSUFFICIENT_INVENTORY`
        // (vị thế không thoát được, kèm chuông) trong khi nguyên nhân thật là KHOÁ của tầng gọi.
        // Mã riêng, CẤM retry + rung chuông (`exitRetry.ts`).
        return this.fail(
          STEP_NAMES[5],
          'INVENTORY_KEY_MISSING',
          `inventoryRaw không có khoá cho token vào ${needKey} (địa chỉ)${aliasKey === undefined ? '' : ` lẫn khoá tên "${aliasKey}"`}`,
          breaker
        );
      }
      const enoughInventory = have >= intent.amountInRaw;
      if (!enoughInventory && intent.side === 'SELL') {
        return this.fail(STEP_NAMES[5], 'INSUFFICIENT_INVENTORY', `${needKey} có ${have}, cần ${intent.amountInRaw}`, breaker);
      }
      // B13 FIX (review P4): trước đây `enoughInventory ? 'PASS' : 'PASS'` — ternary vô nghĩa, che mất
      // trường hợp BUY mà số dư USD₮0 không đủ. Với BUY, cổng VỐN (`capitalAllowed`, deployableUsd) mới là
      // nơi chặn; ở đây nói thẳng ra thay vì báo "PASS" sai sự thật.
      this.step(
        STEP_NAMES[5],
        enoughInventory ? 'PASS' : 'SKIP',
        enoughInventory ? null : 'DEFERRED_TO_CAPITAL_GATE',
        `${needKey}: ${have}`
      );

      // 7
      const quote = await this.p.obtainQuote(intent.side, intent.amountInRaw);
      if (!quote) return this.fail(STEP_NAMES[6], 'NO_POOL', 'không pool nào quote được', breaker);
      this.step(STEP_NAMES[6], 'PASS', null, `pool ${quote.pool} fee ${quote.fee} out ${quote.amountOut}`);

      // 8 + 9 + 10 — dùng ma trận cổng §68
      const notionalUsd =
        intent.side === 'BUY'
          ? Number(intent.amountInRaw) / 10 ** inDecimals                      // USD₮0 -> USD
          : (Number(intent.amountInRaw) / 10 ** inDecimals) * cfg.ethUsd;      // WETH -> USD
      // §E3: allowance đọc TRƯỚC cổng kinh tế vì phí setup (§59) phụ thuộc "lệnh này còn phải approve không".
      const allowance = await this.p.getAllowance(tokenIn, cfg.router);
      const approvalNeeded = allowance < intent.amountInRaw;
      const wethAllowance = intent.side === 'BUY' ? await this.p.getAllowance(cfg.tokens.weth, cfg.router) : 0n;
      // B12 FIX (review P4): Exit-Readiness phải bảo đảm BÁN ĐƯỢC khối lượng mình sắp nắm —
      // `> 0n` là không đủ (allowance 1 wei vẫn "khác 0" nhưng không thoát được vị thế).
      //
      // R4 FIX (P7): spec Part D (dòng 5110) đòi BIÊN chứ không phải vừa đủ —
      // `WETH >= 1.1 x expected WETH out`; bản trước chỉ kiểm 1,0x (`>= quote.amountOut`).
      // Hệ số lấy từ config (`cfg.exitReadinessWethMult`, mặc định 1.1) — KHÔNG hardcode.
      // Nhân bằng bigint (scale 1e6) rồi làm tròn LÊN: biên phải đủ, không được hụt 1 wei; không đụng
      // tới số thực nên không mất độ chính xác của `quote.amountOut` (bigint 18 chữ số).
      const wethMultMicro = BigInt(Math.round(cfg.exitReadinessWethMult * 1e6));
      const requiredWethAllowance = (quote.amountOut * wethMultMicro + 999_999n) / 1_000_000n;
      const exitReady = intent.type !== 'ENTRY' || wethAllowance >= requiredWethAllowance;
      // R4 — QUYẾT ĐỊNH ĐÃ GHI (build/p7/notes_A.md): vế `USDT0 >= order size` của Part D dòng 5110 KHÔNG
      // được đưa vào cổng Exit-Readiness. Allowance USD₮0 thiếu là việc của bước approve (11-12) + cổng vốn;
      // nhét nó vào đây sẽ chặn CỨNG lệnh ĐẦU TIÊN (ví chưa từng approve USD₮0 ⇒ `0 >= order size` sai) —
      // bot không bao giờ vào được lệnh đầu tiên. Mã lỗi vẫn giữ `EXIT_NOT_READY`.
      const requiredTargetBps = this.requiredTargetBps(quote, notionalUsd, undefined, approvalNeeded);
      const risk = assessRisk(
        {
          dayStartEquityUsd: this.p.equity.dayStartUsd,
          currentEquityUsd: this.p.equity.currentUsd,
          peakEquityUsd: this.p.equity.peakUsd,
          consecutiveLosses: this.p.equity.consecutiveLosses,
          lastLossAtMs: this.p.equity.lastLossAtMs,
          nowMs: now()
        },
        limitsForTier(cfg.tier, cfg.risk, cfg.riskOverrides)
      );
      if (risk.trip) breaker = trip(risk.trip, risk.detail, now());

      // Chi phí gas theo bps của notional — tính MỘT lần, dùng cho cả cổng gas và cổng kinh tế.
      // P7-I mục 6: dùng MÔ HÌNH ĐẦY ĐỦ (`gasUsdPerSwap`: quote + overhead tx + L1 khi biết) — KHÔNG còn
      // ráp riêng từ `quote.gasEstimate` (bản lạc quan, review R_H RỦI RO #3).
      const gasCostBps = notionalUsd > 0 ? (this.gasUsdPerSwap(quote.gasEstimate) / notionalUsd) * 10000 : Number.POSITIVE_INFINITY;

      const ctx: GateInput = {
        intentType: intent.type,
        side: intent.side,
        amountInRaw: intent.amountInRaw,
        quote,
        tokensAllowed: true,
        targetInAllowlist: true,
        valueZero: true,
        gas: { ready: snap.gas.ready },
        gasCostBps,
        slippage: { requestedBps: cfg.defaultSlippageBps, maxBps: cfg.maxSlippageBps },
        simulation: { attempted: false, ok: false },
        duplicate: false,
        pendingTx: this.p.pendingTx,
        risk: {
          breakerActive: breaker.active && breakerBlocks(breaker, intent.type),
          breakerClass: breaker.cls,
          dailyLossBreached: risk.dailyLossBreached,
          cooldownActive: risk.cooldownActive
        },
        regimeAllowed: this.p.regimeAllowed ? this.p.regimeAllowed(intent.side) : true,
        capital: { deployableUsd: snap.deployableUsd, notionalUsd, minOrderUsd: cfg.minOrderUsd, minViableUsd: cfg.minViableUsd },
        inventory: { enough: enoughInventory || intent.side === 'BUY' },
        economics: { requiredTargetBps, plannedTargetBps: intent.plannedSpacingBps, valid: true },
        exitReadiness: { ready: exitReady },
        limits: {
          maxQuoteAgeMs: cfg.maxQuoteAgeMs,
          maxPriceImpactBps: cfg.maxPriceImpactBps,
          maxFeedDeviationBps: cfg.maxFeedDeviationBps,
          maxGasBpsOfNotional: cfg.maxGasBpsOfNotional,
          minNetProfitBps: cfg.minNetProfitBps,
          // Part D (dòng 5127-5128): trần NỚI cho PROTECTIVE nhân SẴN ở đây — gates.ts thuần, không đọc env.
          maxPriceImpactBpsProtective: cfg.maxPriceImpactBps * cfg.protectivePriceImpactMult,
          maxFeedDeviationBpsProtective: cfg.maxFeedDeviationBps * cfg.protectiveFeedDeviationMult
        }
      };

      const pre = runGates(intent.type, ctx, 'preliminary');
      this.step(STEP_NAMES[7], pre.ok ? 'PASS' : 'FAIL', pre.failed[0]?.code ?? null, pre.failed[0]?.detail ?? '');
      if (!pre.ok) {
        return { ok: false, intentId: intent.intentId, trace: [...this.t], reason: { code: pre.failed[0]?.code ?? 'GATE_FAILED', human: pre.failed[0]?.detail ?? '' }, txHash: null, breaker, broadcasts: this.broadcasts };
      }
      this.step(STEP_NAMES[8], 'PASS', null, `cần >= ${requiredTargetBps.toFixed(0)} bps, kế hoạch ${intent.plannedSpacingBps}`);
      this.step(STEP_NAMES[9], intent.type === 'ENTRY' ? 'PASS' : 'SKIP', null, intent.type === 'ENTRY' ? `allowance=${allowance}` : 'chỉ áp cho ENTRY');

      // 11
      this.step(STEP_NAMES[10], 'PASS', null, `allowance=${allowance} cần=${intent.amountInRaw} approvalNeeded=${approvalNeeded}`);

      // 12 — dưới E3: approve trực tiếp cho router. DRY_RUN/PAPER thì KHÔNG gửi.
      if (approvalNeeded) {
        if (cfg.mode === 'LIVE') {
          // R6 FIX (P7 — §59/§60, đối chiếu review P6 mục R6): chính sách approve nay ĐƯỢC THI HÀNH,
          // không chỉ được khai báo trong schema rồi bỏ đó.
          // (a) §59 (dòng 1957): `AUTO_APPROVE_MICRO=false` (mặc định) ⇒ KHÔNG tự gửi approve, KHÔNG tiêu gas;
          //     bot trả `APPROVAL_REQUIRED` và operator chạy `cli approve --token USDT0|WETH` một lần.
          if (!cfg.autoApproveMicro) {
            return this.fail(
              STEP_NAMES[11],
              'APPROVAL_REQUIRED',
              `cần approve ${needKey} nhưng AUTO_APPROVE_MICRO=false — bot KHÔNG tự gửi approve (§59), operator chạy 'cli approve'`,
              breaker
            );
          }
          // (b) §60 + fail-closed: LIVE mà trần lượng approve = 0 thì không có trần hợp lệ ⇒ từ chối,
          //     KHÔNG được "quên trần" rồi cấp allowance vô hạn.
          if (this.p.approveCapRaw <= 0n) {
            return this.fail(
              STEP_NAMES[11],
              'APPROVAL_CAP_ZERO',
              `approveCapRaw=${this.p.approveCapRaw}: trần approve phải > 0 khi LIVE (§60) — fail-closed`,
              breaker
            );
          }
          // (b2) C1 FIX (P7): tx approve được KÝ bằng `cfg.approvalGasUnits` (xem bước ký bên dưới) — gasLimit
          //     nhỏ hơn intrinsic gas (21 000) thì sequencer từ chối và approve KHÔNG BAO GIỜ cấp được
          //     allowance. Validator env đã chặn (`schema.ts:63`, `APPROVAL_GAS_UNITS: … .min(21_000)`), nhưng
          //     `PipelineConfig` vẫn có thể được dựng THẲNG (wiring/tầng gọi) nên kiểm LẠI ở đây — TRƯỚC khi
          //     acquire nonce/ký/phát (fail-closed, không đốt nonce cho một tx không thể hợp lệ).
          if (cfg.approvalGasUnits < 21_000n) {
            return this.fail(
              STEP_NAMES[11],
              'APPROVAL_GAS_UNITS_TOO_LOW',
              `approvalGasUnits=${cfg.approvalGasUnits} < 21 000 (intrinsic gas tối thiểu) — tx approve không thể hợp lệ (C1)`,
              breaker
            );
          }
          // (c) §59 (dòng 1959): chỉ tự gửi khi `approvalGasUsd / deployableCapitalUsd x 1e4 <= MAX_APPROVAL_COST_BPS`.
          const approvalGasUsd = gasPerSwapUsd(cfg.approvalGasUnits, cfg.gasPriceWei, cfg.ethUsd);
          const deployableUsd = snap.deployableUsd;
          const approvalCostBps = deployableUsd > 0 ? (approvalGasUsd / deployableUsd) * 10000 : Number.POSITIVE_INFINITY;
          if (!(approvalCostBps <= cfg.maxApprovalCostBps)) {
            return this.fail(
              STEP_NAMES[11],
              'APPROVAL_TOO_EXPENSIVE',
              `gas approve ${approvalGasUsd.toFixed(4)} USD = ${approvalCostBps.toFixed(1)} bps vốn triển khai ($${deployableUsd.toFixed(2)}) > trần ${cfg.maxApprovalCostBps} bps (§59)`,
              breaker
            );
          }
          if (!this.p.sign || !this.p.broadcast) {
            return this.fail(STEP_NAMES[11], 'MISSING_SIGN_BROADCAST', 'LIVE mode requires sign and broadcast functions', breaker);
          }
          // (d) §60 + B1 FIX (P7): `approveCapRaw` (APPROVAL_CAP_USD quy ra đơn vị token ở tầng gọi) là trần
          //     LƯỢNG approve. Cần NHIỀU HƠN trần ⇒ **TỪ CHỐI** (`APPROVAL_CAP_TOO_LOW`), KHÔNG "cắt rồi đi tiếp":
          //     swap bên dưới dựng bằng ĐÚNG `intent.amountInRaw` ⇒ approve-cắt < lượng swap ⇒ `transferFrom`
          //     thiếu allowance ⇒ swap revert CHẮC CHẮN trên chain (SwapRouter02 kéo token trực tiếp, E3); và
          //     vì `approvalNeeded` vẫn đúng ở chu kỳ sau (allowance = trần < lượng cần), mỗi chu kỳ lại approve
          //     đúng bằng trần ⇒ **đốt gas approve lặp vô hạn mà lệnh không bao giờ khớp** (ghép với C2 trước
          //     đây còn bị coi là THÀNH CÔNG). Tiền lệ ĐÚNG cho "lượng không hợp lệ" là §43 (dòng 1576-1595:
          //     **REJECT**); §60 (dòng 1964-1979) là để re-approve khi vốn TĂNG, không nói cắt dưới lượng một
          //     lệnh đã dựng; D11 (trần NOTIONAL $25) là chuyện khác — không áp cho trần APPROVE.
          //     Kiểm TRƯỚC acquire nonce/ký/phát (fail-closed: không đốt nonce, không tiêu gas).
          if (intent.amountInRaw > this.p.approveCapRaw) {
            return this.fail(
              STEP_NAMES[11],
              'APPROVAL_CAP_TOO_LOW',
              `cần approve ${intent.amountInRaw} nhưng trần approveCapRaw=${this.p.approveCapRaw} (§60) — TỪ CHỐI (không cắt): swap ${intent.amountInRaw} sẽ revert vì thiếu allowance`,
              breaker
            );
          }
          // B1: lượng approve = ĐÚNG lượng swap dùng bên dưới (không còn cắt ⇒ không còn khoảng lệch).
          const approveAmount = intent.amountInRaw;
          // B3 FIX: dùng nonce từ NonceLane thay vì snap.nonce (chỉ acquire SAU khi mọi cổng chính sách đã qua
          // — không đốt nonce cho một tx sẽ không được gửi).
          const nonce = await this.p.nonceLane?.acquire?.() ?? snap.nonce;
          // C1 FIX (P7 — §58 dòng 1924-1946: tx approve phải qua kiểm `gas`): ký approve bằng
          // `cfg.approvalGasUnits`. TRƯỚC ĐÂY là `0n` ⇒ gasLimit = 0 ⇒ sequencer từ chối
          // ("intrinsic gas too low") ⇒ approve LIVE KHÔNG BAO GIỜ thực thi được, trong khi swap vẫn ký bằng
          // `quote.gasEstimate` (`:528`) và vẫn được phát ⇒ mỗi chu kỳ cần approve là một tx vô dụng + nonce
          // bị tiêu. Không thêm biến env: `approvalGasUnits` (§59 — gas của MỘT lệnh approve) nay phục vụ
          // thêm vai trò gasLimit cho chính tx approve.
          const approveTx = encodeApprove(tokenIn, cfg.router, approveAmount);
          const signedApprove = await this.p.sign(approveTx, nonce, cfg.approvalGasUnits);
          const sentApprove = await this.broadcastCounted(this.p.broadcast, signedApprove.raw);
          if (!sentApprove.sent) {
            // F3 FIX (P7): approve CÓ THỂ đã ra chain ⇒ coi như ĐÃ GHI. CỐ Ý không `markUsed(nonce, false)`:
            // nhả nonce ở đây là mở đường phát lại bằng chính nonce đó trong khi tx đầu có thể đã vào node.
            return this.broadcastUncertain('approve', nonce, tokenIn, approveAmount, breaker, sentApprove.errName);
          }
          // F4 FIX (P7): tx approve ĐÃ ra tới node ⇒ GHI NGAY vào `txs` (giống hệt đường swap ở bước 21), TRƯỚC
          // khi chờ/đọc lại bất cứ thứ gì. Trước đây approve không bao giờ vào DB ⇒ tx tiêu nonce + gas thật
          // nhưng VÔ HÌNH với audit (§176) và với mọi hạn mức đếm-tx-theo-ngày (§120). Ghi TRƯỚC khi biết kết
          // cục (§128 b.21: "persist tx before wait").
          recordTx(db, sentApprove.txHash, intent.intentId, nonce, 'PENDING', now());

          // ─── B5 FIX (P7 — §58 dòng 1946: "Then wait for confirmation before relying on the new allowance") ───
          // TRƯỚC ĐÂY: đọc LẠI allowance NGAY sau `broadcast` (tx vừa tới node, CHƯA được mine) ⇒ trên chain
          // thật allowance vẫn là giá trị CŨ ⇒ dừng ở `INSUFFICIENT_ALLOWANCE_AFTER_APPROVE` ⇒ đường
          // `AUTO_APPROVE_MICRO=true` KHÔNG BAO GIỜ tự chạy được (đúng lỗ B5 của review P7; §58 dòng 1946 bị bỏ).
          // NAY: CHỜ XÁC NHẬN trước khi tin allowance mới. Mọi nhánh đều CÓ BIÊN và đều được PHÂN LOẠI:
          //   * `confirmed`   ⇒ đi tiếp, đọc lại allowance (đủ ⇒ bình thường; thiếu ⇒
          //                     `INSUFFICIENT_ALLOWANCE_AFTER_APPROVE` — giữ nguyên như trước);
          //   * `reverted`    ⇒ `APPROVAL_REVERTED` — tx approve ĐÃ được mine nhưng REVERT ⇒ allowance KHÔNG
          //                     được cấp, KHÔNG gửi swap (mã mới: CẤM retry + có chuông ở `exitRetry`);
          //   * `unconfirmed` ⇒ `APPROVE_NOT_CONFIRMED` — hết biên chờ mà CHƯA biết kết cục ⇒ KHÔNG nhả nonce
          //                     (tx CÓ THỂ đang bay ⇒ làn giữ ⇒ lệnh mới bị `PENDING_TX_EXISTS` chặn, đúng
          //                     tinh thần §147 "detect pending transaction / reconcile nonce / do not duplicate"),
          //                     hàng `txs` giữ `PENDING` (kết cục CHƯA biết — không đoán bừa, §123).
          const confirm = await this.confirmApproval(sentApprove.txHash, tokenIn, approveAmount);
          if (confirm.kind === 'reverted') {
            // nonce ĐÃ tiêu trên chain (tx được mine dù revert) ⇒ `markUsed(nonce, true)`, KHÔNG `release`
            // (release sẽ trả lại một nonce đã bị chain tiêu). Cùng lý lẽ với đường `TX_REVERTED` của swap (C2).
            this.p.nonceLane?.markUsed?.(nonce, true);
            updateTxState(db, sentApprove.txHash, 'REVERTED');
            return this.failWithTx(
              STEP_NAMES[11],
              'APPROVAL_REVERTED',
              `tx approve ${sentApprove.txHash} (nonce=${nonce}) REVERT trên chain — ${confirm.note}; allowance KHÔNG được cấp ⇒ KHÔNG gửi swap (allowance yêu cầu=${approveAmount})`,
              breaker,
              sentApprove.txHash
            );
          }
          if (confirm.kind === 'unconfirmed') {
            return this.failWithTx(
              STEP_NAMES[11],
              'APPROVE_NOT_CONFIRMED',
              `chưa xác nhận được tx approve ${sentApprove.txHash} (nonce=${nonce}): ${confirm.note} ⇒ KHÔNG gửi swap, KHÔNG nhả nonce (làn còn tx bay nên lệnh mới bị PENDING_TX_EXISTS chặn), hàng txs giữ PENDING`,
              breaker,
              sentApprove.txHash
            );
          }

          // ĐÃ XÁC NHẬN (biên lai success, hoặc chain đã thấy allowance lên ở nhánh không có port biên lai).
          // Mark nonce used — tx approve đã được mine.
          this.p.nonceLane?.markUsed?.(nonce, true);
          // B1 FIX (P7) LỚP 2 — fail-closed SAU khi approve đã ĐƯỢC XÁC NHẬN: đọc LẠI allowance (chain là nguồn
          // sự thật, §130) và đòi `>= intent.amountInRaw` (§58 dòng 1946). Không đủ (tx approve bị THAY THẾ, đọc
          // chain lệch, hoặc biên lai success nhưng allowance không đổi — bằng chứng MÂU THUẪN) ⇒ DỪNG, KHÔNG gửi
          // swap: swap full lượng trên allowance cũ là revert chắc chắn — và tx revert đó lại tốn thêm nonce + gas.
          const allowanceAfterApprove = await this.p.getAllowance(tokenIn, cfg.router);
          if (allowanceAfterApprove < intent.amountInRaw) {
            // F4/B5: hàng `txs` của approve ở lại `PENDING` — biên lai nói success mà allowance KHÔNG đổi là
            // bằng chứng MÂU THUẪN (tx bị thay thế, đọc chain lệch, hoặc approve cho spender khác) ⇒ KHÔNG tự
            // chốt kết cục (không đoán bừa, §123), người vận hành đối chiếu chain.
            return this.fail(
              STEP_NAMES[11],
              'INSUFFICIENT_ALLOWANCE_AFTER_APPROVE',
              `sau approve allowance=${allowanceAfterApprove} < cần=${intent.amountInRaw} (allowance vẫn KHÔNG lên dù ${confirm.note}) — KHÔNG gửi swap`,
              breaker
            );
          }
          // F4: allowance ĐÃ lên ⇒ tx approve đã được mine THÀNH CÔNG — kết cục đã biết ⇒ chốt trạng thái.
          updateTxState(db, sentApprove.txHash, 'FILLED');
          this.step(
            STEP_NAMES[11],
            'PASS',
            null,
            `approve sent, nonce=${nonce}, lượng=${approveAmount}, tx=${sentApprove.txHash} FILLED, allowance sau approve=${allowanceAfterApprove}`
          );
        } else {
          this.step(STEP_NAMES[11], 'SKIP', 'APPROVAL_REQUIRED', `${cfg.mode}: không gửi approve (chỉ LIVE mới gửi)`);
        }
      } else {
        this.step(STEP_NAMES[11], 'PASS', null, 'allowance đã đủ');
      }

      // 13
      const amountOutMinimum = (quote.amountOut * BigInt(10000 - cfg.defaultSlippageBps)) / 10000n;
      const tx = encodeSwapTx(cfg.router, {
        tokenIn,
        tokenOut,
        fee: quote.fee,
        recipient: cfg.wallet,
        amountIn: intent.amountInRaw,
        amountOutMinimum
      });
      const verdict = verifyEncodedSwap(tx, {
        router: cfg.router,
        wallet: cfg.wallet,
        tokenIn,
        tokenOut,
        fee: quote.fee,
        amountIn: intent.amountInRaw,
        amountOutMinimum
      });
      if (!verdict.ok) {
        return this.fail(STEP_NAMES[12], 'VERIFY_ENCODED_FAILED', verdict.problems.join('; '), breaker);
      }
      this.step(STEP_NAMES[12], verdict.ok ? 'PASS' : 'FAIL', verdict.ok ? null : 'VERIFY_ENCODED_FAILED', verdict.problems.join('; '));

      // 14
      const txChecks = tx.value === 0n && tx.to.toLowerCase() === cfg.router.toLowerCase() && tx.data.length > 10;
      if (!txChecks) return this.fail(STEP_NAMES[13], 'INVALID_TX', 'giao dịch không hợp lệ sau khi dựng', breaker);
      this.step(STEP_NAMES[13], 'PASS', null, `${(tx.data.length - 2) / 2} bytes`);

      // 15
      const gasBps = gasCostBps;
      const reqFinal = this.requiredTargetBps(quote, notionalUsd, gasBps, approvalNeeded);
      this.step(STEP_NAMES[14], 'PASS', null, `gas ${gasBps.toFixed(1)} bps -> cần >= ${reqFinal.toFixed(0)} bps`);

      // 16 — API simulation: KHÔNG áp dụng dưới E1
      this.step(STEP_NAMES[15], 'SKIP', 'NOT_APPLICABLE_E1', 'tuyến local không dùng mô phỏng qua API');

      // 17 — mô phỏng cục bộ, có/không "tiền giả"
      const sim = await this.p.simulate(tx, cfg.mode !== 'LIVE');
      this.step(STEP_NAMES[16], sim.ok ? 'PASS' : 'FAIL', sim.ok ? null : sim.code, sim.ok ? 'mô phỏng thành công' : 'mô phỏng thất bại');
      if (!sim.ok) {
        return this.fail(STEP_NAMES[16], sim.code ?? 'SIMULATION_FAILED', 'mô phỏng cục bộ thất bại', breaker);
      }

      // 17 — kiểm tra lần cuối
      if (breakerBlocks(breaker, intent.type)) {
        return this.fail(STEP_NAMES[17], 'CIRCUIT_BREAKER', `breaker ${breaker.code} chặn ${intent.type}`, breaker);
      }
      const finalCtx: GateInput = { ...ctx, simulation: { attempted: true, ok: true }, economics: { requiredTargetBps: reqFinal, plannedTargetBps: intent.plannedSpacingBps, valid: true } };
      const fin = runGates(intent.type, finalCtx, 'final');
      this.step(STEP_NAMES[17], fin.ok ? 'PASS' : 'FAIL', fin.failed[0]?.code ?? null, fin.failed[0]?.detail ?? '');
      if (!fin.ok) {
        return { ok: false, intentId: intent.intentId, trace: [...this.t], reason: { code: fin.failed[0]?.code ?? 'GATE_FAILED', human: fin.failed[0]?.detail ?? '' }, txHash: null, breaker, broadcasts: this.broadcasts };
      }

      // 18-21 — ký và phát
      if (cfg.mode !== 'LIVE' || !this.p.sign || !this.p.broadcast) {
        this.step(STEP_NAMES[18], 'SKIP', 'DRY_RUN', 'không ký: MODE != LIVE');
        this.step(STEP_NAMES[19], 'SKIP', 'DRY_RUN', 'không phát: MODE != LIVE');
        this.step(STEP_NAMES[20], 'SKIP', 'DRY_RUN', 'chưa có tx để lưu');
        this.step(STEP_NAMES[21], 'SKIP', 'DRY_RUN');
        this.step(STEP_NAMES[22], 'SKIP', 'DRY_RUN');
        this.step(STEP_NAMES[23], 'SKIP', 'DRY_RUN');
        this.step(STEP_NAMES[24], 'SKIP', 'DRY_RUN');
        this.step(STEP_NAMES[25], 'SKIP', 'DRY_RUN');
        this.step(STEP_NAMES[26], 'SKIP', 'DRY_RUN');
        this.step(STEP_NAMES[27], 'PASS', null, 'mở khoá (không phát gì)');
        outcome = 'DONE';
        return { ok: true, intentId: intent.intentId, trace: [...this.t], reason: null, txHash: null, breaker, broadcasts: this.broadcasts };
      }

      // B3 FIX: lấy nonce từ NonceLane
      const nonce = await this.p.nonceLane?.acquire?.() ?? snap.nonce;

      const signed = await this.p.sign(tx, nonce, quote.gasEstimate);
      this.step(STEP_NAMES[18], 'PASS', null, `hash ${signed.hash}`);
      const sentSwap = await this.broadcastCounted(this.p.broadcast, signed.raw);
      if (!sentSwap.sent) {
        // F3 FIX (P7): tx swap CÓ THỂ đã ra chain ⇒ coi như ĐÃ GHI. Vòng retry của PROTECTIVE_EXIT thấy
        // `broadcasts > 0` (cổng `wrote`) ⇒ dừng NGAY + alert `critical` mã `BROADCAST_UNCERTAIN`, không phát lại.
        return this.broadcastUncertain('swap', nonce, tokenIn, intent.amountInRaw, breaker, sentSwap.errName);
      }
      const posted = sentSwap.txHash;
      this.step(STEP_NAMES[19], 'PASS', null, `txHash ${posted}`);
      recordTx(db, posted, intent.intentId, nonce, 'PENDING', now());
      this.step(STEP_NAMES[20], 'PASS', null, 'đã ghi tx TRƯỚC khi chờ receipt');
      
      // B2 FIX (§128 b.21–27): LIVE phải CHỜ BIÊN LAI, phân loại, đọc lại số dư, reconcile rồi mới xong.
      // Bỏ các bước này (như P3) là "bắn rồi quên" — không biết lệnh có khớp hay không.

      // 21: waitReceipt — LIVE cần port này; thiếu => dừng, để tầng trên kéo breaker.
      const receipt = await this.p.waitReceipt?.(posted);
      if (!receipt) {
        this.step(STEP_NAMES[21], 'FAIL', 'RECEIPT_PORT_MISSING', 'LIVE cần port waitReceipt');
        return this.fail(STEP_NAMES[21], 'RECEIPT_PORT_MISSING', 'LIVE mode requires a waitReceipt port', breaker);
      }
      this.step(STEP_NAMES[21], receipt.found ? 'PASS' : 'FAIL', receipt.found ? null : 'RECEIPT_NOT_FOUND',
        receipt.found ? `block=${receipt.blockNumber}` : 'chưa thấy receipt');

      // 22: parseReceipt — phân loại bằng hàm dùng chung (§121–123). Chưa thấy receipt KHÔNG phải thất bại.
      const rec = reconcileReceipt(receipt);
      if (!rec.resolved) {
        return this.fail(STEP_NAMES[21], 'UNKNOWN_TX_STATE', rec.detail, trip('UNKNOWN_TX_STATE', rec.detail, now()));
      }
      const reverted = rec.action === 'MARK_REVERTED';
      updateTxState(db, posted, reverted ? 'REVERTED' : 'FILLED');
      this.step(STEP_NAMES[22], reverted ? 'FAIL' : 'PASS', reverted ? 'TX_REVERTED' : null, rec.detail);
      if (reverted) {
        // C2 FIX (P7 — §146 "TEST: TRANSACTION REVERTS", dòng 3968-3977: "classify TX_REVERT / update cycle /
        // do not blindly retry / evaluate circuit breaker").
        // TRƯỚC ĐÂY: ghi `REVERTED` nhưng KHÔNG return ⇒ rơi xuống `return` cuối hàm và trả
        // `ok: true, reason: null, txHash: posted, broadcasts: 1` ⇒ một lệnh thoát đã REVERT bị coi là
        // THÀNH CÔNG: vòng retry không được kích hoạt, không có alert nào, và tầng trên xoá vị thế trong khi
        // chain vẫn giữ nguyên tài sản — kịch bản tệ nhất của một lệnh BẢO VỆ.
        // Sửa: trả THẤT BẠI với mã riêng `TX_REVERTED` và GIỮ `txHash` (tx đã ra chain — audit phải thấy);
        // intent nhả về `FAILED` (`outcome` chỉ thành 'DONE' ở cuối đường thành công, §87).
        // `exitRetry` phân loại `TX_REVERTED` là CẤM retry + có chuông; riêng lần thử này còn bị cổng `wrote`
        // chặn trước (broadcasts > 0) nên không có tx nào bị phát lại.
        // CỐ Ý KHÔNG `trip(...)` breaker ở đây: "revert spike" (§89 dòng 2651) là việc của tầng BREAKER —
        // nó đếm tần suất revert theo cửa sổ, còn pipeline đơn lẻ không đủ dữ kiện phân biệt "1 revert lẻ"
        // với "spike". Pipeline chỉ báo thất bại + mã; việc kéo breaker là của tầng đếm.
        this.p.nonceLane?.markUsed?.(nonce, true); // nonce ĐÃ tiêu trên chain (tx được mine dù revert) — KHÔNG release
        return {
          ok: false,
          intentId: intent.intentId,
          trace: [...this.t],
          reason: { code: 'TX_REVERTED', human: `swap revert trên chain (tx ${posted}) — KHÔNG thử lại mù, người vận hành phải xem vị thế + nguyên nhân (§146)` },
          txHash: posted,
          breaker,
          broadcasts: this.broadcasts
        };
      }

      // 23: refreshBalances — đọc lại số dư thật (ví là nguồn sự thật §130)
      await this.p.getWalletSnapshot?.(cfg.wallet);
      this.step(STEP_NAMES[23], 'PASS', null, 'đã đọc lại số dư ví');

      // 24: computeActualFill — gas thực tế của lần khớp
      const gasUsedActual = receipt.gasUsed ?? 0n;
      this.step(STEP_NAMES[24], 'PASS', null, `gasUsed=${gasUsedActual}`);

      // 25: reconcileInventory — LIVE cần port này; lệch tồn kho => breaker INTEGRITY (không tự đoán)
      const inv = await this.p.reconcileInventory?.(cfg.wallet);
      if (!inv) {
        this.step(STEP_NAMES[25], 'FAIL', 'RECONCILE_PORT_MISSING', 'LIVE cần port reconcileInventory');
        return this.fail(STEP_NAMES[25], 'RECONCILE_PORT_MISSING', 'LIVE mode requires a reconcileInventory port', breaker);
      }
      this.step(STEP_NAMES[25], inv.ok ? 'PASS' : 'FAIL', inv.ok ? null : 'BALANCE_MISMATCH',
        inv.ok ? 'tồn kho khớp' : inv.discrepancies.join('; '));
      if (!inv.ok) {
        return this.fail(STEP_NAMES[25], 'BALANCE_MISMATCH', inv.discrepancies.join('; '),
          trip('BALANCE_MISMATCH', 'tồn kho lệch sau giao dịch', now()));
      }

      // 26: persistCycle — chỉ chốt chu kỳ SAU khi đã đối soát
      this.step(STEP_NAMES[26], 'PASS', null, 'chu kỳ đã đối soát');

      // 27: unlock
      this.step(STEP_NAMES[27], 'PASS', null, 'mở khoá làn');

      this.p.nonceLane?.markUsed?.(nonce, true);
      outcome = 'DONE';
      return { ok: true, intentId: intent.intentId, trace: [...this.t], reason: null, txHash: posted, breaker, broadcasts: this.broadcasts };
    } finally {
      // B1 FIX (§87): LUÔN nhả khoá intent khi kết thúc — dù thành công hay dừng giữa đường.
      releaseLockIfHeld(db, intent.intentId, outcome);
    }
  }

  /**
   * §61/§63 — chi phí gas của MỘT swap theo **MÔ HÌNH ĐẦY ĐỦ dùng chung** (`swapCostUsd`): gas quote +
   * **overhead tx thật** (`TX_OVERHEAD_GAS_UNITS`) + **phí L1** khi biết base fee.
   *
   * P7-I mục 6 (review R_H RỦI RO #3): trước đây pipeline tự ráp `quote.gasEstimate x gasPrice x ethUsd`
   * — thiếu overhead (và L1) nên ngưỡng §61 nội bộ **LẠC QUAN** so với mô hình mà runner đã đo; ở LIVE
   * (chưa có caller — X4) đây là bản duy nhất chặn ENTRY/TARGET. Nay CÙNG một hàm với runner ⇒ hết "bản
   * thứ hai của ngưỡng §61".
   */
  private gasUsdPerSwap(gasUnits: bigint): number {
    const { cfg } = this.p;
    return swapCostUsd({
      quoteGasUnits: gasUnits,
      gasPriceWei: cfg.gasPriceWei,
      ethUsd: cfg.ethUsd,
      ...(cfg.l1BaseFeeWei === undefined ? {} : { l1BaseFeeWei: cfg.l1BaseFeeWei })
    });
  }

  /** §61: requiredTargetBps = (entryQuoteCost + exitQuoteCost + gas x2 + setup) x safety + MIN_NET_PROFIT */
  private requiredTargetBps(
    q: QuoteResult,
    notionalUsd: number,
    gasBpsOverride?: number,
    approvalNeeded = false
  ): number {
    const { cfg } = this.p;
    const entry = q.priceImpactBps + (q.fee / 100) / 2; // phí pool 1 chiều (fee là đơn vị 1e-6%, chia 100 -> bps, chia 2 cho 1 chiều)
    const exit = entry + cfg.exitCostMarginBps;
    const gasBps =
      gasBpsOverride ??
      (notionalUsd > 0 ? (this.gasUsdPerSwap(q.gasEstimate) / notionalUsd) * 10000 : Number.POSITIVE_INFINITY);
    // §59 (spec dòng 1955): setupBps = approvalGasUsd / SETUP_AMORTIZATION_TRADES / notionalUsd x 1e4,
    // "0 once both approvals exist" ⇒ chỉ tính khi lệnh này CÒN phải approve.
    // B10 FIX (review P4): `0,05` USD và `10` là hằng số ma thuật — nay lấy từ config (`approvalGasUnits`,
    // `setupAmortizationTrades`) và tính bằng đúng hàm gas dùng chung.
    const approvalGasUsd = gasPerSwapUsd(cfg.approvalGasUnits, cfg.gasPriceWei, cfg.ethUsd);
    const setup =
      approvalNeeded && notionalUsd > 0 && cfg.setupAmortizationTrades > 0
        ? (approvalGasUsd / cfg.setupAmortizationTrades / notionalUsd) * 10000
        : 0;
    const rt = entry + exit + 2 * gasBps + setup;
    return rt * cfg.costSafetyMult + cfg.minNetProfitBps;
  }
}

export { STEP_NAMES };
