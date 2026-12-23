/**
 * BacktestEquityChart — biểu đồ đường cong vốn V4 Equity vs Asset Mua & giữ
 * + biểu đồ Mức sụt giảm (%) dùng local Lightweight Charts 5.2.1 (`/vendor`),
 * đọc màu từ `:root` CSS vars.
 */

import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';

import type { LwcChart, LwcCrosshairParam, LwcNamespace, LwcSeries } from '../lightweight-charts';
import type { V3BacktestPoint, V4BacktestPoint } from '../types';
import { loadLightweightCharts } from './loadLwc';

const EQUITY_HEIGHT = 240;
const DD_HEIGHT = 130;

interface EquityTokens {
  readonly bg: string;
  readonly grid: string;
  readonly text: string;
  readonly muted: string;
  readonly v4: string;
  readonly buyHold: string;
  readonly dd: string;
  readonly ddFill: string;
}

function readTokens(): EquityTokens {
  const css = getComputedStyle(document.documentElement);
  const v = (name: string): string => css.getPropertyValue(name).trim();
  return {
    bg: v('--chart-bg'),
    grid: v('--chart-line'),
    text: v('--chart-text'),
    muted: v('--chart-muted'),
    v4: v('--accent'),
    buyHold: v('--text-secondary'),
    dd: v('--chart-dd') || v('--semantic-danger'),
    ddFill: v('--chart-dd-fill') || 'rgba(248, 113, 113, 0.14)'
  };
}

interface NormalizedPoint {
  readonly time: number;
  readonly v4EquityUsd: number;
  readonly buyHoldEquityUsd: number;
  readonly drawdownPct: number;
}

function toSeconds(rawTs: number): number {
  return rawTs > 1e12 ? Math.floor(rawTs / 1000) : Math.floor(rawTs);
}

/**
 * Fit toàn bộ dữ liệu nhưng chừa lề trái để nhãn năm đầu (vd "2022") không bị cắt ở mép canvas.
 * Dùng trực tiếp logical range theo số điểm (không đọc lại ngay sau fitContent vì fitContent xử lý bất đồng bộ).
 */
function fitWithLeftLabelPadding(chart: LwcChart, totalPoints: number): void {
  if (totalPoints <= 0) {
    chart.timeScale().fitContent();
    return;
  }
  const pad = Math.max(3, Math.round(totalPoints * 0.045));
  chart.timeScale().setVisibleLogicalRange({ from: -pad, to: totalPoints - 1 });
}

function fmtUsdValue(v: number): string {
  const abs = Math.abs(v).toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
  return `${v < 0 ? '-' : ''}$${abs}`;
}

/** Trục thời gian: năm `YYYY` (đồng nhất, không bị cắt nhãn ở mép trái), tháng `Thg 7`, ngày `18/12`. */
function yearTickFormatter(time: unknown, tickMarkType: number): string | null {
  const dt = typeof time === 'number'
    ? new Date(time * 1000)
    : time !== null && typeof time === 'object'
      ? (() => {
          const rec = time as { readonly year?: number; readonly month?: number; readonly day?: number };
          if (typeof rec.year !== 'number') return null;
          return new Date(Date.UTC(rec.year, (rec.month ?? 1) - 1, rec.day ?? 1));
        })()
      : null;
  if (dt === null || Number.isNaN(dt.getTime())) return null;
  if (tickMarkType === 0) return `${dt.getUTCFullYear()}`;
  if (tickMarkType === 1) return `Thg ${dt.getUTCMonth() + 1}`;
  if (tickMarkType === 2) return `${dt.getUTCDate()}/${dt.getUTCMonth() + 1}`;
  return `${dt.getUTCHours()}h`;
}

function normalizePoints(points: readonly (V4BacktestPoint | V3BacktestPoint)[]): readonly NormalizedPoint[] {
  const mapped: { time: number; v4EquityUsd: number; buyHoldEquityUsd: number; drawdownPct: number | null }[] = [];
  for (const p of points) {
    const rawTs = 'ts' in p ? p.ts : p.time;
    const v4Eq = 'v4EquityUsd' in p ? p.v4EquityUsd : p.v3EquityUsd;
    const bhEq = p.buyHoldEquityUsd;
    if (!Number.isFinite(rawTs) || !Number.isFinite(v4Eq) || !Number.isFinite(bhEq)) continue;
    const dd = 'drawdownPct' in p && Number.isFinite(p.drawdownPct) ? (p.drawdownPct > 0 ? -p.drawdownPct : p.drawdownPct) : null;
    mapped.push({
      time: toSeconds(rawTs),
      v4EquityUsd: v4Eq,
      buyHoldEquityUsd: bhEq,
      drawdownPct: dd
    });
  }
  mapped.sort((a, b) => a.time - b.time);
  const seen = new Set<number>();
  const out: NormalizedPoint[] = [];
  let peak = 0;
  for (const item of mapped) {
    if (seen.has(item.time)) continue;
    seen.add(item.time);
    if (item.v4EquityUsd > peak) peak = item.v4EquityUsd;
    const computedDd = peak > 0 ? -((peak - item.v4EquityUsd) / peak) * 100 : 0;
    out.push({
      time: item.time,
      v4EquityUsd: item.v4EquityUsd,
      buyHoldEquityUsd: item.buyHoldEquityUsd,
      drawdownPct: item.drawdownPct ?? Math.min(0, computedDd)
    });
  }
  return out;
}

