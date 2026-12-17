/**
 * TradesTable — Dual-tab virtualized sổ lệnh & 12-state Order FSM (`ROW_H = 32`, `VIEW_H = 320`):
 *  - Tab 1 (`Lịch sử khớp`): `/api/ledger` (bộ lọc Hôm nay / 7 ngày / Tất cả, CSV export, Tổng PnL).
 *  - Tab 2 (`Sổ lệnh FSM`): `/api/orders` 12-state FSM (`CREATED`..`CONFIRMED`..`EXPIRED`..`UNKNOWN`),
 *    link Arbiscan/Solscan (từ URL do API trả), `nonce`/`lastValidBlockHeight`, `errorCode`/`errorMessage`.
 */

import { useState, type ReactNode } from 'react';

import { describeFailure } from '../api';
import { amount, duration, int, mergeNotes, str, usd, utc, value, type Value } from '../format';
import type { Poll } from '../poll';
import type { LedgerPayload, LedgerRow, OrderFsmRow, OrdersPayload } from '../types';
import { useVirtualRows } from '../useVirtualRows';
import { TxHashLink } from './TxHashLink';
import { Btn, Notes } from './ui';
import { Skeleton } from './Skeleton';

/** Chiều cao hàng (px) — hằng số để phép ảo hoá khớp đúng với CSS (`.trades td { height: 32px }`). */
const ROW_H = 32;
/** Chiều cao khung nhìn (px) — bảng tự cuộn BÊN TRONG thẻ, không kéo cả trang. */
const VIEW_H = 320;

const TRADE_RANGES: readonly { readonly id: string; readonly label: string }[] = [
  { id: 'today', label: 'Hôm nay' },
  { id: '7d', label: '7 ngày' },
  { id: 'all', label: 'Tất cả' }
];

interface SideView {
  readonly text: string;
  readonly cls: string;
}

function sideOf(r: LedgerRow): SideView {
  const raw = `${r.kind} ${r.intentType ?? ''}`.toUpperCase();
  if (raw.includes('BUY') || raw.includes('ENTRY')) return { text: 'BUY', cls: 'side side-buy' };
  if (raw.includes('EXIT')) return { text: 'EXIT', cls: 'side side-exit' };
  if (raw.includes('SELL')) return { text: 'SELL', cls: 'side side-sell' };
  return { text: `${r.kind.toUpperCase() || 'KHÔNG RÕ'} (không nhận dạng được chiều)`, cls: 'side' };
}

function orderSideView(side: string): SideView {
  const s = side.toUpperCase();
  if (s === 'BUY' || s === 'ENTRY') return { text: 'BUY', cls: 'side side-buy' };
  if (s === 'EXIT' || s === 'SELL') return { text: s, cls: 'side side-exit' };
  return { text: s || '—', cls: 'side' };
}

/** Trạng thái Ledger: CHỮ + ký hiệu — DESIGN_RULES §1. */
function stateValue(r: LedgerRow): Value {
  const s = r.state.toUpperCase();
  if (s === 'CONFIRMED' || s === 'SUCCESS' || s === 'MINED' || s === 'CLOSED') return value(`${s} — KHỚP`, 'good', null, r.stateSource);
  if (s === 'PENDING' || s === 'BROADCAST' || s === 'SUBMITTED' || s === 'OPEN' || s === 'QUEUED') return value(`${s} — CHỜ`, 'warn', null, r.stateSource);
  if (s === 'FAILED' || s === 'REVERTED' || s === 'REVERT' || s === 'DROPPED' || s === 'ERROR') return value(`${s} — LỖI`, 'bad', null, r.stateSource);
  return value(`${s} — chưa xếp loại`, 'none', null, r.stateSource);
}

