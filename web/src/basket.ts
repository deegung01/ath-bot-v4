/**
 * RỔ ĐA TÀI SẢN (CRYPTO + TECH) — logic THUẦN dùng chung cho màn Kiểm thử lịch sử
 * (`V4SimulatorView`) và Cấu hình Bot (`ServiceCenterView`) theo `.zcode/rotation-spec.md` §2.3:
 * phân nhóm mã, đếm, dựng vũ trụ mã xoay vòng, map rổ khuyến nghị về cặp DEX của mạng.
 *
 * Bất biến:
 *  - KHÔNG gọi mạng ở đây (mọi số từ API đi qua `api.ts`);
 *  - phân nhóm là bản mirror TƯỜNG TRƯỜNG của `crates/engine/src/v4_basket.rs`
 *    (`classify_asset_sector` + `TECH_TICKERS`) để nhãn trên UI khớp đúng `counts` của
 *    `POST /api/v4/portfolio/evaluate-basket` — đổi engine thì đổi cả hai nơi;
 *  - không GLD/SLV trong vũ trụ mã xoay vòng (spec: cấm vàng/bạc trong khuyến nghị).
 */

import type { AssetSector, BasketCounts, PortfolioPreset } from './types';

/** Mirror `TECH_TICKERS` của engine (cổ phiếu công nghệ có feed 1D Yahoo). */
const TECH_TICKERS: readonly string[] = [
  'NVDA', 'GOOGL', 'AAPL', 'MSFT', 'META', 'AMZN', 'AMD', 'TSLA', 'AVGO', 'NFLX',
  'ORCL', 'PLTR', 'CRM', 'TSM', 'QCOM'
];

/** Mirror `NON_RECOMMENDED_COMMODITY_TICKERS` — luôn rơi vào `other` dù có hậu tố quote. */
const COMMODITY_TICKERS: readonly string[] = ['GLD', 'SLV'];

/** Mirror `PRE_IPO_TICKERS` — token pre-IPO chỉ giao dịch trên DEX, nhóm thử nghiệm `other`. */
const PRE_IPO_TICKERS: readonly string[] = ['SPCX', 'ANT'];

/** Mirror `TOKENIZED_EQUITY_TICKERS` — cổ phiếu/ETF token hoá, không phải Crypto. */
const TOKENIZED_EQUITY_TICKERS: readonly string[] = ['SPY', 'QQQ', 'COIN', 'MSTR', 'CRCL'];

const QUOTE_SUFFIXES: readonly string[] = ['USDT', 'USDC', 'USD'];

/** Crypto mở rộng để kiểm thử cảnh báo đồng pha (checklist §6.3 — thêm 6–7 altcoin). */
export const EXTENDED_CRYPTO: readonly string[] = ['BNB-USDT', 'XRP-USDT', 'LINK-USDT', 'AVAX-USDT', 'SUI-USDT', 'ARB-USDT'];

/** Tech có feed 1D nhưng không nằm trong preset — để rổ tùy chọn tới được 20–30 mã. */
export const EXTRA_TECH: readonly string[] = ['ORCL', 'CRM', 'QCOM'];

/** Trần số mã của một rổ xoay vòng phía API (`ROTATION_MAX_SYMBOLS`, bảo vệ RAM Intel N6000 4GB). */
export const ROTATION_MAX_SYMBOLS = 40;

export const SECTOR_ORDER: readonly AssetSector[] = ['crypto', 'tech', 'other'];

export const SECTOR_LABEL: Readonly<Record<AssetSector, string>> = { crypto: 'Crypto', tech: 'Tech', other: 'Khác' };

/** Khoảng khuyến nghị của từng nhóm (spec §1: 2–3 Crypto lõi, 6–8+ Tech phân hóa). */
export const RECOMMENDED_RANGE: Readonly<Record<AssetSector, string>> = { crypto: '2–3', tech: '6–8+', other: '0' };

interface SymbolParts {
  readonly base: string;
  readonly quote: string | null;
}

/** Tách `BASE-QUOTE` sau khi bỏ tiền tố mạng (`solana:X`) và chuẩn hoá `/` → `-` (như `daily_symbol`). */
function splitSymbol(raw: string): SymbolParts {
  const trimmed = raw.trim();
  const withoutNet = (trimmed.split(':').pop() ?? trimmed).trim();
  const upper = withoutNet.toUpperCase().replaceAll('/', '-');
  const idx = upper.lastIndexOf('-');
  return idx === -1
    ? { base: upper, quote: null }
    : { base: upper.slice(0, idx), quote: upper.slice(idx + 1) };
}

