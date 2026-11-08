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
        stroke="#28A0F0"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
        fill="rgba(40, 160, 240, 0.2)"
      />
      <path
        d="M8 14L12 9L16 14"
        stroke="#00D2FF"
        strokeWidth="2.5"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  );
}

/** SVG Icon sóng gradient Solana */
function SolanaIcon(): ReactNode {
  return (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" xmlns="http://www.w3.org/2000/svg" className="flex-none">
      <path
        d="M4 17.5L7.5 14H20L16.5 17.5H4Z"
        fill="url(#sol-grad-1)"
      />
      <path
        d="M4 12L7.5 8.5H20L16.5 12H4Z"
        fill="url(#sol-grad-2)"
      />
      <path
        d="M4 6.5L7.5 3H20L16.5 6.5H4Z"
        fill="url(#sol-grad-3)"
      />
      <defs>
        <linearGradient id="sol-grad-1" x1="4" y1="14" x2="20" y2="17.5" gradientUnits="userSpaceOnUse">
          <stop stopColor="#9945FF" />
          <stop offset="1" stopColor="#14F195" />
        </linearGradient>
        <linearGradient id="sol-grad-2" x1="4" y1="8.5" x2="20" y2="12" gradientUnits="userSpaceOnUse">
          <stop stopColor="#14F195" />
          <stop offset="1" stopColor="#00D2FF" />
        </linearGradient>
        <linearGradient id="sol-grad-3" x1="4" y1="3" x2="20" y2="6.5" gradientUnits="userSpaceOnUse">
          <stop stopColor="#00D2FF" />
          <stop offset="1" stopColor="#9945FF" />
        </linearGradient>
      </defs>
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
        className="inline-flex items-center gap-2 px-3 py-1 rounded-full text-xs font-mono font-medium border"
        style={{
          background: 'linear-gradient(135deg, rgba(153, 69, 255, 0.15) 0%, rgba(20, 241, 149, 0.1) 100%)',
          borderColor: 'rgba(153, 69, 255, 0.35)',
          color: '#F8FAFC',
          boxShadow: '0 0 15px rgba(153, 69, 255, 0.15)'
        }}
        title={`Solana Mainnet · ed25519 · Phí cơ sở 5,000 lamports + Priority Fee (${feeMetric})${solReserveText}`}
        role="status"
        aria-label="Mạng đang kết nối: Solana Mainnet"
      >
        <span
          className="w-2 h-2 rounded-full flex-none"
          style={{
            background: '#14F195',
            boxShadow: '0 0 8px #14F195',
            animation: 'radar-pulse 2s cubic-bezier(0.4, 0, 0.6, 1) infinite'
          }}
        />
        <SolanaIcon />
        <span className="font-semibold text-white tracking-wide">SOLANA MAINNET</span>
        <span className="text-[11px] px-1.5 py-0.5 rounded bg-[rgba(20,241,149,0.15)] text-[#14F195]">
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
      className="inline-flex items-center gap-2 px-3 py-1 rounded-full text-xs font-mono font-medium border"
      style={{
        background: 'linear-gradient(135deg, rgba(40, 160, 240, 0.15) 0%, rgba(0, 210, 255, 0.1) 100%)',
        borderColor: 'rgba(0, 210, 255, 0.35)',
        color: '#F8FAFC',
        boxShadow: '0 0 15px rgba(0, 210, 255, 0.15)'
      }}
      title={`Arbitrum One (L2 Rollup) · Chain ID 42161 · L1 Calldata ArbGasInfo · Gas ${gasMetric}`}
      role="status"
      aria-label="Mạng đang kết nối: Arbitrum One"
    >
      <span
        className="w-2 h-2 rounded-full flex-none"
        style={{
          background: '#00D2FF',
          boxShadow: '0 0 8px #00D2FF',
          animation: 'radar-pulse 2s cubic-bezier(0.4, 0, 0.6, 1) infinite'
        }}
      />
      <ArbitrumIcon />
      <span className="font-semibold text-white tracking-wide">ARBITRUM ONE</span>
      <span className="text-[11px] px-1.5 py-0.5 rounded bg-[rgba(0,210,255,0.15)] text-[#00D2FF]">
        {gasMetric}
      </span>
    </div>
  );
}
