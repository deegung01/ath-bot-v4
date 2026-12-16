/**
 * P9-4 §2 — `id="pool"`: pool ĐANG CHỌN và VÌ SAO nó được chọn.
 *
 * `pickBestQuoteNet` xếp hạng theo **giá trị ròng = `amountOut` − chi phí gas của chính quote đó**
 * (bằng nhau thì fee thấp hơn đi trước) ⇒ khối này in cả BẢNG ỨNG VIÊN TỪNG FEE TIER để người vận hành
 * kiểm lại được quyết định, không phải tin vào một dòng kết luận.
 *
 * Chưa chọn được pool ⇒ in MÃ LÝ DO (`NO_POOL`/`ZERO_LIQUIDITY`/`QUOTE_ERROR`…) + danh sách tier bị loại.
 */

import type { ReactNode } from 'react';

import { Notes, RawRow, Row, Section } from '../components/ui';
import { addressUrl } from '../explorer';
import { clipped, mergeNotes, num, rawInt, shortAddrText, str, value, word } from '../format';
import type { Poll } from '../poll';
import type { MarketPayload, PoolCandidate, PoolPayload } from '../types';

/** Cách chọn pool đang dùng — viết theo đúng chữ ký `pickBestQuoteNet` (không phải mô hình mới). */
const PICK_EXPLAIN =
  'chọn theo GIÁ TRỊ RÒNG = amountOut − chi phí gas của chính quote đó (pickBestQuoteNet); bằng nhau thì fee thấp hơn được chọn';

function linkOrText(url: string | null, text: string, title: string): ReactNode {
  if (url === null) return <span className="num" title={title}>{text}</span>;
  return (
    <a href={url} target="_blank" rel="noopener noreferrer" title={`${title} — mở explorer trong tab mới (dashboard KHÔNG tự gọi ra ngoài; URL do /api/ledger trả về)`}>
      {text}
    </a>
  );
}

