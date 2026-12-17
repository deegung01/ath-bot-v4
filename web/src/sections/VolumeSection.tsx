/**
 * P9-4 §6 — `id="volume"`: khối lượng 24h của cặp từ **nến 1H ĐÃ ĐÓNG** + số lệnh 24h + số chu kỳ.
 *
 * Ghi rõ NGAY TRÊN UI: "từ OKX + Kraken, nến đã đóng" — con số này KHÔNG phải khối lượng của một sàn nào
 * và cũng KHÔNG được suy từ log. Nếu chỉ có < 24 nến đã đóng thì số đang hiện là tổng của số nến ĐANG CÓ
 * (API ghi rõ trong `notes`), không được đọc thành "KL 24h trọn".
 */

import type { ReactNode } from 'react';

import { Btn, Notes, Row, Section } from '../components/ui';
import { int, mergeNotes, num, utc, value, word } from '../format';
import type { Poll } from '../poll';
import type { MarketPayload, Volume24hPayload } from '../types';

export function VolumeSection({ market }: { readonly market: Poll<MarketPayload> }): ReactNode {
  const v: Volume24hPayload | null = market.data?.volume24h ?? null;
  const notes = mergeNotes([v?.notes]);

  return (
    <Section
      id="volume"
      title="§6 Khối lượng 24h của cặp"
      subtitle="từ OKX + Kraken, nến ĐÃ ĐÓNG (cộng volume của các nến 1H đã đóng trong cửa sổ 24 h)"
      poll={market}
      what="khối KL24h (/api/market → volume24h)"
      right={<Btn onClick={market.refresh} title="Đọc lại /api/market ngay bây giờ">Đọc lại</Btn>}
    >
      {v === null ? null : (
        <>
          <Row k="KL 24h (nến đã đóng)" v={num(v.volume, { digits: 4, reason: 'không có nến 1H đã đóng nào ⇒ volume để trống (không hiện 0)' })} hint="cộng volume của các nến ĐÃ ĐÓNG trong cửa sổ, không phải khối lượng của một sàn" />
          <Row
            k="cửa sổ / số nến / khung"
            v={num(v.bars, { digits: 0, suffix: ` nến ${v.timeframe} trong ${v.windowHours} h`, reason: 'API không trả số nến đã dùng' })}
          />
          <Row k="nguồn nến (API khai)" v={v.sources.length === 0 ? value('—', 'none', 'không nguồn nào trả nến') : value(v.sources.join(' + '))} />
          <Row k="cờ degraded (§114)" v={word(v.degraded, 'DEGRADED — chỉ 1 nguồn hoặc lệch quá trần', 'ok — 2 nguồn trong trần', 'chưa kết luận được (chưa có nến)')} />
          <Row k="cửa sổ — từ (UTC)" v={utc(v.fromMs, 'không có nến đầu ⇒ chưa có mốc bắt đầu cửa sổ')} />
          <Row k="cửa sổ — đến (UTC)" v={utc(v.toMs, 'không có nến cuối ⇒ chưa có mốc kết thúc cửa sổ')} />
          <Row k="số lệnh 24h (bảng txs)" v={int(v.orders24h, 'chưa đọc được SQLite (bảng txs) ⇒ không biết số lệnh 24h', ' lệnh')} />
          <Row k="số chu kỳ 24h" v={int(v.cycles24h, 'chưa đọc được SQLite (bảng cycles) ⇒ không biết số chu kỳ 24h', ' chu kỳ')} />
          <Row k="tổng số chu kỳ trong DB" v={int(v.cyclesTotal, 'chưa đọc được SQLite ⇒ không biết tổng số chu kỳ', ' chu kỳ')} />
          <Row k="nguồn khối" v={value(v.source)} />
          <Notes label="ghi chú khối KL24h" items={notes} />
        </>
      )}
    </Section>
  );
}
