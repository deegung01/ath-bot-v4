/**
 * P9-4 §3 — `id="chart"`: khối BIỂU ĐỒ trong phần CHI TIẾT ĐẦY ĐỦ.
 *
 * Khung biểu đồ (widget TradingView + watchdog + dự phòng Lightweight Charts từ `/vendor`) nằm ở
 * `components/TradingViewWrapper.tsx` — Panel 2 và khối này dùng CHUNG một cài đặt, không nhân bản logic.
 * Khối này chỉ thêm phần CHI TIẾT kiểm chứng được: đối chiếu 2 nguồn, cờ `degraded`, số nến, ghi chú symbol.
 */

import type { ReactNode } from 'react';

import { CANDLE_BARS, TV_FALLBACK_NOTE, tvSymbolNote, type ChartPair } from '../chart/tv';
import { int, num, value } from '../format';
import type { Poll } from '../poll';
import type { CandlesPayload, V3SignalPayload, V4SignalPayload } from '../types';
import { TradingViewWrapper } from '../components/TradingViewWrapper';
import { Row, Section } from '../components/ui';

export function ChartSection({
  candles,
  tf,
  onTfChange,
  pair = 'ETH-USDT',
  v4Signal,
  v3Signal
}: {
  readonly candles: Poll<CandlesPayload>;
  readonly tf: string;
  readonly onTfChange: (tf: string) => void;
  readonly pair?: ChartPair;
  readonly v4Signal?: Poll<V4SignalPayload>;
  readonly v3Signal?: Poll<V3SignalPayload>;
}): ReactNode {
  const c = candles.data;

  return (
    <Section
      id="chart"
      title="§3 Biểu đồ nến — Lightweight Charts Nội bộ (dữ liệu chi tiết)"
      subtitle="Nến ĐÃ ĐÓNG của bot từ /api/candles; lớp phủ V4 (EMA 168/480, Entry, Hard SL, Chandelier Stop); 100% /vendor nội bộ"
      poll={candles}
      what="dữ liệu nến (/api/candles)"
      scroll
    >
      <TradingViewWrapper
        candles={candles}
        tf={tf}
        onTfChange={onTfChange}
        pair={pair}
        height={190}
        v4Signal={v4Signal?.data ?? null}
        v3Signal={v3Signal?.data ?? null}
      />

      <p className="small">{tvSymbolNote(pair)}</p>
      <p className="small">
        Thư viện Lightweight Charts phục vụ từ /vendor trong chính máy này (0 CDN). Nếu thiếu dữ liệu: {TV_FALLBACK_NOTE}.
      </p>

      {c === null ? null : (
        <div className="chips">
          <Row k="khung thời gian trả về" v={value(c.timeframe)} />
          <Row
            k="số nến nhận / số nến xin"
            v={value(`${int(c.count, 'API không trả số nến', '').text} / ${int(c.requestedBars, 'API không trả số nến đã xin', '').text}`)}
            hint={`dashboard xin ${CANDLE_BARS} nến mỗi lần đọc`}
          />
          <Row k="nguồn nến" v={c.sources.length === 0 ? value('—', 'none', 'không nguồn nào trả nến') : value(c.sources.join(' + '))} />
          <Row
            k="đối chiếu 2 nguồn"
            v={
              c.comparison === null
                ? value('—', 'none', 'chưa đối chiếu được 2 nguồn (thiếu một nguồn)')
                : value(`so được ${c.comparison.compared} mốc · lệch tối đa ${c.comparison.maxDeviationBps.toFixed(2)} bps · không khớp ${c.comparison.unmatched}`, c.degraded ? 'warn' : 'good')
            }
          />
          <Row k="cờ degraded (§114)" v={value(c.degraded ? 'DEGRADED — thiếu nguồn hoặc lệch quá trần' : 'ok — 2 nguồn trong trần', c.degraded ? 'warn' : 'good')} />
          <Row
            k="nến dùng để VẼ (đã sắp xếp + bỏ trùng mốc)"
            v={num(c.count, { digits: 0, suffix: ' nến', reason: 'chưa có nến nào để vẽ' })}
            hint="thư viện đòi dữ liệu tăng dần và không trùng mốc thời gian; dashboard xử lý TRƯỚC khi vẽ"
          />
        </div>
      )}
      {c !== null && c.count === 0 ? <p className="msg warn">/api/candles trả count = 0 ⇒ biểu đồ nội bộ để trống và nói rõ lý do (không vẽ biểu đồ rỗng im lặng).</p> : null}
    </Section>
  );
}
