/**
 * R1 (P7) — dây nối runtime: `Config` (§169, từ `src/config/load.ts`) -> `PipelineConfig` (§128).
 *
 * Vì sao tồn tại: các trường chính sách mới (`approvalGasUnits`, `setupAmortizationTrades`,
 * `exitReadinessWethMult`, `autoApproveMicro`, `maxApprovalCostBps`, `approveConfirm`) đã nằm trong
 * `Config` từ P7 nhưng **chưa có nơi nào tiêu thụ** — pipeline đọc `PipelineConfig` do tầng gọi dựng,
 * và trước file này chưa có tầng gọi nào. Đây là bản map DUY NHẤT, THUẦN (không I/O, không đọc env,
 * không đọc đồng hồ) nên test được toàn bộ nhánh.
 *
 * Nguyên tắc:
 *  - **Điền ĐỦ mọi trường** của `PipelineConfig` — không trường nào bị bỏ trống/ngầm định.
 *  - **Thiếu/không hợp lệ ⇒ NÉM `PipelineConfigError`** (kèm danh sách vấn đề đọc được) — KHÔNG tự
 *    điền mặc định ngầm (§170: reject at startup; bài học B10: hằng số ma thuật không lấy từ config).
 *  - `approveConfirm` lấy từ **CÙNG bộ config §169** của vòng retry lệnh thoát (`cfg.exitRetry` +
 *    `retryPolicyFromConfig`) — đúng yêu cầu "việc P7 wiring" ở `build/p7/notes_E.md` §5.2; KHÔNG
 *    thêm biến env mới, KHÔNG hardcode lại bộ số mặc định của pipeline.
 *
 * Phân chia nguồn giá trị (nói rõ để không ai đoán):
 *  - từ `Config` (typed): mode, các trường chính sách kinh tế/approve/exitRetry/risk/tier;
 *  - từ `runtime` (tham số thứ 2): giá trị CHỈ có ở runtime — địa chỉ allowlist (router/token),
 *    giá ETH, gas price, tier ĐÃ SUY theo vốn (Part J.2), và các trần §169 mà `Config` KHÔNG expose
 *    (`maxQuoteAgeMs`, trần impact/lệch feed, slippage, drawdown) — người gọi phải truyền TƯỜNG MINH;
 *    thiếu/không hợp lệ ⇒ ném, không có mặc định ngầm nào ở đây.
 */
import type { Config } from '../config/load.js';
import type { PipelineConfig } from '../engine/pipeline.js';
import { retryPolicyFromConfig } from '../executor/exitRetry.js';
import { TIER_ORDER, type Tier } from '../tiers/tier.js';
import type { Address } from '../chain/types.js';

/** Lỗi dựng `PipelineConfig`: gom TẤT CẢ vấn đề rồi mới ném (cùng kiểu `ConfigError`). */
export class PipelineConfigError extends Error {
  readonly problems: readonly string[];
  constructor(problems: readonly string[]) {
    super(`PipelineConfig không hợp lệ (${problems.length} vấn đề):\n  - ` + problems.join('\n  - '));
    this.name = 'PipelineConfigError';
    this.problems = problems;
  }
}

/**
 * Các giá trị KHÔNG có trong `Config` (chain/allowlist/runtime + trần §169 chưa được `load.ts` map).
 * Mọi trường BẮT BUỘC — hàm thuần không đọc env/chain hộ người gọi.
 */
export interface PipelineRuntimeInputs {
  /** Đích approve/broadcast — allowlist `routersV3.swapRouter02` (E2/E3). */
  readonly router: Address;
  readonly tokens: { readonly usdt0: Address; readonly weth: Address };
  /** Giá ETH/USD từ feed (§114). */
  readonly ethUsd: number;
  /** Gas price L2 hiện hành (wei) — đọc từ chain ở tầng gọi. */
  readonly gasPriceWei: bigint;
  /** Tier ĐÃ SUY từ vốn triển khai (Part J.2 — `resolveTier`). */
  readonly tier: Tier;
  /** §169 MAX_QUOTE_AGE_MS. */
  readonly maxQuoteAgeMs: number;
  /** §169 MAX_PRICE_IMPACT_BPS (trần cơ sở; PROTECTIVE nới theo hệ số ở dưới). */
  readonly maxPriceImpactBps: number;
  /** §169 MAX_FEED_QUOTE_DEVIATION_BPS (trần cơ sở). */
  readonly maxFeedQuoteDeviationBps: number;
  /** §169 DEFAULT_SLIPPAGE_BPS. */
  readonly defaultSlippageBps: number;
  /** §169 MAX_SLIPPAGE_BPS. */
  readonly maxSlippageBps: number;
  /** §169 DRAWDOWN_SOFT_BPS (vào `RiskLimits` — không có trong `Config.risk`). */
  readonly drawdownSoftBps: number;
  /** §169 DRAWDOWN_HARD_BPS. */
  readonly drawdownHardBps: number;
  /** §169 DRAWDOWN_EMERGENCY_BPS. */
  readonly drawdownEmergencyBps: number;
  /**
   * P7-I mục 6 — L1 base fee (wei) đọc từ ArbGasInfo, TUỲ CHỌN. Có mặt ⇒ ngưỡng §61 nội bộ pipeline đếm
   * ĐỦ phí L1 (`swapCostUsd`); thiếu ⇒ cận dưới (như `chain/gas.ts`). KHÔNG bắt buộc để không phá caller
   * hiện hữu (LIVE wiring X4 chưa truyền), nhưng tầng gọi NÊN truyền như `paperRunner` làm.
   */
  readonly l1BaseFeeWei?: bigint;
}

