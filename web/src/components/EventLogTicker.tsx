/**
 * EventLogTicker — Nhật ký luồng sự kiện giao dịch thời gian thực.
 *
 * Tính năng:
 *  - Luồng sự kiện đồng bộ từ 4 nguồn: Decisions, Ledger Fills, Risk Gates, Alerts.
 *  - Phân loại tag với màu neon chuẩn terminal:
 *    * [DECISION] Cyan: Chu kỳ phân tích và quyết định định tuyến (§108).
 *    * [FILL] Trading Green: Khớp lệnh thành công và cập nhật vị thế/PnL.
 *    * [GATE] Amber: Kiểm tra cổng an toàn, chênh lệch spread, gas reserve.
 *    * [ALERT] Trading Red: Cảnh báo rủi ro, ngắt mạch circuit-breaker.
 *  - Hỗ trợ lọc theo loại thẻ (ALL / DECISION / FILL / GATE / ALERT) và tạm dừng luồng.
 */

import { useMemo, useRef, useState, type ReactNode } from 'react';

import { DECISIONS_POLL_MS, usePoll, type Poll } from '../poll';
import type { AlertsPayload, DashboardStatus, DecisionsPayload, LedgerPayload } from '../types';

export type EventTag = 'DECISION' | 'FILL' | 'GATE' | 'ALERT';

export interface EventItem {
  readonly id: string;
  readonly atMs: number;
  readonly tag: EventTag;
  readonly message: string;
  readonly detail?: string | null;
}

export interface EventLogTickerProps {
  readonly token?: string;
  /** `true` khi đăng nhập bằng cookie phiên HttpOnly (không có Bearer token trong RAM). */
  readonly sessionAuth?: boolean;
  readonly ledger: Poll<LedgerPayload>;
  readonly status: Poll<DashboardStatus>;
  readonly alerts: Poll<AlertsPayload>;
  readonly nowMs: number;
}

function formatTime(ms: number): string {
  if (!ms || ms <= 0) return '00:00:00';
  const d = new Date(ms);
  const pad = (n: number): string => n.toString().padStart(2, '0');
  return `${pad(d.getHours())}:${pad(d.getMinutes())}:${pad(d.getSeconds())}`;
}

