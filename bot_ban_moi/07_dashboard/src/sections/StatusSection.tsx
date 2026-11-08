/**
 * P9-4 — KHỐI `id="status"` + `id="host"`: mọi chỉ báo §166 và chỉ báo HOST L1–L9.
 *
 * Nguồn: `/api/status` (≤ 3 s). Đây là khối DUY NHẤT biết MODE/LOCAL nên nó cũng là nơi nói rõ
 * dashboard đang nói chuyện với tiến trình nào. Giá trị `null` ⇒ `—` + lý do (không bao giờ `0`).
 */

import type { ReactNode } from 'react';

import { Btn, Notes, Row, Section } from '../components/ui';
import { codesText, duration, int, mergeNotes, num, str, usd, utc, value, word, type Value } from '../format';
import type { Poll } from '../poll';
import type { DashboardStatus } from '../types';

/** MODE: `LIVE` là trạng thái NGUY HIỂM (tiền thật) ⇒ cảnh báo; `PAPER`/`DRY` là trạng thái an toàn. */
function modeValue(mode: string): Value {
  const m = mode.toUpperCase();
  if (m === 'LIVE') return value(m, 'warn', null, 'tiền thật đang được dùng (nhãn: cẩn trọng)');
  if (m === 'PAPER') return value(m, 'good', null, 'sổ ảo, không phát giao dịch');
  if (m === 'DRY') return value(m, 'none', null, 'chạy khô, không phát giao dịch');
  return value(m, 'none');
}

function pct(v: number | null | undefined, reason: string): Value {
  if (v === null || v === undefined || !Number.isFinite(v)) return num(v, { digits: 1, suffix: ' %', reason });
  return num(v, { digits: 1, suffix: ' %', reason, tone: v < 10 ? 'bad' : v < 25 ? 'warn' : 'good' });
}

function bytes(v: number | null | undefined, reason: string): Value {
  if (v === null || v === undefined || !Number.isFinite(v)) return num(v, { digits: 0, suffix: ' B', reason });
  return value(`${v.toLocaleString('en-US')} B`, 'none', null, `byte chính xác: ${v}`);
}