const ADDRESS_RE = /^0x[0-9a-fA-F]{40}$/;
const MODES: readonly Config['mode'][] = ['DRY_RUN', 'PAPER', 'LIVE'];

function requireAddress(problems: string[], field: string, value: string): void {
  if (!ADDRESS_RE.test(value)) problems.push(`[${field}] phải là địa chỉ 0x + 40 hex, nhận "${value}"`);
}

function requireFinite(problems: string[], field: string, value: number, min: number, max?: number): void {
  if (!Number.isFinite(value)) {
    problems.push(`[${field}] phải là số hữu hạn, nhận ${String(value)}`);
    return;
  }
  if (value < min) problems.push(`[${field}] phải >= ${min}, nhận ${value}`);
  if (max !== undefined && value > max) problems.push(`[${field}] phải <= ${max}, nhận ${value}`);
}

/** Số hữu hạn và **> 0** — dùng cho các ngưỡng mà 0 là vô nghĩa (giá, vốn, trần chi phí). */
function requirePositive(problems: string[], field: string, value: number): void {
  if (!Number.isFinite(value) || value <= 0) {
    problems.push(`[${field}] phải là số hữu hạn > 0, nhận ${String(value)}`);
  }
}

function requireInt(problems: string[], field: string, value: number, min: number, max?: number): void {
  if (!Number.isInteger(value)) problems.push(`[${field}] phải là số nguyên, nhận ${String(value)}`);
  else if (value < min) problems.push(`[${field}] phải >= ${min}, nhận ${value}`);
  else if (max !== undefined && value > max) problems.push(`[${field}] phải <= ${max}, nhận ${value}`);
}

/**
 * Map `Config` -> `PipelineConfig`. THUẦN: cùng (cfg, runtime) ⇒ cùng kết quả; ném nếu bất kỳ
 * trường BẮT BUỘC nào thiếu/không hợp lệ (không có nhánh điền mặc định ngầm).
 */
