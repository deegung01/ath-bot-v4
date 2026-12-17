/**
 * StatusPanel — CỘT TRÁI của lưới 260|1fr|340 theo MẪU MỚI (`build/p9/mock_moi/tongquan.html`):
 * nhãn `Trạng thái` + 5 thẻ nhỏ MODE · GAS · RISK · EQUITY (sổ ảo) · TIER — mỗi thẻ `.lbl` + số 22px
 * mono + dòng `.s` (lý do/nguồn). Thiếu số ⇒ `—` + LÝ DO (KHÔNG bao giờ `0`).
 *
 * Các chỉ báo phụ của panel cũ (LOCAL, tuổi quote/feed, giá ETH, broadcasts, egress, đĩa…) KHÔNG mất:
 * chúng nằm nguyên ở khối `#status` (chi tiết đầy đủ, `StatusSection.tsx`). Cờ trạng thái nguồn
 * (API/feed/alert/tx) hiện ở HÀNG PILL của thẻ quyết định (`DecisionCard`).
 */

import { useState, type ReactNode } from 'react';

import { str, usd, value, word, type Value } from '../format';
import type { Poll } from '../poll';
import type { AlertsPayload, DashboardStatus, HealthPayload, MarketPayload, V3SignalPayload, V4PortfolioPayload, V4SignalPayload } from '../types';
import { Btn } from './ui';
import { Skeleton } from './Skeleton';

function modeValue(mode: string | null | undefined): Value {
  if (mode === null || mode === undefined || mode === '') return value('—', 'none', 'chưa đọc được MODE từ /api/status');
  const m = mode.toUpperCase();
  if (m === 'LIVE') return value(m, 'warn', null, 'tiền THẬT đang được dùng (nhãn cẩn trọng)');
  if (m === 'PAPER') return value(m, 'none', null, 'sổ ảo, không phát giao dịch');
  return value(m, 'none', null, 'chạy khô / không phát giao dịch');
}

export interface StatusPanelProps {
  readonly status: Poll<DashboardStatus>;
  readonly alerts: Poll<AlertsPayload>;
  readonly health: Poll<HealthPayload>;
  readonly market: Poll<MarketPayload>;
  readonly v4Signal?: Poll<V4SignalPayload>;
  readonly v4Portfolio?: Poll<V4PortfolioPayload>;
  readonly v3Signal?: Poll<V3SignalPayload>;
  readonly nowMs: number;
  readonly onRefresh: () => void;
}

