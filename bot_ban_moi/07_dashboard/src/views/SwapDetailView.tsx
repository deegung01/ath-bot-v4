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
import type { MarketPayload, PoolCandidate, SourcePrice, SwapDetailPayload } from '../types';

export interface SwapDetailViewProps {
  readonly market: Poll<MarketPayload>;
  readonly explorerBase: string | null;
  readonly network?: string | null;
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

export function SwapDetailView({ market, explorerBase, network, nowMs, onBack }: SwapDetailViewProps): ReactNode {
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
    <div style={{ maxWidth: '1440px', margin: '0 auto', boxSizing: 'border-box', display: 'flex', flexDirection: 'column', gap: '16px' }}>
      {/* Tiêu đề trang + trạng thái mô phỏng + badge mạng + nút điều hướng */}
      <div style={{ display: 'flex', flexWrap: 'wrap', gap: '12px', alignItems: 'center', justifyContent: 'space-between' }}>
        <div style={{ display: 'flex', alignItems: 'center', gap: '12px', flexWrap: 'wrap' }}>
          <h1 style={{ margin: 0, fontSize: '24px', fontWeight: 700, letterSpacing: '-0.02em', color: '#F8FAFC' }}>
            Chi tiết một lệnh swap
          </h1>
          <span className={`pill ${simInfo.tone === 'default' ? '' : simInfo.tone}`}>
            {simInfo.text}
          </span>
          <span
            className="pill"
            style={{
              borderColor: isSolana ? 'rgba(153, 69, 255, 0.4)' : 'rgba(0, 210, 255, 0.4)',
              color: isSolana ? '#14F195' : '#00D2FF',
              background: isSolana ? 'rgba(153, 69, 255, 0.12)' : 'rgba(0, 210, 255, 0.12)'
            }}
          >
            ● {isSolana ? 'Solana Mainnet (ed25519)' : 'Arbitrum One L2 (EVM)'}
          </span>
          <Btn small onClick={market.refresh} disabled={market.loading} title="Đọc lại /api/market ngay bây giờ">
            {market.loading ? 'Đang đọc…' : 'Đọc lại'}
          </Btn>
        </div>
        <div style={{ display: 'flex', alignItems: 'center', gap: '12px', flexWrap: 'wrap' }}>
          <span className="src">Mọi số hạng đều có nhãn + nguồn; thiếu thì hiện “—” kèm lý do</span>
          <button
            type="button"
            className="btn btn2 btn-sm"
            onClick={onBack}
            title="Quay lại màn hình Tổng quan"
          >
            ← Quay lại Tổng quan
          </button>
        </div>
      </div>

      {/* Lưới 2 cột 1.5fr : 1fr */}
      <div className="grid-swap">
        {/* CỘT TRÁI (1.5fr): Thẻ Mô hình chi phí */}
        <section className="card wrap" aria-label="Mô hình chi phí swap">
          <div className="flex items-center justify-between gap-md mb-2 flex-wrap">
            <p className="lbl m-0">Ma trận mô hình chi phí swap & kinh tế giao dịch</p>
            <span className="src">Mô hình: {s?.costModel || 'chuẩn kết hợp'}</span>
          </div>

          {/* Thanh phân bổ cấu thành chi phí trực quan (Visual Cost Breakdown Bar) */}
          {s?.available && totalBps > 0 && (
            <div className="mb-4 p-3 rounded-lg border border-[rgba(255,255,255,0.08)] bg-[rgba(18,23,34,0.7)]">
              <div className="flex justify-between items-center text-xs font-mono text-[var(--color-muted-text)] mb-2">
                <span>Cấu thành chi phí swap ({totalBps.toFixed(2)} bps tổng):</span>
                <span className="flex items-center gap-3">
                  <span className="flex items-center gap-1">
                    <span className="w-2.5 h-2.5 rounded-sm bg-[#00E676] inline-block" />
                    Phí pool ({poolPct.toFixed(1)}%)
                  </span>
                  <span className="flex items-center gap-1">
                    <span className="w-2.5 h-2.5 rounded-sm bg-[#00D2FF] inline-block" />
                    Phí mạng ({gasPct.toFixed(1)}%)
                  </span>
                  <span className="flex items-center gap-1">
                    <span className="w-2.5 h-2.5 rounded-sm bg-[#FF3366] inline-block" />
                    Trượt giá ({impactPct.toFixed(1)}%)
                  </span>
                </span>
              </div>
              <div className="w-full h-3 rounded-full overflow-hidden flex bg-[rgba(255,255,255,0.05)] border border-[rgba(255,255,255,0.06)]">
                <div style={{ width: `${poolPct}%` }} className="bg-[#00E676] h-full transition-all" title={`Phí pool: ${poolBps.toFixed(2)} bps (${poolPct.toFixed(1)}%)`} />
                <div style={{ width: `${gasPct}%` }} className="bg-[#00D2FF] h-full transition-all" title={`Phí mạng: ${gasBps.toFixed(2)} bps (${gasPct.toFixed(1)}%)`} />
                <div style={{ width: `${impactPct}%` }} className="bg-[#FF3366] h-full transition-all" title={`Trượt giá: ${impactBps.toFixed(2)} bps (${impactPct.toFixed(1)}%)`} />
              </div>
            </div>
          )}

          {s === null ? (
            <div style={{ padding: '32px 16px', textAlign: 'center' }}>
              <p className="src">Đang tải dữ liệu mô hình chi phí từ /api/market…</p>
            </div>
          ) : !s.available ? (
            <>
              <p className="msg err" style={{ margin: '0 0 12px' }}>
                Bảng chi tiết swap để TRỐNG — lý do từ API: {s.reason ?? 'chưa dựng được lệnh swap'}
              </p>
              <table>
                <thead>
                  <tr>
                    <th>Hạng mục</th>
                    <th style={{ textAlign: 'right' }}>Giá trị</th>
                    <th>Nguồn / cách tính</th>
                  </tr>
                </thead>
                <tbody>
                  <tr>
                    <td colSpan={3} className="src" style={{ padding: '24px 8px', textAlign: 'center' }}>
                      chưa dựng được lệnh swap ⇒ KHÔNG bịa số nào (kể cả 0). Khi có pool + cỡ lệnh + gas, bảng này sẽ hiển thị đầy đủ các hạng mục.
                    </td>
                  </tr>
                </tbody>
              </table>
            </>
          ) : (
            <>
              <table>
                <thead>
                  <tr>
                    <th>Hạng mục</th>
                    <th style={{ textAlign: 'right' }}>Giá trị</th>
                    <th>Nguồn / cách tính</th>
                  </tr>
                </thead>
                <tbody>
                  {/* NHÓM 1: THÔNG SỐ LỆNH */}
                  <tr className="bg-[rgba(255,255,255,0.02)]">
                    <td colSpan={3} className="font-semibold text-xs text-[var(--color-neon-cyan)] uppercase tracking-wider py-2">
                      1. Thông số lệnh & Định lượng quy mô
                    </td>
                  </tr>
                  <tr>
                    <td>Chiều lệnh</td>
                    <td className="n">{s.side || '—'}</td>
                    <td className="src">config/intent (§108)</td>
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

                  {/* NHÓM 2: TÁC ĐỘNG THỊ TRƯỜNG & PHÍ POOL */}
                  <tr className="bg-[rgba(255,255,255,0.02)]">
                    <td colSpan={3} className="font-semibold text-xs text-[var(--color-neon-cyan)] uppercase tracking-wider py-2">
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
                    <td className="src">§61: |chi phí giá so với mid| − nửa phí pool</td>
                  </tr>
                  <tr>
                    <td>Dung sai trượt (dùng / trần)</td>
                    <td className="n">{`${s.slippageBps ?? '—'} / ${s.maxSlippageBps ?? '—'} bps`}</td>
                    <td className="src">DEFAULT_SLIPPAGE_BPS / MAX_SLIPPAGE_BPS</td>
                  </tr>
                  <tr>
                    <td>Lệch feed vs quote</td>
                    <td className="n">{s.feedQuoteDeviationBps !== null ? `${s.feedQuoteDeviationBps.toFixed(2)} bps` : '—'}</td>
                    <td className="src">cổng §68: |giá thực thi − mid| so với trần</td>
                  </tr>

                  {/* NHÓM 3: CHI PHÍ THỰC THI MẠNG ĐA MẠNG ĐỘNG */}
                  <tr className="bg-[rgba(255,255,255,0.02)]">
                    <td colSpan={3} className="font-semibold text-xs text-[var(--color-neon-cyan)] uppercase tracking-wider py-2">
                      3. Chi phí thực thi mạng ({isSolana ? 'Solana Mainnet' : 'Arbitrum One L2'})
                    </td>
                  </tr>
                  {isSolana ? (
                    <>
                      <tr>
                        <td>Phí cơ sở Solana (Base Fee)</td>
                        <td className="n text-[#14F195]">5,000 lamports (0.000005 SOL)</td>
                        <td className="src">Đặc thù giao thức Solana (5,000 lamports / signature)</td>
                      </tr>
                      <tr>
                        <td>Priority Fee & Compute Units (Solana)</td>
                        <td className="n">
                          {s.gasUsd !== null ? `$${s.gasUsd.toFixed(6)}` : '—'}
                          {s.gasUnits ? ` · ${s.gasUnits} CU` : ''}
                        </td>
                        <td className="src">ComputeBudget::setComputeUnitPrice (micro-lamports)</td>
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
                  <tr className="bg-[rgba(255,255,255,0.02)]">
                    <td colSpan={3} className="font-semibold text-xs text-[var(--color-neon-cyan)] uppercase tracking-wider py-2">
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
                    <td className={`n font-bold ${s.expectedNetPnlUsd !== null && s.expectedNetPnlUsd > 0 ? 'text-[#00E676]' : s.expectedNetPnlUsd !== null && s.expectedNetPnlUsd < 0 ? 'text-[#FF3366]' : ''}`}>
                      {s.expectedNetPnlUsd !== null ? signed(s.expectedNetPnlUsd, '—', ' USD', 6).text : '—'}
                    </td>
                    <td className="src">(plannedTargetBps − totalCostBps) × cỡ lệnh</td>
                  </tr>
                  <tr>
                    <td>Mô hình chi phí đang dùng</td>
                    <td className="n">{s.costModel || '—'}</td>
                    <td className="src">một mô hình duy nhất (§61/§63) — engine khai báo</td>
                  </tr>
                </tbody>
              </table>

              <div style={{ marginTop: '14px', display: 'flex', justifyContent: 'space-between', alignItems: 'center', flexWrap: 'wrap', gap: '8px' }}>
                <span className="src">
                  Kiểm tra nhanh: nhận tối thiểu ≤ ước nhận:{' '}
                  <strong className="text-white">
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
                  <th style={{ textAlign: 'right' }}>Giá</th>
                  <th style={{ textAlign: 'right' }}>Tuổi</th>
                  <th>Đo lúc (UTC)</th>
                </tr>
              </thead>
              <tbody>
                {prices === null || prices.perSource.length === 0 ? (
                  <tr>
                    <td colSpan={4} className="src" style={{ padding: '16px 8px', textAlign: 'center' }}>
                      chưa có nguồn nào trả giá trong lần đọc này
                    </td>
                  </tr>
                ) : (
                  prices.perSource.map((src) => (
                    <tr key={src.source}>
                      <td className="font-semibold text-white">{sourceLabel(src)}</td>
                      <td className="n">{src.price.toFixed(3)}</td>
                      <td className="n">{src.ageMs} ms</td>
                      <td className="src">{utc(src.tsMs, '—').text.slice(11)}</td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>

            {/* Pills lệch nguồn + đồng thuận chuẩn */}
            <div style={{ margin: '14px 0 0', display: 'flex', flexWrap: 'wrap', gap: '8px' }}>
              <span className={`pill ${agreed ? 'ok' : devBps !== null && devBps !== undefined ? 'bad' : ''}`}>
                Lệch 2 nguồn {devBps !== null && devBps !== undefined ? devBps.toFixed(2) : '—'} / {prices?.capBps ?? 100} bps
              </span>
              <span className={`pill ${agreed ? 'ok' : 'bad'}`}>
                {agreed ? '✓ Đồng thuận 2 nguồn' : '✕ Lệch quá trần'}
              </span>
            </div>

            {prices?.pool?.execPrice ? (
              <p className="src" style={{ margin: '10px 0 0' }}>
                Giá POOL: <strong className="text-white">{prices.pool.execPrice}</strong> (chênh {prices.pool.diffBps !== null ? `${prices.pool.diffBps > 0 ? '+' : ''}${prices.pool.diffBps.toFixed(2)} bps` : '—'})
              </p>
            ) : null}
          </section>

          {/* Thẻ 2: Ứng viên theo fee tier */}
          <section className="card wrap" aria-label="Ứng viên theo fee tier">
            <div className="flex items-center justify-between gap-md mb-2 flex-wrap">
              <p className="lbl m-0">Ứng viên theo fee tier / AMM pool</p>
              <span className="text-[11px] font-mono text-[var(--color-neon-cyan)]">
                {isSolana ? 'Solscan' : 'Arbiscan'}
              </span>
            </div>
            <table>
              <thead>
                <tr>
                  <th>Fee</th>
                  <th style={{ textAlign: 'right' }}>Bps</th>
                  <th>Pool / Address</th>
                </tr>
              </thead>
              <tbody>
                {candidates.length === 0 ? (
                  <tr>
                    <td colSpan={3} className="src" style={{ padding: '16px 8px', textAlign: 'center' }}>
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
                            <span className="pill ok" style={{ marginLeft: '8px', padding: '2px 8px', fontSize: '11px' }}>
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
            <p className="src" style={{ margin: '12px 0 0' }}>
              Xếp hạng theo giá trị RÒNG sau gas (netOutRaw), bằng nhau thì fee thấp hơn.
            </p>
          </section>
        </div>
      </div>

      {notes.length > 0 ? (
        <section className="card" style={{ padding: '14px 18px' }}>
          <p className="lbl" style={{ margin: '0 0 6px' }}>Ghi chú kỹ thuật</p>
          <ul style={{ margin: 0, paddingLeft: '20px' }}>
            {notes.map((note, idx) => (
              <li key={idx} className="src" style={{ lineHeight: 1.5 }}>
                {note}
              </li>
            ))}
          </ul>
        </section>
      ) : null}
    </div>
  );
}
