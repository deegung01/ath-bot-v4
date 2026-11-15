/**
 * P9-4 — HỢP ĐỒNG DỮ LIỆU của dashboard (nguồn sự thật của MỌI khối).
 *
 * Bản Rust (`api/**`) mirror interface ở đây TỪNG TRƯỜNG, camelCase. Luật chung (đọc từ
 * `argx/src/dashboard/types.ts` — chỉ ĐỌC để đối chiếu, KHÔNG import chéo dự án):
 *  - giá trị CHƯA ĐO ĐƯỢC = `null`, kèm `reason`/`note`/`notes` nói vì sao ⇒ UI in `—` + lý do;
 *  - KHÔNG có nhánh im lặng: mọi `null` phải giải thích được;
 *  - token KHÔNG bao giờ nằm trong URL; mọi route (trừ `/health`) đòi `Authorization: Bearer <token>`.
 */

/** `/health` — MIỄN token (chỉ nói tiến trình API còn sống + có chạy trên máy này không). */
export interface HealthPayload {
  readonly ok: boolean;
  readonly local: boolean;
  readonly uptimeMs: number;
}

/** Thân lỗi của API: `{error, detail?}` (400/401/404/405/502). */
export interface ApiErrorBody {
  readonly error: string;
  readonly detail?: string;
}

/** Trạng thái hoạt động của Telegram bot 2 chiều cục bộ (`GET /api/telegram/status`). */
export interface TelegramBotStatus {
  readonly enabled: boolean;
  readonly active: boolean;
  readonly chatId: string | null;
  readonly botUsername: string | null;
  readonly lastQuery: string | null;
  readonly lastQueryAtMs: number | null;
  readonly lastReply: string | null;
  readonly pollCount: number;
  readonly error: string | null;
}

/** Trạng thái ví on-chain từ `/api/status` */
export interface WalletState {
  readonly address: string | null;
  readonly network?: string | null;
  readonly isEoa?: boolean | null;
  readonly noncePending?: number | null;
  readonly nonceLatest?: number | null;
  readonly assets?: readonly unknown[];
  readonly approvals?: readonly unknown[];
}

/** Một nến ĐÃ ĐÓNG; `time` là GIÂY (đơn vị Lightweight Charts yêu cầu). */
export interface CandlePoint {
  readonly time: number;
  readonly open: number;
  readonly high: number;
  readonly low: number;
  readonly close: number;
  readonly volume: number;
}

/** `/api/candles` — nến ĐÃ ĐÓNG của 2 nguồn qua `fetchConsensusCandles`, kèm cờ suy giảm. */
export interface CandlesPayload {
  readonly timeframe: string;
  readonly requestedBars: number;
  readonly sources: readonly string[];
  readonly degraded: boolean;
  readonly comparison: {
    readonly compared: number;
    readonly unmatched: number;
    readonly maxDeviationBps: number;
  } | null;
  readonly count: number;
  readonly candles: readonly CandlePoint[];
}

/** Một quyết định §108 gần nhất (mã + thời điểm). */
export interface DecisionEntry {
  readonly atMs: number;
  readonly cycleId: string;
  readonly reason: string;
  readonly intentType: string | null;
}

export interface DecisionsPayload {
  readonly source: string;
  readonly note: string | null;
  readonly counts: Readonly<Record<string, number>>;
  readonly latest: readonly DecisionEntry[];
  readonly cyclesRun: number | null;
  readonly stoppedBy: string | null;
  readonly runId: string | null;
}

/** Một hàng của bảng `cycles` (SQLite, đọc CHỈ-ĐỌC). */
export interface CycleRow {
  readonly cycleId: string;
  readonly symbol: string;
  readonly openedMs: number | null;
  readonly closedMs: number | null;
  readonly state: string;
}

export interface CyclesPayload {
  readonly source: string;
  readonly note: string | null;
  readonly count: number;
  readonly rows: readonly CycleRow[];
}

