/**
 * DecisionCard — KHỐI QUYẾT ĐỊNH của cột giữa, theo MẪU MỚI (`build/p9/mock_moi/tongquan.html`):
 * `.lbl` "Quyết định hiện tại" + pill trạng thái (headline/mô phỏng) → **chữ quyết định 56px mono,
 * letter-spacing -.02em, màu theo ngữ nghĩa** → câu lý do 16px/1.55 (max-width 62ch) → HÀNG PILL cổng
 * (mỗi cổng một pill màu theo trạng thái, ký hiệu nằm trong `title` + dòng lý do dưới) → dòng nguồn
 * `.s` (nguồn · đọc lúc · tuổi · N cổng đang chặn). Dưới đó: **`.kpis`** 3 cột × 2 hàng = 6 thẻ số lớn.
 *
 * Bất biến giữ nguyên từ P9-4: thiếu số ⇒ `—` + LÝ DO; lý do cổng do API nêu hiện bằng CHỮ (không chỉ
 * `title`); số mono `tabular-nums`; KHÔNG hex trong component.
 */

import type { ReactNode } from 'react';

import { buildDecision, simulationValue, swapNumbers, type Gate } from '../decision';
import { ageOf, utc } from '../format';
import type { Poll } from '../poll';
import type { DashboardStatus, MarketPayload } from '../types';
import { MetricCard } from './MetricCard';
import { Skeleton } from './Skeleton';
import { Btn, Pill, type PillTone } from './ui';

function GatePill({ g }: { readonly g: Gate }): ReactNode {
  const hint = [g.note, `nguồn: /api/${g.from}`].filter((x): x is string => x !== null).join(' · ');
  const icon =
    g.state === 'online' ? '✓' :
    g.state === 'offline' ? '✕' :
    g.state === 'warning' ? '⚠' : '●';

  return (
    <div className="gate-pill" data-state={g.state} title={hint}>
      <span className="font-bold text-[11px]">{icon}</span>
      <span className="opacity-75">{g.label}:</span>
      <span className="font-semibold text-[var(--color-text-primary)]">{g.text}</span>
    </div>
  );
}

export interface DecisionCardProps {
  readonly status: Poll<DashboardStatus>;
  readonly market: Poll<MarketPayload>;
  readonly nowMs: number;
  readonly onRefresh: () => void;
  readonly onViewSwapDetail?: () => void;
}

export function DecisionCard({ status, market, nowMs, onRefresh, onViewSwapDetail }: DecisionCardProps): ReactNode {
  const d = buildDecision(status.data, market.data);
  const err = status.error ?? market.error;
  const stale = err !== null && (status.data !== null || market.data !== null);
  const sim = simulationValue(market.data);
  const notedGates = d.gates.filter((g) => g.note !== null);
  const simTone: PillTone = sim.tone === 'bad' ? 'bad' : sim.tone === 'good' ? 'ok' : 'warn';
  const headlineTone: PillTone = d.intent === 'ENTRY' ? 'ok' : d.intent === 'EXIT' ? 'bad' : 'warn';

  const intentIcon =
    d.intent === 'ENTRY' ? '⚡' :
    d.intent === 'EXIT' ? '🛑' : '⏸';

  return (
    <>
      <section className="card decision" data-intent={d.intent} aria-labelledby="decision-heading">
        <div className="flex items-center justify-between gap-md flex-wrap min-w-0">
          <div className="flex items-center gap-2">
            <h2 id="decision-heading" className="lbl m-0">
              Quyết định hiện tại
            </h2>
          </div>
          <span className="flex items-center gap-sm flex-wrap min-w-0">
            <Pill tone={headlineTone} title={d.headline}>{d.headline}</Pill>
            <Pill tone={simTone} title={sim.reason ?? sim.title ?? undefined}>{sim.text}</Pill>
            <Btn
              small
              onClick={onRefresh}
              disabled={status.loading || market.loading}
              title={status.loading || market.loading ? 'đang đọc lại /api/status + /api/market…' : 'Đọc lại /api/status + /api/market ngay bây giờ'}
              ariaLabel="Đọc lại trạng thái và thị trường ngay bây giờ"
            >
              {status.loading || market.loading ? 'Đang đọc…' : 'Đọc lại'}
            </Btn>
          </span>
        </div>

        {err === null ? null : (
          <p className={stale ? 'msg warn' : 'msg err'}>
            {stale
              ? 'nguồn đang LỖI — thẻ dưới đây dựng từ bản đọc CŨ (không phải số mới).'
              : 'chưa đọc được nguồn để kết luận (thiếu token hoặc API chưa chạy).'}
          </p>
        )}

        <div className="flex items-center gap-3">
          <span className="text-4xl" aria-hidden="true">{intentIcon}</span>
          <p className="decision-intent" aria-live="polite">{d.intent}</p>
        </div>
        <p className="decision-reason">{d.reason}</p>

        <div className="flex flex-wrap gap-2 min-w-0" role="list" aria-label="trạng thái các cổng quyết định">
          {d.gates.length === 0 && (status.loading || market.loading) ? (
            <Skeleton rows={3} label="đang đọc cổng quyết định (/api/status + /api/market)…" />
          ) : (
            d.gates.map((g) => (
              <span role="listitem" key={g.id} className="flex min-w-0">
                <GatePill g={g} />
              </span>
            ))
          )}
        </div>

        {notedGates.length > 0 ? (
          <div className="gate-notes">
            {notedGates.map((g) => (
              <p
                key={`${g.id}-note`}
                className={`gate-note${g.blocking || g.state === 'offline' ? ' blocking' : g.state === 'warning' ? ' warned' : ''}`}
              >
                {g.blocking || g.state === 'offline' ? '▼' : g.state === 'warning' ? '▼' : '●'} {g.label} — {g.note} (nguồn: /api/{g.from})
              </p>
            ))}
          </div>
        ) : null}

        <div className="flex items-center justify-between gap-md flex-wrap">
          <p className="s m-0">
            {d.source} · đọc lúc {utc(d.atMs, 'chưa có mốc đọc nguồn').text} UTC · {ageOf(d.atMs, nowMs, 'chưa có mốc đọc nguồn').text} trước ·{' '}
            {d.blockers.length} cổng đang chặn
          </p>
          {onViewSwapDetail ? (
            <button
              type="button"
              onClick={onViewSwapDetail}
              className="btn btn2 btn-sm"
              title="Xem toàn bộ mô hình chi phí swap, bảng giá 2 nguồn và danh sách fee tiers"
            >
              Xem chi tiết mô hình swap →
            </button>
          ) : null}
        </div>
      </section>

      <div className="kpis">
        {swapNumbers(market.data).map((row) => (
          <MetricCard key={row.k} label={row.k} value={row.v} state={row.v.reason === null ? 'normal' : 'warning'} />
        ))}
      </div>
    </>
  );
}
