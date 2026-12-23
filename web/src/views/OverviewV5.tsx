import { useState, type ReactNode } from 'react';

import { describeFailurePlain } from '../api';
import { isSupportedPair, type SupportedTradingPair } from '../components/MarketScannerBar';
import { Btn } from '../components/ui';
import { modeLabel as formatModeLabel } from '../mode';
import { PAIR_CATALOG, pairsForNetwork } from '../pairMeta';
import { rotationExplanation, rotationModelFrom, rotationSummaryLine } from '../rotation';
import { TradingViewWrapper } from '../components/TradingViewWrapper';
import type { ApiFailure, Poll } from '../poll';
import type {
  CandlesPayload,
  ConfigSummaryPayload,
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
  readonly configSummary?: Poll<ConfigSummaryPayload>;
  readonly chartPair: SupportedTradingPair;
  readonly activePair: string;
  readonly strategyVersion?: string | null;
  readonly tf: string;
  readonly nowMs: number;
  /** Gọi lại các nguồn dữ liệu của Tổng quan (nút "Thử lại" khi API lỗi). */
  readonly onRefresh: () => void;
  readonly onSelectPair: (pair: SupportedTradingPair) => void;
  readonly onTfChange: (tf: string) => void;
  readonly onSetTradingPair?: (pair: SupportedTradingPair) => Promise<void>;
}

const PAIR_META: Record<string, { name: string; color: string }> = Object.fromEntries(
  PAIR_CATALOG.map((m) => [m.pair, { name: m.name, color: m.color }])
);

function fmtUsd(v: number | null | undefined, digits = 2): string {
  if (typeof v !== 'number' || !Number.isFinite(v)) return '—';
  const abs = Math.abs(v).toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits });
  return `${v < 0 ? '-' : ''}$${abs}`;
}

function fmtPrice(v: number | null | undefined): string {
  if (typeof v !== 'number' || !Number.isFinite(v)) return '—';
  const digits = v >= 1000 ? 0 : v >= 10 ? 2 : 4;
  return fmtUsd(v, digits);
}

function fmtPct(v: number | null | undefined): string {
  if (typeof v !== 'number' || !Number.isFinite(v)) return '—';
  if (Math.abs(v) < 0.005) return '0.00%';
  return `${v >= 0 ? '+' : ''}${v.toFixed(2)}%`;
}

/** Giá khớp trong sổ lệnh là chuỗi số thập phân — chuẩn hoá về USD có dấu phẩy, tránh lặp dấu $. */
function fmtFillPrice(raw: string | null | undefined): string {
  if (raw === null || raw === undefined) return 'Đã khớp';
  const cleaned = raw.trim().replace(/^\$/, '');
  if (cleaned === '') return 'Đã khớp';
  const n = Number(cleaned);
  if (!Number.isFinite(n)) return `$${cleaned}`;
  return fmtUsd(n, n >= 1 ? 2 : 4);
}

function friendlyApiError(f: ApiFailure): string {
  if (f.status === 401) return 'phiên kết nối đã hết hạn — hãy kết nối lại';
  return describeFailurePlain(f);
}

