/**
 * BacktestEquityChart — biểu đồ đường cong vốn V4 Equity vs Asset Buy & Hold
 * + biểu đồ Underwater Drawdown (%) dùng local Lightweight Charts 5.2.1 (`/vendor`),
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
  showDrawdown = true
}: {
  readonly points: readonly (V4BacktestPoint | V3BacktestPoint)[];
  readonly pair?: string;
  readonly showDrawdown?: boolean;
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

  const assetLabel = pair.replace('-USDT', '') || 'ETH';
  const assetLabelRef = useRef<string>(assetLabel);
  assetLabelRef.current = assetLabel;
  const sorted = useMemo(() => normalizePoints(points), [points]);
  const isEmpty = error !== null || sorted.length === 0;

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
      timeScale: { borderColor: tok.grid, timeVisible: true, secondsVisible: false },
      crosshair: { horzLine: { color: tok.text }, vertLine: { color: tok.text } },
      width: host.clientWidth === 0 ? 320 : host.clientWidth,
      height: EQUITY_HEIGHT
    });

    const v4Series = chart.addSeries(lib.LineSeries, {
      color: tok.v4,
      lineWidth: 2,
      priceLineVisible: false,
      lastValueVisible: true,
      title: 'V4'
    });
    const bhSeries = chart.addSeries(lib.LineSeries, {
      color: tok.buyHold,
      lineWidth: 1,
      lineStyle: lib.LineStyle?.Dashed ?? 2,
      priceLineVisible: false,
      lastValueVisible: true,
      title: `${assetLabelRef.current} B&H`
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
      const v4Txt = v4Val !== undefined ? `$${v4Val.toFixed(2)}` : '—';
      const bhTxt = bhVal !== undefined ? `$${bhVal.toFixed(2)}` : '—';
      setHover(`${t} UTC · V4 Equity ${v4Txt} · ${assetLabelRef.current} B&H ${bhTxt}`);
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
    bhRef.current?.applyOptions({ title: `${assetLabel} B&H` });
  }, [assetLabel, lib, isEmpty]);

  useEffect(() => {
    const host = ddHostRef.current;
    if (!showDrawdown || lib === null || isEmpty || host === null || ddChartRef.current !== null) return undefined;
    const tok = readTokens();
    const ddChart = lib.createChart(host, {
      layout: { background: { color: tok.bg }, textColor: tok.muted, attributionLogo: false },
      grid: { vertLines: { color: tok.grid }, horzLines: { color: tok.grid } },
      rightPriceScale: { borderColor: tok.grid },
      timeScale: { borderColor: tok.grid, timeVisible: true, secondsVisible: false },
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
            title: 'DD %'
          }
        : {
            color: tok.dd,
            lineWidth: 2,
            priceLineVisible: false,
            lastValueVisible: true,
            title: 'DD %'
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
      setDdHover(`${t} UTC · Underwater Drawdown ${ddVal.toFixed(2)}%`);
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
      v4Series.setData(sorted.map((p) => ({ time: p.time, value: p.v4EquityUsd })));
      bhSeries.setData(sorted.map((p) => ({ time: p.time, value: p.buyHoldEquityUsd })));
      chart.timeScale().fitContent();
    }
    const ddChart = ddChartRef.current;
    const ddSeries = ddSeriesRef.current;
    if (showDrawdown && ddChart !== null && ddSeries !== null) {
      if (ddHostRef.current !== null && ddHostRef.current.clientWidth > 0) {
        ddChart.applyOptions({ width: ddHostRef.current.clientWidth, height: DD_HEIGHT });
      }
      ddSeries.setData(sorted.map((p) => ({ time: p.time, value: p.drawdownPct })));
      ddChart.timeScale().fitContent();
    }
  }, [sorted, lib, showDrawdown, isEmpty]);

  if (error !== null) {
    return (
      <p className="msg err">
        Không vẽ được biểu đồ đường cong vốn: {error} — thư viện Lightweight Charts nạp từ /vendor (không CDN).
      </p>
    );
  }

  if (sorted.length === 0) {
    return (
      <div className="empty">
        <p className="empty-title">Chưa có dữ liệu đường cong vốn</p>
        <p className="s m-0">API /api/v4/backtest chưa trả điểm nến nào để vẽ.</p>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-3 min-w-0">
      <div className="flex flex-col gap-2 min-w-0">
        <div className="chart-legend" aria-label="Chú giải đường cong vốn">
          <span className="chart-legend-item">
            <span className="chart-swatch ema168" />
            V4 Equity (USD)
          </span>
          <span className="chart-legend-item">
            <span className="chart-swatch muted" />
            {assetLabel} Buy &amp; Hold (USD, nét đứt)
          </span>
        </div>
        <div
          ref={hostRef}
          className="lwc"
          role="img"
          aria-label={`Biểu đồ so sánh đường cong vốn V4 Equity và ${assetLabel} Buy & Hold`}
        />
        <p className="small font-mono tabular-nums m-0" role="status" aria-live="polite">
          {hover ?? `Di chuột vào biểu đồ để xem từng mốc · ${sorted.length} điểm dữ liệu 1H · Lightweight Charts local (/vendor)`}
        </p>
      </div>

      {showDrawdown ? (
        <div className="flex flex-col gap-1.5 min-w-0">
          <div className="chart-legend" aria-label="Chú giải Underwater Drawdown">
            <span className="chart-legend-item">
              <span className="chart-swatch sl" />
              Underwater Drawdown (%)
            </span>
          </div>
          <div
            ref={ddHostRef}
            className="lwc"
            role="img"
            aria-label="Biểu đồ Underwater Drawdown (%) từ đỉnh HWM"
          />
          <p className="small font-mono tabular-nums m-0" role="status" aria-live="polite">
            {ddHover ?? 'Sụt giảm đỉnh-đáy theo thời gian (0% = đạt đỉnh HWM mới)'}
          </p>
        </div>
      ) : null}
    </div>
  );
}
