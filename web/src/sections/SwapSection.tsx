/**
 * P9-4 §10 — `id="swap"`: BẢNG CHI TIẾT MỘT LỆNH SWAP, mỗi dòng có nhãn + nguồn.
 *
 * Nguyên tắc: MỘT mô hình chi phí duy nhất (§61/§63) — tên mô hình lấy nguyên văn từ `costModel` của API
 * (không đếm trùng, không tự ráp bản thứ hai ở UI). `available = false` ⇒ in `reason` + **bảng TRỐNG**
 * (để header lại, không bịa số nào) — yêu cầu trực tiếp của brief.
 */

import type { ReactNode } from 'react';

import { Btn, Notes, Row, Section, V } from '../components/ui';
import { againstCap, amount, lteRaw, mergeNotes, num, rawInt, signed, usd, value, word, type Value } from '../format';
import type { Poll } from '../poll';
import type { MarketPayload, SwapDetailPayload } from '../types';

interface Line {
  readonly k: string;
  readonly v: Value;
  /** Nguồn/diễn giải của dòng (API khai hoặc hợp đồng dữ liệu). */
  readonly src: string;
}

function simulationValue(sim: SwapDetailPayload['simulation']): Value {
  if (!sim.attempted) return value('CHƯA MÔ PHỎNG', 'none', null, 'lệnh này chưa được mô phỏng trong lần đọc hiện tại');
  if (sim.ok === true) return value('OK — eth_call không revert', 'good');
  if (sim.ok === false) return value(`REVERT${sim.code === null ? '' : ` — ${sim.code}`}`, 'bad', null, 'mô phỏng trả revert ⇒ lệnh này sẽ hỏng trên chain');
  return value('—', 'none', 'đã thử mô phỏng nhưng không có kết luận ok/không ok');
}