/** 12-state Order FSM mapping: chữ + ký hiệu ▲/●/▼ */
function orderStatusValue(status: string): Value {
  const s = status.toUpperCase();
  if (s === 'CONFIRMED') return value('▲ CONFIRMED', 'good', null, 'Giao dịch đã xác nhận trên chain');
  if (s === 'FAILED' || s === 'REVERTED' || s === 'EXPIRED' || s === 'CANCELLED') {
    return value(`▼ ${s}`, 'bad', null, `Trạng thái kết thúc lỗi/huỷ: ${s}`);
  }
  if (
    s === 'CREATED' ||
    s === 'QUOTED' ||
    s === 'APPROVED' ||
    s === 'SIGNED' ||
    s === 'BROADCAST' ||
    s === 'CONFIRMING' ||
    s === 'UNKNOWN'
  ) {
    return value(`● ${s}`, 'warn', null, s === 'UNKNOWN' ? 'Cần RecoveryGate đối chiếu lại' : `Đang xử lý (${s})`);
  }
  return value(`● ${s || '—'}`, 'none', null, 'Trạng thái FSM');
}

function miss(r: LedgerRow, field: string): string {
  return r.missing.includes(field)
    ? `cột ${field} không có nguồn trong schema đang đọc (${r.missing.join(', ')}) — xem ghi chú dưới bảng`
    : `nguồn không trả giá trị ${field} cho hàng này`;
}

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
  return value(`${mark}${usd(v, 'chưa có số PnL', 6).text}`, tone, null, 'PnL thực hiện ròng (Net Realized PnL)');
}

function csvEscape(val: string | number | null | undefined): string {
  if (val === null || val === undefined) return '';
  const s = String(val);
  if (s.includes(',') || s.includes('"') || s.includes('\n')) {
    return `"${s.replace(/"/g, '""')}"`;
  }
  return s;
}

function exportTradesCsv(rows: readonly LedgerRow[]): void {
  const header = [
    'thoi_gian_utc',
    'chieu',
    'ma_lenh',
    'trang_thai',
    'tx_hash',
    'amount_in',
    'amount_out',
    'gia_khop',
    'gia_tri_usd',
    'pnl_usd'
  ].join(',');
  const lines = rows.map((r) =>
    [
      utc(r.atMs, '').text,
      sideOf(r).text,
      r.code ?? '',
      r.state,
      r.txHash ?? '',
      r.amountIn ?? '',
      r.amountOut ?? '',
      r.fillPrice ?? '',
      r.valueUsd ?? '',
      r.realizedPnlUsd ?? ''
    ]
      .map(csvEscape)
      .join(',')
  );
  const blob = new Blob(['\uFEFF' + [header, ...lines].join('\n')], {
    type: 'text/csv;charset=utf-8;'
  });
  const url = URL.createObjectURL(blob);
  const a = document.createElement('a');
  a.href = url;
  a.download = 'ath-bot-trades.csv';
  document.body.appendChild(a);
  a.click();
  document.body.removeChild(a);
  URL.revokeObjectURL(url);
}

function renderOrderTxCell(order: OrderFsmRow, fallbackExplorer: string | null): ReactNode {
  const txText = order.txHashShort ?? order.txHash;
  const explorerHref =
    order.explorerUrl && order.explorerUrl !== ''
      ? order.explorerUrl
      : order.txHash && fallbackExplorer
        ? `${fallbackExplorer}${order.txHash}`
        : null;
  const metaTitle = [
    order.txHash ? `Tx: ${order.txHash}` : null,
    order.nonce !== null ? `Nonce: ${order.nonce}` : null,
    order.lastValidBlockHeight !== null ? `LastValidBlock: ${order.lastValidBlockHeight}` : null
  ]
    .filter((x): x is string => x !== null)
    .join(' · ');

  if (!txText) {
    return (
      <span className="pnl-flat" title={metaTitle || 'Chưa có tx hash'}>
        {order.nonce !== null ? `#${order.nonce}` : order.lastValidBlockHeight !== null ? `BH ${order.lastValidBlockHeight}` : '—'}
      </span>
    );
  }
  if (explorerHref !== null) {
    return (
      <a
        className="font-mono"
        href={explorerHref}
        target="_blank"
        rel="noopener noreferrer"
        title={metaTitle || txText}
        aria-label={`tx ${order.txHash ?? txText} — mở explorer trong tab mới`}
      >
        {txText}
      </a>
    );
  }
  return (
    <span className="font-mono" title={metaTitle || txText}>
      {txText}
    </span>
  );
}

