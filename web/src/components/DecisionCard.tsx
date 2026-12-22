/**
 * DecisionCard — KHỐI QUYẾT ĐỊNH trung tâm của V4 Terminal:
 *  - Sử dụng dữ liệu thật từ `/api/status`, `/api/market`, `/api/v4/signal`.
 *  - Thiếu số ⇒ `—` + LÝ DO (tuyệt đối không hardcode `-3.50%` hay `+4.0% / -3.0%`).
 *  - Số mono `tabular-nums`; không hex trong component.
 */

import type { ReactNode } from 'react';

import { buildDecision, simulationValue, swapNumbers, type Gate } from '../decision';
import { ageOf, utc, value as fmtVal, type Value } from '../format';
import { friendlyReason, regimeShort } from '../labels';
import type { Poll } from '../poll';
import type { DashboardStatus, MarketPayload, V3SignalPayload, V4SignalPayload } from '../types';
import { MetricCard } from './MetricCard';
import { Skeleton } from './Skeleton';
import { Btn, Pill, type PillTone } from './ui';

function GatePill({ g }: { readonly g: Gate }): ReactNode {
  const hint = [g.note, `nguồn: /api/${g.from}`].filter((x): x is string => x !== null).join(' · ');
  return (
    <div className="gate-pill" data-state={g.state} title={hint}>
      <span className="text-[var(--color-text-secondary)]">{g.label}:</span>
      <span className="font-semibold text-[var(--color-text-primary)]">{g.text}</span>
    </div>
  );
}

export interface DecisionCardProps {
  readonly status: Poll<DashboardStatus>;
  readonly market: Poll<MarketPayload>;
  readonly v4Signal?: Poll<V4SignalPayload>;
  readonly v3Signal?: Poll<V3SignalPayload>;
  readonly activePair?: string;
  readonly nowMs: number;
  readonly onRefresh: () => void;
  readonly onViewSwapDetail?: () => void;
}

function fmtPrice(px: number | null | undefined): string {
  if (px === null || px === undefined || !Number.isFinite(px)) return '—';
  return px >= 10
    ? `$${px.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`
    : `$${px.toFixed(4)}`;
}

/** Gas/fee rất nhỏ: giữ đủ chữ số để phí như $0.025 không bị làm tròn thành $0.03. */
function fmtUsdFlex(v: number): string {
  if (!Number.isFinite(v)) return '—';
  const absVal = Math.abs(v);
  const digits = absVal < 0.01 ? 4 : absVal < 1 ? 3 : 2;
  const abs = absVal.toLocaleString('en-US', { minimumFractionDigits: digits, maximumFractionDigits: digits });
  return `${v < 0 ? '-' : ''}$${abs}`;
}

function v4FallbackKpis(v4: V4SignalPayload): readonly { readonly k: string; readonly v: Value }[] {
  const px = v4.indicators.close;
  const sizePct = v4.sizing.finalSizePct;
  const hardSlPrice = v4.levels.hardSlPrice;
  const hardSlBps = v4.levels.hardSlBps;
  const chandelier = v4.levels.chandelierStopPrice;
  const reqBps = v4.sizing.requiredTargetBps;

  const hardSlVal =
    hardSlPrice !== null && Number.isFinite(hardSlPrice) && hardSlPrice > 0
      ? fmtVal(fmtPrice(hardSlPrice), 'none', null, 'Ngưỡng cắt lỗ thích nghi theo biến động')
      : hardSlBps !== null && Number.isFinite(hardSlBps)
        ? fmtVal(
            `-${(hardSlBps / 100).toFixed(2)}%`,
            'none',
            null,
            'Biên cắt lỗ thích nghi (chưa có giá vào)'
          )
        : fmtVal('—', 'none', 'Chưa tính được mức cắt lỗ (thiếu biến động hoặc vị thế)');

  const chandelierVal =
    chandelier !== null && Number.isFinite(chandelier) && chandelier > 0
      ? fmtVal(fmtPrice(chandelier), 'good', null, 'Mốc chốt lời đuổi hiện tại')
      : fmtVal('—', 'none', 'Chốt lời đuổi chỉ bật khi có vị thế mở');

  return [
    {
      k: 'Giá hiện tại',
      v: px !== null && Number.isFinite(px)
        ? fmtVal(fmtPrice(px), 'none', null, `Giá đóng nến 1H (${v4.pair})`)
        : fmtVal('—', 'none', 'Chưa có giá đóng nến')
    },
    {
      k: 'Tỷ trọng vốn',
      v: sizePct !== null && Number.isFinite(sizePct)
        ? fmtVal(`${sizePct.toFixed(1)}%`, 'none', null, `Dao động mục tiêu ${v4.sizing.targetVolPct}%/năm · Kelly ${v4.sizing.kellyFraction}`)
        : fmtVal('—', 'none', 'Chưa tính được tỷ trọng vốn')
    },
    { k: 'Cắt lỗ', v: hardSlVal },
    { k: 'Chốt lời đuổi', v: chandelierVal },
    {
      k: 'Lợi nhuận tối thiểu',
      v: reqBps !== null && Number.isFinite(reqBps)
        ? fmtVal(`${(reqBps / 100).toFixed(2)}%`, 'none', null, 'Ngưỡng hoà vốn + biên an toàn')
        : fmtVal('—', 'none', 'Chưa đo được mức lợi nhuận tối thiểu')
    },
    {
      k: 'Trạng thái',
      v: fmtVal(`${regimeShort(v4.regime)} (${v4.dwellBars} nến)`, 'none', null, `Trạng thái thị trường (${v4.pair})`)
    }
  ];
}

