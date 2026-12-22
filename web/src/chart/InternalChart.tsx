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

import type { LwcChart, LwcCrosshairParam, LwcNamespace, LwcPriceLine, LwcSeries } from '../lightweight-charts';
import type { CandlesPayload, V3SignalPayload, V4SignalPayload } from '../types';
import { loadLightweightCharts } from './loadLwc';

/** Chiều cao biểu đồ nội bộ (px) — khớp với CSS của khung. */
const CHART_HEIGHT = 280;

interface ChartTokens {
  readonly panel: string;
  readonly border: string;
  readonly text: string;
  readonly muted: string;
  readonly up: string;
  readonly down: string;
  readonly grid: string;
  readonly ema168: string;
  readonly ema480: string;
  readonly sl: string;
  readonly trail: string;
  readonly accent: string;
}

/** Đọc token màu từ `:root` (mọi màu phải đi qua CSS variables — không hardcode hex trong TSX). */
function tokens(): ChartTokens {
  const css = getComputedStyle(document.documentElement);
  const t = (name: string): string => css.getPropertyValue(name).trim();
  return {
    panel: t('--chart-bg'),
    border: t('--chart-line'),
    text: t('--chart-text'),
    muted: t('--chart-muted'),
    up: t('--chart-up'),
    down: t('--chart-down'),
    grid: t('--chart-line'),
    ema168: t('--chart-ema168'),
    ema480: t('--chart-ema480'),
    sl: t('--chart-sl'),
    trail: t('--chart-trail'),
    accent: t('--accent')
  };
}

function fmtChartPrice(v: number): string {
  return v >= 10 ? v.toFixed(2) : v.toFixed(4);
}

/** Tính chuỗi EMA theo đúng công thức `v3_engine.rs` (`out[0] = closes[0]`, `k = 2/(period+1)`). */
function emaSeries(closes: readonly number[], period: number): number[] {
  if (closes.length === 0) return [];
  const first = closes[0];
  if (first === undefined || !Number.isFinite(first)) return [];
  const k = 2 / (period + 1);
  const out: number[] = [first];
  for (let i = 1; i < closes.length; i++) {
    const prev = out[i - 1] ?? first;
    const cur = closes[i];
    const val = cur !== undefined && Number.isFinite(cur) ? cur * k + prev * (1 - k) : prev;
    out.push(val);
  }
  return out;
}

interface Bar {
  readonly time: number;
  readonly open: number;
  readonly high: number;
  readonly low: number;
  readonly close: number;
  readonly volume: number;
}

/** Sắp xếp tăng dần theo `time` + bỏ nến trùng mốc hoặc có OHLC/time không hữu hạn (Lightweight Charts đòi số hữu hạn, tăng dần, không trùng). */
function normalize(candles: CandlesPayload | null): readonly Bar[] {
  if (candles === null || !Array.isArray(candles.candles)) return [];
  const seen = new Set<number>();
  const valid = candles.candles.filter(
    (c) =>
      Number.isFinite(c.time) &&
      Number.isFinite(c.open) &&
      Number.isFinite(c.high) &&
      Number.isFinite(c.low) &&
      Number.isFinite(c.close)
  );
  const out: Bar[] = [];
  for (const c of valid.sort((a, b) => a.time - b.time)) {
    if (seen.has(c.time)) continue;
    seen.add(c.time);
    out.push(Number.isFinite(c.volume) ? c : { ...c, volume: 0 });
  }
  return out;
}

