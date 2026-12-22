import { useState, type ReactNode } from 'react';
import { describeFailure, resetPaperAccount, toFailure } from '../api';
import { friendlyReason, regimeShort } from '../labels';
import { isLiveMode, modeLabel as formatModeLabel } from '../mode';
import type { Poll } from '../poll';
import type {
  ConfigSummaryPayload,
  DashboardStatus,
  ExecutionReadinessPayload,
  LedgerPayload,
  V3SignalPayload,
  V4PortfolioPayload,
  V4SignalPayload
} from '../types';
import { Btn, Pill } from './ui';

export interface PortfolioHeroStripProps {
  readonly token: string;
  readonly sessionAuth?: boolean;
  readonly status: Poll<DashboardStatus>;
  readonly ledger: Poll<LedgerPayload>;
  readonly v4Portfolio?: Poll<V4PortfolioPayload>;
  readonly v4Signal?: Poll<V4SignalPayload>;
  readonly v3Signal?: Poll<V3SignalPayload>;
  readonly configSummary: ConfigSummaryPayload | null;
  readonly readiness: ExecutionReadinessPayload | null;
  readonly activePair: string;
  readonly onReset: () => void;
}

function fmtUsd(v: number | null | undefined, digits = 2): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  return `$${v.toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits })}`;
}

function fmtSignedUsd(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  const clean = Math.abs(v) < 0.005 ? 0 : v;
  const sign = clean > 0 ? '+' : clean < 0 ? '-' : '';
  return `${sign}$${Math.abs(clean).toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`;
}

function fmtSignedPct(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  const clean = Math.abs(v) < 0.005 ? 0 : v;
  const sign = clean > 0 ? '+' : '';
  return `${sign}${clean.toFixed(2)}%`;
}

