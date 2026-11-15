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
        fill="url(#sol-sel-1)"
      />
      <path
        d="M4 12L7.5 8.5H20L16.5 12H4Z"
        fill="url(#sol-sel-2)"
      />
      <path
        d="M4 6.5L7.5 3H20L16.5 6.5H4Z"
        fill="url(#sol-sel-3)"
      />
      <defs>
        <linearGradient id="sol-sel-1" x1="4" y1="14" x2="20" y2="17.5" gradientUnits="userSpaceOnUse">
          <stop stopColor="#9945FF" />
          <stop offset="1" stopColor="#14F195" />
        </linearGradient>
        <linearGradient id="sol-sel-2" x1="4" y1="8.5" x2="20" y2="12" gradientUnits="userSpaceOnUse">
          <stop stopColor="#14F195" />
          <stop offset="1" stopColor="#00D2FF" />
        </linearGradient>
        <linearGradient id="sol-sel-3" x1="4" y1="3" x2="20" y2="6.5" gradientUnits="userSpaceOnUse">
          <stop stopColor="#00D2FF" />
          <stop offset="1" stopColor="#9945FF" />
        </linearGradient>
      </defs>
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
  tokenOut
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
      className="inline-flex items-center gap-2 px-2.5 py-1 rounded-full text-xs font-mono font-medium border"
      style={{
        background: isSolana
          ? 'linear-gradient(135deg, rgba(153, 69, 255, 0.16) 0%, rgba(20, 241, 149, 0.10) 100%)'
          : 'linear-gradient(135deg, rgba(40, 160, 240, 0.16) 0%, rgba(0, 210, 255, 0.10) 100%)',
        borderColor: isSolana ? 'rgba(153, 69, 255, 0.4)' : 'rgba(0, 210, 255, 0.4)',
        color: '#F8FAFC',
        boxShadow: isSolana ? '0 0 16px rgba(153, 69, 255, 0.16)' : '0 0 16px rgba(0, 210, 255, 0.16)'
      }}
      title={`Mạng hiện tại: ${selectedValue} (Chọn từ danh sách nghiêm ngặt, cấm nhập text tự do)${solReserveText}`}
      role="region"
      aria-label="Bộ chọn mạng bảo mật"
    >
      <span
        className="w-2 h-2 rounded-full flex-none"
        style={{
          background: isSolana ? '#14F195' : '#00D2FF',
          boxShadow: isSolana ? '0 0 8px #14F195' : '0 0 8px #00D2FF',
          animation: 'radar-pulse 2s cubic-bezier(0.4, 0, 0.6, 1) infinite'
        }}
      />
      {isSolana ? <SolanaIcon /> : <ArbitrumIcon />}

      {/* Dropdown nghiêm ngặt, strictly 2 choices, zero freeform typing */}
      <select
        value={selectedValue}
        onChange={handleChange}
        className="network-selector-dropdown bg-transparent border-0 text-white font-semibold text-xs tracking-wide focus:outline-none cursor-pointer p-0 pr-1"
        style={{
          minHeight: '26px',
          color: '#F8FAFC',
          backgroundColor: '#0E131D'
        }}
        aria-label="Chọn mạng thực thi giao dịch"
      >
        <option value="Arbitrum One" style={{ background: '#0E131D', color: '#00D2FF' }}>
          ARBITRUM ONE (EVM)
        </option>
        <option value="Solana" style={{ background: '#0E131D', color: '#14F195' }}>
          SOLANA (Mainnet)
        </option>
      </select>

      <span
        className="text-[11px] px-1.5 py-0.5 rounded font-mono"
        style={{
          background: isSolana ? 'rgba(20, 241, 149, 0.15)' : 'rgba(0, 210, 255, 0.15)',
          color: isSolana ? '#14F195' : '#00D2FF'
        }}
      >
        {feeMetric}
      </span>
    </div>
  );
}
