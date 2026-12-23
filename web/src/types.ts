/**
 * P9-4 — HỢP ĐỒNG DỮ LIỆU của dashboard (nguồn sự thật của MỌI khối).
 *
 * Bản Rust (`api/**`) mirror interface ở đây TỪNG TRƯỜNG, camelCase. Luật chung (đọc từ
 * `argx/src/dashboard/types.ts` — chỉ ĐỌC để đối chiếu, KHÔNG import chéo dự án):
 *  - giá trị CHƯA ĐO ĐƯỢC = `null`, kèm `reason`/`note`/`notes` nói vì sao ⇒ UI in `—` + lý do;
 *  - KHÔNG có nhánh im lặng: mọi `null` phải giải thích được;
 *  - token KHÔNG bao giờ nằm trong URL; mọi route (trừ `/health`) đòi `Authorization: Bearer <token>`
 *    hoặc cookie phiên `HttpOnly` cấp bởi `POST /api/auth/exchange` (Phase 2.2).
 */

declare global {
  interface Window {
    /**
     * Token Dashboard do launcher WebView2 inject thẳng vào RAM renderer (`initialization_script`).
     * KHÔNG ghi localStorage, KHÔNG đưa vào URL/history, KHÔNG log.
     */
    __ATH_AUTH_TOKEN__?: string;
  }
}

/** `/health` — MIỄN token (chỉ nói tiến trình API còn sống + có chạy trên máy này không). */
export interface HealthPayload {
  readonly ok: boolean;
  readonly local: boolean;
  readonly uptimeMs: number;
  readonly version?: string;
  readonly strategyVersion?: string;
}

