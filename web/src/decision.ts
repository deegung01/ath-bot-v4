/**
 * decision.ts — SUY RA "QUYẾT ĐỊNH ĐANG THẤY" (ENTRY / EXIT / NO_TRADE) từ dữ liệu THẬT của API.
 *
 * Đây là **phép chiếu trung thực** chứ không phải mô hình dự đoán:
 *  - nguồn DUY NHẤT nói "bot đang định làm gì" là `/api/market` → `swap.available` + `swap.side`;
 *  - các cổng (gate) chỉ **ĐỌC LẠI** giá trị + lý do mà API đã trả (`reasonCode`, `gasReady`,
 *    `pendingTx`, tuổi quote vs trần, `prices.agreed`) — dashboard KHÔNG tự định nghĩa lại ngưỡng;
 *  - thiếu dữ liệu ⇒ `NO_TRADE` kèm LÝ DO (không bao giờ suy ra "an toàn" từ chỗ trống);
 *  - có kế hoạch lệnh NHƯNG có cổng chặn ⇒ hạ xuống `NO_TRADE` và nêu rõ cổng nào chặn.
 *
 * Ghi chú ràng buộc dữ liệu: PnL TỪNG DÒNG của `/api/ledger` (`realizedPnlUsd`) chỉ có khi hàng có
 * bản ghi trong bảng `trades` (§4 — vế đã khớp của sổ ảo); hàng khác để `null` + tên trong `missing`
 * ⇒ bảng giao dịch in `—` + lý do, KHÔNG bịa số. Tổng PnL vẫn ở `totals.pnlUsd`.
 */

import { num, str, usd, value, type Value } from './format';
import { poolStatusLabel } from './labels';
import type { DashboardStatus, MarketPayload } from './types';

/** Ý định hiển thị trên thẻ quyết định (đúng 3 trạng thái chủ dự án yêu cầu). */
export type Intent = 'ENTRY' | 'EXIT' | 'NO_TRADE';

/** Trạng thái của một cổng (ánh xạ 1-1 sang `BadgeState` của `StatusBadge`). */
export type GateState = 'online' | 'offline' | 'warning' | 'idle';

/** Một điều kiện của bot, đọc THẲNG từ API (không tính lại). */
export interface Gate {
  readonly id: string;
  readonly label: string;
  readonly state: GateState;
  /** Giá trị thô hiện ra (mono). */
  readonly text: string;
  /** Lý do do API nêu (nguyên văn) khi cổng không đạt / chưa đọc được. */
  readonly note: string | null;
  /** `true` = cổng này đang CHẶN một lệnh mới. */
  readonly blocking: boolean;
  /** Nguồn của giá trị (để người vận hành kiểm chứng). */
  readonly from: 'status' | 'market';
}

export interface Decision {
  readonly intent: Intent;
  /** Dòng phụ 1 câu mô tả ý định đang thấy. */
  readonly headline: string;
  /** LÝ DO (luôn có, kể cả khi ENTRY/EXIT). */
  readonly reason: string;
  readonly gates: readonly Gate[];
  /** id của các cổng đang chặn (rỗng = không cổng nào chặn). */
  readonly blockers: readonly string[];
  readonly source: string;
  readonly atMs: number | null;
}

/** `swap.side` → ý định. Chỉ nhận các chuỗi mà API thật dùng; lạ ⇒ `null` (UI nói rõ, không đoán). */
function sideToIntent(side: string | null | undefined): Intent | null {
  if (side === null || side === undefined || side.trim() === '') return null;
  const s = side.toUpperCase();
  if (s === 'BUY' || s === 'ENTRY') return 'ENTRY';
  if (s === 'SELL' || s === 'EXIT') return 'EXIT';
  return null;
}

function modeGate(s: DashboardStatus): Gate {
  const m = s.mode.toUpperCase();
  const label = m === 'LIVE' ? 'Tiền thật' : m === 'PAPER' ? 'Thử nghiệm' : m === 'DRY' || m === 'DRY_RUN' ? 'Chạy thử' : m;
  return {
    id: 'mode',
    label: 'Chế độ',
    state: m === 'LIVE' ? 'warning' : m === 'PAPER' || m === 'DRY' || m === 'DRY_RUN' ? 'online' : 'idle',
    text: label,
    note: m === 'LIVE' ? 'Chế độ tiền thật đang bật — cần xác nhận kỹ.' : null,
    blocking: false,
    from: 'status'
  };
}

function gasGate(s: DashboardStatus): Gate {
  return {
    id: 'gas',
    label: 'Phí mạng',
    state: s.gasReady === null ? 'idle' : s.gasReady ? 'online' : 'offline',
    text: s.gasReady === null ? 'chưa tính được' : s.gasReady ? 'đủ phí' : 'thiếu phí',
    note: s.gasReason,
    blocking: s.gasReady === false,
    from: 'status'
  };
}

