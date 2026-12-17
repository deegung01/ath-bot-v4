/**
 * P9-4 — khối `id="alerts"` và khối `id="notes"`.
 *
 * `#notes` gộp **notes của status + market + ledger** (đúng yêu cầu của brief §2) — đây là chỗ người vận hành
 * đọc LÝ DO của mọi giá trị `—` trên trang, nên nó hiện LUÔN (không phải tooltip) và không cắt nội dung.
 *
 * `#alerts` đọc `/api/alerts` (nhịp 15 s — alert chỉ đổi sau mỗi LƯỢT CHẠY) và luôn đối chiếu với bản sao
 * trong `/api/status`; lệch nhau thì NÓI RA chứ không im lặng.
 */

import type { ReactNode } from 'react';

import { Btn, Notes, Row, Section } from '../components/ui';
import { codesText, int, mergeNotes, str, utc, value } from '../format';
import type { Poll } from '../poll';
import type { AlertsPayload, DashboardStatus, LedgerPayload, MarketPayload } from '../types';

export function AlertsSection({
  alerts,
  status
}: {
  readonly alerts: Poll<AlertsPayload>;
  readonly status: Poll<DashboardStatus>;
}): ReactNode {
  const a = alerts.data;
  const s = status.data;
  const fromStatusTotal = s?.alerts.total ?? null;
  const mismatch = a !== null && fromStatusTotal !== null && a.total !== fromStatusTotal;

  return (
    <Section
      id="alerts"
      title="Alerts (báo cáo lượt chạy gần nhất)"
      subtitle="tổng số alert + mã alert; API không có alert ⇒ nói rõ không có, không suy diễn"
      poll={alerts}
      what="khối alert (/api/alerts)"
      right={
        <span className="filters">
          <Btn onClick={alerts.refresh} title="Đọc lại /api/alerts ngay bây giờ">
            Đọc lại
          </Btn>
        </span>
      }
    >
      {a === null ? null : (
        <>
          <Row k="tổng số alert" v={int(a.total, 'API không trả tổng số alert', ' alert')} />
          <Row k="mã alert (mã × số lần)" v={codesText(a.codes, 'API không trả bảng mã alert')} />
          <Row k="thời điểm alert (UTC)" v={utc(a.atMs, 'chưa có thời điểm alert (chưa có báo cáo lượt chạy)')} />
          <Row k="runId của lượt chạy" v={str(a.runId, 'chưa có runId (chưa có báo cáo lượt chạy)')} />
          <Row k="nguồn" v={str(a.source, 'API không nêu nguồn alert')} />
          <Row k="ghi chú của API" v={str(a.note, 'không có ghi chú (nghĩa là đọc được báo cáo)')} />
          <Row
            k="đối chiếu với /api/status"
            v={
              fromStatusTotal === null
                ? value('—', 'none', 'khối trạng thái chưa có số alert để đối chiếu')
                : mismatch
                  ? value(`LỆCH: /api/alerts = ${a.total} nhưng /api/status = ${fromStatusTotal} — hai route đọc ở hai thời điểm khác nhau`, 'warn')
                  : value(`khớp: ${a.total} (cả hai route cùng con số)`, 'good')
            }
          />
        </>
      )}
    </Section>
  );
}

export function NotesSection({
  status,
  market,
  ledger
}: {
  readonly status: Poll<DashboardStatus>;
  readonly market: Poll<MarketPayload>;
  readonly ledger: Poll<LedgerPayload>;
}): ReactNode {
  const statusNotes = status.data?.notes ?? [];
  const marketNotes = market.data?.notes ?? [];
  const ledgerNotes = mergeNotes([ledger.data?.notes, ledger.data?.note === null || ledger.data?.note === undefined ? null : [ledger.data.note]]);
  const all = mergeNotes([statusNotes, marketNotes, ledgerNotes]);

  return (
    <Section
      id="notes"
      title="Ghi chú nguồn — vì sao có mọi giá trị “—”"
      subtitle="gộp notes của /api/status + /api/market + /api/ledger (brief §2). Mỗi dòng là LÝ DO của (các) giá trị đang để trống; không có dòng nào nghĩa là mọi nguồn đều đọc được."
      scroll
    >
      <table>
        <thead>
          <tr>
            <th>nhóm nguồn</th>
            <th className="n">số dòng</th>
            <th>trạng thái đọc</th>
          </tr>
        </thead>
        <tbody>
          <tr>
            <td>/api/status</td>
            <td className="n">{statusNotes.length}</td>
            <td>{status.error === null ? (status.data === null ? 'chưa có bản đọc' : 'đọc được') : `LỖI: ${status.error.code}`}</td>
          </tr>
          <tr>
            <td>/api/market</td>
            <td className="n">{marketNotes.length}</td>
            <td>{market.error === null ? (market.data === null ? 'chưa có bản đọc' : 'đọc được') : `LỖI: ${market.error.code}`}</td>
          </tr>
          <tr>
            <td>/api/ledger</td>
            <td className="n">{ledgerNotes.length}</td>
            <td>{ledger.error === null ? (ledger.data === null ? 'chưa có bản đọc' : 'đọc được') : `LỖI: ${ledger.error.code}`}</td>
          </tr>
        </tbody>
      </table>
      <Notes label={`lý do đã gộp và bỏ trùng (${all.length} dòng)`} items={all} />
    </Section>
  );
}
