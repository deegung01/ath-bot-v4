/**
 * useBasketAdvisor — Pair Selection Advisor của rổ đang chọn (`.zcode/rotation-spec.md` §2.3),
 * dùng chung cho màn Kiểm thử lịch sử (`V4SimulatorView`) và Cấu hình Bot (`ServiceCenterView`).
 *
 *  - bộ đếm tại chỗ (không chờ mạng); nhường chỗ cho `counts` của API khi đã có;
 *  - gọi `POST /api/v4/portfolio/evaluate-basket` sau khi danh sách đang chọn ngừng đổi 300 ms;
 *  - kết quả API chỉ hiện khi khớp ĐÚNG danh sách đang chọn (khoá `basketKey`) — không bao giờ hiện
 *    điểm của rổ cũ lên rổ mới;
 *  - thiếu token ⇒ không gọi, chỉ đếm tại chỗ.
 */

import { useEffect, useMemo, useState } from 'react';

import { evaluateV4Basket, isAbort, toFailure } from './api';
import { basketKey, countSectors } from './basket';
import type { ApiFailure } from './poll';
import type { BasketCounts, BasketEvaluation } from './types';

/** Độ trễ chờ danh sách cặp ngừng đổi trước khi gọi Advisor (spec §2.3). */
export const BASKET_DEBOUNCE_MS = 300;

export interface BasketAdvisorState {
  /** Đếm tại chỗ theo danh sách đang chọn — luôn có, kể cả khi chưa có token. */
  readonly counts: BasketCounts;
  /** Kết quả API khớp đúng danh sách đang chọn; `null` khi đang chờ / lỗi / không gọi được. */
  readonly evaluation: BasketEvaluation | null;
  readonly pending: boolean;
  readonly error: ApiFailure | null;
  /** `false` = chưa có token ⇒ không gọi `/evaluate-basket`. */
  readonly enabled: boolean;
  readonly refresh: () => void;
}

interface KeyedResult {
  readonly key: string;
  readonly evaluation: BasketEvaluation | null;
  readonly error: ApiFailure | null;
}

export function useBasketAdvisor(token: string, pairs: readonly string[], sessionAuth = false): BasketAdvisorState {
  const connected = token !== '' || sessionAuth;
  const key = basketKey(pairs);
  // Danh sách ổn định theo khoá: đổi THỨ TỰ cặp không gọi lại API.
  const stablePairs = useMemo((): readonly string[] => (key === '' ? [] : key.split('\u0000')), [key]);
  const [result, setResult] = useState<KeyedResult | null>(null);
  const [pending, setPending] = useState(false);
  const [retryTick, setRetryTick] = useState(0);

  useEffect(() => {
    if (!connected || stablePairs.length === 0) {
      setPending(false);
      return undefined;
    }
    const ac = new AbortController();
    setPending(true);
    const timer = window.setTimeout(() => {
      evaluateV4Basket(token, stablePairs, ac.signal)
        .then((evaluation): void => {
          setResult({ key, evaluation, error: null });
        })
        .catch((e: unknown): void => {
          if (isAbort(e)) return;
          setResult({ key, evaluation: null, error: toFailure(e) });
        })
        .finally((): void => {
          if (!ac.signal.aborted) setPending(false);
        });
    }, BASKET_DEBOUNCE_MS);
    return () => {
      window.clearTimeout(timer);
      ac.abort();
    };
  }, [connected, token, key, stablePairs, retryTick]);

  const fresh = result !== null && result.key === key ? result : null;
  return {
    counts: countSectors(pairs),
    evaluation: fresh?.evaluation ?? null,
    error: fresh?.error ?? null,
    pending,
    enabled: connected,
    refresh: () => setRetryTick((t) => t + 1)
  };
}
