/**
 * P9-4 §4 / V4 — HẰNG SỐ & RESOLVER của biểu đồ (local-first Lightweight Charts `/vendor`).
 *
 * Zero-CDN mặc định: widget ngoài `s3.tradingview.com` chỉ kích hoạt khi build đặt
 * `VITE_ALLOW_EXTERNAL_TV=true`; mặc định 100% nội bộ qua `/vendor/lightweight-charts.standalone.production.js`.
 */

import type { CatalogPair } from '../pairMeta';

export type ChartPair = CatalogPair;

const PAIR_SYMBOL_MAP: Readonly<Record<ChartPair, string>> = {
  'CBBTC-USDT': 'COINBASE:BTCUSD',
  'NVDAX-USDT': 'NASDAQ:NVDA',
  'SPCX-USDT': 'SOLANA:SPCXUSDT',
  'ANT-USDT': 'SOLANA:ANTUSDT',
  'SOL-USDT': 'BINANCE:SOLUSDT',
  'AAPLX-USDT': 'NASDAQ:AAPL',
  'MSFTX-USDT': 'NASDAQ:MSFT',
  'TSLAX-USDT': 'NASDAQ:TSLA',
  'GOOGLX-USDT': 'NASDAQ:GOOGL',
  'AMZNX-USDT': 'NASDAQ:AMZN',
  'METAX-USDT': 'NASDAQ:META',
  'SPYX-USDT': 'AMEX:SPY',
  'QQQX-USDT': 'NASDAQ:QQQ',
  'COINX-USDT': 'NASDAQ:COIN',
  'MSTRX-USDT': 'NASDAQ:MSTR',
  'GLDX-USDT': 'AMEX:GLD',
  'CRCLX-USDT': 'NYSE:CRCL',
  'ETH-USDT': 'BINANCE:ETHUSDT',
  'BTC-USDT': 'BINANCE:BTCUSDT',
  'ARB-USDT': 'BINANCE:ARBUSDT',
  'LINK-USDT': 'BINANCE:LINKUSDT'
};

export function resolveChartSymbol(pair: string | null | undefined): string {
  if (pair !== null && pair !== undefined && pair in PAIR_SYMBOL_MAP) {
    return PAIR_SYMBOL_MAP[pair as ChartPair];
  }
  return PAIR_SYMBOL_MAP['ETH-USDT'];
}

export function tvSymbolNote(pair: string | null | undefined): string {
  const activePair = pair ?? 'ETH-USDT';
  const sym = resolveChartSymbol(activePair);
  return `symbol tham chiếu: ${sym} (cặp ${activePair}) — nến ĐÃ ĐÓNG của bot từ /api/candles (100% nội bộ).`;
}

/** Cờ build-time cho phép widget ngoài (mặc định false để giữ bất biến 0 CDN). */
export const TV_EXTERNAL_ENABLED = import.meta.env.VITE_ALLOW_EXTERNAL_TV === 'true';

/** Widget Advanced Chart của TradingView (chỉ tồn tại trong bundle khi VITE_ALLOW_EXTERNAL_TV=true). */
export const TV_EMBED_SCRIPT =
  import.meta.env.VITE_ALLOW_EXTERNAL_TV === 'true'
    ? 'https://' + 's3.tradingview.com/external-embedding/embed-widget-advanced-chart.js'
    : '';

/** Chờ tối đa (ms) cho widget rồi TỰ chuyển sang biểu đồ nội bộ (dashboard không bao giờ trắng trang). */
export const TV_WATCHDOG_MS = 6000;

/** Ghi chú bắt buộc khi chạy bằng dữ liệu nội bộ. */
export const TV_FALLBACK_NOTE = 'đang dùng dữ liệu nội bộ (offline · /vendor, 0 CDN)';

export function buildTvWidgetConfig(pair: string | null | undefined): Readonly<Record<string, unknown>> {
  return {
    symbol: resolveChartSymbol(pair),
    interval: '60',
    theme: 'dark',
    style: '1',
    locale: 'vi_VN',
    autosize: true,
    hide_side_toolbar: true,
    allow_symbol_change: false,
    save_image: false,
    details: false
  };
}

/** Thư viện TradingView Lightweight Charts nhúng sẵn trong repo (đường dẫn TĨNH, không CDN). */
export const LWC_SCRIPT_PATH = '/vendor/lightweight-charts.standalone.production.js';

/** Khung nến cho phép chọn (đổi tf ⇒ lấy lại /api/candles ngay, không chờ 60 s). */
export const TIMEFRAMES: readonly string[] = ['1H', '4H', '1D'];

/** Số nến xin ở `/api/candles` (đủ cho EMA 480 trên 1H). */
export const CANDLE_BARS = 520;
