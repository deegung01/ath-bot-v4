import type { ReactNode } from 'react';
import { regimeExplain, regimeShort } from '../labels';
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
  { key: 'TREND_UP', label: 'Xu hướng tăng', barVar: 'var(--semantic-success)' },
  { key: 'RANGE_MR', label: 'Đi ngang', barVar: 'var(--accent)' },
  { key: 'VOL_EXPANSION', label: 'Biến động mạnh', barVar: 'var(--semantic-warning)' },
  { key: 'BEAR_SHIELD', label: 'Phòng thủ', barVar: 'var(--semantic-danger)' }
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
  const clean = Math.abs(v) < 0.005 ? 0 : v;
  return `${clean.toFixed(digits)}${suffix}`;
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
  const slope = ind?.ema480Slope24h;

  return (
    <section className="card flex flex-col gap-3 min-w-0" aria-label="Trạng thái thị trường">
      <div className="flex items-center justify-between gap-2 flex-wrap min-w-0">
        <div className="flex items-center gap-2 flex-wrap min-w-0">
          <h2 className="lbl m-0">Trạng thái thị trường</h2>
          <Pill tone={regimeTone(data?.regime)}>
            {data ? `${regimeShort(data.regime)} · ${data.dwellBars} nến` : 'Đang chờ dữ liệu'}
          </Pill>
        </div>
        <Btn
          small
          onClick={onRefresh}
          disabled={v4Signal.loading}
          title="Đọc lại trạng thái thị trường"
        >
          {v4Signal.loading ? 'Đang đọc…' : 'Đọc lại'}
        </Btn>
      </div>

      {data === null && v4Signal.loading ? (
        <Skeleton rows={3} label="đang tải trạng thái thị trường…" />
      ) : data === null ? (
        <p className="s m-0">
          {v4Signal.enabled
            ? v4Signal.error !== null
              ? 'Chưa đọc được trạng thái thị trường — thử đọc lại sau.'
              : 'Đang chờ dữ liệu trạng thái thị trường…'
            : 'Nhập mã kết nối ở trên để xem trạng thái thị trường.'}
        </p>
      ) : (
        <>
          <p className="decision-reason">{regimeExplain(data.regime)}</p>

          <div className="flex flex-wrap gap-2 min-w-0">
            <Pill tone={sizing?.finalSizePct && sizing.finalSizePct > 0 ? 'ok' : 'default'}>
              Tỷ trọng vốn:{' '}
              {sizing?.finalSizePct !== null && sizing?.finalSizePct !== undefined
                ? `${sizing.finalSizePct.toFixed(1)}%`
                : '—'}
            </Pill>
            <Pill>Dao động mục tiêu: {sizing ? `${sizing.targetVolPct.toFixed(0)}%/năm` : '—'}</Pill>
            <Pill>
              Lợi nhuận tối thiểu:{' '}
              {sizing?.requiredTargetBps !== null && sizing?.requiredTargetBps !== undefined
                ? `${(sizing.requiredTargetBps / 100).toFixed(2)}%`
                : '—'}
            </Pill>
          </div>

          <details className="details-disclosure">
            <summary>Chi tiết chỉ số kỹ thuật</summary>
            <div className="details-disclosure-body">
              <div className="flex flex-col gap-2 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] p-3 min-w-0">
                <div className="flex items-center justify-between gap-2 flex-wrap text-[var(--text-secondary)]">
                  <span className="font-medium">Xác suất các trạng thái thị trường</span>
                  <span className="tabular-nums">Đã duy trì {data.dwellBars} nến</span>
                </div>
                <div className="grid grid-cols-1 sm:grid-cols-2 gap-2">
                  {REGIME_ROWS.map((row) => {
                    const rawP = probs ? probs[row.key] : 0;
                    const p = Number.isFinite(rawP) ? Math.max(0, Math.min(1, rawP)) : 0;
                    const pct = (p * 100).toFixed(1);
                    const isDominant = data.regime === row.key;
                    return (
                      <div key={row.key} className="flex flex-col gap-1 min-w-0">
                        <div className="flex items-center justify-between gap-2 tabular-nums">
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
                  <div className="flex items-center justify-between gap-2 text-[var(--text-secondary)]">
                    <span>Đang nạp dữ liệu lịch sử</span>
                    <span className="tabular-nums font-semibold text-[var(--text-primary)]">
                      {loaded} / {req} nến ({warmupPct}%)
                    </span>
                  </div>
                  <div className="w-full h-1.5 rounded-full bg-[var(--bg-elevated)] overflow-hidden">
                    <div className="h-full rounded-full bg-[var(--accent)]" style={{ width: `${warmupPct}%` }} />
                  </div>
                </div>
              ) : null}

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-2 min-w-0">
                <div className="p-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] min-w-0">
                  <div className="text-[var(--text-muted)]">Đường trung bình ngắn / dài hạn</div>
                  <div className="font-mono tabular-nums text-sm font-semibold text-[var(--text-primary)]">
                    {fmtPx(ind?.ema168)} / {fmtPx(ind?.ema480)}
                  </div>
                  <div className="font-mono tabular-nums text-[var(--text-secondary)]">
                    Độ dốc 24 giờ: {slope !== null && slope !== undefined && Number.isFinite(slope) ? `${Math.abs(slope) < 0.05 ? '0.0' : `${slope > 0 ? '+' : ''}${slope.toFixed(1)}`} bps` : '—'}
                  </div>
                </div>

                <div className="p-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] min-w-0">
                  <div className="text-[var(--text-muted)]">Độ biến động</div>
                  <div className="font-mono tabular-nums text-sm font-semibold text-[var(--text-primary)]">
                    {fmtPct(ind?.yzVol)} / {fmtPct(ind?.ewmaVol)}
                  </div>
                  <div className="font-mono tabular-nums text-[var(--text-secondary)]">
                    Xác suất biến động cao: {fmtPct(ind?.pVol505, 0)}
                  </div>
                </div>

                <div className="p-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] min-w-0">
                  <div className="text-[var(--text-muted)]">Hiệu quả xu hướng / Nhiễu</div>
                  <div className="font-mono tabular-nums text-sm font-semibold text-[var(--text-primary)]">
                    Hiệu quả {fmtNum(ind?.er24)} / {fmtNum(ind?.er168)}
                  </div>
                  <div className="font-mono tabular-nums text-[var(--text-secondary)]">
                    Mức nhiễu: {fmtNum(ind?.chop24, 1)}
                  </div>
                </div>

                <div className="p-3 rounded-lg border border-[var(--border-subtle)] bg-[var(--bg-elevated)] min-w-0">
                  <div className="text-[var(--text-muted)]">Độ mạnh xu hướng</div>
                  <div className="font-mono tabular-nums text-sm font-semibold text-[var(--text-primary)]">
                    {fmtNum(ind?.adx14, 1)} (mua {fmtNum(ind?.plusDi14, 0)} / bán {fmtNum(ind?.minusDi14, 0)})
                  </div>
                  <div className="font-mono tabular-nums text-[var(--text-secondary)]">
                    Lệch xu hướng {fmtNum(ind?.zTrend)} · Lệch hồi {fmtNum(ind?.zPullback)} · Khối lượng {fmtNum(ind?.vRatio)}
                  </div>
                </div>
              </div>

              <div className="flex flex-wrap gap-2 min-w-0">
                <div className="gate-pill" data-state="online" title="Hệ số điều chỉnh theo dao động mục tiêu (%/năm)">
                  <span>Co giãn theo biến động ({sizing ? `${sizing.targetVolPct.toFixed(0)}%/năm` : '—'}):</span>
                  <span className="font-semibold text-[var(--text-primary)]">×{fmtNum(sizing?.volTargetMult, 2)}</span>
                </div>
                <div className="gate-pill" data-state="online" title="Hệ số điều chỉnh theo tỷ lệ Kelly">
                  <span>Hệ số Kelly ({sizing ? sizing.kellyFraction.toFixed(2) : '—'}):</span>
                  <span className="font-semibold text-[var(--text-primary)]">×{fmtNum(sizing?.kellyMult, 2)}</span>
                </div>
                <div
                  className="gate-pill"
                  data-state={sizing?.ddHeatMult !== null && sizing?.ddHeatMult !== undefined && sizing.ddHeatMult < 0.7 ? 'warning' : 'online'}
                  title="Hệ số giảm mức độ khi có mức sụt giảm"
                >
                  <span>Giảm theo mức lỗ ({sizing?.drawdownPct !== null && sizing?.drawdownPct !== undefined ? `-${Math.abs(sizing.drawdownPct).toFixed(2)}%` : '—'}):</span>
                  <span className="font-semibold text-[var(--text-primary)]">×{fmtNum(sizing?.ddHeatMult, 2)}</span>
                </div>
                <div className="gate-pill" data-state={sizing?.finalSizePct && sizing.finalSizePct > 0 ? 'online' : 'idle'}>
                  <span>Tỷ trọng cuối:</span>
                  <span className="font-semibold text-[var(--text-primary)]">
                    {sizing?.finalSizePct !== null && sizing?.finalSizePct !== undefined ? `${sizing.finalSizePct.toFixed(1)}%` : '—'}
                  </span>
                </div>
              </div>
            </div>
          </details>
        </>
      )}
    </section>
  );
}
