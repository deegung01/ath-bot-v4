/**
 * P9-4 — NHỊP CẬP NHẬT (một bộ đếm DUY NHẤT cho cả trang) + hook `usePoll`.
 *
 * Yêu cầu của brief §5: "/api/status + /api/market + /api/ledger mỗi 3 s; /api/candles mỗi 60 s
 * (hoặc khi đổi tf); gộp/debounce lần vẽ (MỘT `setInterval`, `AbortController`, không vẽ lại cả
 * trang cho một số); `document.hidden` ⇒ tạm dừng poll (MASTER 'stop offscreen/hidden work');
 * dùng `cache: 'no-store'`".
 *
 * Cách làm: mỗi endpoint đăng ký MỘT "job" (khoá, chu kỳ, hàm chạy) vào bộ đếm chung. Bộ đếm có
 * ĐÚNG một `setInterval(250 ms)` cho toàn trang; hết job thì tự tắt đồng hồ. Mỗi job tự lo
 * `AbortController` và không bao giờ chạy chồng (đang chạy thì bỏ lượt kế).
 */

import { useEffect, useRef, useState } from 'react';

import { getJson, isAbort, toFailure } from './api';

/** Lỗi API ở dạng state của UI (không giữ object Error trong state). */
export interface ApiFailure {
  readonly status: number;
  readonly code: string;
  readonly detail: string | null;
}

/** Nhịp theo brief §5 (milisecond). */
export const STATUS_POLL_MS = 3000;
export const MARKET_POLL_MS = 3000;
export const LEDGER_POLL_MS = 3000;
export const CANDLES_POLL_MS = 60_000;
/** `/health` miễn token nhưng vẫn là một lần gọi mạng ⇒ cùng nhịp trạng thái. */
export const HEALTH_POLL_MS = 3000;
/** `/api/telegram/status` thăm dò trạng thái bot 2 chiều. */
export const TELEGRAM_POLL_MS = 3000;
/** `/api/decisions` sự kiện quyết định gần nhất cho ticker. */
export const DECISIONS_POLL_MS = 3000;
/** `/api/alerts` chỉ đổi sau mỗi LƯỢT CHẠY (báo cáo) ⇒ nhịp thưa hơn là đủ và đỡ tải máy 4 GB RAM. */
export const ALERTS_POLL_MS = 15_000;

/** Chu kỳ của đồng hồ chung: đủ mịn để tôn trọng nhịp 3 s mà không thức dậy quá nhiều. */
const TICK_MS = 250;

interface Job {
  periodMs: number;
  fn: (signal: AbortSignal) => Promise<void>;
  lastRunAt: number;
  running: boolean;
  controller: AbortController | null;
}

const jobs = new Map<string, Job>();
let timerId: number | null = null;
let listeningVisibility = false;

function hiddenNow(): boolean {
  return typeof document !== 'undefined' && document.hidden;
}

function stopTimer(): void {
  if (timerId !== null) {
    window.clearInterval(timerId);
    timerId = null;
  }
}

function ensureTimer(): void {
  if (timerId !== null || jobs.size === 0) return;
  timerId = window.setInterval(tick, TICK_MS);
}

function runJob(job: Job): void {
  const controller = new AbortController();
  job.running = true;
  job.lastRunAt = Date.now();
  job.controller = controller;
  job
    .fn(controller.signal)
    .catch(() => {
      /* hàm của job đã tự bắt lỗi; đây chỉ là lưới an toàn để không có promise treo */
    })
    .finally(() => {
      job.running = false;
      if (job.controller === controller) job.controller = null;
    });
}

function tick(): void {
  // MASTER "stop offscreen/hidden work": tab ẩn ⇒ KHÔNG gọi mạng (kể cả lượt đến hạn).
  if (hiddenNow()) return;
  const now = Date.now();
  jobs.forEach((job) => {
    if (job.running) return;
    if (now - job.lastRunAt < job.periodMs) return;
    runJob(job);
  });
}

function onVisibility(): void {
  if (hiddenNow()) return;
  // Quay lại tab: chạy NGAY mọi job đến hạn (không chờ hết chu kỳ).
  jobs.forEach((job) => {
    job.lastRunAt = 0;
  });
  tick();
}

/**
 * Đăng ký một job poll. `runNow` = chạy ngay lượt đầu (dùng khi mới đổi token/đổi tham số).
 * Trả về hàm huỷ (gỡ job + huỷ request đang bay).
 */