export function PortfolioHeroStrip({
  token,
  sessionAuth = false,
  status,
  ledger,
  v4Portfolio,
  v4Signal,
  v3Signal,
  configSummary,
  readiness,
  activePair,
  onReset
}: PortfolioHeroStripProps): ReactNode {
  const connected = token !== '' || sessionAuth;
  const [confirmReset, setConfirmReset] = useState(false);
  const [resetting, setResetting] = useState(false);
  const [resetMsg, setResetMsg] = useState<string | null>(null);

  const st = status.data;
  const pf = v4Portfolio?.data ?? null;
  const rawV4 = v4Signal?.data ?? null;
  const v4 = rawV4 && rawV4.pair === activePair ? rawV4 : null;
  const mode = (pf?.mode ?? st?.mode ?? '').toUpperCase();
  const equityUsd = pf?.equityUsd ?? st?.equityUsd ?? st?.ledger?.finalEquityUsd ?? null;
  const initialEquity = st?.ledger?.initialEquityUsd ?? 1000;
  const peakEquityUsd = pf?.peakEquityUsd ?? v4?.sizing.peakEquityUsd ?? null;
  const drawdownPct = pf?.drawdownPct ?? v4?.sizing.drawdownPct ?? null;

  const pnlUsd =
    pf?.totalPnlUsd ??
    ledger.data?.totals?.pnlUsd ??
    (equityUsd !== null && initialEquity > 0 ? equityUsd - initialEquity : null);
  const pnlPct =
    pf?.totalPnlPct ??
    (pnlUsd !== null && initialEquity > 0 ? (pnlUsd / initialEquity) * 100 : null);
  const pnlCls =
    pnlUsd === null || !Number.isFinite(pnlUsd) || Math.abs(pnlUsd) < 0.005
      ? 'text-[var(--text-primary)]'
      : pnlUsd > 0
        ? 'ok-text'
        : 'bad-text';

  const pfPair = pf?.pairs.find((p) => p.pair === activePair) ?? null;
  const v4Levels = v4?.levels ?? null;
  const v3State = st?.v3State ?? v3Signal?.data?.state ?? null;

  const posActive = v4Levels?.active ?? pfPair?.active ?? v3State?.active ?? false;
  const entryPx = v4Levels?.entryPrice ?? pfPair?.entryPrice ?? v3State?.entry_px ?? null;
  const hardSlPx = v4Levels?.hardSlPrice ?? pfPair?.hardSlPrice ?? v3State?.hard_sl_px ?? null;
  const chandelierPx = v4Levels?.chandelierStopPrice ?? pfPair?.chandelierStopPrice ?? null;
  const closePx = v4?.indicators.close ?? pfPair?.markPrice ?? v3Signal?.data?.indicators?.closePx ?? st?.ethUsd ?? null;
  const unrealPct =
    v4Levels?.pnlPct ??
    pfPair?.unrealizedPnlPct ??
    (posActive && entryPx !== null && entryPx > 0 && closePx !== null && closePx > 0
      ? ((closePx - entryPx) / entryPx) * 100
      : null);

  const activeRegime = v4?.regime ?? pfPair?.regime ?? '—';
  const isCashShield = activeRegime === 'BEAR_SHIELD' || activeRegime === 'VOL_EXPANSION';
  const strategyVer = v4?.strategyVersion ?? configSummary?.strategyVersion ?? st?.strategyVersion ?? 'V4';
  const targetVolPct = v4?.sizing.targetVolPct ?? configSummary?.targetVolPct ?? 28.0;
  const kellyFraction = v4?.sizing.kellyFraction ?? configSummary?.kellyFraction ?? 0.35;
  const maxGasUsd = configSummary?.maxGasUsd ?? v4?.maxGasUsd ?? 0.025;
  const rpcUp = readiness?.rpcOnline ?? st?.host.rpc.primaryUp ?? null;
  const activeCount = pf ? pf.pairs.filter((p) => p.active).length : posActive ? 1 : 0;

  const handleReset = async (): Promise<void> => {
    if (!confirmReset) {
      setConfirmReset(true);
      window.setTimeout(() => setConfirmReset(false), 5000);
      return;
    }
    if (!connected) return;
    setConfirmReset(false);
    setResetting(true);
    setResetMsg(null);
    const ac = new AbortController();
    try {
      await resetPaperAccount(token, 1000, ac.signal, activePair);
      setResetMsg(`Đã đặt lại vốn Paper (${activePair}) về $1,000.00`);
      onReset();
    } catch (e) {
      const failure = toFailure(e);
      setResetMsg(
        `Lỗi đặt lại vốn: ${
          failure.status === 401
            ? 'Mã kết nối không đúng hoặc đã hết hạn — hãy kết nối lại.'
            : describeFailure(failure)
        }`
      );
    } finally {
      setResetting(false);
    }
  };

  const modeTitle = formatModeLabel(mode) ?? '—';
  const readyLabel = readiness?.liveReady ? 'Sẵn sàng' : rpcUp === true ? 'Kết nối tốt' : rpcUp === false ? 'Mất kết nối' : 'Đang kiểm tra';
  const regimeLabel = activeRegime && activeRegime !== '—' ? regimeShort(activeRegime) : 'Đang theo dõi';
  const positionSub = isCashShield
    ? friendlyReason(v4?.reason, activeRegime)
    : v4?.action === 'BUY'
      ? 'Tín hiệu: sẵn sàng mở vị thế'
      : v4?.action === 'EXIT'
        ? 'Tín hiệu: cần thoát vị thế'
        : friendlyReason(v4?.reason, activeRegime);

  return (
    <section className="card hero-strip mb-3" aria-label="Tổng quan tài sản và vị thế">
      <div className="hero-grid">
        <div className="hero-cell">
          <div className="hero-head">
            <span className="lbl m-0">Tài sản</span>
            <Pill tone={isLiveMode(mode) ? 'warn' : 'default'}>{modeTitle}</Pill>
          </div>
          <div className="hero-main-row">
            <span className="hero-money tabular-nums">{fmtUsd(equityUsd)}</span>
            {mode === 'PAPER' && connected ? (
              <Btn
                small
                disabled={resetting}
                onClick={() => void handleReset()}
                title={`Đặt lại tài khoản thử nghiệm (${activePair}) về $1,000.00`}
              >
                {resetting ? 'Đang đặt lại…' : confirmReset ? 'Xác nhận ($1k)' : 'Đặt lại vốn'}
              </Btn>
            ) : null}
          </div>
          <span className="hero-sub tabular-nums">
            {peakEquityUsd !== null
              ? `Đỉnh ${fmtUsd(peakEquityUsd)} · Mức giảm ${drawdownPct !== null && Number.isFinite(drawdownPct) ? `${Math.abs(drawdownPct).toFixed(2)}%` : '0.00%'}`
              : pf?.cashUsd !== null && pf?.cashUsd !== undefined
                ? `Tiền mặt: ${fmtUsd(pf.cashUsd)}`
                : st?.deployableUsd !== null && st?.deployableUsd !== undefined
                  ? `Khả dụng: ${fmtUsd(st.deployableUsd)}`
                  : `Vốn gốc tham chiếu: ${fmtUsd(initialEquity)}`}
          </span>
        </div>

        <div className="hero-cell">
          <div className="hero-head">
            <span className="lbl m-0">Lãi / lỗ</span>
            <Pill tone={pnlUsd === null ? 'default' : pnlUsd > 0 ? 'ok' : pnlUsd < 0 ? 'bad' : 'default'}>
              {fmtSignedPct(pnlPct)}
            </Pill>
          </div>
          <div className={`hero-money tabular-nums ${pnlCls}`}>{fmtSignedUsd(pnlUsd)}</div>
          <span className="hero-sub tabular-nums">
            {pf !== null
              ? `${activeCount} cặp mở · Đã dùng ${fmtUsd(pf.deployedUsd)} · Tiền mặt ${fmtUsd(pf.cashUsd)}`
              : st?.ledger?.trades !== null && st?.ledger?.trades !== undefined
                ? `${st.ledger.trades} lệnh · ${st.ledger.wins ?? 0} thắng / ${st.ledger.losses ?? 0} thua`
                : 'Theo dõi từ sổ giao dịch'}
          </span>
        </div>

        <div className="hero-cell">
          <div className="hero-head">
            <span className="lbl m-0">Vị thế</span>
            <Pill tone={posActive ? 'ok' : isCashShield ? 'warn' : 'default'}>
              {posActive ? `Đang giữ ${activePair.replace('-USDT', '')}` : isCashShield ? 'Phòng thủ' : 'Chờ tín hiệu'}
            </Pill>
          </div>
          {posActive ? (
            <>
              <div className="hero-main-row">
                <span className="hero-mid tabular-nums">Vào {fmtUsd(entryPx)}</span>
                <span
                  className={`text-[13px] font-semibold tabular-nums ${
                    unrealPct === null ? 'text-[var(--text-secondary)]' : unrealPct >= 0 ? 'ok-text' : 'bad-text'
                  }`}
                >
                  {fmtSignedPct(unrealPct)}
                </span>
              </div>
              <span className="hero-sub tabular-nums">
                Cắt lỗ {fmtUsd(hardSlPx)} · Chốt lời đuổi {fmtUsd(chandelierPx)}
              </span>
            </>
          ) : (
            <>
              <div className="hero-mid">
                {isCashShield ? 'Đang giữ tiền mặt (100% USDT)' : `Chờ tín hiệu (${regimeLabel})`}
              </div>
              <span className="hero-sub">{positionSub}</span>
            </>
          )}
        </div>

        <div className="hero-cell">
          <div className="hero-head">
            <span className="lbl m-0">Chiến lược</span>
            <Pill tone={readiness?.liveReady ? 'ok' : rpcUp === true ? 'default' : rpcUp === false ? 'bad' : 'default'}>
              {readyLabel}
            </Pill>
          </div>
          <div className="hero-mid tabular-nums">
            {activePair} · {strategyVer}
          </div>
          <span className="hero-sub tabular-nums">
            Dao động mục tiêu {targetVolPct.toFixed(0)}%/năm · Kelly {kellyFraction.toFixed(2)} · Phí mạng tối đa ${maxGasUsd.toFixed(3)}
          </span>
        </div>
      </div>

      {resetMsg !== null ? (
        <div className="hero-sub text-[var(--accent)]">{resetMsg}</div>
      ) : null}
    </section>
  );
}
