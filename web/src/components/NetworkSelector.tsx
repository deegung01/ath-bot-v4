/**
 * NetworkSelector — Bộ chọn mạng bảo mật nghiêm ngặt (Arbitrum One / Solana).
 *
 * RÀNG BUỘC BẢO MẬT:
 *  - Tuyệt đối KHÔNG có ô nhập text tự do (chống injection, chống sai lệch chain).
 *  - Chỉ hỗ trợ nghiêm ngặt đúng 2 mạng: "Arbitrum One" và "Solana".
 *  - Dropdown hiển thị kèm icon thương hiệu và số liệu gas/fee thời gian thực.
 */

import { type ChangeEvent, type ReactNode } from 'react';

export type SupportedNetwork = 'Arbitrum One' | 'Solana';

export interface NetworkSelectorProps {
  readonly currentNetwork?: string | null;
  readonly onSelectNetwork?: (network: SupportedNetwork) => void;
  readonly gasGwei?: number | null;
  readonly priorityFeeMicroLamports?: number | null;
  readonly computeUnits?: number | null;
  readonly gasReserveUsd?: number | null;
  readonly solReserve?: number | null;
  readonly explorer?: string | null;
  readonly tokenIn?: string | null;
  readonly tokenOut?: string | null;
  readonly compact?: boolean;
}

/** SVG Icon kim cương Arbitrum One */
function ArbitrumIcon(): ReactNode {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" className="flex-none">
      <path
        d="M12 2L3 8V16L12 22L21 16V8L12 2Z"
        stroke="var(--color-text-secondary)"
        strokeWidth="1.8"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="M8 14L12 9L16 14"
        stroke="var(--color-accent)"
        strokeWidth="2.2"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** SVG Icon sóng Solana */
function SolanaIcon(): ReactNode {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" className="flex-none">
      <path
        d="M4 17.5L7.5 14H20L16.5 17.5H4Z"
        fill="var(--color-accent)"
      />
      <path
        d="M4 12L7.5 8.5H20L16.5 12H4Z"
        fill="var(--color-text-secondary)"
      />
      <path
        d="M4 6.5L7.5 3H20L16.5 6.5H4Z"
        fill="var(--color-accent)"
      />
    </svg>
  );
}

export function NetworkSelector({
  currentNetwork,
  onSelectNetwork,
  gasGwei,
  priorityFeeMicroLamports,
  computeUnits,
  gasReserveUsd,
  solReserve,
  explorer,
  tokenIn,
  tokenOut,
  compact = false
}: NetworkSelectorProps): ReactNode {
  // Nhận diện mạng hiện tại
  const isSolana =
    (currentNetwork !== null && currentNetwork !== undefined && currentNetwork.toLowerCase().includes('sol')) ||
    (explorer !== null && explorer !== undefined && (explorer.includes('solscan') || explorer.includes('solana'))) ||
    (tokenIn !== null && tokenIn !== undefined && (tokenIn.includes('SOL') || tokenIn.includes('WSOL'))) ||
    (tokenOut !== null && tokenOut !== undefined && (tokenOut.includes('SOL') || tokenOut.includes('WSOL')));

  const selectedValue: SupportedNetwork = isSolana ? 'Solana' : 'Arbitrum One';

  const handleChange = (e: ChangeEvent<HTMLSelectElement>): void => {
    const val = e.target.value as SupportedNetwork;
    if (val === 'Arbitrum One' || val === 'Solana') {
      onSelectNetwork?.(val);
    }
  };

  // Chỉ số phí hiển thị
  let feeMetric = '';
  const solReserveText = solReserve !== null && solReserve !== undefined ? ` · Dự trữ: ${solReserve.toFixed(3)} SOL` : '';
  if (isSolana) {
    const cuText = computeUnits ? `${Math.round(computeUnits / 1000)}k CU` : '200k CU';
    const prioText = priorityFeeMicroLamports ? `${priorityFeeMicroLamports} µL` : '1k µL';
    feeMetric = `${prioText} · ${cuText}`;
  } else {
    feeMetric =
      gasGwei !== null && gasGwei !== undefined
        ? `${gasGwei.toFixed(2)} Gwei`
        : gasReserveUsd !== null && gasReserveUsd !== undefined
          ? `L2 Gas: $${gasReserveUsd.toFixed(2)}`
          : '~0.10 Gwei';
  }

  return (
    <div
      className="inline-flex items-center gap-1.5 px-2.5 py-0.5 rounded-full text-xs font-mono font-medium border border-[var(--color-border-default)] bg-[var(--color-bg-elevated)] text-[var(--color-text-primary)]"
      title={`Mạng hiện tại: ${selectedValue} · Phí: ${feeMetric}${solReserveText} (Cấm nhập text tự do)`}
      role="region"
      aria-label="Bộ chọn mạng bảo mật"
    >
      <span
        className="w-1.5 h-1.5 rounded-full flex-none bg-[var(--color-accent)]"
      />
      {!compact && (isSolana ? <SolanaIcon /> : <ArbitrumIcon />)}

      {/* Dropdown nghiêm ngặt, strictly 2 choices, zero freeform typing */}
      <select
        value={selectedValue}
        onChange={handleChange}
        className="network-selector-dropdown bg-transparent border-0 text-[var(--color-text-primary)] font-medium text-xs tracking-wide cursor-pointer p-0 pr-1"
        style={{
          minHeight: '36px',
          color: 'var(--color-text-primary)',
          backgroundColor: 'transparent'
        }}
        aria-label="Chọn mạng thực thi giao dịch"
      >
        <option value="Arbitrum One" style={{ background: 'var(--bg-surface)', color: 'var(--text-primary)' }}>
          Arbitrum One
        </option>
        <option value="Solana" style={{ background: 'var(--bg-surface)', color: 'var(--text-primary)' }}>
          Solana
        </option>
      </select>

      {!compact && (
        <span
          className="text-xs px-1.5 py-0.5 rounded font-mono bg-[var(--color-bg-subtle)] text-[var(--color-text-secondary)] border border-[var(--color-border-subtle)]"
        >
          {feeMetric}
        </span>
      )}
    </div>
  );
}
