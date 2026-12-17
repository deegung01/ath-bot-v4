/**
 * P9-4 §4 — `id="ledger"`: SỔ LỆNH kiểu MetaMask (SQLite chỉ-đọc).
 *
 * Cột theo spec: thời gian · loại (+ mã §108) · lượng vào · lượng ra · giá khớp · giá trị USD · phí pool ·
 * gas · trạng thái · tx hash (rút gọn → link explorer). Mới nhất TRÊN CÙNG; lọc hôm nay/7 ngày/tất cả;
 * tổng PnL ở CHÂN bảng.
 *
 * Trường `null` ⇒ `—` + LÝ DO: lý do hiện bằng CHỮ ngay dưới bảng (không phụ thuộc hover) và từng ô có
 * `title`/`aria-label` nêu lý do của chính ô đó. KHÔNG suy `missing` thành con số nào.
 *
 * Hiệu năng: bảng **ảo hoá** (`useVirtualRows`) — chỉ render hàng trong khung nhìn.
 */

import type { ReactNode } from 'react';

import { Btn, Notes, Row, Section } from '../components/ui';
import { txUrl } from '../explorer';
import { amount, duration, int, mergeNotes, num, str, usd, utc, value, type Value } from '../format';
import type { Poll } from '../poll';
import type { LedgerPayload, LedgerRow } from '../types';
import { useVirtualRows } from '../useVirtualRows';

/** Ba bộ lọc của spec §4. */
export const LEDGER_RANGES: readonly { readonly id: string; readonly label: string }[] = [
  { id: 'today', label: 'hôm nay' },
  { id: '7d', label: '7 ngày' },
  { id: 'all', label: 'tất cả' }
];

/** Chiều cao hàng (px) — hằng số để phép ảo hoá khớp đúng với CSS. */
const ROW_H = 20;
/** Chiều cao khung nhìn của sổ lệnh (px) — bảng tự cuộn, không kéo cả trang. */
const VIEW_H = 168;

/** Trạng thái: CHỮ + ký hiệu (màu chỉ là phụ) — DESIGN_RULES §1. */
function stateValue(r: LedgerRow): Value {
  const s = r.state.toUpperCase();
  if (s === 'CONFIRMED' || s === 'SUCCESS' || s === 'MINED' || s === 'CLOSED') return value(`${s} — KHỚP`, 'good', null, r.stateSource);
  if (s === 'PENDING' || s === 'BROADCAST' || s === 'SUBMITTED' || s === 'OPEN' || s === 'QUEUED') return value(`${s} — CHỜ`, 'warn', null, r.stateSource);
  if (s === 'FAILED' || s === 'REVERTED' || s === 'REVERT' || s === 'DROPPED' || s === 'ERROR') return value(`${s} — LỖI`, 'bad', null, r.stateSource);
  return value(`${s} — chưa xếp loại`, 'none', null, r.stateSource);
}

/** Lý do của MỘT trường thiếu trong hàng (dùng cho `title`/`aria-label` của từng ô). */
function miss(r: LedgerRow, field: string): string {
  return r.missing.includes(field)
    ? `cột ${field} không có nguồn trong schema đang đọc (${r.missing.join(', ')}) — xem ghi chú dưới bảng`
    : `nguồn không trả giá trị ${field} cho hàng này`;
}

