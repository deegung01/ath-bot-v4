import { readFileSync, existsSync } from 'node:fs';
import { dirname, resolve, relative, isAbsolute, sep } from 'node:path';
import { rawEnvSchema, TIMEFRAME, LIVE_CONFIRM_TOKEN, CHAIN_ARBITRUM, type Mode } from './schema.js';
import type { Timeframe } from '../tiers/tier.js';

/** Lỗi cấu hình: gom TẤT CẢ vấn đề rồi mới ném (§170: reject at startup). */
export class ConfigError extends Error {
  readonly problems: readonly string[];
  constructor(problems: readonly string[]) {
    super(`Cấu hình không hợp lệ (${problems.length} vấn đề):\n  - ` + problems.join('\n  - '));
    this.name = 'ConfigError';
    this.problems = problems;
  }
}

export interface Config {
  readonly chainId: typeof CHAIN_ARBITRUM;
  readonly mode: Mode;
  readonly liveConfirm: string;
  readonly walletAddress: string;
  readonly privateKey: string;
  readonly rpcUrlPrimary: string;
  readonly rpcUrlFallback: string;
  readonly uniswapApiKey: string;
  readonly uniswapRouterVersion: string;
  readonly execution: {
    readonly routeMode: 'local_v3' | 'api';
    readonly feeTiers: readonly number[];
  };
  readonly killSwitch: boolean;
  readonly dataDir: string;
  readonly logDir: string;
  readonly dashboardHost: string;
  readonly dashboardPort: number;
  readonly dashboardAuthToken: string;
  readonly haltFile: string;
  readonly heartbeatFile: string;
  readonly heartbeatMaxAgeMs: number;
  readonly backupDir: string;
  readonly backupKeep: number;
  readonly minFreeDiskPct: number;
  readonly alertsChannel: 'none' | 'telegram';
  readonly telegramBotToken: string;
  readonly telegramChatId: string;
  readonly outboundAllowlist: readonly string[];
  readonly tier: {
    readonly auto: boolean;
    readonly t1MaxUsd: number;
    readonly t2MaxUsd: number;
    readonly t3MaxUsd: number;
    readonly upgradeStreak: number;
    readonly timeframes: Readonly<Record<'T1' | 'T2' | 'T3' | 'T4', readonly Timeframe[]>>;
  };
  readonly routeCostDrift: { readonly alertPct: number; readonly windowTrades: number };
  readonly risk: {
    readonly dailyLossLimitBps: number;
    readonly maxConsecutiveLosses: number;
    readonly cooldownHours: number;
    readonly overrides: Readonly<Record<'T1' | 'T2', {
      readonly dailyLossLimitBps: number;
      readonly maxConsecutiveLosses: number;
      readonly cooldownHours: number;
    }>>;
  };
  /**
   * §169 — TRẦN/NGƯỠNG của ĐƯỜNG CHẠY (cổng §68 + cổng kinh tế §61 + drawdown §91-93): MỘT nguồn duy nhất.
   *
   * Vì sao khối này tồn tại (P7-G): `schema.ts` đã parse 8 biến dưới đây nhưng `Config` KHÔNG có field
   * tương ứng và không nơi nào đọc lại ⇒ **operator sửa `.env` vô hiệu**, giá trị thật do tầng gọi tự
   * truyền tay (review P7 mục F3). Tên trường đặt TRÙNG tên biến env để đọc là thấy nguồn.
   */
  readonly limits: {
    /** MAX_QUOTE_AGE_MS — tuổi tối đa của quote trước khi bị coi là cũ (§49). */
    readonly maxQuoteAgeMs: number;
    /** MAX_PRICE_IMPACT_BPS — trần giá tác động cơ sở (Part D nới cho PROTECTIVE_EXIT). */
    readonly maxPriceImpactBps: number;
    /** MAX_FEED_QUOTE_DEVIATION_BPS — trần lệch feed/quote cơ sở (§114). */
    readonly maxFeedQuoteDeviationBps: number;
    /** DEFAULT_SLIPPAGE_BPS — slippage mặc định vào calldata (tham số BẢO VỆ §65, không phải chi phí). */
    readonly defaultSlippageBps: number;
    /** MAX_SLIPPAGE_BPS — trần slippage. */
    readonly maxSlippageBps: number;
    /** DRAWDOWN_SOFT_BPS / DRAWDOWN_HARD_BPS / DRAWDOWN_EMERGENCY_BPS (§91-§93). */
    readonly drawdownSoftBps: number;
    readonly drawdownHardBps: number;
    readonly drawdownEmergencyBps: number;
  };
  /** §22/§25 — dự trữ gas (`GAS_RESERVE_TX_COUNT` × 1 swap × `GAS_RESERVE_MULTIPLIER`) và ngưỡng micro-mode. */
  readonly gasReserve: {
    readonly txCount: number;
    readonly multiplier: number;
    readonly microModeThresholdUsd: number;
  };
  /** §169 + Part D — mô hình thoát của runner (`STOP_*`/`MAX_HOLD_HOURS`/`TRAIL_ATR_MULT`). */
  readonly exits: {
    readonly stopAtrMult: number;
    readonly stopMinBps: number;
    readonly stopMaxBps: number;
    readonly maxHoldHours: number;
    readonly trailAtrMult: number;
  };
  /** §169 — tham số lưới (`GRID_ATR_MULT`/`MIN_SPACING_BPS`/`MAX_SPACING_BPS`/`RECENTER_*`). */
  readonly grid: {
    readonly atrMult: number;
    readonly minSpacingBps: number;
    readonly maxSpacingBps: number;
    readonly recenterAtrMult: number;
    readonly minRecenterIntervalMin: number;
  };
  readonly economics: {
    readonly minNetProfitBps: number;
    readonly costSafetyMult: number;
    readonly exitCostMarginBps: number;
    readonly minOrderUsd: number;
    readonly minViableCapitalUsd: number;
    readonly liveNotionalCapUsd: number;
    readonly maxGasBpsOfNotional: number;
    /** Part D (spec dòng 5127): trần impact của lệnh PROTECTIVE_EXIT = MAX_PRICE_IMPACT_BPS x mult. */
    readonly protectivePriceImpactMult: number;
    /** Part D (spec dòng 5128): trần lệch feed của lệnh PROTECTIVE_EXIT = trần cơ sở x mult. */
    readonly protectiveFeedDeviationMult: number;
    /** §59 (spec dòng 1955): chi phí setup approve = gas approve / SETUP_AMORTIZATION_TRADES. */
    readonly approvalGasUnits: number;
    readonly setupAmortizationTrades: number;
    /** Part D (spec dòng 5110): biên Exit-Readiness cho allowance WETH (mặc định 1.1 = 1,1x lượng WETH ra). */
    readonly exitReadinessWethMult: number;
  };
  /**
   * §59-§60 (spec dòng 1950-1975): chính sách approve — nơi DUY NHẤT khai báo, không hardcode trong pipeline.
   *  - `autoApproveMicro=false` (mặc định) ⇒ bot KHÔNG tự gửi approve, trả `APPROVAL_REQUIRED` (§59).
   *  - `maxApprovalCostBps` = trần `approvalGasUsd / deployableCapitalUsd` khi ĐƯỢC phép tự gửi (§59).
   *  - `capUsd` = TRẦN (ceiling) cho lượng approve §60: `cap(token) = clamp(5 x deployable,
   *    10 x MIN_ORDER_USD, APPROVAL_CAP_USD)`, quy ra đơn vị token và làm tròn LÊN — tầng dựng ports (P7)
   *    tính ra `approveCapRaw`; ở đây chỉ khai để biến cấu hình KHÔNG bị chết.
   */
  readonly approvals: {
    readonly autoApproveMicro: boolean;
    readonly capUsd: number;
    readonly maxApprovalCostBps: number;
  };
  /**
   * Part D (spec dòng 5128) + §49 (dòng 1776): chính sách retry/backoff cho lệnh thoát bảo vệ.
   * Đây là chỗ DUY NHẤT khai báo số lần thử và khoảng chờ — code không hardcode.
   */
  readonly exitRetry: {
    readonly maxRequotesPerIntent: number;
    readonly backoffMs: number;
    readonly backoffMaxMs: number;
    readonly jitterPct: number;
  };
  readonly raw: Readonly<Record<string, string>>;
}

