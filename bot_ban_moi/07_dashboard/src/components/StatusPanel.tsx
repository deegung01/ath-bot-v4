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
import type { AlertsPayload, DashboardStatus, HealthPayload, MarketPayload } from '../types';
import { Btn } from './ui';
import { MetricCard } from './MetricCard';
import { Skeleton } from './Skeleton';

/** `Value.tone` → sắc thái thẻ số (một chỗ, không rải điều kiện khắp JSX). */
function stateOf(v: Value): 'normal' | 'warning' | 'critical' {
  if (v.tone === 'bad') return 'critical';
  if (v.tone === 'warn') return 'warning';
  return 'normal';
}

function modeValue(mode: string | null | undefined): Value {
  if (mode === null || mode === undefined || mode === '') return value('—', 'none', 'chưa đọc được MODE từ /api/status');
  const m = mode.toUpperCase();
  if (m === 'LIVE') return value(m, 'warn', null, 'tiền THẬT đang được dùng (nhãn cẩn trọng)');
  if (m === 'PAPER') return value(m, 'good', null, 'sổ ảo, không phát giao dịch');
  return value(m, 'none', null, 'chạy khô / không phát giao dịch');
}

export interface StatusPanelProps {
  readonly status: Poll<DashboardStatus>;
  readonly alerts: Poll<AlertsPayload>;
  readonly health: Poll<HealthPayload>;
  readonly market: Poll<MarketPayload>;
  readonly nowMs: number;
  readonly onRefresh: () => void;
}

export function StatusPanel({ status, health, market, onRefresh }: StatusPanelProps): ReactNode {
  const [showWallet, setShowWallet] = useState(false);
  const s = status.data;
  const h = health.data;

  const rawWallet = s?.wallet?.address;
  const maskedWallet = rawWallet
    ? rawWallet.length > 10
      ? `${rawWallet.slice(0, 6)}••••${rawWallet.slice(-4)}`
      : rawWallet
    : null;

  const isSolana =
    (s?.network !== null && s?.network !== undefined && s.network.toLowerCase().includes('sol')) ||
    (market.data?.swap?.network !== null && market.data?.swap?.network !== undefined && market.data.swap.network.toLowerCase().includes('sol')) ||
    (market.data?.pool?.pair !== null && market.data?.pool?.pair !== undefined && (market.data.pool.pair.symbolIn.includes('SOL') || market.data.pool.pair.symbolOut.includes('SOL')));

  const gasLabel = isSolana ? 'SOL / PRIORITY' : 'GAS';
  const gas = isSolana
    ? word(s?.gasReady ?? null, 'SOL_READY', 'SOL_STARVED', 'chưa tính được số dư SOL hoặc priority fee')
    : word(s?.gasReady ?? null, 'GAS_READY', 'GAS_STARVED', 'chưa tính được gas/micro-mode (thiếu ví hoặc giá ETH)');

  const gasHint = isSolana
    ? (s?.gasReason ?? (s?.solReserve !== null && s?.solReserve !== undefined ? `Dự trữ SOL: ${s.solReserve.toFixed(4)} SOL` : s?.gasReserveUsd !== null && s?.gasReserveUsd !== undefined ? `Dự trữ gas/phí: ${usd(s.gasReserveUsd, '', 2).text}` : '5,000 Lamports base + CU priority fee'))
    : (s?.gasReason ?? (s?.gasReserveUsd === null || s?.gasReserveUsd === undefined ? null : `Dự trữ gas: ${usd(s.gasReserveUsd, '', 2).text}`));

  const equity = usd(s?.equityUsd ?? null, 'chưa có báo cáo lượt chạy (paper-summary.json) ⇒ không có equity', 4);
  const risk = str(s?.riskState ?? null, 'chưa có nguồn cho RISK_STATE');
  const tier = str(s?.tier ?? null, 'chưa đọc được ví read-only ⇒ không xác định tier');

  return (
    <>
      <div className="flex items-center justify-between gap-md min-w-0">
        <p className="lbl m-0">Trạng thái</p>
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
        <Skeleton rows={5} label="đang tải trạng thái (/api/status)…" />
      ) : (
        <>
          <MetricCard
            label="MODE"
            value={modeValue(s?.mode)}
            state={s?.mode?.toUpperCase() === 'LIVE' ? 'warning' : 'normal'}
            hint={s?.mode?.toUpperCase() === 'LIVE' ? 'Tiền thật đang được dùng' : s?.mode?.toUpperCase() === 'PAPER' ? 'Sổ ảo, không phát giao dịch' : null}
          />
          <MetricCard
            label={gasLabel}
            value={gas}
            state={stateOf(gas)}
            hint={gasHint}
          />
          <MetricCard
            label="RISK"
            value={risk}
            state={stateOf(risk)}
            hint={s === null || s === undefined ? null : `circuit breaker: ${s.circuitBreaker} · routing: ${s.routing}`}
          />
          <MetricCard
            label="EQUITY (sổ ảo)"
            value={equity}
            state={stateOf(equity)}
            hint={s?.deployableUsd === null || s?.deployableUsd === undefined ? null : `Vốn triển khai trên chain: ${usd(s.deployableUsd, '', 2).text}`}
          />
          <MetricCard
            label="TIER"
            value={tier}
            state="normal"
            hint={isSolana ? 'Solana Mainnet' : (s?.microMode === null || s?.microMode === undefined ? null : `micro-mode: ${s.microMode ? 'ON' : 'OFF'}`)}
          />
          {rawWallet ? (
            <div className="metric flex-row items-center justify-between gap-2">
              <div className="min-w-0 flex-1">
                <div className="metric-label mb-0.5">VÍ GIAO DỊCH</div>
                <div
                  className="text-xs font-mono font-medium text-[var(--color-text-primary)] truncate select-all"
                  title={rawWallet}
                >
                  {showWallet ? rawWallet : maskedWallet}
                </div>
              </div>
              <button
                type="button"
                className="wallet-toggle-btn shrink-0"
                onClick={() => setShowWallet(!showWallet)}
                title={showWallet ? 'Ẩn địa chỉ ví (chế độ bảo mật)' : 'Hiện địa chỉ ví đầy đủ'}
                aria-label="Ẩn hoặc hiện địa chỉ ví"
              >
                {showWallet ? '🙈 Ẩn' : '👁 Hiện'}
              </button>
            </div>
          ) : null}
          <p className="s m-0">
            {h === null ? '● /health: chưa đọc được lần nào' : `▲ /health ok · uptime ${(h.uptimeMs / 1000).toFixed(1)} s`} ·{' '}
            <a href="#status">mở đầy đủ chỉ báo §166 + host (L1–L9) ↓</a>
          </p>
        </>
      )}
    </>
  );
}
