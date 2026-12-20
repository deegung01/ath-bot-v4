/**
 * P9-4 §7 — `id="liquidity"`: nhãn BẮT BUỘC **"TVL/thanh khoản pool (spot)"**.
 *
 * Bản chất (DASHBOARD_SPEC §7): đây là pool **SPOT** (AMM) ⇒ **KHÔNG có open interest / funding** như perp.
 * Thứ có thật và hiển thị được: `liquidity()` · lượng token 2 bên pool · `reserveUsd` (TVL) ·
 * độ sâu quanh giá (`depth.notionalUsd`, `depth.impactBps`). Số kiểu perp cần nguồn thứ ba NGOÀI allowlist
 * ⇒ `perpNote` của API được in NGUYÊN VĂN để không ai tưởng là thiếu sót.
 */

import type { ReactNode } from 'react';

import { Btn, Notes, Row, Section } from '../components/ui';
import { mergeNotes, num, rawInt, shortAddrText, usd, value } from '../format';
import type { Poll } from '../poll';
import type { LiquidityPayload, MarketPayload } from '../types';

/** Nhãn của spec — dùng khi API không trả `label` (không bao giờ để ô nhãn trắng). */
const FALLBACK_LABEL = 'TVL/thanh khoản pool (spot)';

export function LiquiditySection({ market }: { readonly market: Poll<MarketPayload> }): ReactNode {
  const liq: LiquidityPayload | null = market.data?.liquidity ?? null;
  const notes = mergeNotes([liq?.notes]);

  return (
    <Section
      id="liquidity"
      title={`Thanh khoản pool — ${liq?.label ?? FALLBACK_LABEL}`}
      subtitle="pool SPOT (AMM) — số tương đương của “lãi suất mở” ở đây là TVL + độ sâu quanh giá + lượng token 2 bên"
      poll={market}
      what="khối thanh khoản (/api/market → liquidity)"
      right={<Btn onClick={market.refresh} title="Đọc lại /api/market ngay bây giờ">Đọc lại</Btn>}
    >
      {liq === null ? null : (
        <>
          <Row
            k="TVL/thanh khoản pool (spot) — USD"
            v={usd(liq.reserveUsd, 'thiếu giá USD của một trong hai token (hoặc thiếu balanceOf) ⇒ TVL để trống, không cộng một nửa', 2)}
          />
          <Row k="liquidity() RAW" v={rawInt(liq.liquidityRaw, 'chưa đọc được liquidity() của pool đang chọn')} hint="số nguyên thô do contract trả về (uint128), không quy đổi" />
          <Row
            k="token0 — lượng trong pool"
            v={liq.reserve0 === null ? value('—', 'none', 'chưa đọc được balanceOf(pool) của token0') : value(`${liq.reserve0Units === null ? '(không quy được theo decimals)' : liq.reserve0Units.toFixed(6)} · RAW ${liq.reserve0}`, 'none', null, `RAW: ${liq.reserve0}`)}
          />
          <Row
            k="token1 — lượng trong pool"
            v={liq.reserve1 === null ? value('—', 'none', 'chưa đọc được balanceOf(pool) của token1') : value(`${liq.reserve1Units === null ? '(không quy được theo decimals)' : liq.reserve1Units.toFixed(6)} · RAW ${liq.reserve1}`, 'none', null, `RAW: ${liq.reserve1}`)}
          />
          <Row k="địa chỉ token0" v={liq.token0 === null ? value('—', 'none', 'chưa đọc được token0() của pool') : value(shortAddrText(liq.token0), 'none', null, liq.token0)} />
          <Row k="địa chỉ token1" v={liq.token1 === null ? value('—', 'none', 'chưa đọc được token1() của pool') : value(shortAddrText(liq.token1), 'none', null, liq.token1)} />
          <Row k="pool / fee" v={liq.pool === null ? value('—', 'none', 'chưa chọn được pool ⇒ chưa biết pool/fee') : value(`${shortAddrText(liq.pool)} · fee ${liq.fee === null ? '—' : liq.fee}`, 'none', null, `${liq.pool} · fee ${liq.fee ?? '—'}`)} />
          <Row
            k="độ sâu quanh giá — cỡ lệnh (USD)"
            v={usd(liq.depth.notionalUsd, 'chưa có lệnh thăm dò ⇒ chưa biết cỡ lệnh dùng để đo độ sâu', 2)}
          />
          <Row
            k="độ sâu quanh giá — trượt giá (bps)"
            v={num(liq.depth.impactBps, { digits: 2, suffix: ' bps', reason: 'chưa đo được trượt giá của lệnh thăm dò', tone: (liq.depth.impactBps ?? 0) > 100 ? 'warn' : 'good' })}
          />
          <p className="small">định nghĩa độ sâu (API khai): {liq.depth.definition}</p>
          <p className="small">vì sao KHÔNG có OI/funding: {liq.perpNote}</p>
          <Row k="nguồn khối" v={value(liq.source)} />
          <Notes label="ghi chú khối thanh khoản" items={notes} />
        </>
      )}
    </Section>
  );
}