const LOOPBACK = new Set(['127.0.0.1', '::1', 'localhost']);
/** Thư mục đồng bộ / mạng: SQLite trên đó có thể hỏng (L2, §119). */
const SYNC_MARKERS = ['onedrive', 'dropbox', 'google drive', 'googledrive', 'icloud'];
const ALLOWED_EGRESS = new Set(['rpc', 'uniswap_api', 'market_data', 'telegram']);
const PRIVATE_KEY_RE = /^0x[0-9a-fA-F]{64}$/;
const ADDRESS_RE = /^0x[0-9a-fA-F]{40}$/;

function looksNetworked(p: string): string | null {
  if (p.startsWith('\\\\') || p.startsWith('//')) return 'đường dẫn UNC/mạng';
  const lower = p.toLowerCase();
  for (const m of SYNC_MARKERS) if (lower.includes(m)) return `thư mục đồng bộ (${m})`;
  return null;
}

function isInside(child: string, parent: string): boolean {
  const c = resolve(child) + sep;
  const p = resolve(parent) + sep;
  return c.startsWith(p);
}

/** Đọc .env thành map thô. Không throw nếu thiếu file (dùng process.env). */
export function readRawEnv(envPath?: string, base?: Readonly<Record<string, string>>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const [k, v] of Object.entries(base ?? process.env)) if (typeof v === 'string') out[k] = v;
  if (envPath && existsSync(envPath)) {
    for (const line of readFileSync(envPath, 'utf8').split(/\r?\n/)) {
      const s = line.trim();
      if (!s || s.startsWith('#')) continue;
      const i = s.indexOf('=');
      if (i < 1) continue;
      const key = s.slice(0, i).trim();
      let val = s.slice(i + 1).trim();
      const hash = val.indexOf(' #');
      if (hash >= 0) val = val.slice(0, hash).trim();
      out[key] = val;
    }
  }
  return out;
}

