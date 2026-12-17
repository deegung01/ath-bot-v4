import type { ReactNode } from 'react';

import { isSupportedPair, type SupportedTradingPair } from '../components/MarketScannerBar';
import { TradesTable } from '../components/TradesTable';
import { TradingViewWrapper } from '../components/TradingViewWrapper';
import { Pill } from '../components/ui';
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
  readonly range: string;
  readonly nowMs: number;
  readonly onSelectPair: (pair: SupportedTradingPair) => void;
  readonly onTfChange: (tf: string) => void;
  readonly onRangeChange: (range: string) => void;
}

const DEFAULT_PAIRS: readonly SupportedTradingPair[] = [
  'CBBTC-USDT',
  'NVDAX-USDT',
  'SPCX-USDT',
  'ANT-USDT'
];

const PAIR_LABELS: Record<string, string> = {
  'CBBTC-USDT': 'Bitcoin (Solana)',
  'NVDAX-USDT': 'NVIDIA Token',
  'SPCX-USDT': 'SpaceX Token',
  'ANT-USDT': 'Anthropic Token',
  'SOL-USDT': 'Solana',
  'ETH-USDT': 'Ethereum',
  'BTC-USDT': 'Bitcoin',
  'ARB-USDT': 'Arbitrum',
  'LINK-USDT': 'Chainlink'
};

const SEGMENT_COLORS = ['#3b82f6', '#10b981', '#8b5cf6', '#f59e0b'];

