/**
 * P8-5 — TOKEN THIẾT KẾ + FONT TỰ PHỤC VỤ + cấu hình widget TradingView.
 *
 * Ba nguồn, KHÔNG tự bịa:
 *  1. **Màu**: `design-system/arg-x/MASTER.md` (nguồn sự thật về phong cách, sinh từ skill `ui-ux-pro-max`).
 *     Mọi màu đi qua token; component KHÔNG dùng hex trực tiếp (DESIGN_RULES §6).
 *  2. **Quy tắc**: `build/p9/DESIGN_RULES.md` (10 hạng mục ưu tiên) + ràng buộc chủ dự án
 *     (`build/p9/DASHBOARD_SPEC.md` §5): **radius = 0**, không gradient/đổ bóng, mật độ cao 1 màn 1366×768.
 *  3. **Font**: MASTER đề xuất Fira Code (số) + Fira Sans (nhãn) qua Google Fonts — luật dự án là **0 CDN**
 *     ⇒ đã tải MỘT LẦN rồi **tự phục vụ** tại `/vendor/fonts/…` (xem `argx/vendor/fonts/FONTS.md`).
 *
 * Hai chỗ LỆCH MASTER có chủ ý, ghi rõ để không ai tưởng là sót:
 *  - MASTER gợi ý `border-radius: 8-16px` + `box-shadow` cho button/card: **BỎ** (chủ dự án cấm bo tròn/đổ bóng;
 *    DESIGN_RULES §0 nói ràng buộc chủ dự án ưu tiên cao nhất) ⇒ cả file này **không** có `border-radius`
 *    và không dùng token `--shadow-*` nào.
 *  - `--color-destructive #DC2626` chỉ đạt **4.06:1** trên nền `#020617` ⇒ KHÔNG dùng nó cho CHỮ nhỏ
 *    (DESIGN_RULES §1 đòi ≥ 4.5:1). Nó vẫn dùng cho VIỀN/badge; chữ lỗi dùng `--down #F87171` (7.1:1).
 *    Con số tương phản được TEST TÍNH LẠI từ hex trong `tests/dashboard.design.test.ts`.
 */

/** Font đã tải về `vendor/fonts/` — DANH SÁCH ĐÓNG cho route `vendor_font` (không path traversal). */
export const FONT_FILES: readonly string[] = [
  'FiraCode-400-latin.woff2',
  'FiraCode-400-latin-ext.woff2',
  'FiraCode-600-latin.woff2',
  'FiraCode-600-latin-ext.woff2',
  'FiraSans-400-latin.woff2',
  'FiraSans-400-latin-ext.woff2',
  'FiraSans-400-vietnamese.woff2',
  'FiraSans-500-latin.woff2',
  'FiraSans-500-latin-ext.woff2',
  'FiraSans-500-vietnamese.woff2',
  'FiraSans-600-latin.woff2',
  'FiraSans-600-latin-ext.woff2',
  'FiraSans-600-vietnamese.woff2'
];

/** Thư mục font trong repo (tương đối `argx/`). */
export const FONT_DIR_NAME = 'vendor/fonts';

/** URL tĩnh của font (cùng máy — không phải CDN). */
export const FONT_PATH_PREFIX = '/vendor/fonts/';

/**
 * Lý do CHỌN SYMBOL của widget TradingView (kiểm bằng HTTP thật ngày 2026-10-15):
 *  - `www.tradingview.com/symbols/WETHUSDT/` → **301** sang trang tài sản `WETHUSDT_0D4A11.USD` (KHÔNG có
 *    chuỗi nến theo sàn ⇒ widget sẽ rỗng);
 *  - `symbols/BINANCE-WETHUSDT/` và `symbols/OKX-WETHUSDT/` → **404** (TradingView không có symbol đó);
 *  - `symbols/ETHUSDT/` → **200** (có feed thật).
 * WETH = ETH bọc 1:1 ⇒ dùng `BINANCE:ETHUSDT` là con số ĐÚNG thị trường, và ghi rõ trên UI thay vì để
 * widget trắng với một symbol không tồn tại.
 */
export const TV_SYMBOL = 'BINANCE:ETHUSDT';
export const TV_SYMBOL_NOTE =
  'symbol TradingView: BINANCE:ETHUSDT — vì TradingView KHÔNG có symbol WETHUSDT theo sàn (WETHUSDT→trang tài sản WETHUSDT_0D4A11.USD; BINANCE-/OKX-WETHUSDT→404, kiểm 15/10); WETH = ETH bọc 1:1 nên chuỗi giá trùng khớp.';

