/**
 * TradesTable — CỘT PHẢI của lưới 260|1fr|340 theo MẪU MỚI (`build/p9/mock_moi/tongquan.html`):
 *  1. thẻ **Giao dịch**: nút lọc `Hôm nay` / `7 ngày` / `Tất cả` (nút đang chọn = nền tối) + ô rỗng
 *     **viền nét đứt** khi không có dòng nào trong khoảng đang lọc + câu giải thích `.s`;
 *  2. thẻ **Tổng PnL (trong cửa sổ)**: số lớn mono + dòng nguồn `.s`;
 *  3. **thẻ cảnh báo đỏ** khi ledger không đọc được (nền `#FEE2E2`, viền `#F5B5B5`, nhãn `#991B1B`,
 *     chữ `#7F1D1D`) — đúng khối cảnh báo của mẫu.
 *
 * NGUỒN DỮ LIỆU (giữ nguyên P9-4): `/api/ledger` đọc bảng `trades` (§4) — 6 cột tiền là số THẬT khi có
 * bản ghi, `null` + tên trong `missing` khi không (KHÔNG bao giờ hoá `0`); `realizedPnlUsd` = PnL RÒNG
 * của cả vòng lệnh (§61); tổng PnL ở `totals.pnlUsd` (số THẬT từ báo cáo lượt chạy). Hiệu năng: bảng
 * **ảo hoá** (`useVirtualRows`) — `ROW_H` phải khớp CSS `.trades td` (24px), KHÔNG đổi một bên mà quên bên kia.
 */

import type { ReactNode } from 'react';

import { describeFailure } from '../api';
import { amount, duration, int, mergeNotes, str, usd, utc, value, type Value } from '../format';
import type { Poll } from '../poll';
import type { LedgerPayload, LedgerRow } from '../types';
import { useVirtualRows } from '../useVirtualRows';
import { TxHashLink } from './TxHashLink';
import { Btn, Notes } from './ui';
import { Skeleton } from './Skeleton';

/** Chiều cao hàng (px) — hằng số để phép ảo hoá khớp đúng với CSS. */
const ROW_H = 24;
/** Chiều cao khung nhìn (px) — bảng tự cuộn BÊN TRONG thẻ, không kéo cả trang. */
const VIEW_H = 264;

/** Ba bộ lọc của spec §4 (giữ nguyên nhãn của P9-4 để người vận hành không phải học lại). */
const TRADE_RANGES: readonly { readonly id: string; readonly label: string }[] = [
  { id: 'today', label: 'Hôm nay' },
  { id: '7d', label: '7 ngày' },
  { id: 'all', label: 'Tất cả' }
];

interface SideView {
  readonly text: string;
  readonly cls: string;
}

/** Chiều của lệnh: đọc `kind`/`intentType` API trả về; không nhận dạng được thì NÓI RÕ là không rõ. */
function sideOf(r: LedgerRow): SideView {
  const raw = `${r.kind} ${r.intentType ?? ''}`.toUpperCase();
  if (raw.includes('BUY') || raw.includes('ENTRY')) return { text: 'BUY', cls: 'side side-buy' };
  if (raw.includes('EXIT')) return { text: 'EXIT', cls: 'side side-exit' };
  if (raw.includes('SELL')) return { text: 'SELL', cls: 'side side-sell' };
  return { text: `${r.kind.toUpperCase() || 'KHÔNG RÕ'} (không nhận dạng được chiều)`, cls: 'side' };
}

/** Trạng thái: CHỮ + ký hiệu (màu chỉ là phụ) — DESIGN_RULES §1. */
function stateValue(r: LedgerRow): Value {
  const s = r.state.toUpperCase();
  if (s === 'CONFIRMED' || s === 'SUCCESS' || s === 'MINED' || s === 'CLOSED') return value(`${s} — KHỚP`, 'good', null, r.stateSource);
  if (s === 'PENDING' || s === 'BROADCAST' || s === 'SUBMITTED' || s === 'OPEN' || s === 'QUEUED') return value(`${s} — CHỜ`, 'warn', null, r.stateSource);
  if (s === 'FAILED' || s === 'REVERTED' || s === 'REVERT' || s === 'DROPPED' || s === 'ERROR') return value(`${s} — LỖI`, 'bad', null, r.stateSource);
  return value(`${s} — chưa xếp loại`, 'none', null, r.stateSource);
}