export function pipelineConfigFromConfig(cfg: Config, runtime: PipelineRuntimeInputs): PipelineConfig {
  const p: string[] = [];

  // --- mode / ví / đích ---
  if (!MODES.includes(cfg.mode)) p.push(`[mode] phải là DRY_RUN | PAPER | LIVE, nhận "${cfg.mode}"`);
  // F12(a): `load.ts` cho phép `WALLET_ADDRESS=''` (hợp lệ cho DRY_RUN) nhưng pipeline CẦN địa chỉ ví để
  // đọc tồn kho/số dư ⇒ thông báo lỗi phải nói RÕ lý do thay vì chỉ "sai định dạng".
  if (cfg.walletAddress === '') {
    p.push(`[walletAddress] rỗng: MODE=${cfg.mode} cần WALLET_ADDRESS để đọc ví (pipeline từ chối chuỗi không phải 0x+40 hex)`);
  } else {
    requireAddress(p, 'walletAddress', cfg.walletAddress);
  }
  requireAddress(p, 'router', runtime.router);
  requireAddress(p, 'tokens.usdt0', runtime.tokens.usdt0);
  requireAddress(p, 'tokens.weth', runtime.tokens.weth);
  if (runtime.tokens.usdt0.toLowerCase() === runtime.tokens.weth.toLowerCase()) {
    p.push('[tokens] usdt0 và weth không được trùng địa chỉ');
  }

  // --- giá/gas runtime ---
  requirePositive(p, 'ethUsd', runtime.ethUsd);
  if (runtime.gasPriceWei <= 0n) p.push(`[gasPriceWei] phải > 0, nhận ${runtime.gasPriceWei.toString()}`);
  if (!TIER_ORDER.includes(runtime.tier)) p.push(`[tier] không thuộc T0..T4, nhận "${String(runtime.tier)}"`);

  // --- trần/ngưỡng §169 (không có trong Config) ---
  // BIÊN TRÊN lấy ĐÚNG trần của `schema.ts` (§169): mapper là API công khai, thiếu trần nghĩa là caller
  // đặt được giá trị nới cổng mà `.env` không bao giờ cho phép (review P7 mục F8 — `maxPriceImpactBps: 1e9`).
  // P7-I mục 1: `maxQuoteAgeMs` nay có CẢ sàn (100) lẫn TRẦN (60_000) ĐỒNG BỘ với schema — thiếu trần thì
  // caller đặt `999999999999` là tắt cổng `STALE_QUOTE` trong im lặng (review R_H RỦI RO #1; NIT: sàn cũ `1`
  // yếu hơn sàn schema `100`).
  requireInt(p, 'maxQuoteAgeMs', runtime.maxQuoteAgeMs, 100, 60_000);
  requireFinite(p, 'maxPriceImpactBps', runtime.maxPriceImpactBps, 0, 9_999);
  requireFinite(p, 'maxFeedQuoteDeviationBps', runtime.maxFeedQuoteDeviationBps, 0, 9_999);
  requireFinite(p, 'defaultSlippageBps', runtime.defaultSlippageBps, 0, 9_999);
  requireFinite(p, 'maxSlippageBps', runtime.maxSlippageBps, runtime.defaultSlippageBps, 9_999);
  requireFinite(p, 'drawdownSoftBps', runtime.drawdownSoftBps, 1, 10_000);
  requireFinite(p, 'drawdownHardBps', runtime.drawdownHardBps, runtime.drawdownSoftBps, 10_000);
  requireFinite(p, 'drawdownEmergencyBps', runtime.drawdownEmergencyBps, runtime.drawdownHardBps, 10_000);
  if (runtime.l1BaseFeeWei !== undefined && runtime.l1BaseFeeWei < 0n) {
    p.push(`[l1BaseFeeWei] phải >= 0 (wei), nhận ${runtime.l1BaseFeeWei.toString()}`);
  }

  // --- economics (§59/§61/§62/Part D) ---
  const econ = cfg.economics;
  requireFinite(p, 'economics.minNetProfitBps', econ.minNetProfitBps, 0);
  requireFinite(p, 'economics.costSafetyMult', econ.costSafetyMult, 1);
  requireFinite(p, 'economics.exitCostMarginBps', econ.exitCostMarginBps, 0);
  requirePositive(p, 'economics.minOrderUsd', econ.minOrderUsd);
  requirePositive(p, 'economics.minViableCapitalUsd', econ.minViableCapitalUsd);
  requirePositive(p, 'economics.maxGasBpsOfNotional', econ.maxGasBpsOfNotional);
  requireFinite(p, 'economics.protectivePriceImpactMult', econ.protectivePriceImpactMult, 1);
  requireFinite(p, 'economics.protectiveFeedDeviationMult', econ.protectiveFeedDeviationMult, 1);
  // §59 (B10/C1): gas của MỘT lệnh approve — pipeline còn dùng làm gasLimit của tx approve, nên < 21 000
  // (intrinsic gas) là tx approve KHÔNG THỂ hợp lệ; trần 500 000 là ĐÚNG trần `schema.ts` §169
  // (`APPROVAL_GAS_UNITS`), để mapper không cho qua giá trị mà `.env` không bao giờ tạo ra được.
  //
  // P7-G (mục 5 — review F4): kiểm bằng `requireInt` TRƯỚC khi đổi kiểu. Bản trước so sánh
  // `number < 21_000n` (mọi so sánh với NaN đều `false`) rồi gọi `BigInt(...)` ⇒ `21000.5`/`NaN`/`Infinity`
  // LỌT rồi NÉM `RangeError` — trái hợp đồng của chính file này ("thiếu/không hợp lệ ⇒ NÉM
  // `PipelineConfigError`"). Nay cả ba đều ra `PipelineConfigError` kèm tên trường.
  requireInt(p, 'economics.approvalGasUnits', econ.approvalGasUnits, 21_000, 500_000);
  requireInt(p, 'economics.setupAmortizationTrades', econ.setupAmortizationTrades, 1);
  // Part D (dòng 5110-5111): biên Exit-Readiness WETH >= 1,1x lượng WETH ra; < 1 là tự vô hiệu.
  requireFinite(p, 'economics.exitReadinessWethMult', econ.exitReadinessWethMult, 1);

  // --- approvals (§59/§60) ---
  if (typeof cfg.approvals.autoApproveMicro !== 'boolean') {
    p.push(`[approvals.autoApproveMicro] phải là boolean, nhận ${String(cfg.approvals.autoApproveMicro)}`);
  }
  requirePositive(p, 'approvals.maxApprovalCostBps', cfg.approvals.maxApprovalCostBps);

  // --- exitRetry (§49 + Part D dòng 5128) — nguồn của approveConfirm ---
  const er = cfg.exitRetry;
  // MAX_REQUOTES_PER_INTENT có TRẦN (10) khớp schema — số lần thử = giá trị này + 1 (P7-I mục 2, review F6).
  requireInt(p, 'exitRetry.maxRequotesPerIntent', er.maxRequotesPerIntent, 0, 10);
  requireInt(p, 'exitRetry.backoffMs', er.backoffMs, 50);
  requireInt(p, 'exitRetry.backoffMaxMs', er.backoffMaxMs, er.backoffMs);
  requireFinite(p, 'exitRetry.jitterPct', er.jitterPct, 0, 100);

  // --- risk (mức phẳng + overrides T1/T2, Part J.2b) ---
  requirePositive(p, 'risk.dailyLossLimitBps', cfg.risk.dailyLossLimitBps);
  requireInt(p, 'risk.maxConsecutiveLosses', cfg.risk.maxConsecutiveLosses, 1);
  requireInt(p, 'risk.cooldownHours', cfg.risk.cooldownHours, 0);
  for (const t of ['T1', 'T2'] as const) {
    const o = cfg.risk.overrides[t];
    if (o === undefined) {
      p.push(`[risk.overrides.${t}] thiếu (Config §169 phải có đủ T1/T2)`);
      continue;
    }
    requirePositive(p, `risk.overrides.${t}.dailyLossLimitBps`, o.dailyLossLimitBps);
    requireInt(p, `risk.overrides.${t}.maxConsecutiveLosses`, o.maxConsecutiveLosses, 1);
    requireInt(p, `risk.overrides.${t}.cooldownHours`, o.cooldownHours, 0);
  }

  if (p.length > 0) throw new PipelineConfigError(p);

  return {
    mode: cfg.mode,
    wallet: cfg.walletAddress as Address,
    router: runtime.router,
    maxQuoteAgeMs: runtime.maxQuoteAgeMs,
    maxPriceImpactBps: runtime.maxPriceImpactBps,
    maxFeedDeviationBps: runtime.maxFeedQuoteDeviationBps,
    protectivePriceImpactMult: econ.protectivePriceImpactMult,
    protectiveFeedDeviationMult: econ.protectiveFeedDeviationMult,
    maxGasBpsOfNotional: econ.maxGasBpsOfNotional,
    minNetProfitBps: econ.minNetProfitBps,
    costSafetyMult: econ.costSafetyMult,
    exitCostMarginBps: econ.exitCostMarginBps,
    defaultSlippageBps: runtime.defaultSlippageBps,
    maxSlippageBps: runtime.maxSlippageBps,
    ethUsd: runtime.ethUsd,
    gasPriceWei: runtime.gasPriceWei,
    // P7-I mục 6: CHỈ gắn khi tầng gọi đọc được L1 base fee (thiếu = cận dưới, không bịa số 0).
    ...(runtime.l1BaseFeeWei === undefined ? {} : { l1BaseFeeWei: runtime.l1BaseFeeWei }),
    minOrderUsd: econ.minOrderUsd,
    minViableUsd: econ.minViableCapitalUsd,
    // §59 (B10) — hai hằng số ma thuật cũ (0,05 USD / 10 lần) nay lấy ĐÚNG từ config.
    // Config giữ `number` (đọc từ env), PipelineConfig cần `bigint` (số học gas) ⇒ đổi kiểu TƯỜNG MINH ở đây.
    approvalGasUnits: BigInt(econ.approvalGasUnits),
    setupAmortizationTrades: econ.setupAmortizationTrades,
    autoApproveMicro: cfg.approvals.autoApproveMicro,
    maxApprovalCostBps: cfg.approvals.maxApprovalCostBps,
    // Part D dòng 5110-5111 — biên 1,1x cho allowance WETH khi mở vị thế.
    exitReadinessWethMult: econ.exitReadinessWethMult,
    tokens: { usdt0: runtime.tokens.usdt0, weth: runtime.tokens.weth },
    risk: {
      dailyLossLimitBps: cfg.risk.dailyLossLimitBps,
      drawdownSoftBps: runtime.drawdownSoftBps,
      drawdownHardBps: runtime.drawdownHardBps,
      drawdownEmergencyBps: runtime.drawdownEmergencyBps,
      maxConsecutiveLosses: cfg.risk.maxConsecutiveLosses,
      cooldownHours: cfg.risk.cooldownHours
    },
    tier: runtime.tier,
    riskOverrides: { T1: cfg.risk.overrides.T1, T2: cfg.risk.overrides.T2 },
    // B5 (P7 — §58 dòng 1946): bước CHỜ XÁC NHẬN tx approve dùng ĐÚNG bộ backoff §169 của vòng retry
    // lệnh thoát — một nguồn chính sách, không thêm biến env, không hardcode lại bộ mặc định.
    approveConfirm: retryPolicyFromConfig(cfg.exitRetry)
  };
}