function parseTimeframes(raw: string, tier: string, problems: string[]): Timeframe[] {
  const parts = raw.split(',').map((s) => s.trim()).filter(Boolean);
  if (parts.length === 0) {
    problems.push(`TIMEFRAMES_${tier} rỗng (mỗi tier phải có ít nhất 1 khung)`);
    return [];
  }
  const out: Timeframe[] = [];
  for (const p of parts) {
    if (p === '15m') {
      problems.push(`TIMEFRAMES_${tier} chứa 15m: bị loại bỏ vì biên độ 40 bps < sàn ~60 bps (Part J.2)`);
      continue;
    }
    const parsed = TIMEFRAME.safeParse(p);
    if (!parsed.success) {
      problems.push(`TIMEFRAMES_${tier}: khung không hợp lệ "${p}" (chỉ nhận 1H, 4H, 1D)`);
      continue;
    }
    out.push(parsed.data);
  }
  return out;
}

export interface LoadOptions {
  readonly envPath?: string;
  readonly allowlistPath?: string;
  /** Nguồn env tường minh (dùng cho test); mặc định là process.env rồi phủ file .env. */
  readonly baseEnv?: Readonly<Record<string, string>>;
}

/**
 * Nạp + kiểm tra cấu hình. Ném ConfigError nếu bất kỳ luật §170 nào vi phạm.
 * Không tự bịa giá trị thiếu: các biến bắt buộc tuỳ theo MODE.
 */
