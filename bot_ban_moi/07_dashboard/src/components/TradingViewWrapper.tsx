/**
 * TradingViewWrapper — khung biểu đồ nến (Panel 2 + khối §3 ở phần chi tiết dùng CHUNG một cài đặt).
 *
 * Bất biến (brief §4 + DESIGN_RULES §6bis):
 *  - widget TradingView chỉ để **XEM**; bot KHÔNG đọc gì từ nó ⇒ TradingView chết không ảnh hưởng đường giao dịch;
 *  - **watchdog 6000 ms**: hết hạn mà không có `iframe` ⇒ TỰ chuyển sang biểu đồ nội bộ (Lightweight Charts từ
 *    `/vendor`) và ghi rõ lý do; có nút chuyển tay; trạng thái hiện bằng CHỮ + badge (không chỉ màu);
 *  - KHÔNG bao giờ trắng trang; khi chạy bằng dữ liệu nội bộ luôn ghi chú “đang dùng dữ liệu nội bộ (offline)”;
 *  - nút bấm ≥44px (lớp `.tap`) và có `aria-label`.
 */

import { useEffect, useState, type ReactNode } from 'react';

import { InternalChart } from '../chart/InternalChart';
import { CANDLE_BARS, TIMEFRAMES, TV_EMBED_SCRIPT, TV_FALLBACK_NOTE, TV_SYMBOL, TV_WATCHDOG_MS, TV_WIDGET_CONFIG } from '../chart/tv';
import type { Poll } from '../poll';
import type { CandlesPayload } from '../types';
import { int, value } from '../format';
import { Btn } from './ui';
import { Skeleton } from './Skeleton';
import { StatusBadge } from './StatusBadge';

type TvState = 'pending' | 'ok' | 'failed';

export interface TradingViewWrapperProps {
  readonly candles: Poll<CandlesPayload>;
  readonly tf: string;
  readonly onTfChange: (tf: string) => void;
  /** Chiều cao khung biểu đồ (px) — Panel 2 cao hơn khối chi tiết. */
  readonly height?: number;
}

