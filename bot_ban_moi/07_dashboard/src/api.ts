/**
 * P9-4 — TẦNG GỌI API (loopback, cùng origin).
 *
 * Bất biến:
 *  - token chỉ đi qua **header** `Authorization: Bearer …` — KHÔNG query-string, KHÔNG cookie,
 *    KHÔNG localStorage, KHÔNG log ra console (brief §5 + DASHBOARD_SPEC "luật cứng");
 *  - `cache: 'no-store'` (mọi số phải là lần đọc MỚI, không phải bản sao của trình duyệt);
 *  - lỗi API là JSON `{error, detail?}` ⇒ đọc ra chữ để hiện NGAY CẠNH chỗ gây lỗi;
 *  - `AbortController` để huỷ request khi đổi token/khoá poll — không rò request rác.
 */

import type {
  ApiErrorBody,
  ConfigSummaryPayload,
  DiagnosticsPayload,
  ExecutionReadinessPayload,
  FleetPayload,
  LicenseStatusPayload,
  MarketScannerPayload,
  OrdersPayload,
  PaperResetResponse,
  RuntimeConfigPatch,
  ServiceInfoPayload,
  V3BacktestPayload,
  V4BacktestPayload,
  V4BacktestRequest,
  V4PortfolioPayload,
  V4SignalPayload,
  V4WfoJobPayload,
  V4WfoStartRequest
} from './types';
import type { ApiFailure } from './poll';

/** Base URL cho Cloud Edition (Vercel -> Render); để rỗng "" ở bản local same-origin. */
export const ENV_API_BASE = (import.meta.env.VITE_API_BASE_URL ?? '').replace(/\/+$/, '');
const API_BASE_STORAGE_KEY = 'ath_api_base_override';

export function getApiBase(): string {
  try {
    const stored = window.sessionStorage.getItem(API_BASE_STORAGE_KEY);
    if (stored !== null) return stored.replace(/\/+$/, '');
  } catch {
    // ignore storage errors
  }
  return ENV_API_BASE;
}

export function setApiBase(nextBase: string): void {
  const cleaned = nextBase.trim().replace(/\/+$/, '');
  try {
    if (cleaned === '') {
      window.sessionStorage.removeItem(API_BASE_STORAGE_KEY);
    } else {
      window.sessionStorage.setItem(API_BASE_STORAGE_KEY, cleaned);
    }
  } catch {
    // ignore storage errors
  }
}

function apiUrl(path: string): string {
  const base = getApiBase();
  return base === '' ? path : `${base}${path}`;
}

/** Mã của lỗi KHÔNG decode được thành JSON (mất mạng, CORS, body rỗng…). */
export const NETWORK_ERROR = 'NETWORK_ERROR';
/** Mã khi API trả JSON lỗi nhưng không có trường `error`. */
export const UNKNOWN_API_ERROR = 'UNKNOWN_API_ERROR';

export interface JsonRequest {
  readonly token: string;
  readonly signal: AbortSignal;
}

/** Lỗi của tầng API: giữ `status` + `code` (`{error}`) + `detail` + `activeJobId` (khi 409). */
export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly detail: string | null;
  readonly activeJobId: string | null;

  constructor(status: number, code: string, detail: string | null, activeJobId: string | null = null) {
    super(detail === null ? code : `${code}: ${detail}`);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
    this.detail = detail;
    this.activeJobId = activeJobId;
  }
}

/** Lỗi do chính ta huỷ (đổi token / unmount) — KHÔNG hiện cho người vận hành. */
export function isAbort(e: unknown): boolean {
  return e instanceof DOMException && e.name === 'AbortError';
}

/** Lấy `{error, detail, activeJobId}` từ body lỗi; body không phải JSON lỗi ⇒ mã tổng quát. */
async function readErrorBody(res: Response): Promise<ApiError> {
  let code = UNKNOWN_API_ERROR;
  let detail: string | null = null;
  let activeJobId: string | null = null;
  try {
    const body = (await res.json()) as ApiErrorBody;
    if (typeof body.error === 'string' && body.error !== '') code = body.error;
    if (typeof body.detail === 'string') detail = body.detail;
    if (typeof body.activeJobId === 'string' && body.activeJobId !== '') activeJobId = body.activeJobId;
  } catch {
    detail = `body lỗi không phải JSON (HTTP ${res.status})`;
  }
  return new ApiError(res.status, code, detail, activeJobId);
}

/**
 * GET một đường dẫn TƯƠNG ĐỐI (`/api/...`). Ném `ApiError` (lỗi của API), `DOMException`
 * AbortError (bị huỷ) hoặc `ApiError(NETWORK_ERROR)` khi không gọi được.
 */
