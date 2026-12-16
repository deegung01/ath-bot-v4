import { useState, type ReactNode } from 'react';
import { describeFailure, toFailure, updateRuntimeConfig } from '../api';
import type { Poll } from '../poll';
import type { MarketScannerPayload, ScannerPairItem, V4PortfolioPayload } from '../types';
import { Btn, Pill, type PillTone } from './ui';

export type SupportedTradingPair =
  | 'ETH-USDT'
  | 'BTC-USDT'
  | 'SOL-USDT'
  | 'CBBTC-USDT'
  | 'NVDAX-USDT'
  | 'SPCX-USDT'
  | 'ANT-USDT'
  | 'ARB-USDT'
  | 'LINK-USDT';

export const SUPPORTED_TRADING_PAIRS: readonly SupportedTradingPair[] = [
  'CBBTC-USDT',
  'NVDAX-USDT',
  'SPCX-USDT',
  'ANT-USDT',
  'SOL-USDT',
  'ETH-USDT',
  'BTC-USDT',
  'ARB-USDT',
  'LINK-USDT'
];

export interface MarketScannerBarProps {
  readonly token: string;
  readonly scanner: Poll<MarketScannerPayload>;
  readonly v4Portfolio?: Poll<V4PortfolioPayload>;
  readonly selectedPair: SupportedTradingPair;
  readonly activePair: string;
  readonly onSelectPair: (pair: SupportedTradingPair) => void;
  readonly onActivated: (pair: SupportedTradingPair) => void;
}

const FALLBACK_PAIRS: readonly ScannerPairItem[] = [
  { pair: 'ETH-USDT', priceUsd: null, change24hPct: null, high24h: null, low24h: null, regime: '—', active: true },
  { pair: 'BTC-USDT', priceUsd: null, change24hPct: null, high24h: null, low24h: null, regime: '—', active: false },
  { pair: 'SOL-USDT', priceUsd: null, change24hPct: null, high24h: null, low24h: null, regime: '—', active: false }
];

function regimeTone(regime: string): PillTone {
  const r = regime.toUpperCase();
  if (r === 'TREND_UP' || r === 'UPTREND') return 'ok';
  if (r === 'BEAR_SHIELD' || r === 'DOWNTREND') return 'bad';
  if (r === 'VOL_EXPANSION') return 'warn';
  return 'default';
}

function fmtPrice(v: number | null): string {
  if (v === null || !Number.isFinite(v)) return '—';
  return v >= 1000
    ? `$${v.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`
    : `$${v.toFixed(2)}`;
}

function fmtChange(v: number | null): string {
  if (v === null || !Number.isFinite(v)) return '—';
  const clean = Math.abs(v) < 0.005 ? 0 : v;
  return `${clean > 0 ? '+' : ''}${clean.toFixed(2)}%`;
}

export function isSupportedPair(p: string): p is SupportedTradingPair {
  return (SUPPORTED_TRADING_PAIRS as readonly string[]).includes(p);
}

