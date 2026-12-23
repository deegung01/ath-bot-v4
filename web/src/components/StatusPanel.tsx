/**
 * StatusPanel — cột phụ trong Tổng quan (Pro): nhóm gọn các chỉ số vận hành
 * (chế độ, tài sản, bậc vốn, cầu dao, dừng khẩn cấp, phí mạng, rủi ro, kết nối RPC).
 * Thiếu số ⇒ `—` + LÝ DO (KHÔNG bao giờ `0`).
 */

import { useState, type ReactNode } from 'react';

import { usd, value, type Value } from '../format';
import { regimeShort } from '../labels';
import { modeLabel } from '../mode';
import type { Poll } from '../poll';
import type { AlertsPayload, DashboardStatus, HealthPayload, MarketPayload, V3SignalPayload, V4PortfolioPayload, V4SignalPayload } from '../types';
import { Btn } from './ui';
import { Skeleton } from './Skeleton';

function modeValue(mode: string | null | undefined): Value {
  if (mode === null || mode === undefined || mode === '') return value('—', 'none', 'chưa đọc được chế độ chạy');
  const m = mode.toUpperCase();
  const label = modeLabel(m) ?? m;
  if (m === 'LIVE') return value(label, 'warn', null, 'tiền thật đang được dùng (nhãn cẩn trọng)');
  if (m === 'PAPER') return value(label, 'none', null, 'ví ảo, không phát giao dịch');
  return value(label, 'none', null, 'chạy khô / không phát giao dịch');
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

  const gasHint = isSolana
    ? (s?.gasReason ?? (s?.solReserve !== null && s?.solReserve !== undefined ? `Dự trữ SOL: ${s.solReserve.toFixed(4)} SOL` : s?.gasReserveUsd !== null && s?.gasReserveUsd !== undefined ? `Dự trữ phí: ${usd(s.gasReserveUsd, '', 2).text}` : null))
    : (s?.gasReason ?? (s?.gasReserveUsd === null || s?.gasReserveUsd === undefined ? null : `Dự trữ phí: ${usd(s.gasReserveUsd, '', 2).text}`));

  const gasReady = s?.gasReady ?? null;
  const gas: Value =
    gasReady === true
      ? value('Đủ phí', 'good', null, gasHint ?? undefined)
      : gasReady === false
        ? value('Thiếu phí', 'bad', gasHint ?? 'chưa đủ phí mạng', gasHint ?? undefined)
        : v4?.estGasUsd !== null && v4?.estGasUsd !== undefined && v4?.maxGasUsd !== null && v4?.maxGasUsd !== undefined
          ? value(
              v4.estGasUsd <= v4.maxGasUsd ? `Đủ phí ($${v4.estGasUsd.toFixed(3)})` : `Phí mạng cao ($${v4.estGasUsd.toFixed(3)})`,
              v4.estGasUsd <= v4.maxGasUsd ? 'good' : 'bad',
              null,
              `Trần phí mạng $${v4.maxGasUsd}`
            )
          : v3Armor
            ? value(
                v3Armor.gasGuardOk ? `Đủ phí ($${v3Armor.estGasUsd.toFixed(3)})` : `Phí mạng cao ($${v3Armor.estGasUsd.toFixed(3)})`,
                v3Armor.gasGuardOk ? 'good' : 'bad',
                null,
                `Trần phí mạng $${v3Armor.maxGasUsd}`
              )
            : value('—', 'none', 'chưa tính được phí mạng');

  const equity = usd(pf?.equityUsd ?? s?.equityUsd ?? null, 'chưa có báo cáo lượt chạy', 2);
  const rawRisk = s?.riskState && s.riskState !== 'UNKNOWN' ? s.riskState : null;
  const risk = rawRisk
    ? value(rawRisk, 'none', null)
    : v4
      ? value(
          v4.regime === 'BEAR_SHIELD' || v4.regime === 'VOL_EXPANSION'
            ? 'Phòng thủ — giữ tiền mặt'
            : `${regimeShort(v4.regime)} · ${v4.dwellBars} nến`,
          v4.regime === 'TREND_UP' ? 'good' : v4.regime === 'BEAR_SHIELD' ? 'bad' : 'warn',
          null,
          'Trạng thái bảo vệ vốn'
        )
      : v3Armor
        ? value(
            v3Armor.bearImpulseBlocked
              ? 'Phòng thủ — giữ tiền mặt'
              : v3Armor.macroCashShieldUp
                ? 'Xu hướng tăng · Sẵn sàng'
                : 'Phòng thủ — giữ tiền mặt',
            v3Armor.macroCashShieldUp && !v3Armor.bearImpulseBlocked ? 'good' : 'warn',
            null,
            'Trạng thái bảo vệ vốn'
          )
        : value('—', 'none', 'chưa có trạng thái rủi ro');

  const tier = s?.tier
    ? value(s.tier, 'none')
    : v4?.sizing.finalSizePct !== null && v4?.sizing.finalSizePct !== undefined
      ? value(
          `Tự động · ${v4.sizing.finalSizePct.toFixed(1)}%`,
          'none',
          null,
          `Tỷ trọng thực tế cho tín hiệu hiện tại (dao động mục tiêu ${v4.sizing.targetVolPct}%/năm) — không phải trần cỡ lệnh AUTO ở Cài đặt`
        )
      : v3Meta?.capitalTier
        ? value(
            `${v3Meta.capitalTier}${v3Meta.effectiveOrderSizePct !== undefined ? ` · ${v3Meta.effectiveOrderSizePct.toFixed(0)}%` : ''}`,
            'none',
            null,
            'Bậc vốn tự thích ứng'
          )
        : value('—', 'none', 'chưa đọc được thông tin ví');

  const mode = modeValue(pf?.mode ?? s?.mode);
  const rawCb = s?.circuitBreaker && s.circuitBreaker !== 'UNKNOWN' ? s.circuitBreaker : null;
  const cbText =
    rawCb ??
    (v4?.sizing.ddHeatMult !== null && v4?.sizing.ddHeatMult !== undefined
      ? `Hệ số ×${v4.sizing.ddHeatMult.toFixed(2)}`
      : v3Armor
        ? v3Armor.circuitBreakerOk
          ? `Sẵn sàng (${v3Armor.consecSl}/${v3Armor.maxConsecSl} lần cắt lỗ)`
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
  const rpcLabelText =
    activeRpcLabel === null || activeRpcLabel === ''
      ? '—'
      : activeRpcLabel === 'primary'
        ? 'Chính'
        : activeRpcLabel === 'fallback_1'
          ? 'Dự phòng 1'
          : activeRpcLabel === 'fallback_2'
            ? 'Dự phòng 2'
            : activeRpcLabel === 'offline'
              ? 'Mất kết nối'
              : 'Đang dùng';
  const rpcValue: Value =
    activeRpcLabel === null || activeRpcLabel === ''
      ? value('—', 'none', rpc?.note ?? 'chưa đọc được trạng thái RPC')
      : value(
          `${rpcLabelText}${activeRpcLat !== null && activeRpcLat !== undefined && Number.isFinite(activeRpcLat) ? ` · ${Math.round(activeRpcLat)} ms` : ''}`,
          activeRpcLabel === 'offline' ? 'bad' : activeRpcLabel === 'primary' ? 'good' : 'warn',
          null,
          rpc?.note ?? undefined
        );

  const toneCls = (v: Value): string =>
    v.tone === 'bad' ? 'bad-text' : v.tone === 'warn' ? 'warn-text' : v.tone === 'good' ? 'ok-text' : '';

  return (
    <section className="pro-subsection" aria-label="Tài khoản và rủi ro">
      <div className="flex items-center justify-between gap-2 min-w-0">
        <h2 className="lbl m-0">Tài khoản &amp; rủi ro</h2>
        <Btn
          small
          onClick={onRefresh}
          disabled={status.loading || health.loading}
          title={status.loading ? 'đang đọc lại trạng thái…' : 'Đọc lại trạng thái ngay bây giờ'}
          ariaLabel="Đọc lại trạng thái ngay bây giờ"
        >
          {status.loading ? 'Đang đọc…' : 'Đọc lại'}
        </Btn>
      </div>

      {s === null && status.loading ? (
        <Skeleton rows={4} label="đang tải trạng thái…" />
      ) : (
        <div className="kv-list">
          <div className="kv-row" title={mode.title ?? mode.reason ?? undefined}>
            <span className="kv-k">Chế độ</span>
            <span className={`kv-v ${toneCls(mode)}`}>{mode.text}</span>
          </div>
          <div className="kv-row" title={equity.reason ?? undefined}>
            <span className="kv-k">Tài sản (thử nghiệm)</span>
            <span className={`kv-v ${toneCls(equity)}`}>{equity.text}</span>
          </div>
          <div className="kv-row" title={tier.reason ?? undefined}>
            <span className="kv-k">Tỷ trọng vốn (hiện tại)</span>
            <span className="kv-v">{tier.text}</span>
          </div>
          <div className="kv-row">
            <span className="kv-k">Cầu dao an toàn</span>
            <span className="kv-v">{cbText}</span>
          </div>
          <div
            className="kv-row"
            title={
              s?.halted === true
                ? 'Dừng khẩn cấp đang bật'
                : s?.halted === false
                  ? 'Dừng khẩn cấp đang tắt'
                  : 'chưa đọc được trạng thái dừng khẩn cấp'
            }
          >
            <span className="kv-k">Dừng khẩn cấp</span>
            <span className={`kv-v ${s?.halted === true ? 'bad-text' : s?.halted === false ? 'ok-text' : ''}`}>
              {s?.halted === true ? 'Đang dừng khẩn cấp' : s?.halted === false ? 'Sẵn sàng' : '—'}
            </span>
          </div>
          <div className="kv-row" title={gasHint ?? gas.reason ?? undefined}>
            <span className="kv-k">Phí mạng</span>
            <span className={`kv-v ${toneCls(gas)}`}>{gas.text}</span>
          </div>
          <div className="kv-row" title={risk.reason ?? undefined}>
            <span className="kv-k">Rủi ro</span>
            <span className={`kv-v ${toneCls(risk)}`}>{risk.text}</span>
          </div>
          <div className="kv-row" title={rpcValue.title ?? rpcValue.reason ?? undefined}>
            <span className="kv-k">Kết nối RPC</span>
            <span className={`kv-v ${toneCls(rpcValue)}`}>{rpcValue.text}</span>
          </div>
        </div>
      )}

      <details className="details-disclosure">
        <summary>Ví, kết nối &amp; chẩn đoán</summary>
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
            <p className="s m-0">Vốn triển khai: {usd(s.deployableUsd, '', 2).text} · Luồng lệnh: {s.routing}</p>
          ) : null}
          <p className="s m-0 flex items-center gap-1.5 flex-wrap">
            <span className={`w-1.5 h-1.5 rounded-full ${h?.ok ? 'bg-[var(--color-trading-green)]' : 'bg-[var(--color-warning-amber)]'}`} />
            <span>{h === null ? 'Đang kiểm tra kết nối…' : `Kết nối ổn định · ${(h.uptimeMs / 1000).toFixed(1)}s`}</span>
          </p>
          <a className="text-[13px]" href="#status">Xem chẩn đoán hệ thống chi tiết →</a>
        </div>
      </details>
    </section>
  );
}
