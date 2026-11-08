/**
 * Executor PAPER — ghép `cycleRunner` (§85) với sổ ảo (§61) thành MỘT vòng lệnh hoàn chỉnh.
 *
 * Ranh giới trách nhiệm (đọc trước khi "bổ sung"):
 *  - QUYẾT ĐỊNH (ENTRY / TARGET_EXIT / TRAIL_EXIT / PROTECTIVE_EXIT / HOLD + mã lý do §108) là của runner;
 *  - GHI NHẬN KẾT QUẢ (giá khớp giả định, chi phí §61, equity / đỉnh / chuỗi thua, trade log) là của sổ ảo;
 *  - file này chỉ NỐI hai thứ đó. **Không ký, không phát, không gọi mạng** — đúng định nghĩa MODE=PAPER (§134):
 *    đi đúng đường code của LIVE, chỉ bỏ bước ký/phát.
 *
 * Giá khớp: `inputs.price` (feed mid đã xác thực 2 nguồn) được dùng làm giá khớp GIẢ ĐỊNH cho cả hai chiều;
 * tầng gọi có thể truyền giá khớp worst-case của quote nếu muốn mô hình hoá trượt giá (§65 — trượt giá là
 * tham số BẢO VỆ, không phải chi phí: nó vào qua GIÁ, không vào qua costUsd).
 *
 * Thuần & tất định: cùng (state, inputs, cfg) => cùng kết quả; không đọc đồng hồ, không I/O.
 */
import { applyFill, runCycle, RUNNER_INIT, type CycleInputs, type CycleDecision, type RunnerState } from '../strategy/cycleRunner.js';
import { closePosition, createLedger, openPosition, type GasParams, type PaperLedgerState } from '../paper/ledger.js';
import { Pipeline, type PipelinePorts, type TradeIntent } from '../engine/pipeline.js';
import { protectiveExitGate, type RetryDeps, type RetryPolicy } from './exitRetry.js';

export interface PaperExecutorConfig {
  readonly initialEquityUsd: number;
  /** §59: đã đủ 2 approval -> không phân bổ phí setup nữa. */
  readonly approvalsDone: boolean;
  /** Decimals WETH (allowlist Arbitrum: 18) — cần để dựng lượng ảo bigint. */
  readonly wethDecimals: number;
  /** §61: chi phí phía VÀO lấy từ quote thật (phí pool + impact + lệch feed/pool). */
  readonly entryQuoteCostBps: number;
  /** §61: chi phí phía RA; khi chưa có quote thoát thật thì = entry + EXIT_COST_MARGIN_BPS. */
  readonly exitQuoteCostBps: number;
  /** Mô hình gas (§63) dùng cho cả hai chiều. */
  readonly gas: GasParams;
}

export interface PaperExecutorState {
  readonly runner: RunnerState;
  readonly ledger: PaperLedgerState;
}

export interface PaperFill {
  readonly kind: 'BUY' | 'EXIT';
  readonly priceUsd: number;
  readonly atMs: number;
}

export interface PaperCycleOutcome {
  readonly decision: CycleDecision;
  readonly state: PaperExecutorState;
  /** Lệnh đã khớp trong sổ ảo ở chu kỳ này; null = không vào/không thoát gì. */
  readonly fill: PaperFill | null;
  /** Mã lý do §108 của chu kỳ (chảy xuyên từ runner, hoặc của sổ nếu sổ từ chối). */
  readonly reason: string;
  /** true khi chu kỳ này ĐÓNG được một vị thế và sổ đã ghi một ClosedTrade. */
  readonly closedTrade: boolean;
}

/** Trạng thái khởi tạo: FLAT, sổ rỗng với vốn ban đầu. */
export function createPaperExecutor(cfg: PaperExecutorConfig): PaperExecutorState {
  return { runner: RUNNER_INIT, ledger: createLedger(cfg.initialEquityUsd, cfg.approvalsDone) };
}

