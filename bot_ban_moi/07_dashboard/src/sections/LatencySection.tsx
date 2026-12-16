/**
 * P9-4 §1 — `id="latency"`: ĐỘ TRỄ 4 kênh + TUỔI QUOTE so với `MAX_QUOTE_AGE_MS`.
 *
 * Hai đại lượng KHÁC NHAU, phải nói rõ (DASHBOARD_SPEC §1):
 *  - **độ trễ** = một MẪU đo (ms) của một lần gọi → chỉ nói đường mạng RPC/feed nhanh hay chậm;
 *  - **tuổi quote** (`quoteAgeMs`) = dữ liệu giá đã cũ bao lâu → đây mới là thứ cổng `STALE_QUOTE` dùng.
 *
 * Kênh không đo được ⇒ `—` + LÝ DO, **KHÔNG hiện `0`** (`0` thật và "chưa đo" không phân biệt được).
 */

import type { ReactNode } from 'react';

import { Btn, Notes, Row, Section } from '../components/ui';
import { againstCap, duration, mergeNotes, msReading, safeRpcHost, utc, value } from '../format';
import type { Poll } from '../poll';
import type { DashboardStatus, LatencyReading, MarketPayload } from '../types';

/** Nhãn + nghĩa của từng kênh (để người vận hành không phải đoán con số nói về cái gì). */
const CHANNELS: readonly { readonly key: 'rpc' | 'okx' | 'kraken' | 'quoteSim'; readonly label: string; readonly hint: string }[] = [
  { key: 'rpc', label: 'RPC — eth_call gần nhất', hint: 'một lần gọi đọc factory getPool trên chain' },
  { key: 'okx', label: 'feed OKX', hint: 'một lần lấy ticker OKX' },
  { key: 'kraken', label: 'feed Kraken', hint: 'một lần lấy ticker Kraken' },
  { key: 'quoteSim', label: 'vòng quote → mô phỏng', hint: 'cả một lệnh thăm dò: quote (QuoterV2) rồi mô phỏng eth_call' }
];

export function LatencySection({
  market,
  status,
  nowMs
}: {
  readonly market: Poll<MarketPayload>;
  readonly status?: Poll<DashboardStatus>;
  readonly nowMs: number;
}): ReactNode {
  const m = market.data;
  const lat = m?.latency ?? null;
  const rpcEndpoints = status?.data?.host.rpc.endpoints ?? [];
  const notes = mergeNotes([lat?.notes]);
  const readings: readonly { readonly key: string; readonly label: string; readonly hint: string; readonly reading: LatencyReading | null }[] = CHANNELS.map((c) => ({
    key: c.key,
    label: c.label,
    hint: c.hint,
    reading: lat === null ? null : lat[c.key]
  }));
  const age = againstCap(lat?.quoteAgeMs ?? null, lat?.maxQuoteAgeMs ?? null, 'ms', 'chưa có quote trong tiến trình dashboard');

  return (
    <Section
      id="latency"
      title="§1 Độ trễ (một mẫu) · tuổi quote"
      poll={market}
      what="khối độ trễ (/api/market → latency)"
      right={<Btn onClick={market.refresh} title="Đọc lại /api/market ngay bây giờ">Đọc lại</Btn>}
    >
      {lat === null ? null : (
        <>
          {readings.map((r) => (
            <Row key={r.key} k={r.label} v={msReading(r.reading, r.label)} hint={r.hint} />
          ))}
          <hr />
          <Row k="tuổi QUOTE (thứ cổng STALE_QUOTE dùng)" v={age.value} flash />
          <Row k="trần tuổi quote (MAX_QUOTE_AGE_MS)" v={value(`${lat.maxQuoteAgeMs} ms`, 'none')} />
          <Row k="quote so với trần" v={age.verdict} />
          <Row k="đo lúc (UTC)" v={utc(lat.measuredAtMs, 'chưa có mốc đo')} />
          <Row
            k="tuổi của mốc đo"
            v={duration(lat.measuredAtMs === 0 ? null : Math.max(0, nowMs - lat.measuredAtMs), 'chưa có mốc đo')}
          />
          <Row k="nguồn" v={value(lat.source)} />
          <p className="small">
            đọc kèm: độ trễ là MỘT MẪU đo; tuổi quote là tuổi DỮ LIỆU GIÁ — cổng `STALE_QUOTE` chặn theo tuổi quote, không theo độ trễ.
          </p>
          <Notes label="ghi chú khối độ trễ" items={notes} />
        </>
      )}
      {rpcEndpoints.length > 0 ? (
        <div className="flex flex-col gap-2">
          <div className="lbl m-0">Multi-RPC Failover Endpoints (từ /api/status)</div>
          {rpcEndpoints.map((ep) => (
            <Row
              key={ep.label}
              k={`${ep.label} · ${safeRpcHost(ep.host)}${ep.active ? ' [ACTIVE]' : ''}`}
              v={msReading(
                {
                  ms: ep.latencyMs,
                  reason: ep.up === false ? `endpoint DOWN (lỗi ×${ep.consecutiveFailures})` : 'chưa có mẫu đo RPC'
                },
                ep.label
              )}
              hint={`Trạng thái: ${ep.up === null ? '—' : ep.up ? 'UP' : 'DOWN'} · Lỗi liên tiếp: ${ep.consecutiveFailures}`}
            />
          ))}
        </div>
      ) : null}
      {lat === null && market.error === null && market.enabled ? <p className="small">đang chờ bản đọc đầu tiên của /api/market…</p> : null}
    </Section>
  );
}