function v3FallbackKpis(v3: V3SignalPayload): readonly { readonly k: string; readonly v: Value }[] {
  const px = v3.indicators?.closePx ?? null;
  const effPct = v3.effectiveOrderSizePct;
  const estGas = v3.armor.estGasUsd;
  const slip = v3.signal.maxSlippageBps;
  const hardSl = v3.signal.hardSlPx;
  return [
    {
      k: 'Giá hiện tại',
      v: px !== null && Number.isFinite(px)
        ? fmtVal(fmtPrice(px), 'none', null, 'Giá đóng nến 1H đồng thuận')
        : fmtVal('—', 'none', 'Chưa có giá đóng nến')
    },
    {
      k: 'Tỷ trọng vốn',
      v: effPct !== undefined && Number.isFinite(effPct)
        ? fmtVal(`${effPct.toFixed(0)}%`, 'none', null, `Bậc vốn ${v3.capitalTier ?? 'tự động'}`)
        : fmtVal('—', 'none', 'Chưa tính được tỷ trọng vốn')
    },
    {
      k: 'Cắt lỗ',
      v: hardSl !== null && Number.isFinite(hardSl)
        ? fmtVal(fmtPrice(hardSl), 'none', null, 'Ngưỡng cắt lỗ cứng bảo vệ vốn')
        : fmtVal('—', 'none', 'Chưa có mức cắt lỗ')
    },
    {
      k: 'Chốt lời đuổi',
      v: fmtVal('—', 'none', 'Chỉ bật khi có vị thế mở')
    },
    {
      k: 'Phí mạng ước tính',
      v: fmtVal(fmtUsdFlex(estGas), estGas <= v3.armor.maxGasUsd ? 'good' : 'bad', null, `Trần ${fmtUsdFlex(v3.armor.maxGasUsd)}`)
    },
    { k: 'Trượt giá tối đa', v: fmtVal(`${(slip / 100).toFixed(2)}%`, 'none', null, 'Trần trượt giá tối đa') }
  ];
}

