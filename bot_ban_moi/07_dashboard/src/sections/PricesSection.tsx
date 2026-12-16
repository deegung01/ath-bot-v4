/**
 * P9-4 §8+§9 — `id="prices"`: giá THAM CHIẾU (mid 2 nguồn) · giá TỪNG NGUỒN · giá POOL + chênh lệch.
 *
 * Ba thứ khác nhau và phải đặt cạnh nhau mới có nghĩa:
 *  1. giá tham chiếu = mid đồng thuận 2 nguồn (giá "thị trường") + thời điểm + tuổi + cờ `degraded`;
 *  2. giá từng nguồn (OKX riêng, Kraken riêng) + lệch 2 nguồn (bps) và trần `capBps` ⇒ còn bao xa mới bị cổng chặn;
 *  3. giá POOL (giá thực thi được) + `diffBps` — **con số quyết định** của cả trang.
 *
 * Thiếu nguồn ⇒ nói rõ thiếu nguồn nào; chưa đủ 2 nguồn thì lệch để TRỐNG (không hiện 0).
 */

import type { ReactNode } from 'react';

import { Btn, Notes, Row, Section } from '../components/ui';
import { againstCap, duration, mergeNotes, num, signed, shortAddrText, utc, value, word, type Value } from '../format';
import type { Poll } from '../poll';
import type { MarketPayload, PricesPayload, SourcePrice } from '../types';

/** Tên nguồn in HOA cho dễ quét mắt (giá trị `source` của API vẫn in nguyên văn bên cạnh). */
function sourceLabel(src: SourcePrice): string {
  return src.source.toUpperCase();
}

function higherLower(diff: number | null): Value {
  if (diff === null || !Number.isFinite(diff)) {
    return value('—', 'none', 'chưa tính được chênh lệch pool vs tham chiếu (thiếu giá tham chiếu hoặc giá pool)');
  }
  if (diff > 0) return value('pool CAO hơn giá tham chiếu', 'warn');
  if (diff < 0) return value('pool THẤP hơn giá tham chiếu', 'bad', null, 'giá thực thi thấp hơn giá thị trường: bán thì lỗ, mua thì lợi');
  return value('pool KHỚP giá tham chiếu', 'good');
}

export function PricesSection({ market }: { readonly market: Poll<MarketPayload> }): ReactNode {
  const prices: PricesPayload | null = market.data?.prices ?? null;
  const notes = mergeNotes([prices?.notes]);
  const ref = prices?.reference ?? null;
  const deviation = againstCap(prices?.deviationBps ?? null, prices?.capBps ?? null, 'bps', 'cần ĐỦ 2 nguồn mới đo được lệch');

  return (
    <Section
      id="prices"
      title="§8+§9 Giá tham chiếu · từng nguồn · giá pool"
      poll={market}
      what="khối giá (/api/market → prices)"
      right={<Btn onClick={market.refresh} title="Đọc lại /api/market ngay bây giờ">Đọc lại</Btn>}
    >
      {prices === null || ref === null ? null : (
        <>
          <Row
            k="giá tham chiếu (mid 2 nguồn)"
            v={num(ref.price, { digits: 6, prefix: '$', reason: 'chưa lấy được mid 2 nguồn (feed trắng)' })}
            flash
          />
          <Row k="thời điểm đo (UTC)" v={utc(ref.atMs, 'chưa có thời điểm đo của giá tham chiếu')} />
          <Row k="tuổi dữ liệu tham chiếu" v={duration(ref.ageMs, 'chưa có thời điểm đo ⇒ không có tuổi')} flash />
          <Row
            k="cờ degraded (§114)"
            v={word(ref.degraded, 'DEGRADED — thiếu nguồn hoặc lệch quá trần', 'ok — 2 nguồn đồng thuận', 'chưa kết luận được (chưa đọc được nguồn nào)')}
          />
          <Row
            k="nguồn đã dùng"
            v={ref.sources.length === 0 ? value('—', 'none', 'không nguồn nào trả giá') : value(ref.sources.join(' + '))}
          />
          <Row
            k="nguồn THIẾU"
            v={ref.missing.length === 0 ? value('không thiếu nguồn nào', 'good') : value(ref.missing.join(', '), 'warn', null, 'thiếu nguồn ⇒ giá tham chiếu chỉ từ 1 nguồn (degraded)')}
          />

          <h3>Giá TỪNG nguồn</h3>
          <div className="vscroll">
            <table>
              <caption>giá riêng của từng nguồn + tuổi của chính mốc đó (mọi con số đều có thời điểm)</caption>
              <thead>
                <tr>
                  <th>nguồn</th>
                  <th className="n">giá</th>
                  <th className="n">tuổi (ms)</th>
                  <th>mốc đo (UTC)</th>
                </tr>
              </thead>
              <tbody>
                {prices.perSource.length === 0 ? (
                  <tr>
                    <td colSpan={4} className="small">
                      chưa nguồn nào trả giá trong lần đọc này (xem ghi chú bên dưới)
                    </td>
                  </tr>
                ) : (
                  prices.perSource.map((src) => (
                    <tr key={src.source}>
                      <td title={src.source}>{sourceLabel(src)}</td>
                      <td className="n">{src.price.toFixed(6)}</td>
                      <td className="n">{src.ageMs}</td>
                      <td>{utc(src.tsMs, 'nguồn không kèm thời điểm').text}</td>
                    </tr>
                  ))
                )}
              </tbody>
            </table>
          </div>

          <Row k="lệch 2 nguồn (bps)" v={deviation.value} />
          <Row k="trần lệch 2 nguồn (capBps)" v={num(prices.capBps, { digits: 2, suffix: ' bps' })} />
          <Row k="2 nguồn so với trần" v={deviation.verdict} />
          <Row
            k="đồng thuận?"
            v={word(prices.agreed, 'ĐỒNG THUẬN (trong trần)', 'LỆCH QUÁ TRẦN', 'không đủ 2 nguồn để kết luận (không hiện 0)')}
          />

          <h3>Giá POOL vs giá tham chiếu (con số quyết định)</h3>
          <Row
            k="giá POOL (thực thi được)"
            v={value(prices.pool.execPrice ?? '—', prices.pool.execPrice === null ? 'none' : 'warn', prices.pool.execPrice === null ? 'chưa chọn được pool ⇒ chưa có giá thực thi' : null)}
            flash
          />
          <Row k="chênh pool vs tham chiếu" v={signed(prices.pool.diffBps, 'chưa tính được chênh lệch (thiếu mid hoặc thiếu giá pool)')} />
          <Row k="chiều chênh lệch" v={higherLower(prices.pool.diffBps)} />
          <Row k="fee của pool (1e-6)" v={num(prices.pool.fee, { digits: 0, reason: 'chưa chọn được pool ⇒ chưa biết fee tier' })} />
          <Row
            k="địa chỉ pool"
            v={value(prices.pool.pool === null ? '— (chưa chọn được pool)' : shortAddrText(prices.pool.pool), 'none', null, prices.pool.pool ?? 'chưa chọn được pool')}
          />
          <Row k="nguồn khối giá" v={value(prices.source)} />
          <Notes label="ghi chú khối giá" items={notes} />
        </>
      )}
    </Section>
  );
}