export function registerJob(key: string, periodMs: number, fn: (signal: AbortSignal) => Promise<void>, runNow: boolean): () => void {
  stopJob(key);
  const job: Job = { periodMs, fn, lastRunAt: runNow ? 0 : Date.now(), running: false, controller: null };
  jobs.set(key, job);
  if (!listeningVisibility && typeof document !== 'undefined') {
    document.addEventListener('visibilitychange', onVisibility);
    listeningVisibility = true;
  }
  ensureTimer();
  if (runNow && !hiddenNow()) runJob(job);
  return () => stopJob(key);
}

function stopJob(key: string): void {
  const job = jobs.get(key);
  if (job === undefined) return;
  if (job.controller !== null) job.controller.abort();
  jobs.delete(key);
  if (jobs.size === 0) {
    stopTimer();
    if (listeningVisibility && typeof document !== 'undefined') {
      document.removeEventListener('visibilitychange', onVisibility);
      listeningVisibility = false;
    }
  }
}

/* ─────────────────────────── hook ─────────────────────────── */

export interface Poll<T> {
  /** Bản đọc MỚI NHẤT (giữ lại khi lượt sau lỗi — nhưng UI phải ghi rõ là số CŨ). */
  readonly data: T | null;
  /** Đồng hồ MÁY NÀY lúc bản đọc về (mọi con số phải có thời điểm). */
  readonly atMs: number | null;
  readonly error: ApiFailure | null;
  readonly loading: boolean;
  /** `false` = chưa có token (khối hiện hướng dẫn "cần token"), hoặc `path` không dùng được. */
  readonly enabled: boolean;
  readonly refresh: () => void;
}

interface PollState<T> {
  data: T | null;
  atMs: number | null;
  error: ApiFailure | null;
  loading: boolean;
}

/**
 * Poll một đường dẫn. `path = null` ⇒ không gọi (khối tự hiện hướng dẫn).
 * `publicAccess: true` dùng cho `/health` (route MIỄN token).
 * `sessionAuth: true` cho phiên cookie HttpOnly (trình duyệt ngoài đổi `?auth_code=...`) — không có
 * Bearer token trong RAM nhưng request vẫn gửi `credentials: 'include'`.
 */
export function usePoll<T>(
  path: string | null,
  periodMs: number,
  token: string,
  options: { readonly publicAccess?: boolean; readonly sessionAuth?: boolean } = {}
): Poll<T> {
  const sessionAuth = options.sessionAuth === true;
  const hasAuth = options.publicAccess === true || token !== '' || sessionAuth;
  const enabled = path !== null && hasAuth;
  const [state, setState] = useState<PollState<T>>({ data: null, atMs: null, error: null, loading: false });
  const refreshRef = useRef<() => void>(() => undefined);

  useEffect(() => {
    if (!hasAuth) {
      refreshRef.current = () => undefined;
      setState({ data: null, atMs: null, error: null, loading: false });
      return () => undefined;
    }
    if (path === null) {
      refreshRef.current = () => undefined;
      setState((s) => (s.loading ? { ...s, loading: false } : s));
      return () => undefined;
    }
    let alive = true;
    const run = async (signal: AbortSignal): Promise<void> => {
      setState((s) => (s.loading || s.data !== null ? s : { ...s, loading: true }));
      try {
        const data = await getJson<T>(path, { token, signal });
        if (!alive) return;
        setState({ data, atMs: Date.now(), error: null, loading: false });
      } catch (e) {
        if (!alive || isAbort(e)) return;
        // Lỗi: giữ `data` cũ (UI sẽ nói rõ đây là số CŨ), chỉ thay `error`.
        setState((s) => ({ ...s, error: toFailure(e), loading: false }));
      }
    };
    refreshRef.current = (): void => {
      void run(new AbortController().signal);
    };
    const unregister = registerJob(
      `${path}\u0000${periodMs}\u0000${token}\u0000${sessionAuth ? 'cookie' : 'bearer'}`,
      periodMs,
      run,
      true
    );
    return () => {
      alive = false;
      refreshRef.current = () => undefined;
      unregister();
    };
  }, [path, periodMs, token, enabled, sessionAuth]);

  return {
    data: state.data,
    atMs: state.atMs,
    error: state.error,
    loading: state.loading,
    enabled,
    refresh: () => refreshRef.current()
  };
}

/** Tab đang hiện hay bị ẩn (để nói rõ vì sao poll đứng yên). */
export function useVisibility(): boolean {
  const [visible, setVisible] = useState<boolean>(() => !(typeof document !== 'undefined' && document.hidden));
  useEffect(() => {
    const onChange = (): void => setVisible(!(typeof document !== 'undefined' && document.hidden));
    document.addEventListener('visibilitychange', onChange);
    return () => document.removeEventListener('visibilitychange', onChange);
  }, []);
  return visible;
}
