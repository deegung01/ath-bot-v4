import { useState, type ReactNode } from 'react';

import { isSupportedPair, type SupportedTradingPair } from '../components/MarketScannerBar';
import { TradingViewWrapper } from '../components/TradingViewWrapper';
import type { Poll } from '../poll';
import type {
  CandlesPayload,
  DashboardStatus,
  LedgerPayload,
  MarketScannerPayload,
  OrdersPayload,
  V4PortfolioPayload,
  V4SignalPayload
} from '../types';

export interface OverviewV5Props {
  readonly status: Poll<DashboardStatus>;
  readonly ledger: Poll<LedgerPayload>;
  readonly orders: Poll<OrdersPayload>;
  readonly candles: Poll<CandlesPayload>;
  readonly v4Portfolio: Poll<V4PortfolioPayload>;
  readonly v4Signal: Poll<V4SignalPayload>;
  readonly scanner: Poll<MarketScannerPayload>;
  readonly chartPair: SupportedTradingPair;
  readonly activePair: string;
  readonly tf: string;
  readonly nowMs: number;
  readonly onSelectPair: (pair: SupportedTradingPair) => void;
  readonly onTfChange: (tf: string) => void;
}

const DEFAULT_PAIRS: readonly SupportedTradingPair[] = [
  'CBBTC-USDT',
  'NVDAX-USDT',
  'SPCX-USDT',
  'ANT-USDT'
];

const PAIR_META: Record<string, { name: string; color: string }> = {
  'CBBTC-USDT': { name: 'Bitcoin · Solana', color: '#3b82f6' },
  'NVDAX-USDT': { name: 'NVIDIA Token', color: '#10b981' },
  'SPCX-USDT': { name: 'SpaceX Token', color: '#8b5cf6' },
  'ANT-USDT': { name: 'Anthropic Token', color: '#f59e0b' },
  'SOL-USDT': { name: 'Solana', color: '#14b8a6' },
  'ETH-USDT': { name: 'Ethereum', color: '#6366f1' },
  'BTC-USDT': { name: 'Bitcoin', color: '#f59e0b' },
  'ARB-USDT': { name: 'Arbitrum', color: '#38bdf8' },
  'LINK-USDT': { name: 'Chainlink', color: '#3b82f6' }
};

function fmtUsd(v: number | null | undefined, digits = 2): string {
  if (typeof v !== 'number' || !Number.isFinite(v)) return '—';
  return `$${v.toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits })}`;
}

function fmtPrice(v: number | null | undefined): string {
  if (typeof v !== 'number' || !Number.isFinite(v)) return '—';
  const digits = v >= 1000 ? 0 : v >= 10 ? 2 : 4;
  return fmtUsd(v, digits);
}

function fmtPct(v: number | null | undefined): string {
  if (typeof v !== 'number' || !Number.isFinite(v)) return '—';
  return `${v >= 0 ? '+' : ''}${v.toFixed(2)}%`;
}

