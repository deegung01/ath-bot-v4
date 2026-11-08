/**
 * P9-4 §4 — HẰNG SỐ của biểu đồ (TradingView + thư viện nội bộ đã nhúng sẵn).
 *
 * Nguồn của quyết định symbol: `argx/src/dashboard/theme.ts` (đã kiểm bằng HTTP thật): TradingView KHÔNG có
 * symbol `WETHUSDT` theo sàn (WETHUSDT → trang tài sản; BINANCE-/OKX-WETHUSDT → 404) ⇒ dùng `BINANCE:ETHUSDT`
 * (WETH = ETH bọc 1:1 nên chuỗi giá trùng khớp) và **in lý do đó ngay trên UI**, thay vì để widget trắng.
 *
 * Egress: TradingView là host NGOÀI duy nhất được chủ dự án duyệt (mục C11 của `argx/SPEC_CONFLICTS.md`);
 * thư viện Lightweight Charts thì phục vụ từ `/vendor/...` (file tĩnh trong repo ⇒ KHÔNG phải CDN).
 */

/** Widget Advanced Chart của TradingView nhúng qua script (chỉ chạy khi có mạng). */
export const TV_EMBED_SCRIPT = 'https://s3.tradingview.com/external-embedding/embed-widget-advanced-chart.js';

/** Symbol hiển thị + ghi chú BẮT BUỘC in trên UI. */
export const TV_SYMBOL = 'BINANCE:ETHUSDT';
export const TV_SYMBOL_NOTE =
  'symbol TradingView: BINANCE:ETHUSDT — TradingView KHÔNG có symbol WETHUSDT theo sàn (WETHUSDT→trang tài sản WETHUSDT_0D4A11.USD; BINANCE-/OKX-WETHUSDT→404, kiểm 15/10); WETH = ETH bọc 1:1 nên chuỗi giá trùng khớp.';

/** Chờ tối đa (ms) cho widget rồi TỰ chuyển sang biểu đồ nội bộ (dashboard không bao giờ trắng trang). */
export const TV_WATCHDOG_MS = 6000;

/** Ghi chú bắt buộc khi chạy bằng dữ liệu nội bộ. */
export const TV_FALLBACK_NOTE = 'đang dùng dữ liệu nội bộ (offline)';

/** Host ngoài được phép (đã duyệt) — dùng để tự kiểm tra cấu hình, không dùng để gọi gì khác. */
export const TV_ALLOWED_HOSTS: readonly string[] = ['s3.tradingview.com', 'www.tradingview.com', 's.tradingview.com'];

/** Cấu hình widget — chỉ ĐỂ XEM giá; bot KHÔNG đọc gì từ widget này. */
export const TV_WIDGET_CONFIG: Readonly<Record<string, unknown>> = {
  symbol: TV_SYMBOL,
  interval: '60',
  theme: 'dark',
  style: '1',
  locale: 'vi_VN',
  autosize: true,
  hide_side_toolbar: true,
  allow_symbol_change: false,
  save_image: false,
  details: false,
  support_host: 'https://www.tradingview.com'
};

/** Thư viện TradingView Lightweight Charts nhúng sẵn trong repo (đường dẫn TĨNH, không CDN). */
export const LWC_SCRIPT_PATH = '/vendor/lightweight-charts.standalone.production.js';

/** Khung nến cho phép chọn (đổi tf ⇒ lấy lại /api/candles ngay, không chờ 60 s). */
export const TIMEFRAMES: readonly string[] = ['1H', '4H', '1D'];

/** Số nến xin ở `/api/candles`. */
export const CANDLE_BARS = 400;
