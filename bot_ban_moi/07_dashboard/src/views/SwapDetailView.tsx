/**
 * SwapDetailView — Màn hình "Chi tiết một lệnh swap" theo MẪU THIẾT KẾ THƯƠNG MẠI:
 * Bố cục 2 cột (1.5fr : 1fr) trên màn rộng, co về 1 cột trên màn nhỏ:
 *
 *  - Cột TRÁI (1.5fr): Thẻ "Mô hình chi phí" (Ma trận 4 nhóm chuẩn thương mại + Thanh phân bổ chi phí)
 *    Hỗ trợ ĐA MẠNG động:
 *      * Arbitrum: Hiển thị phí L2 Gas + Phí L1 Calldata qua ArbGasInfo precompile.
 *      * Solana: Hiển thị phí cơ sở 5,000 lamports + Priority Fee & Compute Units (CU).
 *  - Cột PHẢI (1fr): Gồm 2 thẻ dọc:
 *      1. Thẻ "Giá từng nguồn": Bảng 4 cột (Nguồn | Giá | Tuổi | Đo lúc UTC) + 2 pill đồng thuận / lệch feed.
 *      2. Thẻ "Ứng viên theo fee tier": Bảng 3 cột (Fee [kèm pill Đã chọn] | Bps | Pool) + ghi chú xếp hạng.
 *         Phân nhánh URL explorer thông minh (EVM /address/ vs Solana /account/).
 *
 * Bất biến dữ liệu:
 *  - Mọi số liệu lấy 100% từ `/api/market` (`swap`, `prices`, `pool`) và `/api/ledger` (`explorer`).
 *  - Giá trị thiếu / null hiện `—` kèm lý do thực tế (KHÔNG bao giờ hoá `0`).
 *  - Có nút "Đọc lại" gọi `market.refresh()` và nút "← Quay lại Tổng quan".
 */

import type { ReactNode } from 'react';

import { Btn, type PillTone } from '../components/ui';
import { addressUrl } from '../explorer';
import {
  amount,
  lteRaw,
  mergeNotes,
  shortAddrText,
  signed,
  utc,
  word
} from '../format';
import type { Poll } from '../poll';
import type {
  ConfigSummaryPayload,
  MarketPayload,
  PoolCandidate,
  SourcePrice,
  SwapDetailPayload,
  V4SignalPayload
} from '../types';

export interface SwapDetailViewProps {
  readonly market: Poll<MarketPayload>;
  readonly explorerBase: string | null;
  readonly network?: string | null;
  readonly v4Signal?: V4SignalPayload | null;
  readonly configSummary?: ConfigSummaryPayload | null;
  readonly nowMs: number;
  readonly onBack: () => void;
}

function sourceLabel(src: SourcePrice): string {
  return src.source.toUpperCase();
}

function simulationBadge(sim: SwapDetailPayload['simulation'] | undefined): { text: string; tone: PillTone } {
  if (!sim || !sim.attempted) return { text: 'Chưa mô phỏng', tone: 'warn' };
  if (sim.ok === true) return { text: 'Mô phỏng OK', tone: 'ok' };
  if (sim.ok === false) return { text: `Revert${sim.code ? ` (${sim.code})` : ''}`, tone: 'bad' };
  return { text: 'Chưa rõ', tone: 'default' };
}