export async function getJson<T>(path: string, req: JsonRequest): Promise<T> {
  const headers: Record<string, string> = { accept: 'application/json' };
  if (req.token !== '') headers.Authorization = `Bearer ${req.token}`;
  let res: Response;
  try {
    res = await fetch(apiUrl(path), { method: 'GET', headers, cache: 'no-store', signal: req.signal });
  } catch (e) {
    if (isAbort(e)) throw e;
    throw new ApiError(0, NETWORK_ERROR, e instanceof Error ? e.message : String(e));
  }
  if (!res.ok) throw await readErrorBody(res);
  try {
    return (await res.json()) as T;
  } catch (e) {
    throw new ApiError(res.status, UNKNOWN_API_ERROR, `body không phải JSON: ${e instanceof Error ? e.message : String(e)}`);
  }
}

/**
 * POST một đường dẫn TƯƠNG ĐỐI (`/api/...` hoặc `/halt`). Ném `ApiError`
 * AbortError (bị huỷ) hoặc `ApiError(NETWORK_ERROR)` khi không gọi được.
 */
export async function postJson<T>(path: string, req: JsonRequest): Promise<T> {
  const headers: Record<string, string> = { accept: 'application/json' };
  if (req.token !== '') headers.Authorization = `Bearer ${req.token}`;
  let res: Response;
  try {
    res = await fetch(apiUrl(path), { method: 'POST', headers, cache: 'no-store', signal: req.signal });
  } catch (e) {
    if (isAbort(e)) throw e;
    throw new ApiError(0, NETWORK_ERROR, e instanceof Error ? e.message : String(e));
  }
  if (!res.ok) throw await readErrorBody(res);
  try {
    return (await res.json()) as T;
  } catch (e) {
    throw new ApiError(res.status, UNKNOWN_API_ERROR, `body không phải JSON: ${e instanceof Error ? e.message : String(e)}`);
  }
}


/** Mô tả lỗi dạng CHỮ cho người vận hành (không rò token, không rò URL nội bộ). */
export function describeFailure(f: ApiFailure): string {
  if (f.status === 401) return '401 — thiếu hoặc sai token: dán lại DASHBOARD_AUTH_TOKEN ở ô trên rồi bấm “Áp dụng”.';
  if (f.status === 400) return `400 — tham số sai (${f.code})${f.detail === null ? '' : `: ${f.detail}`}`;
  if (f.status === 502) return `502 — nguồn dữ liệu hỏng (${f.code})${f.detail === null ? '' : `: ${f.detail}`}`;
  if (f.status === 404 || f.status === 405) return `${f.status} — route không đúng (${f.code})${f.detail === null ? '' : `: ${f.detail}`}`;
  if (f.status === 0) return `không gọi được API (${f.code})${f.detail === null ? '' : `: ${f.detail}`}`;
  return `HTTP ${f.status} — ${f.code}${f.detail === null ? '' : `: ${f.detail}`}`;
}

/** Bọc lỗi bất kỳ thành `ApiFailure` (cho state của UI). */
export function toFailure(e: unknown): ApiFailure {
  if (e instanceof ApiError) return { status: e.status, code: e.code, detail: e.detail };
  if (e instanceof Error) return { status: 0, code: NETWORK_ERROR, detail: e.message };
  return { status: 0, code: NETWORK_ERROR, detail: String(e) };
}

/** Chạy backtest lịch sử V3 (fallback cho server cũ, đã nâng trần lên 17520 nến). */
export async function fetchV3Backtest(
  token: string,
  bars: number,
  signal: AbortSignal,
  equity?: number,
  capitalMode?: 'AUTO' | 'MANUAL',
  pair?: 'ETH-USDT' | 'BTC-USDT' | 'SOL-USDT',
  strategyProfile?: 'HYBRID' | 'TREND_ONLY' | 'GRID'
): Promise<V3BacktestPayload> {
  const clamped = Math.min(17520, Math.max(100, Math.round(bars)));
  const params = new URLSearchParams({ bars: String(clamped) });
  if (equity !== undefined && Number.isFinite(equity) && equity > 0) {
    params.set('equity', String(Math.round(equity * 100) / 100));
  }
  if (capitalMode === 'AUTO' || capitalMode === 'MANUAL') {
    params.set('capitalMode', capitalMode);
  }
  if (pair !== undefined) {
    params.set('pair', pair);
  }
  if (strategyProfile !== undefined) {
    params.set('strategyProfile', strategyProfile);
  }
  return getJson<V3BacktestPayload>(`/api/v3/backtest?${params.toString()}`, { token, signal });
}

