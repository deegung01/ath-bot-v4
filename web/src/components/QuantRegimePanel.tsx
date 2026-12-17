import type { ReactNode } from 'react';
import type { Poll } from '../poll';
import type { V4Regime, V4SignalPayload } from '../types';
import { Skeleton } from './Skeleton';
import { Btn, Pill, type PillTone } from './ui';

export interface QuantRegimePanelProps {
  readonly v4Signal: Poll<V4SignalPayload>;
  readonly onRefresh: () => void;
}

const REGIME_ROWS: readonly {
  readonly key: V4Regime;
  readonly label: string;
  readonly barVar: string;
}[] = [
  { key: 'TREND_UP', label: 'TREND_UP', barVar: 'var(--semantic-success)' },
  { key: 'RANGE_MR', label: 'RANGE_MR', barVar: 'var(--accent)' },
  { key: 'VOL_EXPANSION', label: 'VOL_EXPANSION', barVar: 'var(--semantic-warning)' },
  { key: 'BEAR_SHIELD', label: 'BEAR_SHIELD', barVar: 'var(--semantic-danger)' }
];

function regimeTone(regime: string | undefined): PillTone {
  const r = (regime ?? '').toUpperCase();
  if (r === 'TREND_UP') return 'ok';
  if (r === 'BEAR_SHIELD') return 'bad';
  if (r === 'VOL_EXPANSION') return 'warn';
  return 'default';
}

function fmtPx(v: number | null | undefined): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  return v >= 10
    ? `$${v.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`
    : `$${v.toFixed(4)}`;
}

function fmtNum(v: number | null | undefined, digits = 2, suffix = ''): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  return `${v.toFixed(digits)}${suffix}`;
}

function fmtPct(v: number | null | undefined, digits = 1): string {
  if (v === null || v === undefined || !Number.isFinite(v)) return '—';
  return `${(v * 100).toFixed(digits)}%`;
}