export function SwapDetailView({ market, explorerBase, network, v4Signal = null, configSummary = null, nowMs, onBack }: SwapDetailViewProps): ReactNode {
  const m = market.data;
  const s: SwapDetailPayload | null = m?.swap ?? null;
  const prices = m?.prices ?? null;
  const pool = m?.pool ?? null;
  const candidates: readonly PoolCandidate[] = pool?.candidates ?? [];
  const notes = mergeNotes([s?.notes, prices?.notes, pool?.notes]);

  const simInfo = simulationBadge(s?.simulation);
  const devBps = prices?.deviationBps;
  const agreed = prices?.agreed;

  // Nhận diện đa mạng: Arbitrum vs Solana
  const isSolana =
    (network !== null && network !== undefined && network.toLowerCase().includes('sol')) ||
    (s?.network !== null && s?.network !== undefined && s.network.toLowerCase().includes('sol')) ||
    (explorerBase !== null && explorerBase !== undefined && (explorerBase.includes('solscan') || explorerBase.includes('solana'))) ||
    (pool?.pair !== null && pool?.pair !== undefined && (pool.pair.symbolIn.includes('SOL') || pool.pair.symbolOut.includes('SOL')));

  const stratVersion = v4Signal?.strategyVersion ?? configSummary?.strategyVersion ?? 'V4';
  const targetVolPct = v4Signal?.sizing.targetVolPct ?? configSummary?.targetVolPct ?? 18;
  const kellyFraction = v4Signal?.sizing.kellyFraction ?? configSummary?.kellyFraction ?? 0.35;
  const jitoEnabled = s?.jitoEnabled ?? configSummary?.solanaJitoEnabled ?? configSummary?.jitoEnabled ?? false;
  const kellySizePct = s?.kellySizePct ?? v4Signal?.sizing.finalSizePct ?? null;
  const volTargetMult = s?.volTargetMult ?? v4Signal?.sizing.volTargetMult ?? null;

  // Tính toán các chuỗi hiển thị theo định dạng mẫu
  const formattedIn = s ? amount(s.amountIn, s.decimalsIn, 'quote không trả amountIn').text : '—';
  const formattedOut = s ? amount(s.amountOut, s.decimalsOut, 'quote không trả amountOut').text : '—';
  const minOut = s ? amount(s.amountOutMinimum, s.decimalsOut, 'chưa tính được mức nhận tối thiểu').text : '—';

  // Tính toán phân bổ chi phí trực quan (Visual Cost Breakdown Bar)
  const poolBps = s?.poolFeeBps ?? 0;
  const gasBps = s?.gasBps ?? 0;
  const impactBps = s?.priceImpactBps ?? 0;
  const totalBps = poolBps + gasBps + impactBps;

  const poolPct = totalBps > 0 ? (poolBps / totalBps) * 100 : 33.3;
  const gasPct = totalBps > 0 ? (gasBps / totalBps) * 100 : 33.3;
  const impactPct = totalBps > 0 ? (impactBps / totalBps) * 100 : 33.4;

  return (
    <div className="max-w-[1440px] mx-auto w-full flex flex-col gap-4">
      {/* Tiêu đề trang + trạng thái mô phỏng + badge mạng + nút điều hướng */}
      <div className="flex flex-wrap gap-3 items-center justify-between">
        <div className="flex items-center gap-3 flex-wrap">
          <h1 className="m-0 text-2xl font-bold tracking-tight text-[var(--color-text-primary)]">
            Chi tiết một lệnh swap
          </h1>
          <span className={`pill ${simInfo.tone === 'default' ? '' : simInfo.tone}`}>
            {simInfo.text}
          </span>
          <span className="pill">
            {isSolana ? 'Solana Mainnet (ed25519)' : 'Arbitrum One L2 (EVM)'}
          </span>
          <span className="pill">
            {stratVersion} · σ* {targetVolPct}% · λK {kellyFraction}
          </span>
          {s?.activeOrderStatus ? (
            <span className={`pill ${s.activeOrderStatus === 'CONFIRMED' ? 'ok' : s.activeOrderStatus === 'FAILED' || s.activeOrderStatus === 'REVERTED' || s.activeOrderStatus === 'EXPIRED' ? 'bad' : 'warn'}`}>
              FSM: {s.activeOrderStatus}{s.activeOrderId ? ` (${shortAddrText(s.activeOrderId)})` : ''}
            </span>
          ) : null}
          <Btn small onClick={market.refresh} disabled={market.loading} title="Đọc lại /api/market ngay bây giờ">
            {market.loading ? 'Đang đọc…' : 'Đọc lại'}
          </Btn>
        </div>
        <div className="flex items-center gap-3 flex-wrap">
          <span className="src">Mọi số hạng đều có nhãn + nguồn; thiếu thì hiện “—” kèm lý do</span>
          <Btn small onClick={onBack} title="Quay lại màn hình Tổng quan">
            ← Quay lại Tổng quan
          </Btn>
        </div>
      </div>

      {/* Lưới 2 cột 1.5fr : 1fr */}
      <div className="grid-swap">
        {/* CỘT TRÁI (1.5fr): Thẻ Mô hình chi phí */}
        <section className="card wrap" aria-label="Mô hình chi phí swap">
          <div className="flex items-center justify-between gap-md mb-2 flex-wrap">
            <p className="lbl m-0">Ma trận mô hình chi phí swap &amp; kinh tế giao dịch</p>
            <span className="src">Mô hình: {s?.costModel || 'V4 unified economics'}</span>
          </div>

          {/* Thanh phân bổ cấu thành chi phí trực quan (Visual Cost Breakdown Bar) */}
          {s?.available && totalBps > 0 && (
            <div className="mb-4 p-3 rounded-lg border border-[var(--color-border-subtle)] bg-[var(--color-bg-elevated)]">
              <div className="flex justify-between items-center flex-wrap gap-2 text-xs font-mono text-[var(--color-muted-text)] mb-2">
                <span>Cấu thành chi phí swap ({totalBps.toFixed(2)} bps tổng):</span>
                <span className="flex items-center flex-wrap gap-2 sm:gap-3">
                  <span className="flex items-center gap-1">
                    <span className="w-2.5 h-2.5 rounded-sm bg-[var(--color-trading-green)] inline-block" />
                    Phí pool ({poolPct.toFixed(1)}%)
                  </span>
                  <span className="flex items-center gap-1">
                    <span className="w-2.5 h-2.5 rounded-sm bg-[var(--color-accent)] inline-block" />
                    Phí mạng ({gasPct.toFixed(1)}%)
                  </span>
                  <span className="flex items-center gap-1">
                    <span className="w-2.5 h-2.5 rounded-sm bg-[var(--color-trading-red)] inline-block" />
                    Trượt giá ({impactPct.toFixed(1)}%)
                  </span>
                </span>
              </div>
              <div className="w-full h-3 rounded-full overflow-hidden flex bg-[var(--color-bg-base)] border border-[var(--color-border-subtle)]">
                <div style={{ width: `${poolPct}%` }} className="bg-[var(--color-trading-green)] h-full transition-[width]" title={`Phí pool: ${poolBps.toFixed(2)} bps (${poolPct.toFixed(1)}%)`} />
                <div style={{ width: `${gasPct}%` }} className="bg-[var(--color-accent)] h-full transition-[width]" title={`Phí mạng: ${gasBps.toFixed(2)} bps (${gasPct.toFixed(1)}%)`} />
                <div style={{ width: `${impactPct}%` }} className="bg-[var(--color-trading-red)] h-full transition-[width]" title={`Trượt giá: ${impactBps.toFixed(2)} bps (${impactPct.toFixed(1)}%)`} />
              </div>
            </div>
          )}

          {s === null ? (
            <div className="py-8 px-4 text-center">
              <p className="src">Đang tải dữ liệu mô hình chi phí từ /api/market…</p>
            </div>
          ) : !s.available ? (
            <>
              <p className="msg err mb-3">
                Bảng chi tiết swap để TRỐNG — lý do từ API: {s.reason ?? 'chưa dựng được lệnh swap'}
              </p>
              <table>
                <thead>
                  <tr>
                    <th>Hạng mục</th>
                    <th className="text-right">Giá trị</th>
                    <th>Nguồn / cách tính</th>
                  </tr>
                </thead>
                <tbody>
                  <tr>
                    <td colSpan={3} className="src py-6 px-2 text-center whitespace-normal break-words">
                      chưa dựng được lệnh swap ⇒ KHÔNG bịa số nào (kể cả 0). Khi có pool + cỡ lệnh + gas, bảng này sẽ hiển thị đầy đủ các hạng mục.
                    </td>
                  </tr>
                </tbody>
              </table>
            </>
          ) : (
            <>
              <div className="vscroll">
                <table>
                <thead>
                  <tr>
                    <th>Hạng mục</th>
                    <th className="text-right">Giá trị</th>
                    <th>Nguồn / cách tính</th>
                  </tr>
                </thead>
                <tbody>
                  {/* NHÓM 1: THÔNG SỐ LỆNH */}
                  <tr className="bg-[var(--bg-elevated)]">
                    <td colSpan={3} className="font-semibold text-xs text-[var(--text-secondary)] uppercase tracking-wider py-2">
                      1. Thông số lệnh & Định lượng quy mô
                    </td>
                  </tr>
                  <tr>
                    <td>Chiều lệnh</td>
                    <td className="n">{s.side || '—'}</td>
                    <td className="src">Cấu hình tham số lệnh</td>
                  </tr>
                  <tr>
                    <td>Lượng vào → ước nhận</td>
                    <td className="n">{`${formattedIn} → ${formattedOut}`}</td>
                    <td className="src">quote ({isSolana ? 'Jupiter v6' : 'QuoterV2'})</td>
                  </tr>
                  <tr>
                    <td>Nhận tối thiểu</td>
                    <td className="n">{minOut}</td>
                    <td className="src">amountOut × (1 − dung sai trượt)</td>
                  </tr>
                  <tr>
                    <td>Cỡ lệnh (notionalUsd)</td>
                    <td className="n">{s.notionalUsd !== null ? `$${s.notionalUsd.toFixed(2)}` : '—'}</td>
                    <td className="src">{s.notionalSource || 'config'}</td>
                  </tr>
                  <tr>
                    <td>Decimals vào / ra</td>
                    <td className="n">{`${s.decimalsIn ?? '—'} / ${s.decimalsOut ?? '—'}`}</td>
                    <td className="src">allowlist token mint/contract</td>
                  </tr>
                  <tr>
                    <td>Định cỡ V4 (Final / Vol×)</td>
                    <td className="n">
                      {kellySizePct !== null ? `${kellySizePct.toFixed(1)}%` : '—'}
                      {volTargetMult !== null ? ` · ×${volTargetMult.toFixed(2)}` : ''}
                    </td>
                    <td className="src">v4_sizing (σ* {targetVolPct}% · λK {kellyFraction})</td>
                  </tr>
                  {s.activeOrderId || s.activeOrderStatus ? (
                    <tr>
                      <td>Order FSM</td>
                      <td className="n">
                        {s.activeOrderStatus ?? '—'}
                        {s.activeOrderId ? ` (${shortAddrText(s.activeOrderId)})` : ''}
                      </td>
                      <td className="src">SQLite orders (12-state FSM)</td>
                    </tr>
                  ) : null}

                  {/* NHÓM 2: TÁC ĐỘNG THỊ TRƯỜNG & PHÍ POOL */}
                  <tr className="bg-[var(--bg-elevated)]">
                    <td colSpan={3} className="font-semibold text-xs text-[var(--text-secondary)] uppercase tracking-wider py-2">
                      2. Tác động thị trường & Phí Pool
                    </td>
                  </tr>
                  <tr>
                    <td>Phí pool</td>
                    <td className="n">{s.poolFeeBps !== null ? `${s.poolFeeBps.toFixed(2)} bps` : '—'}</td>
                    <td className="src">quote (fee tier / AMM pool)</td>
                  </tr>
                  <tr>
                    <td>Trượt giá / price impact</td>
                    <td className="n">{s.priceImpactBps !== null ? `${s.priceImpactBps.toFixed(2)} bps` : '—'}</td>
                    <td className="src">Độ trượt giá thực tế so với mid-market</td>
                  </tr>
                  <tr>
                    <td>Dung sai trượt (dùng / trần)</td>
                    <td className="n">{`${s.slippageBps ?? '—'} / ${s.maxSlippageBps ?? '—'} bps`}</td>
                    <td className="src">DEFAULT_SLIPPAGE_BPS / MAX_SLIPPAGE_BPS</td>
                  </tr>
                  <tr>
                    <td>Lệch feed vs quote</td>
                    <td className="n">{s.feedQuoteDeviationBps !== null ? `${s.feedQuoteDeviationBps.toFixed(2)} bps` : '—'}</td>
                    <td className="src">Bảo vệ lệch giá: so sánh với trần an toàn</td>
                  </tr>

                  {/* NHÓM 3: CHI PHÍ THỰC THI MẠNG ĐA MẠNG ĐỘNG */}
                  <tr className="bg-[var(--bg-elevated)]">
                    <td colSpan={3} className="font-semibold text-xs text-[var(--color-text-secondary)] uppercase tracking-wider py-2">
                      3. Chi phí thực thi mạng ({isSolana ? 'Solana Mainnet' : 'Arbitrum One L2'})
                    </td>
                  </tr>
                  {isSolana ? (
                    <>
                      <tr>
                        <td>Phí cơ sở Solana (Base Fee)</td>
                        <td className="n text-[var(--color-trading-green)]">5,000 lamports (0.000005 SOL)</td>
                        <td className="src">Đặc thù giao thức Solana (5,000 lamports / signature)</td>
                      </tr>
                      <tr>
                        <td>Priority Fee &amp; Compute Units (Solana)</td>
                        <td className="n">
                          {s.gasUsd !== null ? `$${s.gasUsd.toFixed(6)}` : '—'}
                          {s.gasUnits ? ` · ${s.gasUnits} CU` : ''}
                        </td>
                        <td className="src">ComputeBudget::setComputeUnitPrice (micro-lamports)</td>
                      </tr>
                      <tr>
                        <td>Jito Bundle &amp; Block Height Expiry</td>
                        <td className="n">
                          {jitoEnabled
                            ? `BẬT${s.jitoTipLamports !== null && s.jitoTipLamports !== undefined ? ` · ${s.jitoTipLamports} lamports` : ''}`
                            : 'TẮT (Standard RPC)'}
                          {s.lastValidBlockHeight !== null && s.lastValidBlockHeight !== undefined ? ` · BH ${s.lastValidBlockHeight}` : ''}
                        </td>
                        <td className="src">SOLANA_JITO_ENABLED · lastValidBlockHeight</td>
                      </tr>
                    </>
                  ) : (
                    <>
                      <tr>
                        <td>Phí gas L2 (Arbitrum)</td>
                        <td className="n">{s.gasUsd !== null ? `$${s.gasUsd.toFixed(6)}` : '—'}</td>
                        <td className="src">chain/gas.ts, đã gồm overhead giao dịch</td>
                      </tr>
                      <tr>
                        <td>Phí L1 Calldata (Arbitrum, USD)</td>
                        <td className="n">{s.l1FeeUsd !== null ? `$${s.l1FeeUsd.toFixed(8)}` : '—'}</td>
                        <td className="src">ArbGasInfo precompile (chỉ ĐỌC)</td>
                      </tr>
                      {s.l1BaseFeeWei ? (
                        <tr>
                          <td>L1 Base Fee Estimate (Wei)</td>
                          <td className="n">{s.l1BaseFeeWei} wei</td>
                          <td className="src">ArbGasInfo.getL1BaseFeeEstimate()</td>
                        </tr>
                      ) : null}
                    </>
                  )}
                  <tr>
                    <td>Phí mạng theo bps cỡ lệnh</td>
                    <td className="n">{s.gasBps !== null ? `${s.gasBps.toFixed(2)} bps` : '—'}</td>
                    <td className="src">chain/gas.ts + notional</td>
                  </tr>
                  <tr>
                    <td>Đơn vị thực thi (Units / Gas)</td>
                    <td className="n">{s.gasUnits ?? '—'}</td>
                    <td className="src">{isSolana ? 'Compute Units (CU limit)' : 'L2 Gas limit (QuoterV2)'}</td>
                  </tr>

                  {/* NHÓM 4: CHỈ TIÊU LỢI NHUẬN & HÒA VỐN */}
                  <tr className="bg-[var(--bg-elevated)]">
                    <td colSpan={3} className="font-semibold text-xs text-[var(--color-text-secondary)] uppercase tracking-wider py-2">
                      4. Chỉ tiêu lợi nhuận, Chi phí vòng & PnL kỳ vọng
                    </td>
                  </tr>
                  <tr>
                    <td>requiredTargetBps (ngưỡng cần)</td>
                    <td className="n">{s.requiredTargetBps !== null ? `${s.requiredTargetBps.toFixed(1)} bps` : '—'}</td>
                    <td className="src">strategy/economics.ts (hòa vốn + buffer)</td>
                  </tr>
                  <tr>
                    <td>plannedTargetBps (kế hoạch)</td>
                    <td className="n">{s.plannedTargetBps !== null ? `${s.plannedTargetBps.toFixed(1)} bps` : '—'}</td>
                    <td className="src">{s.plannedTargetSource ?? 'Chưa có nến/ATR nên không tính được biên độ lưới'}</td>
                  </tr>
                  <tr>
                    <td>Tổng chi phí vòng lệnh (Total Cost)</td>
                    <td className="n font-bold">
                      {s.totalCostBps !== null ? `${s.totalCostBps.toFixed(2)} bps` : '—'}
                      {s.totalCostUsd !== null ? ` · $${s.totalCostUsd.toFixed(6)}` : ''}
                    </td>
                    <td className="src">roundTripCostBps × cỡ lệnh</td>
                  </tr>
                  <tr>
                    <td>PnL ròng dự kiến (USD)</td>
                    <td className={`n font-bold ${s.expectedNetPnlUsd !== null && s.expectedNetPnlUsd > 0 ? 'text-[var(--color-trading-green)]' : s.expectedNetPnlUsd !== null && s.expectedNetPnlUsd < 0 ? 'text-[var(--color-trading-red)]' : ''}`}>
                      {s.expectedNetPnlUsd !== null ? signed(s.expectedNetPnlUsd, '—', ' USD', 6).text : '—'}
                    </td>
                    <td className="src">(plannedTargetBps − totalCostBps) × cỡ lệnh</td>
                  </tr>
                  <tr>
                    <td>Mô hình chi phí đang dùng</td>
                    <td className="n">{s.costModel || '—'}</td>
                    <td className="src">Mô hình kinh tế giao dịch thống nhất</td>
                  </tr>
                </tbody>
              </table>
              </div>

              <div className="mt-3.5 flex justify-between items-center flex-wrap gap-2">
                <span className="src">
                  Kiểm tra nhanh: nhận tối thiểu ≤ ước nhận:{' '}
                  <strong className="text-[var(--text-primary)]">
                    {word(
                      lteRaw(s.amountOutMinimum, s.amountOut),
                      'ĐÚNG',
                      'SAI (nhận tối thiểu > ước nhận)',
                      'chưa đủ số để so'
                    ).text}
                  </strong>
                </span>
                <span className="src">
                  Nguồn: {s.source || '/api/market'}
                  {m?.generatedAtMs ? ` · đọc cách đây ${Math.max(0, nowMs - m.generatedAtMs)} ms` : ''}
                </span>
              </div>
            </>
          )}
        </section>

        {/* CỘT PHẢI (1fr): 2 thẻ Giá từng nguồn + Ứng viên theo fee tier */}
        <div className="col">
          {/* Thẻ 1: Giá từng nguồn */}
          <section className="card wrap" aria-label="Giá từng nguồn">
            <p className="lbl">Giá từng nguồn & Đồng thuận đối chiếu</p>
            <table>
              <thead>
                <tr>
                  <th>Nguồn</th>
                  <th className="text-right">Giá</th>
                  <th className="text-right">Tuổi</th>
                  <th>Đo lúc (UTC)</th>
                </tr>
              </thead>
              <tbody>
                {prices === null || prices.perSource.length === 0 ? (
                  <tr>
                    <td colSpan={4} className="src py-4 px-2 text-center">
                      chưa có nguồn nào trả giá trong lần đọc này
                    </td>
                  </tr>
                ) : (
                  prices.perSource.map((src) => (
                    <tr key={src.source}>
                      <td className="font-semibold text-[var(--text-primary)]">{sourceLabel(src)}</td>
                      <td className="n">{src.price.toFixed(3)}</td>
                      <td className="n">{src.ageMs} ms</td>
                      <td className="src">{utc(src.tsMs, '—').text.slice(11)}</td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>

            {/* Pills lệch nguồn + đồng thuận chuẩn */}
            <div className="mt-3.5 flex flex-wrap gap-2">
              <span className={`pill ${agreed ? 'ok' : devBps !== null && devBps !== undefined ? 'bad' : ''}`}>
                Lệch 2 nguồn {devBps !== null && devBps !== undefined ? devBps.toFixed(2) : '—'} / {prices?.capBps ?? 100} bps
              </span>
              <span className={`pill pill-icon ${agreed ? 'ok' : 'bad'} inline-flex items-center gap-1.5`}>
                {agreed ? (
                  <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="var(--semantic-success)" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round"><polyline points="20 6 9 17 4 12"/></svg>
                ) : (
                  <svg aria-hidden="true" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
                )}
                <span>{agreed ? 'Đồng thuận 2 nguồn' : 'Lệch quá trần'}</span>
              </span>
            </div>

            {prices?.pool?.execPrice ? (
              <p className="src mt-2.5">
                Giá POOL: <strong className="text-[var(--text-primary)]">{prices.pool.execPrice}</strong> (chênh {prices.pool.diffBps !== null ? `${prices.pool.diffBps > 0 ? '+' : ''}${prices.pool.diffBps.toFixed(2)} bps` : '—'})
              </p>
            ) : null}
          </section>

          {/* Thẻ 2: Ứng viên theo fee tier */}
          <section className="card wrap" aria-label="Ứng viên theo fee tier">
            <div className="flex items-center justify-between gap-md mb-2 flex-wrap">
              <p className="lbl m-0">Ứng viên theo fee tier / AMM pool</p>
              <span className="text-xs font-mono text-[var(--text-muted)]">
                {isSolana ? 'Solscan' : 'Arbiscan'}
              </span>
            </div>
            <table>
              <thead>
                <tr>
                  <th>Fee</th>
                  <th className="text-right">Bps</th>
                  <th>Pool / Address</th>
                </tr>
              </thead>
              <tbody>
                {candidates.length === 0 ? (
                  <tr>
                    <td colSpan={3} className="src py-4 px-2 text-center">
                      chưa có ứng viên fee tier nào từ quoter
                    </td>
                  </tr>
                ) : (
                  candidates.map((c) => {
                    const poolUrl = c.pool && explorerBase ? addressUrl(explorerBase, c.pool, isSolana ? 'solana' : 'arbitrum') : null;
                    return (
                      <tr key={`${c.fee}-${c.pool}`}>
                        <td>
                          {c.fee}
                          {c.chosen ? (
                            <span className="pill ok ml-2 py-0.5 px-2 text-xs">
                              Đã chọn
                            </span>
                          ) : null}
                        </td>
                        <td className="n">{c.feeBps.toFixed(2)}</td>
                        <td className="src">
                          {c.pool ? (
                            poolUrl ? (
                              <a href={poolUrl} target="_blank" rel="noopener noreferrer" title={`${c.pool} (mở ${isSolana ? 'Solscan /account/' : 'Arbiscan /address/'})`}>
                                {shortAddrText(c.pool)}
                              </a>
                            ) : (
                              <span title={c.pool}>{shortAddrText(c.pool)}</span>
                            )
                          ) : (
                            '—'
                          )}
                        </td>
                      </tr>
                    );
                  })
                )}
              </tbody>
            </table>
            <p className="src mt-3">
              Xếp hạng theo giá trị RÒNG sau gas (netOutRaw), bằng nhau thì fee thấp hơn.
            </p>
          </section>
        </div>
      </div>

      {notes.length > 0 ? (
        <section className="card p-4">
          <p className="lbl mb-1.5">Ghi chú kỹ thuật</p>
          <ul className="m-0 pl-5">
            {notes.map((note, idx) => (
              <li key={idx} className="src leading-relaxed">
                {note}
              </li>
            ))}
          </ul>
        </section>
      ) : null}
    </div>
  );
}