export interface TradesTableProps {
  readonly poll: Poll<LedgerPayload>;
  readonly orders?: Poll<OrdersPayload>;
  readonly range: string;
  readonly onRangeChange: (range: string) => void;
  readonly nowMs: number;
}

export function TradesTable({ poll, orders, range, onRangeChange, nowMs }: TradesTableProps): ReactNode {
  const [subTab, setSubTab] = useState<'trades' | 'orders'>('trades');

  const l = poll.data;
  const rows: readonly LedgerRow[] = l?.rows ?? [];
  const v = useVirtualRows(rows.length, ROW_H, VIEW_H);

  const ordPayload = orders?.data ?? null;
  const orderRows: readonly OrderFsmRow[] = ordPayload?.orders ?? [];
  const ov = useVirtualRows(orderRows.length, ROW_H, VIEW_H);

  const note = rows[0]?.note;
  const notes = mergeNotes([l?.notes, note === undefined ? null : [note]]);
  const totals = l?.totals ?? null;
  const pnl = totals?.pnlUsd ?? null;
  const pnlCls = pnl === null ? 'none' : pnl > 0 ? 'good' : pnl < 0 ? 'bad' : 'none';
  const rangeLabel = TRADE_RANGES.find((r) => r.id === range)?.label ?? range;
  const explorerBase = ordPayload?.explorer ?? l?.explorer ?? null;

  const isTradesTab = subTab === 'trades';
  const activeLoading = isTradesTab ? poll.loading : Boolean(orders?.loading);
  const handleRefresh = (): void => {
    if (isTradesTab) {
      poll.refresh();
    } else {
      orders?.refresh();
    }
  };

  return (
    <section className="card flex flex-col gap-3 min-w-0" aria-labelledby="trades-heading">
      <div className="flex items-center justify-between gap-2 flex-wrap min-w-0">
        <div className="flex items-center gap-2 flex-wrap min-w-0">
          <h2 id="trades-heading" className="lbl m-0">
            Sổ lệnh &amp; Giao dịch
          </h2>
          <div className="filters" role="tablist" aria-label="Chuyển bảng lịch sử khớp và sổ lệnh FSM">
            <Btn
              small
              role="tab"
              selected={subTab === 'trades'}
              onClick={() => setSubTab('trades')}
              ariaLabel="Xem lịch sử khớp lệnh"
            >
              Lịch sử khớp ({rows.length})
            </Btn>
            <Btn
              small
              role="tab"
              selected={subTab === 'orders'}
              onClick={() => setSubTab('orders')}
              ariaLabel="Xem sổ lệnh 12-state Order FSM"
            >
              Sổ lệnh FSM ({orderRows.length})
            </Btn>
          </div>
        </div>

        <span className="filters" role="group" aria-label="bộ lọc và thao tác bảng giao dịch">
          {isTradesTab
            ? TRADE_RANGES.map((r) => (
                <Btn small key={r.id} onClick={() => onRangeChange(r.id)} pressed={range === r.id} title={`Lọc giao dịch: ${r.label}`} ariaLabel={`Lọc giao dịch ${r.label}`}>
                  {r.label}
                </Btn>
              ))
            : null}
          <Btn
            small
            onClick={handleRefresh}
            disabled={activeLoading}
            title={activeLoading ? 'đang đọc lại…' : isTradesTab ? 'Đọc lại /api/ledger ngay bây giờ' : 'Đọc lại /api/orders ngay bây giờ'}
            ariaLabel={isTradesTab ? 'Đọc lại sổ giao dịch' : 'Đọc lại sổ lệnh FSM'}
          >
            {activeLoading ? 'Đang đọc…' : 'Đọc lại'}
          </Btn>
          {isTradesTab ? (
            <Btn
              small
              onClick={() => exportTradesCsv(rows)}
              disabled={rows.length === 0}
              title={rows.length === 0 ? 'Chưa có giao dịch để xuất' : 'Xuất danh sách giao dịch ra ath-bot-trades.csv'}
              ariaLabel="Xuất CSV sổ giao dịch"
            >
              Xuất CSV
            </Btn>
          ) : null}
        </span>
      </div>

      {isTradesTab ? (
        <>
          <div className="kv-row">
            <span className="kv-k">Tổng PnL ({rangeLabel})</span>
            <span className={`kv-v ${pnlCls === 'good' ? 'ok-text' : pnlCls === 'bad' ? 'bad-text' : ''}`}>
              {pnl === null
                ? '—'
                : `${pnl > 0 ? '▲ ' : pnl < 0 ? '▼ ' : '● '}${usd(pnl, 'chưa có báo cáo', 4).text}`}
            </span>
          </div>

          {!poll.enabled ? (
            <p className="s m-0">Nhập API Token ở trên để đọc sổ giao dịch.</p>
          ) : poll.error !== null && l === null ? (
            <p className="msg err m-0">Không đọc được /api/ledger: {describeFailure(poll.error)}</p>
          ) : l === null ? (
            poll.loading ? (
              <Skeleton rows={4} label={`đang tải sổ giao dịch (${rangeLabel})…`} />
            ) : (
              <p className="s m-0">Chưa có lệnh khớp trong bộ lọc {rangeLabel}.</p>
            )
          ) : rows.length === 0 ? (
            <p className="s m-0">Chưa có lệnh khớp trong bộ lọc {rangeLabel}.</p>
          ) : (
            <>
              {poll.error !== null ? (
                <p className="msg warn m-0">Nguồn đang lỗi — đang hiển thị bản đọc cũ.</p>
              ) : null}
              <div
                className="vscroll"
                style={{ height: `${VIEW_H}px` }}
                onScroll={(e) => v.onScroll(e)}
                tabIndex={0}
                aria-label="bảng giao dịch, cuộn để xem thêm (bảng ảo hoá)"
              >
                <table className="trades">
                  <caption>
                    hiển thị {v.start + 1}–{v.end}/{rows.length} dòng · lọc “{l.range}”
                  </caption>
                  <thead>
                    <tr>
                      <th>thời gian (UTC)</th>
                      <th>chiều · mã lệnh</th>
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
            </>
          )}

          <details className="details-disclosure">
            <summary>Ghi chú nguồn &amp; Explorer</summary>
            <div className="details-disclosure-body">
              <p className="s m-0">
                {totals === null
                  ? 'API không trả totals.'
                  : `Nguồn: ${str(totals.pnlSource, '—').text} · chu kỳ đóng: ${int(totals.cycles, '—', '').text} · tx: ${int(totals.txs, '—', '').text} · chờ: ${int(totals.pending, '—', '').text}`}
              </p>
              <p className="small m-0">
                Explorer: {l === null ? '— (chưa có bản đọc)' : l.explorer === '' ? '— (không trả)' : l.explorer}
                {l?.note === null || l?.note === undefined ? '' : ` · ${l.note}`}
              </p>
              <Notes label="ghi chú bảng giao dịch" items={notes} id="trades-notes" />
            </div>
          </details>
        </>
      ) : (
        <>
          {orders === undefined || !orders.enabled ? (
            <p className="s m-0">Nhập API Token ở trên để đọc sổ lệnh 12-state FSM (/api/orders).</p>
          ) : orders.error !== null && ordPayload === null ? (
            <p className="msg err m-0">Không đọc được /api/orders: {describeFailure(orders.error)}</p>
          ) : ordPayload === null ? (
            orders.loading ? (
              <Skeleton rows={4} label="đang tải sổ lệnh 12-state Order FSM…" />
            ) : (
              <p className="s m-0">Chưa có lệnh trong bảng `orders`.</p>
            )
          ) : (
            <>
              {orders.error !== null ? (
                <p className="msg warn m-0">Nguồn đang lỗi — đang hiển thị bản đọc cũ.</p>
              ) : null}
              {orderRows.length === 0 ? (
                <p className="s m-0">Chưa có bản ghi lệnh nào trong SQLite `orders`.</p>
              ) : (
                <div
                  className="vscroll"
                  style={{ height: `${VIEW_H}px` }}
                  onScroll={(e) => ov.onScroll(e)}
                  tabIndex={0}
                  aria-label="bảng sổ lệnh 12-state Order FSM (ảo hoá)"
                >
                  <table className="trades">
                    <caption>
                      hiển thị {ov.start + 1}–{ov.end}/{orderRows.length} lệnh FSM (/api/orders)
                    </caption>
                    <thead>
                      <tr>
                        <th>Cập nhật (UTC)</th>
                        <th>Cặp · Chiều</th>
                        <th>Trạng thái FSM</th>
                        <th>Tx / Nonce</th>
                        <th className="n">Vào → Ra (MinOut)</th>
                        <th>Lỗi / Mã</th>
                      </tr>
                    </thead>
                    <tbody>
                      {ov.topPad > 0 ? (
                        <tr aria-hidden="true">
                          <td colSpan={6} style={{ height: `${ov.topPad}px`, padding: 0, border: 0 }} />
                        </tr>
                      ) : null}
                      {orderRows.slice(ov.start, ov.end).map((o) => {
                        const side = orderSideView(o.side);
                        const st = orderStatusValue(o.status);
                        const errText =
                          o.errorCode || o.errorMessage
                            ? [o.errorCode, o.errorMessage].filter(Boolean).join(': ')
                            : '—';
                        return (
                          <tr key={o.id}>
                            <td title={`${utc(o.updatedMs, '—').text} UTC · clientOrderId: ${o.clientOrderId}`}>
                              {utc(o.updatedMs, '—').text.slice(11)}
                            </td>
                            <td title={`${o.network} · ${o.pair}${o.feeTier !== null ? ` · tier ${o.feeTier}` : ''}`}>
                              <span className="font-semibold text-[var(--text-primary)] mr-1">{o.pair}</span>
                              <span className={side.cls}>{side.text}</span>
                            </td>
                            <td title={st.title ?? undefined}>
                              <span className={st.tone === 'good' ? 'ok-text' : st.tone === 'bad' ? 'bad-text' : st.tone === 'warn' ? 'warn-text' : 'small'}>
                                {st.text}
                              </span>
                            </td>
                            <td>{renderOrderTxCell(o, explorerBase)}</td>
                            <td
                              className="n"
                              title={`In: ${o.amountIn} · MinOut: ${o.minAmountOut}${o.amountOut ? ` · Out: ${o.amountOut}` : ''}`}
                            >
                              {o.amountIn} → {o.amountOut ?? `≥${o.minAmountOut}`}
                            </td>
                            <td
                              className={o.errorCode || o.errorMessage ? 'bad-text' : 'pnl-flat'}
                              title={errText}
                            >
                              {errText}
                            </td>
                          </tr>
                        );
                      })}
                      {ov.bottomPad > 0 ? (
                        <tr aria-hidden="true">
                          <td colSpan={6} style={{ height: `${ov.bottomPad}px`, padding: 0, border: 0 }} />
                        </tr>
                      ) : null}
                    </tbody>
                  </table>
                </div>
              )}
            </>
          )}
        </>
      )}
    </section>
  );
}