/**
 * Một VẾ đã khớp của một vòng lệnh (§4 — bảng `trades`): số tiền THẬT của vế đó.
 * Trường `null` = chưa đo được (ví dụ vị thế còn mở ⇒ PnL chưa thực hiện).
 */
export interface TradeFill {
  readonly tradeId: string;
  readonly side: string;
  readonly atMs: number;
  /** RAW (đơn vị nhỏ nhất) + nhãn token, ví dụ `3000000 USDT0`. */
  readonly amountIn: string | null;
  readonly amountOut: string | null;
  /** Giá khớp (USD cho 1 WETH), chuỗi 6 chữ số thập phân. */
  readonly fillPrice: string | null;
  readonly valueUsd: number | null;
  readonly poolFeeBps: number | null;
  readonly gasUsd: number | null;
  /** PnL ròng của CẢ vòng lệnh (§61), ghi trên mọi vế; `null` khi vị thế còn mở. */
  readonly realizedPnlUsd: number | null;
  /** `PAPER` | `LIVE` — nguồn của các con số trên vế này. */
  readonly mode: string;
  readonly txHash: string | null;
}

/** Một vòng lệnh ĐÃ ĐÓNG (suy từ `cycles`: có `closedMs`) — KÈM các VẾ đã khớp của nó (§4). */
export interface TradeRow extends CycleRow {
  readonly heldMs: number | null;
  /** PnL ròng của vòng lệnh (§4) — `null` khi chu kỳ chưa có vế nào trong `trades`. */
  readonly realizedPnlUsd?: number | null;
  /** Nguồn của `fills`; `null` khi chu kỳ chưa có vế nào trong bảng `trades` (§4). */
  readonly fillsSource?: string | null;
  readonly fills?: readonly TradeFill[];
  readonly note?: string;
}

export interface TradesPayload {
  readonly source: string;
  readonly note: string | null;
  readonly count: number;
  readonly rows: readonly TradeRow[];
}

/** `/api/alerts` — tổng số alert + mã (từ báo cáo lượt chạy gần nhất). */
export interface AlertsPayload {
  readonly source: string;
  readonly note: string | null;
  /** `null` = CHƯA có báo cáo lượt chạy (chưa đọc được) — KHÁC `0` (báo cáo nói 0 alert). */
  readonly total: number | null;
  /** `null` = chưa đọc được báo cáo; `{}` = báo cáo đọc được và KHÔNG có mã alert nào. */
  readonly codes: Readonly<Record<string, number>> | null;
  readonly atMs: number | null;
  readonly runId: string | null;
}

/** Chỉ báo HOST. `null` = CHƯA đọc được (xem ghi chú của khối trạng thái). */
export interface HostIndicators {
  readonly serviceRunning: boolean | null;
  readonly uptimeMs: number;
  readonly lastExitCode: number | null;
  readonly heartbeatAgeMs: number | null;
  readonly heartbeatFile: string;
  readonly diskFreePct: number | null;
  readonly dbSizeBytes: number | null;
  readonly walSizeBytes: number | null;
  readonly clockSkewMs: number | null;
  readonly watchdog: {
    readonly enabled: boolean;
    readonly armed: boolean | null;
    readonly restarts24h: number | null;
    readonly note: string | null;
  };
  readonly backup: {
    readonly lastOkAtMs: number | null;
    readonly lastSizeBytes: number | null;
    readonly nextDueAtMs: number | null;
  };
  /** KHÔNG chứa URL RPC (bí mật) — chỉ trạng thái. */
  readonly rpc: {
    readonly primaryUp: boolean | null;
    readonly fallbackUp: boolean | null;
    readonly lastOkAtMs: number | null;
    readonly note: string | null;
  };
  readonly egressViolations: number | null;
}

