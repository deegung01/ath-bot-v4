/**
 * P9-4 §4 (DỰ PHÒNG OFFLINE) — biểu đồ nến nội bộ vẽ bằng TradingView **Lightweight Charts** nạp từ
 * `/vendor/lightweight-charts.standalone.production.js`, dữ liệu lấy từ `/api/candles` (nến ĐÃ ĐÓNG của bot).
 *
 * Ràng buộc đã mã hoá:
 *  - chỉ vẽ nến ĐÃ ĐÓNG (API đã bảo đảm; ở đây còn sắp xếp + bỏ trùng `time` để thư viện không ném lỗi);
 *  - trục thời gian theo nến, có tooltip (con trỏ) + chú giải bằng CHỮ (không chỉ màu);
 *  - `count = 0` ⇒ NÓI RÕ LÝ DO, không vẽ biểu đồ rỗng im lặng;
 *  - không nạp được thư viện ⇒ in lỗi bằng chữ, không trắng trang;
 *  - màu lấy từ TOKEN CSS (`--up`, `--down`, `--panel`, …) chứ không rải hex trong component.
 */

import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';

import type { LwcChart, LwcCrosshairParam, LwcNamespace, LwcSeries } from '../lightweight-charts';
import type { CandlesPayload } from '../types';
import { loadLightweightCharts } from './loadLwc';

/** Chiều cao biểu đồ nội bộ (px) — khớp với CSS của khung. */
const CHART_HEIGHT = 280;

/** Đọc token màu từ `:root` (mọi màu phải đi qua token — DESIGN_RULES §6). */
function tokens(): Readonly<Record<string, string>> {
  const css = getComputedStyle(document.documentElement);
  const t = (name: string, fallback: string): string => {
    const v = css.getPropertyValue(name).trim();
    return v === '' ? fallback : v;
  };
  return {
    panel: t('--chart-bg', '#0B0E14'),
    panel2: t('--panel-2', '#121722'),
    border: t('--chart-line', 'rgba(255, 255, 255, 0.08)'),
    text: t('--chart-text', '#F8FAFC'),
    muted: t('--chart-muted', '#94A3B8'),
    up: t('--chart-up', '#00E676'),
    down: t('--chart-down', '#FF3366'),
    grid: t('--chart-line', 'rgba(255, 255, 255, 0.05)')
  };
}

interface Bar {
  readonly time: number;
  readonly open: number;
  readonly high: number;
  readonly low: number;
  readonly close: number;
  readonly volume: number;
}

/** Sắp xếp tăng dần theo `time` + bỏ nến trùng mốc (Lightweight Charts đòi dữ liệu tăng dần, không trùng). */
function normalize(candles: CandlesPayload | null): readonly Bar[] {
  if (candles === null) return [];
  const seen = new Set<number>();
  const out: Bar[] = [];
  for (const c of [...candles.candles].sort((a, b) => a.time - b.time)) {
    if (seen.has(c.time)) continue;
    seen.add(c.time);
    out.push(c);
  }
  return out;
}

