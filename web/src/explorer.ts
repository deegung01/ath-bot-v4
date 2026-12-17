/**
 * P9-4 — Điều hướng ra EXPLORER **không nhúng URL ngoài vào mã nguồn**.
 *
 * Vì sao: bất biến của dự án là dashboard **0 tài nguyên ngoài** (chỉ TradingView được duyệt) — nên mã
 * nguồn của trang không được chứa `arbiscan.io` hay bất kỳ host lạ nào. Địa chỉ explorer là **DỮ LIỆU**
 * do `/api/ledger` trả về (`explorer` + `row.explorerUrl`); ở đây chỉ *dùng lại* chuỗi đó.
 *
 * Bấm ra explorer là do NGƯỜI dùng bấm — dashboard không tự gọi ra ngoài.
 */

import type { LedgerPayload, LedgerRow } from './types';

/** Link tx: ưu tiên `row.explorerUrl` (API dựng sẵn); nếu thiếu thì ghép từ `explorer` của payload. */
export function txUrl(explorer: string | null | undefined, row: LedgerRow): string | null {
  if (row.explorerUrl !== null && row.explorerUrl !== '') return row.explorerUrl;
  if (row.txHash === null || row.txHash === '' || explorer === null || explorer === undefined || explorer === '') return null;
  return `${explorer}${row.txHash}`;
}

/**
 * Link ĐỊA CHỈ (pool/token/account):
 * Phân nhánh URL explorer thông minh:
 *  - EVM (Arbitrum): dùng /address/<address> (ví dụ Arbiscan)
 *  - Solana: dùng /account/<pubkey> (ví dụ Solscan)
 */
export function addressUrl(
  explorer: string | null | undefined,
  address: string | null | undefined,
  network?: string | null
): string | null {
  if (address === null || address === undefined || address === '') return null;
  if (explorer === null || explorer === undefined || explorer === '') return null;

  const marker = '/tx/';
  const base = explorer.endsWith(marker)
    ? explorer.slice(0, explorer.length - marker.length)
    : explorer.replace(/\/+$/, '');

  // Nhận diện Solana thông qua network, explorer domain hoặc định dạng địa chỉ Base58
  const isSolana =
    (network !== null && network !== undefined && network.toLowerCase().includes('sol')) ||
    explorer.toLowerCase().includes('solscan') ||
    explorer.toLowerCase().includes('solana') ||
    (!address.startsWith('0x') && address.length >= 32 && address.length <= 44);

  const segment = isSolana ? '/account/' : '/address/';
  return `${base}${segment}${address}`;
}

/** Explorer base của payload sổ lệnh (dùng chung cho link địa chỉ ở khối pool). */
export function ledgerExplorer(ledger: LedgerPayload | null): string | null {
  return ledger === null ? null : ledger.explorer;
}