export function PoolSection({
  market,
  explorerBase
}: {
  readonly market: Poll<MarketPayload>;
  readonly explorerBase: string | null;
}): ReactNode {
  const pool: PoolPayload | null = market.data?.pool ?? null;
  const selected = pool?.selected ?? null;
  const notes = mergeNotes([pool?.notes]);
  const candidates: readonly PoolCandidate[] = pool?.candidates ?? [];

  return (
    <Section id="pool" title="§2 Pool hiện tại — vì sao được chọn" poll={market} what="khối pool (/api/market → pool)">
      {pool === null ? null : (
        <>
          <Row
            k="cặp / chiều lệnh"
            v={
              pool.pair === null
                ? value('—', 'none', 'chưa xác định được cặp token (thiếu tokenIn/tokenOut ở cấu hình)')
                : value(`${pool.pair.symbolIn} → ${pool.pair.symbolOut} · ${pool.pair.side}`)
            }
          />
          <RawRow k="tokenIn / tokenOut" spread={pool.pair === null}>
            <span className="v none">
              <span className="num">
                {pool.pair === null ? (
                  '— (chưa xác định được cặp token)'
                ) : (
                  <>
                    {linkOrText(addressUrl(explorerBase, pool.pair.tokenIn), shortAddrText(pool.pair.tokenIn), pool.pair.tokenIn)}
                    {' / '}
                    {linkOrText(addressUrl(explorerBase, pool.pair.tokenOut), shortAddrText(pool.pair.tokenOut), pool.pair.tokenOut)}
                  </>
                )}
              </span>
            </span>
          </RawRow>
          <RawRow k="địa chỉ pool" spread>
            <span className="v none">
              <span className="num">
                {selected === null
                  ? '— (chưa chọn được pool)'
                  : linkOrText(addressUrl(explorerBase, selected.pool), selected.pool, selected.pool)}
              </span>
            </span>
          </RawRow>
          <Row k="fee tier (đơn vị 1e-6 của Uniswap V3)" v={selected === null ? str(null, 'chưa chọn được pool') : num(selected.fee, { digits: 0 })} />
          <Row k="fee tier (bps)" v={selected === null ? str(null, 'chưa chọn được pool') : num(selected.feeBps, { digits: 2, suffix: ' bps' })} />
          <Row k="liquidity() của pool" v={selected === null ? str(null, 'chưa chọn được pool') : rawInt(selected.liquidity, 'chưa đọc được liquidity() cho pool này')} />
          <Row k="giá thực thi TRONG pool" v={selected === null ? str(null, 'chưa chọn được pool') : value(selected.execPrice)} />
          <Row k="amountOut (RAW đơn vị tokenOut)" v={selected === null ? str(null, 'chưa chọn được pool') : rawInt(selected.amountOut, 'quote không trả amountOut')} />
          <Row k="gasEstimate (units)" v={selected === null ? str(null, 'chưa chọn được pool') : rawInt(selected.gasEstimate, 'quote không trả gasEstimate')} />
          <Row k="ticks crossed" v={selected === null ? str(null, 'chưa chọn được pool') : num(selected.ticksCrossed, { digits: 0 })} />
          <Row k="decisionBps (chênh với pool kế tiếp)" v={selected === null ? str(null, 'chưa chọn được pool') : num(selected.decisionBps, { digits: 2, suffix: ' bps', reason: 'chưa tính được chênh lệch giữa pool chọn và pool kế tiếp' })} />
          <Row
            k="lý do chọn / mã lý do"
            v={
              pool.reasonCode === null
                ? value(pool.reason ?? PICK_EXPLAIN)
                : value(`${pool.reasonCode} — ${pool.reason ?? 'không nêu chi tiết'}`, 'warn')
            }
          />
          <p className="small">cách chọn đang dùng: {PICK_EXPLAIN}</p>

          <h3>Ứng viên từng fee tier (khoá xếp hạng = netOutRaw)</h3>
          <div className="vscroll">
            <table>
              <caption>
                `netOutRaw` = amountOut trừ chi phí gas quy về tokenOut — đúng khoá mà `pickBestQuoteNet` sắp xếp; cột “chọn” ghi CHỌN
                cho tier thắng. Tier chưa đọc được `liquidity()` ⇒ để “—”.
              </caption>
              <thead>
                <tr>
                  <th>fee</th>
                  <th>bps</th>
                  <th>pool</th>
                  <th>liquidity()</th>
                  <th className="n">amountOut (RAW)</th>
                  <th className="n">gas units</th>
                  <th className="n">gas USD</th>
                  <th className="n">execPrice</th>
                  <th className="n">ticks</th>
                  <th className="n">netOutRaw</th>
                  <th>chọn</th>
                </tr>
              </thead>
              <tbody>
                {candidates.length === 0 ? (
                  <tr>
                    <td colSpan={11} className="small">
                      chưa có ứng viên nào (quoter chưa trả tier nào — xem mã lý do ở trên)
                    </td>
                  </tr>
                ) : (
                  candidates.map((c) => (
                    <tr key={`${c.fee}-${c.pool}`} className={c.chosen ? 'chosen' : undefined}>
                      <td className="n">{c.fee}</td>
                      <td className="n">{c.feeBps.toFixed(2)}</td>
                      <td title={c.pool}>{c.pool === '' ? '— (không có địa chỉ pool)' : shortAddrText(c.pool)}</td>
                      <td className="n" title={c.liquidity ?? 'chưa đọc được liquidity()'}>
                        {c.liquidity === null ? '—' : clipped(c.liquidity, 14).text}
                      </td>
                      <td className="n" title={c.amountOut ?? 'quote không trả amountOut'}>
                        {c.amountOut === null ? '—' : c.amountOut}
                      </td>
                      <td className="n" title={c.gasEstimate ?? 'quote không trả gasEstimate'}>
                        {c.gasEstimate === null ? '—' : c.gasEstimate}
                      </td>
                      <td className="n" title="chi phí gas của chính quote này, quy ra USD">
                        {c.gasCostUsd === null ? '—' : `$${c.gasCostUsd.toFixed(6)}`}
                      </td>
                      <td className="n" title={c.execPrice ?? 'chưa tính được giá thực thi'}>
                        {c.execPrice === null ? '—' : c.execPrice}
                      </td>
                      <td className="n" title={c.ticksCrossed === null ? 'quote không trả ticksCrossed' : `ticks crossed: ${c.ticksCrossed}`}>
                        {c.ticksCrossed === null ? '—' : c.ticksCrossed}
                      </td>
                      <td className="n" title={c.netOutRaw ?? 'chưa tính được netOutRaw'}>
                        {c.netOutRaw === null ? '—' : c.netOutRaw}
                      </td>
                      <td>{c.chosen ? <span className="v good"><span className="num">CHỌN</span></span> : <span className="v none"><span className="num">—</span></span>}</td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>

          <h3>Fee tier bị LOẠI (mã lý do)</h3>
          <div className="vscroll">
            <table>
              <caption>Mã do quoter trả về: `NO_POOL` (factory không có pool), `ZERO_LIQUIDITY` (liquidity()=0), `QUOTE_REVERTED` (quote lỗi).</caption>
              <thead>
                <tr>
                  <th>fee</th>
                  <th>mã lý do</th>
                  <th>chi tiết</th>
                </tr>
              </thead>
              <tbody>
                {pool.rejected.length === 0 ? (
                  <tr>
                    <td colSpan={3} className="small">
                      không có tier nào bị loại trong lần đọc này
                    </td>
                  </tr>
                ) : (
                  pool.rejected.map((r) => (
                    <tr key={`${r.fee}-${r.reason}`}>
                      <td className="n">{r.fee}</td>
                      <td>{r.reason}</td>
                      <td className="detail">{r.detail}</td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>

          <Row
            k="nguồn khối pool"
            v={value(pool.source)}
          />
          <Row
            k="đã chọn được pool?"
            v={word(pool.reasonCode === null, 'CÓ — pool ở trên là pool sẽ dùng', 'KHÔNG — chưa có pool dùng được', 'không xác định được (thiếu reasonCode)')}
          />
          <Notes label="ghi chú khối pool" items={notes} />
        </>
      )}
    </Section>
  );
}
