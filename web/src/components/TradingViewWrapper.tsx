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

import { memo, useEffect, useState, type ReactNode } from 'react';

import { InternalChart } from '../chart/InternalChart';
import {
  buildTvWidgetConfig,
  CANDLE_BARS,
  resolveChartSymbol,
  TIMEFRAMES,
  TV_EMBED_SCRIPT,
  TV_EXTERNAL_ENABLED,
  TV_FALLBACK_NOTE,
  TV_WATCHDOG_MS,
  type ChartPair
} from '../chart/tv';
import type { Poll } from '../poll';
import type { CandlesPayload, V3SignalPayload, V4SignalPayload } from '../types';
import { int, value } from '../format';
import { Btn } from './ui';
import { Skeleton } from './Skeleton';
import { StatusBadge } from './StatusBadge';

type TvState = 'pending' | 'ok' | 'failed';

export interface TradingViewWrapperProps {
  readonly candles: Poll<CandlesPayload>;
  readonly tf: string;
  readonly onTfChange: (tf: string) => void;
  /** Cặp giao dịch đang xem (ETH-USDT / BTC-USDT / SOL-USDT). */
  readonly pair?: ChartPair;
  /** Chiều cao khung biểu đồ (px) — Panel 2 cao hơn khối chi tiết. */
  readonly height?: number;
  /** Chế độ tối giản cho màn Tổng quan (ẩn lưới thông số chi tiết vào <details>). */
  readonly compact?: boolean;
  /** Tín hiệu V4 để vẽ Hard SL, Chandelier Stop, Entry & Regime trên biểu đồ nội bộ. */
  readonly v4Signal?: V4SignalPayload | null;
  /** Tín hiệu V3 fallback (nếu API chưa nâng lên V4). */
  readonly v3Signal?: V3SignalPayload | null;
}

