/**
 * App — một trang duy nhất (KHÔNG router), theo MẪU MỚI của chủ dự án (`build/p9/mock_moi/tongquan.html`):
 *
 *  1. **header** = một `.card` (`Header.tsx`): hàng 1 = ATH Bot + Trading Terminal + pill /health ·
 *     Loopback · Uptime + ghi chú nhịp poll; hàng 2 = nhãn token + ô password + Áp dụng/Xoá + pill token.
 *  2. **`.grid3` = 260px | 1fr | 340px**:
 *       - cột TRÁI: `Trạng thái` + 5 thẻ nhỏ (MODE · GAS · RISK · EQUITY · TIER) — `StatusPanel`;
 *       - cột GIỮA: thẻ QUYẾT ĐỊNH (padding 24, chữ 56px mono) → `.kpis` 3×2 → khối **Biểu đồ nến**
 *         (TradingViewWrapper + đường dự phòng nội bộ, cao 280px);
 *       - cột PHẢI: thẻ Giao dịch (bộ lọc + ô rỗng nét đứt) → Tổng PnL → thẻ cảnh báo đỏ — `TradesTable`.
 *  3. **footer** `.s`: luật cứng (loopback · token không vào URL · chỉ đọc · số nào cũng có nguồn).
 *  4. **Chi tiết đầy đủ** giữ nguyên MỌI khối neo `id` (#status #latency #pool #prices #volume #liquidity
 *     #chart #swap #ledger #alerts #notes) — mỗi khối được bọc trong `.card`, bảng kiểu mẫu.
 *
 * Sở hữu duy nhất của file này: **token trong bộ nhớ**, tham số truy vấn (khung nến `tf`, khoảng sổ lệnh
 * `range`) và **các nhịp poll**: `/health` + `/api/status` + `/api/market` + `/api/ledger` 3 s ·
 * `/api/candles` 60 s hoặc ngay khi đổi `tf` · `/api/alerts` 15 s; tab ẩn ⇒ bộ đếm chung TẠM DỪNG (`poll.ts`).
 */

import { useEffect, useRef, useState, type ReactNode } from 'react';

import { Header, type DashboardTab } from './Header';
import { describeFailure, getApiBase } from './api';
import { CANDLE_BARS } from './chart/tv';
import { DecisionCard } from './components/DecisionCard';
import { EventLogTicker } from './components/EventLogTicker';
import { isSupportedPair, MarketScannerBar, type SupportedTradingPair } from './components/MarketScannerBar';
import { PortfolioHeroStrip } from './components/PortfolioHeroStrip';
import { QuantRegimePanel } from './components/QuantRegimePanel';
import { QuickPresetsCard } from './components/QuickPresetsCard';
import { StatusPanel } from './components/StatusPanel';
import { TelegramWidget } from './components/TelegramWidget';
import { TradesTable } from './components/TradesTable';
import { TradingViewWrapper } from './components/TradingViewWrapper';
import { Btn, Pill } from './components/ui';
import {
  ALERTS_POLL_MS,
  CANDLES_POLL_MS,
  HEALTH_POLL_MS,
  LEDGER_POLL_MS,
  MARKET_POLL_MS,
  STATUS_POLL_MS,
  usePoll,
  useVisibility
} from './poll';
import { ChartSection } from './sections/ChartSection';
import { LatencySection } from './sections/LatencySection';
import { LedgerSection } from './sections/LedgerSection';
import { LiquiditySection } from './sections/LiquiditySection';
import { AlertsSection, NotesSection } from './sections/NotesSection';
import { PoolSection } from './sections/PoolSection';
import { PricesSection } from './sections/PricesSection';
import { StatusSection } from './sections/StatusSection';
import { SwapSection } from './sections/SwapSection';
import { VolumeSection } from './sections/VolumeSection';
import type {
  AlertsPayload,
  CandlesPayload,
  ConfigSummaryPayload,
  DashboardStatus,
  ExecutionReadinessPayload,
  HealthPayload,
  LedgerPayload,
  LicenseStatusPayload,
  MarketPayload,
  MarketScannerPayload,
  OrdersPayload,
  V4PortfolioPayload,
  V4SignalPayload
} from './types';
import { ServiceCenterView } from './views/ServiceCenterView';
import { SwapDetailView } from './views/SwapDetailView';
import { OverviewV5 } from './views/OverviewV5';
import { V4SimulatorView } from './views/V4SimulatorView';