/** Thân lỗi của API: `{error, detail?, activeJobId?}` (400/401/404/405/409/502). */
export interface ApiErrorBody {
  readonly error: string;
  readonly detail?: string;
  readonly activeJobId?: string;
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

export type RpcEndpointRole = 'primary' | 'fallback_1' | 'fallback_2' | 'offline';

export interface RpcEndpointStatus {
  readonly label: string;
  readonly host: string;
  readonly active: boolean;
  readonly up: boolean | null;
  readonly latencyMs: number | null;
  readonly lastOkAtMs: number | null;
  readonly consecutiveFailures: number;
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
  /** KHÔNG chứa URL RPC (bí mật) — chỉ trạng thái & hostname đã làm sạch. */
  readonly rpc: {
    readonly primaryUp: boolean | null;
    readonly primaryLatencyMs?: number | null;
    readonly fallbackUp: boolean | null;
    readonly fallbackLatencyMs?: number | null;
    readonly lastOkAtMs: number | null;
    readonly activeEndpoint?: RpcEndpointRole | string | null;
    readonly endpoints?: readonly RpcEndpointStatus[] | null;
    readonly note: string | null;
  };
  readonly egressViolations: number | null;
}

export interface V3BacktestSummary {
  readonly initialEquityUsd: number;
  readonly finalEquityUsd: number;
  readonly buyHoldFinalUsd: number;
  readonly returnPct: number;
  readonly buyHoldReturnPct: number;
  readonly winRatePct: number;
  readonly maxDrawdownPct: number;
  readonly profitFactor: number | null;
  readonly totalTrades: number;
  readonly wins: number;
  readonly losses: number;
}

export interface V3BacktestPoint {
  readonly time: number;
  readonly close: number;
  readonly ema168: number;
  readonly ema480: number;
  readonly hardSlPx: number | null;
  readonly trailStopPx: number | null;
  readonly v3EquityUsd: number;
  readonly buyHoldEquityUsd: number;
}

export interface V3BacktestTrade {
  readonly entryTime: number;
  readonly exitTime: number;
  readonly entryPx: number;
  readonly exitPx: number;
  readonly notionalUsd: number;
  readonly feeUsd: number;
  readonly gasUsd: number;
  readonly netPnlUsd: number;
  readonly pnlPct: number;
  readonly reason: string;
}

export interface V3BacktestPayload {
  readonly strategyVersion: string;
  readonly capitalMode?: string;
  readonly tradingPair?: string;
  readonly strategyProfile?: string;
  readonly timeframe: string;
  readonly candlesLoaded: number;
  readonly warmupRequired: number;
  readonly warmupReady: boolean;
  readonly sources: readonly string[];
  readonly degraded: boolean;
  readonly summary: V3BacktestSummary;
  readonly equityCurve: readonly V3BacktestPoint[];
  readonly trades: readonly V3BacktestTrade[];
  readonly notes: readonly string[];
}

export interface V3StatePayload {
  readonly active: boolean;
  readonly entry_px: number;
  readonly peak_px: number;
  readonly hard_sl_px: number;
  readonly consec_sl: number;
  readonly locked_until_h: number;
  readonly cooldown_until_h: number;
}

export interface V3SignalPayload {
  readonly strategyVersion: string;
  readonly capitalMode?: string;
  readonly capitalTier?: string;
  readonly effectiveOrderSizePct?: number;
  readonly storage: 'supabase' | 'sqlite';
  readonly cloudMode: boolean;
  readonly candlesLoaded: number;
  readonly warmupRequired: number;
  readonly warmupReady: boolean;
  readonly signal: {
    readonly action: string;
    readonly reason: string;
    readonly notionalUsd: number | null;
    readonly hardSlPx: number | null;
    readonly maxSlippageBps: number;
    readonly remainingLockHours: number;
  };
  readonly indicators: {
    readonly ema7d: number;
    readonly ema20d: number;
    readonly ema20dPrev24: number;
    readonly ema20dSlopeBps: number;
    readonly plusDi14: number;
    readonly minusDi14: number;
    readonly closePx: number;
    readonly distEma7Bps: number;
    readonly distEma20Bps: number;
  } | null;
  readonly armor: {
    readonly circuitBreakerOk: boolean;
    readonly consecSl: number;
    readonly maxConsecSl: number;
    readonly lockedRemainingH: number;
    readonly gasGuardOk: boolean;
    readonly estGasUsd: number;
    readonly maxGasUsd: number;
    readonly macroCashShieldUp: boolean;
    readonly bearImpulseBlocked: boolean;
    readonly pullbackReady: boolean;
  };
  readonly state: V3StatePayload;
  readonly rpcEndpoints: readonly string[];
  readonly notes: readonly string[];
}

/** Thân của `/api/status` — mọi chỉ báo §166 phải có mặt (dù giá trị `null`). */
export interface DashboardStatus {
  readonly generatedAtMs: number;
  readonly mode: string;
  readonly strategyVersion?: string;
  readonly v3State?: V3StatePayload | null;
  readonly halted?: boolean;
  readonly killSwitch?: boolean;
  readonly haltFilePresent?: boolean;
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
  /** Trường mở rộng V4 execution & Solana Jito visibility */
  readonly jitoEnabled?: boolean | null;
  readonly jitoTipLamports?: number | null;
  readonly lastValidBlockHeight?: number | null;
  readonly activeOrderId?: string | null;
  readonly activeOrderStatus?: OrderFsmStatus | string | null;
  readonly kellySizePct?: number | null;
  readonly volTargetMult?: number | null;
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

export interface LicenseStatusPayload {
  readonly active: boolean;
  readonly planTier: string;
  readonly deploymentMode: string;
  readonly status: string;
  readonly maskedKey: string;
  readonly expiresAt: string | null;
  readonly maxBots: number;
  readonly features: readonly string[];
  readonly source: string;
  readonly note: string | null;
}

export interface ServiceTierInfo {
  readonly id: string;
  readonly name: string;
  readonly deployment: string;
  readonly priceLabel: string;
  readonly features: readonly string[];
}

export interface ServiceInfoPayload {
  readonly product: string;
  readonly engineVersion: string;
  readonly deploymentMode: string;
  readonly defaultExecutionMode: string;
  readonly tiers: readonly ServiceTierInfo[];
}

export interface DiagnosticsPayload {
  readonly product: string;
  readonly engineVersion: string;
  readonly generatedAtMs: number;
  readonly uptimeMs: number;
  readonly deploymentMode: string;
  readonly network: string;
  readonly executionMode: string;
  readonly halted: boolean;
  readonly chain: {
    readonly available: boolean;
    readonly note: string | null;
  };
  readonly license: {
    readonly active: boolean;
    readonly planTier: string;
    readonly deploymentMode: string;
    readonly status: string;
    readonly maskedKey: string;
    readonly source: string;
  };
  readonly secretsConfigured: Readonly<Record<string, boolean>>;
}

export interface FleetInstance {
  readonly instanceId: string;
  readonly name: string;
  readonly deploymentMode: string;
  readonly network: string;
  readonly executionMode: string;
  readonly lastHeartbeatMs: number | null;
  readonly status: string;
  readonly online: boolean;
}

export interface FleetPayload {
  readonly source: 'supabase' | 'local_self';
  readonly generatedAtMs: number;
  readonly instances: readonly FleetInstance[];
}

/** Cảnh báo bảo mật an toàn (chỉ tên khoá, KHÔNG bao giờ chứa giá trị secret). */
export interface SecurityWarning {
  readonly code: string;
  readonly key: string;
  readonly severity: string;
  readonly message: string;
}

/** `/api/config/summary` → `security` (Phase 2.1: DPAPI + service_role trong desktop). */
export interface SecurityStatusPayload {
  readonly plaintextSecretsDetected: boolean;
  readonly plaintextSecretKeys: readonly string[];
  readonly serviceRoleInDesktop: boolean;
  readonly supabaseAnonKeyConfigured: boolean;
  readonly envFileConfigured: boolean;
  readonly encryptionAvailable: boolean;
  readonly cloudMode: boolean;
  readonly warnings: readonly SecurityWarning[];
}

export interface ConfigSummaryPayload {
  readonly network: string;
  readonly mode: string;
  readonly executionMode: string;
  readonly strategyVersion: string;
  readonly tradingPair?: string;
  readonly strategyProfile?: string;
  readonly capitalMode: string;
  readonly orderSizePct: number;
  readonly effectiveOrderSizePct?: number;
  readonly hardSlBps: number;
  readonly trailActivateBps: number;
  readonly trailDistanceBps: number;
  readonly maxSlippageBps: number;
  readonly maxGasUsd: number;
  readonly circuitBreakerSlStreak: number;
  readonly circuitBreakerLockH: number;
  readonly cloudMode: boolean;
  readonly supabaseEnabled: boolean;
  readonly telegramEnabled: boolean;
  readonly targetVolPct?: number;
  readonly kellyFraction?: number;
  readonly solanaJitoEnabled?: boolean;
  readonly jitoEnabled?: boolean;
  /** Phase 2.1 — cờ bảo mật desktop (top-level + object `security`). */
  readonly plaintextSecretsDetected?: boolean;
  readonly serviceRoleInDesktop?: boolean;
  readonly supabaseAnonKeyConfigured?: boolean;
  readonly security?: SecurityStatusPayload;
}

/** `POST /api/auth/exchange` — đổi one-time `auth_code` lấy cookie phiên HttpOnly. */
export interface AuthExchangePayload {
  readonly ok?: boolean;
  readonly expiresAtMs?: number;
  readonly expiresInSec?: number;
}

/** `POST /api/security/encrypt-secrets` — kết quả mã hóa secret plaintext bằng DPAPI. */
export interface EncryptSecretsPayload {
  readonly ok?: boolean;
  readonly encryptedKeys?: readonly string[];
  readonly remainingPlaintextKeys?: readonly string[];
  readonly plaintextSecretsDetected?: boolean;
  readonly security?: SecurityStatusPayload;
}

export interface RuntimeConfigPatch {
  readonly strategyVersion?: 'V4';
  readonly network?: 'Arbitrum One' | 'Solana';
  readonly tradingPair?: string;
  readonly capitalMode?: 'AUTO' | 'MANUAL';
  readonly orderSizePct?: number;
  readonly hardSlBps?: number;
  readonly trailActivateBps?: number;
  readonly trailDistanceBps?: number;
  readonly maxGasUsd?: number;
  readonly targetVolPct?: number;
  readonly kellyFraction?: number;
  readonly solanaJitoEnabled?: boolean;
  readonly jitoEnabled?: boolean;
}

export interface ExecutionReadinessPayload {
  readonly mode: string;
  readonly executionMode: string;
  readonly network: string;
  readonly rpcOnline: boolean;
  readonly allowlistLoaded: boolean;
  readonly walletConfigured: boolean;
  readonly privateKeyPresent: boolean;
  readonly liveConfirmOk: boolean;
  readonly killSwitchHalted: boolean;
  readonly liveReady: boolean;
  readonly blockers: readonly string[];
}

export interface PaperResetResponse {
  readonly ok?: boolean;
  readonly pair?: string;
  readonly initialEquityUsd?: number;
  readonly state?: V3StatePayload;
  readonly portfolio?: V4PortfolioPayload;
}

export type ScannerRegime =
  | 'TREND_UP'
  | 'RANGE_MR'
  | 'VOL_EXPANSION'
  | 'BEAR_SHIELD'
  | 'UPTREND'
  | 'SIDEWAY'
  | 'DOWNTREND';

export interface ScannerPairItem {
  readonly pair: string;
  readonly priceUsd: number | null;
  readonly change24hPct: number | null;
  readonly high24h: number | null;
  readonly low24h: number | null;
  readonly regime: ScannerRegime | string;
  readonly active: boolean;
}

export interface MarketScannerPayload {
  readonly generatedAtMs: number;
  readonly activePair: string;
  readonly pairs: readonly ScannerPairItem[];
}

/* ══════════════════════════════════════════════════════════════════════════════════════════════
 * V4 QUANTITATIVE TERMINAL CONTRACTS (PROJECT.md §3)
 * ══════════════════════════════════════════════════════════════════════════════════════════════ */

export type V4Regime = 'TREND_UP' | 'RANGE_MR' | 'VOL_EXPANSION' | 'BEAR_SHIELD';

export interface V4RegimeProbs {
  readonly TREND_UP: number;
  readonly RANGE_MR: number;
  readonly VOL_EXPANSION: number;
  readonly BEAR_SHIELD: number;
}

export interface V4SignalIndicators {
  readonly close: number | null;
  readonly ema168: number | null;
  readonly ema480: number | null;
  readonly ema480Slope24h: number | null;
  readonly er24: number | null;
  readonly er168: number | null;
  readonly chop24: number | null;
  readonly adx14: number | null;
  readonly plusDi14: number | null;
  readonly minusDi14: number | null;
  readonly yzVol: number | null;
  readonly ewmaVol: number | null;
  readonly pVol505: number | null;
  readonly zTrend: number | null;
  readonly zPullback: number | null;
  readonly vRatio: number | null;
}

export interface V4SignalSizing {
  readonly targetVolPct: number;
  readonly kellyFraction: number;
  readonly volTargetMult: number | null;
  readonly kellyMult: number | null;
  readonly ddHeatMult: number | null;
  readonly peakEquityUsd: number | null;
  readonly drawdownPct: number | null;
  readonly finalSizePct: number | null;
  readonly requiredTargetBps: number | null;
}

export interface V4SignalLevels {
  readonly hardSlBps: number | null;
  readonly hardSlPrice: number | null;
  readonly chandelierStopPrice: number | null;
  readonly entryPrice: number | null;
  readonly active: boolean;
  readonly pnlPct: number | null;
}

export interface V4SignalPayload {
  readonly pair: string;
  readonly network: string;
  readonly timestampMs: number;
  readonly strategyVersion: string;
  readonly regime: V4Regime | string;
  readonly regimeProbs: V4RegimeProbs;
  readonly dwellBars: number;
  readonly action: 'BUY' | 'EXIT' | 'HOLD' | string;
  readonly reason: string;
  readonly indicators: V4SignalIndicators;
  readonly sizing: V4SignalSizing;
  readonly levels: V4SignalLevels;
  readonly candlesLoaded?: number;
  readonly warmupRequired?: number;
  readonly cloudMode?: boolean;
  readonly storage?: 'sqlite' | 'supabase' | string;
  readonly estGasUsd?: number | null;
  readonly maxGasUsd?: number | null;
  readonly maxSlippageBps?: number | null;
  readonly notes?: readonly string[];
}

export interface V4PortfolioPairState {
  readonly pair: string;
  readonly network?: string;
  readonly active: boolean;
  readonly regime?: V4Regime | string | null;
  readonly entryPrice: number | null;
  readonly markPrice?: number | null;
  readonly sizeUsd?: number | null;
  readonly hardSlPrice: number | null;
  readonly chandelierStopPrice: number | null;
  readonly unrealizedPnlUsd?: number | null;
  readonly unrealizedPnlPct?: number | null;
  readonly realizedPnlUsd?: number | null;
  readonly tradesCount?: number | null;
  readonly updatedMs?: number | null;
}

export interface V4PortfolioPayload {
  readonly network: string;
  readonly mode: string;
  readonly equityUsd: number | null;
  readonly peakEquityUsd: number | null;
  readonly drawdownPct: number | null;
  readonly cashUsd: number | null;
  readonly deployedUsd: number | null;
  readonly totalPnlUsd: number | null;
  readonly totalPnlPct: number | null;
  readonly pairs: readonly V4PortfolioPairState[];
  /** Rổ signal mà worker rotation đang theo dõi (`v4_worker::rotation_universe_signals`). */
  readonly rotationUniverse?: readonly string[];
  /** Cặp execution khả dụng trên mạng hiện tại cho rổ rotation (đã dedupe, theo allowlist). */
  readonly rotationExecutionPairs?: readonly string[];
  /** Id preset mặc định của engine (`v4_basket::default_portfolio_preset().id`). */
  readonly rotationPreset?: string;
}

export interface V4BacktestRequest {
  readonly pair?: string;
  readonly pairs?: readonly string[];
  readonly bars?: number; // 100..=17520 (nến 1H) · nến 1D khi chạy xoay vòng (tối đa 1825 ≈ 5 năm)
  readonly initialCapitalUsd?: number;
  readonly targetVolPct?: number;
  readonly kellyFraction?: number;
  readonly profile?: string;
  /* ── Multi-asset rotation 1D (rotation-spec §4.2 · `crates/api/src/v4_live.rs::BacktestRequest`) ── */
  /** Id rổ cài sẵn (`CRYPTO_TECH_CORE` | `CRYPTO_TECH_EXPANDED` | `CRYPTO_4H_TREND_ONLY`); resolve `pairs` khi `pairs` rỗng. */
  readonly preset?: string;
  readonly allocationMode?: AllocationMode | string;
  readonly strategyPreset?: StrategyPreset | string;
  readonly rebalanceDays?: number;
  readonly topK?: number;
  readonly bufferK?: number;
  readonly cryptoMaxSlots?: number;
  readonly techMaxSlots?: number;
  /** 0.05..1.0 — V4.2 mặc định 0.28. */
  readonly portfolioTargetVol?: number;
  /** V4.2 vùng đệm tỷ trọng 0.0..0.5 — mặc định 0.05 (API nhận camelCase/snake_case). */
  readonly minWeightDelta?: number;
}

export interface V4BacktestMetrics {
  readonly initialUsd: number;
  readonly finalUsd: number;
  readonly totalReturnPct: number;
  readonly aprPct: number;
  readonly maxDdPct: number;
  readonly calmar: number | null;
  readonly sharpe: number | null;
  readonly profitFactor: number | null;
  /** `null` ở payload xoay vòng 1D (rebalance không phải lệnh vào/thoát nên không có tỷ lệ thắng). */
  readonly winRatePct: number | null;
  readonly tradesCount: number;
  readonly avgHoldHours: number | null;
  readonly feesPaidUsd: number;
  readonly buyHoldReturnPct: number;
  /** Chỉ có ở payload xoay vòng 1D: số kỳ rebalance. */
  readonly rebalanceCount?: number;
}

export interface V4BacktestPoint {
  readonly ts: number;
  readonly v4EquityUsd: number;
  readonly buyHoldEquityUsd: number;
  readonly drawdownPct: number;
}

export interface V4RegimeAttributionItem {
  readonly regime: V4Regime | string;
  readonly trades: number;
  readonly winRatePct: number;
  readonly netPnlUsd: number;
  readonly avgReturnPct: number;
}

export interface V4BacktestTrade {
  readonly pair?: string;
  readonly entryTime: number;
  readonly exitTime: number;
  readonly entryPx: number;
  readonly exitPx: number;
  readonly notionalUsd: number;
  readonly feeUsd: number;
  readonly gasUsd?: number;
  readonly netPnlUsd: number;
  readonly pnlPct: number;
  readonly regime?: V4Regime | string;
  readonly reason: string;
}

export interface V4BacktestPairResult {
  readonly pair: string;
  readonly bars?: number;
  readonly warmupReady?: boolean;
  readonly warmupRequired?: number;
  readonly degraded?: boolean;
  readonly sources?: readonly string[];
  readonly metrics: V4BacktestMetrics;
}

/**
 * Một chân rebalance của backtest XOAY VÒNG 1D (`mode = "rotation"`): không phải lệnh vào/thoát
 * nên KHÔNG có `exitTime`/`entryPx`/`netPnlUsd` — chỉ có chiều, danh nghĩa, chênh lệch tỷ trọng và phí.
 */
export interface V4RotationLeg {
  readonly entryTime: number;
  readonly notionalUsd: number;
  readonly feeUsd: number;
  readonly reason: string;
  readonly symbol: string;
  readonly pair?: string;
  /** `BUY` | `SELL` (chân vào/tăng tỷ trọng hoặc giảm/thoát). */
  readonly side: string;
  /** Thay đổi tỷ trọng danh mục của chân này (phân số, vd 0.25 = +25%). */
  readonly weightDelta: number;
  readonly costUsd: number;
}

/** Lợi nhuận theo từng năm UTC của backtest xoay vòng 1D (`year` là chuỗi `"2024"`, `returnPct` là %). */
export interface V4YearlyReturn {
  readonly year: string;
  readonly returnPct: number;
}

/** Một kỳ rebalance: thời điểm UTC (ms), số chân, tổng danh nghĩa quay vòng và phí của kỳ. */
export interface V4RotationRebalance {
  readonly ts: number;
  readonly tradesCount: number;
  readonly turnoverUsd: number;
  readonly costUsd: number;
}

/** API echo lại cấu hình xoay vòng đã áp dụng (sau clamp/override) để UI hiện đúng nhãn. */
export interface V4RotationConfigEcho {
  readonly topK?: number;
  readonly bufferK?: number;
  readonly rebalanceDays?: number;
  readonly cryptoMaxSlots?: number;
  readonly techMaxSlots?: number;
  readonly otherMaxSlots?: number;
  readonly portfolioTargetVol?: number;
  /** V4.2 vùng đệm tỷ trọng (phân số 0.0..0.5, vd 0.05 = 5%). */
  readonly minWeightDelta?: number;
  readonly breadthFullThreshold?: number;
  readonly breadthFloor?: number;
  readonly ddBrakeStart?: number;
  readonly ddBrakeK?: number;
  readonly ddBrakeFloor?: number;
  readonly maxPortfolioDd?: number;
  readonly costBpsPerSide?: number;
}

export interface V4BacktestPayload {
  /** `rotation` = xoay vòng 1D đa tài sản (Crypto + Tech); `single`/`portfolio` chỉ còn là shape tương thích cũ. */
  readonly mode?: 'single' | 'portfolio' | 'rotation';
  readonly pair: string;
  readonly pairs?: readonly string[];
  readonly pairResults?: readonly V4BacktestPairResult[];
  readonly bars: number;
  readonly metrics: V4BacktestMetrics;
  /** `drawdownPct` ≥ 0; `ts` là ms. Hình dạng giống nhau ở cả ba chế độ nên chart dùng chung. */
  readonly equityCurve: readonly V4BacktestPoint[];
  readonly regimeAttribution: readonly V4RegimeAttributionItem[];
  /** Lệnh 1H đã đóng (1H) HOẶC chân rebalance (xoay vòng 1D) — phân biệt bằng `'side' in leg`. */
  readonly trades: readonly (V4BacktestTrade | V4RotationLeg)[];
  readonly timeframe?: string;
  readonly candlesLoaded?: number;
  readonly warmupRequired?: number;
  readonly warmupReady?: boolean;
  readonly degraded?: boolean;
  readonly sources?: readonly string[];
  readonly notes?: readonly string[];
  /* ── Chỉ có ở payload xoay vòng 1D (`build_rotation_backtest_response`) ── */
  /** Id preset đã resolve (`null` khi request không gửi preset). */
  readonly preset?: string | null;
  readonly allocationMode?: string;
  readonly strategyPreset?: string;
  /** Mã thực tế có nến 1D (mã tải thất bại bị bỏ, kèm ghi chú trong `notes`). */
  readonly symbols?: readonly string[];
  readonly yearlyReturns?: readonly V4YearlyReturn[];
  readonly rebalances?: readonly V4RotationRebalance[];
  readonly config?: V4RotationConfigEcho;
  /** Khoảng dữ liệu 1D đã căn (ms UTC) — từ `matrix.days_ms`. */
  readonly dataStartMs?: number | null;
  readonly dataEndMs?: number | null;
  /** Mốc đầu/cuối của đường cong vốn (ms UTC, sau warm-up) — từ `result.equity_curve`. */
  readonly firstEquityTs?: number | null;
  readonly lastEquityTs?: number | null;
}

/* ══════════════════════════════════════════════════════════════════════════════════════════════
 * MULTI-ASSET ROTATION (CRYPTO + TECH) — PAIR SELECTION ADVISOR
 * (`.zcode/rotation-spec.md` §2.2/§4.2 · `crates/engine/src/v4_basket.rs` · `crates/api/src/v4_live.rs`)
 * ══════════════════════════════════════════════════════════════════════════════════════════════ */

/** Nhóm tài sản: `#[serde(rename_all = "snake_case")] enum AssetSector`. */
export type AssetSector = 'crypto' | 'tech' | 'other';

/** Điểm cấu trúc rổ của Advisor. */
export type BasketScore = 'optimal' | 'warning' | 'unbalanced';

/** Số mã theo từng nhóm (`BasketCounts`, camelCase). */
export interface BasketCounts {
  readonly crypto: number;
  readonly tech: number;
  readonly other: number;
  readonly total: number;
}

/** Một khuyến nghị có mã ổn định (`TOO_MANY_CRYPTO`, `TOO_FEW_TECH`, `CRYPTO_ONLY`, `BASKET_TOO_LARGE`, `BALANCED_BASKET`). */
export interface BasketRecommendation {
  readonly code: string;
  /** `warning` | `info` | `optimal`. */
  readonly level: string;
  readonly message: string;
}

/** Cấu hình xoay vòng Advisor gợi ý cho mọi rổ (kèm trong `/presets` và `/evaluate-basket`). */
export interface RotationConfigSuggestion {
  readonly topK: number;
  readonly bufferK: number;
  readonly cryptoMaxSlots: number;
  readonly techMaxSlots: number;
  readonly rebalanceDays: number;
  readonly portfolioTargetVol: number;
  /** V4.2 vùng đệm tỷ trọng (phân số 0.0..0.5, mặc định 0.05); server cũ có thể không trả. */
  readonly minWeightDelta?: number;
}

/** Thân của `POST /api/v4/portfolio/evaluate-basket` (gửi `{ pairs }`). */
export interface BasketEvaluation {
  readonly counts: BasketCounts;
  readonly score: BasketScore | string;
  readonly recommendations: readonly BasketRecommendation[];
  readonly suggestedConfig?: RotationConfigSuggestion;
}

export type AllocationMode = 'equal_weight' | 'rotation';
export type StrategyPreset = 'DONCHIAN_4H' | 'ROTATION_1D';

/** Một rổ cài sẵn của `GET /api/v4/portfolio/presets` (không preset nào chứa GLD/SLV). */
export interface PortfolioPreset {
  readonly id: string;
  readonly name: string;
  readonly pairs: readonly string[];
  readonly allocationMode: AllocationMode | string;
  readonly strategyPreset: StrategyPreset | string;
  readonly rebalanceDays: number;
  readonly topK: number;
  readonly bufferK: number;
  /** Khóa `snake_case` theo nhóm: `{ crypto, tech, other }`. */
  readonly sectorCaps: Readonly<Record<string, number>>;
  readonly portfolioTargetVol: number;
  /** V4.2 vùng đệm tỷ trọng (phân số 0.0..0.5, mặc định 0.05). */
  readonly minWeightDelta?: number;
  readonly summary: string;
  readonly recommended: boolean;
}

/** Thân của `GET /api/v4/portfolio/presets`. */
export interface V4PortfolioPresetsPayload {
  /** Id preset mặc định khuyến nghị (`CRYPTO_TECH_CORE`). */
  readonly default: string;
  readonly presets: readonly PortfolioPreset[];
  readonly suggestedConfig?: RotationConfigSuggestion;
}

export interface V4WfoStartRequest {
  readonly pair?: string;
  readonly bars?: number;
}

export interface V4WfoFoldResult {
  readonly foldIndex: number;
  readonly isStartTs?: number;
  readonly oosStartTs?: number;
  readonly oosEndTs?: number;
  readonly isSharpe: number | null;
  readonly oosSharpe: number | null;
  readonly oosReturnPct: number;
  readonly oosMaxDdPct: number;
  readonly tradesCount: number;
  readonly bestParams?: Readonly<Record<string, number | string>>;
}

export interface V4WfoOosPoint {
  readonly ts: number;
  readonly equityUsd: number;
  readonly drawdownPct?: number;
}

export interface V4WfoResult {
  readonly dsr: number;
  readonly oosIsSharpe: number;
  readonly profitableFoldsPct: number;
  readonly maxFoldDdPct: number;
  readonly totalFolds: number;
  readonly folds: readonly V4WfoFoldResult[];
  readonly oosEquityCurve: readonly V4WfoOosPoint[];
}

export interface V4WfoJobPayload {
  readonly jobId: string;
  readonly status: 'RUNNING' | 'COMPLETED' | 'FAILED';
  readonly progressPct: number;
  readonly elapsedMs: number;
  readonly result?: V4WfoResult | null;
  readonly error?: string | null;
}

export type OrderFsmStatus =
  | 'CREATED'
  | 'QUOTED'
  | 'APPROVED'
  | 'SIGNED'
  | 'BROADCAST'
  | 'CONFIRMING'
  | 'CONFIRMED'
  | 'FAILED'
  | 'REVERTED'
  | 'EXPIRED'
  | 'CANCELLED'
  | 'UNKNOWN';

export interface OrderFsmRow {
  readonly id: string;
  readonly clientOrderId: string;
  readonly network: string;
  readonly pair: string;
  readonly side: 'BUY' | 'EXIT' | 'SELL' | string;
  readonly status: OrderFsmStatus | string;
  readonly amountIn: string;
  readonly minAmountOut: string;
  readonly amountOut: string | null;
  readonly txHash: string | null;
  readonly txHashShort?: string | null;
  readonly explorerUrl?: string | null;
  readonly feeTier: number | null;
  readonly nonce: number | null;
  readonly lastValidBlockHeight: number | null;
  readonly errorCode: string | null;
  readonly errorMessage: string | null;
  readonly createdMs: number;
  readonly updatedMs: number;
}

export interface OrdersPayload {
  readonly orders: readonly OrderFsmRow[];
  readonly explorer?: string | null;
}
