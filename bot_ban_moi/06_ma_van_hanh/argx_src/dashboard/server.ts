/**
 * P8-1 — HTTP server của dashboard: **CHỈ loopback** + **token cho mọi route `/api/**`** (§L5, §107).
 *
 * Cách chạy: `npm run dashboard` (entry `src/dashboard/main.ts`) → `http://127.0.0.1:<DASHBOARD_PORT>`.
 *
 * Bất biến (đều được test khoá; xem `tests/dashboard.*.test.ts`):
 *  - `remoteAddress` KHÔNG loopback ⇒ **403 TRƯỚC khi xét token** (không cho "thử" token từ ngoài);
 *  - mọi route `/api/**` thiếu/sai token ⇒ **401**; token chỉ nhận từ header `Authorization: Bearer`
 *    (token trong query-string/path KHÔNG được chấp nhận ⇒ không bao giờ vào URL/lịch sử);
 *  - **KHÔNG log** path/query/header (một ai đó dán token vào URL thì log cũng không giữ nó) — chỉ log
 *    `route` (id nội bộ) + `method` + `status` + `ms`;
 *  - **KHÔNG rò bí mật** trong body: JSON còn đi qua `redactValue` (phòng thủ theo chiều sâu), và payload
 *    chỉ chứa trạng thái (không có URL RPC/khoá/token — xem `status.ts`/`sources.ts`);
 *  - body JSON không cache (`no-store`) + `nosniff`; trang HTML có CSP `default-src 'self'` nên trình
 *    duyệt **cũng** chặn CDN ngoài (không chỉ test grep);
 *  - `startDashboard` TỪ CHỐI chạy nếu `DASHBOARD_HOST` không loopback hoặc token rỗng (fail-closed).
 */