export function DecisionCard({ status, market, v4Signal, v3Signal, activePair, nowMs, onRefresh, onViewSwapDetail }: DecisionCardProps): ReactNode {
  const d = buildDecision(status.data, market.data);
  const err = status.error ?? market.error;
  const stale = err !== null && (status.data !== null || market.data !== null);
  const sim = simulationValue(market.data);
  const simTone: PillTone = sim.tone === 'bad' ? 'bad' : sim.tone === 'good' ? 'ok' : 'default';

  const v4Data = v4Signal?.data ?? null;
  const v3Data = v3Signal?.data ?? null;
  const isPreviewPair = v4Data !== null && activePair !== undefined && v4Data.pair !== activePair;
  const rawVisibleGates = isPreviewPair ? d.gates.filter((g) => g.from === 'status') : d.gates;
  const visibleGates = [...rawVisibleGates].sort((a, b) => {
    const rank = (g: Gate): number => (g.blocking || g.state === 'offline' ? 0 : g.state === 'warning' ? 1 : 2);
    return rank(a) - rank(b);
  });
  const notedGates = visibleGates.filter((g) => g.note !== null);
  const visibleBlockersCount = visibleGates.filter((g) => g.blocking).length;

  const effectiveIntent =
    v4Data !== null && (isPreviewPair || market.data?.swap?.available !== true)
      ? v4Data.action === 'BUY'
        ? 'ENTRY'
        : v4Data.action === 'EXIT'
          ? 'EXIT'
          : isPreviewPair
            ? 'NO_TRADE'
            : d.intent
      : d.intent;

  const headlineTone: PillTone = effectiveIntent === 'ENTRY' ? 'ok' : effectiveIntent === 'EXIT' ? 'bad' : 'default';
  const strategyLabel = v4Data?.strategyVersion ?? status.data?.strategyVersion ?? 'V4';
  const v3 = status.data?.v3State ?? null;
  const nowHour = Math.floor(nowMs / 3_600_000);

  const statusPillLabel = v4Data
    ? v4Data.levels.active
      ? `Đang giữ vị thế · Cắt lỗ ${fmtPrice(v4Data.levels.hardSlPrice)}`
      : `${regimeShort(v4Data.regime)} (${v4Data.dwellBars} nến)`
    : v3
      ? v3.locked_until_h > nowHour
        ? `Cầu dao khoá (${v3.locked_until_h - nowHour}h)`
        : v3.active
          ? `Đang giữ vị thế · Cắt lỗ $${v3.hard_sl_px.toLocaleString('en-US', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`
          : v3.cooldown_until_h > nowHour
            ? `Nghỉ chờ (${v3.cooldown_until_h - nowHour}h)`
            : 'Phòng thủ (tiền mặt)'
      : 'Phòng thủ';

  const statusPillTone: PillTone = v4Data
    ? v4Data.levels.active || v4Data.regime === 'TREND_UP'
      ? 'ok'
      : v4Data.regime === 'BEAR_SHIELD'
        ? 'bad'
        : v4Data.regime === 'VOL_EXPANSION'
          ? 'warn'
          : 'default'
    : v3?.locked_until_h && v3.locked_until_h > nowHour
      ? 'bad'
      : v3?.active
        ? 'ok'
        : v3?.cooldown_until_h && v3.cooldown_until_h > nowHour
          ? 'warn'
          : 'default';

  const renderIntentIcon = (): ReactNode => {
    if (effectiveIntent === 'ENTRY') {
      return (
        <svg aria-hidden="true" width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="var(--color-trading-green)" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" className="flex-none">
          <polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2" />
        </svg>
      );
    }
    if (effectiveIntent === 'EXIT') {
      return (
        <svg aria-hidden="true" width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="var(--color-trading-red)" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" className="flex-none">
          <circle cx="12" cy="12" r="10" />
          <rect x="9" y="9" width="6" height="6" />
        </svg>
      );
    }
    return (
      <svg aria-hidden="true" width="28" height="28" viewBox="0 0 24 24" fill="none" stroke="var(--color-text-secondary)" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" className="flex-none">
        <circle cx="12" cy="12" r="10" />
        <line x1="10" y1="15" x2="10" y2="9" />
        <line x1="14" y1="15" x2="14" y2="9" />
      </svg>
    );
  };

  const isDisconnected = status.data === null && market.data === null && v4Data === null;
  const useV4Fallback = !isDisconnected && v4Data !== null && (isPreviewPair || market.data?.swap?.available !== true);
  const useV3Fallback = !isDisconnected && !useV4Fallback && !isPreviewPair && market.data?.swap?.available !== true && v3Data !== null;
  const posActive = isPreviewPair ? Boolean(v4Data?.levels.active) : Boolean(v4Data?.levels.active || v3?.active);

  const rawFallbackReason = d.reason.replace(/^swap\.available = false — lý do API nêu:\s*/i, '');
  const fallbackReasonIsTechnical =
    /[._]/.test(rawFallbackReason) && /(api|env|usd|bps|pool|quoter|gas|swap|v4|v3|notional)/i.test(rawFallbackReason);
  const conciseReason = isDisconnected
    ? 'Chưa kết nối API — hãy dán mã kết nối để đọc quyết định realtime.'
    : useV4Fallback
      ? friendlyReason(v4Data.reason, v4Data.regime)
      : useV3Fallback
        ? friendlyReason(v3Data.signal.reason)
        : fallbackReasonIsTechnical
          ? 'Chưa có kế hoạch lệnh — bot đang chờ đủ dữ liệu báo giá và phí mạng an toàn.'
          : rawFallbackReason;

  const intentShortCode = effectiveIntent === 'ENTRY' ? 'MUA' : effectiveIntent === 'EXIT' ? 'THOÁT' : 'CHỜ';
  const friendlyIntent =
    effectiveIntent === 'ENTRY'
      ? 'Sẵn sàng mua'
      : effectiveIntent === 'EXIT'
        ? 'Cần thoát lệnh'
        : posActive
          ? 'Đang giữ vị thế'
          : v4Data?.regime === 'BEAR_SHIELD' || v4Data?.regime === 'VOL_EXPANSION'
            ? 'Giữ tiền mặt (USDT)'
            : 'Đang theo dõi';

  const kpiRows = useV4Fallback
    ? v4FallbackKpis(v4Data)
    : useV3Fallback
      ? v3FallbackKpis(v3Data)
      : swapNumbers(market.data);

  return (
    <>
      <section className="card decision" data-intent={effectiveIntent} aria-labelledby="decision-heading">
        <div className="flex items-center justify-between gap-2 flex-wrap min-w-0">
          <h2 id="decision-heading" className="lbl m-0">
            Quyết định hiện tại
          </h2>
          <span className="flex items-center gap-2 flex-wrap min-w-0">
            {isPreviewPair ? (
              <Pill tone="default" title={`Đang xem trước ${v4Data.pair}; cặp chính (hiển thị) hiện tại là ${activePair} — bot vẫn xoay vòng rổ đa mã`}>
                Xem trước {v4Data.pair} · Cặp chính: {activePair}
              </Pill>
            ) : null}
            <Pill tone={statusPillTone} title={`Chiến lược ${strategyLabel}: ${statusPillLabel}`}>
              {strategyLabel} · {statusPillLabel}
            </Pill>
            <Btn
              small
              onClick={onRefresh}
              disabled={status.loading || market.loading || Boolean(v4Signal?.loading)}
              title="Đọc lại /api/status + /api/market + /api/v4/signal ngay bây giờ"
              ariaLabel="Đọc lại quyết định và tín hiệu ngay bây giờ"
            >
              {status.loading || market.loading ? 'Đang đọc…' : 'Đọc lại'}
            </Btn>
          </span>
        </div>

        {err !== null && stale ? (
          <p className="msg warn">
            Nguồn đang lỗi — đang hiển thị bản đọc cũ.
          </p>
        ) : null}

        <div className="flex items-center gap-3 flex-wrap">
          {renderIntentIcon()}
          <p className="decision-intent" aria-live="polite">{friendlyIntent}</p>
          <Pill tone={headlineTone}>{intentShortCode}</Pill>
        </div>
        <p className="decision-reason">{conciseReason}</p>

        <details className="details-disclosure">
          <summary>
            Chi tiết trạng thái &amp; nguồn dữ liệu ({visibleBlockersCount} điều kiện chưa đạt)
          </summary>
          <div className="details-disclosure-body">
            <div className="flex items-center gap-2 flex-wrap" role="list" aria-label="trạng thái các điều kiện quyết định">
              {visibleGates.length === 0 && (status.loading || market.loading) ? (
                <Skeleton rows={2} label="đang đọc trạng thái quyết định…" />
              ) : (
                visibleGates.map((g) => (
                  <span role="listitem" key={g.id} className="flex min-w-0">
                    <GatePill g={g} />
                  </span>
                ))
              )}
              <Pill tone={headlineTone} title={isPreviewPair ? conciseReason : d.headline}>
                {isPreviewPair ? `${v4Data.pair} · ${regimeShort(v4Data.regime)}` : d.headline}
              </Pill>
              {!isPreviewPair ? (
                <Pill tone={simTone} title={sim.reason ?? sim.title ?? undefined}>{sim.text}</Pill>
              ) : null}
            </div>
            {notedGates.length > 0 ? (
              <div className="gate-notes">
                {notedGates.map((g) => (
                  <div
                    key={`${g.id}-note`}
                    className={`gate-note flex items-center gap-1.5 flex-wrap${g.blocking || g.state === 'offline' ? ' blocking' : g.state === 'warning' ? ' warned' : ''}`}
                  >
                    <span className={`w-1.5 h-1.5 rounded-full flex-none ${g.blocking || g.state === 'offline' ? 'bg-[var(--color-trading-red)]' : g.state === 'warning' ? 'bg-[var(--color-warning-amber)]' : 'bg-[var(--color-text-dim)]'}`} />
                    <span>{g.label} — {g.note}</span>
                    <span className="text-xs text-[var(--color-text-dim)]">(nguồn: /api/{g.from})</span>
                  </div>
                ))}
              </div>
            ) : null}
            <div className="flex items-center justify-between gap-md flex-wrap">
              <p className="s m-0">
                {d.source} · đọc lúc {utc(d.atMs, 'chưa có mốc đọc nguồn').text} UTC · {ageOf(d.atMs, nowMs, 'chưa có mốc đọc nguồn').text} trước
              </p>
              {onViewSwapDetail ? (
                <Btn
                  small
                  onClick={onViewSwapDetail}
                  title="Xem toàn bộ mô hình chi phí swap, bảng giá 2 nguồn và danh sách fee tiers"
                >
                  Xem chi tiết mô hình swap →
                </Btn>
              ) : null}
            </div>
          </div>
        </details>
      </section>

      <div className="kpis">
        {kpiRows.map((row) => (
          <MetricCard compact key={row.k} label={row.k} value={row.v} state={row.v.reason === null ? 'normal' : 'warning'} />
        ))}
      </div>
    </>
  );
}