export function MarketScannerBar({
  token,
  scanner,
  v4Portfolio,
  selectedPair,
  activePair,
  onSelectPair,
  onActivated
}: MarketScannerBarProps): ReactNode {
  const [activatingPair, setActivatingPair] = useState<string | null>(null);
  const [actionMsg, setActionMsg] = useState<string | null>(null);

  const items = scanner.data?.pairs && scanner.data.pairs.length > 0 ? scanner.data.pairs : FALLBACK_PAIRS;
  const portfolioPairs = v4Portfolio?.data?.pairs ?? [];

  const handleActivate = async (pair: SupportedTradingPair): Promise<void> => {
    if (token === '') return;
    setActivatingPair(pair);
    setActionMsg(null);
    const ac = new AbortController();
    try {
      await updateRuntimeConfig(token, { tradingPair: pair }, ac.signal);
      setActionMsg(`Đã chuyển bot sang chạy cặp ${pair}.`);
      onActivated(pair);
    } catch (e) {
      setActionMsg(`Không đổi được cặp: ${describeFailure(toFailure(e))}`);
    } finally {
      setActivatingPair(null);
    }
  };

  const gridColsCls =
    items.length >= 4 ? 'grid-cols-1 sm:grid-cols-2 lg:grid-cols-4' : 'grid-cols-1 md:grid-cols-3';

  return (
    <section className="flex flex-col gap-2 min-w-0 mb-3" aria-label="Bộ quét đa cặp trực tiếp">
      <div className={`grid ${gridColsCls} gap-3 min-w-0`}>
        {items.map((item) => {
          const pairKey = isSupportedPair(item.pair) ? item.pair : 'ETH-USDT';
          const isSelected = selectedPair === pairKey;
          const isActive = activePair === item.pair || (scanner.data ? item.active : pairKey === activePair);
          const pState = portfolioPairs.find((p) => p.pair === item.pair) ?? null;
          const displayRegime = pState?.regime ?? item.regime;
          const changeCls =
            item.change24hPct === null || !Number.isFinite(item.change24hPct) || Math.abs(item.change24hPct) < 0.005
              ? 'text-[var(--text-secondary)]'
              : item.change24hPct > 0
                ? 'ok-text'
                : 'bad-text';

          return (
            <div
              key={item.pair}
              role="button"
              tabIndex={0}
              onClick={() => onSelectPair(pairKey)}
              onKeyDown={(e) => {
                if (e.key === 'Enter' || e.key === ' ') {
                  e.preventDefault();
                  onSelectPair(pairKey);
                }
              }}
              className={`card p-3 flex flex-col gap-2 cursor-pointer transition-colors min-w-0 ${
                isSelected
                  ? 'border-[var(--accent)] bg-[var(--bg-elevated)]'
                  : 'border-[var(--border-subtle)] bg-[var(--bg-surface)] hover:bg-[var(--bg-elevated)]'
              }`}
              aria-pressed={isSelected}
              title={`Xem biểu đồ nến ${item.pair}`}
            >
              <div className="flex items-center justify-between gap-2 min-w-0">
                <div className="flex items-center gap-1.5 min-w-0 flex-wrap">
                  <strong className="text-sm font-semibold text-[var(--text-primary)]">
                    {item.pair.replace('-USDT', '')}
                  </strong>
                  <span className="text-xs text-[var(--text-muted)]">/USDT</span>
                  {isSelected ? <Pill tone="default">Biểu đồ</Pill> : null}
                  {pState?.active ? <Pill tone="ok">LONG</Pill> : null}
                </div>
                <Pill tone={regimeTone(displayRegime)}>{displayRegime}</Pill>
              </div>

              <div className="flex items-baseline justify-between gap-2 min-w-0">
                <span className="font-mono font-semibold text-base tabular-nums text-[var(--text-primary)]">
                  {fmtPrice(item.priceUsd)}
                </span>
                <span className={`font-mono text-xs font-semibold tabular-nums ${changeCls}`}>
                  {fmtChange(item.change24hPct)} (24h)
                </span>
              </div>

              <div className="flex items-center justify-between gap-2 pt-1 border-t border-[var(--border-subtle)] min-w-0">
                <span className="text-xs font-mono text-[var(--text-muted)] truncate">
                  {item.low24h !== null && item.high24h !== null
                    ? `L ${fmtPrice(item.low24h)} · H ${fmtPrice(item.high24h)}`
                    : token === ''
                      ? 'Cần token để quét giá'
                      : 'Đang tải 24h…'}
                </span>
                {isActive ? (
                  <Pill tone="ok">Đang chạy</Pill>
                ) : (
                  <span onClick={(e) => e.stopPropagation()}>
                    <Btn
                      small
                      disabled={token === '' || activatingPair !== null}
                      onClick={() => void handleActivate(pairKey)}
                      title={`Chuyển bot sang giao dịch cặp ${pairKey}`}
                    >
                      {activatingPair === pairKey ? 'Đang đổi…' : 'Chạy cặp này'}
                    </Btn>
                  </span>
                )}
              </div>
            </div>
          );
        })}
      </div>
      {actionMsg !== null ? (
        <div className="text-xs text-[var(--accent)] px-1">{actionMsg}</div>
      ) : null}
    </section>
  );
}
