/**
 * DecisionCard — KHỐI QUYẾT ĐỊNH trung tâm của V4 Terminal:
 *  - Sử dụng dữ liệu thật từ `/api/status`, `/api/market`, `/api/v4/signal`.
 *  - Thiếu số ⇒ `—` + LÝ DO (tuyệt đối không hardcode `-3.50%` hay `+4.0% / -3.0%`).
 *  - Số mono `tabular-nums`; không hex trong component.
 */

import type { ReactNode } from 'react';

import { buildDecision, simulationValue, swapNumbers, type Gate } from '../decision';
import { ageOf, utc, value as fmtVal, type Value } from '../format';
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
  return px >= 10 ? `$${px.toFixed(2)}` : `$${px.toFixed(4)}`;
}

function humanV4Reason(reason: string | undefined, regime?: string): string {
  if (!reason || reason.trim() === '') {
    return regime
      ? `Đang theo dõi thị trường ở trạng thái ${regime}.`
      : 'Đang chờ tín hiệu định lượng từ /api/v4/signal.';
  }
  switch (reason) {
    case 'CASH_SHIELD_BEAR':
    case 'BEAR_IMPULSE_BLOCKED':
    case 'MACRO_CASH_SHIELD_USDT':
      return 'Cash Shield (BEAR_SHIELD) — bảo toàn 100% USDT, không mở vị thế mới.';
    case 'CASH_SHIELD_VOL_EXPANSION':
      return 'Cash Shield (VOL_EXPANSION) — biến động tăng đột biến, tạm đứng ngoài bảo toàn vốn.';
    case 'RANGE_MR_CHOP_GATE':
      return 'RANGE_MR — đang kiểm tra cổng CHOP24 ≥ 52 & P_vol(505) ≤ 78% trước khi vào Mean Reversion.';
    case 'WAIT_PULLBACK_GREEN':
      return 'TREND_UP xác nhận — chờ nhịp hồi hợp lệ (zPullback) với lợi thế ròng đạt min edge.';
    case 'MIN_EDGE_BLOCKED':
      return 'Bị chặn bởi economics::requiredTargetBps — biên lợi nhuận dự kiến chưa bù đủ phí & trượt giá.';
    case 'GAS_SPIKE_GUARD':
      return 'Tạm chờ — phí gas vượt ngưỡng bảo vệ.';
    case 'CIRCUIT_BREAKER_LOCKED':
      return 'Circuit Breaker đang khoá an toàn — bảo vệ tài khoản.';
    case 'COOLDOWN_ACTIVE':
      return 'Đang trong thời gian nghỉ (Cooldown) giữa các chu kỳ lệnh.';
    default:
      return reason;
  }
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
      ? fmtVal(
          `${fmtPrice(hardSlPrice)}${hardSlBps !== null ? ` (-${hardSlBps} bps)` : ''}`,
          'none',
          null,
          'Ngưỡng cắt lỗ thích nghi theo biến động V4'
        )
      : hardSlBps !== null && Number.isFinite(hardSlBps)
        ? fmtVal(
            `-${(hardSlBps / 100).toFixed(2)}% (${hardSlBps} bps)`,
            'none',
            null,
            'Biên Hard SL thích nghi V4 (chưa có giá vào)'
          )
        : fmtVal('—', 'none', 'Chưa tính được Hard SL (thiếu biến động hoặc vị thế)');

  const chandelierVal =
    chandelier !== null && Number.isFinite(chandelier) && chandelier > 0
      ? fmtVal(fmtPrice(chandelier), 'good', null, 'Mốc Chandelier Trailing Stop hiện tại')
      : fmtVal('—', 'none', 'Chandelier Stop chỉ kích hoạt khi có vị thế mở');

  return [
    {
      k: 'GIÁ HIỆN TẠI',
      v: px !== null && Number.isFinite(px)
        ? fmtVal(fmtPrice(px), 'none', null, `Giá đóng nến 1H (${v4.pair})`)
        : fmtVal('—', 'none', 'API chưa trả giá đóng nến')
    },
    {
      k: 'CỠ LỆNH V4',
      v: sizePct !== null && Number.isFinite(sizePct)
        ? fmtVal(`${sizePct.toFixed(1)}%`, 'none', null, `σ* ${v4.sizing.targetVolPct}% · λK ${v4.sizing.kellyFraction}`)
        : fmtVal('—', 'none', 'Chưa tính được tỷ trọng vốn V4')
    },
    { k: 'HARD STOP-LOSS', v: hardSlVal },
    { k: 'CHANDELIER STOP', v: chandelierVal },
    {
      k: 'EDGE TỐI THIỂU',
      v: reqBps !== null && Number.isFinite(reqBps)
        ? fmtVal(`${reqBps.toFixed(1)} bps`, 'none', null, 'Ngưỡng hoà vốn + biên an toàn (economics)')
        : fmtVal('—', 'none', 'Chưa đo được requiredTargetBps')
    },
    {
      k: 'REGIME · DWELL',
      v: fmtVal(`${v4.regime} (${v4.dwellBars}b)`, 'none', null, `Online Bayesian Filter (${v4.pair})`)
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
      k: 'GIÁ HIỆN TẠI',
      v: px !== null && Number.isFinite(px)
        ? fmtVal(fmtPrice(px), 'none', null, 'Giá đóng nến 1H đồng thuận')
        : fmtVal('—', 'none', 'Thiếu closePx từ /api/v3/signal')
    },
    {
      k: 'CỠ LỆNH',
      v: effPct !== undefined && Number.isFinite(effPct)
        ? fmtVal(`${effPct.toFixed(0)}% (${v3.capitalTier ?? 'AUTO'})`, 'none', null, 'Tỷ trọng vốn mỗi lệnh')
        : fmtVal('—', 'none', 'Thiếu effectiveOrderSizePct')
    },
    {
      k: 'HARD STOP-LOSS',
      v: hardSl !== null && Number.isFinite(hardSl)
        ? fmtVal(fmtPrice(hardSl), 'none', null, 'Ngưỡng cắt lỗ cứng bảo vệ vốn')
        : fmtVal('—', 'none', 'Chưa có mức Hard SL từ signal')
    },
    {
      k: 'CHANDELIER / TRAIL',
      v: fmtVal('—', 'none', 'Chỉ kích hoạt khi có vị thế mở')
    },
    {
      k: 'GAS L2 ƯỚC TÍNH',
      v: fmtVal(`$${estGas.toFixed(3)}`, estGas <= v3.armor.maxGasUsd ? 'good' : 'bad', null, `Trần $${v3.armor.maxGasUsd}`)
    },
    { k: 'SLIPPAGE TRẦN', v: fmtVal(`${slip} bps`, 'none', null, 'Trần trượt giá tối đa') }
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
      ? `Đang giữ vị thế · SL ${fmtPrice(v4Data.levels.hardSlPrice)}`
      : `${v4Data.regime} (${v4Data.dwellBars}b)`
    : v3
      ? v3.locked_until_h > nowHour
        ? `Khoá Circuit Breaker (${v3.locked_until_h - nowHour}h)`
        : v3.active
          ? `Đang giữ vị thế · SL $${v3.hard_sl_px.toFixed(2)}`
          : v3.cooldown_until_h > nowHour
            ? `Cooldown (${v3.cooldown_until_h - nowHour}h)`
            : 'Cash Shield (USDT)'
      : 'Cash Shield';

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

  const conciseReason = isDisconnected
    ? 'Chưa kết nối API — nhập API Token để đọc quyết định realtime.'
    : useV4Fallback
      ? humanV4Reason(v4Data.reason, v4Data.regime)
      : useV3Fallback
        ? humanV4Reason(v3Data.signal.reason)
        : d.reason.replace(/^swap\.available = false — lý do API nêu:\s*/i, '');

  const intentShortCode = effectiveIntent === 'ENTRY' ? 'ENTRY' : effectiveIntent === 'EXIT' ? 'EXIT' : 'HOLD';
  const friendlyIntent =
    effectiveIntent === 'ENTRY'
      ? 'SẴN SÀNG MUA'
      : effectiveIntent === 'EXIT'
        ? 'CẦN THOÁT LỆNH'
        : posActive
          ? 'ĐANG GIỮ VỊ THẾ'
          : v4Data?.regime === 'BEAR_SHIELD' || v4Data?.regime === 'VOL_EXPANSION'
            ? 'KHIÊN TIỀN MẶT (USDT)'
            : 'THEO DÕI (HOLD)';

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
              <Pill tone="default" title={`Đang xem trước ${v4Data.pair}; bot hiện chạy cặp ${activePair}`}>
                Xem trước {v4Data.pair} · Active: {activePair}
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

        {visibleGates.length === 0 && (status.loading || market.loading) ? (
          <Skeleton rows={2} label="đang đọc cổng quyết định…" />
        ) : visibleGates.length > 0 ? (
          <div className="flex flex-wrap gap-2 min-w-0" role="list" aria-label="trạng thái các cổng quyết định">
            {visibleGates.slice(0, 5).map((g) => (
              <span role="listitem" key={g.id} className="flex min-w-0">
                <GatePill g={g} />
              </span>
            ))}
          </div>
        ) : null}

        <details className="details-disclosure">
          <summary>
            Chi tiết cổng &amp; nguồn dữ liệu ({visibleBlockersCount} chặn)
          </summary>
          <div className="details-disclosure-body">
            <div className="flex items-center gap-2 flex-wrap">
              <Pill tone={headlineTone} title={isPreviewPair ? conciseReason : d.headline}>
                {isPreviewPair ? `${v4Data.pair} · ${v4Data.regime}` : d.headline}
              </Pill>
              {!isPreviewPair ? (
                <Pill tone={simTone} title={sim.reason ?? sim.title ?? undefined}>{sim.text}</Pill>
              ) : null}
              {visibleGates.slice(5).map((g) => (
                <GatePill key={g.id} g={g} />
              ))}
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