/** Script nhúng widget Advanced Chart (quyết định của chủ dự án — xem `argx/SPEC_CONFLICTS.md`). */
export const TV_EMBED_SCRIPT = 'https://s3.tradingview.com/external-embedding/embed-widget-advanced-chart.js';

/** Host NGOÀI duy nhất được phép: TradingView (widget xem giá) — đã ghi vào SPEC_CONFLICTS. */
export const TV_ALLOWED_HOSTS: readonly string[] = ['s3.tradingview.com', 'www.tradingview.com', 's.tradingview.com'];

/** Ghi chú BẮT BUỘC hiện trên UI khi widget không dùng được (spec + DESIGN_RULES §6bis). */
export const TV_FALLBACK_NOTE = 'đang dùng dữ liệu nội bộ (offline)';

/** Chờ tối đa (ms) cho widget TradingView trước khi tự chuyển sang biểu đồ nội bộ. */
export const TV_WATCHDOG_MS = 6000;

/** `@font-face` cục bộ cho Fira Code / Fira Sans (thay cho `@import` Google Fonts của MASTER). */
export const FONT_FACE = `
@font-face { font-family: 'Fira Code'; font-style: normal; font-weight: 400; font-display: swap; src: url('/vendor/fonts/FiraCode-400-latin-ext.woff2') format('woff2'); unicode-range: U+0100-02BA, U+02BD-02C5, U+02C7-02CC, U+02CE-02D7, U+02DD-02FF, U+0304, U+0308, U+0329, U+1D00-1DBF, U+1E00-1E9F, U+1EF2-1EFF, U+2020, U+20A0-20AB, U+20AD-20C4, U+2113, U+2C60-2C7F, U+A720-A7FF; }
@font-face { font-family: 'Fira Code'; font-style: normal; font-weight: 400; font-display: swap; src: url('/vendor/fonts/FiraCode-400-latin.woff2') format('woff2'); unicode-range: U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA, U+02DC, U+0304, U+0308, U+0329, U+2000-206F, U+20AC, U+2122, U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD; }
@font-face { font-family: 'Fira Code'; font-style: normal; font-weight: 600; font-display: swap; src: url('/vendor/fonts/FiraCode-600-latin-ext.woff2') format('woff2'); unicode-range: U+0100-02BA, U+02BD-02C5, U+02C7-02CC, U+02CE-02D7, U+02DD-02FF, U+0304, U+0308, U+0329, U+1D00-1DBF, U+1E00-1E9F, U+1EF2-1EFF, U+2020, U+20A0-20AB, U+20AD-20C4, U+2113, U+2C60-2C7F, U+A720-A7FF; }
@font-face { font-family: 'Fira Code'; font-style: normal; font-weight: 600; font-display: swap; src: url('/vendor/fonts/FiraCode-600-latin.woff2') format('woff2'); unicode-range: U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA, U+02DC, U+0304, U+0308, U+0329, U+2000-206F, U+20AC, U+2122, U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD; }
@font-face { font-family: 'Fira Sans'; font-style: normal; font-weight: 400; font-display: swap; src: url('/vendor/fonts/FiraSans-400-vietnamese.woff2') format('woff2'); unicode-range: U+0102-0103, U+0110-0111, U+0128-0129, U+0168-0169, U+01A0-01A1, U+01AF-01B0, U+0300-0301, U+0303-0304, U+0308-0309, U+0323, U+0329, U+1EA0-1EF9, U+20AB; }
@font-face { font-family: 'Fira Sans'; font-style: normal; font-weight: 400; font-display: swap; src: url('/vendor/fonts/FiraSans-400-latin-ext.woff2') format('woff2'); unicode-range: U+0100-02BA, U+02BD-02C5, U+02C7-02CC, U+02CE-02D7, U+02DD-02FF, U+0304, U+0308, U+0329, U+1D00-1DBF, U+1E00-1E9F, U+1EF2-1EFF, U+2020, U+20A0-20AB, U+20AD-20C4, U+2113, U+2C60-2C7F, U+A720-A7FF; }
@font-face { font-family: 'Fira Sans'; font-style: normal; font-weight: 400; font-display: swap; src: url('/vendor/fonts/FiraSans-400-latin.woff2') format('woff2'); unicode-range: U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA, U+02DC, U+0304, U+0308, U+0329, U+2000-206F, U+20AC, U+2122, U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD; }
@font-face { font-family: 'Fira Sans'; font-style: normal; font-weight: 500; font-display: swap; src: url('/vendor/fonts/FiraSans-500-vietnamese.woff2') format('woff2'); unicode-range: U+0102-0103, U+0110-0111, U+0128-0129, U+0168-0169, U+01A0-01A1, U+01AF-01B0, U+0300-0301, U+0303-0304, U+0308-0309, U+0323, U+0329, U+1EA0-1EF9, U+20AB; }
@font-face { font-family: 'Fira Sans'; font-style: normal; font-weight: 500; font-display: swap; src: url('/vendor/fonts/FiraSans-500-latin-ext.woff2') format('woff2'); unicode-range: U+0100-02BA, U+02BD-02C5, U+02C7-02CC, U+02CE-02D7, U+02DD-02FF, U+0304, U+0308, U+0329, U+1D00-1DBF, U+1E00-1E9F, U+1EF2-1EFF, U+2020, U+20A0-20AB, U+20AD-20C4, U+2113, U+2C60-2C7F, U+A720-A7FF; }
@font-face { font-family: 'Fira Sans'; font-style: normal; font-weight: 500; font-display: swap; src: url('/vendor/fonts/FiraSans-500-latin.woff2') format('woff2'); unicode-range: U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA, U+02DC, U+0304, U+0308, U+0329, U+2000-206F, U+20AC, U+2122, U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD; }
@font-face { font-family: 'Fira Sans'; font-style: normal; font-weight: 600; font-display: swap; src: url('/vendor/fonts/FiraSans-600-vietnamese.woff2') format('woff2'); unicode-range: U+0102-0103, U+0110-0111, U+0128-0129, U+0168-0169, U+01A0-01A1, U+01AF-01B0, U+0300-0301, U+0303-0304, U+0308-0309, U+0323, U+0329, U+1EA0-1EF9, U+20AB; }
@font-face { font-family: 'Fira Sans'; font-style: normal; font-weight: 600; font-display: swap; src: url('/vendor/fonts/FiraSans-600-latin-ext.woff2') format('woff2'); unicode-range: U+0100-02BA, U+02BD-02C5, U+02C7-02CC, U+02CE-02D7, U+02DD-02FF, U+0304, U+0308, U+0329, U+1D00-1DBF, U+1E00-1E9F, U+1EF2-1EFF, U+2020, U+20A0-20AB, U+20AD-20C4, U+2113, U+2C60-2C7F, U+A720-A7FF; }
@font-face { font-family: 'Fira Sans'; font-style: normal; font-weight: 600; font-display: swap; src: url('/vendor/fonts/FiraSans-600-latin.woff2') format('woff2'); unicode-range: U+0000-00FF, U+0131, U+0152-0153, U+02BB-02BC, U+02C6, U+02DA, U+02DC, U+0304, U+0308, U+0329, U+2000-206F, U+20AC, U+2122, U+2191, U+2193, U+2212, U+2215, U+FEFF, U+FFFD; }
`;

