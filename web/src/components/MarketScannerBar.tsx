import { useState, type ReactNode } from 'react';
import { describeFailure, toFailure, updateRuntimeConfig } from '../api';
import { regimeShort } from '../labels';
import { PAIR_CATALOG, pairsForNetwork, type CatalogPair } from '../pairMeta';
import type { Poll } from '../poll';
import type { MarketScannerPayload, ScannerPairItem, V4PortfolioPayload } from '../types';
import { Btn, Pill, type PillTone } from './ui';

export type SupportedTradingPair = CatalogPair;

export const SUPPORTED_TRADING_PAIRS: readonly SupportedTradingPair[] = PAIR_CATALOG.map((m) => m.pair);

export interface MarketScannerBarProps {
  readonly token: string;
  readonly sessionAuth?: boolean;
  readonly scanner: Poll<MarketScannerPayload>;
  readonly v4Portfolio?: Poll<V4PortfolioPayload>;
  /** Mạng runtime (`/api/status` / `/api/config/summary`) để lọc cặp hiển thị theo mạng. */
  readonly network?: string | null;
  readonly selectedPair: SupportedTradingPair;
  readonly activePair: string;
  readonly onSelectPair: (pair: SupportedTradingPair) => void;
  readonly onActivated: (pair: SupportedTradingPair) => void;
}

/** Placeholder khi chưa có scanner — chỉ gồm cặp hợp lệ của mạng hiện tại (không hardcode cặp chéo mạng). */
function fallbackScannerPairs(network: string | null | undefined, activePair: string): readonly ScannerPairItem[] {
  return pairsForNetwork(network).map((m) => ({
    pair: m.pair,
    priceUsd: null,
    change24hPct: null,
    high24h: null,
    low24h: null,
    regime: '—',
    active: m.pair === activePair
  }));
}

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
  sessionAuth = false,
  scanner,
  v4Portfolio,
  network = null,
  selectedPair,
  activePair,
  onSelectPair,
  onActivated
}: MarketScannerBarProps): ReactNode {
  const connected = token !== '' || sessionAuth;
  const [activatingPair, setActivatingPair] = useState<string | null>(null);
  const [actionMsg, setActionMsg] = useState<string | null>(null);

  const effectiveNetwork = v4Portfolio?.data?.network ?? network ?? '';
  const networkPairs = pairsForNetwork(effectiveNetwork).map((m) => m.pair);
  const allowedPairs = new Set<string>(networkPairs);
  const fallbackPairs = fallbackScannerPairs(effectiveNetwork, activePair);
  const scannerPairs = scanner.data?.pairs ?? [];
  const scannerAllowed = scannerPairs.filter((item) => allowedPairs.has(item.pair));
  const items = scannerAllowed.length > 0 ? scannerAllowed : fallbackPairs;
  const portfolioPairs = v4Portfolio?.data?.pairs ?? [];

  const handleActivate = async (pair: SupportedTradingPair): Promise<void> => {
    if (!connected) return;
    setActivatingPair(pair);
    setActionMsg(null);
    const ac = new AbortController();
    try {
      await updateRuntimeConfig(token, { tradingPair: pair }, ac.signal);
      setActionMsg(`Đã chọn ${pair} làm cặp chính (hiển thị) — bot vẫn xoay vòng rổ đa mã.`);
      onActivated(pair);
    } catch (e) {
      setActionMsg(`Không đổi được cặp chính: ${describeFailure(toFailure(e))}`);
    } finally {
      setActivatingPair(null);
    }
  };

  return (
    <section className="card scanner-card mb-3" aria-label="Bộ quét đa cặp trực tiếp">
      <div className="scanner-head">
        <h2 className="lbl m-0">Cặp thị trường</h2>
        <span className="src">
          Bấm một cặp để xem biểu đồ · “Xem chính” chỉ đổi mã hiển thị — bot vẫn xoay vòng rổ đa mã
        </span>
      </div>
      <div className="scanner-grid">
        {items.map((item) => {
          const pairKey: SupportedTradingPair = isSupportedPair(item.pair)
            ? item.pair
            : (networkPairs.find((p): p is SupportedTradingPair => isSupportedPair(p)) ?? selectedPair);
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
              className={`scanner-item${isSelected ? ' is-selected' : ''}`}
              aria-pressed={isSelected}
              title={`Xem biểu đồ nến ${item.pair}`}
            >
              <div className="scanner-item-head">
                <div className="flex items-center gap-1.5 min-w-0 flex-wrap">
                  <strong className="text-sm font-semibold text-[var(--text-primary)]">
                    {item.pair.replace('-USDT', '')}
                  </strong>
                  <span className="text-[13px] text-[var(--text-muted)]">/USDT</span>
                  {isSelected ? <Pill tone="default">Biểu đồ</Pill> : null}
                  {pState?.active ? <Pill tone="ok">Đang giữ</Pill> : null}
                </div>
                <Pill tone={regimeTone(displayRegime)}>{regimeShort(displayRegime)}</Pill>
              </div>

              <div className="scanner-item-price">
                <span className="font-mono font-semibold text-base tabular-nums text-[var(--text-primary)]">
                  {fmtPrice(item.priceUsd)}
                </span>
                <span className={`font-mono text-[13px] font-semibold tabular-nums ${changeCls}`}>
                  {fmtChange(item.change24hPct)} (24h)
                </span>
              </div>

              <div className="scanner-item-foot">
                <span className="text-[13px] font-mono text-[var(--text-muted)]">
                  {item.low24h !== null && item.high24h !== null
                    ? `Thấp ${fmtPrice(item.low24h)} · Cao ${fmtPrice(item.high24h)}`
                    : !connected
                      ? 'Cần kết nối để quét giá'
                      : 'Đang tải dữ liệu 24h…'}
                </span>
                {isActive ? (
                  <Pill tone="ok" title="Cặp đang xem chính — bot vẫn xoay vòng rổ đa mã">
                    Đang xem chính
                  </Pill>
                ) : (
                  <span onClick={(e) => e.stopPropagation()}>
                    <Btn
                      small
                      disabled={!connected || activatingPair !== null}
                      onClick={() => void handleActivate(pairKey)}
                      title={`Đặt ${pairKey} làm cặp xem chính — bot vẫn xoay vòng rổ đa mã`}
                    >
                      {activatingPair === pairKey ? 'Đang đổi…' : 'Xem chính'}
                    </Btn>
                  </span>
                )}
              </div>
            </div>
          );
        })}
      </div>
      {actionMsg !== null ? <div className="text-[13px] text-[var(--accent)] px-1">{actionMsg}</div> : null}
    </section>
  );
}