function isTechBase(base: string): boolean {
  if (TECH_TICKERS.includes(base)) return true;
  // Tokenized stock trên Solana DEX: NVDAX, TSLAX, AAPLX, MSFTX, GOOGLX, AMZNX, METAX.
  const stripped = base.endsWith('X') ? base.slice(0, -1) : '';
  return stripped !== '' && TECH_TICKERS.includes(stripped);
}

function isCommodityBase(base: string): boolean {
  if (COMMODITY_TICKERS.includes(base)) return true;
  const stripped = base.endsWith('X') ? base.slice(0, -1) : '';
  return stripped !== '' && COMMODITY_TICKERS.includes(stripped);
}

function isTokenizedEquityBase(base: string): boolean {
  if (TOKENIZED_EQUITY_TICKERS.includes(base)) return true;
  const stripped = base.endsWith('X') ? base.slice(0, -1) : '';
  return stripped !== '' && TOKENIZED_EQUITY_TICKERS.includes(stripped);
}

/** Nhãn hiển thị thân thiện cho cổ phiếu/ETF token hoá; các mã khác dùng nhãn nhóm chuẩn. */
export function sectorDisplayLabel(symbolOrPair: string): string {
  const { base } = splitSymbol(symbolOrPair);
  if (isTokenizedEquityBase(base)) {
    const stripped = base.endsWith('X') ? base.slice(0, -1) : base;
    return stripped === 'SPY' || stripped === 'QQQ' ? 'ETF' : 'Cổ phiếu';
  }
  return SECTOR_LABEL[classifySector(symbolOrPair)];
}

/** Mirror `engine::v4_basket::classify_asset_sector` — nhận cả ticker trần (`NVDA`), cặp (`BTC-USDT`), tokenized (`NVDAX-USDT`). */
export function classifySector(symbolOrPair: string): AssetSector {
  const trimmed = symbolOrPair.trim();
  if (trimmed === '') return 'other';
  const withoutNet = (trimmed.split(':').pop() ?? trimmed).trim();
  if (withoutNet === '') return 'other';
  const { base, quote } = splitSymbol(trimmed);
  if (isTechBase(base)) return 'tech';
  if (isCommodityBase(base)) return 'other';
  if (PRE_IPO_TICKERS.includes(base)) return 'other';
  if (isTokenizedEquityBase(base)) return 'other';
  if (quote !== null && QUOTE_SUFFIXES.includes(quote)) return 'crypto';
  return 'other';
}

/** Đếm số mã theo từng nhóm tại chỗ (không chờ mạng). Chuỗi rỗng bị bỏ như engine. */
export function countSectors(symbols: readonly string[]): BasketCounts {
  const counts = { crypto: 0, tech: 0, other: 0, total: 0 };
  for (const raw of symbols) {
    if (raw.trim() === '') continue;
    counts[classifySector(raw)] += 1;
    counts.total += 1;
  }
  return counts;
}

/** `true` khi số mã của nhóm nằm trong khoảng khuyến nghị (Crypto 2–3 · Tech ≥ 6 · Other 0). */
export function withinRecommendedRange(sector: AssetSector, n: number): boolean {
  if (sector === 'crypto') return n >= 2 && n <= 3;
  if (sector === 'tech') return n >= 6;
  return n === 0;
}

/** Vàng/bạc (kể cả tokenized `GLDX`, `SLVX`) — không bao giờ vào khuyến nghị. */
export function hasGoldOrSilver(symbol: string): boolean {
  const { base } = splitSymbol(symbol);
  return base === 'GLD' || base === 'SLV' || base === 'GLDX' || base === 'SLVX';
}

/**
 * Khoá ổn định của một danh sách mã: chuẩn hoá (trim + hoa), bỏ trùng, sắp xếp — dùng làm dependency
 * để đổi THỨ TỰ không gọi lại API và so sánh "rổ đang chọn" với "rổ đã chạy".
 */
export function basketKey(symbols: readonly string[]): string {
  const keys = new Set<string>();
  for (const raw of symbols) {
    const key = raw.trim().toUpperCase();
    if (key !== '') keys.add(key);
  }
  return [...keys].sort().join('\u0000');
}