export function InternalChart({
  candles,
  pair = 'ETH-USDT',
  v4Signal = null,
  v3Signal = null,
  tf = '1H',
  compact = false
}: {
  readonly candles: CandlesPayload | null;
  readonly pair?: string;
  readonly v4Signal?: V4SignalPayload | null;
  readonly v3Signal?: V3SignalPayload | null;
  readonly tf?: string;
  readonly compact?: boolean;
}): ReactNode {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const chartRef = useRef<LwcChart | null>(null);
  const priceRef = useRef<LwcSeries | null>(null);
  const volRef = useRef<LwcSeries | null>(null);
  const ema168Ref = useRef<LwcSeries | null>(null);
  const ema480Ref = useRef<LwcSeries | null>(null);
  const hardSlLineRef = useRef<LwcPriceLine | null>(null);
  const trailLineRef = useRef<LwcPriceLine | null>(null);
  const entryLineRef = useRef<LwcPriceLine | null>(null);
  const [lib, setLib] = useState<LwcNamespace | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [hover, setHover] = useState<string | null>(null);
  const bars = useMemo(() => normalize(candles), [candles]);
  const showEma = tf === '1H';
  const pairLabel = pair.replace('-', ' / ');
  const isEmpty = error !== null || (candles !== null && candles.count === 0);

  const stopLevels = useMemo(() => {
    if (v4Signal !== null) {
      const lv = v4Signal.levels;
      const hardSlPx = lv.hardSlPrice !== null && Number.isFinite(lv.hardSlPrice) && lv.hardSlPrice > 0 ? lv.hardSlPrice : null;
      const chandelierPx =
        lv.chandelierStopPrice !== null && Number.isFinite(lv.chandelierStopPrice) && lv.chandelierStopPrice > 0
          ? lv.chandelierStopPrice
          : null;
      const entryPx =
        lv.active && lv.entryPrice !== null && Number.isFinite(lv.entryPrice) && lv.entryPrice > 0
          ? lv.entryPrice
          : null;
      return { hardSlPx, chandelierPx, entryPx, isV4: true };
    }
    const st = v3Signal?.state;
    const sigHardSl = v3Signal?.signal?.hardSlPx ?? null;
    const hardSlPx =
      st && st.active && st.hard_sl_px > 0
        ? st.hard_sl_px
        : st && !st.active && sigHardSl !== null && sigHardSl > 0
          ? sigHardSl
          : null;
    const chandelierPx =
      st && st.active && st.entry_px > 0 && st.peak_px >= st.entry_px * 1.04
        ? Math.max(st.hard_sl_px, st.peak_px * 0.97)
        : null;
    const entryPx = st && st.active && st.entry_px > 0 ? st.entry_px : null;
    return { hardSlPx, chandelierPx, entryPx, isV4: false };
  }, [v4Signal, v3Signal]);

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
    if (lib === null || isEmpty || host === null || chartRef.current !== null) return undefined;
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
    const ema168 = chart.addSeries(lib.LineSeries, {
      color: tok.ema168,
      lineWidth: 1,
      lastValueVisible: false,
      priceLineVisible: false,
      crosshairMarkerVisible: false
    });
    const ema480 = chart.addSeries(lib.LineSeries, {
      color: tok.ema480,
      lineWidth: 1,
      lastValueVisible: false,
      priceLineVisible: false,
      crosshairMarkerVisible: false
    });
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
      setHover(`${t} UTC · Mở $${fmtChartPrice(bar.open)} · Cao $${fmtChartPrice(bar.high)} · Thấp $${fmtChartPrice(bar.low)} · Đóng $${fmtChartPrice(bar.close)}`);
    });
    chartRef.current = chart;
    priceRef.current = price;
    volRef.current = volume;
    ema168Ref.current = ema168;
    ema480Ref.current = ema480;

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
      ema168Ref.current = null;
      ema480Ref.current = null;
      hardSlLineRef.current = null;
      trailLineRef.current = null;
      entryLineRef.current = null;
    };
  }, [lib, isEmpty]);

  // 3) Đổ dữ liệu mỗi lần /api/candles trả bản mới (chỉ nến ĐÃ ĐÓNG).
  useEffect(() => {
    const price = priceRef.current;
    const vol = volRef.current;
    const ema168 = ema168Ref.current;
    const ema480 = ema480Ref.current;
    const chart = chartRef.current;
    if (price === null || vol === null || ema168 === null || ema480 === null || chart === null || isEmpty) return;
    if (hostRef.current !== null && hostRef.current.clientWidth > 0) {
      chart.applyOptions({ width: hostRef.current.clientWidth, height: CHART_HEIGHT });
    }
    const tok = tokens();
    price.setData(bars.map((b) => ({ time: b.time, open: b.open, high: b.high, low: b.low, close: b.close })));
    vol.setData(bars.map((b) => ({ time: b.time, value: b.volume, color: b.close >= b.open ? tok.up : tok.down })));
    if (showEma && bars.length > 0) {
      const closes = bars.map((b) => b.close);
      const e168 = emaSeries(closes, 168);
      const e480 = emaSeries(closes, 480);
      ema168.setData(bars.map((b, i) => ({ time: b.time, value: e168[i] ?? b.close })));
      ema480.setData(bars.map((b, i) => ({ time: b.time, value: e480[i] ?? b.close })));
    } else {
      ema168.setData([]);
      ema480.setData([]);
    }
    chart.timeScale().fitContent();
  }, [bars, showEma, lib, isEmpty]);

  // 4) Vẽ / cập nhật đường Hard SL, Chandelier Stop & Entry từ V4/V3 signal.
  useEffect(() => {
    const price = priceRef.current;
    if (price === null || lib === null || isEmpty) return;
    if (hardSlLineRef.current !== null) {
      price.removePriceLine(hardSlLineRef.current);
      hardSlLineRef.current = null;
    }
    if (trailLineRef.current !== null) {
      price.removePriceLine(trailLineRef.current);
      trailLineRef.current = null;
    }
    if (entryLineRef.current !== null) {
      price.removePriceLine(entryLineRef.current);
      entryLineRef.current = null;
    }
    if (bars.length === 0) return;
    const tok = tokens();
    if (stopLevels.hardSlPx !== null && Number.isFinite(stopLevels.hardSlPx)) {
      hardSlLineRef.current = price.createPriceLine({
        price: stopLevels.hardSlPx,
        color: tok.sl,
        lineWidth: 1,
        lineStyle: lib.LineStyle?.Dashed ?? 2,
        axisLabelVisible: true,
        title: 'Hard SL'
      });
    }
    if (stopLevels.chandelierPx !== null && Number.isFinite(stopLevels.chandelierPx)) {
      trailLineRef.current = price.createPriceLine({
        price: stopLevels.chandelierPx,
        color: tok.trail,
        lineWidth: 1,
        lineStyle: lib.LineStyle?.Dotted ?? 1,
        axisLabelVisible: true,
        title: 'Chandelier'
      });
    }
    if (stopLevels.entryPx !== null && Number.isFinite(stopLevels.entryPx)) {
      entryLineRef.current = price.createPriceLine({
        price: stopLevels.entryPx,
        color: tok.accent,
        lineWidth: 1,
        lineStyle: lib.LineStyle?.Solid ?? 0,
        axisLabelVisible: true,
        title: 'Entry'
      });
    }
  }, [stopLevels, bars.length, lib, isEmpty]);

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
  const slope24h = v4Signal?.indicators?.ema480Slope24h ?? null;
  return (
    <>
      <div className="chart-legend" aria-label="Chú giải lớp phủ biểu đồ">
        <span className="chart-legend-item text-[var(--text-primary)] font-semibold">{pairLabel}</span>
        {stopLevels.entryPx !== null ? (
          <span className="chart-legend-item">
            <span className="chart-swatch ema168" />
            Entry ${fmtChartPrice(stopLevels.entryPx)}
          </span>
        ) : null}
        {stopLevels.hardSlPx !== null ? (
          <span className="chart-legend-item">
            <span className="chart-swatch sl" />
            Hard SL ${fmtChartPrice(stopLevels.hardSlPx)}
          </span>
        ) : null}
        {stopLevels.chandelierPx !== null ? (
          <span className="chart-legend-item">
            <span className="chart-swatch trail" />
            Chandelier ${fmtChartPrice(stopLevels.chandelierPx)}
          </span>
        ) : null}
        {!compact ? (
          <>
            {showEma ? (
              <>
                <span className="chart-legend-item">
                  <span className="chart-swatch ema168" />
                  EMA 168
                </span>
                <span className="chart-legend-item">
                  <span className="chart-swatch ema480" />
                  EMA 480
                </span>
              </>
            ) : (
              <span className="chart-legend-item">EMA 168/480: chỉ vẽ trên khung 1H</span>
            )}
            {v4Signal !== null ? (
              <span className="chart-legend-item">
                {v4Signal.regime} ({v4Signal.dwellBars}b)
                {slope24h !== null && Number.isFinite(slope24h)
                  ? ` · Slope24h ${slope24h >= 0 ? '+' : ''}${slope24h.toFixed(1)} bps`
                  : ''}
              </span>
            ) : null}
            {showEma && bars.length > 0 && bars.length < 480 ? (
              <span className="s">Warm-up EMA 480: {bars.length}/480 nến 1H</span>
            ) : null}
          </>
        ) : null}
      </div>
      <div ref={hostRef} className="lwc" role="img" aria-label={`Biểu đồ nến nội bộ ${pairLabel}: nến ĐÃ ĐÓNG, nguồn OKX + Kraken`} />
      <p className="small font-mono tabular-nums chart-ohlc-line" role="status" aria-live="polite">
        {hover ??
          (bars.length > 0
            ? (() => {
                const last = bars[bars.length - 1]!;
                return `Mở $${fmtChartPrice(last.open)} · Cao $${fmtChartPrice(last.high)} · Thấp $${fmtChartPrice(last.low)} · Đóng $${fmtChartPrice(last.close)} · ${bars.length} nến`;
              })()
            : 'Đang tải dữ liệu nến…')}
      </p>
    </>
  );
}
