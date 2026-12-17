import { useEffect, useRef, useState, type ReactNode } from 'react';
import {
  describeFailure,
  fetchV4WfoJob,
  isAbort,
  runV4Backtest,
  startV4Wfo,
  toFailure
} from '../api';
import { BacktestEquityChart } from '../chart/BacktestEquityChart';
import { Skeleton } from '../components/Skeleton';
import { Btn, Notes, Pill, type PillTone } from '../components/ui';
import { utc } from '../format';
import { useVisibility, type ApiFailure } from '../poll';
import type { V4BacktestPayload, V4WfoJobPayload } from '../types';

export interface V4SimulatorViewProps {
  readonly token: string;
  readonly onBack: () => void;
}

const BAR_PRESETS: readonly number[] = [505, 1500, 8760, 17520];
const EQUITY_PRESETS: readonly number[] = [25, 100, 1000, 10000, 100000];
const PAIR_PRESETS = [
  'CBBTC-USDT',
  'NVDAX-USDT',
  'SPCX-USDT',
  'ANT-USDT',
  'SOL-USDT',
  'ETH-USDT',
  'BTC-USDT',
  'ARB-USDT',
  'LINK-USDT'
] as const;
const PROFILE_PRESETS = ['V4_AUTO', 'TREND_UP', 'RANGE_MR'] as const;

type TradingPair = (typeof PAIR_PRESETS)[number];
type V4Profile = (typeof PROFILE_PRESETS)[number];

function cleanZero(v: number): number {
  return Math.abs(v) < 0.005 ? 0 : v;
}

function fmtCompactUsd(v: number): string {
  return `$${v.toLocaleString('en-US')}`;
}

function fmtNum(v: number | null | undefined, digits = 2, prefix = '', suffix = ''): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  const n = cleanZero(v);
  return `${prefix}${n.toFixed(digits)}${suffix}`;
}

function fmtUsd(v: number | null | undefined, digits = 2): string {
  return fmtNum(v, digits, '$');
}

function fmtSignedPct(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  const n = cleanZero(v);
  const sign = n > 0 ? '+' : '';
  return `${sign}${n.toFixed(2)}%`;
}

function fmtSignedUsd(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  const sign = v > 0 ? '+' : v < 0 ? '-' : '';
  return `${sign}$${Math.abs(v).toFixed(2)}`;
}

function signToneClass(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v) || v === 0) return '';
  return v > 0 ? 'ok-text' : 'bad-text';
}

function regimePillTone(regime: string): PillTone {
  const r = regime.toUpperCase();
  if (r === 'TREND_UP') return 'ok';
  if (r === 'BEAR_SHIELD') return 'bad';
  if (r === 'VOL_EXPANSION') return 'warn';
  return 'default';
}