/**
 * Ghi nhận một QUYẾT ĐỊNH đã có vào sổ ảo. Tách riêng để luồng KHÔNG cổng (`runPaperCycle`) và
 * luồng CÓ cổng (`runPaperCycleGated`) dùng chung đúng một đoạn code ghi sổ — không có bản thứ hai.
 */
function applyDecision(
  state: PaperExecutorState,
  decision: CycleDecision,
  inputs: CycleInputs,
  cfg: PaperExecutorConfig
): PaperCycleOutcome {
  // HOLD: không có lệnh -> sổ KHÔNG đổi; lý do vẫn được trả về để log (§108).
  if (!decision.intent) {
    return {
      decision,
      state: { runner: decision.state, ledger: state.ledger },
      fill: null,
      reason: decision.reason,
      closedTrade: false
    };
  }

  if (decision.intent.type === 'ENTRY') {
    const opened = openPosition(state.ledger, {
      cycleId: inputs.cycleId,
      nowMs: inputs.nowMs,
      entryPriceUsd: inputs.price,
      notionalUsd: decision.orderUsd,
      entryQuoteCostBps: cfg.entryQuoteCostBps,
      gas: cfg.gas,
      wethDecimals: cfg.wethDecimals
    });
    // Sổ từ chối mở (dữ liệu/hậu kiểm không hợp lệ) -> KHÔNG được coi là "đã vào lệnh".
    if (!opened.opened) {
      return {
        decision,
        state: { runner: decision.state, ledger: opened.state },
        fill: null,
        reason: opened.reason ?? 'LEDGER_REJECTED',
        closedTrade: false
      };
    }
    const fill: PaperFill = { kind: 'BUY', priceUsd: inputs.price, atMs: inputs.nowMs };
    const runner = applyFill(
      decision.state,
      { kind: 'BUY', price: fill.priceUsd, atMs: fill.atMs },
      decision.plannedSpacingBps
    );
    return { decision, state: { runner, ledger: opened.state }, fill, reason: decision.reason, closedTrade: false };
  }

  // EXIT (TARGET / TRAIL / PROTECTIVE): đóng vị thế ảo, ghi ClosedTrade kèm mã lý do của runner.
  const closed = closePosition(state.ledger, {
    nowMs: inputs.nowMs,
    exitPriceUsd: inputs.price,
    exitQuoteCostBps: cfg.exitQuoteCostBps,
    exitReason: decision.reason,
    gas: cfg.gas
  });
  if (!closed.trade) {
    return {
      decision,
      state: { runner: decision.state, ledger: closed.state },
      fill: null,
      reason: closed.reason ?? 'LEDGER_REJECTED',
      closedTrade: false
    };
  }
  const fill: PaperFill = { kind: 'EXIT', priceUsd: inputs.price, atMs: inputs.nowMs };
  const runner = applyFill(decision.state, { kind: 'EXIT', price: fill.priceUsd, atMs: fill.atMs });
  return { decision, state: { runner, ledger: closed.state }, fill, reason: decision.reason, closedTrade: true };
}

/** Chạy MỘT chu kỳ PAPER, không cổng: quyết định -> ghi sổ ngay. */
export function runPaperCycle(
  state: PaperExecutorState,
  inputs: CycleInputs,
  cfg: PaperExecutorConfig
): PaperCycleOutcome {
  return applyDecision(state, runCycle(state.runner, inputs), inputs, cfg);
}

/**
 * Cổng chặn một intent trước khi nó được ghi vào sổ. Bất đồng bộ vì cổng thật (pipeline) phải hỏi
 * chain (quote, mô phỏng). `reason` là mã §108 để log — không có nhánh im lặng.
 * `wrote` (R2) = cổng này ĐÃ phát tx ra chain; vòng retry của PROTECTIVE_EXIT dùng nó để không thử lại.
 */