/** Thân của `/api/status` — mọi chỉ báo §166 phải có mặt (dù giá trị `null`). */
export interface DashboardStatus {
  readonly generatedAtMs: number;
  readonly mode: string;
  readonly local: boolean;
  /** Mạng kết nối: "arbitrum" | "solana" */
  readonly network?: string | null;
  readonly chainId?: string | number | null;
  readonly gasGwei?: number | null;
  readonly priorityFeeMicroLamports?: number | null;
  readonly computeUnits?: number | null;
  readonly solReserve?: number | null;
  readonly tier: string | null;
  readonly equityUsd: number | null;
  readonly deployableUsd: number | null;
  readonly gasReady: boolean | null;
  readonly gasReason: string | null;
  readonly gasReserveUsd: number | null;
  readonly microMode: boolean | null;
  readonly ethUsd: number | null;
  readonly feedAgeMs: number | null;
  readonly feedSources: readonly string[] | null;
  readonly quoteAgeMs: number | null;
  readonly degraded: boolean | null;
  readonly broadcasts: number | null;
  readonly riskState: string;
  readonly circuitBreaker: string;
  readonly routing: string;
  readonly approvalState: string;
  readonly pendingTx: boolean | null;
  /** `null` = CHƯA đọc được SQLite (không xác minh được) — KHÁC `0` (sổ đọc được, thật sự không có tx chờ). */
  readonly pendingTxCount: number | null;
  readonly alerts: {
    /** `null` = CHƯA có báo cáo lượt chạy — KHÁC `0` (báo cáo nói 0 alert). */
    readonly total: number | null;
    /** `null` = chưa đọc được báo cáo; `{}` = báo cáo đọc được và KHÔNG có mã alert nào. */
    readonly codes: Readonly<Record<string, number>> | null;
    readonly atMs: number | null;
  };
  readonly ledger: {
    readonly initialEquityUsd: number | null;
    readonly finalEquityUsd: number | null;
    readonly trades: number | null;
    readonly wins: number | null;
    readonly losses: number | null;
  } | null;
  readonly host: HostIndicators;
  readonly wallet?: WalletState | null;
  readonly sources: Readonly<Record<string, string>>;
  readonly notes: readonly string[];
}

/* ══════════════════════════════════════════════════════════════════════════════════════════════
 * KHỐI THEO SPEC 10 MỤC (`build/p9/DASHBOARD_SPEC.md`): độ trễ · pool · giá 2 nguồn · KL24h ·
 * TVL/thanh khoản · chi tiết swap · sổ lệnh kiểu MetaMask.
 * ══════════════════════════════════════════════════════════════════════════════════════════════ */

/** §1 — MỘT kênh độ trễ. `ms = null` ⇒ `reason` nói vì sao (kể cả "đo được 0 ms"). */
export interface LatencyReading {
  readonly ms: number | null;
  readonly reason: string | null;
}

/** §1 — độ trễ từng kênh + tuổi QUOTE (hai thứ KHÁC nhau). */
export interface LatencyPayload {
  readonly measuredAtMs: number;
  readonly rpc: LatencyReading;
  readonly okx: LatencyReading;
  readonly kraken: LatencyReading;
  readonly quoteSim: LatencyReading;
  readonly quoteAgeMs: number | null;
  readonly maxQuoteAgeMs: number;
  readonly source: string;
  readonly notes: readonly string[];
}

/** §2 — một fee tier ĐÃ hỏi quoter (để giải thích vì sao pool này được chọn). */
export interface PoolCandidate {
  readonly fee: number;
  readonly feeBps: number;
  readonly pool: string;
  readonly liquidity: string | null;
  readonly amountOut: string | null;
  readonly gasEstimate: string | null;
  readonly ticksCrossed: number | null;
  readonly execPrice: string | null;
  /** `amountOut` TRỪ chi phí gas — khoá mà `pickBestQuoteNet` sắp xếp. */
  readonly netOutRaw: string | null;
  readonly gasCostUsd: number | null;
  readonly chosen: boolean;
}

export interface PoolRejection {
  readonly fee: number;
  readonly reason: string;
  readonly detail: string;
}