function pendingGate(s: DashboardStatus): Gate {
  return {
    id: 'pendingTx',
    label: 'Lệnh chờ',
    state: s.pendingTx === null ? 'idle' : s.pendingTx ? 'offline' : 'online',
    text: s.pendingTx === null ? 'chưa xác minh được' : s.pendingTx ? `có (${s.pendingTxCount ?? '—'})` : 'không',
    note: s.pendingTx === null ? 'Không đọc được sổ lệnh nên chưa xác minh được lệnh chờ.' : null,
    blocking: s.pendingTx === true,
    from: 'status'
  };
}

function alertsGate(s: DashboardStatus): Gate {
  const total = s.alerts.total;
  return {
    id: 'alerts',
    label: 'Cảnh báo',
    state: total === null ? 'idle' : total > 0 ? 'warning' : 'online',
    text: total === null ? 'chưa có báo cáo' : total > 0 ? `${total} cảnh báo` : 'không có',
    note: s.alerts.codes === null ? null : Object.entries(s.alerts.codes).map(([k, n]) => `${k}×${n}`).join(' · ') || 'không có cảnh báo',
    blocking: false,
    from: 'status'
  };
}

function quoteGate(m: MarketPayload): Gate {
  const age = m.latency.quoteAgeMs;
  const cap = m.latency.maxQuoteAgeMs;
  const blocked = age !== null && cap > 0 && age > cap;
  return {
    id: 'quoteAge',
    label: 'Độ tươi báo giá',
    state: age === null ? 'idle' : blocked ? 'offline' : 'online',
    text: age === null ? 'chưa có báo giá' : `${Math.round(age)} ms / trần ${Math.round(cap)} ms`,
    note: age === null ? 'Chưa có báo giá trong tiến trình này.' : blocked ? 'Báo giá cũ hơn ngưỡng an toàn nên đang tạm chặn.' : null,
    blocking: blocked,
    from: 'market'
  };
}

function feedGate(m: MarketPayload): Gate {
  return {
    id: 'feedAgreed',
    label: 'Đối chiếu 2 nguồn',
    state: m.prices.agreed === null ? 'idle' : m.prices.agreed ? 'online' : 'offline',
    text: m.prices.deviationBps === null ? (m.prices.agreed === null ? 'chưa kết luận' : m.prices.agreed ? 'đồng thuận' : 'không đồng thuận') : `lệch ${m.prices.deviationBps.toFixed(2)} bps / trần ${m.prices.capBps} bps`,
    note: m.prices.notes.length > 0 ? m.prices.notes[0] ?? null : null,
    blocking: m.prices.agreed === false,
    from: 'market'
  };
}

function poolGate(m: MarketPayload): Gate {
  const ok = m.pool.reasonCode === null;
  return {
    id: 'pool',
    label: 'Pool',
    state: ok ? 'online' : 'offline',
    text: ok ? `đã chọn (phí ${m.pool.selected?.fee ?? '—'})` : poolStatusLabel(m.pool.reasonCode),
    note: ok ? null : m.pool.reason,
    blocking: !ok,
    from: 'market'
  };
}

function swapGate(m: MarketPayload): Gate {
  const sw = m.swap;
  return {
    id: 'swap',
    label: 'Kế hoạch lệnh',
    state: sw.available ? 'online' : 'offline',
    text: sw.available ? `${sw.side} · $${sw.notionalUsd === null ? '—' : sw.notionalUsd.toFixed(4)}` : 'chưa có kế hoạch',
    note: sw.available ? sw.reason : sw.reason ?? 'Chưa có kế hoạch lệnh cho lần đọc này.',
    blocking: !sw.available,
    from: 'market'
  };
}

/**
 * Dựng thẻ quyết định. `status`/`market` là `null` khi chưa đọc được (chưa có token hoặc lỗi) ⇒
 * kết quả `NO_TRADE` kèm lý do, KHÔNG im lặng và KHÔNG suy diễn.
 */