export function loadConfig(opts: LoadOptions = {}): Config {
  const raw = readRawEnv(opts.envPath, opts.baseEnv);
  const problems: string[] = [];

  const parsed = rawEnvSchema.safeParse(raw);
  if (!parsed.success) {
    for (const issue of parsed.error.issues) {
      problems.push(`[${issue.path.join('.') || 'env'}] ${issue.message}`);
    }
    throw new ConfigError(problems);
  }
  const e = parsed.data;

  // --- §170: luật liên trường ---
  if (e.UNISWAPX_ENABLED) problems.push('UNISWAPX_ENABLED=true: không hỗ trợ (D4)');
  if (e.CROSS_CHAIN_ENABLED) problems.push('CROSS_CHAIN_ENABLED=true: không hỗ trợ (D3)');
  if (e.MIN_ORDER_USD < e.MIN_VIABLE_CAPITAL_USD) {
    problems.push(`MIN_ORDER_USD (${e.MIN_ORDER_USD}) < MIN_VIABLE_CAPITAL_USD (${e.MIN_VIABLE_CAPITAL_USD})`);
  }
  if (e.MIN_SPACING_BPS >= e.MAX_SPACING_BPS) problems.push('MIN_SPACING_BPS phải nhỏ hơn MAX_SPACING_BPS');
  if (e.STOP_MIN_BPS > e.STOP_MAX_BPS) problems.push('STOP_MIN_BPS phải <= STOP_MAX_BPS');
  // P7-I mục 4 (review F7): luật "trần backoff >= sàn backoff" trước đây CHỈ nằm ở mapper chạy-theo-chu-kỳ
  // (`pipelineConfig.ts`) ⇒ `.env` lệch (vd `EXIT_RETRY_BACKOFF_MS=1000`, `..._MAX_MS=500`) QUA được lúc
  // khởi động rồi nổ `PipelineConfigError` ở chu kỳ ĐẦU TIÊN — trái §170 "reject at startup".
  if (e.EXIT_RETRY_BACKOFF_MAX_MS < e.EXIT_RETRY_BACKOFF_MS) {
    problems.push(
      `EXIT_RETRY_BACKOFF_MAX_MS (${e.EXIT_RETRY_BACKOFF_MAX_MS}) < EXIT_RETRY_BACKOFF_MS (${e.EXIT_RETRY_BACKOFF_MS}): trần backoff phải >= sàn (§49/§170)`
    );
  }
  if (e.HEARTBEAT_MAX_AGE_MS < e.FEED_STALE_MS) {
    problems.push('HEARTBEAT_MAX_AGE_MS < FEED_STALE_MS: watchdog sẽ restart tiến trình khoẻ mạnh');
  }
  if (e.MIN_FREE_DISK_PCT <= 0) problems.push('MIN_FREE_DISK_PCT phải > 0');

  if (!LOOPBACK.has(e.DASHBOARD_HOST.toLowerCase())) {
    problems.push(`DASHBOARD_HOST="${e.DASHBOARD_HOST}" không phải loopback: chỉ cho phép 127.0.0.1/::1/localhost (L5)`);
  }
  const dataNet = looksNetworked(e.DATA_DIR);
  if (dataNet) problems.push(`DATA_DIR nằm trên ${dataNet}: SQLite có thể hỏng (L2, §119)`);
  const backupNet = looksNetworked(e.BACKUP_DIR);
  if (backupNet) problems.push(`BACKUP_DIR nằm trên ${backupNet} (L9)`);
  if (isInside(e.BACKUP_DIR, e.DATA_DIR)) problems.push('BACKUP_DIR nằm trong DATA_DIR: backup sẽ bị sao chép lẫn nhau (L9)');
  if (e.BACKUP_OFFSITE_ENCRYPTED) {
    problems.push('BACKUP_OFFSITE_ENCRYPTED=true trái quyết định OD2 (không có bản sao rời khỏi máy)');
  }
  if (e.ALERTS_CHANNEL === 'telegram' && (!e.TELEGRAM_BOT_TOKEN || !e.TELEGRAM_CHAT_ID)) {
    problems.push('ALERTS_CHANNEL=telegram nhưng thiếu TELEGRAM_BOT_TOKEN/TELEGRAM_CHAT_ID');
  }

  // --- tầng + khung (Part J) ---
  if (!(e.TIER_T1_MAX_USD < e.TIER_T2_MAX_USD && e.TIER_T2_MAX_USD < e.TIER_T3_MAX_USD)) {
    problems.push(`Ngưỡng tier phải tăng nghiêm ngặt: T1(${e.TIER_T1_MAX_USD}) < T2(${e.TIER_T2_MAX_USD}) < T3(${e.TIER_T3_MAX_USD})`);
  }
  const timeframes = {
    T1: parseTimeframes(e.TIMEFRAMES_T1, 'T1', problems),
    T2: parseTimeframes(e.TIMEFRAMES_T2, 'T2', problems),
    T3: parseTimeframes(e.TIMEFRAMES_T3, 'T3', problems),
    T4: parseTimeframes(e.TIMEFRAMES_T4, 'T4', problems)
  } as const;
  // Part J.2b: hạn mức tính theo bps ĐƯỢC PHÉP lớn hơn ở tier nhỏ (vì chi phí cố định chia cho vốn nhỏ),
  // nhưng PHƠI NHIỄM USD phải không giảm khi vốn tăng. Đây mới là bất biến có ý nghĩa.
  const exposureUsd = (bpsValue: number, capUsd: number) => (bpsValue / 10000) * capUsd;
  const expT1 = exposureUsd(e.DAILY_LOSS_LIMIT_BPS_T1, e.TIER_T1_MAX_USD);
  const expT2 = exposureUsd(e.DAILY_LOSS_LIMIT_BPS_T2, e.TIER_T2_MAX_USD);
  const expT3 = exposureUsd(e.DAILY_LOSS_LIMIT_BPS, e.TIER_T3_MAX_USD);
  if (!(expT1 <= expT2 && expT2 <= expT3)) {
    problems.push(
      `Phơi nhiễm lỗ ngày theo USD phải KHÔNG GIẢM khi vốn tăng: T1 $${expT1.toFixed(2)} -> T2 $${expT2.toFixed(2)} -> T3 $${expT3.toFixed(2)} (Part J.2b)`
    );
  }

  // --- egress allowlist (L4) ---
  const allow = e.OUTBOUND_ALLOWLIST.split(',').map((s) => s.trim()).filter(Boolean);
  for (const a of allow) if (!ALLOWED_EGRESS.has(a)) problems.push(`OUTBOUND_ALLOWLIST có mục lạ "${a}" (chỉ nhận: ${[...ALLOWED_EGRESS].join(', ')})`);

  // --- định dạng ví/khoá ---
  const walletOk = e.WALLET_ADDRESS === '' || ADDRESS_RE.test(e.WALLET_ADDRESS);
  if (!walletOk) problems.push('WALLET_ADDRESS không đúng định dạng 0x + 40 hex');
  if (e.PRIVATE_KEY !== '' && !PRIVATE_KEY_RE.test(e.PRIVATE_KEY)) {
    problems.push('PRIVATE_KEY không đúng định dạng 0x + 64 hex (khoá secp256k1)');
  }

  // --- theo MODE ---
  if (e.MODE === 'LIVE') {
    if (e.LIVE_CONFIRM !== LIVE_CONFIRM_TOKEN) problems.push(`MODE=LIVE cần LIVE_CONFIRM=${LIVE_CONFIRM_TOKEN}`);
    if (!e.WALLET_ADDRESS) problems.push('MODE=LIVE cần WALLET_ADDRESS');
    if (!e.PRIVATE_KEY) problems.push('MODE=LIVE cần PRIVATE_KEY');
  }
  if (e.MODE !== 'DRY_RUN') {
    if (!e.DASHBOARD_AUTH_TOKEN) problems.push(`MODE=${e.MODE} cần DASHBOARD_AUTH_TOKEN (nếu dashboard/API được bật)`);
    if (!e.RPC_URL_PRIMARY) problems.push(`MODE=${e.MODE} cần RPC_URL_PRIMARY`);
  }

  // --- allowlist phải chứa phiên bản router đang dùng (§170, Part G) ---
  const allowlistPath = opts.allowlistPath ?? resolve(dirname(opts.envPath ?? '.'), 'config/allowlist.arbitrum.json');
  if (existsSync(allowlistPath)) {
    try {
      const al = JSON.parse(readFileSync(allowlistPath, 'utf8')) as {
        chainId?: number;
        routers?: Record<string, string>;
        routersV3?: Record<string, string>;
        quoterV2?: string;
      };
      if (al.chainId !== e.CHAIN_ID) problems.push(`allowlist.chainId (${al.chainId}) khác CHAIN_ID (${e.CHAIN_ID})`);
      if (al.routers && !(e.UNISWAP_ROUTER_VERSION in al.routers)) {
        problems.push(`UNISWAP_ROUTER_VERSION=${e.UNISWAP_ROUTER_VERSION} không có trong allowlist (${Object.keys(al.routers).join(', ')})`);
      }
      if (e.ROUTE_MODE === 'local_v3') {
        if (!al.quoterV2) problems.push('ROUTE_MODE=local_v3 cần allowlist.quoterV2 (địa chỉ QuoterV2)');
        if (!al.routersV3 || !al.routersV3['swapRouter02']) {
          problems.push('ROUTE_MODE=local_v3 cần allowlist.routersV3.swapRouter02 (đích broadcast)');
        }
      }
    } catch (err) {
      problems.push(`Không đọc được allowlist ${allowlistPath}: ${(err as Error).message}`);
    }
  } else if (e.MODE !== 'DRY_RUN') {
    problems.push(`Không tìm thấy allowlist: ${allowlistPath}`);
  }

  // --- tuyen thuc thi (quyết định E1) ---
  const feeTiers: number[] = [];
  for (const part of e.V3_FEE_TIERS_TO_TRY.split(',').map((s) => s.trim()).filter(Boolean)) {
    const n = Number(part);
    if (![100, 500, 3000, 10000].includes(n)) {
      problems.push(`V3_FEE_TIERS_TO_TRY có fee tier lạ "${part}" (chỉ nhận 100/500/3000/10000)`);
      continue;
    }
    feeTiers.push(n);
  }
  if (feeTiers.length === 0) problems.push('V3_FEE_TIERS_TO_TRY rỗng: không có pool nào để thử');
  if (e.ROUTE_MODE === 'api' && !e.UNISWAP_API_KEY && e.MODE !== 'DRY_RUN') {
    problems.push('ROUTE_MODE=api cần UNISWAP_API_KEY');
  }

  if (problems.length > 0) throw new ConfigError(problems);

  const rawStrings: Record<string, string> = {};
  for (const [k, v] of Object.entries(raw)) if (typeof v === 'string') rawStrings[k] = v;

  return {
    chainId: CHAIN_ARBITRUM,
    mode: e.MODE,
    liveConfirm: e.LIVE_CONFIRM,
    walletAddress: e.WALLET_ADDRESS,
    privateKey: e.PRIVATE_KEY,
    rpcUrlPrimary: e.RPC_URL_PRIMARY,
    rpcUrlFallback: e.RPC_URL_FALLBACK,
    uniswapApiKey: e.UNISWAP_API_KEY,
    uniswapRouterVersion: e.UNISWAP_ROUTER_VERSION,
    execution: { routeMode: e.ROUTE_MODE, feeTiers },
    killSwitch: e.KILL_SWITCH,
    dataDir: isAbsolute(e.DATA_DIR) ? e.DATA_DIR : resolve(e.DATA_DIR),
    logDir: isAbsolute(e.LOG_DIR) ? e.LOG_DIR : resolve(e.LOG_DIR),
    dashboardHost: e.DASHBOARD_HOST,
    dashboardPort: e.DASHBOARD_PORT,
    dashboardAuthToken: e.DASHBOARD_AUTH_TOKEN,
    haltFile: isAbsolute(e.HALT_FILE) ? e.HALT_FILE : resolve(e.HALT_FILE),
    heartbeatFile: isAbsolute(e.HEARTBEAT_FILE) ? e.HEARTBEAT_FILE : resolve(e.HEARTBEAT_FILE),
    heartbeatMaxAgeMs: e.HEARTBEAT_MAX_AGE_MS,
    backupDir: isAbsolute(e.BACKUP_DIR) ? e.BACKUP_DIR : resolve(e.BACKUP_DIR),
    backupKeep: e.BACKUP_KEEP,
    minFreeDiskPct: e.MIN_FREE_DISK_PCT,
    alertsChannel: e.ALERTS_CHANNEL,
    telegramBotToken: e.TELEGRAM_BOT_TOKEN,
    telegramChatId: e.TELEGRAM_CHAT_ID,
    outboundAllowlist: allow,
    tier: {
      auto: e.TIER_AUTO,
      t1MaxUsd: e.TIER_T1_MAX_USD,
      t2MaxUsd: e.TIER_T2_MAX_USD,
      t3MaxUsd: e.TIER_T3_MAX_USD,
      upgradeStreak: e.TIER_UPGRADE_STREAK,
      timeframes
    },
    routeCostDrift: { alertPct: e.ROUTE_COST_DRIFT_ALERT_PCT, windowTrades: e.ROUTE_COST_DRIFT_WINDOW_TRADES },
    risk: {
      dailyLossLimitBps: e.DAILY_LOSS_LIMIT_BPS,
      maxConsecutiveLosses: e.MAX_CONSECUTIVE_LOSSES,
      cooldownHours: e.COOLDOWN_HOURS,
      overrides: {
        T1: { dailyLossLimitBps: e.DAILY_LOSS_LIMIT_BPS_T1, maxConsecutiveLosses: e.MAX_CONSECUTIVE_LOSSES_T1, cooldownHours: e.COOLDOWN_HOURS_T1 },
        T2: { dailyLossLimitBps: e.DAILY_LOSS_LIMIT_BPS_T2, maxConsecutiveLosses: e.MAX_CONSECUTIVE_LOSSES_T2, cooldownHours: e.COOLDOWN_HOURS_T2 }
      }
    },
    // P7-G (§169 "một nguồn"): 8 trần/ngưỡng dưới đây TRƯỚC ĐÂY bị parse rồi vứt ⇒ operator sửa `.env`
    // vô hiệu. Nay chúng nằm trong `Config` và được `src/runner/paperRunner.ts` TIÊU THỤ (đi vào pipeline).
    limits: {
      maxQuoteAgeMs: e.MAX_QUOTE_AGE_MS,
      maxPriceImpactBps: e.MAX_PRICE_IMPACT_BPS,
      maxFeedQuoteDeviationBps: e.MAX_FEED_QUOTE_DEVIATION_BPS,
      defaultSlippageBps: e.DEFAULT_SLIPPAGE_BPS,
      maxSlippageBps: e.MAX_SLIPPAGE_BPS,
      drawdownSoftBps: e.DRAWDOWN_SOFT_BPS,
      drawdownHardBps: e.DRAWDOWN_HARD_BPS,
      drawdownEmergencyBps: e.DRAWDOWN_EMERGENCY_BPS
    },
    gasReserve: {
      txCount: e.GAS_RESERVE_TX_COUNT,
      multiplier: e.GAS_RESERVE_MULTIPLIER,
      microModeThresholdUsd: e.MICRO_MODE_THRESHOLD_USD
    },
    exits: {
      stopAtrMult: e.STOP_ATR_MULT,
      stopMinBps: e.STOP_MIN_BPS,
      stopMaxBps: e.STOP_MAX_BPS,
      maxHoldHours: e.MAX_HOLD_HOURS,
      trailAtrMult: e.TRAIL_ATR_MULT
    },
    grid: {
      atrMult: e.GRID_ATR_MULT,
      minSpacingBps: e.MIN_SPACING_BPS,
      maxSpacingBps: e.MAX_SPACING_BPS,
      recenterAtrMult: e.RECENTER_ATR_MULT,
      minRecenterIntervalMin: e.MIN_RECENTER_INTERVAL_MIN
    },
    economics: {
      minNetProfitBps: e.MIN_NET_PROFIT_BPS,
      costSafetyMult: e.COST_SAFETY_MULT,
      exitCostMarginBps: e.EXIT_COST_MARGIN_BPS,
      minOrderUsd: e.MIN_ORDER_USD,
      minViableCapitalUsd: e.MIN_VIABLE_CAPITAL_USD,
      liveNotionalCapUsd: e.LIVE_NOTIONAL_CAP_USD,
      maxGasBpsOfNotional: e.MAX_GAS_BPS_OF_NOTIONAL,
      protectivePriceImpactMult: e.PROTECTIVE_PRICE_IMPACT_MULT,
      protectiveFeedDeviationMult: e.PROTECTIVE_FEED_DEVIATION_MULT,
      approvalGasUnits: e.APPROVAL_GAS_UNITS,
      setupAmortizationTrades: e.SETUP_AMORTIZATION_TRADES,
      exitReadinessWethMult: e.EXIT_READINESS_WETH_MULT
    },
    approvals: {
      autoApproveMicro: e.AUTO_APPROVE_MICRO,
      capUsd: e.APPROVAL_CAP_USD,
      maxApprovalCostBps: e.MAX_APPROVAL_COST_BPS
    },
    exitRetry: {
      maxRequotesPerIntent: e.MAX_REQUOTES_PER_INTENT,
      backoffMs: e.EXIT_RETRY_BACKOFF_MS,
      backoffMaxMs: e.EXIT_RETRY_BACKOFF_MAX_MS,
      jitterPct: e.EXIT_RETRY_JITTER_PCT
    },
    raw: rawStrings
  };
}

/** Đường dẫn tương đối để log gọn. */
export const rel = (p: string): string => relative(process.cwd(), p) || '.';