export function EventLogTicker({
  token,
  sessionAuth = false,
  ledger,
  status,
  alerts,
  nowMs
}: EventLogTickerProps): ReactNode {
  const [filter, setFilter] = useState<'ALL' | EventTag>('ALL');
  const [paused, setPaused] = useState<boolean>(false);
  const frozenEventsRef = useRef<EventItem[]>([]);

  const decisionsPoll = usePoll<DecisionsPayload>(
    '/api/decisions?limit=15',
    DECISIONS_POLL_MS,
    token ?? '',
    { sessionAuth }
  );

  // Tổng hợp và phân loại các sự kiện
  const events = useMemo<EventItem[]>(() => {
    if (paused) {
      return frozenEventsRef.current;
    }

    const list: EventItem[] = [];

    // 1. [DECISION] từ /api/decisions
    const decisions = decisionsPoll.data?.latest;
    if (decisions && Array.isArray(decisions)) {
      for (let i = 0; i < decisions.length; i++) {
        const d = decisions[i];
        const cycleText = d.cycleId ? `CYCLE #${d.cycleId}: ` : '';
        const intentText = d.intentType ? `[${d.intentType}] ` : '';
        list.push({
          id: `dec-${d.cycleId}-${d.atMs}-${i}`,
          atMs: d.atMs || nowMs,
          tag: 'DECISION',
          message: `${cycleText}${intentText}${d.reason}`,
          detail: `Thời điểm: ${new Date(d.atMs).toLocaleTimeString()}`
        });
      }
    }

    // 2. [FILL] từ sổ lệnh ledger
    const rows = ledger.data?.rows;
    if (rows && Array.isArray(rows)) {
      for (let i = 0; i < Math.min(rows.length, 12); i++) {
        const r = rows[i];
        const pnl =
          r.realizedPnlUsd !== null && r.realizedPnlUsd !== undefined
            ? ` | PnL: ${r.realizedPnlUsd >= 0 ? '+' : ''}$${r.realizedPnlUsd.toFixed(2)}`
            : '';
        const fillPrice = r.fillPrice ? ` @ $${r.fillPrice}` : '';
        const txShort = r.txHashShort ? ` [tx: ${r.txHashShort}]` : '';
        list.push({
          id: `fill-${r.atMs}-${i}`,
          atMs: r.atMs,
          tag: 'FILL',
          message: `${r.kind} ${r.symbol ?? 'PAIR'}${fillPrice} — In: ${r.amountIn ?? '—'} -> Out: ${r.amountOut ?? '—'}${pnl}${txShort}`,
          detail: r.note
        });
      }
    }

    // 3. [GATE] từ trạng thái kiểm soát rủi ro
    const s = status.data;
    if (s) {
      const gasStatus = s.gasReady ? 'GAS_OK' : 'GAS_STARVED';
      list.push({
        id: `gate-risk-${s.generatedAtMs}`,
        atMs: s.generatedAtMs,
        tag: 'GATE',
        message: `Bảo vệ rủi ro: [${s.riskState}] · Circuit Breaker: [${s.circuitBreaker}] · ${gasStatus} (${s.gasReason ?? 'OK'})`,
        detail: `Định tuyến: ${s.routing} · Phê duyệt: ${s.approvalState}`
      });
    }

    // 4. [ALERT] từ /api/alerts
    const al = alerts.data;
    if (al && al.codes && Object.keys(al.codes).length > 0) {
      const codesSummary = Object.entries(al.codes)
        .map(([k, v]) => `${k} (x${v})`)
        .join(', ');
      list.push({
        id: `alert-${al.atMs ?? nowMs}`,
        atMs: al.atMs ?? nowMs,
        tag: 'ALERT',
        message: `CẢNH BÁO HOẠT ĐỘNG: ${codesSummary}`,
        detail: al.note
      });
    }

    // Sắp xếp sự kiện mới nhất lên trước
    list.sort((a, b) => b.atMs - a.atMs);
    frozenEventsRef.current = list;
    return list;
  }, [decisionsPoll.data, ledger.data, status.data, alerts.data, paused]);

  // Lọc theo tag được chọn
  const filteredEvents = useMemo(() => {
    if (filter === 'ALL') return events;
    return events.filter((e) => e.tag === filter);
  }, [events, filter]);

  const filterBtns: readonly { readonly id: 'ALL' | EventTag; readonly tone: string }[] = [
    { id: 'ALL', tone: 'cyan' },
    { id: 'DECISION', tone: 'cyan' },
    { id: 'FILL', tone: 'green' },
    { id: 'GATE', tone: 'amber' },
    { id: 'ALERT', tone: 'red' }
  ];
  const filterLabel = (id: 'ALL' | EventTag): string =>
    id === 'ALL' ? 'Tất cả' : id === 'DECISION' ? 'Quyết định' : id === 'FILL' ? 'Khớp lệnh' : id === 'GATE' ? 'Kiểm tra' : 'Cảnh báo';

  return (
    <section className="event-ticker-card min-w-0" aria-label="Nhật ký luồng sự kiện thời gian thực">
      <div className="event-ticker-header">
        <div className="flex items-center gap-2">
          <span className="radar-dot" data-paused={paused ? 'true' : undefined} />
          <span className="font-semibold text-[var(--color-text-primary)] tracking-wider">
            Nhật ký sự kiện
          </span>
          <span className="ticker-count">
            {filteredEvents.length} sự kiện
          </span>
        </div>

        {/* Nút bộ lọc thẻ */}
        <div className="flex items-center gap-1 flex-wrap">
          {filterBtns.map((b) => (
            <button
              key={b.id}
              type="button"
              className="ticker-filter"
              data-active={filter === b.id ? 'true' : 'false'}
              data-tone={b.tone}
              onClick={() => setFilter(b.id)}
            >
              {filterLabel(b.id)}
            </button>
          ))}

          <button
            type="button"
            className="ticker-filter ml-1 inline-flex items-center gap-1"
            onClick={() => setPaused(!paused)}
            title={paused ? 'Tiếp tục cập nhật' : 'Tạm dừng cuộn'}
          >
            {paused ? (
              <svg width="10" height="10" viewBox="0 0 24 24" fill="currentColor"><polygon points="5 3 19 12 5 21 5 3"/></svg>
            ) : (
              <svg width="10" height="10" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16"/><rect x="14" y="4" width="4" height="16"/></svg>
            )}
            <span>{paused ? 'Tiếp tục' : 'Tạm dừng'}</span>
          </button>
        </div>
      </div>

      <div className="event-ticker-logs">
        {filteredEvents.length === 0 ? (
          <div className="s p-2 text-center">
            Chưa ghi nhận sự kiện nào trong phiên hiện tại.
          </div>
        ) : (
          filteredEvents.map((evt) => {
            const timeStr = formatTime(evt.atMs);
            const tagClass =
              evt.tag === 'FILL'
                ? 'tag-fill'
                : evt.tag === 'GATE'
                  ? 'tag-gate'
                  : evt.tag === 'ALERT'
                    ? 'tag-alert'
                    : 'tag-decision';

            return (
              <div key={evt.id} className="event-log-row" title={evt.detail ?? evt.message}>
                <span className="ticker-time flex-none select-none text-xs">
                  [{timeStr}]
                </span>
                <span className={`${tagClass} flex-none text-xs tracking-tight`}>
                  [{evt.tag}]
                </span>
                <span className="text-[var(--color-text-primary)] truncate flex-1 text-xs">
                  {evt.message}
                </span>
              </div>
            );
          })
        )}
      </div>
    </section>
  );
}