function miss(r: LedgerRow, field: string): string {
  return r.missing.includes(field)
    ? `cột ${field} không có nguồn trong schema đang đọc (${r.missing.join(', ')}) — xem ghi chú dưới bảng`
    : `nguồn không trả giá trị ${field} cho hàng này`;
}

/**
 * PnL TỪNG DÒNG (`realizedPnlUsd`, nguồn: bảng `trades` §4). `null` có hai lý do THẬT:
 *  - hàng không có bản ghi `trades` (tên nằm trong `missing`) ⇒ chưa có nguồn nào cho số đó;
 *  - vị thế còn MỞ ⇒ PnL chưa thực hiện (sẽ được ghi lên cả hai vế khi vòng lệnh đóng).
 */
function pnlRow(r: LedgerRow): Value {
  const v = r.realizedPnlUsd;
  if (v === null) {
    return value(
      '—',
      'none',
      r.missing.includes('realizedPnlUsd')
        ? 'không có nguồn PnL cho hàng này (không có bản ghi trong bảng trades §4 hoặc vị thế còn mở) — xem ghi chú dưới bảng'
        : 'API trả null cho PnL hàng này (vị thế còn mở ⇒ PnL chưa thực hiện)'
    );
  }
  const mark = v > 0 ? '▲ ' : v < 0 ? '▼ ' : '● ';
  const tone = v > 0 ? 'good' : v < 0 ? 'bad' : 'none';
  return value(`${mark}${usd(v, 'chưa có số PnL', 6).text}`, tone, null, 'PnL RÒNG của cả vòng lệnh (§61 netPnlUsd)');
}

export interface TradesTableProps {
  readonly poll: Poll<LedgerPayload>;
  readonly range: string;
  readonly onRangeChange: (range: string) => void;
  readonly nowMs: number;
}