/** Số dòng sổ lệnh xin mỗi lần đọc (brief §1: `/api/ledger?limit=50`). */
const LEDGER_LIMIT = 50;
/** Nhịp poll chậm (30 s) cho metadata ít đổi để giảm tải CPU trên Intel N6000 / 4GB RAM. */
const SLOW_META_POLL_MS = 30_000;

/**
 * Đồng hồ HIỂN THỊ (1 s) — chỉ để tính "cách đây bao lâu" cho các mốc thời gian đã có.
 * Đây KHÔNG phải nhịp gọi API: mọi lời gọi mạng đi qua bộ đếm chung ở `poll.ts`.
 */
function useClockMs(periodMs = 1000): number {
  const [now, setNow] = useState<number>(() => Date.now());
  useEffect(() => {
    const t = window.setInterval(() => setNow(Date.now()), periodMs);
    return () => window.clearInterval(t);
  }, [periodMs]);
  return now;
}

export default function App(): ReactNode {
  // Token: CHỈ trong bộ nhớ của phiên này. `draft` là ô nhập, `token` là giá trị đã ÁP DỤNG.
  const [draft, setDraft] = useState('');
  const [token, setToken] = useState('');
  const [selectedNetwork, setSelectedNetwork] = useState<string | null>(null);
  const [chartPair, setChartPair] = useState<SupportedTradingPair>('CBBTC-USDT');
  const [tf, setTf] = useState('4H');
  const [range, setRange] = useState('today');
  const [activeTab, setActiveTab] = useState<DashboardTab>('overview');
  const [proMode, setProMode] = useState(false);
  const nowMs = useClockMs(10_000);
  const visible = useVisibility();
  const isOverview = activeTab === 'overview';
  const needsLiveMarket = isOverview || activeTab === 'telemetry';
  const chartPairSyncedRef = useRef(false);

  const clearUrlHashIfPresent = (): void => {
    if (window.location.hash && window.location.hash !== '') {
      window.history.replaceState(null, '', window.location.pathname + window.location.search);
    }
  };

  // Zero-Token Auto-Login: `#token=<TOKEN>` do Launcher mở → nạp vào bộ nhớ phiên,
  // dọn ngay khỏi URL/history (replaceState), KHÔNG chuyển tab telemetry cho hash này.
  useEffect(() => {
    const initialHash = window.location.hash;
    if (initialHash.startsWith('#token=')) {
      const value = decodeURIComponent(initialHash.slice('#token='.length));
      if (value !== '') {
        setToken(value);
        setDraft(value);
      }
      window.history.replaceState(null, '', window.location.pathname + window.location.search);
    }
  }, []);

  // Bắt sự kiện đổi hash (#swap, #status, #chart...) để tự chuyển tab tương ứng mà không mất link neo
  useEffect(() => {
    const handleHash = (): void => {
      const hash = window.location.hash;
      if (hash && hash !== '#' && !hash.startsWith('#token=')) {
        if (hash === '#swap' || hash === '#cost-model') {
          setActiveTab('swap');
        } else {
          setActiveTab('telemetry');
        }
      }
    };
    window.addEventListener('hashchange', handleHash);
    if (window.location.hash && window.location.hash !== '#') {
      handleHash();
    }
    return () => window.removeEventListener('hashchange', handleHash);
  }, []);

  const health = usePoll<HealthPayload>('/health', HEALTH_POLL_MS, token, { publicAccess: true });
  const status = usePoll<DashboardStatus>('/api/status', STATUS_POLL_MS, token);
  const market = usePoll<MarketPayload>(
    needsLiveMarket || activeTab === 'swap' ? '/api/market' : null,
    MARKET_POLL_MS,
    token
  );
  const ledger = usePoll<LedgerPayload>(
    needsLiveMarket || activeTab === 'swap'
      ? `/api/ledger?range=${encodeURIComponent(range)}&limit=${LEDGER_LIMIT}`
      : null,
    LEDGER_POLL_MS,
    token
  );
  const candles = usePoll<CandlesPayload>(
    needsLiveMarket
      ? `/api/candles?tf=${encodeURIComponent(tf)}&bars=${CANDLE_BARS}&pair=${encodeURIComponent(chartPair)}`
      : null,
    CANDLES_POLL_MS,
    token
  );
  const alerts = usePoll<AlertsPayload>(needsLiveMarket ? '/api/alerts' : null, ALERTS_POLL_MS, token);
  const v4Signal = usePoll<V4SignalPayload>(
    needsLiveMarket || activeTab === 'swap' ? `/api/v4/signal?pair=${encodeURIComponent(chartPair)}` : null,
    MARKET_POLL_MS,
    token
  );
  const v4Portfolio = usePoll<V4PortfolioPayload>(isOverview ? '/api/v4/portfolio' : null, STATUS_POLL_MS, token);
  const orders = usePoll<OrdersPayload>(isOverview ? `/api/orders?limit=${LEDGER_LIMIT}` : null, LEDGER_POLL_MS, token);
  const license = usePoll<LicenseStatusPayload>(
    isOverview || activeTab === 'service' ? '/api/license/status' : null,
    SLOW_META_POLL_MS,
    token
  );
  const scanner = usePoll<MarketScannerPayload>(isOverview ? '/api/market/scanner' : null, ALERTS_POLL_MS, token);
  const configSummary = usePoll<ConfigSummaryPayload>(
    isOverview || activeTab === 'swap' ? '/api/config/summary' : null,
    SLOW_META_POLL_MS,
    token
  );
  const readiness = usePoll<ExecutionReadinessPayload>(isOverview ? '/api/execution/readiness' : null, SLOW_META_POLL_MS, token);
  const activePair = configSummary.data?.tradingPair ?? scanner.data?.activePair ?? 'ETH-USDT';

  useEffect(() => {
    if (chartPairSyncedRef.current) return;
    const remotePair = configSummary.data?.tradingPair ?? scanner.data?.activePair;
    if (typeof remotePair === 'string' && isSupportedPair(remotePair)) {
      chartPairSyncedRef.current = true;
      setChartPair(remotePair);
    }
  }, [configSummary.data, scanner.data]);

  const unauthorized = status.error !== null && status.error.status === 401 ? describeFailure(status.error) : null;

  /** Nút "Đọc lại" của cột trái: làm mới đúng những nguồn mà cột đó đang hiện. */
  const refreshStatus = (): void => {
    health.refresh();
    status.refresh();
    market.refresh();
    v4Portfolio.refresh();
  };
  /** Nút "Đọc lại" của thẻ quyết định: làm mới status, market và v4Signal. */
  const refreshDecision = (): void => {
    status.refresh();
    market.refresh();
    v4Signal.refresh();
  };

  const modeLabel = (status.data?.mode ?? 'PAPER').toUpperCase();
  const isHalted = Boolean(status.data?.halted);
  const netLabel = selectedNetwork ?? status.data?.network ?? market.data?.swap?.network ?? 'Solana';
  const solReserveText =
    typeof status.data?.solReserve === 'number' ? `${status.data.solReserve.toFixed(4)} SOL` : 'Bảo vệ 0.01 SOL';

  return (
    <div className="v5-shell">
      <aside className="v5-sidebar" aria-label="Điều hướng chính">
        <div className="v5-brand">
          <div className="v5-brand-icon">A</div>
          <div>
            <div className="v5-brand-name">ATH Bot</div>
            <div className="v5-brand-sub">Solana Quant V4.2</div>
          </div>
        </div>

        <nav className="v5-nav" role="tablist" aria-label="Các màn hình chính">
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'overview'}
            className={`v5-nav-btn${activeTab === 'overview' ? ' active' : ''}`}
            onClick={() => {
              setActiveTab('overview');
              clearUrlHashIfPresent();
              window.scrollTo({ top: 0, behavior: 'smooth' });
            }}
          >
            <span>Tổng quan</span>
          </button>

          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'simulator'}
            className={`v5-nav-btn${activeTab === 'simulator' ? ' active' : ''}`}
            onClick={() => {
              setActiveTab('simulator');
              window.scrollTo({ top: 0, behavior: 'smooth' });
            }}
          >
            <span>Kiểm thử lịch sử</span>
          </button>

          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'service'}
            className={`v5-nav-btn${activeTab === 'service' ? ' active' : ''}`}
            onClick={() => {
              setActiveTab('service');
              window.scrollTo({ top: 0, behavior: 'smooth' });
            }}
          >
            <span>Cài đặt &amp; An toàn</span>
          </button>

          {proMode ? (
            <>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === 'swap'}
                className={`v5-nav-btn${activeTab === 'swap' ? ' active' : ''}`}
                onClick={() => {
                  setActiveTab('swap');
                  market.refresh();
                  window.scrollTo({ top: 0, behavior: 'smooth' });
                }}
              >
                <span>Chi tiết Swap</span>
              </button>
              <button
                type="button"
                role="tab"
                aria-selected={activeTab === 'telemetry'}
                className={`v5-nav-btn${activeTab === 'telemetry' ? ' active' : ''}`}
                onClick={() => {
                  setActiveTab('telemetry');
                  window.scrollTo({ top: 0, behavior: 'smooth' });
                }}
              >
                <span>Kỹ thuật (Telemetry)</span>
              </button>
            </>
          ) : null}
        </nav>

        <button
          type="button"
          className="v5-nav-btn"
          style={{ borderColor: 'rgba(255,255,255,0.08)', justifyContent: 'center' }}
          onClick={() => {
            const nextPro = !proMode;
            setProMode(nextPro);
            if (!nextPro && (activeTab === 'swap' || activeTab === 'telemetry')) {
              setActiveTab('overview');
            }
          }}
        >
          {proMode ? '← Giao diện Đơn giản' : 'Mở Nâng cao (Pro)'}
        </button>

        <div className="v5-side-meta">
          <div className="v5-status-row">
            <span className={`v5-dot${isHalted ? ' paused' : health.error ? ' bad' : ''}`} />
            <span>{isHalted ? 'Đã dừng khẩn cấp' : health.error ? 'Mất kết nối' : 'Đang chạy tự động'}</span>
          </div>
          <div className="v5-side-kv">
            <span>Chế độ</span>
            <strong style={{ color: modeLabel === 'LIVE' ? '#f59e0b' : '#10b981' }}>
              {modeLabel === 'LIVE' ? 'Tiền thật (LIVE)' : 'Thử nghiệm'}
            </strong>
          </div>
          <div className="v5-side-kv">
            <span>Mạng</span>
            <strong>{netLabel}</strong>
          </div>
          <div className="v5-side-kv">
            <span>Phí mạng</span>
            <strong>{solReserveText}</strong>
          </div>
        </div>
      </aside>

      <div className="v5-main">
        <div className="v5-container">
          <Header
            draft={draft}
            onDraft={setDraft}
            onApply={(value) => {
              setToken(value);
              setDraft(value);
            }}
            onClear={() => {
              setToken('');
              setDraft('');
            }}
            applied={token !== ''}
            token={token}
            onHalted={refreshStatus}
            unauthorized={unauthorized}
            health={health}
            visible={visible}
            activeTab={activeTab}
            onTabChange={(tab) => {
              setActiveTab(tab);
              if (tab === 'overview') {
                clearUrlHashIfPresent();
              }
              if (tab === 'swap') {
                market.refresh();
              }
              window.scrollTo({ top: 0, behavior: 'smooth' });
            }}
            network={selectedNetwork ?? status.data?.network ?? market.data?.swap?.network}
            onSelectNetwork={(net) => {
              setSelectedNetwork(net);
              status.refresh();
              market.refresh();
              v4Signal.refresh();
              v4Portfolio.refresh();
            }}
            gasGwei={status.data?.gasGwei}
            priorityFeeMicroLamports={status.data?.priorityFeeMicroLamports ?? market.data?.swap?.priorityFeeMicroLamports}
            computeUnits={status.data?.computeUnits ?? market.data?.swap?.computeUnits}
            gasReserveUsd={status.data?.gasReserveUsd}
            solReserve={status.data?.solReserve}
            explorer={ledger.data?.explorer}
            tokenIn={market.data?.pool?.pair?.tokenIn}
            tokenOut={market.data?.pool?.pair?.tokenOut}
            mode={status.data?.mode}
            strategyVersion={v4Signal.data?.strategyVersion ?? status.data?.strategyVersion ?? 'V4'}
            halted={status.data?.halted}
            licenseTier={license.data?.planTier}
            deploymentMode={license.data?.deploymentMode ?? (v4Signal.data?.cloudMode ? 'CLOUD' : 'LOCAL')}
            proMode={proMode}
            onProModeChange={(nextPro) => {
              setProMode(nextPro);
              if (!nextPro && (activeTab === 'swap' || activeTab === 'telemetry')) {
                setActiveTab('overview');
              }
            }}
          />
          <main className="main">
        {/* TAB 1: TỔNG QUAN — Lite-First (mặc định gọn 4 khối) | Pro Mode (đầy đủ quant & controls) */}
        {activeTab === 'overview' && token === '' && (
          <section className="card p-6 flex flex-col gap-3 max-w-2xl mx-auto my-6" aria-label="Hướng dẫn kết nối nhanh">
            <h2 className="text-base font-bold m-0 text-[var(--text-primary)]">
              Chào mừng đến với ATH Bot
            </h2>
            <p className="text-sm m-0 text-[var(--text-secondary)]">
              Để bảo vệ tài khoản của bạn, Dashboard chỉ hiển thị dữ liệu sau khi bạn dán mã kết nối từ ứng dụng <strong>ATH-Bot.exe</strong>:
            </p>
            <ol className="text-sm m-0 pl-5 flex flex-col gap-1.5 text-[var(--text-primary)]">
              <li>Mở cửa sổ <strong>ATH-Bot.exe</strong> trên máy tính và bấm nút <strong>&quot;Chép API Token&quot;</strong>.</li>
              <li>Dán mã vừa chép vào ô <strong>Kết nối API</strong> ở thanh trên cùng, rồi bấm <strong>Áp dụng</strong>.</li>
            </ol>
            <p className="text-xs m-0 text-[var(--text-muted)]">
              Mặc định bot chạy ở chế độ <strong>Thử nghiệm (PAPER)</strong> — hoàn toàn an toàn, không dùng tiền thật.
            </p>
          </section>
        )}

        {activeTab === 'overview' && token !== '' && !proMode && (
          <OverviewV5
            status={status}
            ledger={ledger}
            orders={orders}
            candles={candles}
            v4Portfolio={v4Portfolio}
            v4Signal={v4Signal}
            scanner={scanner}
            chartPair={chartPair}
            activePair={activePair}
            tf={tf}
            range={range}
            nowMs={nowMs}
            onSelectPair={(p) => {
              chartPairSyncedRef.current = true;
              setChartPair(p);
            }}
            onTfChange={setTf}
            onRangeChange={setRange}
          />
        )}

        {activeTab === 'overview' && token !== '' && proMode && (
          <>
            <PortfolioHeroStrip
              token={token}
              status={status}
              ledger={ledger}
              v4Portfolio={v4Portfolio}
              v4Signal={v4Signal}
              configSummary={configSummary.data}
              readiness={readiness.data}
              activePair={activePair}
              onReset={() => {
                status.refresh();
                ledger.refresh();
                v4Signal.refresh();
                v4Portfolio.refresh();
              }}
            />
            <MarketScannerBar
              token={token}
              scanner={scanner}
              v4Portfolio={v4Portfolio}
              selectedPair={chartPair}
              activePair={activePair}
              onSelectPair={(p) => {
                chartPairSyncedRef.current = true;
                setChartPair(p);
              }}
              onActivated={(pair) => {
                chartPairSyncedRef.current = true;
                setChartPair(pair);
                scanner.refresh();
                configSummary.refresh();
                status.refresh();
                v4Signal.refresh();
                v4Portfolio.refresh();
                candles.refresh();
              }}
            />
            <div className="grid2-overview">
              <div className="col" aria-label="Biểu đồ nến trung tâm">
                <section className="card flex flex-col gap-3 min-w-0" aria-label="Biểu đồ nến">
                  <div className="flex items-center justify-between gap-2 flex-wrap min-w-0">
                    <div className="flex items-center gap-2 flex-wrap min-w-0">
                      <h2 className="lbl m-0">
                        {chartPair.replace('-', ' / ')} · {tf}
                      </h2>
                      <Pill tone={activePair === chartPair ? 'ok' : 'default'}>
                        {activePair === chartPair ? 'Cặp đang chạy' : 'Xem trước'}
                      </Pill>
                    </div>
                    {proMode ? (
                      <Pill title="Chiến lược V4.2 · Trend-Rider 4H">V4.2 · Trend-Rider</Pill>
                    ) : null}
                  </div>
                  <TradingViewWrapper
                    compact
                    pair={chartPair}
                    candles={candles}
                    tf={tf}
                    onTfChange={setTf}
                    height={360}
                    v4Signal={v4Signal.data}
                  />
                </section>

                {proMode ? (
                  <>
                    <DecisionCard
                      status={status}
                      market={market}
                      v4Signal={v4Signal}
                      activePair={activePair}
                      nowMs={nowMs}
                      onRefresh={refreshDecision}
                      onViewSwapDetail={() => {
                        setActiveTab('swap');
                        window.scrollTo({ top: 0, behavior: 'smooth' });
                      }}
                    />

                    <QuantRegimePanel v4Signal={v4Signal} onRefresh={() => v4Signal.refresh()} />
                  </>
                ) : null}
              </div>

              <aside className="col" aria-label="Tài khoản và sổ lệnh giao dịch">
                {proMode ? (
                  <>
                    <QuickPresetsCard
                      token={token}
                      configSummary={configSummary.data}
                      onApplied={() => {
                        configSummary.refresh();
                        status.refresh();
                        v4Signal.refresh();
                      }}
                    />
                    <StatusPanel
                      status={status}
                      alerts={alerts}
                      health={health}
                      market={market}
                      v4Signal={v4Signal}
                      v4Portfolio={v4Portfolio}
                      nowMs={nowMs}
                      onRefresh={refreshStatus}
                    />
                  </>
                ) : null}
                <TradesTable poll={ledger} orders={orders} range={range} onRangeChange={setRange} nowMs={nowMs} />
              </aside>
            </div>
          </>
        )}

        {/* TAB 2: CHI TIẾT SWAP — Lưới 2 cột 1.5fr : 1fr */}
        {activeTab === 'swap' && (
          <SwapDetailView
            market={market}
            explorerBase={ledger.data?.explorer ?? null}
            network={selectedNetwork ?? status.data?.network ?? market.data?.swap?.network}
            v4Signal={v4Signal.data}
            configSummary={configSummary.data}
            nowMs={nowMs}
            onBack={() => {
              clearUrlHashIfPresent();
              setActiveTab('overview');
              window.scrollTo({ top: 0, behavior: 'smooth' });
            }}
          />
        )}

        {/* TAB 3: KỸ THUẬT / TELEMETRY — Giữ nguyên 100% 11 khối neo id và Event Log Ticker */}
        {activeTab === 'telemetry' && (
          <>
            <div className="flex items-center justify-between gap-md flex-wrap mb-sm min-w-0">
              <div className="flex items-center gap-3 flex-wrap">
                <h2 className="appendix-title m-0 p-0 border-0">
                  Chẩn đoán Hệ thống &amp; Telemetry (Chi tiết kỹ thuật)
                </h2>
                <TelegramWidget token={token} nowMs={nowMs} />
              </div>
              <Btn
                small
                onClick={() => {
                  clearUrlHashIfPresent();
                  setActiveTab('overview');
                  window.scrollTo({ top: 0, behavior: 'smooth' });
                }}
              >
                ← Quay lại Tổng quan
              </Btn>
            </div>
            <EventLogTicker
              token={token}
              ledger={ledger}
              status={status}
              alerts={alerts}
              nowMs={nowMs}
            />
            <div className="dash">
              <StatusSection poll={status} nowMs={nowMs} />
              <LatencySection market={market} status={status} nowMs={nowMs} />
              <PoolSection market={market} explorerBase={ledger.data?.explorer ?? null} />
              <PricesSection market={market} />
              <VolumeSection market={market} />
              <LiquiditySection market={market} />
              <ChartSection candles={candles} tf={tf} onTfChange={setTf} pair={chartPair} v4Signal={v4Signal} />
              <SwapSection market={market} />
              <LedgerSection poll={ledger} range={range} onRangeChange={setRange} nowMs={nowMs} />
              <AlertsSection alerts={alerts} status={status} />
              <NotesSection status={status} market={market} ledger={ledger} />
            </div>
          </>
        )}

        {/* TAB 4: MÔ PHỎNG V4 (BACKTEST, PURGED WFO & WHAT-IF SIMULATOR) */}
        {activeTab === 'simulator' && (
          <V4SimulatorView
            token={token}
            onBack={() => {
              clearUrlHashIfPresent();
              setActiveTab('overview');
              window.scrollTo({ top: 0, behavior: 'smooth' });
            }}
          />
        )}

        {/* TAB 5: DỊCH VỤ & BẢN QUYỀN THƯƠNG MẠI (CLOUD + LOCAL) */}
        {activeTab === 'service' && (
          <ServiceCenterView
            token={token}
            license={license}
            onRefreshAll={() => {
              health.refresh();
              status.refresh();
              market.refresh();
              license.refresh();
              configSummary.refresh();
              scanner.refresh();
              v4Signal.refresh();
              v4Portfolio.refresh();
            }}
            onBack={() => {
              clearUrlHashIfPresent();
              setActiveTab('overview');
              window.scrollTo({ top: 0, behavior: 'smooth' });
            }}
          />
        )}

        <footer className="rules">
          {proMode
            ? `Nguyên tắc an toàn: Kết nối ${getApiBase() === '' ? 'loopback 127.0.0.1' : getApiBase()} · Token chỉ lưu trong bộ nhớ phiên (Authorization header) · Mọi số liệu kèm nguồn và mốc thời gian thực.`
            : 'ATH Bot chạy cục bộ trên máy của bạn · Dữ liệu lưu trực tiếp trên máy, không gửi ra ngoài.'}
        </footer>
          </main>
        </div>
      </div>
    </div>
  );
}
