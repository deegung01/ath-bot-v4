import { z } from 'zod';

/** MODE enum (§134). Bất kỳ giá trị khác -> reject. */
export const MODE = z.enum(['DRY_RUN', 'PAPER', 'LIVE']);
export type Mode = z.infer<typeof MODE>;

export const LIVE_CONFIRM_TOKEN = 'I_UNDERSTAND_THIS_USES_REAL_FUNDS';
export const CHAIN_ARBITRUM = 42161;

/** bps phải là số nguyên (Part H: engineering rules). */
const bps = (min: number, max: number) => z.coerce.number().int().min(min).max(max);

const usd = (min: number, max?: number) => {
  const base = z.coerce.number().min(min);
  return max === undefined ? base : base.max(max);
};

const bool = z.enum(['true', 'false']).transform((v) => v === 'true');

/** 15m bị loại bỏ từ config (Part J.2: biên độ 40 bps < sàn ~60 bps). */
export const TIMEFRAME = z.enum(['1H', '4H', '1D']);

export const rawEnvSchema = z.object({
  // --- core ---
  CHAIN_ID: z.coerce.number().int().refine((v) => v === CHAIN_ARBITRUM, 'CHAIN_ID phải là 42161 (Arbitrum One)'),
  MODE: MODE.default('DRY_RUN'),
  LIVE_CONFIRM: z.string().default(''),
  WALLET_ADDRESS: z.string().default(''),
  PRIVATE_KEY: z.string().default(''),
  RPC_URL_PRIMARY: z.string().default(''),
  RPC_URL_FALLBACK: z.string().default(''),
  UNISWAP_API_KEY: z.string().default(''),
  UNISWAP_ROUTER_VERSION: z.string().default('2.0'),
  /** Tuyen thuc thi (quyet dinh E1): local_v3 = QuoterV2 + SwapRouter02, khong dung Uniswap API. */
  ROUTE_MODE: z.enum(['local_v3', 'api']).default('local_v3'),
  /** Cac fee tier se thu khi chon pool (bps cua pool: 100 = 0,01% ...). */
  V3_FEE_TIERS_TO_TRY: z.string().default('100,500,3000'),
  UNISWAPX_ENABLED: bool.default(false),
  CROSS_CHAIN_ENABLED: bool.default(false),
  KILL_SWITCH: bool.default(false),

  // --- capital / micro ---
  MICRO_MODE_THRESHOLD_USD: usd(0).default(25),
  MIN_VIABLE_CAPITAL_USD: usd(0).default(3),
  MIN_ORDER_USD: usd(0).default(3),
  LIVE_NOTIONAL_CAP_USD: usd(0, 25).default(25),
  MAX_ACTIVE_GRID_LEVELS_MICRO: z.coerce.number().int().min(1).max(2).default(2),
  MAX_OPEN_CYCLES_MICRO: z.coerce.number().int().min(1).default(1),
  MAX_TX_PER_DAY_MICRO: z.coerce.number().int().min(1).default(6),
  MAX_GAS_SPEND_USD_PER_DAY_MICRO: usd(0).default(0.5),

  // --- gas ---
  GAS_RESERVE_TX_COUNT: z.coerce.number().int().min(1).default(6),
  GAS_RESERVE_MULTIPLIER: z.coerce.number().min(1).default(1.5),
  MAX_GAS_BPS_OF_NOTIONAL: bps(1, 10000).default(100),

  // --- approvals ---
  AUTO_APPROVE_MICRO: bool.default(false),
  APPROVAL_SOURCE: z.enum(['local']).default('local'),
  APPROVAL_CAP_USD: usd(0).default(100),
  SETUP_AMORTIZATION_TRADES: z.coerce.number().int().min(1).default(10),
  /** §59 (spec dòng 1955): gas của MỘT lệnh ERC-20 approve (đo/ước lượng ~46.000) — không hardcode trong code. */
  APPROVAL_GAS_UNITS: z.coerce.number().int().min(21_000).max(500_000).default(46_000),
  MAX_APPROVAL_COST_BPS: bps(1, 10000).default(100),

  // --- quote / execution ---
  /**
   * §49 — tuổi tối đa của quote (ms). CÓ TRẦN (P7-I mục 1, review R_H RỦI RO #1): thiếu `.max()` thì
   * `MAX_QUOTE_AGE_MS=999999999999` là **TẮT cổng `STALE_QUOTE` trong im lặng** (cùng họ lỗi F8 nhưng
   * hướng ngược — `.env` cho một giá trị mà không dòng code nào có thể từ chối). Trần theo bậc giây:
   * mặc định 5.000 ms, tối đa 60.000 ms (= 60 s).
   */
  MAX_QUOTE_AGE_MS: z.coerce.number().int().min(100).max(60_000).default(5000),
  /**
   * §49 — số lần re-quote cho MỘT intent. CÓ TRẦN (P7-I mục 2, review F6): tổng số lần thử =
   * giá trị này + 1, nên `.max(10)` chặn `maxAttempts` cực lớn (đo được: config lỗi 5.001 ⇒ 5.001 hàng
   * `intents` và ~4,16 h trước alert đầu tiên — "request storm" trá hình trần vô hạn).
   */
  MAX_REQUOTES_PER_INTENT: z.coerce.number().int().min(0).max(10).default(2),
  DEFAULT_SLIPPAGE_BPS: bps(0, 9999).default(50),
  MAX_SLIPPAGE_BPS: bps(0, 9999).default(100),
  MAX_PRICE_IMPACT_BPS: bps(0, 9999).default(50),
  /** Part D (spec dòng 5127): trần impact của lệnh PROTECTIVE_EXIT = MAX_PRICE_IMPACT_BPS x mult. */
  PROTECTIVE_PRICE_IMPACT_MULT: z.coerce.number().min(1).default(3),
  MAX_FEED_QUOTE_DEVIATION_BPS: bps(0, 9999).default(100),
  /** Part D (spec dòng 5128): trần lệch feed của lệnh PROTECTIVE_EXIT = trần cơ sở x mult ("cap x3"). */
  PROTECTIVE_FEED_DEVIATION_MULT: z.coerce.number().min(1).default(3),
  /**
   * Part D (spec dòng 5110): Exit-Readiness đòi `allowance(WETH) >= mult x expected WETH out` — spec ghi
   * **1.1** (biên 10% để chắc chắn bán được khối lượng vừa mua). `min(1)`: nhỏ hơn 1 là tự vô hiệu hoá biên.
   */
  EXIT_READINESS_WETH_MULT: z.coerce.number().min(1).default(1.1),
  QUOTE_TRIGGER_PROXIMITY_BPS: bps(0, 9999).default(15),
  /**
   * Part D (spec dòng 5128) + §49 (dòng 1776): lệnh PROTECTIVE_EXIT vượt trần nới thì **retry có backoff
   * + alert, không bỏ im lặng**. Ba biến dưới đây là chính sách backoff; số LẦN THỬ lấy từ
   * `MAX_REQUOTES_PER_INTENT` (+1 lần đầu). Không hardcode trong code (bài học B10).
   */
  /**
   * SÀN > 0 (50 ms) — P7-I mục 4 (review F7): `EXIT_RETRY_BACKOFF_MS=0` làm MỌI khoảng chờ = 0 trong khi
   * vòng retry vẫn tự nhận "có backoff" ⇒ **spam thử lại** (hàng loạt intent trong cùng một tick). Luật
   * "MAX >= BASE" được kiểm ở `load.ts` (§170 reject-at-startup), không chỉ ở mapper theo-chu-kỳ.
   */
  EXIT_RETRY_BACKOFF_MS: z.coerce.number().int().min(50).max(60_000).default(500),
  EXIT_RETRY_BACKOFF_MAX_MS: z.coerce.number().int().min(0).max(600_000).default(8000),
  EXIT_RETRY_JITTER_PCT: z.coerce.number().min(0).max(100).default(25),

  // --- economics ---
  MIN_NET_PROFIT_BPS: bps(0, 9999).default(30),
  COST_SAFETY_MULT: z.coerce.number().min(1).default(1.5),
  EXIT_COST_MARGIN_BPS: bps(0, 9999).default(10),

  // --- grid ---
  GRID_ATR_MULT: z.coerce.number().min(0).default(0.8),
  MIN_SPACING_BPS: bps(1, 9999).default(110),
  MAX_SPACING_BPS: bps(1, 9999).default(400),
  RECENTER_ATR_MULT: z.coerce.number().min(0).default(2.5),
  MIN_RECENTER_INTERVAL_MIN: z.coerce.number().int().min(0).default(60),

  // --- regime / exits ---
  TREND_ENTER_SCORE: z.coerce.number().min(0).max(100).default(70),
  TREND_EXIT_SCORE: z.coerce.number().min(0).max(100).default(55),
  RANGE_MIN_SCORE: z.coerce.number().min(0).max(100).default(45),
  MIN_REGIME_BARS: z.coerce.number().int().min(1).default(3),
  PANIC_ENTER_SCORE: z.coerce.number().min(0).max(100).default(75),
  PANIC_EXIT_SCORE: z.coerce.number().min(0).max(100).default(50),
  STOP_ATR_MULT: z.coerce.number().min(0).default(2.5),
  STOP_MIN_BPS: bps(1, 9999).default(300),
  STOP_MAX_BPS: bps(1, 9999).default(800),
  MAX_HOLD_HOURS: z.coerce.number().min(0).default(96),
  TRAIL_ATR_MULT: z.coerce.number().min(0).default(2.5),

  // --- risk (mức phẳng, dùng cho T2+) ---
  DAILY_LOSS_LIMIT_BPS: bps(1, 10000).default(300),
  DRAWDOWN_SOFT_BPS: bps(1, 10000).default(500),
  DRAWDOWN_HARD_BPS: bps(1, 10000).default(1200),
  DRAWDOWN_EMERGENCY_BPS: bps(1, 10000).default(1800),
  MAX_CONSECUTIVE_LOSSES: z.coerce.number().int().min(1).default(3),
  COOLDOWN_HOURS: z.coerce.number().int().min(0).default(12),

  // --- risk theo tier (Part J.2b) ---
  DAILY_LOSS_LIMIT_BPS_T1: bps(1, 10000).default(900),
  MAX_CONSECUTIVE_LOSSES_T1: z.coerce.number().int().min(1).default(2),
  COOLDOWN_HOURS_T1: z.coerce.number().int().min(0).default(6),
  DAILY_LOSS_LIMIT_BPS_T2: bps(1, 10000).default(300),
  MAX_CONSECUTIVE_LOSSES_T2: z.coerce.number().int().min(1).default(3),
  COOLDOWN_HOURS_T2: z.coerce.number().int().min(0).default(12),

  // --- market data ---
  PRIMARY_FEED: z.string().default('okx'),
  SECONDARY_FEED: z.string().default('kraken'),
  FEED_STALE_MS: z.coerce.number().int().min(1000).default(15000),
  FEED_DEVIATION_MAX_BPS: bps(0, 9999).default(100),

  // --- capital tiers / adaptivity (Part J) ---
  TIER_AUTO: bool.default(true),
  TIER_T1_MAX_USD: usd(0).default(25),
  TIER_T2_MAX_USD: usd(0).default(250),
  TIER_T3_MAX_USD: usd(0).default(2500),
  TIER_UPGRADE_STREAK: z.coerce.number().int().min(1).default(12),
  TIMEFRAMES_T1: z.string().default('4H'),
  TIMEFRAMES_T2: z.string().default('4H,1H'),
  TIMEFRAMES_T3: z.string().default('4H,1H'),
  TIMEFRAMES_T4: z.string().default('4H,1H,1D'),
  ROUTE_COST_DRIFT_ALERT_PCT: z.coerce.number().int().min(10).max(500).default(50),
  ROUTE_COST_DRIFT_WINDOW_TRADES: z.coerce.number().int().min(1).default(20),

  // --- local runtime (L1-L13) ---
  DATA_DIR: z.string().default('./data'),
  LOG_DIR: z.string().default('./data/logs'),
  DASHBOARD_HOST: z.string().default('127.0.0.1'),
  DASHBOARD_PORT: z.coerce.number().int().min(1).max(65535).default(8787),
  DASHBOARD_AUTH_TOKEN: z.string().default(''),
  HALT_FILE: z.string().default('./data/HALT'),
  HEARTBEAT_FILE: z.string().default('./data/heartbeat.json'),
  HEARTBEAT_MAX_AGE_MS: z.coerce.number().int().min(1000).default(90000),
  WATCHDOG_ENABLED: bool.default(true),
  WATCHDOG_RESTART_LIMIT_24H: z.coerce.number().int().min(1).default(10),
  SERVICE_AUTOSTART: bool.default(true),
  POWER_POLICY_ENFORCED: bool.default(true),
  NTP_MAX_SKEW_MS: z.coerce.number().int().min(1).default(2000),
  MIN_FREE_DISK_PCT: z.coerce.number().min(0).max(99).default(10),
  DB_WAL_CHECKPOINT_MIN: z.coerce.number().int().min(0).default(15),
  BACKUP_DIR: z.string().default('./backups'),
  BACKUP_INTERVAL_HOURS: z.coerce.number().int().min(1).max(168).default(24),
  BACKUP_KEEP: z.coerce.number().int().min(2).default(7),
  BACKUP_OFFSITE_ENCRYPTED: bool.default(false),
  ALERTS_CHANNEL: z.enum(['none', 'telegram']).default('none'),
  TELEGRAM_BOT_TOKEN: z.string().default(''),
  TELEGRAM_CHAT_ID: z.string().default(''),
  OUTBOUND_ALLOWLIST: z.string().default('rpc,uniswap_api,market_data,telegram'),
  LOCAL_NODE_ENABLED: bool.default(false),
  ANVIL_PORT: z.coerce.number().int().min(1).max(65535).default(8545)
});

export type RawEnv = z.infer<typeof rawEnvSchema>;