export function TradingViewWrapper({ candles, tf, onTfChange, height = 260 }: TradingViewWrapperProps): ReactNode {
  const [host, setHost] = useState<HTMLDivElement | null>(null);
  const [prefer, setPrefer] = useState<'tv' | 'internal'>('tv');
  const [attempt, setAttempt] = useState(0);
  const [tvState, setTvState] = useState<{ state: TvState; reason: string | null }>({ state: 'pending', reason: null });
  const c = candles.data;

  /** Nhúng widget (DOM dựng bằng tay đúng khuôn `tradingview-widget-container`) + watchdog 6 s. */
  useEffect(() => {
    if (prefer === 'internal' || host === null) return undefined;
    host.textContent = '';
    setTvState({ state: 'pending', reason: null });

    const container = document.createElement('div');
    container.className = 'tv-container';
    const widget = document.createElement('div');
    widget.className = 'tv-widget';
    container.appendChild(widget);
    const script = document.createElement('script');
    script.type = 'text/javascript';
    script.async = true;
    script.src = TV_EMBED_SCRIPT;
    script.innerHTML = JSON.stringify(TV_WIDGET_CONFIG);
    script.onerror = () => setTvState({ state: 'failed', reason: 'không nạp được script TradingView (mất mạng hoặc bị chặn)' });
    container.appendChild(script);
    host.appendChild(container);

    const watchdog = window.setTimeout(() => {
      setTvState((cur) =>
        cur.state === 'pending'
          ? { state: 'failed', reason: `widget TradingView không tạo khung trong ${Math.round(TV_WATCHDOG_MS / 1000)} s (watchdog ${TV_WATCHDOG_MS} ms)` }
          : cur
      );
    }, TV_WATCHDOG_MS);
    const watcher = window.setInterval(() => {
      if (host.querySelector('iframe') !== null) {
        window.clearInterval(watcher);
        setTvState((cur) => (cur.state === 'ok' ? cur : { state: 'ok', reason: null }));
      }
    }, 250);

    return () => {
      window.clearInterval(watcher);
      window.clearTimeout(watchdog);
    };
  }, [host, prefer, attempt]);

  const showTv = prefer === 'tv' && tvState.state === 'ok';
  const offline = !showTv;
  const modeText = showTv
    ? `TradingView — dữ liệu thật của TradingView, CHỈ để xem · ${TV_SYMBOL}`
    : prefer === 'internal'
      ? `biểu đồ NỘI BỘ — ${TV_FALLBACK_NOTE} (người vận hành chọn)`
      : tvState.state === 'pending'
        ? `đang thử TradingView… (trong lúc chờ hiện biểu đồ nội bộ; watchdog ${TV_WATCHDOG_MS} ms)`
        : `biểu đồ NỘI BỘ — ${TV_FALLBACK_NOTE} · lý do: ${tvState.reason ?? 'widget không báo lỗi'}`;

  return (
    <div className="flex flex-col gap-md min-w-0">
      <div className="flex items-center gap-md flex-wrap min-w-0">
        <StatusBadge
          state={showTv ? 'online' : tvState.state === 'pending' ? 'pending' : 'warning'}
          label={showTv ? 'TRADINGVIEW ONLINE' : 'ĐANG DÙNG NỘI BỘ (OFFLINE)'}
          srLabel="nguồn biểu đồ"
          hint={modeText}
        />
        <span className="grow" />
        <span className="filters" role="group" aria-label="khung thời gian và nguồn biểu đồ">
          {TIMEFRAMES.map((t) => (
            <Btn key={t} onClick={() => onTfChange(t)} pressed={tf === t} title={`Khung ${t} (nến ĐÃ ĐÓNG)`} ariaLabel={`Chọn khung ${t}, nến đã đóng`}>
              {t}
            </Btn>
          ))}
          <Btn
            onClick={() => {
              if (showTv) {
                setPrefer('internal');
                return;
              }
              setPrefer('tv');
              setAttempt((n) => n + 1);
            }}
            pressed={showTv}
            title={showTv ? 'Chuyển sang biểu đồ nội bộ (nến của bot)' : 'Thử lại widget TradingView ngay'}
          >
            {showTv ? 'Dùng biểu đồ nội bộ' : 'Thử lại TradingView'}
          </Btn>
          <Btn
            onClick={candles.refresh}
            disabled={candles.loading}
            title={candles.loading ? 'đang đọc lại /api/candles…' : 'Đọc lại /api/candles ngay bây giờ'}
            ariaLabel="Đọc lại dữ liệu nến ngay bây giờ"
          >
            {candles.loading ? 'Đang đọc…' : 'Đọc lại nến'}
          </Btn>
        </span>
      </div>

      <p className={showTv ? 'small ok-text m-0' : 'small warn-text m-0'}>
        {showTv ? '▲ ' : '▼ '}
        {modeText}
      </p>

      <div className="tv-host" style={{ height: `${height}px` }} ref={setHost} hidden={!showTv} />
      <div hidden={showTv}>
        <InternalChart candles={c} />
      </div>

      {c === null ? (
        candles.loading ? (
          <Skeleton rows={3} label="đang tải nến (/api/candles — nến ĐÃ ĐÓNG của bot)…" />
        ) : (
          <p className="small m-0">chưa có bản đọc /api/candles (nến ĐÃ ĐÓNG của bot: OKX là chuẩn, Kraken đối chiếu).</p>
        )
      ) : (
        <div className="grid grid-cols-1 sm:grid-cols-2 gap-sm">
          <div className="row">
            <span className="k">nến nhận / xin</span>
            <span className="v none">
              <span className="num">
                {int(c.count, 'API không trả số nến', '').text} / {int(c.requestedBars, 'API không trả số nến đã xin', '').text}
              </span>
            </span>
          </div>
          <div className="row">
            <span className="k">nguồn nến</span>
            <span className="v none">
              <span className="num">{c.sources.length === 0 ? '— (không nguồn nào trả nến)' : c.sources.join(' + ')}</span>
            </span>
          </div>
          <div className="row">
            <span className="k">cờ degraded §114</span>
            <span className={`v ${c.degraded ? 'warn' : 'good'}`}>
              <span className="num">{c.degraded ? 'DEGRADED' : 'ok'}</span>
            </span>
          </div>
          <div className="row">
            <span className="k">khung trả về</span>
            <span className="v none">
              <span className="num">{value(c.timeframe).text}</span>
            </span>
          </div>
        </div>
      )}

      {c !== null && c.count === 0 ? (
        <p className="msg warn">/api/candles trả count = 0 ⇒ biểu đồ nội bộ để trống và nói rõ lý do (không vẽ biểu đồ rỗng im lặng).</p>
      ) : null}

      <p className="small m-0">
        {offline ? `dự phòng: Lightweight Charts phục vụ từ /vendor trong chính máy này (không CDN) · ${TV_FALLBACK_NOTE}. ` : ''}
        dashboard xin {CANDLE_BARS} nến mỗi lần đọc. Host ngoài duy nhất được gọi: TradingView (đã được chủ dự án duyệt ở mục C11 của SPEC_CONFLICTS);
        nút “Đọc lại nến” gọi /api/candles của API nội bộ.
      </p>
    </div>
  );
}