export function normalizeV3ToV4Backtest(v3: V3BacktestPayload): V4BacktestPayload {
  const s = v3.summary;
  const years = Math.max(1 / 365, v3.candlesLoaded / 8760);
  const ratio = s.initialEquityUsd > 0 ? s.finalEquityUsd / s.initialEquityUsd : 1;
  const aprPct = ratio > 0 ? (Math.pow(ratio, 1 / years) - 1) * 100 : s.returnPct;
  const calmar = s.maxDrawdownPct > 0 ? aprPct / s.maxDrawdownPct : null;
  let peak = s.initialEquityUsd;
  const equityCurve = v3.equityCurve.map((pt) => {
    if (pt.v3EquityUsd > peak) peak = pt.v3EquityUsd;
    const dd = peak > 0 ? -((peak - pt.v3EquityUsd) / peak) * 100 : 0;
    return {
      ts: pt.time,
      v4EquityUsd: pt.v3EquityUsd,
      buyHoldEquityUsd: pt.buyHoldEquityUsd,
      drawdownPct: Math.min(0, dd)
    };
  });
  const totalFees = v3.trades.reduce((acc, t) => acc + (t.feeUsd ?? 0) + (t.gasUsd ?? 0), 0);
  return {
    pair: v3.tradingPair ?? 'ETH-USDT',
    bars: v3.candlesLoaded,
    timeframe: v3.timeframe,
    candlesLoaded: v3.candlesLoaded,
    warmupRequired: v3.warmupRequired,
    warmupReady: v3.warmupReady,
    degraded: v3.degraded,
    sources: v3.sources,
    notes: [...v3.notes, 'Fallback từ /api/v3/backtest (server chưa bật /api/v4/backtest).'],
    metrics: {
      initialUsd: s.initialEquityUsd,
      finalUsd: s.finalEquityUsd,
      totalReturnPct: s.returnPct,
      aprPct,
      maxDdPct: s.maxDrawdownPct,
      calmar,
      sharpe: null,
      profitFactor: s.profitFactor,
      winRatePct: s.winRatePct,
      tradesCount: s.totalTrades,
      avgHoldHours: null,
      feesPaidUsd: totalFees,
      buyHoldReturnPct: s.buyHoldReturnPct
    },
    equityCurve,
    regimeAttribution: [],
    trades: v3.trades.map((t) => ({
      entryTime: t.entryTime,
      exitTime: t.exitTime,
      entryPx: t.entryPx,
      exitPx: t.exitPx,
      notionalUsd: t.notionalUsd,
      feeUsd: t.feeUsd,
      gasUsd: t.gasUsd,
      netPnlUsd: t.netPnlUsd,
      pnlPct: t.pnlPct,
      reason: t.reason
    }))
  };
}

export async function fetchV4Signal(
  token: string,
  pair: string,
  signal: AbortSignal
): Promise<V4SignalPayload> {
  return getJson<V4SignalPayload>(`/api/v4/signal?pair=${encodeURIComponent(pair)}`, { token, signal });
}

export async function fetchV4Portfolio(
  token: string,
  signal: AbortSignal
): Promise<V4PortfolioPayload> {
  return getJson<V4PortfolioPayload>('/api/v4/portfolio', { token, signal });
}

export async function runV4Backtest(
  token: string,
  req: V4BacktestRequest,
  signal: AbortSignal
): Promise<V4BacktestPayload> {
  const clampedBars = Math.min(17520, Math.max(100, Math.round(req.bars ?? 1500)));
  const body: V4BacktestRequest = {
    ...req,
    bars: clampedBars
  };
  try {
    return await postJsonBody<V4BacktestPayload>('/api/v4/backtest', body, { token, signal });
  } catch (e) {
    if (e instanceof ApiError && (e.status === 404 || e.status === 405)) {
      const legacyProfile = req.profile === 'TREND_ONLY' || req.profile === 'GRID' ? req.profile : 'HYBRID';
      const v3 = await fetchV3Backtest(
        token,
        clampedBars,
        signal,
        req.initialCapitalUsd,
        'AUTO',
        req.pair,
        legacyProfile
      );
      return normalizeV3ToV4Backtest(v3);
    }
    throw e;
  }
}

export async function startV4Wfo(
  token: string,
  req: V4WfoStartRequest,
  signal: AbortSignal
): Promise<{ readonly jobId: string; readonly conflict: boolean }> {
  const body: V4WfoStartRequest = {
    pair: req.pair,
    bars: req.bars === undefined ? undefined : Math.min(17520, Math.max(505, Math.round(req.bars)))
  };
  try {
    const res = await postJsonBody<{ readonly jobId: string; readonly status?: string }>('/api/v4/wfo', body, {
      token,
      signal
    });
    return { jobId: res.jobId, conflict: false };
  } catch (e) {
    if (e instanceof ApiError && e.status === 409 && e.activeJobId !== null) {
      return { jobId: e.activeJobId, conflict: true };
    }
    throw e;
  }
}