function fmtUsd(v: number | null | undefined): string {
  if (typeof v !== 'number' || !Number.isFinite(v)) return '—';
  return `$${v.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
}

export function OverviewV5({
  status,
  ledger,
  orders,
  candles,
  v4Portfolio,
  v4Signal,
  scanner,
  chartPair,
  activePair,
  tf,
  range,
  nowMs,
  onSelectPair,
  onTfChange,
  onRangeChange
}: OverviewV5Props): ReactNode {
  const port = v4Portfolio.data;
  const totalEquity = port?.equityUsd ?? status.data?.equityUsd ?? null;
  const cashUsd = port?.cashUsd ?? totalEquity;
  const totalPnlUsd = port?.totalPnlUsd ?? null;
  const pnlPositive = typeof totalPnlUsd === 'number' && totalPnlUsd >= 0;

  const pairRows = (port?.pairs ?? []).filter((p) => (p.sizeUsd ?? 0) > 0.01);
  const allocDenom = typeof totalEquity === 'number' && totalEquity > 0 ? totalEquity : 1;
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

  const signalAction = v4Signal.data?.action ?? 'HOLD';
  const modeText = (status.data?.mode ?? 'PAPER').toUpperCase() === 'LIVE' ? 'Tiền thật (LIVE)' : 'Thử nghiệm (PAPER)';
  const trendLabel =
    signalAction === 'BUY' || signalAction === 'HOLD'
      ? 'Đang theo sóng tăng'
      : signalAction === 'SELL' || signalAction === 'EXIT'
        ? 'Đang thoát bảo vệ vốn'
        : 'Đang chờ điểm vào';

  return (
    <div className="flex flex-col gap-5 min-w-0">
      {/* 1. HERO PORTFOLIO CARD + ALLOCATION BAR */}
      <section className="card flex flex-col gap-4" aria-label="Tổng quan tài sản">
        <div className="flex items-end justify-between gap-6 flex-wrap">
          <div className="flex items-baseline gap-8 flex-wrap">
            <div>
              <div className="text-xs text-[var(--text-secondary)]">Tổng tài sản ước tính</div>
              <div className="text-3xl font-bold tracking-tight tabular-nums text-[var(--text-primary)] mt-0.5">
                {fmtUsd(totalEquity)}
              </div>
            </div>
            <div>
              <div className="text-xs text-[var(--text-secondary)]">Lãi / Lỗ đã chốt</div>
              <div
                className="text-lg font-bold tabular-nums mt-0.5"
                style={{ color: totalPnlUsd === null ? 'var(--text-secondary)' : pnlPositive ? '#10b981' : '#ef4444' }}
              >
                {totalPnlUsd === null ? '—' : `${pnlPositive ? '+' : ''}${fmtUsd(totalPnlUsd)}`}
              </div>
            </div>
            <div>
              <div className="text-xs text-[var(--text-secondary)]">Tiền mặt khả dụng</div>
              <div className="text-lg font-bold tabular-nums text-[var(--text-primary)] mt-0.5">
                {fmtUsd(cashUsd)}
              </div>
            </div>
          </div>
          <Pill tone={status.data?.halted ? 'bad' : 'ok'}>
            {status.data?.halted ? 'Đã dừng khẩn cấp' : 'Bảo vệ vốn đang bật'}
          </Pill>
        </div>

        {/* Visual Allocation Bar */}
        <div className="flex flex-col gap-2">
          <div className="v5-alloc-bar" role="img" aria-label="Phân bổ tài sản hiện tại">
            {pairRows.map((p, idx) => {
              const pct = Math.max(0, Math.min(100, ((p.sizeUsd ?? 0) / allocDenom) * 100));
              return (
                <div
                  key={p.pair}
                  style={{ width: `${pct}%`, background: SEGMENT_COLORS[idx % SEGMENT_COLORS.length] }}
                  title={`${p.pair}: ${pct.toFixed(1)}%`}
                />
              );
            })}
            <div style={{ width: `${cashPct}%`, background: '#475569' }} title={`Tiền mặt: ${cashPct.toFixed(1)}%`} />
          </div>
          <div className="flex items-center gap-4 flex-wrap text-xs text-[var(--text-secondary)]">
            {pairRows.map((p, idx) => {
              const pct = (((p.sizeUsd ?? 0) / allocDenom) * 100).toFixed(1);
              return (
                <span key={p.pair} className="inline-flex items-center gap-1.5 tabular-nums">
                  <span
                    style={{
                      width: 8,
                      height: 8,
                      borderRadius: 3,
                      background: SEGMENT_COLORS[idx % SEGMENT_COLORS.length],
                      display: 'inline-block'
                    }}
                  />
                  {p.pair.split('-')[0]} {pct}%
                </span>
              );
            })}
            <span className="inline-flex items-center gap-1.5 tabular-nums">
              <span style={{ width: 8, height: 8, borderRadius: 3, background: '#475569', display: 'inline-block' }} />
              Tiền mặt {cashPct.toFixed(1)}%
            </span>
          </div>
        </div>
      </section>

      {/* 2. WATCHLIST 4 PAIRS */}
      <section className="grid grid-cols-2 lg:grid-cols-4 gap-3.5" aria-label="Danh sách cặp coin">
        {watchlistPairs.map((pair) => {
          const scanItem = scannerPairs.find((s) => s.pair === pair);
          const portItem = (port?.pairs ?? []).find((p) => p.pair === pair);
          const isHolding = (portItem?.sizeUsd ?? 0) > 0.01;
          const isSelected = chartPair === pair;
          const sym = pair.split('-')[0];
          const price = scanItem?.priceUsd ?? portItem?.markPrice ?? null;

          return (
            <button
              key={pair}
              type="button"
              onClick={() => onSelectPair(pair)}
              className="card text-left flex flex-col gap-2.5 cursor-pointer transition-all"
              style={{
                padding: '15px 16px',
                borderColor: isSelected ? '#3b82f6' : undefined,
                background: isSelected ? 'linear-gradient(180deg, rgba(59,130,246,0.09), #10141e)' : undefined
              }}
            >
              <div className="flex items-center justify-between gap-2">
                <div>
                  <div className="font-bold text-sm text-[var(--text-primary)]">{sym}</div>
                  <div className="text-[11px] text-[var(--text-secondary)]">{PAIR_LABELS[pair] ?? pair}</div>
                </div>
                <Pill tone={isHolding ? 'ok' : 'default'}>{isHolding ? 'Đang giữ' : 'Đang chờ'}</Pill>
              </div>
              <div className="text-lg font-bold tabular-nums text-[var(--text-primary)]">{fmtUsd(price)}</div>
              <div className="flex items-center justify-between text-[11px] text-[var(--text-secondary)] pt-1.5 border-t border-white/5">
                <span>Khung {tf}</span>
                <span>{activePair === pair ? 'Cặp chính' : 'Theo dõi'}</span>
              </div>
            </button>
          );
        })}
      </section>

      {/* 3. MAIN 2-COLUMN: CHART + TRADES */}
      <div className="grid2-overview">
        <div className="col min-w-0">
          <section className="card flex flex-col gap-3 min-w-0" aria-label="Biểu đồ nến">
            <div className="flex items-center justify-between gap-2 flex-wrap min-w-0">
              <div className="flex items-center gap-2 flex-wrap min-w-0">
                <h2 className="lbl m-0 text-sm font-bold text-[var(--text-primary)]">
                  {chartPair.replace('-', ' / ')} · {tf}
                </h2>
                <Pill tone={activePair === chartPair ? 'ok' : 'default'}>
                  {activePair === chartPair ? 'Cặp đang chạy' : 'Xem trước'}
                </Pill>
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

            <div className="v5-chart-stats">
              <div className="v5-mini-stat">
                <div className="text-[11px] text-[var(--text-secondary)]">Tín hiệu hiện tại</div>
                <div className="text-xs font-bold text-[var(--text-primary)] mt-1">{trendLabel}</div>
              </div>
              <div className="v5-mini-stat">
                <div className="text-[11px] text-[var(--text-secondary)]">Vị thế đang mở</div>
                <div className="text-xs font-bold tabular-nums text-[var(--text-primary)] mt-1">
                  {pairRows.length} / {watchlistPairs.length} cặp
                </div>
              </div>
              <div className="v5-mini-stat">
                <div className="text-[11px] text-[var(--text-secondary)]">Chế độ chạy</div>
                <div className="text-xs font-bold text-[var(--text-primary)] mt-1">{modeText}</div>
              </div>
              <div className="v5-mini-stat">
                <div className="text-[11px] text-[var(--text-secondary)]">Phí mạng dự phòng</div>
                <div className="text-xs font-bold tabular-nums text-[var(--text-primary)] mt-1">
                  {typeof status.data?.solReserve === 'number'
                    ? `${status.data.solReserve.toFixed(4)} SOL`
                    : 'Giữ ≥ 0.01 SOL'}
                </div>
              </div>
            </div>
          </section>
        </div>

        <aside className="col min-w-0" aria-label="Sổ lệnh giao dịch">
          <TradesTable poll={ledger} orders={orders} range={range} onRangeChange={onRangeChange} nowMs={nowMs} />
        </aside>
      </div>
    </div>
  );
}
