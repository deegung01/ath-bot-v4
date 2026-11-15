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

import { useEffect, useState, type ReactNode } from 'react';

import { Header, type DashboardTab } from './Header';
import { describeFailure } from './api';
import { CANDLE_BARS } from './chart/tv';
import { DecisionCard } from './components/DecisionCard';
import { EventLogTicker } from './components/EventLogTicker';
import { StatusPanel } from './components/StatusPanel';
import { TradesTable } from './components/TradesTable';
import { TradingViewWrapper } from './components/TradingViewWrapper';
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
import type { AlertsPayload, CandlesPayload, DashboardStatus, HealthPayload, LedgerPayload, MarketPayload } from './types';
import { SwapDetailView } from './views/SwapDetailView';

/** Số dòng sổ lệnh xin mỗi lần đọc (brief §1: `/api/ledger?limit=50`). */
const LEDGER_LIMIT = 50;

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
  const [tf, setTf] = useState('1H');
  const [range, setRange] = useState('today');
  const [activeTab, setActiveTab] = useState<DashboardTab>('overview');
  const nowMs = useClockMs(1000);
  const visible = useVisibility();

  // Bắt sự kiện đổi hash (#swap, #status, #chart...) để tự chuyển tab tương ứng mà không mất link neo
  useEffect(() => {
    const handleHash = (): void => {
      const hash = window.location.hash;
      if (hash && hash !== '#') {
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
  const market = usePoll<MarketPayload>('/api/market', MARKET_POLL_MS, token);
  const ledger = usePoll<LedgerPayload>(`/api/ledger?range=${encodeURIComponent(range)}&limit=${LEDGER_LIMIT}`, LEDGER_POLL_MS, token);
  const candles = usePoll<CandlesPayload>(`/api/candles?tf=${encodeURIComponent(tf)}&bars=${CANDLE_BARS}`, CANDLES_POLL_MS, token);
  const alerts = usePoll<AlertsPayload>('/api/alerts', ALERTS_POLL_MS, token);

  const unauthorized = status.error !== null && status.error.status === 401 ? describeFailure(status.error) : null;

  /** Nút "Đọc lại" của cột trái: làm mới đúng những nguồn mà cột đó đang hiện. */
  const refreshStatus = (): void => {
    health.refresh();
    status.refresh();
    market.refresh();
  };
  /** Nút "Đọc lại" của thẻ quyết định: chỉ hai nguồn nuôi thẻ quyết định. */
  const refreshDecision = (): void => {
    status.refresh();
    market.refresh();
  };

  return (
    <div className="app">
      <Header
        draft={draft}
        onDraft={setDraft}
        onApply={(value) => {
          // Không log token, không lưu vào storage: chỉ chuyển từ ô nhập sang state của phiên.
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
          window.scrollTo({ top: 0, behavior: 'smooth' });
        }}
        network={selectedNetwork ?? status.data?.network ?? market.data?.swap?.network}
        onSelectNetwork={setSelectedNetwork}
        gasGwei={status.data?.gasGwei}
        priorityFeeMicroLamports={status.data?.priorityFeeMicroLamports ?? market.data?.swap?.priorityFeeMicroLamports}
        computeUnits={status.data?.computeUnits ?? market.data?.swap?.computeUnits}
        gasReserveUsd={status.data?.gasReserveUsd}
        solReserve={status.data?.solReserve}
        explorer={ledger.data?.explorer}
        tokenIn={market.data?.pool?.pair?.tokenIn}
        tokenOut={market.data?.pool?.pair?.tokenOut}
        walletAddress={status.data?.wallet?.address}
        nowMs={nowMs}
      />
      <main className="main">
        {/* TAB 1: TỔNG QUAN — Lưới 3 cột chuẩn 260px | 1fr | 340px theo mau_thiet_ke/tongquan.html */}
        {activeTab === 'overview' && (
          <div className="flex flex-col gap-xl">
            <div className="grid3">
              <aside className="col" aria-label="Cột trạng thái: MODE, GAS, RISK, EQUITY, TIER">
                <StatusPanel status={status} alerts={alerts} health={health} market={market} nowMs={nowMs} onRefresh={refreshStatus} />
              </aside>

              <div className="col" aria-label="Cột quyết định, KPI và biểu đồ nến">
                <DecisionCard
                  status={status}
                  market={market}
                  nowMs={nowMs}
                  onRefresh={refreshDecision}
                  onViewSwapDetail={() => {
                    setActiveTab('swap');
                    window.scrollTo({ top: 0, behavior: 'smooth' });
                  }}
                />

                <section className="card flex flex-col gap-md min-w-0" aria-label="Biểu đồ nến">
                  <div className="flex items-center gap-md flex-wrap min-w-0">
                    <h2 className="lbl m-0">Biểu đồ nến</h2>
                    <span className="grow" />
                    <a
                      href="#chart"
                      onClick={(e) => {
                        e.preventDefault();
                        setActiveTab('telemetry');
                        setTimeout(() => {
                          const el = document.getElementById('chart');
                          el?.scrollIntoView({ behavior: 'smooth' });
                        }, 50);
                      }}
                    >
                      chi tiết §3 (đối chiếu 2 nguồn) ↓
                    </a>
                  </div>
                  <TradingViewWrapper candles={candles} tf={tf} onTfChange={setTf} height={280} />
                </section>
              </div>

              <aside className="col" aria-label="Cột giao dịch: bảng lọc, tổng PnL, cảnh báo nguồn">
                <TradesTable poll={ledger} range={range} onRangeChange={setRange} nowMs={nowMs} />
              </aside>
            </div>

            {/* Nhật ký luồng sự kiện thời gian thực (Event Log Ticker) */}
            <EventLogTicker
              token={token}
              ledger={ledger}
              status={status}
              alerts={alerts}
              nowMs={nowMs}
            />
          </div>
        )}

        {/* TAB 2: CHI TIẾT SWAP — Lưới 2 cột 1.5fr : 1fr theo mau_thiet_ke/chi_tiet_swap.html */}
        {activeTab === 'swap' && (
          <SwapDetailView
            market={market}
            explorerBase={ledger.data?.explorer ?? null}
            network={selectedNetwork ?? status.data?.network ?? market.data?.swap?.network}
            nowMs={nowMs}
            onBack={() => {
              setActiveTab('overview');
              window.scrollTo({ top: 0, behavior: 'smooth' });
            }}
          />
        )}

        {/* TAB 3: KỸ THUẬT / TELEMETRY — Giữ nguyên 100% 11 khối neo id và dữ liệu chẩn đoán host */}
        {activeTab === 'telemetry' && (
          <>
            <div className="flex items-center justify-between gap-md flex-wrap mb-sm min-w-0">
              <h2 className="appendix-title m-0 p-0 border-0">
                Kỹ thuật / Telemetry — spec 10 mục · chỉ báo §166 + host · ghi chú nguồn
              </h2>
              <button
                type="button"
                className="btn btn2 btn-sm"
                onClick={() => {
                  setActiveTab('overview');
                  window.scrollTo({ top: 0, behavior: 'smooth' });
                }}
              >
                ← Quay lại Tổng quan
              </button>
            </div>
            <div className="dash">
              <StatusSection poll={status} nowMs={nowMs} />
              <LatencySection market={market} nowMs={nowMs} />
              <PoolSection market={market} explorerBase={ledger.data?.explorer ?? null} />
              <PricesSection market={market} />
              <VolumeSection market={market} />
              <LiquiditySection market={market} />
              <ChartSection candles={candles} tf={tf} onTfChange={setTf} />
              <SwapSection market={market} />
              <LedgerSection poll={ledger} range={range} onRangeChange={setRange} nowMs={nowMs} />
              <AlertsSection alerts={alerts} status={status} />
              <NotesSection status={status} market={market} ledger={ledger} />
            </div>
          </>
        )}

        <footer className="rules">
          luật cứng: dashboard chỉ nói chuyện với 127.0.0.1 · token không vào URL (đi qua header `Authorization`) · chỉ đọc, không ký, không
          phát · mọi con số kèm nguồn + thời điểm; giá trị thiếu hiện “—” kèm lý do.
        </footer>
      </main>
    </div>
  );
}
