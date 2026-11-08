/**
 * P8-1 — Kiểu dữ liệu của dashboard/API JSON. Tách riêng để `status.ts` (thuần) và `server.ts`
 * (HTTP) nói cùng một ngôn ngữ, và để test khoá được HÌNH DẠNG payload (§107 + §166).
 */
import type { Tier, Timeframe } from '../tiers/tier.js';

/** Một nến ĐÃ ĐÓNG, đã quy `time` về GIÂY (đơn vị Lightweight Charts yêu cầu). */
export interface CandlePoint {
  readonly time: number;
  readonly open: number;
  readonly high: number;
  readonly low: number;
  readonly close: number;
  readonly volume: number;
}

/** `/api/candles` — nến ĐÃ ĐÓNG 2 nguồn qua `fetchConsensusCandles`, kèm cờ suy giảm (§114). */
export interface CandlesPayload {
  readonly timeframe: Timeframe;
  readonly requestedBars: number;
  /** Nguồn nào thực sự trả dữ liệu (`okx`, `kraken`) — thiếu nguồn là suy giảm, không im lặng. */
  readonly sources: readonly string[];
  readonly degraded: boolean;
  readonly comparison: { readonly compared: number; readonly unmatched: number; readonly maxDeviationBps: number } | null;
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

/** `/api/decisions` — mã §108 gần nhất + bảng đếm của lượt chạy gần nhất. */
export interface DecisionsPayload {
  readonly source: string;
  /** Lý do khi báo cáo chưa có/không đọc được (null = đọc được). */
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

/**
 * Một vòng lệnh ĐÃ ĐÓNG (suy từ `cycles`: có `closedMs`) — KÈM các VẾ đã khớp của nó (§4).
 *
 * Ba trường mới là TUỲ CHỌN ở tầng kiểu vì đường đọc CŨ (`readDbSnapshot` của `/api/cycles`) không
 * tính chúng; `/api/trades` LUÔN trả đủ cả ba (Rust và oracle TS ra cùng kết quả).
 */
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
  readonly total: number;
  readonly codes: Readonly<Record<string, number>>;
  readonly atMs: number | null;
  readonly runId: string | null;
}

/** Chỉ báo HOST (§107 "Local runtime" + §166 khối v5.1-R3). null = CHƯA đọc được (xem `note`). */
export interface HostIndicators {
  /**
   * NHÂN BOT còn sống hay không, SUY TỪ file nhịp tim (`HEARTBEAT_FILE`): tuổi nhịp tim ≤
   * `HEARTBEAT_MAX_AGE_MS` ⇒ `true`, cũ hơn ⇒ `false`, KHÔNG có file ⇒ `null` (không có nguồn ⇒
   * không bịa `true`). `uptimeMs` là tuổi của tiến trình DASHBOARD (nguồn duy nhất đo được tại đây).
   */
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

/** Thân của `/api/status`. Mọi chỉ báo §166 phải có mặt ở đây (dù giá trị `null`). */
export interface DashboardStatus {
  readonly generatedAtMs: number;
  /** §166 `LIVE / PAPER / DRY` — lấy từ `Config.mode` (nguồn thẩm quyền), không đoán từ log. */
  readonly mode: string;
  /** §166 `LOCAL`: khẳng định MODE chạy trên CHÍNH máy này (dashboard chỉ loopback). */
  readonly local: true;
  readonly tier: Tier | null;
  /** §107 "Equity": sổ ẢO (báo cáo lượt PAPER gần nhất). */
  readonly equityUsd: number | null;
  /** §107 "Deployable capital" — đọc từ VÍ read-only (chain). */
  readonly deployableUsd: number | null;
  /** §166 `GAS_READY / GAS_STARVED`. */
  readonly gasReady: boolean | null;
  readonly gasReason: string | null;
  readonly gasReserveUsd: number | null;
  /** §166 `MICRO_MODE`. */
  readonly microMode: boolean | null;
  readonly ethUsd: number | null;
  readonly feedAgeMs: number | null;
  readonly feedSources: readonly string[] | null;
  /** §166 `QUOTE_AGE` (ms). null = chưa có quote trong tiến trình này (KHÔNG gán 0). */
  readonly quoteAgeMs: number | null;
  /** §114 `degraded` (feed 1 nguồn / lệch quá trần). */
  readonly degraded: boolean | null;
  /** Số chu kỳ đã CỐ GHI ra chain trong lượt chạy gần nhất (§134: ở PAPER phải = 0). */
  readonly broadcasts: number | null;
  /** §166 `RISK_STATE`. */
  readonly riskState: string;
  /** §166 `CIRCUIT_BREAKER`. */
  readonly circuitBreaker: string;
  /** §166 `ROUTING` — phải đọc `CLASSIC` (E1). */
  readonly routing: string;
  /** §166 `APPROVAL_STATE` (cả hai allowance). */
  readonly approvalState: string;
  /**
   * §166 `PENDING_TX`. `null` khi KHÔNG đọc được SQLite (không xác minh được ⇒ không báo "không có tx
   * pending" — W2 lượt P8-4); `false` chỉ khi DB đọc được và thật sự không có tx chờ.
   */
  readonly pendingTx: boolean | null;
  readonly pendingTxCount: number;
  readonly alerts: {
    readonly total: number;
    readonly codes: Readonly<Record<string, number>>;
    readonly atMs: number | null;
  };
  /** Sổ ảo theo báo cáo (§107 PnL). null khi chưa có báo cáo. */
  readonly ledger: {
    readonly initialEquityUsd: number | null;
    readonly finalEquityUsd: number | null;
    readonly trades: number | null;
    readonly wins: number | null;
    readonly losses: number | null;
  } | null;
  readonly host: HostIndicators;
  /** Tên nguồn -> mô tả ngắn (KHÔNG chứa bí mật/URL). */
  readonly sources: Readonly<Record<string, string>>;
  /** Lý do của MỌI trường đang `null` — không nhánh im lặng (§108 tinh thần). */
  readonly notes: readonly string[];
}

/* ══════════════════════════════════════════════════════════════════════════════════════════════
 * P8-5 — KHỐI THEO SPEC 10 MỤC (`build/p9/DASHBOARD_SPEC.md`): độ trễ · pool · giá 2 nguồn ·
 * KL24h · TVL/thanh khoản · chi tiết swap · sổ lệnh kiểu MetaMask.
 *
 * Luật chung của khối: giá trị không đo được ⇒ `null` + `reason`/`note` (KHÔNG bịa `0`).
 * ══════════════════════════════════════════════════════════════════════════════════════════════ */

/** §1 — MỘT kênh độ trễ. `ms = null` ⇒ `reason` nói vì sao (kể cả "đo được 0 ms": xem `market.ts`). */
export interface LatencyReading {
  readonly ms: number | null;
  readonly reason: string | null;
}

/** §1 — độ trễ từng kênh + tuổi QUOTE (hai thứ KHÁC nhau: §12 / `STALE_QUOTE`). */
export interface LatencyPayload {
  readonly measuredAtMs: number;
  /** (a) `eth_call` gần nhất (đọc factory `getPool`) — mẫu đo được, không phải trung bình. */
  readonly rpc: LatencyReading;
  /** (b) feed OKX (một lần lấy ticker). */
  readonly okx: LatencyReading;
  /** (c) feed Kraken (một lần lấy ticker). */
  readonly kraken: LatencyReading;
  /** (d) cả vòng `quote → mô phỏng` của một lệnh thăm dò. */
  readonly quoteSim: LatencyReading;
  /** Tuổi QUOTE (ms) — thứ cổng `STALE_QUOTE` dùng; KHÁC độ trễ ở trên. */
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
  /** `liquidity()` của pool (chuỗi thập phân; bigint không đi thẳng vào JSON). */
  readonly liquidity: string | null;
  readonly amountOut: string | null;
  readonly gasEstimate: string | null;
  readonly ticksCrossed: number | null;
  readonly execPrice: string | null;
  /** `amountOut` TRỪ chi phí gas — chính là khoá mà `pickBestQuoteNet` sắp xếp. */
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
  /** Trần lệch 2 nguồn (`MAX_FEED_QUOTE_DEVIATION_BPS`) — để thấy còn bao xa mới bị cổng chặn. */
  readonly capBps: number;
  /** Lệch TUYỆT ĐỐI giữa 2 nguồn (bps). */
  readonly deviationBps: number | null;
  /** `true` = 2 nguồn đồng thuận trong trần; `null` = không đủ 2 nguồn để kết luận. */
  readonly agreed: boolean | null;
  readonly perSource: readonly SourcePrice[];
  /** §9 — giá POOL (giá thực thi được) đặt cạnh giá tham chiếu + chênh lệch bps. */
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
  /** Nhãn bắt buộc của spec: `TVL/thanh khoản pool (spot)`. */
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
  /** Độ sâu quanh giá hiện tại = trượt giá (bps) của lệnh cỡ đang thăm dò. */
  readonly depth: {
    readonly notionalUsd: number | null;
    readonly impactBps: number | null;
    readonly definition: string;
  };
  /** NỢ đã ghi: số kiểu perp (OI/funding) cần nguồn thứ ba NGOÀI allowlist ⇒ chờ chủ dự án duyệt. */
  readonly perpNote: string;
  readonly source: string;
  readonly notes: readonly string[];
}

/** §10 — bảng chi tiết MỘT lệnh swap, mọi con số có nhãn + nguồn. */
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
  /** §61/§63 — tên MÔ HÌNH CHI PHÍ DUY NHẤT đã dùng (không đếm trùng). */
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
  /** Mã §108 của ý định (từ `intents.state`). */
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
  /** PnL RÒNG của vòng lệnh (§61 `netPnlUsd`), ghi trên cả hai vế — nguồn: bảng `trades` (§4). */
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