export function SwapSection({ market }: { readonly market: Poll<MarketPayload> }): ReactNode {
  const s: SwapDetailPayload | null = market.data?.swap ?? null;
  const notes = mergeNotes([s?.notes]);
  const qAge = againstCap(s?.quoteAgeMs ?? null, s?.maxQuoteAgeMs ?? null, 'ms', 'chưa có quote cho lệnh này');
  const slip = againstCap(s?.slippageBps ?? null, s?.maxSlippageBps ?? null, 'bps', 'chưa có dung sai trượt từ config');
  const fq = againstCap(s?.feedQuoteDeviationBps ?? null, s?.maxFeedQuoteDeviationBps ?? null, 'bps', 'chưa đo được lệch feed vs quote');
  const target: Value =
    s === null || s.requiredTargetBps === null || s.plannedTargetBps === null
      ? value('—', 'none', s?.plannedTargetSource ?? 'chưa tính được kế hoạch (thiếu nến/ATR) ⇒ không so được với ngưỡng cần')
      : s.plannedTargetBps >= s.requiredTargetBps
        ? value('ĐỦ NGƯỠNG', 'good', null, `kế hoạch ${s.plannedTargetBps.toFixed(1)} bps ≥ cần ${s.requiredTargetBps.toFixed(1)} bps`)
        : value('DƯỚI NGƯỠNG', 'bad', null, `kế hoạch ${s.plannedTargetBps.toFixed(1)} bps < cần ${s.requiredTargetBps.toFixed(1)} bps`);

  const lines: readonly Line[] =
    s === null
      ? []
      : [
          { k: 'chiều lệnh (side)', v: value(s.side), src: 'config/intent (§108)' },
          { k: 'cỡ lệnh (notionalUsd) + nguồn', v: usd(s.notionalUsd, 'chưa có cỡ lệnh ⇒ bảng chi tiết để trống', 2), src: s.notionalSource },
          { k: 'lượng vào (amountIn)', v: amount(s.amountIn, s.decimalsIn, 'quote không trả amountIn'), src: 'quote (QuoterV2)' },
          { k: 'ước nhận (amountOut)', v: amount(s.amountOut, s.decimalsOut, 'quote không trả amountOut'), src: 'quote (QuoterV2)' },
          { k: 'nhận tối thiểu (amountOutMinimum)', v: amount(s.amountOutMinimum, s.decimalsOut, 'chưa tính được mức nhận tối thiểu'), src: `config DEFAULT_SLIPPAGE_BPS = ${s.slippageBps === null ? '—' : `${s.slippageBps} bps`} (nhận tối thiểu = amountOut × (1 − dung sai))` },
          { k: 'decimals vào / ra', v: value(`${s.decimalsIn === null ? '—' : s.decimalsIn} / ${s.decimalsOut === null ? '—' : s.decimalsOut}`), src: 'config token (allowlist)' },
          { k: 'phí pool (bps)', v: num(s.poolFeeBps, { digits: 2, suffix: ' bps', reason: 'chưa chọn được pool ⇒ chưa biết phí pool' }), src: 'quote (fee tier)' },
          { k: 'trượt giá / price impact (bps)', v: num(s.priceImpactBps, { digits: 2, suffix: ' bps', reason: 'chưa quy được trượt giá (mid/quote không hợp lệ)' }), src: '§61: |chi phí giá so với mid| − nửa phí pool' },
          { k: 'phí gas (USD)', v: usd(s.gasUsd, 'chưa tính được phí gas (thiếu gasPrice/ethUsd/quote)', 6), src: 'chain/gas.ts — ĐÃ gồm overhead tx (và phí L1 nếu đọc được)' },
          { k: 'phí gas theo bps của cỡ lệnh', v: num(s.gasBps, { digits: 2, suffix: ' bps', reason: 'chưa tính được gas bps (thiếu cỡ lệnh)' }), src: 'chain/gas.ts + notional' },
          { k: 'gas units (quote)', v: rawInt(s.gasUnits, 'quote không trả gasEstimate'), src: 'quote (QuoterV2)' },
          { k: 'phí L1 (Arbitrum, USD)', v: usd(s.l1FeeUsd, 'chưa đọc được ArbGasInfo.getL1BaseFeeEstimate() ⇒ số gas ở trên CHƯA gồm phí L1 (cận dưới)', 8), src: 'ArbGasInfo precompile (chỉ ĐỌC)' },
          { k: 'l1BaseFeeWei', v: rawInt(s.l1BaseFeeWei, 'chưa đọc được L1 base fee (wei)'), src: 'ArbGasInfo precompile' },
          { k: 'dung sai trượt (dùng / trần, bps)', v: value(`${s.slippageBps === null ? '—' : s.slippageBps} / ${s.maxSlippageBps === null ? '—' : s.maxSlippageBps}`, s.slippageBps === null || s.maxSlippageBps === null ? 'none' : s.slippageBps <= s.maxSlippageBps ? 'good' : 'bad'), src: 'config (DEFAULT_SLIPPAGE_BPS / MAX_SLIPPAGE_BPS)' },
          { k: 'lệch feed vs quote (bps)', v: fq.value, src: 'cổng §68: |giá thực thi − mid| so với trần' },
          { k: 'trần lệch feed', v: num(s.maxFeedQuoteDeviationBps, { digits: 2, suffix: ' bps', reason: 'chưa đọc được trần lệch feed từ config' }), src: 'config MAX_FEED_QUOTE_DEVIATION_BPS' },
          { k: 'requiredTargetBps (cần)', v: num(s.requiredTargetBps, { digits: 1, suffix: ' bps', reason: 'chưa tính được ngưỡng cần (§61)' }), src: 'strategy/economics.ts — roundTripCostBps × hệ số an toàn + lợi nhuận ròng tối thiểu' },
          { k: 'plannedTargetBps (kế hoạch)', v: num(s.plannedTargetBps, { digits: 1, suffix: ' bps', reason: 'chưa tính được spacingBps của lưới (thiếu nến/ATR)' }), src: s.plannedTargetSource },
          { k: 'ATR% của nến dùng cho kế hoạch', v: num(s.atrPct, { digits: 4, suffix: ' %', reason: 'chưa tính được ATR% (thiếu nến đã đóng)' }), src: 'strategy/features.ts (nến ĐÃ ĐÓNG)' },
          { k: 'tổng chi phí vòng lệnh (bps)', v: num(s.totalCostBps, { digits: 2, suffix: ' bps', reason: 'chưa tính được tổng chi phí vòng (§61)' }), src: 'strategy/economics.ts roundTripCostBps' },
          { k: 'tổng chi phí vòng lệnh (USD)', v: usd(s.totalCostUsd, 'chưa tính được tổng chi phí vòng theo USD', 8), src: 'tổng chi phí × cỡ lệnh' },
          { k: 'PnL ròng dự kiến (USD)', v: signed(s.expectedNetPnlUsd, 'chưa tính được PnL ròng dự kiến (thiếu kế hoạch hoặc tổng chi phí)', ' USD', 8), src: '(plannedTargetBps − totalCostBps) × cỡ lệnh' }
        ];

  return (
    <Section
      id="swap"
      title="§10 Chi tiết MỘT lệnh swap — một mô hình chi phí"
      subtitle="mọi số hạng có nhãn + nguồn; KHÔNG có số nào tự xuất hiện mà không nói từ đâu ra"
      poll={market}
      what="khối chi tiết swap (/api/market → swap)"
      scroll
      right={<Btn onClick={market.refresh} title="Đọc lại /api/market ngay bây giờ">Đọc lại</Btn>}
    >
      {s === null ? null : !s.available ? (
        <>
          <p className="msg err">bảng chi tiết swap để TRỐNG — lý do từ API: {s.reason ?? 'không nêu lý do'}</p>
          <table>
            <thead>
              <tr>
                <th>hạng mục</th>
                <th className="n">giá trị</th>
                <th>nguồn / ghi chú</th>
              </tr>
            </thead>
            <tbody>
              <tr>
                <td colSpan={3} className="small">
                  chưa dựng được lệnh swap ⇒ KHÔNG bịa số nào (kể cả `0`). Khi có pool + cỡ lệnh + gas, bảng này sẽ đầy đủ 25 dòng.
                </td>
              </tr>
            </tbody>
          </table>
        </>
      ) : (
        <>
          <div className="chips">
            <Row k="trạng thái mô phỏng" v={simulationValue(s.simulation)} />
            <Row k="tuổi quote so với trần (§49)" v={qAge.value} flash />
            <Row k="kết luận tuổi quote" v={qAge.verdict} />
            <Row k="dung sai trượt so với trần" v={slip.verdict} />
            <Row k="kế hoạch so với ngưỡng cần" v={target} />
          </div>
          <table>
            <thead>
              <tr>
                <th>hạng mục</th>
                <th className="n">giá trị</th>
                <th>nguồn / cách tính</th>
              </tr>
            </thead>
            <tbody>
              {lines.map((l) => (
                <tr key={l.k}>
                  <td>{l.k}</td>
                  <td className="n">
                    <V v={l.v} />
                  </td>
                  <td className="detail">{l.src}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <Row k="MÔ HÌNH CHI PHÍ đang dùng" v={value(s.costModel)} hint="một mô hình duy nhất (§61/§63) — UI không cộng thêm bản thứ hai" />
          <Row k="nguồn khối swap" v={value(s.source)} />
        </>
      )}
      <p className="small">
        tổng chi phí vòng = chi phí giá khi VÀO + chi phí giá khi RA (= vào + biên thoát) + gas × 2 (đã gồm overhead tx và phí L1) + phần
        approve phân bổ theo số chu kỳ; đây là mô hình §61/§63 của engine, UI chỉ in lại.
      </p>
      <Notes label="ghi chú khối swap" items={notes} />
      <div className="row">
        <span className="k">kiểm tra nhanh</span>
        <span className="v none">
          <span className="num">
            nhận tối thiểu ≤ ước nhận: {word(
              lteRaw(s?.amountOutMinimum, s?.amountOut),
              'ĐÚNG',
              'SAI (nhận tối thiểu > ước nhận — dấu hiệu dữ liệu lệch)',
              'chưa đủ số để so (thiếu amountOut/amountOutMinimum hoặc chuỗi không phải số nguyên)'
            ).text}
          </span>
        </span>
      </div>
    </Section>
  );
}
