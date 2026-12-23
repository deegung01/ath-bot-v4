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
 * Sở hữu duy nhất của file này: **auth trong bộ nhớ** (`window.__ATH_AUTH_TOKEN__` do launcher
 * WebView2 inject RAM, legacy `#token=`, hoặc phiên cookie HttpOnly từ `?auth_code=...` →
 * `POST /api/auth/exchange`; KHÔNG localStorage, KHÔNG token trong URL, KHÔNG log), tham số truy vấn
 * (khung nến `tf`, khoảng sổ lệnh `range`) và **các nhịp poll**: `/health` + `/api/status` +
 * `/api/market` + `/api/ledger` 3 s · `/api/candles` 60 s hoặc ngay khi đổi `tf` · `/api/alerts` 15 s;
 * tab ẩn ⇒ bộ đếm chung TẠM DỪNG (`poll.ts`).
 */

import { useEffect, useRef, useState, type ReactNode } from 'react';

import { Header, TokenConnectForm, type DashboardTab } from './Header';
import {
  describeFailure,
  exchangeAuthCode,
  getApiBase,
  isAbort,
  readInjectedAuthToken,
  toFailure,
  updateRuntimeConfig
} from './api';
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
import { isLiveMode, modeLabel as formatModeLabel } from './mode';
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
  // Nguồn: (1) `window.__ATH_AUTH_TOKEN__` launcher WebView2 inject RAM, (2) legacy `#token=`
  // (đọc rồi xoá khỏi URL), (3) ô nhập thủ công. Không ghi localStorage, không để token lại URL.
  const [draft, setDraft] = useState<string>(() => readInjectedAuthToken());
  const [token, setToken] = useState<string>(() => readInjectedAuthToken());
  // Phiên cookie HttpOnly (mở bằng trình duyệt ngoài qua `?auth_code=...` → POST /api/auth/exchange).
  const [cookieSession, setCookieSession] = useState(false);
  const [authNotice, setAuthNotice] = useState<string | null>(null);
  const authBootstrappedRef = useRef(false);
  const [selectedNetwork, setSelectedNetwork] = useState<string | null>(null);
  const [chartPair, setChartPair] = useState<SupportedTradingPair | null>(null);
  const [tf, setTf] = useState('4H');
  const [range, setRange] = useState('today');
  const [activeTab, setActiveTab] = useState<DashboardTab>('overview');
  const [proMode, setProMode] = useState(false);
  const nowMs = useClockMs(10_000);
  const visible = useVisibility();
  const isOverview = activeTab === 'overview';
  const needsLiveMarket = isOverview || activeTab === 'telemetry';

  const authenticated = token !== '' || cookieSession;
  const pollAuth = { sessionAuth: cookieSession };

  const clearUrlHashIfPresent = (): void => {
    if (window.location.hash && window.location.hash !== '') {
      window.history.replaceState(null, '', window.location.pathname + window.location.search);
    }
  };

  // Bootstrap đăng nhập 1 lần khi tải trang (ref chặn StrictMode double-invoke đổi mã 2 lần):
  //  1. `window.__ATH_AUTH_TOKEN__` (launcher WebView2 inject RAM) — ưu tiên;
  //  2. `#token=<TOKEN>` legacy → nạp RAM rồi xoá khỏi URL/history;
  //  3. `?auth_code=<one-time>` → POST /api/auth/exchange (cookie HttpOnly) rồi xoá query khỏi URL.
  // Tuyệt đối không log token/code, không ghi localStorage.
  useEffect(() => {
    if (authBootstrappedRef.current) return;
    authBootstrappedRef.current = true;

    const injected = readInjectedAuthToken();
    if (injected !== '') {
      setToken(injected);
      setDraft(injected);
    }

    const initialHash = window.location.hash;
    if (initialHash.startsWith('#token=')) {
      const value = decodeURIComponent(initialHash.slice('#token='.length));
      if (value !== '' && injected === '') {
        setToken(value);
        setDraft(value);
      }
      window.history.replaceState(null, '', window.location.pathname + window.location.search);
    }

    const params = new URLSearchParams(window.location.search);
    const authCode = params.get('auth_code');
    if (authCode === null) return;
    // Xoá mã một lần khỏi URL/history NGAY trước khi gọi mạng.
    params.delete('auth_code');
    const cleanQuery = params.toString();
    const cleanHash = window.location.hash.startsWith('#token=') ? '' : window.location.hash;
    const cleanUrl = `${window.location.pathname}${cleanQuery === '' ? '' : `?${cleanQuery}`}${cleanHash}`;
    window.history.replaceState(null, '', cleanUrl);
    exchangeAuthCode(authCode, new AbortController().signal)
      .then(() => {
        setCookieSession(true);
        setAuthNotice(null);
      })
      .catch((e: unknown) => {
        if (isAbort(e)) return;
        const failure = toFailure(e);
        setAuthNotice(
          failure.status === 401
            ? 'Mã kết nối một lần không hợp lệ hoặc đã hết hạn — hãy mở lại Dashboard từ ATH-Bot.exe.'
            : `Không kết nối được bằng mã kết nối một lần: ${describeFailure(failure)}`
        );
      });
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

  const health = usePoll<HealthPayload>('/health', HEALTH_POLL_MS, token, {
    publicAccess: true,
    sessionAuth: cookieSession
  });
  const status = usePoll<DashboardStatus>('/api/status', STATUS_POLL_MS, token, pollAuth);
  const market = usePoll<MarketPayload>(
    needsLiveMarket || activeTab === 'swap' ? '/api/market' : null,
    MARKET_POLL_MS,
    token,
    pollAuth
  );
  const ledger = usePoll<LedgerPayload>(
    needsLiveMarket || activeTab === 'swap'
      ? `/api/ledger?range=${encodeURIComponent(range)}&limit=${LEDGER_LIMIT}`
      : null,
    LEDGER_POLL_MS,
    token,
    pollAuth
  );
  // Đọc danh sách cặp/cấu hình trước để chọn đúng cặp mặc định theo runtime (không đoán cứng CBBTC-USDT).
  const scanner = usePoll<MarketScannerPayload>(
    isOverview ? '/api/market/scanner' : null,
    ALERTS_POLL_MS,
    token,
    pollAuth
  );
  const configSummary = usePoll<ConfigSummaryPayload>(
    isOverview || activeTab === 'swap' ? '/api/config/summary' : null,
    SLOW_META_POLL_MS,
    token,
    pollAuth
  );
  const activePair = configSummary.data?.tradingPair ?? scanner.data?.activePair ?? 'ETH-USDT';
  const pairReady = chartPair !== null || configSummary.data !== null || scanner.data !== null;
  const effectivePair: SupportedTradingPair = chartPair ?? (isSupportedPair(activePair) ? activePair : 'ETH-USDT');

  const candles = usePoll<CandlesPayload>(
    needsLiveMarket && pairReady
      ? `/api/candles?tf=${encodeURIComponent(tf)}&bars=${CANDLE_BARS}&pair=${encodeURIComponent(effectivePair)}`
      : null,
    CANDLES_POLL_MS,
    token,
    pollAuth
  );
  const alerts = usePoll<AlertsPayload>(needsLiveMarket ? '/api/alerts' : null, ALERTS_POLL_MS, token, pollAuth);
  const v4Signal = usePoll<V4SignalPayload>(
    (needsLiveMarket || activeTab === 'swap') && pairReady
      ? `/api/v4/signal?pair=${encodeURIComponent(effectivePair)}`
      : null,
    MARKET_POLL_MS,
    token,
    pollAuth
  );
  const v4Portfolio = usePoll<V4PortfolioPayload>(
    isOverview || activeTab === 'service' || activeTab === 'simulator' ? '/api/v4/portfolio' : null,
    STATUS_POLL_MS,
    token,
    pollAuth
  );
  const orders = usePoll<OrdersPayload>(
    isOverview ? `/api/orders?limit=${LEDGER_LIMIT}` : null,
    LEDGER_POLL_MS,
    token,
    pollAuth
  );
  const license = usePoll<LicenseStatusPayload>(
    isOverview || activeTab === 'service' ? '/api/license/status' : null,
    SLOW_META_POLL_MS,
    token,
    pollAuth
  );
  const readiness = usePoll<ExecutionReadinessPayload>(
    isOverview ? '/api/execution/readiness' : null,
    SLOW_META_POLL_MS,
    token,
    pollAuth
  );

  // Lỗi 401 hiển thị bằng câu dễ hiểu, KHÔNG lộ tên biến môi trường/token trên UI.
  const unauthorized =
    status.error !== null && status.error.status === 401
      ? 'Mã kết nối không đúng hoặc đã hết hạn — hãy bấm “Chép mã kết nối” trong ATH-Bot.exe rồi dán lại.'
      : null;

  // Chưa kết nối ⇒ luôn chỉ hiện màn mở đầu, không giữ tab cũ trong nội dung.
  useEffect(() => {
    if (!authenticated && activeTab !== 'overview') {
      setActiveTab('overview');
    }
  }, [authenticated, activeTab]);

  // Cookie phiên hết hạn/thu hồi ⇒ về màn kết nối thay vì poll 401 liên tục.
  useEffect(() => {
    if (cookieSession && status.error !== null && status.error.status === 401) {
      setCookieSession(false);
    }
  }, [cookieSession, status.error]);

  const applyToken = (value: string): void => {
    const trimmed = value.trim();
    if (trimmed === '') return;
    setToken(trimmed);
    setDraft(trimmed);
    setCookieSession(false);
    setAuthNotice(null);
  };
  const clearToken = (): void => {
    setToken('');
    setDraft('');
    setCookieSession(false);
  };
  const refreshOverview = (): void => {
    status.refresh();
    v4Portfolio.refresh();
    scanner.refresh();
    ledger.refresh();
    orders.refresh();
    candles.refresh();
    v4Signal.refresh();
    configSummary.refresh();
  };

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
  /** Đổi cặp bot đang giao dịch trực tiếp từ Tổng quan (PATCH runtime config). */
  const setTradingPair = async (pair: SupportedTradingPair): Promise<void> => {
    if (!authenticated) throw new Error('Chưa kết nối — hãy nhập mã kết nối');
    const controller = new AbortController();
    await updateRuntimeConfig(token, { tradingPair: pair }, controller.signal);
    setChartPair(pair);
    configSummary.refresh();
    scanner.refresh();
    v4Portfolio.refresh();
    v4Signal.refresh();
    status.refresh();
  };

  const modeRaw = (status.data?.mode ?? v4Portfolio.data?.mode ?? configSummary.data?.mode ?? '').toUpperCase();
  const modeKnown = modeRaw !== '';
  const modeTitle = formatModeLabel(modeRaw);
  const isHalted = Boolean(status.data?.halted);
  const netRaw = String(
    selectedNetwork ?? status.data?.network ?? configSummary.data?.network ?? market.data?.swap?.network ?? ''
  ).toLowerCase();
  const isSolana = netRaw.includes('solana');
  const netLabel = isSolana ? 'Solana' : netRaw.includes('arb') ? 'Arbitrum One' : netRaw || '—';
  const runtimeNetwork = selectedNetwork ?? status.data?.network ?? configSummary.data?.network ?? null;
  const stratRaw = String(
    configSummary.data?.strategyVersion ?? status.data?.strategyVersion ?? v4Signal.data?.strategyVersion ?? ''
  ).toUpperCase();
  const stratLabel = stratRaw === '' ? '' : stratRaw.startsWith('V') ? stratRaw : `V${stratRaw}`;
  const brandSub = stratLabel === '' ? 'Giao dịch tự động đa mã' : `${stratLabel} · ${netLabel}`;
  const networkFeeLabel = isSolana ? 'Dự phòng phí (SOL)' : 'Phí mạng';
  const networkFeeText = isSolana
    ? typeof status.data?.solReserve === 'number'
      ? `${status.data.solReserve.toFixed(4)} SOL`
      : '—'
    : typeof status.data?.gasReserveUsd === 'number'
      ? `$${status.data.gasReserveUsd.toFixed(3)}`
      : typeof status.data?.gasGwei === 'number'
        ? `${status.data.gasGwei.toFixed(2)} gwei`
        : '—';
  const sidebarStatusText = !authenticated
    ? 'Chưa kết nối'
    : unauthorized !== null
      ? 'Sai mã kết nối'
      : isHalted
        ? 'Đã dừng khẩn cấp'
        : health.error !== null || status.error !== null
          ? 'Mất kết nối'
          : 'Đang chạy tự động';
  const sidebarDotClass = !authenticated
    ? ' off'
    : isHalted
      ? ' paused'
      : health.error !== null || status.error !== null || unauthorized !== null
        ? ' bad'
        : '';

  return (
    <div className="v5-shell">
      <aside className="v5-sidebar" aria-label="Điều hướng chính">
        <div className="v5-brand">
          <div className="v5-brand-icon">A</div>
          <div>
            <div className="v5-brand-name">ATH Bot</div>
            <div className="v5-brand-sub">{brandSub}</div>
          </div>
        </div>

        <nav className="v5-nav" role="tablist" aria-label="Các màn hình chính">
          <button
            type="button"
            role="tab"
            aria-selected={activeTab === 'overview'}
            disabled={!authenticated}
            title={!authenticated ? 'Kết nối trước để mở màn hình này' : undefined}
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
            disabled={!authenticated}
            title={!authenticated ? 'Kết nối trước để mở màn hình này' : undefined}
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
            disabled={!authenticated}
            title={!authenticated ? 'Kết nối trước để mở màn hình này' : undefined}
            className={`v5-nav-btn${activeTab === 'service' ? ' active' : ''}`}
            onClick={() => {
              setActiveTab('service');
              window.scrollTo({ top: 0, behavior: 'smooth' });
            }}
          >
            <span>Cài đặt &amp; An toàn</span>
          </button>

          {proMode && authenticated ? (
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
                <span>Chi tiết giao dịch</span>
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
                <span>Kỹ thuật (chẩn đoán)</span>
              </button>
            </>
          ) : null}
        </nav>

        {authenticated ? (
          <button
            type="button"
            className="v5-nav-btn v5-side-pro-toggle"
            style={{ borderColor: 'var(--border-default)', justifyContent: 'center' }}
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
        ) : null}

        <div className="v5-side-meta">
          <div className="v5-status-row">
            <span className={`v5-dot${sidebarDotClass}`} />
            <span>{sidebarStatusText}</span>
          </div>
          <div className="v5-side-kv">
            <span>Chế độ</span>
            <strong
              style={{
                color:
                  !authenticated || !modeKnown
                    ? 'var(--text-muted)'
                    : isLiveMode(modeRaw)
                      ? 'var(--semantic-warning)'
                      : 'var(--semantic-success)'
              }}
            >
              {!authenticated ? '—' : modeTitle ?? '—'}
            </strong>
          </div>
          <div className="v5-side-kv">
            <span>Mạng</span>
            <strong>{!authenticated ? '—' : netLabel}</strong>
          </div>
          <div className="v5-side-kv">
            <span>{networkFeeLabel}</span>
            <strong>{!authenticated ? '—' : networkFeeText}</strong>
          </div>
        </div>
      </aside>

      <div className="v5-main">
        <div className="v5-container">
          {authenticated ? (
            <Header
            compact={!proMode}
            draft={draft}
            onDraft={setDraft}
            onApply={applyToken}
            onClear={clearToken}
            applied={authenticated}
            token={token}
            onHalted={refreshStatus}
            unauthorized={unauthorized}
            statusError={status.error}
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
            mode={modeKnown ? modeRaw : null}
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
          ) : null}
          <main className="main">
        {/* TAB 1: TỔNG QUAN — Lite-First (mặc định gọn 4 khối) | Pro Mode (đầy đủ quant & controls) */}
        {!authenticated && (
          <section className="card v5-onboarding" aria-label="Kết nối ATH Bot">
            <div className="v5-onboarding-head">
              <h1 className="v5-onboarding-title">Chào mừng đến với ATH Bot</h1>
              <p className="v5-onboarding-lead">
                Bot tự động xoay vòng rổ đa mã theo tín hiệu thị trường, mặc định chạy an toàn ở chế độ{' '}
                <strong>Mô phỏng (PAPER)</strong> — không dùng tiền thật.
              </p>
              <div className="v5-onboarding-status" role="status" aria-live="polite">
                <span id="token-state">
                  <Pill tone={unauthorized !== null ? 'bad' : 'warn'}>
                    {unauthorized !== null ? '401 · Sai mã kết nối' : 'Chưa kết nối'}
                  </Pill>
                </span>
              </div>
            </div>
            <ol className="v5-steps">
              <li>
                Mở <strong>ATH-Bot.exe</strong> rồi bấm <strong>&quot;Mở Dashboard&quot;</strong> — app tự kết nối,
                không cần nhập mã.
              </li>
              <li>
                Nếu bạn mở Dashboard bằng trình duyệt: trong <strong>ATH-Bot.exe</strong> bấm nút{' '}
                <strong>&quot;Chép mã kết nối&quot;</strong>, mở <strong>&quot;Mở thủ công&quot;</strong> bên dưới, dán{' '}
                <strong>Mã kết nối</strong> rồi bấm <strong>&quot;Áp dụng&quot;</strong>.
              </li>
              <li>
                Kết nối xong, bot luôn có thanh an toàn ở đầu màn hình với trạng thái kết nối thật, chế độ đang chạy
                và nút <strong>Dừng khẩn cấp</strong>.
              </li>
            </ol>
            {authNotice !== null ? (
              <p className="msg err m-0" role="alert">{authNotice}</p>
            ) : null}
            <details className="v5-manual">
              <summary>Mở thủ công</summary>
              <div className="v5-manual-body">
                <TokenConnectForm
                  draft={draft}
                  onDraft={setDraft}
                  onApply={applyToken}
                  onClear={clearToken}
                  applied={false}
                  unauthorized={unauthorized}
                />
              </div>
            </details>
            <p className="v5-onboarding-note">
              Mã kết nối chỉ dùng cho phiên làm việc này và tự mất khi đóng trình duyệt — không lưu vào máy hay địa chỉ trang.
            </p>
          </section>
        )}

        {activeTab === 'overview' && authenticated && !proMode && (
          <OverviewV5
            status={status}
            ledger={ledger}
            orders={orders}
            candles={candles}
            v4Portfolio={v4Portfolio}
            v4Signal={v4Signal}
            scanner={scanner}
            configSummary={configSummary}
            chartPair={effectivePair}
            activePair={activePair}
            strategyVersion={configSummary.data?.strategyVersion ?? status.data?.strategyVersion ?? null}
            tf={tf}
            nowMs={nowMs}
            onRefresh={refreshOverview}
            onSelectPair={(p) => {
              setChartPair(p);
            }}
            onTfChange={setTf}
            onSetTradingPair={setTradingPair}
          />
        )}

        {activeTab === 'overview' && authenticated && proMode && (
          <>
            <PortfolioHeroStrip
              token={token}
              sessionAuth={cookieSession}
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
              sessionAuth={cookieSession}
              scanner={scanner}
              v4Portfolio={v4Portfolio}
              network={runtimeNetwork}
              selectedPair={effectivePair}
              activePair={activePair}
              onSelectPair={(p) => {
                setChartPair(p);
              }}
              onActivated={(pair) => {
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
                        {effectivePair.replace('-', ' / ')} · {tf}
                      </h2>
                      <Pill tone={activePair === effectivePair ? 'ok' : 'default'}>
                        {activePair === effectivePair ? 'Cặp đang chạy' : 'Xem trước'}
                      </Pill>
                    </div>
                  </div>
                  <TradingViewWrapper
                    compact
                    pair={effectivePair}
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
                  <section className="card pro-side-stack" aria-label="Cấu hình nhanh và tài khoản">
                    <QuickPresetsCard
                      token={token}
                      sessionAuth={cookieSession}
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
                  </section>
                ) : null}
                <TradesTable poll={ledger} orders={orders} range={range} onRangeChange={setRange} nowMs={nowMs} />
              </aside>
            </div>
          </>
        )}

        {/* TAB 2: CHI TIẾT SWAP — Lưới 2 cột 1.5fr : 1fr */}
        {authenticated && activeTab === 'swap' && (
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

        {/* TAB 3: KỸ THUẬT / TELEMETRY — gọn theo từng mục có thể mở */}
        {authenticated && activeTab === 'telemetry' && (
          <>
            <div className="flex items-start justify-between gap-3 flex-wrap min-w-0">
              <div className="min-w-0">
                <h2 className="appendix-title m-0 p-0 border-0">Kỹ thuật (chẩn đoán)</h2>
                <p className="s m-0">Số liệu chẩn đoán chi tiết — bấm từng mục để mở. Dữ liệu chỉ đọc từ máy này.</p>
              </div>
              <div className="flex items-center gap-2 flex-wrap">
                <TelegramWidget token={token} sessionAuth={cookieSession} nowMs={nowMs} />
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
            </div>
            <EventLogTicker
              token={token}
              sessionAuth={cookieSession}
              ledger={ledger}
              status={status}
              alerts={alerts}
              nowMs={nowMs}
            />
            <div className="tele-grid">
              <details className="tele-fold">
                <summary><span>Trạng thái vận hành</span><span className="tele-hint">Chế độ, tài khoản, gas, cầu dao an toàn</span></summary>
                <StatusSection poll={status} nowMs={nowMs} />
              </details>
              <details className="tele-fold">
                <summary><span>Độ trễ &amp; tuổi báo giá</span><span className="tele-hint">RPC, nguồn OKX / Kraken, độ tươi của quote</span></summary>
                <LatencySection market={market} status={status} nowMs={nowMs} />
              </details>
              <details className="tele-fold">
                <summary><span>Pool hiện tại</span><span className="tele-hint">Cặp token, lựa chọn pool, phí</span></summary>
                <PoolSection market={market} explorerBase={ledger.data?.explorer ?? null} />
              </details>
              <details className="tele-fold">
                <summary><span>Giá tham chiếu &amp; nguồn</span><span className="tele-hint">Giá OKX / Kraken, độ lệch, giá pool</span></summary>
                <PricesSection market={market} />
              </details>
              <details className="tele-fold">
                <summary><span>Khối lượng 24h</span><span className="tele-hint">Volume nến 1H đã đóng</span></summary>
                <VolumeSection market={market} />
              </details>
              <details className="tele-fold">
                <summary><span>Thanh khoản pool</span><span className="tele-hint">TVL spot và độ sâu thanh khoản</span></summary>
                <LiquiditySection market={market} />
              </details>
              <details className="tele-fold">
                <summary><span>Biểu đồ nến</span><span className="tele-hint">Lightweight Charts nội bộ</span></summary>
                <ChartSection candles={candles} tf={tf} onTfChange={setTf} pair={effectivePair} v4Signal={v4Signal} />
              </details>
              <details className="tele-fold">
                <summary><span>Chi tiết một lệnh swap</span><span className="tele-hint">Mô hình chi phí từng bước</span></summary>
                <SwapSection market={market} />
              </details>
              <details className="tele-fold">
                <summary><span>Sổ lệnh</span><span className="tele-hint">Dữ liệu SQLite chỉ-đọc</span></summary>
                <LedgerSection poll={ledger} range={range} onRangeChange={setRange} nowMs={nowMs} />
              </details>
              <details className="tele-fold">
                <summary><span>Cảnh báo</span><span className="tele-hint">Báo cáo lượt chạy gần nhất</span></summary>
                <AlertsSection alerts={alerts} status={status} />
              </details>
              <details className="tele-fold">
                <summary><span>Ghi chú nguồn</span><span className="tele-hint">Vì sao có giá trị “—”</span></summary>
                <NotesSection status={status} market={market} ledger={ledger} />
              </details>
            </div>
          </>
        )}

        {/* TAB 4: MÔ PHỎNG V4 (BACKTEST LỊCH SỬ) */}
        {authenticated && activeTab === 'simulator' && (
          <V4SimulatorView
            token={token}
            sessionAuth={cookieSession}
            defaultPair={activePair}
            network={runtimeNetwork}
            v4Portfolio={v4Portfolio}
            onBack={() => {
              clearUrlHashIfPresent();
              setActiveTab('overview');
              window.scrollTo({ top: 0, behavior: 'smooth' });
            }}
          />
        )}

        {/* TAB 5: DỊCH VỤ & BẢN QUYỀN THƯƠNG MẠI (CLOUD + LOCAL) */}
        {authenticated && activeTab === 'service' && (
          <ServiceCenterView
            token={token}
            sessionAuth={cookieSession}
            license={license}
            lite={!proMode}
            network={runtimeNetwork}
            v4Portfolio={v4Portfolio}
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
            ? `Nguyên tắc an toàn: Kết nối ${getApiBase() === '' ? 'loopback 127.0.0.1' : getApiBase()} · Token chỉ ở bộ nhớ phiên (Authorization) hoặc cookie HttpOnly · Không lưu localStorage/URL.`
            : `ATH Bot v${health.data?.version ?? '—'} chạy cục bộ trên máy của bạn · Dữ liệu lưu trực tiếp trên máy, không gửi ra ngoài.`}
        </footer>
          </main>
        </div>
      </div>
    </div>
  );
}