export function TradesTable({ poll, range, onRangeChange, nowMs }: TradesTableProps): ReactNode {
  const l = poll.data;
  const rows: readonly LedgerRow[] = l?.rows ?? [];
  const v = useVirtualRows(rows.length, ROW_H, VIEW_H);
  const note = rows[0]?.note;
  const notes = mergeNotes([l?.notes, note === undefined ? null : [note]]);
  const totals = l?.totals ?? null;
  const pnl = totals?.pnlUsd ?? null;
  const pnlCls = pnl === null ? 'none' : pnl > 0 ? 'good' : pnl < 0 ? 'bad' : 'none';
  const ledgerFail = poll.error !== null || !poll.enabled;

  return (
    <>
      <section className="card flex flex-col gap-lg min-w-0" aria-labelledby="trades-heading">
        <div className="flex items-center justify-between gap-md flex-wrap min-w-0">
          <h2 id="trades-heading" className="lbl m-0">
            Giao dịch
          </h2>
          <span className="filters" role="group" aria-label="bộ lọc khoảng thời gian của bảng giao dịch">
            {TRADE_RANGES.map((r) => (
              <Btn key={r.id} small={false} onClick={() => onRangeChange(r.id)} pressed={range === r.id} title={`Lọc giao dịch: ${r.label}`} ariaLabel={`Lọc giao dịch ${r.label}`}>
                {r.label}
              </Btn>
            ))}
            <Btn
              small
              onClick={poll.refresh}
              disabled={poll.loading}
              title={poll.loading ? 'đang đọc lại /api/ledger…' : 'Đọc lại /api/ledger ngay bây giờ'}
              ariaLabel="Đọc lại sổ giao dịch ngay bây giờ"
            >
              {poll.loading ? 'Đang đọc…' : 'Đọc lại'}
            </Btn>
          </span>
        </div>

        {poll.enabled ? null : (
          <p className="msg warn">
            cần token — dán DASHBOARD_AUTH_TOKEN vào ô ở đầu trang rồi bấm “Áp dụng token”: mọi route /api/** trả 401 khi thiếu token nên bảng
            chưa đọc được.
          </p>
        )}
        {poll.error === null ? null : (
          <p className={l === null ? 'msg err' : 'msg warn'}>
            {l === null ? 'không đọc được /api/ledger.' : 'nguồn đang LỖI — các dòng dưới đây là lần đọc CŨ, không phải số mới.'}
          </p>
        )}

        {l === null ? (
          poll.loading ? (
            <Skeleton rows={6} label={`đang tải sổ giao dịch (/api/ledger, bộ lọc “${range}”)…`} />
          ) : (
            <div className="empty">
              <p className="empty-title">Chưa có bản đọc /api/ledger nào</p>
              <p className="s">Không phải lỗi dữ liệu — chưa đọc được SQLite lần nào (nhịp 3 s · bộ lọc “{range}”).</p>
            </div>
          )
        ) : rows.length === 0 ? (
          <div className="empty">
            <p className="empty-title">Không có dòng nào trong khoảng đang lọc</p>
            <p className="s">
              Không phải lỗi. Chưa có dòng nào trả về cho bộ lọc “{l.range}” ({utc(l.rangeFromMs, 'không giới hạn dưới').text} →{' '}
              {utc(l.rangeToMs, 'không giới hạn trên').text} UTC) — xem ghi chú dưới bảng.
            </p>
          </div>
        ) : (
          <div
            className="vscroll"
            style={{ height: `${VIEW_H}px` }}
            onScroll={(e) => v.onScroll(e)}
            tabIndex={0}
            aria-label="bảng giao dịch, cuộn để xem thêm (bảng ảo hoá)"
          >
            <table className="trades">
              <caption>
                mới nhất trên cùng · bảng TỰ cuộn ngang trong thẻ (trang không bao giờ tràn ngang) · ảo hoá: đang render {v.start + 1}–{v.end}/
                {rows.length} dòng · trạng thái lấy từ dấu vết đã ghi (chain là nguồn sự thật §130) · lọc “{l.range}”
              </caption>
              <thead>
                {/* Thứ tự cột CÓ CHỦ Ý: dữ liệu THẬT đứng trước để thấy ngay ở thẻ hẹp (340px):
                    thời gian · chiều · tx hash · trạng thái; rồi 4 cột TIỀN (khối lượng · giá khớp ·
                    giá trị USD · PnL từng dòng) — số THẬT khi hàng có bản ghi `trades` (§4), còn `—` +
                    lý do khi không có. Tổng PnL (số THẬT từ báo cáo lượt chạy) nằm ở thẻ riêng dưới. */}
                <tr>
                  <th>thời gian (UTC)</th>
                  <th>chiều · mã §108</th>
                  <th>tx hash → explorer</th>
                  <th>trạng thái</th>
                  <th className="n">khối lượng</th>
                  <th className="n">giá khớp</th>
                  <th className="n">giá trị USD</th>
                  <th className="n">PnL</th>
                </tr>
              </thead>
              <tbody>
                {v.topPad > 0 ? (
                  <tr aria-hidden="true">
                    <td colSpan={8} style={{ height: `${v.topPad}px`, padding: 0, border: 0 }} />
                  </tr>
                ) : null}
                {rows.slice(v.start, v.end).map((r, i) => {
                  const idx = v.start + i;
                  const side = sideOf(r);
                  const state = stateValue(r);
                  const pnlCell = pnlRow(r);
                  const size = r.amountIn === null
                    ? value('—', 'none', miss(r, 'amountIn'))
                    : value(amount(r.amountIn, null, miss(r, 'amountIn')).text, 'none', null, `RAW in: ${r.amountIn}`);
                  return (
                    <tr key={`${r.atMs}-${idx}-${r.txHash ?? r.cycleId ?? 'x'}`}>
                      <td title={`${utc(r.atMs, 'thiếu thời điểm').text} UTC (lần đọc: ${duration(Math.max(0, nowMs - r.atMs), 'thiếu thời điểm').text} trước)`}>
                        {utc(r.atMs, 'thiếu thời điểm').text.slice(11)}
                      </td>
                      <td title={r.intentType ?? 'không suy được loại ý định cho dòng này'}>
                        <span className={side.cls}>{side.text}</span>
                        {r.code === null ? '' : ` · ${r.code}`}
                      </td>
                      <td>
                        <TxHashLink explorer={l.explorer} row={r} />
                      </td>
                      <td title={state.reason ?? r.stateSource}>
                        <span className={state.tone === 'good' ? 'ok-text' : state.tone === 'bad' ? 'bad-text' : state.tone === 'warn' ? 'warn-text' : 'small'}>
                          {state.text}
                        </span>
                      </td>
                      <td className="n" title={r.amountIn === null ? miss(r, 'amountIn') : `RAW vào: ${r.amountIn}${r.amountOut === null ? '' : ` · RAW ra: ${r.amountOut}`}`}>
                        {size.text}
                        {r.amountOut === null ? '' : ` → ${amount(r.amountOut, null, miss(r, 'amountOut')).text}`}
                      </td>
                      <td className="n" title={r.fillPrice === null ? miss(r, 'fillPrice') : r.fillPrice}>
                        {r.fillPrice ?? '—'}
                      </td>
                      <td className="n" title={r.valueUsd === null ? miss(r, 'valueUsd') : `giá trị USD: ${r.valueUsd}`}>
                        {r.valueUsd === null ? '—' : usd(r.valueUsd, miss(r, 'valueUsd'), 4).text}
                      </td>
                      <td
                        className={`n ${r.realizedPnlUsd === null ? 'pnl-flat' : r.realizedPnlUsd > 0 ? 'pnl-positive' : r.realizedPnlUsd < 0 ? 'pnl-negative' : 'pnl-flat'}`}
                        title={pnlCell.reason ?? pnlCell.title ?? 'PnL ròng của vòng lệnh'}
                      >
                        {pnlCell.text}
                      </td>
                    </tr>
                  );
                })}
                {v.bottomPad > 0 ? (
                  <tr aria-hidden="true">
                    <td colSpan={8} style={{ height: `${v.bottomPad}px`, padding: 0, border: 0 }} />
                  </tr>
                ) : null}
              </tbody>
            </table>
          </div>
        )}

        <p className="small m-0">
          explorer (do API trả về, mã dashboard KHÔNG nhúng URL ngoài): {l === null ? '— (chưa có bản đọc)' : l.explorer === '' ? '— (API không trả ⇒ không có link)' : l.explorer}
          {l?.note === null || l?.note === undefined ? '' : ` · ghi chú API: ${l.note}`}
        </p>
        <Notes label="ghi chú bảng giao dịch (lý do của mọi ô “—” và của cột PnL từng dòng)" items={notes} id="trades-notes" />
      </section>

      <section className="card" aria-label="Tổng PnL trong cửa sổ đang lọc">
        <p className="lbl">Tổng PnL (trong cửa sổ)</p>
        <p className={`v-lg ${pnlCls}`}>
          {pnl === null
            ? '—'
            : `${pnl > 0 ? '▲ ' : pnl < 0 ? '▼ ' : '● '}${usd(pnl, 'chưa có báo cáo lượt chạy trong cửa sổ đang lọc', 6).text}`}
        </p>
        <p className="s m-0">
          {totals === null
            ? 'API không trả totals ⇒ không có tổng PnL (không bịa 0).'
            : `Nguồn: ${str(totals.pnlSource, 'API không nêu nguồn PnL').text} · chu kỳ đóng: ${int(totals.cycles, 'chưa đọc được SQLite', '').text} · tx có hash: ${int(totals.txs, 'chưa đọc được SQLite', '').text} · tx đang chờ: ${int(totals.pending, 'chưa đọc được SQLite ⇒ KHÔNG xác minh được', '').text}`}
        </p>
      </section>

      {ledgerFail ? (
        <section className="card alert-card" role="alert">
          <p className="lbl alert-label">{poll.enabled ? 'Ledger không đọc được' : 'Ledger chưa đọc được (thiếu token)'}</p>
          <p className="alert-text">
            {poll.enabled
              ? poll.error === null
                ? '—'
                : describeFailure(poll.error)
              : 'mọi route /api/** trả 401 khi thiếu token — dán DASHBOARD_AUTH_TOKEN vào ô ở đầu trang rồi bấm “Áp dụng token”.'}
          </p>
        </section>
      ) : null}
    </>
  );
}
