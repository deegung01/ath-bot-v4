/**
 * Mô hình xoay vòng đa mã suy từ `GET /api/v4/portfolio` (`rotationUniverse`,
 * `rotationExecutionPairs`, `rotationPreset`) — nguồn duy nhất cho Overview / Cài đặt & An toàn /
 * Kiểm thử lịch sử, không hardcode mạng hay rổ/cặp mặc định.
 */

import { pairsForNetwork } from './pairMeta';
import type { V4PortfolioPayload } from './types';

export function readSymbolList(value: unknown): string[] {
  if (!Array.isArray(value)) return [];
  const out: string[] = [];
  for (const item of value) {
    if (typeof item === 'string') {
      const s = item.trim();
      if (s !== '') out.push(s);
    } else if (item !== null && typeof item === 'object') {
      const rec = item as Record<string, unknown>;
      const candidate = rec.symbol ?? rec.pair ?? rec.ticker ?? rec.asset;
      if (typeof candidate === 'string' && candidate.trim() !== '') out.push(candidate.trim());
    }
  }
  return out;
}

export function readPresetLabel(value: unknown): string {
  let raw = '';
  if (typeof value === 'string') {
    raw = value.trim();
  } else if (value !== null && typeof value === 'object') {
    const rec = value as Record<string, unknown>;
    const candidate = rec.name ?? rec.label ?? rec.id;
    if (typeof candidate === 'string') raw = candidate.trim();
  }
  if (raw === '') return '';
  const key = raw.toUpperCase();
  if (key === 'CRYPTO_TECH_CORE') return 'Crypto + Tech (khuyến nghị)';
  if (key === 'CRYPTO_TECH_EXPANDED') return 'Crypto + Tech mở rộng';
  if (key === 'CRYPTO_4H_TREND_ONLY') return 'Crypto 4H';
  return raw;
}

export function shortSymbol(raw: string): string {
  const tail = raw.split(':').pop() ?? raw;
  return tail.trim().toUpperCase().replace(/[-/](USDT|USDC|USD)$/, '');
}

export function joinPreview(symbols: readonly string[], max = 5): string {
  if (symbols.length <= max) return symbols.join(', ');
  return `${symbols.slice(0, max).join(', ')} +${symbols.length - max}`;
}

/** Tên mạng hiển thị dạng câu chữ (không đoán mặc định: lạ/rỗng ⇒ giữ nguyên/rỗng). */
export function networkDisplayName(raw?: string | null): string {
  const value = String(raw ?? '').trim();
  const lower = value.toLowerCase();
  if (lower === '') return '';
  if (lower.includes('sol')) return 'Solana';
  if (lower.includes('arb')) return 'Arbitrum One';
  return value;
}

export interface RotationModel {
  /** Danh sách signal symbol worker đang theo dõi (canonical). */
  readonly universe: readonly string[];
  /** Cặp execution API trả về (rỗng hợp lệ khi mạng không có cặp thực thi nào). */
  readonly execPairs: readonly string[];
  /** `true` khi API đã trả mảng `rotationExecutionPairs` (kể cả rỗng). */
  readonly execKnown: boolean;
  /** Tickers ngắn để hiển thị (dedupe, giữ thứ tự). */
  readonly execTickers: readonly string[];
  readonly presetLabel: string;
  readonly networkName: string;
}

export function rotationModelFrom(
  portfolio: V4PortfolioPayload | null | undefined,
  networkFallback?: string | null
): RotationModel {
  const rawNetwork = portfolio?.network ?? networkFallback ?? '';
  const universe = readSymbolList(portfolio?.rotationUniverse);
  const rawExecField = portfolio?.rotationExecutionPairs;
  const hasPortfolio = portfolio !== null && portfolio !== undefined;
  const execKnown = Array.isArray(rawExecField);
  // Chỉ fallback khi API cũ KHÔNG có trường `rotationExecutionPairs`; mảng rỗng là dữ liệu thật
  // ("không có cặp thực thi trên mạng này") — KHÔNG thay bằng danh sách mặc định.
  const execPairs = execKnown
    ? readSymbolList(rawExecField)
    : hasPortfolio
      ? pairsForNetwork(rawNetwork).map((m) => m.pair)
      : [];
  const execTickers = [...new Set(execPairs.map(shortSymbol).filter((s) => s !== ''))];
  return {
    universe,
    execPairs,
    execKnown,
    execTickers,
    presetLabel: readPresetLabel(portfolio?.rotationPreset),
    networkName: networkDisplayName(rawNetwork)
  };
}

/** Câu giải thích phổ thông cho người dùng (dùng chung mọi màn có mô hình xoay vòng). */
export function rotationExplanation(model: RotationModel, includeMainHint = true): string {
  const where = model.networkName !== '' ? `trên ${model.networkName}` : 'trên mạng hiện tại';
  const mainHint = includeMainHint
    ? 'Nút “Xem chính” chỉ đổi mã xem trên biểu đồ — bot vẫn xoay vòng cả rổ.'
    : '';
  if (model.universe.length > 0) {
    const execText =
      model.execTickers.length <= 1
        ? (model.execTickers[0] ?? '')
        : model.execTickers.length === 2
          ? `${model.execTickers[0]} và ${model.execTickers[1]}`
          : model.execTickers.join(', ');
    if (model.execPairs.length === 0) {
      return `Bot theo dõi tín hiệu ${model.universe.length} mã; ${where} chưa có cặp nào thực thi được nên mọi tín hiệu đều được bỏ qua an toàn.${mainHint ? ` ${mainHint}` : ''}`;
    }
    return `Bot theo dõi tín hiệu ${model.universe.length} mã; ${where} chỉ vào lệnh được ${execText}, các tín hiệu khác được bỏ qua an toàn.${mainHint ? ` ${mainHint}` : ''}`;
  }
  return `Bot theo dõi tín hiệu rổ đa mã theo chiến lược.${mainHint ? ` ${mainHint}` : ''}`;
}

/** Dòng tóm tắt ngắn (số mã tín hiệu + gói + cặp thực thi) — không bịa rổ mặc định khi chưa tải được. */
export function rotationSummaryLine(model: RotationModel): string {
  const where = model.networkName !== '' ? model.networkName : 'mạng hiện tại';
  const execText = model.execTickers.length > 0 ? joinPreview(model.execTickers) : 'chưa có cặp nào';
  if (model.universe.length === 0) {
    return `Đang cập nhật rổ tín hiệu và cặp thực thi trên ${where}…`;
  }
  return `Rổ tín hiệu: ${model.universe.length} mã${model.presetLabel !== '' ? ` · Gói ${model.presetLabel}` : ''} · Cặp thực thi trên ${where}: ${execText}`;
}