export type IntentGate = (
  intent: TradeIntent
) => Promise<{ readonly ok: boolean; readonly reason?: string; readonly wrote?: boolean }>;

/**
 * Chạy MỘT chu kỳ PAPER **có cổng**, đúng thứ tự của luồng thật:
 *   quyết định (§61/§85) -> cổng/pipeline (ma trận §68, mô phỏng §73–75) -> CHỈ KHI QUA mới ghi sổ.
 *
 * Vì sao thứ tự này quan trọng: ghi sổ trước rồi mới hỏi cổng sẽ khiến sổ ảo chứa cả những lệnh mà
 * luồng thật KHÔNG BAO GIỜ gửi (bị chặn vì quote cũ, gas đắt, mô phỏng revert…) — lúc đó mọi thống kê
 * PAPER/backtest đều sai. Cổng từ chối => sổ không đổi, và quyết định vẫn được trả về để audit.
 */
export async function runPaperCycleGated(
  state: PaperExecutorState,
  inputs: CycleInputs,
  cfg: PaperExecutorConfig,
  gate: IntentGate
): Promise<PaperCycleOutcome> {
  const decision = runCycle(state.runner, inputs);
  if (!decision.intent) return applyDecision(state, decision, inputs, cfg);

  const verdict = await gate(decision.intent);
  if (!verdict.ok) {
    return {
      decision,
      state: { runner: decision.state, ledger: state.ledger }, // sổ KHÔNG đổi
      fill: null,
      reason: verdict.reason ?? 'GATE_REJECTED',
      closedTrade: false
    };
  }
  return applyDecision(state, decision, inputs, cfg);
}

/**
 * Chuyển `Pipeline.run` thành một `IntentGate` — đây là mối nối executor ↔ engine.
 * Lưu ý: ở MODE=PAPER/DRY_RUN, pipeline tự bỏ bước ký/phát (§134) nên cổng này KHÔNG bao giờ chạm chain
 * bằng đường ghi; nó chỉ chạy ma trận cổng + mô phỏng cục bộ.
 *
 * R2: cổng trả kèm `wrote` = `PipelineResult.broadcasts > 0` — ở LIVE, một lần thử có thể đã phát tx
 * approve rồi mới hỏng (approve ở bước 12, mô phỏng ở bước 17, cổng cuối ở bước 18). Tầng retry PHẢI thấy
 * cờ này để không phát lại (nonce mới + gas thật) — §109/§147.
 */
export function pipelineGate(ports: PipelinePorts): IntentGate {
  return async (intent: TradeIntent) => {
    const result = await new Pipeline(ports).run(intent);
    return result.ok
      ? { ok: true, wrote: result.broadcasts > 0 }
      : { ok: false, reason: result.reason?.code ?? 'PIPELINE_REJECTED', wrote: result.broadcasts > 0 };
  };
}

/**
 * Cổng pipeline **có vòng retry/backoff/alert cho PROTECTIVE_EXIT** — Part D spec dòng 5128
 * (*"cap x3; if exceeded: retry with backoff + alert, never silently give up"*), §49 dòng 1776 và
 * §89 dòng 2657 (*"PROTECTIVE exits keep retrying with backoff"*).
 *
 * Vì sao phải bọc Ở ĐÂY chứ không nhét vào `gates.ts`: `gates.ts` là hàm THUẦN (không chờ, không log) —
 * nó chỉ trả mã `FEED_QUOTE_DEVIATION`. Việc chờ, đếm lượt và rung chuông là chuyện của tầng thực thi.
 *
 * ENTRY/TARGET/TRAIL đi thẳng một lần như trước (không đổi hành vi).
 */
export function pipelineGateWithExitRetry(
  ports: PipelinePorts,
  policy: RetryPolicy,
  deps: RetryDeps
): IntentGate {
  return protectiveExitGate(pipelineGate(ports), policy, deps);
}
