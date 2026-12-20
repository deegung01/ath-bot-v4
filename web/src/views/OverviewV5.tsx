import { useState, type ReactNode } from 'react';

import { isSupportedPair, type SupportedTradingPair } from '../components/MarketScannerBar';
import { PAIR_CATALOG, pairsForNetwork } from '../pairMeta';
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
  readonly strategyVersion?: string | null;
  readonly tf: string;
  readonly nowMs: number;
  readonly onSelectPair: (pair: SupportedTradingPair) => void;
  readonly onTfChange: (tf: string) => void;
  readonly onSetTradingPair?: (pair: SupportedTradingPair) => Promise<void>;
}

const PAIR_META: Record<string, { name: string; color: string }> = Object.fromEntries(
  PAIR_CATALOG.map((m) => [m.pair, { name: m.name, color: m.color }])
);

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
  strategyVersion = null,
  tf,
  onSelectPair,
  onTfChange,
  onSetTradingPair
}: OverviewV5Props): ReactNode {
  const [rightTab, setRightTab] = useState<'positions' | 'history'>('positions');
  const [pairBusy, setPairBusy] = useState<SupportedTradingPair | null>(null);
  const [pairMsg, setPairMsg] = useState<{ ok: boolean; text: string } | null>(null);

  const handleSetPair = async (pair: SupportedTradingPair): Promise<void> => {
    if (onSetTradingPair === undefined || pairBusy !== null) return;
    setPairBusy(pair);
    setPairMsg(null);
    try {
      await onSetTradingPair(pair);
      setPairMsg({ ok: true, text: `Đã chuyển bot sang giao dịch ${pair.replace('-', ' / ')}` });
    } catch (e) {
      setPairMsg({ ok: false, text: `Không đổi được cặp: ${e instanceof Error ? e.message : String(e)}` });
    } finally {
      setPairBusy(null);
    }
  };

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
  const network = String(port?.network ?? status.data?.network ?? '').toLowerCase();
  const fallbackPairs: readonly SupportedTradingPair[] = pairsForNetwork(network)
    .map((m) => m.pair)
    .filter((p): p is SupportedTradingPair => isSupportedPair(p));
  const scannerWatchlist = scannerPairs
    .map((p) => p.pair)
    .filter((p): p is SupportedTradingPair => isSupportedPair(p));
  const activePairSupported: SupportedTradingPair | null = isSupportedPair(activePair) ? activePair : null;
  const watchlistBase: SupportedTradingPair[] =
    scannerWatchlist.length > 0 ? scannerWatchlist : [...fallbackPairs];
  const watchlistPairs: SupportedTradingPair[] =
    activePairSupported !== null && !watchlistBase.includes(activePairSupported)
      ? [activePairSupported, ...watchlistBase]
      : watchlistBase;

  const selectedPort = (port?.pairs ?? []).find((p) => p.pair === chartPair);
  const recentTrades = (ledger.data?.rows ?? []).slice(0, 8);
  const signalAction = v4Signal.data?.action ?? 'HOLD';
  const modeLabel = (status.data?.mode ?? 'PAPER').toUpperCase() === 'LIVE' ? 'Tiền thật' : 'Thử nghiệm';
  const signalLabel =
    signalAction === 'BUY' ? 'Vào lệnh mua' : signalAction === 'EXIT' ? 'Thoát bảo vệ' : 'Đang theo dõi';
  const signalTone = signalAction === 'BUY' ? ' is-up' : signalAction === 'EXIT' ? ' is-down' : '';

  return (
    <div className="ov-page">
      {/* 1. Tổng tài sản — một khối phẳng, đường kẻ mảnh thay vì 4 hộp */}
      <section className="card ov-assets" aria-label="Tổng tài sản">
        <div className="ov-assets-grid">
          <div className="ov-asset-main">
            <div className="ov-label">Tổng tài sản</div>
            <div className="ov-equity tabular-nums">{fmtUsd(totalEquity)}</div>
          </div>

          <div className="ov-asset-cell">
            <div className="ov-label">Lãi / Lỗ ròng</div>
            <div
              className={`ov-value tabular-nums${
                totalPnlUsd === null ? '' : pnlPos ? ' is-up' : ' is-down'
              }`}
            >
              {totalPnlUsd === null ? '—' : `${pnlPos ? '+' : ''}${fmtUsd(totalPnlUsd)}`}
              {totalPnlPct !== null ? (
                <span className="ov-value-sub">({fmtPct(totalPnlPct)})</span>
              ) : null}
            </div>
          </div>

          <div className="ov-asset-cell">
            <div className="ov-label">Đang phân bổ / Tiền mặt</div>
            <div className="ov-value tabular-nums">
              {fmtUsd(deployedUsd)}
              <span className="ov-value-sub">/ {fmtUsd(cashUsd)}</span>
            </div>
          </div>

          <div className="ov-asset-cell">
            <div className="ov-label">Mức sụt giảm · {modeLabel}</div>
            <div
              className={`ov-value tabular-nums${
                (drawdownPct ?? 0) > 8 ? ' is-warn' : ' is-up'
              }`}
            >
              {drawdownPct === null ? '0.00%' : `${drawdownPct.toFixed(2)}%`}
            </div>
          </div>
        </div>

        <div className="ov-alloc">
          <div className="ov-alloc-bar" aria-hidden="true">
            {activePositions.map((p) => {
              const pct = Math.max(0, Math.min(100, ((p.sizeUsd ?? 0) / denom) * 100));
              return (
                <div
                  key={p.pair}
                  className="ov-alloc-seg"
                  style={{ width: `${pct}%`, background: PAIR_META[p.pair]?.color ?? 'var(--accent)' }}
                />
              );
            })}
            <div className="ov-alloc-seg" style={{ width: `${cashPct}%`, background: 'var(--border-strong)' }} />
          </div>
          <div className="ov-alloc-legend">
            {activePositions.map((p) => {
              const pct = (((p.sizeUsd ?? 0) / denom) * 100).toFixed(1);
              return (
                <span key={p.pair} className="ov-legend-item tabular-nums">
                  <span
                    className="ov-legend-swatch"
                    style={{ background: PAIR_META[p.pair]?.color ?? 'var(--accent)' }}
                  />
                  {p.pair.split('-')[0]} {pct}% ({fmtUsd(p.sizeUsd)})
                </span>
              );
            })}
            <span className="ov-legend-item tabular-nums">
              <span className="ov-legend-swatch" style={{ background: 'var(--border-strong)' }} />
              Tiền mặt {cashPct.toFixed(1)}% ({fmtUsd(cashUsd)})
            </span>
          </div>
        </div>
      </section>

      {/* 2. Cặp giao dịch — danh sách dòng phẳng, bấm xem biểu đồ, nút đặt cặp bot */}
      <section className="card ov-pairs" aria-label="Cặp giao dịch">
        <div className="ov-pairs-head">
          <div>
            <h2 className="ov-title">Cặp giao dịch</h2>
            <p className="ov-desc">
              Bot đang giao dịch <strong>{activePair.replace('-', ' / ')}</strong> · Bấm một dòng để xem biểu đồ.
            </p>
          </div>
          {pairMsg !== null ? (
            <span
              className={`ov-msg${pairMsg.ok ? ' is-up' : ' is-down'}`}
              role="status"
              aria-live="polite"
            >
              {pairMsg.text}
            </span>
          ) : null}
        </div>

        <div className="ov-pair-list">
          {watchlistPairs.map((pair) => {
            const scanItem = scannerPairs.find((s) => s.pair === pair);
            const portItem = (port?.pairs ?? []).find((p) => p.pair === pair);
            const isHolding = (portItem?.sizeUsd ?? 0) > 0.01;
            const isSelected = chartPair === pair;
            const isActiveTrade = activePair === pair;
            const sym = pair.split('-')[0];
            const price = scanItem?.priceUsd ?? portItem?.markPrice ?? null;
            const change24h = scanItem?.change24hPct ?? null;
            const changeTone =
              change24h === null || Math.abs(change24h) < 0.005
                ? ''
                : change24h > 0
                  ? ' is-up'
                  : ' is-down';

            return (
              <div
                key={pair}
                data-pair={pair}
                role="button"
                tabIndex={0}
                aria-pressed={isSelected}
                title={`Xem biểu đồ ${pair.replace('-', ' / ')}`}
                onClick={() => onSelectPair(pair)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    onSelectPair(pair);
                  }
                }}
                className={`ov-pair-row${isSelected ? ' is-selected' : ''}`}
              >
                <div className="ov-pair-id">
                  <span
                    className="ov-pair-dot"
                    style={{ background: PAIR_META[pair]?.color ?? 'var(--accent)' }}
                  />
                  <div className="ov-pair-names">
                    <div className="ov-pair-ticker">
                      {sym}
                      <span className="ov-pair-quote">/USDT</span>
                      {isHolding ? <span className="ov-held">Đang giữ</span> : null}
                    </div>
                    <div className="ov-pair-name">{PAIR_META[pair]?.name ?? pair}</div>
                  </div>
                </div>

                <div className={`ov-pair-price tabular-nums${price === null && scanner.data === null ? ' is-muted' : ''}`}>
                  {price === null && scanner.data === null ? 'Đang tải…' : fmtPrice(price)}
                </div>

                <div className={`ov-pair-change tabular-nums${changeTone}`}>
                  {change24h === null ? '—' : `${change24h >= 0 ? '+' : ''}${change24h.toFixed(2)}%`}
                  <span className="ov-pair-change-label">24h</span>
                </div>

                <div className="ov-pair-action" onClick={(e) => e.stopPropagation()}>
                  {isActiveTrade ? (
                    <span className="ov-pair-active">Đang giao dịch</span>
                  ) : (
                    <button
                      type="button"
                      className="ov-pair-btn"
                      disabled={pairBusy !== null || onSetTradingPair === undefined}
                      onClick={(e) => {
                        e.stopPropagation();
                        void handleSetPair(pair);
                      }}
                      aria-label={`Đặt ${pair} làm cặp giao dịch`}
                    >
                      {pairBusy === pair ? 'Đang đặt…' : `Đặt ${sym}`}
                    </button>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      </section>

      {/* 3. Biểu đồ + Vị thế/Lịch sử */}
      <div className="ov-main">
        <section className="card ov-chart" aria-label="Biểu đồ">
          <div className="ov-section-head">
            <div>
              <h2 className="ov-title">
                {chartPair.replace('-', ' / ')} <span className="ov-tf-label">· {tf}</span>
              </h2>
              <p className="ov-desc">
                {`Biểu đồ nến thời gian thực${strategyVersion !== null && strategyVersion !== '' ? ` · Chiến lược ${strategyVersion}` : ''}`}
              </p>
            </div>
            <div className="segmented" role="group" aria-label="Khung thời gian biểu đồ">
              {(['1H', '4H', '1D'] as const).map((item) => (
                <button
                  key={item}
                  type="button"
                  className={`segmented-btn${tf === item ? ' is-active' : ''}`}
                  aria-pressed={tf === item}
                  onClick={() => onTfChange(item)}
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

          <div className="ov-chart-stats">
            <div className="ov-stat">
              <div className="ov-stat-label">Trạng thái tín hiệu</div>
              <div className={`ov-stat-value${signalTone}`}>{signalLabel}</div>
            </div>
            <div className="ov-stat">
              <div className="ov-stat-label">Giá vào lệnh</div>
              <div className="ov-stat-value tabular-nums">{fmtPrice(selectedPort?.entryPrice)}</div>
            </div>
            <div className="ov-stat">
              <div className="ov-stat-label">Cắt lỗ bảo vệ</div>
              <div className="ov-stat-value is-down tabular-nums">
                {fmtPrice(selectedPort?.hardSlPrice ?? v4Signal.data?.levels?.hardSlPrice)}
              </div>
            </div>
            <div className="ov-stat">
              <div className="ov-stat-label">Chốt lời đuổi (Trail)</div>
              <div className="ov-stat-value is-up tabular-nums">
                {fmtPrice(selectedPort?.chandelierStopPrice ?? v4Signal.data?.levels?.chandelierStopPrice)}
              </div>
            </div>
          </div>
        </section>

        <section className="card ov-side" aria-label="Vị thế và lịch sử">
          <div className="ov-section-head">
            <h2 className="ov-title">Vị thế &amp; Lịch sử</h2>
            <div className="segmented" role="group" aria-label="Vị thế hoặc lịch sử">
              <button
                type="button"
                className={`segmented-btn${rightTab === 'positions' ? ' is-active' : ''}`}
                aria-pressed={rightTab === 'positions'}
                onClick={() => setRightTab('positions')}
              >
                Đang giữ ({activePositions.length})
              </button>
              <button
                type="button"
                className={`segmented-btn${rightTab === 'history' ? ' is-active' : ''}`}
                aria-pressed={rightTab === 'history'}
                onClick={() => setRightTab('history')}
              >
                Lịch sử ({recentTrades.length})
              </button>
            </div>
          </div>

          {rightTab === 'positions' ? (
            activePositions.length === 0 ? (
              <div className="ov-empty">
                Chưa có vị thế đang mở — bot đang giữ 100% tiền mặt chờ tín hiệu đẹp.
              </div>
            ) : (
              <div className="ov-list">
                {activePositions.map((p) => {
                  const upnl = p.unrealizedPnlUsd ?? 0;
                  const pos = upnl >= 0;
                  return (
                    <div key={p.pair} className="ov-list-row">
                      <div className="ov-list-main">
                        <div className="ov-list-title">{p.pair.replace('-', ' / ')}</div>
                        <div className="ov-list-sub tabular-nums">
                          Vào {fmtPrice(p.entryPrice)} · Vốn {fmtUsd(p.sizeUsd)}
                        </div>
                      </div>
                      <div className={`ov-list-num tabular-nums${pos ? ' is-up' : ' is-down'}`}>
                        <div className="ov-list-title">
                          {pos ? '+' : ''}
                          {fmtUsd(upnl)}
                        </div>
                        <div className="ov-list-sub">{fmtPct(p.unrealizedPnlPct)}</div>
                      </div>
                    </div>
                  );
                })}
              </div>
            )
          ) : recentTrades.length === 0 ? (
            <div className="ov-empty">Chưa có giao dịch nào trong khoảng thời gian này.</div>
          ) : (
            <div className="ov-list">
              {recentTrades.map((t, idx) => {
                const pnl = t.realizedPnlUsd ?? null;
                const pos = typeof pnl === 'number' && pnl >= 0;
                const rawSide =
                  (t as unknown as { side?: string; action?: string }).side ??
                  (t as unknown as { action?: string }).action ??
                  '';
                const isBuy = rawSide.toUpperCase() === 'BUY';
                const ts = t.atMs ?? null;
                return (
                  <div key={idx} className="ov-list-row">
                    <div className="ov-list-main">
                      <div className="ov-list-title">
                        <span className={`ov-tag${isBuy ? ' is-buy' : ' is-sell'}`}>{isBuy ? 'MUA' : 'BÁN'}</span>
                        {(t.symbol ?? activePair).replace('-', ' / ')}
                      </div>
                      <div className="ov-list-sub">{ts ? new Date(ts).toLocaleString('vi-VN') : '—'}</div>
                    </div>
                    <div
                      className={`ov-list-num tabular-nums${
                        pnl === null ? '' : pos ? ' is-up' : ' is-down'
                      }`}
                    >
                      <div className="ov-list-title">
                        {pnl === null ? '—' : `${pos ? '+' : ''}${fmtUsd(pnl)}`}
                      </div>
                      <div className="ov-list-sub">{t.fillPrice ? `$${t.fillPrice}` : 'Đã khớp'}</div>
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