/** §2 — pool hiện tại (địa chỉ · fee tier · `liquidity()` · giá trong pool · vì sao được chọn). */
export interface PoolPayload {
  readonly pair: {
    readonly side: string;
    readonly symbolIn: string;
    readonly symbolOut: string;
    readonly tokenIn: string;
    readonly tokenOut: string;
  } | null;
  readonly selected: {
    readonly pool: string;
    readonly fee: number;
    readonly feeBps: number;
    readonly liquidity: string | null;
    readonly execPrice: string;
    readonly amountOut: string;
    readonly gasEstimate: string;
    readonly ticksCrossed: number;
    readonly decisionBps: number | null;
  } | null;
  /** `null` = CHỌN ĐƯỢC pool; khác `null` = mã lý do (`NO_POOL`/`ZERO_LIQUIDITY`/`QUOTE_ERROR`…). */
  readonly reasonCode: string | null;
  readonly reason: string | null;
  readonly candidates: readonly PoolCandidate[];
  readonly rejected: readonly PoolRejection[];
  readonly source: string;
  readonly notes: readonly string[];
}

/** §8+§9 — một nguồn giá riêng (OKX riêng · Kraken riêng). */
export interface SourcePrice {
  readonly source: string;
  readonly price: number;
  readonly tsMs: number;
  readonly ageMs: number;
}

/** §8+§9 — giá tham chiếu (mid 2 nguồn) + giá từng nguồn + lệch so với trần + giá pool. */
export interface PricesPayload {
  readonly reference: {
    readonly price: number | null;
    readonly atMs: number | null;
    readonly ageMs: number | null;
    readonly degraded: boolean | null;
    readonly sources: readonly string[];
    readonly missing: readonly string[];
  };
  readonly capBps: number;
  readonly deviationBps: number | null;
  readonly agreed: boolean | null;
  readonly perSource: readonly SourcePrice[];
  readonly pool: {
    readonly execPrice: string | null;
    readonly price: number | null;
    readonly diffBps: number | null;
    readonly fee: number | null;
    readonly pool: string | null;
  };
  readonly source: string;
  readonly notes: readonly string[];
}

/** §6 — khối lượng 24h của cặp (từ nến 1H ĐÃ ĐÓNG) + số lệnh + số chu kỳ. */
export interface Volume24hPayload {
  readonly timeframe: string;
  readonly windowHours: number;
  readonly bars: number;
  readonly fromMs: number | null;
  readonly toMs: number | null;
  readonly volume: number | null;
  readonly sources: readonly string[];
  readonly degraded: boolean | null;
  readonly orders24h: number | null;
  readonly cycles24h: number | null;
  readonly cyclesTotal: number | null;
  readonly source: string;
  readonly notes: readonly string[];
}

/** §7 — "lãi suất mở" của một POOL SPOT: TVL/thanh khoản + độ sâu + lượng token 2 bên. */
export interface LiquidityPayload {
  readonly label: string;
  readonly pool: string | null;
  readonly fee: number | null;
  readonly liquidityRaw: string | null;
  readonly token0: string | null;
  readonly token1: string | null;
  readonly reserve0: string | null;
  readonly reserve1: string | null;
  readonly reserve0Units: number | null;
  readonly reserve1Units: number | null;
  readonly reserveUsd: number | null;
  readonly depth: {
    readonly notionalUsd: number | null;
    readonly impactBps: number | null;
    readonly definition: string;
  };
  readonly perpNote: string;
  readonly source: string;
  readonly notes: readonly string[];
}