export function StatusSection({ poll, nowMs }: { readonly poll: Poll<DashboardStatus>; readonly nowMs: number }): ReactNode {
  const s = poll.data;
  const notes = mergeNotes([s?.notes]);
  return (
    <Section
      id="status"
      title="Trạng thái vận hành — chỉ báo §166 + host"
      poll={poll}
      what="khối trạng thái (/api/status)"
      subtitle={
        s === null
          ? 'chưa có bản đọc /api/status (nhịp 3 s)'
          : `bản đọc lúc ${new Date(s.generatedAtMs).toISOString().replace('T', ' ').slice(0, 19)} UTC · tuổi bản đọc ${Math.max(0, nowMs - s.generatedAtMs)} ms · nhịp 3 s`
      }
      right={<Btn onClick={poll.refresh} title="Đọc lại /api/status ngay bây giờ">Đọc lại ngay</Btn>}
    >
      {s === null ? null : (
        <>
          <div className="chips">
            <Row k="MODE (LIVE/PAPER/DRY)" v={modeValue(s.mode)} hint="lấy từ Config — nguồn thẩm quyền, không suy từ log" />
            <Row k="LOCAL (chạy trên máy này)" v={word(s.local, 'YES — chỉ loopback', 'NO — KHÔNG đúng kỳ vọng', 'trường local thiếu')} />
            <Row k="TIER" v={str(s.tier, 'chưa đọc được ví read-only ⇒ không xác định tier')} />
            <FlashVRow k="EQUITY sổ ảo (USD)" v={usd(s.equityUsd, 'chưa có báo cáo lượt chạy (paper-summary.json) ⇒ không có equity')} />
            <Row k="VỐN TRIỂN KHAI (chain, USD)" v={usd(s.deployableUsd, 'chưa đọc được ví read-only trên chain')} />
            <Row k="GAS_READY / GAS_STARVED" v={word(s.gasReady, 'GAS_READY', 'GAS_STARVED', 'chưa tính được gas/micro-mode (thiếu ví hoặc giá ETH)')} />
            <Row k="GAS — lý do" v={str(s.gasReason, 'chưa có lý do gas (gasReady = null)')} />
            <Row k="DỰ TRỮ GAS (USD)" v={usd(s.gasReserveUsd, 'chưa đọc được reserve gas', 2)} />
            <Row k="MICRO_MODE" v={word(s.microMode, 'ON', 'OFF', 'chưa suy được micro-mode (thiếu tier/notional)')} />
            <Row k="GIÁ ETH (mid 2 nguồn)" v={usd(s.ethUsd, 'chưa lấy được mid 2 nguồn (feed)', 2)} />
            <Row k="TUỔI FEED" v={duration(s.feedAgeMs, 'chưa có feed ⇒ không có tuổi')} />
            <Row
              k="NGUỒN FEED"
              v={s.feedSources === null || s.feedSources.length === 0 ? value('—', 'none', 'không có nguồn feed nào báo về', 'chưa có nguồn feed') : value(s.feedSources.join(' + '))}
            />
            <Row k="QUOTE_AGE (cổng STALE_QUOTE)" v={duration(s.quoteAgeMs, 'chưa có quote trong tiến trình này (KHÔNG gán 0)')} />
            <Row
              k="DEGRADED (§114)"
              v={word(s.degraded, 'DEGRADED — 1 nguồn hoặc lệch quá trần', 'ok — 2 nguồn trong trần', 'chưa kết luận được (thiếu nguồn)')}
            />
            <Row k="BROADCASTS (đã CỐ ghi ra chain)" v={int(s.broadcasts, 'chưa có báo cáo lượt chạy', ' chu kỳ')} hint="§134: ở PAPER con số này phải = 0" />
            <Row k="RISK_STATE" v={str(s.riskState, 'chưa có nguồn cho RISK_STATE')} />
            <Row k="CIRCUIT_BREAKER" v={str(s.circuitBreaker, 'chưa có nguồn cho CIRCUIT_BREAKER')} />
            <Row k="ROUTING" v={str(s.routing, 'chưa có nguồn cho ROUTING')} hint="§166 (E1): phải đọc CLASSIC" />
            <Row k="APPROVAL_STATE (cả 2 allowance)" v={str(s.approvalState, 'chưa đọc được allowance trên chain')} />
            <Row
              k="PENDING_TX"
              v={s.pendingTx === null ? value('—', 'none', 'KHÔNG đọc được SQLite ⇒ không xác minh được có tx chờ hay không (không báo “không có”)') : value(s.pendingTx ? `CÓ (${s.pendingTxCount ?? '—'})` : 'không', s.pendingTx ? 'warn' : 'good')}
            />
            <Row k="ALERTS (tổng)" v={int(s.alerts.total, 'chưa có báo cáo lượt chạy', ' alert')} />
            <Row k="MÃ ALERT" v={codesText(s.alerts.codes, 'chưa có báo cáo lượt chạy ⇒ chưa có bảng mã alert')} />
            <Row k="ALERT — thời điểm" v={utc(s.alerts.atMs, 'chưa có thời điểm alert (chưa có báo cáo)')} />
            <Row
              k="SỔ ẢO — lượt chạy gần nhất"
              v={
                s.ledger === null
                  ? value('—', 'none', 'chưa có báo cáo lượt chạy ⇒ không có sổ ảo')
                  : value(`${int(s.ledger.trades, '', '').text}/${int(s.ledger.wins, '', '').text}/${int(s.ledger.losses, '', '').text} (lệnh/thắng/thua)`, 'none', null, `equity ${s.ledger.initialEquityUsd ?? '—'} → ${s.ledger.finalEquityUsd ?? '—'} USD`)
              }
            />
          </div>

          <h3 id="host">Host L1–L9 · nhịp tim · đĩa · backup · RPC · egress</h3>
          <div className="chips">
            <Row
              k="SERVICE_RUNNING (suy từ nhịp tim)"
              v={word(
                s.host.serviceRunning,
                'RUNNING (nhịp tim còn tươi)',
                'STOPPED (nhịp tim cũ)',
                'không có file nhịp tim ⇒ KHÔNG bịa “đang chạy”'
              )}
            />
            <Row k="UPTIME (tiến trình API)" v={duration(s.host.uptimeMs, 'chưa đọc được uptime tiến trình')} />
            <Row k="MÃ THOÁT GẦN NHẤT" v={int(s.host.lastExitCode, 'chưa có mã thoát nào được ghi', '')} />
            <Row k="TUỔI NHỊP TIM" v={duration(s.host.heartbeatAgeMs, 'chưa có file nhịp tim ⇒ không có tuổi')} />
            <Row k="FILE NHỊP TIM" v={str(s.host.heartbeatFile, 'không có đường dẫn file nhịp tim')} />
            <Row k="ĐĨA TRỐNG" v={pct(s.host.diskFreePct, 'chưa đọc được dung lượng đĩa')} />
            <Row k="DB / WAL" v={value(`${bytes(s.host.dbSizeBytes, 'chưa đọc được kích thước DB').text} / ${bytes(s.host.walSizeBytes, 'chưa đọc được kích thước WAL').text}`)} />
            <Row k="LỆCH ĐỒNG HỒ" v={num(s.host.clockSkewMs, { digits: 0, suffix: ' ms', reason: 'chưa đo được lệch đồng hồ' })} />
            <Row
              k="WATCHDOG"
              v={value(
                `${s.host.watchdog.enabled ? 'enabled' : 'disabled'} · armed ${s.host.watchdog.armed === null ? '—' : s.host.watchdog.armed ? 'YES' : 'NO'} · restarts24h ${s.host.watchdog.restarts24h === null ? '—' : s.host.watchdog.restarts24h}`,
                s.host.watchdog.armed === null ? 'none' : 'good'
              )}
            />
            <Row k="WATCHDOG — ghi chú" v={str(s.host.watchdog.note, 'không có ghi chú watchdog')} />
            <Row k="BACKUP — lần OK gần nhất" v={utc(s.host.backup.lastOkAtMs, 'chưa có backup nào được ghi nhận')} />
            <Row k="BACKUP — kích thước" v={bytes(s.host.backup.lastSizeBytes, 'chưa có kích thước backup')} />
            <Row k="BACKUP — kỳ tới" v={utc(s.host.backup.nextDueAtMs, 'chưa tính được kỳ backup tới')} />
            <Row
              k="RPC — primary / fallback"
              v={value(
                `${s.host.rpc.primaryUp === null ? '—' : s.host.rpc.primaryUp ? 'UP' : 'DOWN'} / ${s.host.rpc.fallbackUp === null ? '—' : s.host.rpc.fallbackUp ? 'UP' : 'DOWN'}`,
                s.host.rpc.primaryUp === null ? 'none' : s.host.rpc.primaryUp ? 'good' : 'bad'
              )}
            />
            <Row k="RPC — lần OK gần nhất" v={utc(s.host.rpc.lastOkAtMs, 'chưa có lần gọi RPC nào thành công')} />
            <Row k="EGRESS vi phạm (phải = 0)" v={int(s.host.egressViolations, 'chưa đọc được bộ đếm egress', '')} />
          </div>

          <h3>Nguồn của từng nhóm số (API tự khai)</h3>
          <div className="sources">
            {Object.entries(s.sources).map(([k, text]) => (
              <div className="row" key={k}>
                <span className="k">{k}</span>
                <span className="v none">
                  <span className="num">{text}</span>
                </span>
              </div>
            ))}
          </div>

          <Notes label="ghi chú nguồn của /api/status (lý do của mọi giá trị “—”)" items={notes} />
        </>
      )}
    </Section>
  );
}

/** Hàng có số nháy khi đổi (dùng cho equity — số người vận hành hay nhìn): cùng luật bố cục của `Row`. */
function FlashVRow({ k, v }: { readonly k: string; readonly v: Value }): ReactNode {
  return <Row k={k} v={v} flash />;
}