export function V4SimulatorView({ token, onBack }: V4SimulatorViewProps): ReactNode {
  const visible = useVisibility();

  // Historical Backtest state
  const [bars, setBars] = useState<number>(1500);
  const [btEquity, setBtEquity] = useState<number>(1000);
  const [btEquityDraft, setBtEquityDraft] = useState<string>('1000');
  const [pair, setPair] = useState<TradingPair>('CBBTC-USDT');
  const [profile, setProfile] = useState<V4Profile>('V4_AUTO');
  const [targetVolPct, setTargetVolPct] = useState<number>(18);
  const [targetVolDraft, setTargetVolDraft] = useState<string>('18');
  const [kellyFraction, setKellyFraction] = useState<number>(0.35);
  const [kellyDraft, setKellyDraft] = useState<string>('0.35');
  const [btData, setBtData] = useState<V4BacktestPayload | null>(null);
  const [btLoading, setBtLoading] = useState<boolean>(false);
  const [btError, setBtError] = useState<ApiFailure | null>(null);
  const [reloadTick, setReloadTick] = useState<number>(0);

  // Rolling Purged WFO state
  const [wfoJobId, setWfoJobId] = useState<string | null>(null);
  const [wfoConflictMsg, setWfoConflictMsg] = useState<string | null>(null);
  const [wfoJob, setWfoJob] = useState<V4WfoJobPayload | null>(null);
  const [wfoStarting, setWfoStarting] = useState<boolean>(false);
  const [wfoError, setWfoError] = useState<ApiFailure | null>(null);
  const wfoStartAcRef = useRef<AbortController | null>(null);

  const commitBtEquity = (raw: string): void => {
    const parsed = Number(raw);
    if (Number.isFinite(parsed) && parsed >= 1) {
      const rounded = Math.round(parsed * 100) / 100;
      setBtEquity(rounded);
      setBtEquityDraft(String(rounded));
    } else {
      setBtEquityDraft(String(btEquity));
    }
  };

  const commitTargetVol = (raw: string): void => {
    const parsed = Number(raw);
    if (Number.isFinite(parsed) && parsed > 0) {
      const clamped = Math.min(50, Math.max(5, Math.round(parsed * 10) / 10));
      setTargetVolPct(clamped);
      setTargetVolDraft(String(clamped));
    } else {
      setTargetVolDraft(String(targetVolPct));
    }
  };

  const commitKelly = (raw: string): void => {
    const parsed = Number(raw);
    if (Number.isFinite(parsed) && parsed > 0) {
      const clamped = Math.min(1.0, Math.max(0.05, Math.round(parsed * 100) / 100));
      setKellyFraction(clamped);
      setKellyDraft(String(clamped));
    } else {
      setKellyDraft(String(kellyFraction));
    }
  };

  useEffect(() => {
    if (token === '') {
      setBtData(null);
      setBtError(null);
      setBtLoading(false);
      return undefined;
    }
    const ac = new AbortController();
    setBtLoading(true);
    setBtError(null);
    const timer = window.setTimeout(() => {
      runV4Backtest(
        token,
        {
          pair,
          bars,
          initialCapitalUsd: btEquity,
          targetVolPct,
          kellyFraction,
          profile
        },
        ac.signal
      )
        .then((res) => {
          setBtData(res);
          setBtLoading(false);
        })
        .catch((e: unknown) => {
          if (isAbort(e)) return;
          setBtError(toFailure(e));
          setBtLoading(false);
        });
    }, 400);
    return () => {
      window.clearTimeout(timer);
      ac.abort();
    };
  }, [token, bars, btEquity, pair, profile, targetVolPct, kellyFraction, reloadTick]);

  // Async WFO polling (750ms, pauses when document.hidden, AbortController cleanup)
  useEffect(() => {
    if (token === '' || wfoJobId === null) return undefined;
    let alive = true;
    let timerId: number | null = null;
    let activeAc: AbortController | null = null;

    const pollOnce = async (): Promise<void> => {
      if (!alive) return;
      if (document.hidden) {
        timerId = window.setTimeout(() => void pollOnce(), 750);
        return;
      }
      activeAc?.abort();
      const ac = new AbortController();
      activeAc = ac;
      try {
        const res = await fetchV4WfoJob(token, wfoJobId, ac.signal);
        if (!alive) return;
        setWfoJob(res);
        setWfoError(null);
        if (res.status === 'RUNNING') {
          timerId = window.setTimeout(() => void pollOnce(), 750);
        }
      } catch (e: unknown) {
        if (!alive || isAbort(e)) return;
        setWfoError(toFailure(e));
      }
    };

    void pollOnce();

    return () => {
      alive = false;
      activeAc?.abort();
      if (timerId !== null) window.clearTimeout(timerId);
    };
  }, [token, wfoJobId, visible]);

  useEffect(() => () => wfoStartAcRef.current?.abort(), []);

  const handleStartWfo = async (): Promise<void> => {
    if (token === '') return;
    wfoStartAcRef.current?.abort();
    const ac = new AbortController();
    wfoStartAcRef.current = ac;
    setWfoStarting(true);
    setWfoError(null);
    setWfoConflictMsg(null);
    try {
      const started = await startV4Wfo(token, { pair, bars: Math.max(2928, bars) }, ac.signal);
      if (started.conflict) {
        setWfoConflictMsg(`Đang có tiến trình WFO khác đang chạy — tự động theo dõi job ${started.jobId}`);
      }
      setWfoJob(null);
      setWfoJobId(started.jobId);
    } catch (e: unknown) {
      if (!isAbort(e)) setWfoError(toFailure(e));
    } finally {
      setWfoStarting(false);
    }
  };

  // V4 What-If 1H Single-Bar Simulator state
  const [equity, setEquity] = useState(1000);
  const [closePx, setClosePx] = useState(2020);
  const [openPx, setOpenPx] = useState(2005);
  const [lowPx, setLowPx] = useState(2012);
  const [highPx, setHighPx] = useState(2025);
  const [ema168, setEma168] = useState(2010);
  const [ema480, setEma480] = useState(1900);
  const [chop24, setChop24] = useState(44);
  const [pVol505, setPVol505] = useState(0.52);
  const [estGasUsd, setEstGasUsd] = useState(0.008);
  const [peakPx, setPeakPx] = useState(2200);
  const [entryPx, setEntryPx] = useState(2000);
  const [inPosition, setInPosition] = useState(false);

  const rangePct = openPx > 0 ? ((highPx - lowPx) / openPx) * 100 : 0;
  const volMult = Math.min(1.5, Math.max(0.35, targetVolPct / Math.max(8, pVol505 * 35)));
  const kellyWeight = Math.min(1.0, Math.max(0.1, kellyFraction * 1.4));
  const simSizePct = Math.min(95, Math.max(10, Math.round(volMult * kellyWeight * 100)));
  const adaptiveSlBps = Math.min(480, Math.max(220, Math.round(220 + pVol505 * 260)));
  const hardSlPx = (inPosition ? entryPx : closePx) * (1 - adaptiveSlBps / 10_000);
  const chandelierPx = inPosition ? Math.max(hardSlPx, peakPx * (1 - (adaptiveSlBps * 0.9) / 10_000)) : null;

  let whatIfDecision = 'HOLD';
  let whatIfReason = 'TREND_UP_READY';
  let whatIfTone: PillTone = 'default';

  if (pVol505 > 0.85) {
    whatIfDecision = inPosition ? 'EXIT' : 'HOLD';
    whatIfReason = `VOL_EXPANSION (P_vol505 ${(pVol505 * 100).toFixed(0)}% > 85%) → Cash Shield`;
    whatIfTone = 'warn';
  } else if (closePx < ema480 * 0.985) {
    whatIfDecision = inPosition ? 'EXIT' : 'HOLD';
    whatIfReason = 'BEAR_SHIELD (Close < EMA480 × 0.985) → 100% USDT';
    whatIfTone = 'bad';
  } else if (inPosition) {
    if (lowPx <= hardSlPx) {
      whatIfDecision = 'EXIT';
      whatIfReason = `HARD_STOP_LOSS (-${adaptiveSlBps} bps adaptive)`;
      whatIfTone = 'bad';
    } else if (chandelierPx !== null && lowPx <= chandelierPx) {
      whatIfDecision = 'EXIT';
      whatIfReason = `CHANDELIER_TRAILING_EXIT ($${chandelierPx.toFixed(2)})`;
      whatIfTone = 'ok';
    } else {
      whatIfDecision = 'HOLD';
      whatIfReason = 'HOLDING_POSITION (Trend intact)';
      whatIfTone = 'ok';
    }
  } else if (estGasUsd > 0.025) {
    whatIfDecision = 'HOLD';
    whatIfReason = `GAS_SPIKE_GUARD ($${estGasUsd.toFixed(3)} > $0.025)`;
    whatIfTone = 'bad';
  } else if (closePx > ema480 && ema168 > ema480 && lowPx <= ema168 * 1.008 && closePx > openPx) {
    whatIfDecision = 'BUY';
    whatIfReason = `TREND_UP · Cỡ ${simSizePct}% ($${((equity * simSizePct) / 100).toFixed(2)}) · SL -${adaptiveSlBps} bps`;
    whatIfTone = 'ok';
  } else if (chop24 >= 52 && pVol505 <= 0.78 && closePx < ema168 && closePx > openPx) {
    whatIfDecision = 'BUY';
    whatIfReason = `RANGE_MR (CHOP24=${chop24.toFixed(1)} ≥ 52, P_vol ≤ 78%) · Cỡ ${simSizePct}%`;
    whatIfTone = 'ok';
  } else {
    whatIfDecision = 'HOLD';
    whatIfReason = 'WAIT_V4_SIGNAL (chưa đạt điều kiện TREND_UP hoặc RANGE_MR)';
    whatIfTone = 'warn';
  }

  const metrics = btData?.metrics ?? null;
  const loadedBars = btData?.candlesLoaded ?? btData?.bars ?? bars;
  const warmupReq = btData?.warmupRequired ?? 505;
  const btInsufficientWarmup = btData !== null && (btData.warmupReady === false || loadedBars < warmupReq);
  const wfoRes = wfoJob?.result ?? null;

  return (
    <div className="flex flex-col gap-5 min-w-0">
      {/* Header & Controls */}
      <div className="flex items-center justify-between gap-3 flex-wrap min-w-0">
        <div className="min-w-0">
          <h2 className="appendix-title m-0 p-0 border-0">Backtest Lịch sử, Purged WFO &amp; Mô phỏng ATH BOT V4</h2>
          <p className="s m-0">
            Kiểm định V4 (tối đa 17,520 nến 1H / 2 năm) qua POST /api/v4/backtest, Underwater Drawdown, Rolling Purged WFO (DSR ≥ 0.95) &amp; Regime Attribution.
          </p>
        </div>
        <div className="flex items-center gap-2 flex-wrap">
          <div className="filters" role="group" aria-label="Số nến 1H backtest V4">
            {BAR_PRESETS.map((n) => (
              <Btn
                key={n}
                small
                pressed={bars === n}
                onClick={() => setBars(n)}
                title={`Chạy backtest V4 trên ${n} nến 1H gần nhất`}
              >
                {n === 8760 ? '8760 (1Y)' : n === 17520 ? '17520 (2Y)' : `${n} nến`}
              </Btn>
            ))}
          </div>
          <Btn
            kind="primary"
            small
            disabled={btLoading || token === ''}
            onClick={() => setReloadTick((t) => t + 1)}
            title={token === '' ? 'Cần dán token trước khi chạy backtest' : 'Gọi POST /api/v4/backtest'}
          >
            {btLoading ? 'Đang chạy…' : 'Chạy Backtest V4'}
          </Btn>
          <Btn small onClick={onBack}>
            ← Quay lại Tổng quan
          </Btn>
        </div>
      </div>

      {/* Historical Backtest Section */}
      <section className="card flex flex-col gap-3 min-w-0" aria-label="Kết quả Backtest lịch sử V4">
        <div className="flex items-center justify-between gap-2 flex-wrap min-w-0">
          <div className="flex items-center gap-2 flex-wrap">
            <h3 className="lbl m-0">BACKTEST LỊCH SỬ V4 (1H CLOSED CANDLES)</h3>
            {btData !== null ? (
              <Pill tone={btInsufficientWarmup ? 'warn' : 'ok'}>
                {btData.pair} · {loadedBars} nến · {btData.sources?.join(' + ') || 'SQLite/Feeds'}
              </Pill>
            ) : null}
          </div>
          {btData?.degraded ? <Pill tone="warn">DEGRADED (1 nguồn)</Pill> : null}
        </div>

        {/* Parameters */}
        <div className="flex items-center justify-between gap-3 flex-wrap p-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] min-w-0">
          <div className="flex items-center gap-2 flex-wrap min-w-0">
            <span className="text-xs text-[var(--text-secondary)]">Vốn:</span>
            <div className="filters" role="group" aria-label="Mức vốn mô phỏng nhanh">
              {EQUITY_PRESETS.map((amt) => (
                <Btn
                  key={amt}
                  small
                  pressed={btEquity === amt}
                  onClick={() => {
                    setBtEquity(amt);
                    setBtEquityDraft(String(amt));
                  }}
                >
                  {fmtCompactUsd(amt)}
                </Btn>
              ))}
            </div>
            <label className="sr-only" htmlFor="bt-equity-input">
              Vốn mô phỏng (USD)
            </label>
            <input
              id="bt-equity-input"
              type="number"
              min={1}
              step="any"
              value={btEquityDraft}
              onChange={(e) => setBtEquityDraft(e.target.value)}
              onBlur={() => commitBtEquity(btEquityDraft)}
              onKeyDown={(e) => {
                if (e.key === 'Enter') commitBtEquity(btEquityDraft);
              }}
              className="input w-24"
              title="Nhập số vốn mô phỏng (USD) rồi nhấn Enter"
            />
          </div>

          <div className="flex items-center gap-2 flex-wrap">
            <span className="text-xs text-[var(--text-secondary)]">Cặp:</span>
            <div className="filters" role="group" aria-label="Cặp giao dịch backtest">
              {PAIR_PRESETS.map((p) => (
                <Btn key={p} small pressed={pair === p} onClick={() => setPair(p)}>
                  {p.replace('-USDT', '')}
                </Btn>
              ))}
            </div>
            <span className="text-xs text-[var(--text-secondary)]">Profile:</span>
            <div className="filters" role="group" aria-label="Chế độ chiến lược V4">
              {PROFILE_PRESETS.map((pr) => (
                <Btn key={pr} small pressed={profile === pr} onClick={() => setProfile(pr)}>
                  {pr}
                </Btn>
              ))}
            </div>
            <label className="flex items-center gap-1.5 text-xs text-[var(--text-secondary)]">
              <span>σ*%</span>
              <input
                type="number"
                min={5}
                max={50}
                step={1}
                value={targetVolDraft}
                onChange={(e) => setTargetVolDraft(e.target.value)}
                onBlur={() => commitTargetVol(targetVolDraft)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') commitTargetVol(targetVolDraft);
                }}
                className="input w-20 font-mono"
              />
            </label>
            <label className="flex items-center gap-1.5 text-xs text-[var(--text-secondary)]">
              <span>λK</span>
              <input
                type="number"
                min={0.05}
                max={1.0}
                step={0.05}
                value={kellyDraft}
                onChange={(e) => setKellyDraft(e.target.value)}
                onBlur={() => commitKelly(kellyDraft)}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') commitKelly(kellyDraft);
                }}
                className="input w-20 font-mono"
              />
            </label>
          </div>
        </div>

        {token === '' ? (
          <p className="msg warn">
            Cần token — dán DASHBOARD_AUTH_TOKEN ở đầu trang rồi bấm “Áp dụng” để chạy POST /api/v4/backtest và Purged WFO. Bộ mô phỏng What-If bên dưới vẫn chạy offline.
          </p>
        ) : null}

        {btError !== null ? (
          <div className="msg err flex items-center justify-between gap-2 flex-wrap">
            <span>Không chạy được backtest V4: {describeFailure(btError)}</span>
            <Btn small onClick={() => setReloadTick((t) => t + 1)}>
              Thử lại
            </Btn>
          </div>
        ) : null}

        {btLoading && btData === null ? (
          <Skeleton rows={4} label="Đang chạy backtest V4 (/api/v4/backtest)…" />
        ) : null}

        {btInsufficientWarmup && btData !== null ? (
          <p className="msg warn">
            Chưa đủ {warmupReq} nến 1H warm-up (hiện có {loadedBars} nến) — chiến lược V4 đứng ngoài chờ đủ mẫu P_vol(505).
          </p>
        ) : null}

        {btData?.notes && btData.notes.length > 0 ? <Notes label="Ghi chú từ API Backtest V4" items={btData.notes} /> : null}

        {metrics !== null && btData !== null ? (
          <>
            <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 min-w-0">
              <div className="metric">
                <div className="metric-label">Final Equity (V4)</div>
                <div className="metric-value">{fmtUsd(metrics.finalUsd)}</div>
                <div className="metric-hint">Vốn gốc {fmtUsd(metrics.initialUsd)}</div>
              </div>
              <div className="metric">
                <div className="metric-label">APR (V4)</div>
                <div className={`metric-value ${signToneClass(metrics.aprPct)}`}>{fmtSignedPct(metrics.aprPct)}</div>
                <div className="metric-hint">
                  Tổng: {fmtSignedPct(metrics.totalReturnPct)} · B&amp;H {fmtSignedPct(metrics.buyHoldReturnPct)}
                </div>
              </div>
              <div className="metric">
                <div className="metric-label">Max Drawdown</div>
                <div className={`metric-value ${cleanZero(metrics.maxDdPct) > 0 ? 'bad-text' : ''}`}>
                  {cleanZero(metrics.maxDdPct) === 0 ? '0.00%' : fmtNum(metrics.maxDdPct, 2, '-', '%')}
                </div>
                <div className="metric-hint">Sụt giảm đỉnh-đáy tối đa</div>
              </div>
              <div className="metric">
                <div className="metric-label">Calmar / Sharpe</div>
                <div className={`metric-value ${signToneClass(metrics.calmar)}`}>
                  {fmtNum(metrics.calmar, 2)} / {fmtNum(metrics.sharpe, 2)}
                </div>
                <div className="metric-hint">Hiệu suất điều chỉnh rủi ro</div>
              </div>
              <div className="metric">
                <div className="metric-label">Profit Factor</div>
                <div className="metric-value">{fmtNum(metrics.profitFactor, 2)}</div>
                <div className="metric-hint">Gross Profit / Gross Loss</div>
              </div>
              <div className="metric">
                <div className="metric-label">Win Rate / Lệnh</div>
                <div className="metric-value">{fmtNum(metrics.winRatePct, 1, '', '%')}</div>
                <div className="metric-hint">{metrics.tradesCount} lệnh đóng</div>
              </div>
              <div className="metric">
                <div className="metric-label">Avg Hold (Giờ)</div>
                <div className="metric-value">{fmtNum(metrics.avgHoldHours, 1, '', 'h')}</div>
                <div className="metric-hint">Thời gian nắm giữ trung bình</div>
              </div>
              <div className="metric">
                <div className="metric-label">Phí &amp; Trượt giá</div>
                <div className="metric-value">{fmtUsd(metrics.feesPaidUsd)}</div>
                <div className="metric-hint">Mô hình fill thực tế V4</div>
              </div>
            </div>

            <div className="pt-1 min-w-0">
              <BacktestEquityChart points={btData.equityCurve} pair={pair} showDrawdown />
            </div>

            {/* Regime Attribution Table */}
            {btData.regimeAttribution.length > 0 ? (
              <div className="flex flex-col gap-2 min-w-0">
                <div className="flex items-center justify-between gap-2 flex-wrap">
                  <h4 className="lbl m-0">PHÂN BỔ LỢI NHUẬN THEO REGIME (REGIME ATTRIBUTION)</h4>
                  <span className="s">4 trạng thái Bayesian V4</span>
                </div>
                <div className="vscroll">
                  <table>
                    <thead>
                      <tr>
                        <th>Regime</th>
                        <th className="n">Số lệnh</th>
                        <th className="n">Win Rate</th>
                        <th className="n">Avg Return</th>
                        <th className="n">Net PnL (USD)</th>
                      </tr>
                    </thead>
                    <tbody>
                      {btData.regimeAttribution.map((ra) => (
                        <tr key={ra.regime}>
                          <td>
                            <Pill tone={regimePillTone(ra.regime)}>{ra.regime}</Pill>
                          </td>
                          <td className="n">{ra.trades}</td>
                          <td className="n">{fmtNum(ra.winRatePct, 1, '', '%')}</td>
                          <td className={`n ${signToneClass(ra.avgReturnPct)}`}>{fmtSignedPct(ra.avgReturnPct)}</td>
                          <td className={`n ${signToneClass(ra.netPnlUsd)}`}>{fmtSignedUsd(ra.netPnlUsd)}</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                </div>
              </div>
            ) : null}

            {/* Trade Log */}
            <div className="flex flex-col gap-2 min-w-0">
              <div className="flex items-center justify-between gap-2 flex-wrap">
                <h4 className="lbl m-0">NHẬT KÝ LỆNH BACKTEST V4 ({btData.trades.length})</h4>
                <span className="s">Khung 1H · Mô phỏng slippage/impact/penetration V4</span>
              </div>
              {btData.trades.length === 0 ? (
                <div className="empty">
                  <p className="empty-title">Không có lệnh nào được khớp trong cửa sổ này</p>
                  <p className="s m-0">
                    {btInsufficientWarmup
                      ? `Số nến nạp (${loadedBars}) nhỏ hơn ngưỡng warm-up ${warmupReq} nến 1H.`
                      : 'Chiến lược V4 giữ Cash Shield hoặc chưa đạt ngưỡng min edge.'}
                  </p>
                </div>
              ) : (
                <div className="vscroll" style={{ maxHeight: '320px' }}>
                  <table>
                    <thead>
                      <tr>
                        <th>Vào (UTC)</th>
                        <th>Thoát (UTC)</th>
                        <th>Regime</th>
                        <th className="n">Giá vào</th>
                        <th className="n">Giá thoát</th>
                        <th className="n">Notional</th>
                        <th className="n">Phí + Gas</th>
                        <th className="n">Net PnL</th>
                        <th>Lý do thoát</th>
                      </tr>
                    </thead>
                    <tbody>
                      {btData.trades.map((tr) => {
                        const entryTimeMs = Number.isFinite(tr.entryTime)
                          ? tr.entryTime > 1e12
                            ? tr.entryTime
                            : tr.entryTime * 1000
                          : null;
                        const exitTimeMs = Number.isFinite(tr.exitTime)
                          ? tr.exitTime > 1e12
                            ? tr.exitTime
                            : tr.exitTime * 1000
                          : null;
                        const pnlCls =
                          !Number.isFinite(tr.netPnlUsd) || tr.netPnlUsd === 0
                            ? 'pnl-flat'
                            : tr.netPnlUsd > 0
                              ? 'pnl-positive'
                              : 'pnl-negative';
                        const feeGas = (tr.feeUsd ?? 0) + (tr.gasUsd ?? 0);
                        return (
                          <tr key={`${tr.entryTime}-${tr.exitTime}-${tr.entryPx}`}>
                            <td className="mono">{utc(entryTimeMs, '—').text}</td>
                            <td className="mono">{utc(exitTimeMs, '—').text}</td>
                            <td>{tr.regime ? <Pill tone={regimePillTone(tr.regime)}>{tr.regime}</Pill> : '—'}</td>
                            <td className="n">{fmtUsd(tr.entryPx)}</td>
                            <td className="n">{fmtUsd(tr.exitPx)}</td>
                            <td className="n">{fmtUsd(tr.notionalUsd)}</td>
                            <td className="n">{fmtUsd(feeGas, 3)}</td>
                            <td className={`n ${pnlCls}`}>
                              {fmtSignedUsd(tr.netPnlUsd)} ({fmtSignedPct(tr.pnlPct)})
                            </td>
                            <td>
                              <span
                                className={`side ${
                                  Number.isFinite(tr.netPnlUsd) && tr.netPnlUsd >= 0 ? 'side-buy' : 'side-exit'
                                }`}
                              >
                                {tr.reason}
                              </span>
                            </td>
                          </tr>
                        );
                      })}
                    </tbody>
                  </table>
                </div>
              )}
            </div>
          </>
        ) : null}
      </section>

      {/* Rolling Purged WFO & DSR Scorecard */}
      <section className="card flex flex-col gap-3 min-w-0" aria-label="Rolling Purged Walk-Forward Optimization">
        <div className="flex items-center justify-between gap-2 flex-wrap min-w-0">
          <div className="flex items-center gap-2 flex-wrap">
            <h3 className="lbl m-0">ROLLING PURGED WFO &amp; DSR SCORECARD</h3>
            <Pill tone={wfoJob?.status === 'COMPLETED' ? 'ok' : wfoJob?.status === 'FAILED' ? 'bad' : wfoJob?.status === 'RUNNING' ? 'warn' : 'default'}>
              {wfoJob ? `${wfoJob.status} · ${wfoJob.progressPct}%` : 'IS=2160h · Purge=48h · OOS=720h'}
            </Pill>
          </div>
          <Btn
            kind="primary"
            small
            disabled={token === '' || wfoStarting || wfoJob?.status === 'RUNNING'}
            onClick={() => void handleStartWfo()}
            title="Chạy Rolling Purged WFO tối đa 2 threads (N6000 safe)"
          >
            {wfoStarting ? 'Đang khởi chạy…' : wfoJob?.status === 'RUNNING' ? `Đang chạy (${wfoJob.progressPct}%)…` : 'Chạy Purged WFO'}
          </Btn>
        </div>

        {wfoConflictMsg !== null ? <p className="msg warn">{wfoConflictMsg}</p> : null}
        {wfoError !== null ? <p className="msg err">Lỗi WFO: {describeFailure(wfoError)}</p> : null}

        {wfoJob && wfoJob.status === 'RUNNING' ? (
          <div className="flex flex-col gap-1">
            <div className="flex items-center justify-between text-xs text-[var(--text-secondary)]">
              <span>Đang chạy WFO job {wfoJob.jobId} (IS=2160h / Purge=48h / OOS=720h)</span>
              <span className="font-mono tabular-nums text-[var(--text-primary)]">
                {wfoJob.progressPct}% · {(wfoJob.elapsedMs / 1000).toFixed(1)}s
              </span>
            </div>
            <div className="w-full h-2 rounded-full bg-[var(--bg-elevated)] overflow-hidden">
              <div className="h-full rounded-full bg-[var(--accent)]" style={{ width: `${Math.min(100, Math.max(0, wfoJob.progressPct))}%` }} />
            </div>
          </div>
        ) : null}

        {wfoJob?.status === 'FAILED' && wfoJob.error ? (
          <p className="msg err">WFO thất bại: {wfoJob.error}</p>
        ) : null}

        {wfoRes ? (
          <>
            {/* 4 DSR Acceptance Gates */}
            <div className="grid grid-cols-2 sm:grid-cols-4 gap-3 min-w-0">
              <div className="metric">
                <div className="flex items-center justify-between gap-1.5 flex-wrap">
                  <span className="metric-label">DSR (OOS Daily)</span>
                  <Pill tone={wfoRes.dsr >= 0.95 ? 'ok' : 'bad'}>{wfoRes.dsr >= 0.95 ? 'PASS ≥0.95' : 'FAIL'}</Pill>
                </div>
                <div className="metric-value">{wfoRes.dsr.toFixed(3)}</div>
                <div className="metric-hint">Deflated Sharpe Ratio</div>
              </div>

              <div className="metric">
                <div className="flex items-center justify-between gap-1.5 flex-wrap">
                  <span className="metric-label">OOS / IS Sharpe</span>
                  <Pill tone={wfoRes.oosIsSharpe >= 0.6 ? 'ok' : 'bad'}>{wfoRes.oosIsSharpe >= 0.6 ? 'PASS ≥0.60' : 'FAIL'}</Pill>
                </div>
                <div className="metric-value">{wfoRes.oosIsSharpe.toFixed(2)}</div>
                <div className="metric-hint">Độ bền ngoài mẫu</div>
              </div>

              <div className="metric">
                <div className="flex items-center justify-between gap-1.5 flex-wrap">
                  <span className="metric-label">Folds Có Lãi</span>
                  <Pill tone={wfoRes.profitableFoldsPct >= 70 ? 'ok' : 'bad'}>{wfoRes.profitableFoldsPct >= 70 ? 'PASS ≥70%' : 'FAIL'}</Pill>
                </div>
                <div className="metric-value">{wfoRes.profitableFoldsPct.toFixed(1)}%</div>
                <div className="metric-hint">Tổng {wfoRes.totalFolds} folds</div>
              </div>

              <div className="metric">
                <div className="flex items-center justify-between gap-1.5 flex-wrap">
                  <span className="metric-label">Max Fold DD</span>
                  <Pill tone={wfoRes.maxFoldDdPct <= 8.0 ? 'ok' : 'bad'}>{wfoRes.maxFoldDdPct <= 8.0 ? 'PASS ≤8%' : 'FAIL'}</Pill>
                </div>
                <div className="metric-value">{wfoRes.maxFoldDdPct.toFixed(2)}%</div>
                <div className="metric-hint">Giới hạn DD từng fold ≤ 8%</div>
              </div>
            </div>

            {wfoRes.folds.length > 0 ? (
              <div className="vscroll" style={{ maxHeight: '280px' }}>
                <table>
                  <thead>
                    <tr>
                      <th>Fold</th>
                      <th className="n">IS Sharpe</th>
                      <th className="n">OOS Sharpe</th>
                      <th className="n">OOS Return</th>
                      <th className="n">OOS MaxDD</th>
                      <th className="n">Lệnh</th>
                    </tr>
                  </thead>
                  <tbody>
                    {wfoRes.folds.map((f) => (
                      <tr key={f.foldIndex}>
                        <td className="mono">#{f.foldIndex}</td>
                        <td className="n">{fmtNum(f.isSharpe, 2)}</td>
                        <td className={`n ${signToneClass(f.oosSharpe)}`}>{fmtNum(f.oosSharpe, 2)}</td>
                        <td className={`n ${signToneClass(f.oosReturnPct)}`}>{fmtSignedPct(f.oosReturnPct)}</td>
                        <td className={`n ${f.oosMaxDdPct > 8 ? 'bad-text' : ''}`}>{f.oosMaxDdPct.toFixed(2)}%</td>
                        <td className="n">{f.tradesCount}</td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            ) : null}
          </>
        ) : wfoJob === null ? (
          <p className="s m-0">
            Bấm “Chạy Purged WFO” để kiểm định 36 Sobol/LHS trials trên cấu trúc IS=2160h / Purge=48h / OOS=720h (tối đa 2 threads).
          </p>
        ) : null}
      </section>

      {/* What-If 1H Single-Bar Simulator (V4) */}
      <details className="card min-w-0">
        <summary className="cursor-pointer font-semibold text-xs text-[var(--color-text-secondary)] select-none">
          Công cụ kiểm thử từng nến 1H V4 (What-If Nâng cao)
        </summary>
        <div className="flex flex-col gap-2 min-w-0 mt-3">
          <p className="s m-0">Chạy trực tiếp trên trình duyệt theo logic `v4_strategy.rs` — không chạm ví hay gửi lệnh thật.</p>
          <div className="grid grid-cols-1 lg:grid-cols-2 gap-4 min-w-0">
            <section className="card flex flex-col gap-3 min-w-0">
              <h4 className="lbl m-0">THAM SỐ MÔ PHỎNG NẾN 1H (V4)</h4>
              <div className="grid grid-cols-2 gap-3 text-xs">
                <label className="flex flex-col gap-1">
                  <span className="text-[var(--color-text-secondary)]">Vốn khả dụng (USD)</span>
                  <input className="input" type="number" value={equity} onChange={(e) => setEquity(Number(e.target.value) || 0)} />
                </label>
                <label className="flex flex-col gap-1">
                  <span className="text-[var(--color-text-secondary)]">Trạng thái vị thế</span>
                  <select className="input" value={inPosition ? '1' : '0'} onChange={(e) => setInPosition(e.target.value === '1')}>
                    <option value="0">Đang cầm USDT (Chờ mua)</option>
                    <option value="1">Đang giữ vị thế (Quản trị thoát)</option>
                  </select>
                </label>
                <label className="flex flex-col gap-1">
                  <span className="text-[var(--color-text-secondary)]">Giá mở (Open)</span>
                  <input className="input" type="number" value={openPx} onChange={(e) => setOpenPx(Number(e.target.value) || 0)} />
                </label>
                <label className="flex flex-col gap-1">
                  <span className="text-[var(--color-text-secondary)]">Giá đóng (Close)</span>
                  <input className="input" type="number" value={closePx} onChange={(e) => setClosePx(Number(e.target.value) || 0)} />
                </label>
                <label className="flex flex-col gap-1">
                  <span className="text-[var(--color-text-secondary)]">Đáy nến (Low)</span>
                  <input className="input" type="number" value={lowPx} onChange={(e) => setLowPx(Number(e.target.value) || 0)} />
                </label>
                <label className="flex flex-col gap-1">
                  <span className="text-[var(--color-text-secondary)]">Đỉnh nến (High)</span>
                  <input className="input" type="number" value={highPx} onChange={(e) => setHighPx(Number(e.target.value) || 0)} />
                </label>
                <label className="flex flex-col gap-1">
                  <span className="text-[var(--color-text-secondary)]">EMA 168 (7d)</span>
                  <input className="input" type="number" value={ema168} onChange={(e) => setEma168(Number(e.target.value) || 0)} />
                </label>
                <label className="flex flex-col gap-1">
                  <span className="text-[var(--color-text-secondary)]">EMA 480 (20d)</span>
                  <input className="input" type="number" value={ema480} onChange={(e) => setEma480(Number(e.target.value) || 0)} />
                </label>
                <label className="flex flex-col gap-1">
                  <span className="text-[var(--color-text-secondary)]">CHOP 24 (≥52 MR)</span>
                  <input className="input" type="number" step="0.5" value={chop24} onChange={(e) => setChop24(Number(e.target.value) || 0)} />
                </label>
                <label className="flex flex-col gap-1">
                  <span className="text-[var(--color-text-secondary)]">P_vol(505) (0..1)</span>
                  <input className="input" type="number" step="0.02" min={0} max={1} value={pVol505} onChange={(e) => setPVol505(Math.min(1, Math.max(0, Number(e.target.value) || 0)))} />
                </label>
                <label className="flex flex-col gap-1">
                  <span className="text-[var(--color-text-secondary)]">Gas ước tính (USD)</span>
                  <input className="input" type="number" step="0.001" value={estGasUsd} onChange={(e) => setEstGasUsd(Number(e.target.value) || 0)} />
                </label>
                {inPosition ? (
                  <>
                    <label className="flex flex-col gap-1">
                      <span className="text-[var(--color-text-secondary)]">Giá vào (Entry)</span>
                      <input className="input" type="number" value={entryPx} onChange={(e) => setEntryPx(Number(e.target.value) || 0)} />
                    </label>
                    <label className="flex flex-col gap-1">
                      <span className="text-[var(--color-text-secondary)]">Đỉnh sóng (Peak)</span>
                      <input className="input" type="number" value={peakPx} onChange={(e) => setPeakPx(Number(e.target.value) || 0)} />
                    </label>
                  </>
                ) : null}
              </div>
            </section>

            <section className="card flex flex-col gap-3 min-w-0">
              <div className="flex items-center justify-between">
                <h4 className="lbl m-0">KẾT QUẢ QUYẾT ĐỊNH V4</h4>
                <Pill tone={whatIfTone}>{whatIfDecision}</Pill>
              </div>
              <div className="decision-intent mono">{whatIfDecision}</div>
              <p className="decision-reason">{whatIfReason}</p>
              <div className="grid grid-cols-2 gap-2 text-xs">
                <div className="p-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)]">
                  <div className="text-[var(--text-muted)]">Cỡ lệnh V4 (Vol×Kelly)</div>
                  <div className="mono font-semibold text-sm">{simSizePct}% (${((equity * simSizePct) / 100).toFixed(2)})</div>
                </div>
                <div className="p-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)]">
                  <div className="text-[var(--text-muted)]">Hard SL thích nghi</div>
                  <div className="mono font-semibold text-sm">-{adaptiveSlBps} bps (${hardSlPx.toFixed(2)})</div>
                </div>
                <div className="p-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)]">
                  <div className="text-[var(--text-muted)]">Chandelier Stop</div>
                  <div className="mono font-semibold text-sm">{chandelierPx !== null ? `$${chandelierPx.toFixed(2)}` : '— (ngoài vị thế)'}</div>
                </div>
                <div className="p-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)]">
                  <div className="text-[var(--text-muted)]">Biên độ nến 1H</div>
                  <div className="mono font-semibold text-sm">{rangePct.toFixed(2)}%</div>
                </div>
              </div>
            </section>
          </div>
        </div>
      </details>
    </div>
  );
}