export function BacktestEquityChart({
  points,
  pair = 'ETH-USDT',
  label,
  buyHoldLabel: buyHoldLabelProp,
  pointLabel = '1H',
  showDrawdown = true,
  rangeStartMs = null
}: {
  readonly points: readonly (V4BacktestPoint | V3BacktestPoint)[];
  readonly pair?: string;
  readonly label?: string;
  /** Nhãn đường mua & giữ khi không phải một cặp (vd `Rổ chia đều` cho backtest xoay vòng 1D). */
  readonly buyHoldLabel?: string;
  /** Khung thời gian của mỗi điểm (vd `1H`, `1D`) — chỉ để ghi chú dưới biểu đồ. */
  readonly pointLabel?: string;
  readonly showDrawdown?: boolean;
  /** Mốc bắt đầu dữ liệu (ms) — thêm mốc ngày 01/01 của năm đầu lên trục để năm đó luôn có nhãn. */
  readonly rangeStartMs?: number | null;
}): ReactNode {
  const hostRef = useRef<HTMLDivElement | null>(null);
  const ddHostRef = useRef<HTMLDivElement | null>(null);
  const chartRef = useRef<LwcChart | null>(null);
  const ddChartRef = useRef<LwcChart | null>(null);
  const v4Ref = useRef<LwcSeries | null>(null);
  const bhRef = useRef<LwcSeries | null>(null);
  const ddSeriesRef = useRef<LwcSeries | null>(null);
  const [lib, setLib] = useState<LwcNamespace | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [hover, setHover] = useState<string | null>(null);
  const [ddHover, setDdHover] = useState<string | null>(null);

  const assetLabel = (label ?? pair.replace('-USDT', '')) || 'ETH';
  const buyHoldLabel = buyHoldLabelProp ?? `${assetLabel} Mua & giữ`;
  const buyHoldLabelRef = useRef<string>(buyHoldLabel);
  buyHoldLabelRef.current = buyHoldLabel;
  const sorted = useMemo(() => normalizePoints(points), [points]);
  const isEmpty = error !== null || sorted.length === 0;

  /**
   * Mốc năm đầu tiên (vd 2022) thường bị thiếu vì đường vốn bắt đầu SAU warm-up (giữa năm), trong khi
   * dữ liệu vẫn phủ ngày 01/01. Chèn 2 điểm trắng (trước 01/01 năm đầu + đúng 01/01) để trục thời gian
   * có tick năm đó mà không bịa giá trị vốn.
   */
  const axisWhitespace = useMemo((): readonly { readonly time: number }[] => {
    if (sorted.length === 0) return [];
    const first = sorted[0]?.time;
    const last = sorted[sorted.length - 1]?.time;
    if (first === undefined || last === undefined) return [];
    const firstYear = new Date(first * 1000).getUTCFullYear();
    const lastYear = new Date(last * 1000).getUTCFullYear();
    const rangeStart =
      rangeStartMs !== null && Number.isFinite(rangeStartMs)
        ? toSeconds(rangeStartMs)
        : Date.UTC(firstYear, 0, 1) / 1000;
    const out: { time: number }[] = [];
    for (let year = firstYear; year <= lastYear; year += 1) {
      const yearStart = Date.UTC(year, 0, 1) / 1000;
      if (yearStart >= first || yearStart < rangeStart) continue;
      out.push({ time: yearStart - 86_400 * 21 }, { time: yearStart });
    }
    return out;
  }, [sorted, rangeStartMs]);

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

  useEffect(() => {
    const host = hostRef.current;
    if (lib === null || isEmpty || host === null || chartRef.current !== null) return undefined;
    const tok = readTokens();
    const chart = lib.createChart(host, {
      layout: { background: { color: tok.bg }, textColor: tok.muted, attributionLogo: false },
      grid: { vertLines: { color: tok.grid }, horzLines: { color: tok.grid } },
      rightPriceScale: { borderColor: tok.grid },
      timeScale: { borderColor: tok.grid, timeVisible: true, secondsVisible: false, tickMarkFormatter: yearTickFormatter },
      crosshair: { horzLine: { color: tok.text }, vertLine: { color: tok.text } },
      width: host.clientWidth === 0 ? 320 : host.clientWidth,
      height: EQUITY_HEIGHT
    });

    const usdFormat = {
      type: 'custom' as const,
      minMove: 0.01,
      formatter: (price: number) => fmtUsdValue(Number(price))
    };
    const v4Series = chart.addSeries(lib.LineSeries, {
      color: tok.v4,
      lineWidth: 2,
      priceLineVisible: false,
      lastValueVisible: true,
      priceFormat: usdFormat,
      title: 'V4'
    });
    const bhSeries = chart.addSeries(lib.LineSeries, {
      color: tok.buyHold,
      lineWidth: 1,
      lineStyle: lib.LineStyle?.Dashed ?? 2,
      priceLineVisible: false,
      lastValueVisible: true,
      priceFormat: usdFormat,
      title: buyHoldLabelRef.current
    });

    chart.subscribeCrosshairMove((param: LwcCrosshairParam) => {
      if (param.time === undefined) {
        setHover(null);
        return;
      }
      const v4Val = param.seriesData.get(v4Series)?.value;
      const bhVal = param.seriesData.get(bhSeries)?.value;
      if (v4Val === undefined && bhVal === undefined) {
        setHover(null);
        return;
      }
      const t = typeof param.time === 'number'
        ? new Date(param.time * 1000).toISOString().slice(0, 16).replace('T', ' ')
        : '—';
      const v4Txt = v4Val !== undefined ? fmtUsdValue(v4Val) : '—';
      const bhTxt = bhVal !== undefined ? fmtUsdValue(bhVal) : '—';
      setHover(`${t} UTC · V4 ${v4Txt} · ${buyHoldLabelRef.current} ${bhTxt}`);
    });

    chartRef.current = chart;
    v4Ref.current = v4Series;
    bhRef.current = bhSeries;

    const ro = new ResizeObserver(() => {
      if (host.clientWidth > 0) chart.applyOptions({ width: host.clientWidth, height: EQUITY_HEIGHT });
    });
    ro.observe(host);

    return () => {
      ro.disconnect();
      chart.remove();
      chartRef.current = null;
      v4Ref.current = null;
      bhRef.current = null;
    };
  }, [lib, isEmpty]);

  useEffect(() => {
    if (isEmpty) return;
    bhRef.current?.applyOptions({ title: buyHoldLabel });
  }, [assetLabel, buyHoldLabel, lib, isEmpty]);

  useEffect(() => {
    const host = ddHostRef.current;
    if (!showDrawdown || lib === null || isEmpty || host === null || ddChartRef.current !== null) return undefined;
    const tok = readTokens();
    const ddChart = lib.createChart(host, {
      layout: { background: { color: tok.bg }, textColor: tok.muted, attributionLogo: false },
      grid: { vertLines: { color: tok.grid }, horzLines: { color: tok.grid } },
      rightPriceScale: { borderColor: tok.grid },
      timeScale: { borderColor: tok.grid, timeVisible: true, secondsVisible: false, tickMarkFormatter: yearTickFormatter },
      crosshair: { horzLine: { color: tok.text }, vertLine: { color: tok.text } },
      width: host.clientWidth === 0 ? 320 : host.clientWidth,
      height: DD_HEIGHT
    });

    const seriesDef = lib.AreaSeries ?? lib.LineSeries;
    const ddSeries = ddChart.addSeries(
      seriesDef,
      lib.AreaSeries
        ? {
            lineColor: tok.dd,
            topColor: 'rgba(248, 113, 113, 0.02)',
            bottomColor: tok.ddFill,
            lineWidth: 2,
            priceLineVisible: false,
            lastValueVisible: true,
            title: 'Mức sụt giảm (%)',
            priceFormat: {
              type: 'custom',
              minMove: 0.01,
              formatter: (price: number) => `${Number(price).toFixed(2)}%`
            }
          }
        : {
            color: tok.dd,
            lineWidth: 2,
            priceLineVisible: false,
            lastValueVisible: true,
            title: 'Mức sụt giảm (%)',
            priceFormat: {
              type: 'custom',
              minMove: 0.01,
              formatter: (price: number) => `${Number(price).toFixed(2)}%`
            }
          }
    );

    ddChart.subscribeCrosshairMove((param: LwcCrosshairParam) => {
      if (param.time === undefined) {
        setDdHover(null);
        return;
      }
      const ddVal = param.seriesData.get(ddSeries)?.value;
      if (ddVal === undefined) {
        setDdHover(null);
        return;
      }
      const t = typeof param.time === 'number'
        ? new Date(param.time * 1000).toISOString().slice(0, 16).replace('T', ' ')
        : '—';
      setDdHover(`${t} UTC · Mức sụt giảm ${ddVal.toFixed(2)}%`);
    });

    ddChartRef.current = ddChart;
    ddSeriesRef.current = ddSeries;

    const ro = new ResizeObserver(() => {
      if (host.clientWidth > 0) ddChart.applyOptions({ width: host.clientWidth, height: DD_HEIGHT });
    });
    ro.observe(host);

    return () => {
      ro.disconnect();
      ddChart.remove();
      ddChartRef.current = null;
      ddSeriesRef.current = null;
    };
  }, [lib, showDrawdown, isEmpty]);

  useEffect(() => {
    if (isEmpty) return;
    const chart = chartRef.current;
    const v4Series = v4Ref.current;
    const bhSeries = bhRef.current;
    if (chart !== null && v4Series !== null && bhSeries !== null) {
      if (hostRef.current !== null && hostRef.current.clientWidth > 0) {
        chart.applyOptions({ width: hostRef.current.clientWidth, height: EQUITY_HEIGHT });
      }
      v4Series.setData([...axisWhitespace, ...sorted.map((p) => ({ time: p.time, value: p.v4EquityUsd }))]);
      bhSeries.setData([...axisWhitespace, ...sorted.map((p) => ({ time: p.time, value: p.buyHoldEquityUsd }))]);
      fitWithLeftLabelPadding(chart, axisWhitespace.length + sorted.length);
    }
    const ddChart = ddChartRef.current;
    const ddSeries = ddSeriesRef.current;
    if (showDrawdown && ddChart !== null && ddSeries !== null) {
      if (ddHostRef.current !== null && ddHostRef.current.clientWidth > 0) {
        ddChart.applyOptions({ width: ddHostRef.current.clientWidth, height: DD_HEIGHT });
      }
      ddSeries.setData([...axisWhitespace, ...sorted.map((p) => ({ time: p.time, value: p.drawdownPct }))]);
      fitWithLeftLabelPadding(ddChart, axisWhitespace.length + sorted.length);
    }
  }, [sorted, axisWhitespace, lib, showDrawdown, isEmpty]);

  if (error !== null) {
    return (
      <p className="msg err" title={error}>
        Không vẽ được biểu đồ đường cong vốn — hãy tải lại trang hoặc thử lại sau.
      </p>
    );
  }

  if (sorted.length === 0) {
    return (
      <div className="empty">
        <p className="empty-title">Chưa có dữ liệu đường cong vốn</p>
        <p className="s m-0">Chưa có điểm dữ liệu để vẽ biểu đồ.</p>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-3 min-w-0">
      <div className="flex flex-col gap-2 min-w-0">
        <div className="chart-legend" aria-label="Chú giải đường cong vốn">
          <span className="chart-legend-item">
            <span className="chart-swatch ema168" />
            Tài sản V4 (USD)
          </span>
          <span className="chart-legend-item">
            <span className="chart-swatch muted" />
            {buyHoldLabel} (USD, nét đứt)
          </span>
        </div>
        <div
          ref={hostRef}
          className="lwc"
          role="img"
          aria-label={`Biểu đồ so sánh vốn mô phỏng V4 và ${buyHoldLabel}`}
        />
        <p className="small font-mono tabular-nums m-0" role="status" aria-live="polite">
          {hover ?? `Di chuột vào biểu đồ để xem từng mốc · ${sorted.length} điểm dữ liệu ${pointLabel}`}
        </p>
      </div>

      {showDrawdown ? (
        <div className="flex flex-col gap-1.5 min-w-0">
          <div className="chart-legend" aria-label="Chú giải Mức sụt giảm">
            <span className="chart-legend-item">
              <span className="chart-swatch sl" />
              Mức sụt giảm (%)
            </span>
          </div>
          <div
            ref={ddHostRef}
            className="lwc"
            role="img"
            aria-label="Biểu đồ mức sụt giảm (%) so với đỉnh trước đó"
          />
          <p className="small font-mono tabular-nums m-0" role="status" aria-live="polite">
            {ddHover ?? 'Mức sụt giảm so với đỉnh trước đó theo thời gian (0% = đang ở đỉnh mới)'}
          </p>
        </div>
      ) : null}
    </div>
  );
}