export const TradingViewWrapper = memo(function TradingViewWrapper({
  candles,
  tf,
  onTfChange,
  pair = 'ETH-USDT',
  height = 260,
  compact = false,
  v4Signal = null,
  v3Signal = null
}: TradingViewWrapperProps): ReactNode {
  const [host, setHost] = useState<HTMLDivElement | null>(null);
  const [prefer, setPrefer] = useState<'tv' | 'internal'>('internal');
  const [attempt, setAttempt] = useState(0);
  const [tvState, setTvState] = useState<{ state: TvState; reason: string | null }>({ state: 'pending', reason: null });
  const c = candles.data;
  const resolvedSymbol = resolveChartSymbol(pair);

  /** Nhúng widget ngoài CHỈ khi build đặt VITE_ALLOW_EXTERNAL_TV=true và người vận hành bật thủ công. */
  useEffect(() => {
    if (!TV_EXTERNAL_ENABLED || prefer === 'internal' || host === null || TV_EMBED_SCRIPT === '') return undefined;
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
    script.innerHTML = JSON.stringify(buildTvWidgetConfig(pair));
    script.onerror = () => setTvState({ state: 'failed', reason: 'không nạp được script TradingView (mất mạng hoặc bị chặn)' });
    container.appendChild(script);
    host.appendChild(container);

    const watchdog = window.setTimeout(() => {
      setTvState((cur) =>
        cur.state === 'pending'
          ? { state: 'failed', reason: `widget TradingView không tạo khung trong ${Math.round(TV_WATCHDOG_MS / 1000)} s (thời gian chờ kết nối ${TV_WATCHDOG_MS} ms)` }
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
  }, [host, prefer, attempt, pair]);

  const showTv = TV_EXTERNAL_ENABLED && prefer === 'tv' && tvState.state === 'ok';
  const offline = !showTv;
  const modeText = showTv
    ? `TradingView — dữ liệu thật của TradingView, CHỈ để xem · ${resolvedSymbol}`
    : !TV_EXTERNAL_ENABLED
      ? `Lightweight Charts · 100% nội bộ (/vendor, 0 CDN) · ${resolvedSymbol}`
      : prefer === 'internal'
        ? `biểu đồ NỘI BỘ — ${TV_FALLBACK_NOTE} · ${resolvedSymbol}`
        : tvState.state === 'pending'
          ? `đang thử TradingView (${resolvedSymbol})… (trong lúc chờ hiện biểu đồ nội bộ)`
          : `biểu đồ NỘI BỘ — ${TV_FALLBACK_NOTE} · lý do: ${tvState.reason ?? 'widget không báo lỗi'}`;

  const metadataGrid = c === null ? (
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
        <span className="k">Chế độ cấp nến</span>
        <span className={`v ${c.degraded ? 'warn' : 'good'}`}>
          <span className="num">{c.degraded ? 'DỰ PHÒNG (DEGRADED)' : 'CHUẨN (OK)'}</span>
        </span>
      </div>
      <div className="row">
        <span className="k">khung trả về</span>
        <span className="v none">
          <span className="num">{value(c.timeframe).text}</span>
        </span>
      </div>
    </div>
  );

  return (
    <div className="flex flex-col gap-3 min-w-0">
      <div className="flex items-center gap-2 flex-wrap min-w-0">
        <StatusBadge
          state={
            showTv
              ? 'online'
              : c !== null && !c.degraded && c.count > 0
                ? 'online'
                : c?.degraded
                  ? 'warning'
                  : 'pending'
          }
          label={
            showTv
              ? 'TRADINGVIEW'
              : c !== null && !c.degraded && c.count > 0
                ? 'LIVE · OKX + KRAKEN'
                : c?.degraded
                  ? 'DỰ PHÒNG'
                  : 'ĐANG TẢI'
          }
          srLabel="nguồn biểu đồ"
          hint={modeText}
        />
        <span className="grow" />
        <span className="filters" role="group" aria-label="khung thời gian và nguồn biểu đồ">
          {TIMEFRAMES.map((t) => (
            <Btn small={compact} key={t} onClick={() => onTfChange(t)} pressed={tf === t} title={`Khung ${t} (nến ĐÃ ĐÓNG)`} ariaLabel={`Chọn khung ${t}, nến đã đóng`}>
              {t}
            </Btn>
          ))}
          {TV_EXTERNAL_ENABLED ? (
            <Btn
              small={compact}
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
              {showTv ? 'Nội bộ' : 'Thử TV'}
            </Btn>
          ) : null}
          <Btn
            small={compact}
            onClick={candles.refresh}
            disabled={candles.loading}
            title={candles.loading ? 'đang đọc lại /api/candles…' : 'Đọc lại /api/candles ngay bây giờ'}
            ariaLabel="Đọc lại dữ liệu nến ngay bây giờ"
          >
            {candles.loading ? 'Đang đọc…' : 'Đọc lại'}
          </Btn>
        </span>
      </div>

      {!compact ? (
        <p className={`small m-0 flex items-center gap-1.5 ${showTv ? 'ok-text' : 'text-[var(--text-secondary)]'}`}>
          <span className={`w-1.5 h-1.5 rounded-full ${showTv ? 'bg-[var(--color-trading-green)]' : 'bg-[var(--accent)]'}`} />
          <span>{modeText}</span>
        </p>
      ) : null}

      <div className={compact ? 'chart-canvas-wrap' : undefined}>
        {TV_EXTERNAL_ENABLED ? <div className="tv-host" style={{ height: `${height}px` }} ref={setHost} hidden={!showTv} /> : null}
        <div hidden={showTv}>
          <InternalChart candles={c} pair={pair} v4Signal={v4Signal} v3Signal={v3Signal} tf={tf} />
        </div>
      </div>

      {compact ? (
        <details className="details-disclosure">
          <summary>
            Thông số nến &amp; nguồn ({c?.count ?? 0} nến · {resolvedSymbol})
          </summary>
          <div className="details-disclosure-body">
            <p className={`small m-0 flex items-center gap-1.5 ${showTv ? 'ok-text' : 'text-[var(--text-secondary)]'}`}>
              <span className={`w-1.5 h-1.5 rounded-full ${showTv ? 'bg-[var(--color-trading-green)]' : 'bg-[var(--accent)]'}`} />
              <span>{modeText}</span>
            </p>
            {metadataGrid}
            {c !== null && c.count === 0 ? (
              <p className="msg warn">/api/candles trả count = 0 ⇒ biểu đồ nội bộ để trống.</p>
            ) : null}
            <p className="small m-0">
              {offline ? `Lightweight Charts từ /vendor (0 CDN) · ${TV_FALLBACK_NOTE}. ` : ''}
              Xin {CANDLE_BARS} nến mỗi lần đọc.
            </p>
          </div>
        </details>
      ) : (
        <>
          {metadataGrid}
          {c !== null && c.count === 0 ? (
            <p className="msg warn">/api/candles trả count = 0 ⇒ biểu đồ nội bộ để trống và nói rõ lý do (không vẽ biểu đồ rỗng im lặng).</p>
          ) : null}
          <p className="small m-0">
            {offline ? `Lightweight Charts phục vụ từ /vendor trong chính máy này (0 CDN) · ${TV_FALLBACK_NOTE}. ` : ''}
            dashboard xin {CANDLE_BARS} nến mỗi lần đọc cho {resolvedSymbol}; nút “Đọc lại” gọi /api/candles của API nội bộ.
          </p>
        </>
      )}
    </div>
  );
});