export function OverviewV5({
  status,
  ledger,
  orders,
  candles,
  v4Portfolio,
  v4Signal,
  scanner,
  configSummary,
  chartPair,
  activePair,
  strategyVersion = null,
  tf,
  onRefresh,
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
      setPairMsg({
        ok: true,
        text: `Đã đặt ${pair.replace('-', ' / ')} làm cặp xem chính — bot vẫn xoay vòng rổ đa mã`
      });
    } catch (e) {
      setPairMsg({ ok: false, text: `Không đổi được cặp chính: ${e instanceof Error ? e.message : String(e)}` });
    } finally {
      setPairBusy(null);
    }
  };

  const port = v4Portfolio.data;
  const totalEquity = port?.equityUsd ?? status.data?.equityUsd ?? null;
  const cashUsd = port?.cashUsd ?? totalEquity;
  const deployedUsd = port?.deployedUsd ?? null;
  const totalPnlUsd = port?.totalPnlUsd ?? null;
  const totalPnlPct = port?.totalPnlPct ?? null;
  const drawdownPct = port?.drawdownPct ?? null;
  const pnlPos = typeof totalPnlUsd === 'number' && totalPnlUsd > 0;
  const pnlFlat = typeof totalPnlUsd === 'number' && Math.abs(totalPnlUsd) < 0.005;

  const activePositions = (port?.pairs ?? []).filter((p) => (p.sizeUsd ?? 0) > 0.01);
  const denom = typeof totalEquity === 'number' && totalEquity > 0 ? totalEquity : 1;
  const cashPct =
    typeof cashUsd === 'number' && totalEquity && totalEquity > 0
      ? Math.max(0, Math.min(100, (cashUsd / totalEquity) * 100))
      : 100;

  const scannerPairs = scanner.data?.pairs ?? [];
  const network = String(port?.network ?? status.data?.network ?? '').toLowerCase();
  // Mô hình thực tế: bot xoay vòng rổ đa mã; "cặp chính" chỉ là cặp mặc định hiển thị.
  const rotationModel = rotationModelFrom(port, network);
  const rotationSummary = rotationSummaryLine(rotationModel);
  const rotationHint = rotationExplanation(rotationModel);
  const executablePairs = new Set(rotationModel.execPairs.map((p) => p.toUpperCase()));
  const fallbackPairs: readonly SupportedTradingPair[] = pairsForNetwork(network)
    .map((m) => m.pair)
    .filter((p): p is SupportedTradingPair => isSupportedPair(p));
  const scannerWatchlist = scannerPairs
    .map((p) => p.pair)
    .filter((p): p is SupportedTradingPair => isSupportedPair(p));
  const rotationWatchlist = rotationModel.execPairs
    .map((p) => p.toUpperCase())
    .filter((p): p is SupportedTradingPair => isSupportedPair(p));
  const activePairSupported: SupportedTradingPair | null = isSupportedPair(activePair) ? activePair : null;
  const mergedWatchlist = [...new Set<SupportedTradingPair>([...rotationWatchlist, ...scannerWatchlist])];
  const watchlistBase: SupportedTradingPair[] =
    mergedWatchlist.length > 0 ? mergedWatchlist : [...fallbackPairs];
  const watchlistPairs: SupportedTradingPair[] =
    activePairSupported !== null && !watchlistBase.includes(activePairSupported)
      ? [activePairSupported, ...watchlistBase]
      : watchlistBase;
  /** Chưa có cả /api/status lẫn /api/v4/portfolio ⇒ không dựng số liệu 0 giả hay cặp fallback. */
  const noData = port === null && status.data === null;

  const selectedPort = (port?.pairs ?? []).find((p) => p.pair === chartPair);
  const recentTrades = (ledger.data?.rows ?? []).slice(0, 8);
  const ledgerFailed = ledger.error !== null;
  const ledgerUnavailable = ledgerFailed && ledger.data === null;
  const positionsUnavailable = v4Portfolio.error !== null && v4Portfolio.data === null;
  const signalFailed = v4Signal.error !== null;
  const signalAction = v4Signal.data?.action ?? 'HOLD';
  const modeTitle = formatModeLabel(port?.mode ?? status.data?.mode);
  const modeLabel = modeTitle ?? '—';
  const signalLabel =
    signalFailed
      ? v4Signal.data === null
        ? 'Không đọc được tín hiệu'
        : 'Không đọc được tín hiệu mới (số cũ)'
      : signalAction === 'BUY'
        ? 'Vào lệnh mua'
        : signalAction === 'EXIT'
          ? 'Thoát bảo vệ'
          : 'Đang theo dõi';
  const signalTone = signalFailed
    ? ' is-down'
    : signalAction === 'BUY'
      ? ' is-up'
      : signalAction === 'EXIT'
        ? ' is-down'
        : '';

  // Lỗi API KHÔNG bị nuốt: gom MỌI nguồn của Overview + mốc cập nhật cuối + nút Thử lại.
  const failingPolls = [
    { label: 'trạng thái bot', poll: status },
    { label: 'danh mục V4', poll: v4Portfolio },
    { label: 'bảng giá thị trường', poll: scanner },
    { label: 'lịch sử giao dịch', poll: ledger },
    { label: 'dữ liệu biểu đồ', poll: candles },
    { label: 'tín hiệu V4', poll: v4Signal },
    { label: 'sổ lệnh', poll: orders },
    ...(configSummary === undefined ? [] : [{ label: 'cấu hình bot', poll: configSummary }])
  ].filter((item) => item.poll.error !== null);
  const failingLabels = failingPolls.map((item) => item.label);
  const isStale = failingPolls.length > 0 && !noData;
  const firstFailure = failingPolls[0]?.poll.error ?? null;
  const lastUpdatedMs = Math.max(
    status.atMs ?? 0,
    v4Portfolio.atMs ?? 0,
    scanner.atMs ?? 0,
    ledger.atMs ?? 0,
    candles.atMs ?? 0,
    v4Signal.atMs ?? 0,
    orders.atMs ?? 0,
    configSummary?.atMs ?? 0
  );
  const lastUpdatedText = lastUpdatedMs > 0 ? new Date(lastUpdatedMs).toLocaleTimeString('vi-VN') : null;

  return (
    <div className="ov-page">
      {failingPolls.length > 0 ? (
        <section className="card ov-error" role="alert" aria-label="Lỗi tải dữ liệu">
          <div className="ov-error-body">
            <strong className="ov-error-title">Không tải được dữ liệu mới từ máy chủ</strong>
            <p className="ov-error-text">
              Nguồn lỗi: {failingLabels.join(', ')}.
              {firstFailure !== null ? ` Chi tiết: ${friendlyApiError(firstFailure)}.` : ''}{' '}
              {lastUpdatedText !== null && !noData
                ? `Số đang hiển thị là lần cập nhật cuối lúc ${lastUpdatedText}.`
                : 'Chưa có dữ liệu mới — hãy kiểm tra kết nối rồi bấm Thử lại.'}
            </p>
          </div>
          <Btn small kind="normal" onClick={onRefresh} title="Tải lại dữ liệu Tổng quan">
            Thử lại
          </Btn>
        </section>
      ) : null}

      {noData ? (
        <section className="card ov-empty" aria-label="Chưa có dữ liệu">
          <h2 className="ov-title">Chưa có dữ liệu để hiển thị</h2>
          <p className="ov-desc">
            Chưa kết nối được máy chủ hoặc mã kết nối không còn hiệu lực. Hãy kiểm tra mã kết nối ở trên rồi bấm
            “Thử lại”.
          </p>
        </section>
      ) : (
      <>
      {/* 1. Tổng tài sản — một khối phẳng, đường kẻ mảnh thay vì 4 hộp */}
      <section className="card ov-assets" aria-label="Tổng tài sản">
        <div className="ov-assets-grid">
          <div className="ov-asset-main">
            <div className="ov-label">
              Tổng tài sản
              {isStale ? (
                <span
                  className="ov-stale-tag"
                  title="Dữ liệu mới nhất không tải được — các số bên dưới là lần cập nhật gần nhất"
                >
                  Số cũ{lastUpdatedText !== null ? ` · ${lastUpdatedText}` : ''}
                </span>
              ) : null}
            </div>
            <div className="ov-equity tabular-nums">{fmtUsd(totalEquity)}</div>
          </div>

          <div className="ov-asset-cell">
            <div className="ov-label">Lãi / Lỗ ròng</div>
            <div
              className={`ov-value tabular-nums${
                totalPnlUsd === null || pnlFlat ? '' : pnlPos ? ' is-up' : ' is-down'
              }`}
            >
              {totalPnlUsd === null ? '—' : `${pnlPos && !pnlFlat ? '+' : ''}${fmtUsd(totalPnlUsd)}`}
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
              className={`ov-value tabular-nums${(drawdownPct ?? 0) > 8 ? ' is-warn' : ''}`}
            >
              {drawdownPct === null ? '—' : `${drawdownPct.toFixed(2)}%`}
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

      {/* 2. Rổ xoay vòng đa mã — danh sách cặp để xem biểu đồ, nút đặt "cặp chính (hiển thị)" */}
      <section className="card ov-pairs" aria-label="Rổ xoay vòng đa mã và cặp hiển thị">
        <div className="ov-pairs-head">
          <div className="min-w-0">
            <h2 className="ov-title">Rổ xoay vòng đa mã</h2>
            <p className="ov-desc ov-rotation-line">
              <strong>{rotationSummary}</strong>
            </p>
            <p className="ov-desc">{rotationHint}</p>
            <p className="ov-desc ov-pair-scroll-hint">Danh sách cặp có thể cuộn để xem đủ; hàng “Chỉ theo dõi” không thuộc rổ thực thi hiện tại.</p>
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
            const isExecutable =
              !rotationModel.execKnown || rotationModel.universe.length === 0
                ? true
                : executablePairs.has(pair.toUpperCase());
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
                      {!isExecutable ? (
                        <span
                          className="ov-watch-only"
                          title="Mã này chỉ hiển thị để theo dõi trên màn Tổng quan — rổ xoay vòng hiện tại không giao dịch mã này"
                        >
                          Chỉ theo dõi
                        </span>
                      ) : null}
                    </div>
                    <div className="ov-pair-name">{PAIR_META[pair]?.name ?? pair}</div>
                  </div>
                </div>

                <div
                  className={`ov-pair-price tabular-nums${price === null && scanner.data === null ? ' is-muted' : ''}`}
                  title={
                    price === null && scanner.data !== null
                      ? 'Chưa có giá 24h cho cặp này — nguồn dữ liệu chưa trả về, hãy bấm Thử lại sau ít phút'
                      : undefined
                  }
                >
                  {price === null && scanner.data === null ? 'Đang tải…' : fmtPrice(price)}
                </div>

                <div className={`ov-pair-change tabular-nums${changeTone}`}>
                  {change24h === null ? '—' : `${change24h >= 0 ? '+' : ''}${change24h.toFixed(2)}%`}
                  <span className="ov-pair-change-label">24h</span>
                </div>

                <div className="ov-pair-action" onClick={(e) => e.stopPropagation()}>
                  {isActiveTrade ? (
                    <span
                      className="ov-pair-active"
                      title="Cặp đang hiển thị chính — bot vẫn xoay vòng cả rổ"
                    >
                      Đang xem chính
                    </span>
                  ) : (
                    <button
                      type="button"
                      className="ov-pair-btn"
                      disabled={pairBusy !== null || onSetTradingPair === undefined}
                      onClick={(e) => {
                        e.stopPropagation();
                        void handleSetPair(pair);
                      }}
                      aria-label={`Xem chính ${pair}`}
                      title={`Đặt ${pair} làm cặp xem chính — bot vẫn xoay vòng rổ đa mã`}
                    >
                      {pairBusy === pair ? 'Đang đặt…' : 'Xem chính'}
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
                {`${isStale ? 'Biểu đồ nến · dữ liệu lần cập nhật gần nhất (đang mất kết nối)' : 'Biểu đồ nến thời gian thực'}${strategyVersion !== null && strategyVersion !== '' ? ` · Chiến lược ${strategyVersion}` : ''}`}
              </p>
              <p className="ov-note">
                Giá trong danh sách là giá thị trường 24h; biểu đồ dùng giá đóng cửa khung {tf} nên có thể chênh lệch đôi chút.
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
              <div className="ov-stat-label">Chốt lời đuổi</div>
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
            positionsUnavailable ? (
              <div className="ov-empty is-error" role="alert">
                Không tải được danh mục V4 — chưa thể xác nhận vị thế đang mở. Hãy bấm “Thử lại” ở đầu trang.
              </div>
            ) : activePositions.length === 0 ? (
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
          ) : ledgerUnavailable ? (
            <div className="ov-empty is-error" role="alert">
              Không tải được lịch sử giao dịch — chưa thể xác nhận có giao dịch hay không. Hãy bấm “Thử lại” ở đầu
              trang.
            </div>
          ) : recentTrades.length === 0 ? (
            <>
              {ledgerFailed ? (
                <div className="ov-empty is-error" role="alert">
                  Không tải được lịch sử mới — đang hiển thị bản cũ (chưa có giao dịch trong lần đọc trước).
                </div>
              ) : (
                <div className="ov-empty">Chưa có giao dịch nào trong khoảng thời gian này.</div>
              )}
            </>
          ) : (
            <div className="ov-list">
              {ledgerFailed ? (
                <div className="ov-empty is-error" role="status">
                  Nguồn lịch sử đang lỗi — danh sách dưới đây là bản đọc cũ.
                </div>
              ) : null}
              {recentTrades.map((t, idx) => {
                const pnl = t.realizedPnlUsd ?? null;
                const pos = typeof pnl === 'number' && pnl >= 0;
                const rawSide = (
                  (t as unknown as { side?: string; action?: string }).side ??
                  (t as unknown as { action?: string }).action ??
                  ''
                )
                  .trim()
                  .toUpperCase();
                const isBuy = rawSide === 'BUY';
                const sideLabel =
                  rawSide === 'BUY'
                    ? 'MUA'
                    : rawSide === 'SELL' || rawSide === 'EXIT'
                      ? 'BÁN'
                      : rawSide === ''
                        ? '—'
                        : rawSide;
                const ts = t.atMs ?? null;
                return (
                  <div key={idx} className="ov-list-row">
                    <div className="ov-list-main">
                      <div className="ov-list-title">
                        <span className={`ov-tag${isBuy ? ' is-buy' : ' is-sell'}`}>{sideLabel}</span>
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
                      <div className="ov-list-sub">{fmtFillPrice(t.fillPrice)}</div>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </section>
      </div>
      </>
      )}
    </div>
  );
}