export function QuantRegimePanel({ v4Signal, onRefresh }: QuantRegimePanelProps): ReactNode {
  const data = v4Signal.data;
  const ind = data?.indicators ?? null;
  const sizing = data?.sizing ?? null;
  const probs = data?.regimeProbs ?? null;

  const loaded = data?.candlesLoaded ?? null;
  const req = data?.warmupRequired ?? 505;
  const warmupPct = loaded !== null ? Math.min(100, Math.round((loaded / Math.max(1, req)) * 100)) : null;

  return (
    <section className="card flex flex-col gap-3 min-w-0" aria-label="ATH BOT V4 — Bộ lọc Regime & Định lượng">
      <div className="flex items-center justify-between gap-2 flex-wrap min-w-0">
        <div className="flex items-center gap-2 flex-wrap min-w-0">
          <h2 className="lbl m-0">ATH BOT V4 · QUANT REGIME</h2>
          <Pill tone={regimeTone(data?.regime)}>
            {data ? `${data.regime} · ${data.dwellBars} nến` : 'V4 · CHỜ API'}
          </Pill>
          {data?.storage ? (
            <Pill tone={data.cloudMode ? 'ok' : 'default'}>
              {data.cloudMode ? 'CLOUD' : 'LOCAL'} · {data.storage.toUpperCase()}
            </Pill>
          ) : null}
        </div>
        <Btn
          small
          onClick={onRefresh}
          disabled={v4Signal.loading}
          title="Đọc lại tín hiệu định lượng /api/v4/signal"
        >
          {v4Signal.loading ? 'Đang đọc…' : 'Đọc lại V4'}
        </Btn>
      </div>

      {data === null && v4Signal.loading ? (
        <Skeleton rows={4} label="đang tải phân tích định lượng V4 (/api/v4/signal)…" />
      ) : data === null ? (
        <p className="s m-0">
          {v4Signal.enabled
            ? v4Signal.error !== null
              ? `Chưa đọc được /api/v4/signal (${v4Signal.error.code}) — hiển thị '—'.`
              : 'Đang chờ dữ liệu /api/v4/signal…'
            : 'Nhập API Token ở trên để đọc Online Bayesian Regime Filter & Sizing V4.'}
        </p>
      ) : (
        <>
          {/* 4-State Online Bayesian Posterior */}
          <div className="flex flex-col gap-2 p-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] min-w-0">
            <div className="flex items-center justify-between gap-2 text-xs">
              <span className="text-[var(--text-secondary)] font-medium">Xác suất hậu nghiệm 4 trạng thái (Bayesian Filter)</span>
              <span className="font-mono tabular-nums text-[var(--text-muted)]">Dwell: {data.dwellBars} nến</span>
            </div>
            <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
              {REGIME_ROWS.map((row) => {
                const rawP = probs ? probs[row.key] : 0;
                const p = Number.isFinite(rawP) ? Math.max(0, Math.min(1, rawP)) : 0;
                const pct = (p * 100).toFixed(1);
                const isDominant = data.regime === row.key;
                return (
                  <div key={row.key} className="flex flex-col gap-1 min-w-0">
                    <div className="flex items-center justify-between gap-2 text-xs font-mono tabular-nums">
                      <span className={isDominant ? 'text-[var(--text-primary)] font-semibold' : 'text-[var(--text-secondary)]'}>
                        {row.label}
                      </span>
                      <span className="text-[var(--text-primary)]">{pct}%</span>
                    </div>
                    <div className="w-full h-1.5 rounded-full bg-[var(--bg-canvas)] overflow-hidden">
                      <div
                        className="h-full rounded-full"
                        style={{ width: `${pct}%`, backgroundColor: row.barVar }}
                      />
                    </div>
                  </div>
                );
              })}
            </div>
          </div>

          {warmupPct !== null && loaded !== null && loaded < req ? (
            <div className="flex flex-col gap-1">
              <div className="flex items-center justify-between text-xs text-[var(--text-secondary)]">
                <span>Warm-up 1H (EMA 480 + P_vol 505)</span>
                <span className="font-mono tabular-nums font-semibold text-[var(--text-primary)]">
                  {loaded} / {req} nến ({warmupPct}%)
                </span>
              </div>
              <div className="w-full h-1.5 rounded-full bg-[var(--bg-elevated)] overflow-hidden">
                <div className="h-full rounded-full bg-[var(--accent)]" style={{ width: `${warmupPct}%` }} />
              </div>
            </div>
          ) : null}

          {/* Quantitative Feature Grid */}
          <div className="grid grid-cols-2 sm:grid-cols-4 gap-2 min-w-0">
            <div className="p-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] min-w-0">
              <div className="text-xs text-[var(--text-muted)]">EMA 168 / 480</div>
              <div className="font-mono tabular-nums text-sm font-semibold text-[var(--text-primary)] truncate">
                {fmtPx(ind?.ema168)} / {fmtPx(ind?.ema480)}
              </div>
              <div className="font-mono tabular-nums text-xs text-[var(--text-secondary)] truncate">
                Slope 24h: {ind?.ema480Slope24h !== null && ind?.ema480Slope24h !== undefined ? `${ind.ema480Slope24h >= 0 ? '+' : ''}${ind.ema480Slope24h.toFixed(1)} bps` : '—'}
              </div>
            </div>

            <div className="p-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] min-w-0">
              <div className="text-xs text-[var(--text-muted)]">Vol (YZ / EWMA)</div>
              <div className="font-mono tabular-nums text-sm font-semibold text-[var(--text-primary)] truncate">
                {fmtPct(ind?.yzVol)} / {fmtPct(ind?.ewmaVol)}
              </div>
              <div className="font-mono tabular-nums text-xs text-[var(--text-secondary)] truncate">
                P_vol(505): {fmtPct(ind?.pVol505, 0)}
              </div>
            </div>

            <div className="p-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] min-w-0">
              <div className="text-xs text-[var(--text-muted)]">Efficiency &amp; CHOP</div>
              <div className="font-mono tabular-nums text-sm font-semibold text-[var(--text-primary)] truncate">
                ER {fmtNum(ind?.er24)} / {fmtNum(ind?.er168)}
              </div>
              <div className="font-mono tabular-nums text-xs text-[var(--text-secondary)] truncate">
                CHOP24: {fmtNum(ind?.chop24, 1)} {ind?.chop24 !== null && ind?.chop24 !== undefined && ind.chop24 >= 52 ? '(MR ≥52)' : ''}
              </div>
            </div>

            <div className="p-2.5 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] min-w-0">
              <div className="text-xs text-[var(--text-muted)]">ADX14 · Z · V_ratio</div>
              <div className="font-mono tabular-nums text-sm font-semibold text-[var(--text-primary)] truncate">
                ADX {fmtNum(ind?.adx14, 1)} ({fmtNum(ind?.plusDi14, 0)}/{fmtNum(ind?.minusDi14, 0)})
              </div>
              <div className="font-mono tabular-nums text-xs text-[var(--text-secondary)] truncate">
                zT {fmtNum(ind?.zTrend)} · zP {fmtNum(ind?.zPullback)} · Vr {fmtNum(ind?.vRatio)}
              </div>
            </div>
          </div>

          {/* Continuous Vol-Target + Kelly + DD Heat-Decay Strip */}
          <div className="flex flex-wrap gap-2 min-w-0">
            <div className="gate-pill" data-state="online" title="Volatility Targeting multiplier (σ* / σ_realized)">
              <span>Vol-Target (σ* {sizing ? `${sizing.targetVolPct.toFixed(0)}%` : '—'}):</span>
              <span className="font-semibold text-[var(--text-primary)]">
                ×{fmtNum(sizing?.volTargetMult, 2)}
              </span>
            </div>
            <div className="gate-pill" data-state="online" title="Bayesian-Shrunk Fractional Kelly multiplier">
              <span>Kelly (λK {sizing ? sizing.kellyFraction.toFixed(2) : '—'}):</span>
              <span className="font-semibold text-[var(--text-primary)]">
                ×{fmtNum(sizing?.kellyMult, 2)}
              </span>
            </div>
            <div
              className="gate-pill"
              data-state={sizing?.ddHeatMult !== null && sizing?.ddHeatMult !== undefined && sizing.ddHeatMult < 0.7 ? 'warning' : 'online'}
              title="Drawdown Heat-Decay multiplier (không reset peak_equity_usd)"
            >
              <span>DD Heat-Decay (DD {sizing?.drawdownPct !== null && sizing?.drawdownPct !== undefined ? `-${Math.abs(sizing.drawdownPct).toFixed(2)}%` : '—'}):</span>
              <span className="font-semibold text-[var(--text-primary)]">
                ×{fmtNum(sizing?.ddHeatMult, 2)}
              </span>
            </div>
            <div className="gate-pill" data-state={sizing?.finalSizePct && sizing.finalSizePct > 0 ? 'online' : 'idle'}>
              <span>Final Size:</span>
              <span className="font-semibold text-[var(--text-primary)]">
                {sizing?.finalSizePct !== null && sizing?.finalSizePct !== undefined ? `${sizing.finalSizePct.toFixed(1)}%` : '—'}
                {sizing?.requiredTargetBps !== null && sizing?.requiredTargetBps !== undefined ? ` · Min Edge ${sizing.requiredTargetBps.toFixed(1)} bps` : ''}
              </span>
            </div>
          </div>
        </>
      )}
    </section>
  );
}