/** §10 — chi tiết MỘT lệnh swap, mọi con số có nhãn + nguồn, một mô hình chi phí duy nhất. */
export interface SwapDetailPayload {
  readonly available: boolean;
  readonly reason: string | null;
  readonly side: string;
  readonly notionalUsd: number | null;
  readonly notionalSource: string;
  readonly amountIn: string | null;
  readonly amountOut: string | null;
  readonly amountOutMinimum: string | null;
  readonly decimalsIn: number | null;
  readonly decimalsOut: number | null;
  readonly poolFeeBps: number | null;
  readonly priceImpactBps: number | null;
  readonly gasUsd: number | null;
  readonly gasBps: number | null;
  readonly gasUnits: string | null;
  readonly l1FeeUsd: number | null;
  readonly l1BaseFeeWei: string | null;
  /** Trường đa mạng cho Solana hoặc L2 */
  readonly network?: string | null;
  readonly baseFeeLamports?: number | null;
  readonly priorityFeeMicroLamports?: number | null;
  readonly computeUnits?: number | null;
  readonly slippageBps: number | null;
  readonly maxSlippageBps: number | null;
  readonly feedQuoteDeviationBps: number | null;
  readonly maxFeedQuoteDeviationBps: number | null;
  readonly requiredTargetBps: number | null;
  readonly plannedTargetBps: number | null;
  readonly plannedTargetSource: string;
  readonly atrPct: number | null;
  readonly quoteAgeMs: number | null;
  readonly maxQuoteAgeMs: number | null;
  readonly totalCostBps: number | null;
  readonly totalCostUsd: number | null;
  readonly expectedNetPnlUsd: number | null;
  readonly simulation: {
    readonly attempted: boolean;
    readonly ok: boolean | null;
    readonly code: string | null;
  };
  /** Tên MÔ HÌNH CHI PHÍ DUY NHẤT đã dùng (không đếm trùng). */
  readonly costModel: string;
  readonly source: string;
  readonly notes: readonly string[];
}

/** `/api/market` — gói 6 mục của spec (1,2,6,7,8,9,10) trong MỘT lần đọc nhất quán. */
export interface MarketPayload {
  readonly generatedAtMs: number;
  readonly latency: LatencyPayload;
  readonly pool: PoolPayload;
  readonly prices: PricesPayload;
  readonly volume24h: Volume24hPayload;
  readonly liquidity: LiquidityPayload;
  readonly swap: SwapDetailPayload;
  readonly sources: Readonly<Record<string, string>>;
  readonly notes: readonly string[];
}

/** §4 — một dòng của sổ lệnh kiểu MetaMask. Trường không có nguồn ⇒ `null`, tên nằm trong `missing`. */
export interface LedgerRow {
  readonly atMs: number;
  readonly kind: string;
  readonly intentType: string | null;
  readonly code: string | null;
  readonly cycleId: string | null;
  readonly symbol: string | null;
  readonly state: string;
  readonly stateSource: string;
  readonly txHash: string | null;
  readonly txHashShort: string | null;
  readonly explorerUrl: string | null;
  readonly amountIn: string | null;
  readonly amountOut: string | null;
  readonly fillPrice: string | null;
  readonly valueUsd: number | null;
  readonly poolFeeBps: number | null;
  readonly gasUsd: number | null;
  /**
   * PnL RÒNG của vòng lệnh (§61 `netPnlUsd`) — nguồn: bảng `trades` (§4), ghi lên CẢ HAI vế.
   * `null` = chưa đo được (vị thế còn mở) hoặc hàng không có bản ghi `trades` ⇒ tên nằm trong `missing`.
   */
  readonly realizedPnlUsd: number | null;
  readonly missing: readonly string[];
  readonly note: string;
}

/** `/api/ledger` — sổ lệnh + bộ lọc hôm nay/7 ngày/tất cả + tổng PnL. */
export interface LedgerPayload {
  readonly generatedAtMs: number;
  readonly range: string;
  readonly rangeFromMs: number | null;
  readonly rangeToMs: number | null;
  readonly source: string;
  readonly note: string | null;
  readonly explorer: string;
  readonly count: number;
  readonly rows: readonly LedgerRow[];
  readonly totals: {
    readonly pnlUsd: number | null;
    readonly pnlSource: string;
    readonly cycles: number | null;
    readonly txs: number | null;
    readonly pending: number | null;
  };
  readonly notes: readonly string[];
}
