import { useState, type ReactNode } from 'react';
import { describeFailure, resetPaperAccount, toFailure } from '../api';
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
  const [confirmReset, setConfirmReset] = useState(false);
  const [resetting, setResetting] = useState(false);
  const [resetMsg, setResetMsg] = useState<string | null>(null);

  const st = status.data;
  const pf = v4Portfolio?.data ?? null;
  const rawV4 = v4Signal?.data ?? null;
  const v4 = rawV4 && rawV4.pair === activePair ? rawV4 : null;
  const mode = (pf?.mode ?? st?.mode ?? 'PAPER').toUpperCase();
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
  const targetVolPct = v4?.sizing.targetVolPct ?? configSummary?.targetVolPct ?? 18.0;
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
    if (token === '') return;
    setConfirmReset(false);
    setResetting(true);
    setResetMsg(null);
    const ac = new AbortController();
    try {
      await resetPaperAccount(token, 1000, ac.signal, activePair);
      setResetMsg(`Đã đặt lại vốn Paper (${activePair}) về $1,000.00`);
      onReset();
    } catch (e) {
      setResetMsg(`Lỗi đặt lại vốn: ${describeFailure(toFailure(e))}`);
    } finally {
      setResetting(false);
    }
  };

  return (
    <section className="flex flex-col gap-2 mb-3 min-w-0" aria-label="Tổng quan tài sản và vị thế V4">
      <div className="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-4 gap-3 min-w-0">
        {/* 1. Tổng Tài Sản & HWM */}
        <div className="card p-3 flex flex-col justify-between gap-2 min-w-0">
          <div className="flex items-center justify-between gap-2">
            <span className="lbl m-0">Tổng Tài Sản</span>
            <Pill tone={mode === 'LIVE' ? 'warn' : 'default'}>{mode}</Pill>
          </div>
          <div className="flex items-baseline justify-between gap-2 flex-wrap">
            <span className="font-mono font-semibold text-xl tabular-nums text-[var(--text-primary)]">
              {fmtUsd(equityUsd)}
            </span>
            {mode === 'PAPER' && token !== '' ? (
              <Btn
                small
                disabled={resetting}
                onClick={() => void handleReset()}
                title={`Đặt lại tài khoản Paper (${activePair}) về $1,000.00`}
              >
                {resetting ? 'Đang đặt lại…' : confirmReset ? 'Xác nhận ($1k)' : 'Đặt lại vốn'}
              </Btn>
            ) : null}
          </div>
          <span className="text-xs font-mono tabular-nums text-[var(--text-muted)] truncate">
            {peakEquityUsd !== null
              ? `Peak ${fmtUsd(peakEquityUsd)} · DD ${drawdownPct !== null && Number.isFinite(drawdownPct) ? `-${Math.abs(drawdownPct).toFixed(2)}%` : '0.00%'}`
              : pf?.cashUsd !== null && pf?.cashUsd !== undefined
                ? `Tiền mặt: ${fmtUsd(pf.cashUsd)}`
                : st?.deployableUsd !== null && st?.deployableUsd !== undefined
                  ? `Khả dụng: ${fmtUsd(st.deployableUsd)}`
                  : `Vốn gốc tham chiếu: ${fmtUsd(initialEquity)}`}
          </span>
        </div>

        {/* 2. Lợi nhuận (PnL) */}
        <div className="card p-3 flex flex-col justify-between gap-2 min-w-0">
          <div className="flex items-center justify-between gap-2">
            <span className="lbl m-0">Lợi nhuận (PnL)</span>
            <Pill tone={pnlUsd === null ? 'default' : pnlUsd > 0 ? 'ok' : pnlUsd < 0 ? 'bad' : 'default'}>
              {fmtSignedPct(pnlPct)}
            </Pill>
          </div>
          <div className={`font-mono font-semibold text-xl tabular-nums ${pnlCls}`}>
            {fmtSignedUsd(pnlUsd)}
          </div>
          <span className="text-xs font-mono tabular-nums text-[var(--text-muted)] truncate">
            {pf !== null
              ? `${activeCount} cặp mở · Đã dùng ${fmtUsd(pf.deployedUsd)} · Tiền mặt ${fmtUsd(pf.cashUsd)}`
              : st?.ledger?.trades !== null && st?.ledger?.trades !== undefined
                ? `${st.ledger.trades} lệnh · ${st.ledger.wins ?? 0} thắng / ${st.ledger.losses ?? 0} thua`
                : 'Theo dõi từ sổ giao dịch'}
          </span>
        </div>

        {/* 3. Vị thế hiện tại */}
        <div className="card p-3 flex flex-col justify-between gap-2 min-w-0">
          <div className="flex items-center justify-between gap-2">
            <span className="lbl m-0">Vị thế hiện tại</span>
            <Pill tone={posActive ? 'ok' : isCashShield ? 'warn' : 'default'}>
              {posActive ? `LONG ${activePair.replace('-USDT', '')}` : isCashShield ? 'CASH SHIELD' : '100% USDT'}
            </Pill>
          </div>
          {posActive ? (
            <>
              <div className="flex items-baseline justify-between gap-2">
                <span className="font-mono font-semibold text-base tabular-nums text-[var(--text-primary)]">
                  Vào {fmtUsd(entryPx)}
                </span>
                <span
                  className={`font-mono text-xs font-semibold tabular-nums ${
                    unrealPct === null ? 'text-[var(--text-secondary)]' : unrealPct >= 0 ? 'ok-text' : 'bad-text'
                  }`}
                >
                  {fmtSignedPct(unrealPct)}
                </span>
              </div>
              <span className="text-xs font-mono tabular-nums text-[var(--text-muted)] truncate">
                SL {fmtUsd(hardSlPx)} · Chandelier {fmtUsd(chandelierPx)}
              </span>
            </>
          ) : (
            <>
              <div className="font-semibold text-sm text-[var(--text-primary)] truncate">
                {isCashShield ? 'Khiên tiền mặt (100% USDT)' : `Chờ tín hiệu (${activeRegime})`}
              </div>
              <span className="text-xs text-[var(--text-muted)] truncate">
                {v4?.action === 'BUY'
                  ? 'Tín hiệu V4: Sẵn sàng mở vị thế'
                  : v4?.action === 'EXIT'
                    ? 'Tín hiệu V4: Cần thoát vị thế'
                    : v4?.reason ?? 'Đứng ngoài bảo toàn vốn'}
              </span>
            </>
          )}
        </div>

        {/* 4. Chiến lược & Sẵn sàng */}
        <div className="card p-3 flex flex-col justify-between gap-2 min-w-0">
          <div className="flex items-center justify-between gap-2">
            <span className="lbl m-0">Chiến lược &amp; Sẵn sàng</span>
            <Pill tone={readiness?.liveReady ? 'ok' : rpcUp === true ? 'default' : rpcUp === false ? 'bad' : 'default'}>
              {readiness?.liveReady ? 'LIVE READY' : rpcUp === true ? 'RPC ONLINE' : rpcUp === false ? 'RPC OFFLINE' : 'ĐANG ĐO'}
            </Pill>
          </div>
          <div className="font-mono font-semibold text-sm text-[var(--text-primary)] truncate">
            {activePair} · {strategyVer}
          </div>
          <span className="text-xs font-mono tabular-nums text-[var(--text-muted)] truncate">
            σ* {targetVolPct.toFixed(0)}% · λK {kellyFraction.toFixed(2)} · Gas ${maxGasUsd.toFixed(3)}
          </span>
        </div>
      </div>

      {resetMsg !== null ? (
        <div className="text-xs text-[var(--accent)] px-1">{resetMsg}</div>
      ) : null}
    </section>
  );
}
