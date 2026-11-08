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

import type { ApiErrorBody } from './types';
import type { ApiFailure } from './poll';

/** Mã của lỗi KHÔNG decode được thành JSON (mất mạng, CORS, body rỗng…). */
export const NETWORK_ERROR = 'NETWORK_ERROR';
/** Mã khi API trả JSON lỗi nhưng không có trường `error`. */
export const UNKNOWN_API_ERROR = 'UNKNOWN_API_ERROR';

export interface JsonRequest {
  readonly token: string;
  readonly signal: AbortSignal;
}

/** Lỗi của tầng API: giữ `status` + `code` (`{error}`) + `detail`. */
export class ApiError extends Error {
  readonly status: number;
  readonly code: string;
  readonly detail: string | null;

  constructor(status: number, code: string, detail: string | null) {
    super(detail === null ? code : `${code}: ${detail}`);
    this.name = 'ApiError';
    this.status = status;
    this.code = code;
    this.detail = detail;
  }
}

/** Lỗi do chính ta huỷ (đổi token / unmount) — KHÔNG hiện cho người vận hành. */
export function isAbort(e: unknown): boolean {
  return e instanceof DOMException && e.name === 'AbortError';
}

/** Lấy `{error, detail}` từ body lỗi; body không phải JSON lỗi ⇒ mã tổng quát. */
async function readErrorBody(res: Response): Promise<ApiError> {
  let code = UNKNOWN_API_ERROR;
  let detail: string | null = null;
  try {
    const body = (await res.json()) as ApiErrorBody;
    if (typeof body.error === 'string' && body.error !== '') code = body.error;
    if (typeof body.detail === 'string') detail = body.detail;
  } catch {
    detail = `body lỗi không phải JSON (HTTP ${res.status})`;
  }
  return new ApiError(res.status, code, detail);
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
    res = await fetch(path, { method: 'GET', headers, cache: 'no-store', signal: req.signal });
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
    res = await fetch(path, { method: 'POST', headers, cache: 'no-store', signal: req.signal });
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
  if (f.status === 401) return '401 — thiếu hoặc sai token: dán lại DASHBOARD_AUTH_TOKEN ở ô trên rồi bấm “Áp dụng token”.';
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