export function StatusPanel({ status, health, market, v4Signal, v4Portfolio, v3Signal, onRefresh }: StatusPanelProps): ReactNode {
  const [showWallet, setShowWallet] = useState(false);
  const s = status.data;
  const h = health.data;
  const v4 = v4Signal?.data ?? null;
  const pf = v4Portfolio?.data ?? null;

  const rawWallet = s?.wallet?.address;
  const maskedWallet = rawWallet
    ? rawWallet.length > 10
      ? `${rawWallet.slice(0, 6)}••••${rawWallet.slice(-4)}`
      : rawWallet
    : null;

  const isSolana =
    (s?.network !== null && s?.network !== undefined && s.network.toLowerCase().includes('sol')) ||
    (pf?.network !== undefined && pf.network.toLowerCase().includes('sol')) ||
    (market.data?.swap?.network !== null && market.data?.swap?.network !== undefined && market.data.swap.network.toLowerCase().includes('sol')) ||
    (market.data?.pool?.pair !== null && market.data?.pool?.pair !== undefined && (market.data.pool.pair.symbolIn.includes('SOL') || market.data.pool.pair.symbolOut.includes('SOL')));

  const v3Armor = v3Signal?.data?.armor ?? null;
  const v3Meta = v3Signal?.data ?? null;

  const gas = isSolana
    ? word(s?.gasReady ?? null, 'SOL_READY', 'SOL_STARVED', 'chưa tính được số dư SOL hoặc priority fee')
    : s?.gasReady !== null && s?.gasReady !== undefined
      ? word(s.gasReady, 'GAS_READY', 'GAS_STARVED', 'chưa tính được gas')
      : v4?.estGasUsd !== null && v4?.estGasUsd !== undefined && v4?.maxGasUsd !== null && v4?.maxGasUsd !== undefined
        ? value(
            v4.estGasUsd <= v4.maxGasUsd ? `OK ($${v4.estGasUsd.toFixed(3)})` : 'Chặn Gas',
            v4.estGasUsd <= v4.maxGasUsd ? 'good' : 'bad',
            null,
            `Trần gas L2 $${v4.maxGasUsd}`
          )
        : v3Armor
          ? value(
              v3Armor.gasGuardOk ? `OK ($${v3Armor.estGasUsd.toFixed(3)})` : 'Chặn Gas',
              v3Armor.gasGuardOk ? 'good' : 'bad',
              null,
              `Trần gas L2 $${v3Armor.maxGasUsd}`
            )
          : word(null, 'GAS_READY', 'GAS_STARVED', 'chưa tính được gas/micro-mode (thiếu ví hoặc giá ETH)');

  const gasHint = isSolana
    ? (s?.gasReason ?? (s?.solReserve !== null && s?.solReserve !== undefined ? `Dự trữ SOL: ${s.solReserve.toFixed(4)} SOL` : s?.gasReserveUsd !== null && s?.gasReserveUsd !== undefined ? `Dự trữ gas/phí: ${usd(s.gasReserveUsd, '', 2).text}` : '5,000 Lamports base + CU priority fee'))
    : (s?.gasReason ?? (s?.gasReserveUsd === null || s?.gasReserveUsd === undefined ? null : `Dự trữ gas: ${usd(s.gasReserveUsd, '', 2).text}`));

  const equity = usd(pf?.equityUsd ?? s?.equityUsd ?? null, 'chưa có báo cáo lượt chạy (paper-summary.json)', 2);
  const rawRisk = s?.riskState && s.riskState !== 'UNKNOWN' ? s.riskState : null;
  const risk = rawRisk
    ? str(rawRisk, '')
    : v4
      ? value(
          v4.regime === 'BEAR_SHIELD' || v4.regime === 'VOL_EXPANSION'
            ? `Khiên tiền mặt (${v4.regime})`
            : `${v4.regime} · Dwell ${v4.dwellBars}b`,
          v4.regime === 'TREND_UP' ? 'good' : v4.regime === 'BEAR_SHIELD' ? 'bad' : 'warn',
          null,
          'Trạng thái bảo vệ vốn V4'
        )
      : v3Armor
        ? value(
            v3Armor.bearImpulseBlocked
              ? 'Khiên tiền mặt (Bear)'
              : v3Armor.macroCashShieldUp
                ? 'Uptrend · Sẵn sàng'
                : 'Khiên tiền mặt (USDT)',
            v3Armor.macroCashShieldUp && !v3Armor.bearImpulseBlocked ? 'good' : 'warn',
            null,
            'Trạng thái bảo vệ vốn'
          )
        : str(null, 'chưa có nguồn cho RISK_STATE');

  const tier = s?.tier
    ? str(s.tier, '')
    : v4?.sizing.finalSizePct !== null && v4?.sizing.finalSizePct !== undefined
      ? value(
          `V4 · ${v4.sizing.finalSizePct.toFixed(1)}% (σ* ${v4.sizing.targetVolPct}%)`,
          'none',
          null,
          'Quy mô vị thế V4'
        )
      : v3Meta?.capitalTier
        ? value(
            `${v3Meta.capitalTier}${v3Meta.effectiveOrderSizePct !== undefined ? ` · ${v3Meta.effectiveOrderSizePct.toFixed(0)}%` : ''}`,
            'none',
            null,
            'Bậc vốn tự thích nghi'
          )
        : str(null, 'chưa đọc được ví read-only');
  const mode = modeValue(pf?.mode ?? s?.mode);
  const rawCb = s?.circuitBreaker && s.circuitBreaker !== 'UNKNOWN' ? s.circuitBreaker : null;
  const cbText =
    rawCb ??
    (v4?.sizing.ddHeatMult !== null && v4?.sizing.ddHeatMult !== undefined
      ? `Heat ×${v4.sizing.ddHeatMult.toFixed(2)}`
      : v3Armor
        ? v3Armor.circuitBreakerOk
          ? `Sẵn sàng (${v3Armor.consecSl}/${v3Armor.maxConsecSl} SL)`
          : `Khoá ${v3Armor.lockedRemainingH}h`
        : '—');

  const rpc = s?.host.rpc;
  const rpcEndpoints = rpc?.endpoints ?? [];
  const activeRpcLabel =
    rpc?.activeEndpoint ??
    (rpc?.primaryUp === true
      ? 'primary'
      : rpc?.fallbackUp === true
        ? 'fallback_1'
        : rpc?.primaryUp === false && rpc?.fallbackUp === false
          ? 'offline'
          : null);
  const matchedRpcEp = activeRpcLabel
    ? rpcEndpoints.find((e) => e.active || e.label === activeRpcLabel)
    : undefined;
  const activeRpcLat =
    matchedRpcEp?.latencyMs ??
    (activeRpcLabel === 'primary'
      ? rpc?.primaryLatencyMs
      : activeRpcLabel?.startsWith('fallback')
        ? rpc?.fallbackLatencyMs
        : null);
  const rpcValue: Value =
    activeRpcLabel === null || activeRpcLabel === ''
      ? value('—', 'none', rpc?.note ?? 'chưa đọc được trạng thái RPC')
      : value(
          `${activeRpcLabel}${activeRpcLat !== null && activeRpcLat !== undefined && Number.isFinite(activeRpcLat) ? ` · ${Math.round(activeRpcLat)} ms` : ''}`,
          activeRpcLabel === 'offline' ? 'bad' : activeRpcLabel === 'primary' ? 'good' : 'warn',
          null,
          rpc?.note ?? undefined
        );

  const toneCls = (v: Value): string =>
    v.tone === 'bad' ? 'bad-text' : v.tone === 'warn' ? 'warn-text' : v.tone === 'good' ? 'ok-text' : '';

  return (
    <section className="card flex flex-col gap-3" aria-label="Tài khoản và rủi ro">
      <div className="flex items-center justify-between gap-2 min-w-0">
        <h2 className="lbl m-0">Tài khoản &amp; rủi ro</h2>
        <Btn
          small
          onClick={onRefresh}
          disabled={status.loading || health.loading}
          title={status.loading ? 'đang đọc lại /api/status…' : 'Đọc lại /api/status + /health ngay bây giờ'}
          ariaLabel="Đọc lại trạng thái ngay bây giờ"
        >
          {status.loading ? 'Đang đọc…' : 'Đọc lại'}
        </Btn>
      </div>

      {s === null && status.loading ? (
        <Skeleton rows={4} label="đang tải trạng thái (/api/status)…" />
      ) : (
        <div className="kv-list">
          <div className="kv-row" title={mode.title ?? mode.reason ?? undefined}>
            <span className="kv-k">Mode</span>
            <span className={`kv-v ${toneCls(mode)}`}>{mode.text}</span>
          </div>
          <div className="kv-row" title={equity.reason ?? undefined}>
            <span className="kv-k">Equity (Paper)</span>
            <span className={`kv-v ${toneCls(equity)}`}>{equity.text}</span>
          </div>
          <div className="kv-row" title={tier.reason ?? undefined}>
            <span className="kv-k">Tier</span>
            <span className="kv-v">{tier.text}</span>
          </div>
          <div className="kv-row">
            <span className="kv-k">Circuit Breaker</span>
            <span className="kv-v">{cbText}</span>
          </div>
          <div
            className="kv-row"
            title={
              s?.halted === true
                ? 'Kill Switch đang kích hoạt (halted = true từ /api/status)'
                : s?.halted === false
                  ? 'Kill Switch đang tắt (halted = false)'
                  : 'chưa đọc được trạng thái Kill Switch từ /api/status'
            }
          >
            <span className="kv-k">Kill Switch</span>
            <span className={`kv-v ${s?.halted === true ? 'bad-text' : s?.halted === false ? 'ok-text' : ''}`}>
              {s?.halted === true ? 'HALTED · DỪNG KHẨN CẤP' : s?.halted === false ? 'Sẵn sàng' : '—'}
            </span>
          </div>
          <div className="kv-row" title={gasHint ?? gas.reason ?? undefined}>
            <span className="kv-k">Gas</span>
            <span className={`kv-v ${toneCls(gas)}`}>{gas.text}</span>
          </div>
          <div className="kv-row" title={risk.reason ?? undefined}>
            <span className="kv-k">Risk</span>
            <span className={`kv-v ${toneCls(risk)}`}>{risk.text}</span>
          </div>
          <div className="kv-row" title={rpcValue.title ?? rpcValue.reason ?? undefined}>
            <span className="kv-k">RPC</span>
            <span className={`kv-v ${toneCls(rpcValue)}`}>{rpcValue.text}</span>
          </div>
        </div>
      )}

      <details className="details-disclosure">
        <summary>Ví, Health &amp; Chẩn đoán</summary>
        <div className="details-disclosure-body">
          {rawWallet ? (
            <div className="flex items-center justify-between gap-2">
              <span className="s truncate select-all font-mono" title={rawWallet}>
                Ví: {showWallet ? rawWallet : maskedWallet}
              </span>
              <button
                type="button"
                className="wallet-toggle-btn shrink-0"
                onClick={() => setShowWallet(!showWallet)}
                aria-label="Ẩn hoặc hiện địa chỉ ví"
              >
                {showWallet ? 'Ẩn' : 'Hiện'}
              </button>
            </div>
          ) : null}
          {s?.deployableUsd !== null && s?.deployableUsd !== undefined ? (
            <p className="s m-0">Vốn triển khai: {usd(s.deployableUsd, '', 2).text} · Routing: {s.routing}</p>
          ) : null}
          <p className="s m-0 flex items-center gap-1.5 flex-wrap">
            <span className={`w-1.5 h-1.5 rounded-full ${h?.ok ? 'bg-[var(--color-trading-green)]' : 'bg-[var(--color-warning-amber)]'}`} />
            <span>{h === null ? 'Health: đang kết nối…' : `Health OK · Uptime ${(h.uptimeMs / 1000).toFixed(1)}s`}</span>
          </p>
          <a className="text-xs" href="#status">Chi tiết chẩn đoán hệ thống (L1–L9) →</a>
        </div>
      </details>
    </section>
  );
}