export function InternalChart({ candles }: { readonly candles: CandlesPayload | null }): ReactNode {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const chartRef = useRef<LwcChart | null>(null);
  const priceRef = useRef<LwcSeries | null>(null);
  const volRef = useRef<LwcSeries | null>(null);
  const [lib, setLib] = useState<LwcNamespace | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [hover, setHover] = useState<string | null>(null);
  const bars = useMemo(() => normalize(candles), [candles]);

  // 1) Nạp thư viện từ /vendor (một lần cho cả trang).
  useEffect(() => {
    let alive = true;
    loadLightweightCharts()
      .then((l) => {
        if (alive) setLib(l);
      })
      .catch((e: unknown) => {
        if (alive) setError(e instanceof Error ? e.message : String(e));
      });
    return () => {
      alive = false;
    };
  }, []);

  // 2) Dựng biểu đồ khi đã có thư viện + phần tử.
  useEffect(() => {
    const host = hostRef.current;
    if (lib === null || host === null || chartRef.current !== null) return undefined;
    const tok = tokens();
    const chart = lib.createChart(host, {
      layout: { background: { color: tok.panel }, textColor: tok.muted, attributionLogo: false },
      grid: { vertLines: { color: tok.grid }, horzLines: { color: tok.grid } },
      rightPriceScale: { borderColor: tok.border },
      timeScale: { borderColor: tok.border, timeVisible: true, secondsVisible: false },
      crosshair: { horzLine: { color: tok.text }, vertLine: { color: tok.text } },
      width: host.clientWidth === 0 ? 320 : host.clientWidth,
      height: CHART_HEIGHT
    });
    const price = chart.addSeries(lib.CandlestickSeries, {
      upColor: tok.up,
      downColor: tok.down,
      borderVisible: false,
      wickUpColor: tok.up,
      wickDownColor: tok.down
    });
    const volume = chart.addSeries(lib.HistogramSeries, { priceFormat: { type: 'volume' }, priceScaleId: '', color: tok.border });
    volume.priceScale().applyOptions({ scaleMargins: { top: 0.82, bottom: 0 } });
    chart.subscribeCrosshairMove((param: LwcCrosshairParam) => {
      if (param.time === undefined) {
        setHover(null);
        return;
      }
      const bar = param.seriesData.get(price);
      if (bar === undefined || bar.open === undefined || bar.high === undefined || bar.low === undefined || bar.close === undefined) {
        setHover(null);
        return;
      }
      const t = typeof param.time === 'number' ? new Date(param.time * 1000).toISOString().slice(0, 16).replace('T', ' ') : '—';
      setHover(`con trỏ ${t} UTC · O ${bar.open} · H ${bar.high} · L ${bar.low} · C ${bar.close}`);
    });
    chartRef.current = chart;
    priceRef.current = price;
    volRef.current = volume;

    // Không animate width/height khi cửa sổ đổi (DESIGN_RULES §7): chỉ áp lại kích thước.
    const ro = new ResizeObserver(() => {
      if (host.clientWidth > 0) chart.applyOptions({ width: host.clientWidth, height: CHART_HEIGHT });
    });
    ro.observe(host);
    return () => {
      ro.disconnect();
      chart.remove();
      chartRef.current = null;
      priceRef.current = null;
      volRef.current = null;
    };
  }, [lib]);

  // 3) Đổ dữ liệu mỗi lần /api/candles trả bản mới (chỉ nến ĐÃ ĐÓNG).
  useEffect(() => {
    const price = priceRef.current;
    const vol = volRef.current;
    const chart = chartRef.current;
    if (price === null || vol === null || chart === null) return;
    const tok = tokens();
    price.setData(bars.map((b) => ({ time: b.time, open: b.open, high: b.high, low: b.low, close: b.close })));
    vol.setData(bars.map((b) => ({ time: b.time, value: b.volume, color: b.close >= b.open ? tok.up : tok.down })));
    chart.timeScale().fitContent();
  }, [bars, lib]);

  if (error !== null) {
    return <p className="msg err">biểu đồ nội bộ KHÔNG vẽ được: {error} — thư viện được phục vụ từ /vendor (không CDN); nếu tệp thiếu thì đây là lý do hiện tại, không có biểu đồ rỗng giả.</p>;
  }
  if (candles !== null && candles.count === 0) {
    return (
      <p className="msg warn">
        biểu đồ nội bộ để TRỐNG: /api/candles trả count = 0 (không có nến 1H ĐÃ ĐÓNG nào) ⇒ không vẽ biểu đồ rỗng im lặng. Kiểm lại feed
        OKX/Kraken và cửa sổ nến.
      </p>
    );
  }
  return (
    <>
      <div ref={hostRef} className="lwc" role="img" aria-label="Biểu đồ nến nội bộ của bot: nến ĐÃ ĐÓNG, nguồn OKX (chuẩn) + Kraken (đối chiếu)" />
      <p className="small" role="status" aria-live="polite">
        {hover ?? `chưa trỏ con trỏ vào nến nào · ${bars.length} nến đã đóng đang vẽ · thư viện: TradingView Lightweight Charts${lib === null ? ' (đang nạp…)' : ' đã nạp từ /vendor'}`}
      </p>
    </>
  );
}