export function LedgerSection({
  poll,
  range,
  onRangeChange,
  nowMs
}: {
  readonly poll: Poll<LedgerPayload>;
  readonly range: string;
  readonly onRangeChange: (range: string) => void;
  readonly nowMs: number;
}): ReactNode {
  const l = poll.data;
  const rows: readonly LedgerRow[] = l?.rows ?? [];
  const v = useVirtualRows(rows.length, ROW_H, VIEW_H);
  // Lý do của các cột trống nằm GIỐNG NHAU ở mọi hàng (cùng một schema) ⇒ in MỘT lần dưới bảng.
  const rowNote = rows[0]?.note;
  const notes = mergeNotes([l?.notes, rowNote === undefined ? null : [rowNote]]);
  const totals = l?.totals ?? null;

  return (
    <Section
      id="ledger"
      title="§4 Sổ lệnh kiểu MetaMask (SQLite chỉ-đọc)"
      subtitle="mới nhất trên cùng · ảo hoá (chỉ render hàng trong khung nhìn) · trạng thái lấy từ dấu vết đã ghi, chain là nguồn sự thật §130"
      poll={poll}
      what="sổ lệnh (/api/ledger)"
      scroll
      right={
        <span className="filters" role="group" aria-label="bộ lọc khoảng thời gian của sổ lệnh">
          {LEDGER_RANGES.map((r) => (
            <Btn key={r.id} onClick={() => onRangeChange(r.id)} pressed={range === r.id} title={`Lọc sổ lệnh: ${r.label}`}>
              {r.label}
            </Btn>
          ))}
          <Btn onClick={poll.refresh} title="Đọc lại /api/ledger ngay bây giờ">
            Đọc lại
          </Btn>
        </span>
      }
    >
      {l === null ? null : (
        <>
          <p className="small">
            bộ lọc: <strong>{l.range}</strong> · cửa sổ {utc(l.rangeFromMs, 'không giới hạn dưới (bộ lọc “tất cả”)').text} → {utc(l.rangeToMs, 'không giới hạn trên (bộ lọc “tất cả”)').text} UTC · số dòng API trả:{' '}
            {l.count} · đọc lúc {utc(l.generatedAtMs, 'chưa có mốc đọc').text} UTC ({duration(Math.max(0, nowMs - l.generatedAtMs), 'chưa có mốc đọc').text} trước)
          </p>
          <div className="vscroll" style={{ height: `${VIEW_H}px` }} onScroll={(e) => v.onScroll(e)} tabIndex={0} aria-label="sổ lệnh, cuộn để xem thêm (bảng ảo hoá)">
            <table className="ledger">
              <caption>
                cột tiền (lượng vào/ra, giá khớp, USD, phí pool, gas) để “—” khi schema đang đọc KHÔNG có trường đó — lý do in ở ghi chú ngay
                dưới bảng và trong tooltip từng ô; cửa sổ render theo ảo hoá: {v.start + 1}–{v.end} / {rows.length}
              </caption>
              <thead>
                <tr>
                  <th>thời gian (UTC)</th>
                  <th>loại · mã §108</th>
                  <th className="n">lượng vào</th>
                  <th className="n">lượng ra</th>
                  <th className="n">giá khớp</th>
                  <th className="n">giá trị USD</th>
                  <th className="n">phí pool</th>
                  <th className="n">gas (USD)</th>
                  <th>trạng thái</th>
                  <th>tx hash</th>
                  <th>cặp</th>
                </tr>
              </thead>
              <tbody>
                {v.topPad > 0 ? (
                  <tr aria-hidden="true">
                    <td colSpan={11} style={{ height: `${v.topPad}px`, padding: 0, border: 0 }} />
                  </tr>
                ) : null}
                {rows.length === 0 ? (
                  <tr>
                    <td colSpan={11} className="small">
                      không có dòng nào trong khoảng đang lọc (không phải lỗi) — xem ghi chú dưới bảng
                    </td>
                  </tr>
                ) : (
                  rows.slice(v.start, v.end).map((r, i) => {
                    const idx = v.start + i;
                    const link = txUrl(l.explorer, r);
                    const state = stateValue(r);
                    return (
                      <tr key={`${r.atMs}-${idx}-${r.txHash ?? r.cycleId ?? 'x'}`}>
                        <td title={`${utc(r.atMs, 'thiếu thời điểm').text} UTC`}>{utc(r.atMs, 'thiếu thời điểm').text}</td>
                        <td title={r.intentType ?? 'không suy được loại ý định cho dòng này'}>
                          {r.kind}
                          {r.code === null ? '' : ` · ${r.code}`}
                        </td>
                        <td className="n" title={r.amountIn === null ? miss(r, 'amountIn') : `RAW: ${r.amountIn}`}>
                          {r.amountIn === null ? '—' : amount(r.amountIn, null, miss(r, 'amountIn')).text}
                        </td>
                        <td className="n" title={r.amountOut === null ? miss(r, 'amountOut') : `RAW: ${r.amountOut}`}>
                          {r.amountOut === null ? '—' : amount(r.amountOut, null, miss(r, 'amountOut')).text}
                        </td>
                        <td className="n" title={r.fillPrice === null ? miss(r, 'fillPrice') : r.fillPrice}>
                          {r.fillPrice === null ? '—' : r.fillPrice}
                        </td>
                        <td className="n" title={r.valueUsd === null ? miss(r, 'valueUsd') : `giá trị USD: ${r.valueUsd}`}>
                          {r.valueUsd === null ? '—' : usd(r.valueUsd, miss(r, 'valueUsd'), 4).text}
                        </td>
                        <td className="n" title={r.poolFeeBps === null ? miss(r, 'poolFeeBps') : `phí pool: ${r.poolFeeBps} bps`}>
                          {r.poolFeeBps === null ? '—' : `${r.poolFeeBps.toFixed(2)} bps`}
                        </td>
                        <td className="n" title={r.gasUsd === null ? miss(r, 'gasUsd') : `gas: $${r.gasUsd}`}>
                          {r.gasUsd === null ? '—' : r.gasUsd.toFixed(6)}
                        </td>
                        <td className={state.tone === 'good' ? 'ok-text' : state.tone === 'bad' ? 'bad-text' : state.tone === 'warn' ? 'warn-text' : ''} title={state.reason ?? r.stateSource}>
                          {state.text}
                        </td>
                        <td title={r.txHash ?? miss(r, 'txHash')}>
                          {link === null ? (
                            <span title={miss(r, 'txHash')}>—</span>
                          ) : (
                            <a href={link} target="_blank" rel="noopener noreferrer" title={`${r.txHash ?? ''} — mở explorer (URL do /api/ledger trả về; dashboard không tự gọi ra ngoài)`}>
                              {r.txHashShort ?? r.txHash ?? '—'}
                            </a>
                          )}
                        </td>
                        <td title={r.cycleId ?? r.symbol ?? 'chu kỳ không gắn id/symbol là điều BÌNH THƯỜNG: dòng đọc từ bảng txs (approve) không có chu kỳ'}>
                          {r.symbol ?? r.cycleId ?? '— (dòng từ bảng txs, không gắn chu kỳ)'}
                        </td>
                      </tr>
                    );
                  })
                )}
                {v.bottomPad > 0 ? (
                  <tr aria-hidden="true">
                    <td colSpan={11} style={{ height: `${v.bottomPad}px`, padding: 0, border: 0 }} />
                  </tr>
                ) : null}
              </tbody>
            </table>
          </div>

          <div className="chips footer-totals">
            <Row k="TỔNG PnL (trong cửa sổ)" v={usd(totals?.pnlUsd ?? null, 'chưa có báo cáo lượt chạy trong cửa sổ đang lọc ⇒ không gán PnL của lượt cũ cho khoảng này', 6)} />
            <Row k="nguồn PnL" v={str(totals?.pnlSource ?? null, 'API không nêu nguồn PnL')} />
            <Row k="chu kỳ ĐÓNG trong cửa sổ" v={int(totals?.cycles ?? null, 'chưa đọc được SQLite ⇒ không biết số chu kỳ đóng', '')} />
            <Row k="tx có hash trong trang này" v={int(totals?.txs ?? null, 'chưa đọc được SQLite ⇒ không biết số tx', '')} />
            <Row k="tx đang chờ (DB)" v={int(totals?.pending ?? null, 'chưa đọc được SQLite ⇒ KHÔNG xác minh được có tx chờ (không báo 0)', '')} />
            <Row k="số dòng API trả" v={num(l.count, { digits: 0, suffix: ' dòng' })} />
          </div>

          <p className="small">
            explorer (do API trả về, dashboard không nhúng URL ngoài vào mã): {l.explorer === '' ? '— (API không trả địa chỉ explorer ⇒ không có link)' : l.explorer}
            {l.note === null ? '' : ` · ghi chú API: ${l.note}`}
          </p>
          <Notes label="ghi chú sổ lệnh (lý do của mọi ô “—” trong bảng)" items={notes} id="ledger-notes" />
        </>
      )}
    </Section>
  );
}