export function buildDecision(status: DashboardStatus | null, market: MarketPayload | null): Decision {
  if (status === null && market === null) {
    return {
      intent: 'NO_TRADE',
      headline: 'CHƯA ĐỌC ĐƯỢC NGUỒN',
      reason: 'chưa có bản đọc /api/status và /api/market (thiếu token hoặc API chưa chạy) ⇒ chưa kết luận được gì.',
      gates: [],
      blockers: [],
      source: '—',
      atMs: null
    };
  }

  const gates: Gate[] = [];
  if (status !== null) gates.push(modeGate(status), gasGate(status), pendingGate(status), alertsGate(status));
  if (market !== null) gates.push(feedGate(market), quoteGate(market), poolGate(market), swapGate(market));
  const blockers = gates.filter((g) => g.blocking).map((g) => g.label);

  const atMs = market?.generatedAtMs ?? status?.generatedAtMs ?? null;
  const source = market === null
    ? 'nguồn: /api/status'
    : `nguồn: /api/market (swap: ${market.sources['swap'] ?? '—'} · pool: ${market.sources['pool'] ?? '—'} · giá: ${market.sources['prices'] ?? '—'})`;

  if (market === null) {
    return {
      intent: 'NO_TRADE',
      headline: 'THIẾU /api/market',
      reason: 'chưa đọc được /api/market ⇒ KHÔNG biết bot có kế hoạch lệnh nào (không suy diễn từ /api/status).',
      gates,
      blockers,
      source,
      atMs
    };
  }

  const sw = market.swap;
  if (!sw.available) {
    return {
      intent: 'NO_TRADE',
      headline: 'BOT KHÔNG CÓ KẾ HOẠCH LỆNH',
      reason: `swap.available = false — lý do API nêu: ${sw.reason ?? 'API không nêu lý do (xem ghi chú khối chi tiết swap)'}.`,
      gates,
      blockers,
      source,
      atMs
    };
  }

  const planned = sideToIntent(sw.side);
  if (planned === null) {
    return {
      intent: 'NO_TRADE',
      headline: 'KHÔNG NHẬN DẠNG ĐƯỢC Ý ĐỊNH',
      reason: `swap.available = true nhưng side = “${sw.side}” không nhận dạng được (chỉ nhận BUY/ENTRY/SELL/EXIT) ⇒ hiện NO_TRADE thay vì đoán.`,
      gates,
      blockers,
      source,
      atMs
    };
  }

  if (blockers.length > 0) {
    return {
      intent: 'NO_TRADE',
      headline: `KẾ HOẠCH ${planned} ĐANG BỊ CHẶN`,
      reason: `bot có kế hoạch ${planned} (side = ${sw.side}) nhưng ${blockers.length} cổng đang chặn: ${blockers.join(', ')} — xem từng cổng bên dưới.`,
      gates,
      blockers,
      source,
      atMs
    };
  }

  return {
    intent: planned,
    headline: planned === 'ENTRY' ? 'SẴN SÀNG VÀO LỆNH (không cổng nào chặn)' : 'SẴN SÀNG THOÁT LỆNH (không cổng nào chặn)',
    reason: `swap.available = true · side = ${sw.side} · notional $${sw.notionalUsd === null ? '—' : sw.notionalUsd.toFixed(4)} · không cổng nào chặn tại lần đọc này.`,
    gates,
    blockers,
    source,
    atMs
  };
}

/* ─────────────────────────── các giá trị phụ trợ cho Panel 2/3 ─────────────────────────── */

/** Giá trị thẻ số cho thẻ quyết định (dùng lại `format.ts` để `null` luôn kèm lý do). */
export function swapNumbers(market: MarketPayload | null): readonly { readonly k: string; readonly v: Value }[] {
  const sw = market?.swap ?? null;
  return [
    { k: 'Cỡ lệnh', v: usd(sw?.notionalUsd ?? null, 'chưa có kế hoạch lệnh') },
    { k: 'Trượt giá', v: num(sw?.priceImpactBps ?? null, { digits: 2, suffix: ' bps', reason: 'chưa có báo giá để tính trượt giá' }) },
    { k: 'Phí pool', v: num(sw?.poolFeeBps ?? null, { digits: 2, suffix: ' bps', reason: 'chưa có báo giá để biết phí pool' }) },
    { k: 'Phí mạng', v: usd(sw?.gasUsd ?? null, 'chưa ước lượng được phí mạng', 6) },
    { k: 'Tổng chi phí', v: num(sw?.totalCostBps ?? null, { digits: 2, suffix: ' bps', reason: 'chưa có mô hình chi phí cho lượt này' }) },
    { k: 'Lãi ròng dự kiến', v: usd(sw?.expectedNetPnlUsd ?? null, 'chưa tính được lãi ròng dự kiến', 6) }
  ];
}

/** Trạng thái mô phỏng của kế hoạch lệnh (bắt buộc hiện: mô phỏng hỏng ⇒ người vận hành phải biết). */
export function simulationValue(market: MarketPayload | null): Value {
  const sim = market?.swap.simulation ?? null;
  if (sim === null) return value('—', 'none', 'chưa có kế hoạch lệnh ⇒ chưa mô phỏng', 'chưa có kế hoạch lệnh');
  if (!sim.attempted) return value('CHƯA MÔ PHỎNG', 'none', 'API nói lượt này không mô phỏng (simulation.attempted = false)');
  if (sim.ok === null) return value('không kết luận', 'none', 'mô phỏng đã chạy nhưng không có kết quả');
  return sim.ok ? value('MÔ PHỎNG OK', 'good') : value(`MÔ PHỎNG LỖI${sim.code === null ? '' : ` (${sim.code})`}`, 'bad');
}

/** Nguồn dữ liệu của pool đang chọn (hiện kèm để mọi con số có nguồn — DESIGN_RULES §0). */
export function poolLabel(market: MarketPayload | null): Value {
  const p = market?.pool.selected ?? null;
  if (p === null) return str(null, market?.pool.reason ?? 'chưa chọn được pool (API không nêu lý do)');
  return value(`${p.pool.slice(0, 10)}…${p.pool.slice(-6)} · fee ${p.fee}`, 'none', null, `pool đầy đủ: ${p.pool}`);
}
