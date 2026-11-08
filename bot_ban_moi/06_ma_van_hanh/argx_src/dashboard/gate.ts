/**
 * P8-1 — CỔNG bảo vệ của dashboard (`argx/src/dashboard/**`). Hàm THUẦN, không I/O ⇒ test được không cần
 * mạng/cổng (bài học `build/p7/BRIEF_TEMPLATE.md` §3: mọi test mới phải "có răng").
 *
 * Ba luật cứng của P8 (brief §"Kiến trúc ĐÃ CHỐT" + §L5 + §107):
 *  1. Dashboard **CHỈ 127.0.0.1** — `0.0.0.0`/IP LAN bị TỪ CHỐI cả lúc bind (`assertBindableHost`) lẫn
 *     lúc nhận request (`isLoopbackRemote`). Hai lớp, cả hai fail-closed.
 *  2. **Token bắt buộc** cho mọi route `/api/**` (`tokenMatches` — so sánh hằng-thời-gian).
 *  3. Token **KHÔNG vào URL**: chỉ nhận từ header `Authorization: Bearer <token>`
 *     (`bearerFromHeader`); server không đọc `?token=`/`?auth=`. UI giữ token trong bộ nhớ JS và gửi
 *     header — xem `build/p8/notes_dashboard.md` §A1 để biết vì sao chọn cách này thay vì cookie.
 */
import { timingSafeEqual } from 'node:crypto';

/** Địa chỉ ĐƯỢC PHÉP phục vụ. `::ffff:127.0.0.1` = cùng máy nhưng qua socket IPv4-mapped. */
const ALLOWED_REMOTE = new Set(['127.0.0.1', '::1', '::ffff:127.0.0.1']);

/** Host ĐƯỢC PHÉP bind. `localhost` cho tiện cấu hình; mọi giá trị khác (kể cả `0.0.0.0`) bị từ chối. */
const ALLOWED_BIND = new Set(['127.0.0.1', '::1', 'localhost']);

/** Scheme của header xác thực — KHÔNG phải mật khẩu, chỉ là tên cơ chế. */
export const AUTH_SCHEME = 'Bearer';

/** Tên header mang token (đọc ở server; UI tự đặt khi gọi `fetch`). */
export const AUTH_HEADER = 'authorization';

/** Lỗi cấu hình của dashboard (token rỗng / host không loopback) — DỪNG trước khi mở cổng. */
export class DashboardConfigError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'DashboardConfigError';
  }
}

/** Chuẩn hoá địa chỉ/host: bỏ zone-id IPv6 (`fe80::1%eth0`) và hạ chữ thường. */
export function normalizeAddress(raw: string | undefined | null): string {
  if (typeof raw !== 'string') return '';
  const lower = raw.trim().toLowerCase();
  const zoneAt = lower.indexOf('%');
  return zoneAt >= 0 ? lower.slice(0, zoneAt) : lower;
}

/**
 * `remoteAddress` của socket có phải loopback? `undefined`/rỗng ⇒ `false` (fail-closed: không rõ nguồn
 * thì không phục vụ, thay vì coi là "nội bộ").
 */
export function isLoopbackRemote(raw: string | undefined | null): boolean {
  return ALLOWED_REMOTE.has(normalizeAddress(raw));
}

/** Host có được phép bind? `false` ⇒ `assertBindableHost` ném (không có nhánh "cảnh báo rồi chạy"). */
export function isAllowedBindHost(host: string): boolean {
  return ALLOWED_BIND.has(normalizeAddress(host));
}

/** Ném `DashboardConfigError` nếu host không loopback (L5) — gọi TRƯỚC `listen`. */
export function assertBindableHost(host: string): void {
  if (!isAllowedBindHost(host)) {
    throw new DashboardConfigError(
      `DASHBOARD_HOST="${host}" không phải loopback: dashboard chỉ được bind 127.0.0.1/::1/localhost (L5). ` +
        'Từ chối chạy thay vì phơi ra mạng.'
    );
  }
}

/** Ném `DashboardConfigError` nếu token rỗng — token là điều kiện BẮT BUỘC của mọi route `/api/**`. */
export function assertTokenConfigured(token: string): void {
  if (typeof token !== 'string' || token.trim() === '') {
    throw new DashboardConfigError(
      'DASHBOARD_AUTH_TOKEN rỗng: mọi route /api/** đòi token (§L5/§107) nên dashboard TỪ CHỐI khởi động.'
    );
  }
}

/**
 * Trích token từ header `Authorization: Bearer <token>`.
 * Chỉ nhận ĐÚNG scheme `Bearer` (không phân biệt hoa/thường theo RFC 7235) và token khác rỗng.
 */
export function bearerFromHeader(value: string | undefined): string | null {
  if (typeof value !== 'string') return null;
  const m = /^\s*([A-Za-z][A-Za-z0-9._-]*)\s+(\S.*)$/.exec(value);
  if (m === null) return null;
  const scheme = (m[1] ?? '').toLowerCase();
  const token = (m[2] ?? '').trim();
  if (scheme !== AUTH_SCHEME.toLowerCase() || token === '') return null;
  return token;
}

/**
 * So sánh token đã cấp với token kỳ vọng bằng `timingSafeEqual` (không lộ token qua thời gian phản hồi).
 * Độ dài khác nhau vẫn tiêu thụ thời gian tương đương rồi trả `false` (không ném).
 */
export function tokenMatches(provided: string | null, expected: string): boolean {
  if (provided === null || typeof expected !== 'string' || expected === '') return false;
  const a = Buffer.from(provided, 'utf8');
  const b = Buffer.from(expected, 'utf8');
  if (a.length !== b.length) {
    timingSafeEqual(b, b);
    return false;
  }
  return timingSafeEqual(a, b);
}

/**
 * Token có KHỚP không, xét ĐÚNG nguồn hợp lệ duy nhất = header. Trả `false` cho token đặt trong
 * query-string (brief: token không được vào URL/lịch sử) và cho mọi header hỏng.
 */
export function headerAuthorized(authHeader: string | undefined, expected: string): boolean {
  return tokenMatches(bearerFromHeader(authHeader), expected);
}
