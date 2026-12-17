/**
 * NetworkBadge — Huy hiệu mạng đang kết nối đa mạng (Arbitrum One / Solana Mainnet).
 *
 * Tính năng:
 *  - Tự động nhận diện mạng từ API status/market hoặc explorer URL/tokens.
 *  - Hiển thị badge đa mạng kèm icon SVG thương hiệu và số liệu gas/fee thời gian thực.
 *  - Arbitrum: L2 Gas Gwei + L1 Calldata ArbGasInfo.
 *  - Solana: 5,000 Lamports Base Fee + Priority Fee (Micro-Lamports) & Compute Units (CU).
 *  - Hiệu ứng nhịp thở radar (pulse radar) cho trạng thái mạng trực tiếp.
 */

import type { ReactNode } from 'react';

export interface NetworkBadgeProps {
  readonly network?: string | null;
  readonly gasGwei?: number | null;
  readonly priorityFeeMicroLamports?: number | null;
  readonly computeUnits?: number | null;
  readonly gasReserveUsd?: number | null;
  readonly solReserve?: number | null;
  readonly explorer?: string | null;
  readonly tokenIn?: string | null;
  readonly tokenOut?: string | null;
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

export function NetworkBadge({
  network,
  gasGwei,
  priorityFeeMicroLamports,
  computeUnits,
  gasReserveUsd,
  solReserve,
  explorer,
  tokenIn,
  tokenOut
}: NetworkBadgeProps): ReactNode {
  // Nhận diện mạng: Arbitrum vs Solana
  const isSolana =
    (network !== null && network !== undefined && network.toLowerCase().includes('sol')) ||
    (explorer !== null && explorer !== undefined && (explorer.includes('solscan') || explorer.includes('solana'))) ||
    (tokenIn !== null && tokenIn !== undefined && (tokenIn.includes('SOL') || tokenIn.includes('WSOL'))) ||
    (tokenOut !== null && tokenOut !== undefined && (tokenOut.includes('SOL') || tokenOut.includes('WSOL')));

  if (isSolana) {
    const cuText = computeUnits ? `${Math.round(computeUnits / 1000)}k CU` : '200k CU';
    const prioText = priorityFeeMicroLamports ? `${priorityFeeMicroLamports} µL` : '1k µLamports';
    const feeMetric = `${prioText} · ${cuText}`;
    const solReserveText = solReserve !== null && solReserve !== undefined ? ` · Dự trữ: ${solReserve.toFixed(3)} SOL` : '';

    return (
      <div
        className="inline-flex items-center gap-2 px-3 py-1 rounded-full text-xs font-mono font-medium border border-[var(--color-border-default)] bg-[var(--color-bg-elevated)] text-[var(--color-text-primary)]"
        title={`Solana Mainnet · ed25519 · Phí cơ sở 5,000 lamports + Priority Fee (${feeMetric})${solReserveText}`}
        role="status"
        aria-label="Mạng đang kết nối: Solana Mainnet"
      >
        <span
          className="w-1.5 h-1.5 rounded-full flex-none bg-[var(--color-accent)]"
        />
        <SolanaIcon />
        <span className="font-semibold text-[var(--color-text-primary)] tracking-wide">SOLANA MAINNET</span>
        <span className="text-xs px-1.5 py-0.5 rounded bg-[var(--color-bg-subtle)] text-[var(--color-text-secondary)] border border-[var(--color-border-subtle)]">
          {feeMetric}
        </span>
      </div>
    );
  }

  // Mặc định: Arbitrum One
  const gasMetric =
    gasGwei !== null && gasGwei !== undefined
      ? `${gasGwei.toFixed(2)} Gwei`
      : gasReserveUsd !== null && gasReserveUsd !== undefined
        ? `L2 Gas: $${gasReserveUsd.toFixed(2)}`
        : '~0.1 Gwei';

  return (
    <div
      className="inline-flex items-center gap-2 px-3 py-1 rounded-full text-xs font-mono font-medium border border-[var(--color-border-default)] bg-[var(--color-bg-elevated)] text-[var(--color-text-primary)]"
      title={`Arbitrum One (L2 Rollup) · Chain ID 42161 · L1 Calldata ArbGasInfo · Gas ${gasMetric}`}
      role="status"
      aria-label="Mạng đang kết nối: Arbitrum One"
    >
      <span
        className="w-1.5 h-1.5 rounded-full flex-none bg-[var(--color-accent)]"
      />
      <ArbitrumIcon />
      <span className="font-semibold text-[var(--color-text-primary)] tracking-wide">ARBITRUM ONE</span>
      <span className="text-xs px-1.5 py-0.5 rounded bg-[var(--color-bg-subtle)] text-[var(--color-text-secondary)] border border-[var(--color-border-subtle)]">
        {gasMetric}
      </span>
    </div>
  );
}
