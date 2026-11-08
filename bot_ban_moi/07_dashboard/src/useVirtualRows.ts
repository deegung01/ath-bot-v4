/**
 * P9-4 §4 + DESIGN_RULES §3 — ẢO HOÁ danh sách: sổ lệnh có thể rất dài, chỉ render hàng TRONG KHUNG NHÌN.
 *
 * Cách làm: đo `scrollTop` của khung cuộn (rAF-throttled), tính cửa sổ `[start, end)` theo chiều cao hàng
 * cố định + `overscan`, và trả về hai khoảng đệm để tổng chiều cao bảng vẫn đúng như bảng đầy đủ
 * (thanh cuộn không nhảy). Không phụ thuộc hover, không animate chiều cao ⇒ không CLS (DESIGN_RULES §3).
 */

import { useCallback, useEffect, useRef, useState } from 'react';

export interface VirtualRows {
  /** Chỉ số hàng đầu tiên nên render (đã trừ overscan). */
  readonly start: number;
  /** Chỉ số hàng SAU hàng cuối cùng nên render. */
  readonly end: number;
  /** Chiều cao đệm phía trên (px). */
  readonly topPad: number;
  /** Chiều cao đệm phía dưới (px). */
  readonly bottomPad: number;
  /** Gắn vào `onScroll` của khung cuộn (nhận cả event của React; rAF-throttled). */
  readonly onScroll: (e?: { readonly currentTarget?: EventTarget | null }) => void;
  readonly totalHeight: number;
}

export function useVirtualRows(count: number, rowHeight: number, viewportHeight: number, overscan = 6): VirtualRows {
  const [scrollTop, setScrollTop] = useState(0);
  const frame = useRef<number | null>(null);

  const onScroll = useCallback((e?: { readonly currentTarget?: EventTarget | null }) => {
    const el = e?.currentTarget;
    if (el === undefined || el === null || !(el instanceof HTMLElement)) return;
    const next = el.scrollTop;
    if (frame.current !== null) return;
    frame.current = window.requestAnimationFrame(() => {
      frame.current = null;
      setScrollTop(next);
    });
  }, []);

  useEffect(
    () => () => {
      if (frame.current !== null) window.cancelAnimationFrame(frame.current);
    },
    []
  );

  const totalHeight = Math.max(0, count) * rowHeight;
  const visible = Math.max(1, Math.ceil(Math.max(1, viewportHeight) / rowHeight));
  const start = Math.max(0, Math.floor(scrollTop / rowHeight) - overscan);
  const end = Math.min(Math.max(0, count), start + visible + overscan * 2);
  return {
    start,
    end,
    topPad: start * rowHeight,
    bottomPad: Math.max(0, totalHeight - end * rowHeight),
    onScroll,
    totalHeight
  };
}