/**
 * CSS của dashboard: TOKEN màu (MASTER) + font tự phục vụ + luật tối giản (radius = 0, 1 nền + 1 viền 1px
 * + 1 màu nhấn) + khả dụng (focus rõ, chuyển động 150 ms, tôn trọng `prefers-reduced-motion`) + responsive
 * 375/768/1024/1440. KHÔNG có `border-radius`, KHÔNG gradient, KHÔNG đổ bóng (luật chủ dự án).
 */
export const CSS = `
:root {
  /* ── Token MÀU: nguyên văn từ design-system/arg-x/MASTER.md ── */
  --color-background: #020617;
  --color-card: #0E1223;
  --color-primary: #0F172A;
  --color-secondary: #1E293B;
  --color-accent: #16A34A;
  --color-destructive: #DC2626;
  --muted: #1A1E2F;
  --muted-foreground: #94A3B8;
  --color-border: #334155;
  --color-foreground: #F8FAFC;
  --color-ring: #FFFFFF;
  /* ── Dẫn xuất có ghi chú (xem đầu file theme.ts: tương phản ≥ 4.5:1 cho CHỮ) ── */
  --up: #16A34A;
  --down: #F87171;
  --warn: #E0B050;
  /* ── Alias ngữ nghĩa (DESIGN_RULES §6: không hex rải rác trong component) ── */
  --bg: var(--color-background);
  --panel: var(--color-card);
  --panel-2: var(--color-primary);
  --border: var(--color-border);
  --text: var(--color-foreground);
  --muted-text: var(--muted-foreground);
  --accent: var(--color-accent);
  /* ── Lưới 8px (MASTER spacing + DESIGN_RULES §5) ── */
  --space-xs: 2px;
  --space-sm: 4px;
  --space-md: 8px;
  --space-lg: 12px;
  --space-xl: 16px;
  --font-mono: 'Fira Code', ui-monospace, 'Cascadia Mono', Consolas, monospace;
  --font-sans: 'Fira Sans', system-ui, -apple-system, 'Segoe UI', sans-serif;
  --motion: 150ms ease;
  color-scheme: dark;
}
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--text); font: 13px/1.45 var(--font-sans); overflow-x: hidden; }
header { display: flex; align-items: center; gap: var(--space-md); padding: var(--space-sm) var(--space-md); border-bottom: 1px solid var(--border); }
h1 { font-size: 13px; margin: 0; letter-spacing: .06em; text-transform: uppercase; font-weight: 600; }
#dot { width: 10px; height: 10px; background: var(--muted-text); }
#dot.ok { background: var(--up); } #dot.bad { background: var(--down); }
.grow { flex: 1 1 auto; }
input, button, select { font: 12px/1.4 var(--font-sans); background: var(--panel-2); color: var(--text); border: 1px solid var(--border); padding: var(--space-sm) var(--space-md); transition: background var(--motion), border-color var(--motion), color var(--motion); }
button:not(:disabled), select, a { cursor: pointer; }
button:hover:not(:disabled), select:hover { background: var(--color-secondary); }
button:disabled { cursor: not-allowed; opacity: .55; }
:focus-visible { outline: 2px solid var(--color-ring); outline-offset: 1px; }
main { padding: var(--space-md); }
section { background: var(--panel); border: 1px solid var(--border); padding: var(--space-sm) var(--space-md); margin: 0 0 var(--space-md); }
section > h2 { margin: 0 0 var(--space-sm); font-size: 12px; letter-spacing: .1em; color: var(--muted-text); text-transform: uppercase; font-weight: 600; }
.cols2 { display: grid; grid-template-columns: 45% 55%; gap: var(--space-md); }
.cols3 { display: grid; grid-template-columns: 1fr 1fr 1fr; gap: var(--space-md); }
.kv { display: grid; grid-template-columns: 46% 54%; gap: 0 var(--space-md); }
.kv > .k { font-size: 12px; letter-spacing: .02em; color: var(--muted-text); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.kv > .v, .num { font-family: var(--font-mono); font-size: 12px; text-align: right; font-variant-numeric: tabular-nums; overflow-wrap: anywhere; }
.chips { display: grid; grid-template-columns: repeat(6, 1fr); gap: var(--space-xs) var(--space-md); }
.chips .k { font-size: 12px; letter-spacing: .02em; color: var(--muted-text); }
.chips .v { font-family: var(--font-mono); font-size: 12px; text-align: right; font-variant-numeric: tabular-nums; }
.v.good { color: var(--up); } .v.warn { color: var(--warn); } .v.bad { color: var(--down); } .v.none { color: var(--muted-text); }
.v.good::before { content: '▲ '; } .v.bad::before, .v.warn::before { content: '▼ '; } .v.none::before { content: '● '; }
.v.flash { color: var(--color-ring); }   /* số vừa cập nhật nháy nhẹ 150 ms — chuyển động có NGHĨA (§7) */
table { width: 100%; border-collapse: collapse; font-family: var(--font-mono); font-size: 12px; font-variant-numeric: tabular-nums; }
th { font-family: var(--font-sans); font-size: 12px; text-align: left; letter-spacing: .04em; color: var(--muted-text); text-transform: uppercase; border-bottom: 1px solid var(--border); padding: var(--space-xs) var(--space-sm); }
td { padding: var(--space-xs) var(--space-sm); border-bottom: 1px solid var(--muted); white-space: nowrap; }
td.n { text-align: right; }
caption { caption-side: top; text-align: left; font-family: var(--font-sans); font-size: 12px; color: var(--muted-text); padding-bottom: var(--space-xs); }
#ledger-wrap { max-height: 120px; overflow: auto; }
#chart, #tv-wrap { height: 128px; }
#tv-wrap iframe { width: 100%; height: 100%; border: 0; }
#log, #notes, #market-notes, #ledger-notes { max-height: 60px; overflow: auto; font-size: 12px; color: var(--muted-text); white-space: pre-wrap; }
.msg { color: var(--warn); font-size: 12px; }
.small { font-size: 12px; color: var(--muted-text); }
a { color: var(--muted-foreground); text-decoration: underline; }
a:hover { color: var(--text); }
@media (pointer: coarse) { input, button, select { min-height: 44px; } }
@media (prefers-reduced-motion: reduce) { * { transition: none !important; animation: none !important; } }
@media (max-width: 1023px) { .cols3 { grid-template-columns: 1fr 1fr; } .cols2 { grid-template-columns: 1fr; } }
@media (max-width: 767px) { .cols3, .chips { grid-template-columns: 1fr; } body { font-size: 13px; } }
@media (min-width: 1440px) { .chips { grid-template-columns: repeat(8, 1fr); } }
`;