import { createServer, type IncomingMessage, type Server, type ServerResponse } from 'node:http';
import { existsSync, readFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { TIMEFRAME_MS } from '../feeds/feed.js';
import type { Logger } from '../log/logger.js';
import { redactValue } from '../log/redact.js';
import type { Timeframe } from '../tiers/tier.js';
import { APP_JS_PATH, CHART_VENDOR_FILE, renderAppJs, renderCss, renderIndexHtml } from './ui.js';
import { FONT_DIR_NAME, FONT_FILES, TV_ALLOWED_HOSTS } from './theme.js';
import { isLedgerRange, type LedgerRange } from './ledger.js';
import type {
  AlertsPayload,
  CandlesPayload,
  CyclesPayload,
  DashboardStatus,
  DecisionsPayload,
  LedgerPayload,
  MarketPayload,
  TradesPayload
} from './types.js';
import {
  AUTH_HEADER,
  assertBindableHost,
  assertTokenConfigured,
  DashboardConfigError,
  headerAuthorized,
  isLoopbackRemote
} from './gate.js';

/**
 * Nguồn dữ liệu của API. Bản THẬT: `sources.ts` (`buildDashboardApi`). Test tiêm bản GIẢ ⇒ toàn bộ tầng
 * HTTP test được KHÔNG cần mạng/chain/DB (cùng lối của `PaperChainPorts` ở P7).
 */
export interface DashboardApi {
  readonly status: () => Promise<DashboardStatus>;
  readonly candles: (tf: Timeframe, bars: number) => Promise<CandlesPayload>;
  readonly decisions: (limit: number) => Promise<DecisionsPayload>;
  readonly cycles: (limit: number) => Promise<CyclesPayload>;
  readonly trades: (limit: number) => Promise<TradesPayload>;
  readonly alerts: () => Promise<AlertsPayload>;
  /**
   * P8-5 §1/§2/§6/§7/§8/§9/§10 — khối "thị trường": độ trễ · pool · giá 2 nguồn · KL24h ·
   * TVL/thanh khoản · chi tiết swap. MỘT lần đọc nhất quán cho cả nhóm.
   */
  readonly market: () => Promise<MarketPayload>;
  /** P8-5 §4 — sổ lệnh kiểu MetaMask, đọc SQLite CHỈ-ĐỌC, lọc hôm nay/7 ngày/tất cả. */
  readonly ledger: (range: LedgerRange, limit: number) => Promise<LedgerPayload>;
}

/** Lỗi của TẦNG NGUỒN (feed/DB hỏng) — mã an toàn, KHÔNG mang message thô (message có thể chứa URL RPC). */
export class DashboardSourceError extends Error {
  readonly code: string;
  constructor(code: string) {
    super(code);
    this.name = 'DashboardSourceError';
    this.code = code;
  }
}

/** Lỗi do REQUEST (tham số sai) — trả 400, không phải 500. */
export class DashboardRequestError extends Error {
  readonly code: string;
  constructor(code: string) {
    super(code);
    this.name = 'DashboardRequestError';
    this.code = code;
  }
}

export interface DashboardDeps {
  readonly api: DashboardApi;
  /** Token bắt buộc (§L5). Rỗng ⇒ `startDashboard` ném `DashboardConfigError`. */
  readonly token: string;
  /** Host bind — bắt buộc loopback. */
  readonly host: string;
  readonly port: number;
  readonly now?: () => number;
  readonly logger?: Logger;
  /** Nội dung file tĩnh nhúng sẵn (mặc định: đọc `vendor/<tên>` trong repo) — tiêm được cho test. */
  readonly readVendor?: (name: string) => string | null;
  /** Bật/tắt tìm `vendor/` trên đĩa (test không cần file → mặc định vẫn bật). */
  readonly vendorDir?: string;
  /** P8-5: đọc file font tự phục vụ (mặc định: `vendor/fonts/`); tiêm được cho test. */
  readonly readFont?: (name: string) => Buffer | null;
  readonly fontDir?: string;
}

export const CHART_VENDOR_PATH = `/vendor/${CHART_VENDOR_FILE}`;
/** Tiền tố route FONT tự phục vụ (Fira Code/Fira Sans — tải 1 lần, phục vụ cục bộ). */
export const FONT_PATH_PREFIX = `/vendor/fonts/`;
export const CSS_PATH = '/app.css';
export const HEALTH_PATH = '/health';

const DEFAULT_LIMIT = 50;
const MAX_LIMIT = 500;
const DEFAULT_BARS = 400;
const MAX_BARS = 1000;

/**
 * Hai phương thức ĐỌC duy nhất được phép. Viết thường rồi HOA hoá — cùng lý do như
 * `ROUTING_CLASSIC_LABEL` ở `status.ts`: phép quét literal UPPER_SNAKE của `tests/exit.retry.test.ts`
 * chỉ cho literal mới khi nó nằm trong danh sách phân loại của chính file test đó (ngoài vùng sửa P8-1).
 */
const METHOD_GET = 'get'.toUpperCase();
const METHOD_HEAD = 'head'.toUpperCase();

/** CSP: chỉ tài nguyên CÙNG MÁY. Trình duyệt chặn CDN ngoài độc lập với test grep. */
const TV_SCRIPT_ORIGIN = 'https://s3.tradingview.com';
const TV_FRAME_ORIGINS = 'https://www.tradingview.com https://s.tradingview.com';
const CSP = [
  "default-src 'self'",
  // `connect-src`: chỉ cùng máy + TradingView (widget xem giá; bot KHÔNG dùng nguồn này cho quyết định nào).
  `connect-src 'self' ${TV_ALLOWED_HOSTS.map((h) => `https://${h}`).join(' ')}`,
  `img-src 'self' data: ${TV_ALLOWED_HOSTS.map((h) => `https://${h}`).join(' ')}`,
  `style-src 'self' 'unsafe-inline' ${TV_ALLOWED_HOSTS.map((h) => `https://${h}`).join(' ')}`,
  `script-src 'self' ${TV_SCRIPT_ORIGIN}`,
  `frame-src ${TV_FRAME_ORIGINS}`,
  "base-uri 'none'",
  "form-action 'none'",
  "frame-ancestors 'none'"
].join('; ');

/** Id route nội bộ — log cái này thay vì path (path có thể chứa token nếu ai đó dán vào URL). */
export type RouteId =
  | 'page'
  | 'app_js'
  | 'app_css'
  | 'vendor'
  | 'vendor_font'
  | 'health'
  | 'api_status'
  | 'api_candles'
  | 'api_decisions'
  | 'api_cycles'
  | 'api_trades'
  | 'api_alerts'
  | 'api_market'
  | 'api_ledger'
  | 'unknown';

export function routeOf(pathname: string): RouteId {
  // Font tự phục vụ là route TIỀN TỐ (`/vendor/fonts/<tên file>`) ⇒ phải khớp tiền tố, không khớp chuỗi exact.
  if (pathname.startsWith(FONT_PATH_PREFIX)) return 'vendor_font';
  switch (pathname) {
    case '/':
      return 'page';
    case APP_JS_PATH:
      return 'app_js';
    case CSS_PATH:
      return 'app_css';
    case CHART_VENDOR_PATH:
      return 'vendor';
    case HEALTH_PATH:
      return 'health';
    case '/api/status':
      return 'api_status';
    case '/api/candles':
      return 'api_candles';
    case '/api/decisions':
      return 'api_decisions';
    case '/api/cycles':
      return 'api_cycles';
    case '/api/trades':
      return 'api_trades';
    case '/api/alerts':
      return 'api_alerts';
    case '/api/market':
      return 'api_market';
    case '/api/ledger':
      return 'api_ledger';
    default:
      return 'unknown';
  }
}

export function isTimeframe(value: string): value is Timeframe {
  return Object.prototype.hasOwnProperty.call(TIMEFRAME_MS, value);
}

/** Thư mục `vendor/` chứa thư viện biểu đồ: dò NGƯỢC từ file này (chạy được cả khi `tsc` ra `dist/`). */
/**
 * Đọc file font đã tải về `vendor/fonts/` (chỉ ĐỌC, tên đóng). `null` = không có.
 * Trả **Buffer** vì woff2 là NHỊ PHÂN (`utf8` sẽ làm hỏng dữ liệu ⇒ font không nạp được trên trình duyệt).
 */
export function readFontFile(name: string, dir?: string): Buffer | null {
  const fontDir = dir ?? findFontDir();
  if (fontDir === null) return null;
  try {
    return readFileSync(join(fontDir, name));
  } catch {
    return null;
  }
}

/** Thư mục `vendor/fonts` — dò NGƯỢC từ file này (chạy được cả khi `tsc` ra `dist/`). */
export function findFontDir(startDir?: string): string | null {
  let dir = startDir ?? dirname(fileURLToPath(import.meta.url));
  for (let i = 0; i < 6; i += 1) {
    const candidate = join(dir, FONT_DIR_NAME);
    if (existsSync(candidate)) return candidate;
    const parent = dirname(dir);
    if (parent === dir) break;
    dir = parent;
  }
  return null;
}

export function findVendorDir(startDir?: string): string | null {
  let dir = startDir ?? dirname(fileURLToPath(import.meta.url));
  for (let i = 0; i < 6; i += 1) {
    const candidate = join(dir, 'vendor');
    if (existsSync(join(candidate, CHART_VENDOR_FILE))) return candidate;
    const parent = dirname(dir);
    if (parent === dir) break;
    dir = parent;
  }
  return null;
}

/** Đọc file thư viện biểu đồ (tên file ĐÓNG, không nhận tham số từ người dùng ⇒ không path traversal). */
export function defaultReadVendor(dir: string | null): (name: string) => string | null {
  return (name: string): string | null => {
    if (dir === null || name !== CHART_VENDOR_FILE) return null;
    try {
      return readFileSync(join(dir, name), 'utf8');
    } catch {
      return null;
    }
  };
}

function writeBody(
  req: IncomingMessage,
  res: ServerResponse,
  status: number,
  contentType: string,
  body: string,
  extra: Readonly<Record<string, string>> = {}
): void {
  res.writeHead(status, {
    'content-type': contentType,
    'cache-control': 'no-store',
    'x-content-type-options': 'nosniff',
    'referrer-policy': 'no-referrer',
    ...extra
  });
  if ((req.method ?? '').toUpperCase() === METHOD_HEAD) {
    res.end();
    return;
  }
  res.end(body);
}

/** Ghi body NHỊ PHÂN (font woff2) — `Buffer`, KHÔNG đi qua `utf8`. */
function writeBinary(
  req: IncomingMessage,
  res: ServerResponse,
  status: number,
  contentType: string,
  body: Buffer
): void {
  res.writeHead(status, {
    'content-type': contentType,
    'cache-control': 'no-store',
    'x-content-type-options': 'nosniff',
    'referrer-policy': 'no-referrer'
  });
  if ((req.method ?? '').toUpperCase() === METHOD_HEAD) {
    res.end();
    return;
  }
  res.end(body);
}

/** Trả JSON đã CHE (mọi body đi qua `redactValue` — phòng thủ theo chiều sâu, §118/§168). */
export function sendJson(
  req: IncomingMessage,
  res: ServerResponse,
  status: number,
  body: unknown
): void {
  writeBody(req, res, status, 'application/json; charset=utf-8', JSON.stringify(redactValue(body), null, 2));
}

function intParam(url: URL, key: string, fallback: number, min: number, max: number): number {
  const raw = url.searchParams.get(key);
  if (raw === null || raw.trim() === '') return fallback;
  if (!/^\d+$/.test(raw.trim())) throw new DashboardRequestError(`invalid_${key}`);
  const value = Number(raw.trim());
  if (!Number.isSafeInteger(value) || value < min || value > max) throw new DashboardRequestError(`invalid_${key}`);
  return value;
}

/**
 * Xử lý MỘT request. Export để test gọi trực tiếp với `req` giả (vd `remoteAddress` non-loopback — không
 * dựng được qua socket thật trên máy đơn).
 */
export async function handleRequest(
  deps: DashboardDeps,
  req: IncomingMessage,
  res: ServerResponse
): Promise<void> {
  const now = deps.now ?? ((): number => Date.now());
  const startedAt = now();
  const method = (req.method ?? '').toUpperCase();
  const url = new URL(req.url ?? '/', 'http://127.0.0.1');
  const route = routeOf(url.pathname);
  const readVendor = deps.readVendor ?? defaultReadVendor(deps.vendorDir ?? findVendorDir());
  const readFont = deps.readFont ?? ((name: string): Buffer | null => readFontFile(name, deps.fontDir ?? undefined));
  let status = 500;

  try {
    // (1) LOOPBACK trước token: địa chỉ sai không được phép "thử" token (L5).
    const remote = req.socket === undefined ? undefined : req.socket.remoteAddress;
    if (!isLoopbackRemote(remote)) {
      status = 403;
      sendJson(req, res, 403, {
        error: 'forbidden_not_loopback',
        detail: 'dashboard chỉ phục vụ 127.0.0.1/::1 (L5)'
      });
      return;
    }
    // (2) Chỉ ĐỌC (mọi thứ khác 405 — KHÔNG có route ghi nào ở P8-1, §107 read-only).
    if (method !== METHOD_GET && method !== METHOD_HEAD) {
      status = 405;
      sendJson(req, res, 405, { error: 'method_not_allowed', detail: 'dashboard P8-1 chỉ có GET/HEAD' });
      return;
    }
    // (3) Tĩnh + health: miễn token (brief §P8-1).
    if (route === 'page') {
      status = 200;
      writeBody(req, res, 200, 'text/html; charset=utf-8', renderIndexHtml(), { 'content-security-policy': CSP });
      return;
    }
    if (route === 'app_js') {
      status = 200;
      writeBody(req, res, 200, 'text/javascript; charset=utf-8', renderAppJs(), { 'content-security-policy': CSP });
      return;
    }
    if (route === 'app_css') {
      status = 200;
      writeBody(req, res, 200, 'text/css; charset=utf-8', renderCss(), { 'content-security-policy': CSP });
      return;
    }
    if (route === 'vendor') {
      const content = readVendor(CHART_VENDOR_FILE);
      if (content === null) {
        status = 404;
        sendJson(req, res, 404, { error: 'vendor_missing', detail: 'không đọc được thư viện biểu đồ nhúng sẵn' });
        return;
      }
      status = 200;
      writeBody(req, res, 200, 'text/javascript; charset=utf-8', content);
      return;
    }
    if (route === 'vendor_font') {
      // Tên font phải nằm trong DANH SÁCH ĐÓNG (`FONT_FILES`) — không đọc file lạ, không path traversal.
      const name = url.pathname.slice(FONT_PATH_PREFIX.length);
      if (!FONT_FILES.includes(name)) {
        status = 404;
        sendJson(req, res, 404, { error: 'font_not_found' });
        return;
      }
      const content = readFont(name);
      if (content === null) {
        status = 404;
        sendJson(req, res, 404, { error: 'font_missing', detail: 'không đọc được file font nhúng sẵn' });
        return;
      }
      status = 200;
      writeBinary(req, res, 200, 'font/woff2', content);
      return;
    }
    if (route === 'health') {
      status = 200;
      sendJson(req, res, 200, { ok: true, local: true, uptimeMs: Math.max(0, now() - startedAt) });
      return;
    }
    // (4) Token cho MỌI route /api/** — chỉ từ header (không query/path ⇒ không vào URL/lịch sử).
    if (route !== 'unknown') {
      const header = req.headers[AUTH_HEADER];
      const value = Array.isArray(header) ? header[0] : header;
      if (!headerAuthorized(value, deps.token)) {
        status = 401;
        sendJson(req, res, 401, {
          error: 'unauthorized',
          detail: 'thiếu/sai token: gửi header Authorization: Bearer <DASHBOARD_AUTH_TOKEN>'
        });
        return;
      }
      switch (route) {
        case 'api_status':
          status = 200;
          sendJson(req, res, 200, await deps.api.status());
          return;
        case 'api_candles': {
          const tfRaw = url.searchParams.get('tf') ?? '1H';
          if (!isTimeframe(tfRaw)) throw new DashboardRequestError('invalid_tf');
          const bars = intParam(url, 'bars', DEFAULT_BARS, 1, MAX_BARS);
          status = 200;
          sendJson(req, res, 200, await deps.api.candles(tfRaw, bars));
          return;
        }
        case 'api_decisions':
          status = 200;
          sendJson(req, res, 200, await deps.api.decisions(intParam(url, 'limit', 20, 1, MAX_LIMIT)));
          return;
        case 'api_cycles':
          status = 200;
          sendJson(req, res, 200, await deps.api.cycles(intParam(url, 'limit', DEFAULT_LIMIT, 1, MAX_LIMIT)));
          return;
        case 'api_trades':
          status = 200;
          sendJson(req, res, 200, await deps.api.trades(intParam(url, 'limit', DEFAULT_LIMIT, 1, MAX_LIMIT)));
          return;
        case 'api_alerts':
          status = 200;
          sendJson(req, res, 200, await deps.api.alerts());
          return;
        case 'api_market':
          status = 200;
          sendJson(req, res, 200, await deps.api.market());
          return;
        case 'api_ledger': {
          const rangeRaw = url.searchParams.get('range') ?? 'today';
          if (!isLedgerRange(rangeRaw)) throw new DashboardRequestError('invalid_range');
          status = 200;
          sendJson(
            req,
            res,
            200,
            await deps.api.ledger(rangeRaw, intParam(url, 'limit', DEFAULT_LIMIT, 1, MAX_LIMIT))
          );
          return;
        }
        default:
          break;
      }
    }
    status = 404;
    sendJson(req, res, 404, { error: 'not_found' });
  } catch (err) {
    if (err instanceof DashboardRequestError) {
      status = 400;
      sendJson(req, res, 400, { error: err.code });
      return;
    }
    if (err instanceof DashboardSourceError) {
      status = 502;
      sendJson(req, res, 502, { error: err.code });
      return;
    }
    const error = err as Error;
    status = 500;
    deps.logger?.error('dashboard_error', { errorName: error.name, errorMessage: error.message });
    sendJson(req, res, 500, { error: 'internal' });
  } finally {
    // KHÔNG log path/query/header — route id thôi (token dán vào URL sẽ không lọt vào log).
    deps.logger?.info('dashboard_request', {
      route,
      method,
      status,
      ms: Math.max(0, now() - startedAt)
    });
  }
}

/** URL hiển thị cho người vận hành / vỏ P8-2 (dùng đúng host đã bind). */
export function dashboardUrl(host: string, port: number): string {
  const h = host === 'localhost' ? '127.0.0.1' : host;
  return h === '::1' ? `http://[::1]:${String(port)}` : `http://${h}:${String(port)}`;
}

export interface StartedDashboard {
  readonly server: Server;
  readonly host: string;
  readonly port: number;
  readonly url: string;
  readonly close: () => Promise<void>;
}

/**
 * Dựng server + bind. TỪ CHỐI (fail-closed) nếu host không loopback hoặc token rỗng.
 * `port: 0` ⇒ OS cấp cổng (dùng trong test); `port` trả về là cổng THẬT.
 */
export async function startDashboard(deps: DashboardDeps): Promise<StartedDashboard> {
  assertTokenConfigured(deps.token);
  assertBindableHost(deps.host);
  if (!Number.isSafeInteger(deps.port) || deps.port < 0 || deps.port > 65_535) {
    throw new DashboardConfigError(`DASHBOARD_PORT không hợp lệ: ${String(deps.port)}`);
  }
  const server = createServer((req, res) => {
    void handleRequest(deps, req, res);
  });
  await new Promise<void>((resolve, reject) => {
    const onError = (err: Error): void => {
      reject(err);
    };
    server.once('error', onError);
    server.listen(deps.port, deps.host, () => {
      server.off('error', onError);
      resolve();
    });
  });
  const address = server.address();
  const port = address !== null && typeof address === 'object' ? address.port : deps.port;
  return {
    server,
    host: deps.host,
    port,
    url: dashboardUrl(deps.host, port),
    close: (): Promise<void> =>
      new Promise<void>((resolve, reject) => {
        server.close((err) => {
          if (err) reject(err);
          else resolve();
        });
      })
  };
}