export function OverviewV5({
  status,
  ledger,
  candles,
  v4Portfolio,
  v4Signal,
  scanner,
  chartPair,
  activePair,
  tf,
  onSelectPair,
  onTfChange
}: OverviewV5Props): ReactNode {
  const [rightTab, setRightTab] = useState<'positions' | 'history'>('positions');

  const port = v4Portfolio.data;
  const totalEquity = port?.equityUsd ?? status.data?.equityUsd ?? null;
  const cashUsd = port?.cashUsd ?? totalEquity;
  const deployedUsd = port?.deployedUsd ?? 0;
  const totalPnlUsd = port?.totalPnlUsd ?? null;
  const totalPnlPct = port?.totalPnlPct ?? null;
  const drawdownPct = port?.drawdownPct ?? null;
  const pnlPos = typeof totalPnlUsd === 'number' && totalPnlUsd >= 0;

  const activePositions = (port?.pairs ?? []).filter((p) => (p.sizeUsd ?? 0) > 0.01);
  const denom = typeof totalEquity === 'number' && totalEquity > 0 ? totalEquity : 1;
  const cashPct =
    typeof cashUsd === 'number' && totalEquity && totalEquity > 0
      ? Math.max(0, Math.min(100, (cashUsd / totalEquity) * 100))
      : 100;

  const scannerPairs = scanner.data?.pairs ?? [];
  const watchlistPairs: SupportedTradingPair[] =
    scannerPairs.length > 0
      ? scannerPairs
          .map((p) => p.pair)
          .filter((p): p is SupportedTradingPair => isSupportedPair(p))
          .slice(0, 4)
      : [...DEFAULT_PAIRS];

  const selectedPort = (port?.pairs ?? []).find((p) => p.pair === chartPair);
  const recentTrades = (ledger.data?.rows ?? []).slice(0, 8);
  const signalAction = v4Signal.data?.action ?? 'HOLD';
  const modeLabel = (status.data?.mode ?? 'PAPER').toUpperCase() === 'LIVE' ? 'Tiền thật' : 'Thử nghiệm';

  return (
    <div style={{ display: 'flex', flexDirection: 'column', gap: 18, minWidth: 0 }}>
      {/* 1. MINIMAL TOP SUMMARY BAR */}
      <section
        style={{
          background: '#0f131c',
          border: '1px solid rgba(255,255,255,0.07)',
          borderRadius: 14,
          padding: '20px 24px',
          display: 'flex',
          flexDirection: 'column',
          gap: 16
        }}
      >
        <div
          style={{
            display: 'grid',
            gridTemplateColumns: 'repeat(4, minmax(0, 1fr))',
            gap: 16,
            alignItems: 'end'
          }}
        >
          <div>
            <div style={{ fontSize: 12, color: '#8490a6', marginBottom: 4 }}>Tổng tài sản</div>
            <div
              className="tabular-nums"
              style={{ fontSize: 30, fontWeight: 700, letterSpacing: '-0.03em', color: '#f3f6fb', lineHeight: 1.1 }}
            >
              {fmtUsd(totalEquity)}
            </div>
          </div>

          <div>
            <div style={{ fontSize: 12, color: '#8490a6', marginBottom: 4 }}>Lãi / Lỗ ròng</div>
            <div
              className="tabular-nums"
              style={{
                fontSize: 18,
                fontWeight: 700,
                color: totalPnlUsd === null ? '#8490a6' : pnlPos ? '#10b981' : '#ef4444'
              }}
            >
              {totalPnlUsd === null ? '—' : `${pnlPos ? '+' : ''}${fmtUsd(totalPnlUsd)}`}
              {totalPnlPct !== null ? (
                <span style={{ fontSize: 12.5, fontWeight: 600, marginLeft: 6 }}>({fmtPct(totalPnlPct)})</span>
              ) : null}
            </div>
          </div>

          <div>
            <div style={{ fontSize: 12, color: '#8490a6', marginBottom: 4 }}>Đang phân bổ / Tiền mặt</div>
            <div className="tabular-nums" style={{ fontSize: 16, fontWeight: 600, color: '#e2e8f0' }}>
              {fmtUsd(deployedUsd)} <span style={{ color: '#5f6b80', fontWeight: 400 }}>/ {fmtUsd(cashUsd)}</span>
            </div>
          </div>

          <div style={{ textAlign: 'right' }}>
            <div style={{ fontSize: 12, color: '#8490a6', marginBottom: 4 }}>Mức sụt giảm (Drawdown)</div>
            <div
              className="tabular-nums"
              style={{
                fontSize: 16,
                fontWeight: 700,
                color: (drawdownPct ?? 0) > 8 ? '#f59e0b' : '#10b981'
              }}
            >
              {drawdownPct === null ? '0.00%' : `${drawdownPct.toFixed(2)}%`}
              <span style={{ fontSize: 11.5, color: '#8490a6', fontWeight: 500, marginLeft: 6 }}>· {modeLabel}</span>
            </div>
          </div>
        </div>

        {/* Clean Allocation Bar */}
        <div style={{ display: 'flex', flexDirection: 'column', gap: 7 }}>
          <div style={{ height: 6, borderRadius: 999, overflow: 'hidden', display: 'flex', gap: 2, background: '#19202e' }}>
            {activePositions.map((p) => {
              const pct = Math.max(0, Math.min(100, ((p.sizeUsd ?? 0) / denom) * 100));
              const color = PAIR_META[p.pair]?.color ?? '#3b82f6';
              return <div key={p.pair} style={{ width: `${pct}%`, background: color }} />;
            })}
            <div style={{ width: `${cashPct}%`, background: '#334155' }} />
          </div>
          <div style={{ display: 'flex', alignItems: 'center', gap: 16, flexWrap: 'wrap', fontSize: 11.5, color: '#8490a6' }}>
            {activePositions.map((p) => {
              const pct = (((p.sizeUsd ?? 0) / denom) * 100).toFixed(1);
              const color = PAIR_META[p.pair]?.color ?? '#3b82f6';
              return (
                <span key={p.pair} className="tabular-nums" style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
                  <span style={{ width: 7, height: 7, borderRadius: 2, background: color }} />
                  {p.pair.split('-')[0]} {pct}% ({fmtUsd(p.sizeUsd)})
                </span>
              );
            })}
            <span className="tabular-nums" style={{ display: 'inline-flex', alignItems: 'center', gap: 6 }}>
              <span style={{ width: 7, height: 7, borderRadius: 2, background: '#334155' }} />
              Tiền mặt {cashPct.toFixed(1)}% ({fmtUsd(cashUsd)})
            </span>
          </div>
        </div>
      </section>

      {/* 2. 4-PAIR WATCHLIST — CLEAN EQUAL GRID */}
      <section style={{ display: 'grid', gridTemplateColumns: 'repeat(4, minmax(0, 1fr))', gap: 12 }}>
        {watchlistPairs.map((pair) => {
          const scanItem = scannerPairs.find((s) => s.pair === pair);
          const portItem = (port?.pairs ?? []).find((p) => p.pair === pair);
          const isHolding = (portItem?.sizeUsd ?? 0) > 0.01;
          const isSelected = chartPair === pair;
          const sym = pair.split('-')[0];
          const price = scanItem?.priceUsd ?? portItem?.markPrice ?? null;
          const upnlPct = portItem?.unrealizedPnlPct ?? null;

          return (
            <button
              key={pair}
              type="button"
              onClick={() => onSelectPair(pair)}
              style={{
                background: isSelected ? '#151c2b' : '#0f131c',
                border: isSelected ? '1px solid #3b82f6' : '1px solid rgba(255,255,255,0.07)',
                borderRadius: 12,
                padding: '14px 16px',
                textAlign: 'left',
                cursor: 'pointer',
                display: 'flex',
                flexDirection: 'column',
                gap: 8,
                transition: 'border-color 0.15s ease'
              }}
            >
              <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
                <div>
                  <div style={{ fontSize: 14, fontWeight: 700, color: '#f3f6fb' }}>{sym}</div>
                  <div style={{ fontSize: 11, color: '#78849b' }}>{PAIR_META[pair]?.name ?? pair}</div>
                </div>
                <span
                  style={{
                    fontSize: 11,
                    fontWeight: 600,
                    padding: '2px 8px',
                    borderRadius: 999,
                    background: isHolding ? 'rgba(16,185,129,0.14)' : 'rgba(255,255,255,0.05)',
                    color: isHolding ? '#10b981' : '#8490a6'
                  }}
                >
                  {isHolding ? 'Đang giữ' : 'Đang chờ'}
                </span>
              </div>

              <div className="tabular-nums" style={{ fontSize: 18, fontWeight: 700, color: '#f3f6fb' }}>
                {fmtPrice(price)}
              </div>

              <div
                className="tabular-nums"
                style={{
                  display: 'flex',
                  justifyContent: 'space-between',
                  fontSize: 11.5,
                  color: '#78849b',
                  paddingTop: 8,
                  borderTop: '1px solid rgba(255,255,255,0.05)'
                }}
              >
                <span>{activePair === pair ? 'Cặp chính' : `Khung ${tf}`}</span>
                <span style={{ color: upnlPct === null ? '#78849b' : upnlPct >= 0 ? '#10b981' : '#ef4444', fontWeight: 600 }}>
                  {isHolding && upnlPct !== null ? fmtPct(upnlPct) : '0% vốn'}
                </span>
              </div>
            </button>
          );
        })}
      </section>

      {/* 3. MAIN 2-COLUMN: CHART (62%) + CLEAN POSITIONS/HISTORY (38%) */}
      <div style={{ display: 'grid', gridTemplateColumns: 'minmax(0, 1.62fr) minmax(0, 1fr)', gap: 16, alignItems: 'start' }}>
        {/* Left: Candlestick Chart + 4 Concrete Details */}
        <section
          style={{
            background: '#0f131c',
            border: '1px solid rgba(255,255,255,0.07)',
            borderRadius: 14,
            padding: '18px 20px',
            display: 'flex',
            flexDirection: 'column',
            gap: 14,
            minWidth: 0
          }}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center', gap: 12 }}>
            <div>
              <div style={{ fontSize: 15, fontWeight: 700, color: '#f3f6fb' }}>
                {chartPair.replace('-', ' / ')} <span style={{ color: '#78849b', fontWeight: 500 }}>· {tf}</span>
              </div>
              <div style={{ fontSize: 12, color: '#78849b' }}>Biểu đồ nến thời gian thực · Chiến lược Trend-Rider 4H</div>
            </div>
            <div style={{ display: 'inline-flex', gap: 4, background: '#090c12', padding: 3, borderRadius: 9, border: '1px solid rgba(255,255,255,0.06)' }}>
              {(['1H', '4H', '1D'] as const).map((item) => (
                <button
                  key={item}
                  type="button"
                  onClick={() => onTfChange(item)}
                  style={{
                    padding: '4px 10px',
                    borderRadius: 6,
                    border: 0,
                    cursor: 'pointer',
                    fontSize: 12,
                    fontWeight: 600,
                    background: tf === item ? '#1b2334' : 'transparent',
                    color: tf === item ? '#f3f6fb' : '#78849b'
                  }}
                >
                  {item}
                </button>
              ))}
            </div>
          </div>

          <TradingViewWrapper
            compact
            pair={chartPair}
            candles={candles}
            tf={tf}
            onTfChange={onTfChange}
            height={340}
            v4Signal={v4Signal.data}
          />

          <div style={{ display: 'grid', gridTemplateColumns: 'repeat(4, minmax(0, 1fr))', gap: 10 }}>
            <div style={{ background: '#0a0d14', border: '1px solid rgba(255,255,255,0.06)', borderRadius: 10, padding: '10px 12px' }}>
              <div style={{ fontSize: 11, color: '#78849b' }}>Trạng thái tín hiệu</div>
              <div style={{ fontSize: 13, fontWeight: 700, color: '#f3f6fb', marginTop: 3 }}>
                {signalAction === 'BUY' ? 'Vào lệnh mua' : signalAction === 'EXIT' ? 'Thoát bảo vệ' : 'Đang theo dõi'}
              </div>
            </div>
            <div style={{ background: '#0a0d14', border: '1px solid rgba(255,255,255,0.06)', borderRadius: 10, padding: '10px 12px' }}>
              <div style={{ fontSize: 11, color: '#78849b' }}>Giá vào lệnh</div>
              <div className="tabular-nums" style={{ fontSize: 13, fontWeight: 700, color: '#f3f6fb', marginTop: 3 }}>
                {fmtPrice(selectedPort?.entryPrice)}
              </div>
            </div>
            <div style={{ background: '#0a0d14', border: '1px solid rgba(255,255,255,0.06)', borderRadius: 10, padding: '10px 12px' }}>
              <div style={{ fontSize: 11, color: '#78849b' }}>Cắt lỗ bảo vệ</div>
              <div className="tabular-nums" style={{ fontSize: 13, fontWeight: 700, color: '#ef4444', marginTop: 3 }}>
                {fmtPrice(selectedPort?.hardSlPrice ?? v4Signal.data?.levels?.hardSlPrice)}
              </div>
            </div>
            <div style={{ background: '#0a0d14', border: '1px solid rgba(255,255,255,0.06)', borderRadius: 10, padding: '10px 12px' }}>
              <div style={{ fontSize: 11, color: '#78849b' }}>Chốt lời đuổi (Trail)</div>
              <div className="tabular-nums" style={{ fontSize: 13, fontWeight: 700, color: '#10b981', marginTop: 3 }}>
                {fmtPrice(selectedPort?.chandelierStopPrice ?? v4Signal.data?.levels?.chandelierStopPrice)}
              </div>
            </div>
          </div>
        </section>

        {/* Right: Clean Positions & Trade History Panel */}
        <section
          style={{
            background: '#0f131c',
            border: '1px solid rgba(255,255,255,0.07)',
            borderRadius: 14,
            padding: '18px 20px',
            display: 'flex',
            flexDirection: 'column',
            gap: 14,
            minWidth: 0
          }}
        >
          <div style={{ display: 'flex', justifyContent: 'space-between', alignItems: 'center' }}>
            <div style={{ fontSize: 15, fontWeight: 700, color: '#f3f6fb' }}>Vị thế &amp; Lịch sử</div>
            <div style={{ display: 'inline-flex', gap: 3, background: '#090c12', padding: 3, borderRadius: 9, border: '1px solid rgba(255,255,255,0.06)' }}>
              <button
                type="button"
                onClick={() => setRightTab('positions')}
                style={{
                  padding: '4px 10px',
                  borderRadius: 6,
                  border: 0,
                  cursor: 'pointer',
                  fontSize: 12,
                  fontWeight: 600,
                  background: rightTab === 'positions' ? '#1b2334' : 'transparent',
                  color: rightTab === 'positions' ? '#f3f6fb' : '#78849b'
                }}
              >
                Đang giữ ({activePositions.length})
              </button>
              <button
                type="button"
                onClick={() => setRightTab('history')}
                style={{
                  padding: '4px 10px',
                  borderRadius: 6,
                  border: 0,
                  cursor: 'pointer',
                  fontSize: 12,
                  fontWeight: 600,
                  background: rightTab === 'history' ? '#1b2334' : 'transparent',
                  color: rightTab === 'history' ? '#f3f6fb' : '#78849b'
                }}
              >
                Lịch sử ({recentTrades.length})
              </button>
            </div>
          </div>

          {rightTab === 'positions' ? (
            activePositions.length === 0 ? (
              <div
                style={{
                  padding: '28px 16px',
                  textAlign: 'center',
                  borderRadius: 10,
                  background: '#0a0d14',
                  border: '1px dashed rgba(255,255,255,0.08)',
                  color: '#78849b',
                  fontSize: 13
                }}
              >
                Chưa có vị thế đang mở — bot đang giữ 100% tiền mặt chờ tín hiệu đẹp.
              </div>
            ) : (
              <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
                {activePositions.map((p) => {
                  const upnl = p.unrealizedPnlUsd ?? 0;
                  const pos = upnl >= 0;
                  return (
                    <div
                      key={p.pair}
                      style={{
                        display: 'flex',
                        justifyContent: 'space-between',
                        alignItems: 'center',
                        padding: '11px 13px',
                        borderRadius: 10,
                        background: '#0a0d14',
                        border: '1px solid rgba(255,255,255,0.06)'
                      }}
                    >
                      <div>
                        <div style={{ fontWeight: 700, fontSize: 13.5, color: '#f3f6fb' }}>{p.pair.replace('-', ' / ')}</div>
                        <div className="tabular-nums" style={{ fontSize: 11.5, color: '#78849b' }}>
                          Vào {fmtPrice(p.entryPrice)} · Vốn {fmtUsd(p.sizeUsd)}
                        </div>
                      </div>
                      <div className="tabular-nums" style={{ textAlign: 'right' }}>
                        <div style={{ fontWeight: 700, fontSize: 13.5, color: pos ? '#10b981' : '#ef4444' }}>
                          {pos ? '+' : ''}
                          {fmtUsd(upnl)}
                        </div>
                        <div style={{ fontSize: 11.5, color: pos ? '#10b981' : '#ef4444' }}>
                          {fmtPct(p.unrealizedPnlPct)}
                        </div>
                      </div>
                    </div>
                  );
                })}
              </div>
            )
          ) : recentTrades.length === 0 ? (
            <div
              style={{
                padding: '28px 16px',
                textAlign: 'center',
                borderRadius: 10,
                background: '#0a0d14',
                border: '1px dashed rgba(255,255,255,0.08)',
                color: '#78849b',
                fontSize: 13
              }}
            >
              Chưa có giao dịch nào trong khoảng thời gian này.
            </div>
          ) : (
            <div style={{ display: 'flex', flexDirection: 'column', gap: 8 }}>
              {recentTrades.map((t, idx) => {
                const pnl = t.realizedPnlUsd ?? null;
                const pos = typeof pnl === 'number' && pnl >= 0;
                const rawSide = (t as unknown as { side?: string; action?: string }).side ?? (t as unknown as { action?: string }).action ?? '';
                const isBuy = rawSide.toUpperCase() === 'BUY';
                const ts = t.atMs ?? null;
                return (
                  <div
                    key={idx}
                    style={{
                      display: 'flex',
                      justifyContent: 'space-between',
                      alignItems: 'center',
                      padding: '10px 12px',
                      borderRadius: 10,
                      background: '#0a0d14',
                      border: '1px solid rgba(255,255,255,0.06)'
                    }}
                  >
                    <div style={{ display: 'flex', alignItems: 'center', gap: 10 }}>
                      <span
                        style={{
                          width: 44,
                          textAlign: 'center',
                          padding: '3px 0',
                          borderRadius: 6,
                          fontSize: 11,
                          fontWeight: 700,
                          background: isBuy ? 'rgba(16,185,129,0.14)' : 'rgba(239,68,68,0.14)',
                          color: isBuy ? '#10b981' : '#ef4444'
                        }}
                      >
                        {isBuy ? 'MUA' : 'BÁN'}
                      </span>
                      <div>
                        <div style={{ fontSize: 13, fontWeight: 600, color: '#f3f6fb' }}>{activePair.replace('-', ' / ')}</div>
                        <div style={{ fontSize: 11, color: '#78849b' }}>{ts ? new Date(ts).toLocaleString('vi-VN') : '—'}</div>
                      </div>
                    </div>
                    <div className="tabular-nums" style={{ textAlign: 'right' }}>
                      <div style={{ fontSize: 13, fontWeight: 700, color: pnl === null ? '#f3f6fb' : pos ? '#10b981' : '#ef4444' }}>
                        {pnl === null ? '—' : `${pos ? '+' : ''}${fmtUsd(pnl)}`}
                      </div>
                      <div style={{ fontSize: 11, color: '#78849b' }}>{t.fillPrice ? `$${t.fillPrice}` : 'Đã khớp'}</div>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </section>
      </div>
    </div>
  );
}