export async function fetchV4WfoJob(
  token: string,
  jobId: string,
  signal: AbortSignal
): Promise<V4WfoJobPayload> {
  return getJson<V4WfoJobPayload>(`/api/v4/wfo/${encodeURIComponent(jobId)}`, { token, signal });
}

export async function fetchOrders(
  token: string,
  opts: { readonly pair?: string; readonly limit?: number },
  signal: AbortSignal
): Promise<OrdersPayload> {
  const params = new URLSearchParams();
  if (opts.pair !== undefined && opts.pair !== '') params.set('pair', opts.pair);
  if (opts.limit !== undefined && Number.isFinite(opts.limit)) params.set('limit', String(opts.limit));
  const qs = params.toString();
  return getJson<OrdersPayload>(qs === '' ? '/api/orders' : `/api/orders?${qs}`, { token, signal });
}

export async function fetchRuntimeConfig(
  token: string,
  signal: AbortSignal
): Promise<ConfigSummaryPayload> {
  try {
    return await getJson<ConfigSummaryPayload>('/api/config/runtime', { token, signal });
  } catch (e) {
    if (e instanceof ApiError && (e.status === 404 || e.status === 405)) {
      return getJson<ConfigSummaryPayload>('/api/config/summary', { token, signal });
    }
    throw e;
  }
}

export async function fetchConfigSummary(
  token: string,
  signal: AbortSignal
): Promise<ConfigSummaryPayload> {
  return getJson<ConfigSummaryPayload>('/api/config/summary', { token, signal });
}

export async function updateRuntimeConfig(
  token: string,
  patch: RuntimeConfigPatch,
  signal: AbortSignal
): Promise<ConfigSummaryPayload> {
  return postJsonBody<ConfigSummaryPayload>('/api/config/runtime', patch, { token, signal });
}

export async function fetchMarketScanner(
  token: string,
  signal: AbortSignal
): Promise<MarketScannerPayload> {
  return getJson<MarketScannerPayload>('/api/market/scanner', { token, signal });
}

export async function fetchExecutionReadiness(
  token: string,
  signal: AbortSignal
): Promise<ExecutionReadinessPayload> {
  return getJson<ExecutionReadinessPayload>('/api/execution/readiness', { token, signal });
}

export async function resetPaperAccount(
  token: string,
  initialEquityUsd: number,
  signal: AbortSignal,
  pair?: string
): Promise<PaperResetResponse> {
  return postJsonBody<PaperResetResponse>(
    '/api/paper/reset',
    pair ? { initialEquityUsd, pair } : { initialEquityUsd },
    { token, signal }
  );
}

export async function postJsonBody<T>(path: string, body: unknown, req: JsonRequest): Promise<T> {
  const headers: Record<string, string> = {
    accept: 'application/json',
    'content-type': 'application/json'
  };
  if (req.token !== '') headers.Authorization = `Bearer ${req.token}`;
  let res: Response;
  try {
    res = await fetch(apiUrl(path), {
      method: 'POST',
      headers,
      body: JSON.stringify(body),
      cache: 'no-store',
      signal: req.signal
    });
  } catch (e) {
    if (isAbort(e)) throw e;
    throw new ApiError(0, NETWORK_ERROR, e instanceof Error ? e.message : String(e));
  }
  if (!res.ok) throw await readErrorBody(res);
  try {
    return (await res.json()) as T;
  } catch (e) {
    throw new ApiError(res.status, UNKNOWN_API_ERROR, `body không phải JSON: ${e instanceof Error ? e.message : String(e)}`);
  }
}

export async function activateLicenseKey(
  token: string,
  licenseKey: string,
  signal: AbortSignal
): Promise<LicenseStatusPayload> {
  return postJsonBody<LicenseStatusPayload>('/api/license/activate', { licenseKey }, { token, signal });
}

export async function fetchServiceInfo(signal: AbortSignal): Promise<ServiceInfoPayload> {
  return getJson<ServiceInfoPayload>('/api/service/info', { token: '', signal });
}

export async function fetchDiagnostics(
  token: string,
  signal: AbortSignal
): Promise<DiagnosticsPayload> {
  return getJson<DiagnosticsPayload>('/api/support/diagnostics', { token, signal });
}

export async function fetchFleetInstances(
  token: string,
  signal: AbortSignal
): Promise<FleetPayload> {
  return getJson<FleetPayload>('/api/fleet/instances', { token, signal });
}