/** Hai danh sách chứa đúng cùng một tập mã (không xét thứ tự). */
export function sameSet(a: readonly string[], b: readonly string[]): boolean {
  return a.length === b.length && basketKey(a) === basketKey(b);
}

/** Preset có danh sách mã ĐÚNG bằng danh sách đang chọn (để highlight nút preset). */
export function findPresetForSelection(
  presets: readonly PortfolioPreset[],
  selection: readonly string[]
): PortfolioPreset | null {
  return presets.find((preset) => sameSet(preset.pairs, selection)) ?? null;
}

/**
 * Vũ trụ mã chọn được ở chế độ xoay vòng: preset từ API + Crypto mở rộng + Tech phụ, bỏ trùng,
 * bỏ GLD/SLV, bỏ mã không có nguồn nến 1D (nhóm `other` — API trả 400 `invalid_pair`),
 * chặn trên `ROTATION_MAX_SYMBOLS`.
 */
export function basketUniverse(presets: readonly Pick<PortfolioPreset, 'pairs'>[]): readonly string[] {
  const out: string[] = [];
  const seen = new Set<string>();
  const push = (raw: string): void => {
    const symbol = raw.trim();
    const key = symbol.toUpperCase();
    if (key === '' || seen.has(key) || out.length >= ROTATION_MAX_SYMBOLS) return;
    if (hasGoldOrSilver(symbol) || classifySector(symbol) === 'other') return;
    seen.add(key);
    out.push(symbol);
  };
  for (const preset of presets) for (const symbol of preset.pairs) push(symbol);
  for (const symbol of EXTENDED_CRYPTO) push(symbol);
  for (const symbol of EXTRA_TECH) push(symbol);
  return out;
}

/** Mirror `feeds::tech_ticker_of`: `NVDAX` → `NVDA`; khác thì giữ nguyên. */
function techTickerOf(base: string): string {
  if (TECH_TICKERS.includes(base)) return base;
  const stripped = base.endsWith('X') ? base.slice(0, -1) : '';
  return TECH_TICKERS.includes(stripped) ? stripped : base;
}

/**
 * Khoá "nguồn nến 1D" của một mã — mirror `feeds::daily_symbol`: cặp Crypto → lệnh OKX (`CBBTC` → `BTC-USDT`),
 * Tech → ticker Yahoo, ticker trần → ticker Yahoo. `null` = không có nguồn 1D (nhóm `other` có hậu tố quote).
 */
export function dailySourceKey(symbolOrPair: string): string | null {
  const { base, quote } = splitSymbol(symbolOrPair);
  if (base === '') return null;
  const sector = classifySector(symbolOrPair);
  if (quote === null) return techTickerOf(base);
  if (sector === 'other') return null;
  if (sector === 'tech') return techTickerOf(base);
  return base === 'CBBTC' || base === 'XBT' ? 'BTC-USDT' : `${base}-USDT`;
}

export interface BasketNetworkMatch {
  /** Mã trong rổ khuyến nghị (`BTC-USDT`, `NVDA`). */
  readonly symbol: string;
  /** Cặp DEX trên mạng hiện tại có cùng nguồn nến 1D (`CBBTC-USDT`, `NVDAX-USDT`). */
  readonly pair: string;
}

export interface BasketNetworkMapping {
  /** Các mã của rổ có cặp tương ứng trên mạng, giữ thứ tự rổ. */
  readonly supported: readonly BasketNetworkMatch[];
  /** Các mã mạng hiện tại không có cặp để giao dịch. */
  readonly missing: readonly string[];
}

/**
 * Map rổ khuyến nghị về cặp DEX của mạng runtime theo cùng nguồn nến 1D — không khóa lựa chọn:
 * chỉ cho biết mã nào giao dịch được trên mạng này, mã nào thì không.
 */
export function mapBasketToNetwork(
  symbols: readonly string[],
  networkPairs: readonly string[]
): BasketNetworkMapping {
  const supported: BasketNetworkMatch[] = [];
  const missing: string[] = [];
  for (const symbol of symbols) {
    const key = dailySourceKey(symbol);
    if (key === null) {
      missing.push(symbol);
      continue;
    }
    const hit = networkPairs.find((p) => dailySourceKey(p) === key);
    if (hit === undefined) missing.push(symbol);
    else supported.push({ symbol, pair: hit });
  }
  return { supported, missing };
}
