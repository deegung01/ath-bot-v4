/**
 * P9-4 — Khai báo kiểu cho thư viện NHÚNG SẴN `/vendor/lightweight-charts.standalone.production.js`
 * (TradingView Lightweight Charts 5.2.1, UMD, gán `window.LightweightCharts` — xem `argx/vendor/VENDOR.md`).
 *
 * Chỉ khai ĐÚNG những thành viên mà dashboard dùng (thay vì kéo cả gói vào `package.json`):
 * `createChart`, `CandlestickSeries`, `HistogramSeries`, `version`. Không có `any`.
 */

export interface LwcTime {
  readonly year: number;
  readonly month: number;
  readonly day: number;
}

export interface LwcBar {
  readonly time: number | LwcTime;
  readonly open: number;
  readonly high: number;
  readonly low: number;
  readonly close: number;
}

export interface LwcVolumeBar {
  readonly time: number | LwcTime;
  readonly value: number;
  readonly color?: string;
}

export interface LwcSeries {
  setData(data: readonly unknown[]): void;
  applyOptions(options: Readonly<Record<string, unknown>>): void;
  priceScale(): { applyOptions(options: Readonly<Record<string, unknown>>): void };
}

export interface LwcSeriesDefinition {
  readonly defaultOptions?: Readonly<Record<string, unknown>>;
}

export interface LwcChart {
  addSeries(definition: LwcSeriesDefinition, options?: Readonly<Record<string, unknown>>): LwcSeries;
  applyOptions(options: Readonly<Record<string, unknown>>): void;
  remove(): void;
  timeScale(): {
    fitContent(): void;
    applyOptions(options: Readonly<Record<string, unknown>>): void;
  };
  subscribeCrosshairMove(handler: (param: LwcCrosshairParam) => void): void;
}

export interface LwcCrosshairParam {
  /** `undefined` khi con trỏ rời khỏi vùng dữ liệu. */
  readonly time?: number | LwcTime;
  readonly seriesData: ReadonlyMap<LwcSeries, Partial<LwcBar>>;
}

export interface LwcNamespace {
  readonly version: () => string;
  readonly CandlestickSeries: LwcSeriesDefinition;
  readonly HistogramSeries: LwcSeriesDefinition;
  readonly createChart: (container: HTMLElement, options?: Readonly<Record<string, unknown>>) => LwcChart;
}

declare global {
  interface Window {
    LightweightCharts?: LwcNamespace;
  }
}
