/**
 * P9-4 §5 — HEADER: ô token (nhãn hiện LUÔN) + chỉ báo `/health` + nhịp poll.
 *
 * Bất biến:
 *  - token là `type="password"`, nhãn `<label>` thật (không chỉ placeholder), giữ **trong bộ nhớ JS**;
 *    KHÔNG `localStorage`, KHÔNG cookie, KHÔNG query-string, KHÔNG log (xem `api.ts`);
 *  - nút "Xoá token" **xác nhận 2 bước** (DESIGN_RULES §8) và Esc huỷ bước xác nhận;
 *  - **401 hiện NGAY CẠNH ô nhập** (không dồn lên đầu trang, không nói chung chung);
 *  - `/health` miễn token ⇒ vẫn thấy được tiến trình API sống hay chết kể cả khi chưa có token.
 */

import { useEffect, useState, type ReactNode } from 'react';

import { describeFailure, postJson } from './api';
import { NetworkBadge } from './components/NetworkBadge';
import { Btn, Pill, useFlash, type PillTone } from './components/ui';
import type { Poll } from './poll';
import type { HealthPayload } from './types';

export type DashboardTab = 'overview' | 'swap' | 'telemetry';

export interface HeaderProps {
  readonly draft: string;
  readonly onDraft: (value: string) => void;
  readonly onApply: (value: string) => void;
  readonly onClear: () => void;
  readonly applied: boolean;
  readonly token?: string;
  readonly onHalted?: () => void;
  /** Lỗi 401 của lần gọi gần nhất (nếu có) — hiện ngay cạnh ô nhập. */
  readonly unauthorized: string | null;
  readonly health: Poll<HealthPayload>;
  readonly visible: boolean;
  readonly activeTab: DashboardTab;
  readonly onTabChange: (tab: DashboardTab) => void;
  /** Thông số đa mạng */
  readonly network?: string | null;
  readonly gasGwei?: number | null;
  readonly priorityFeeMicroLamports?: number | null;
  readonly computeUnits?: number | null;
  readonly gasReserveUsd?: number | null;
  readonly solReserve?: number | null;
  readonly explorer?: string | null;
  readonly tokenIn?: string | null;
  readonly tokenOut?: string | null;
}

export function Header({
  draft,
  onDraft,
  onApply,
  onClear,
  applied,
  token,
  onHalted,
  unauthorized,
  health,
  visible,
  activeTab,
  onTabChange,
  network,
  gasGwei,
  priorityFeeMicroLamports,
  computeUnits,
  gasReserveUsd,
  solReserve,
  explorer,
  tokenIn,
  tokenOut
}: HeaderProps): ReactNode {
  const [confirming, setConfirming] = useState(false);
  const [haltConfirming, setHaltConfirming] = useState(false);
  const [haltLoading, setHaltLoading] = useState(false);
  const [haltStatus, setHaltStatus] = useState<string | null>(null);

  // Bước xác nhận tự huỷ sau 6 s hoặc khi Esc (DESIGN_RULES §8: nút nguy hiểm = 2 bước).
  useEffect(() => {
    if (!confirming) return undefined;
    const t = window.setTimeout(() => setConfirming(false), 6000);
    return () => window.clearTimeout(t);
  }, [confirming]);

  useEffect(() => {
    if (!haltConfirming) return undefined;
    const t = window.setTimeout(() => setHaltConfirming(false), 6000);
    return () => window.clearTimeout(t);
  }, [haltConfirming]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent): void => {
      if (e.key === 'Escape') {
        setConfirming(false);
        setHaltConfirming(false);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, []);

  const handleHalt = async (): Promise<void> => {
    if (!haltConfirming) {
      setHaltConfirming(true);
      return;
    }
    setHaltConfirming(false);
    setHaltLoading(true);
    setHaltStatus(null);
    try {
      const controller = new AbortController();
      const timeoutId = window.setTimeout(() => controller.abort(), 6000);
      await postJson<{ ok: boolean; action: string }>('/api/halt', {
        token: token ?? draft.trim(),
        signal: controller.signal,
      });
      window.clearTimeout(timeoutId);
      setHaltStatus('ĐÃ KÍCH HOẠT DỪNG KHẨN CẤP (HALTED)');
      onHalted?.();
    } catch (err) {
      setHaltStatus(`Lỗi dừng: ${err instanceof Error ? err.message : String(err)}`);
    } finally {
      setHaltLoading(false);
    }
  };

  const h = health.data;

  /* Hàng pill của mẫu: `/health ok` · `Loopback 127.0.0.1` · `Uptime … giờ`. Mỗi pill VẪN mang ký hiệu
     ▲/▼/● + `title` nêu chi tiết (lỗi, giá trị thô) — màu không phải kênh thông tin duy nhất. */
  const healthTone: PillTone = health.error !== null ? 'bad' : h === null ? 'default' : h.ok ? 'ok' : 'bad';
  const healthText =
    health.error !== null
      ? `▼ /health LỖI — ${describeFailure(health.error)}`
      : h === null
        ? '● /health: chưa đọc được (đang thử lần đầu)'
        : `${h.ok ? '▲' : '▼'} /health ${h.ok ? 'ok' : 'KHÔNG ok'}`;
  const healthHint =
    health.error !== null
      ? describeFailure(health.error)
      : h === null
        ? 'chưa đọc được lần nào'
        : `uptime ${(h.uptimeMs / 1000).toFixed(1)} s (của TIẾN TRÌNH API, không phải bot) · loopback ${h.local ? 'YES (chỉ 127.0.0.1)' : 'NO (KHÔNG đúng kỳ vọng)'}`;
  const loopTone: PillTone = h === null ? 'default' : h.local ? 'ok' : 'bad';
  const loopText = h === null ? '● Loopback — chưa đọc được' : h.local ? 'Loopback 127.0.0.1' : '▼ Loopback KHÔNG đúng kỳ vọng';
  const uptimeText = h === null ? '● Uptime — chưa đọc được' : `Uptime ${(h.uptimeMs / 3_600_000).toFixed(2).replace('.', ',')} giờ`;

  return (
    <header className="card hdr">
      <div className="flex items-center gap-md flex-wrap justify-between min-w-0">
        <div className="flex items-center gap-md flex-wrap min-w-0" role="status" aria-live="polite">
          <div className="flex items-center gap-2">
            <span className="radar-dot" title="Bot loopback 127.0.0.1 thời gian thực đang hoạt động" />
            <strong className="hdr-brand flex items-center gap-1.5" style={{ letterSpacing: '0.04em' }}>
              <span style={{ color: 'var(--color-neon-cyan)' }}>ATH</span> BOT
            </strong>
          </div>
          <span className="s m-0" style={{ fontSize: '11px', textTransform: 'uppercase', letterSpacing: '0.06em', color: 'var(--color-text-dim)', padding: '2px 8px', borderRadius: '4px', background: 'rgba(255, 255, 255, 0.04)' }}>
            Commercial Pro Terminal
          </span>
          {/* Huy hiệu đa mạng động: ARBITRUM ONE hoặc SOLANA MAINNET */}
          <NetworkBadge
            network={network}
            gasGwei={gasGwei}
            priorityFeeMicroLamports={priorityFeeMicroLamports}
            computeUnits={computeUnits}
            gasReserveUsd={gasReserveUsd}
            solReserve={solReserve}
            explorer={explorer}
            tokenIn={tokenIn}
            tokenOut={tokenOut}
          />
          <Pill tone={healthTone} title={healthHint}>{healthText}</Pill>
          <Pill tone={loopTone} title={h === null ? 'chưa có bản đọc /health' : `loopback ${h.local ? 'YES (chỉ 127.0.0.1)' : 'NO (KHÔNG đúng kỳ vọng)'}`}>{loopText}</Pill>
          <Pill title={h === null ? 'chưa có bản đọc /health' : `uptime thô: ${h.uptimeMs} ms (tiến trình API)`}>{uptimeText}</Pill>
        </div>
        <span className="s m-0 font-mono text-xs" role="status" aria-live="polite">
          {visible ? '● Poll: 3s realtime' : '⏸ Poll: TẠM DỪNG (tab ẩn)'}
        </span>
      </div>
      <div className="flex items-center gap-md flex-wrap min-w-0">
        <label className="tok-label" htmlFor="token">
          Token xác thực (DASHBOARD_AUTH_TOKEN) — chỉ giữ trong bộ nhớ trang, gửi qua header Authorization
        </label>
        <input
          id="token"
          className="tap tok-input"
          type="password"
          autoComplete="off"
          spellCheck={false}
          value={draft}
          onChange={(e) => onDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter') onApply(draft.trim());
            if (e.key === 'Escape') onDraft('');
          }}
          aria-describedby="token-state"
        />
        <Btn kind="primary" onClick={() => onApply(draft.trim())} title="Gửi token trong header Authorization cho mọi route /api/**" disabled={draft.trim() === ''}>
          Áp dụng token
        </Btn>
        <Btn
          kind="danger"
          onClick={() => {
            if (!confirming) {
              setConfirming(true);
              return;
            }
            setConfirming(false);
            onClear();
          }}
          title={confirming ? 'Bấm lần nữa để xoá token khỏi bộ nhớ trang' : 'Xoá token khỏi bộ nhớ (hỏi xác nhận 2 bước)'}
        >
          {confirming ? 'Xác nhận xoá token (2/2)' : 'Xoá token'}
        </Btn>
        <Btn
          kind="danger"
          disabled={haltLoading}
          onClick={() => {
            void handleHalt();
          }}
          title={haltConfirming ? 'Bấm lần nữa để gửi lệnh DỪNG KHẨN CẤP (/api/halt)' : 'DỪNG KHẨN CẤP toàn bộ bot ngay lập tức (xác nhận 2 bước)'}
        >
          {haltLoading ? 'Đang gửi HALT...' : haltConfirming ? '🛑 XÁC NHẬN DỪNG KHẨN CẤP (2/2)' : '🛑 KILL SWITCH'}
        </Btn>
        {haltStatus !== null ? (
          <Pill tone={haltStatus.includes('HALTED') ? 'bad' : 'default'} title={haltStatus}>
            {haltStatus}
          </Pill>
        ) : null}
        <span id="token-state" role="status" aria-live="assertive">
          <Pill
            tone={unauthorized !== null ? 'bad' : applied ? 'ok' : 'default'}
            title={unauthorized ?? (applied ? 'token giữ trong bộ nhớ JS của phiên (KHÔNG localStorage/cookie/URL/log)' : 'dán token rồi bấm “Áp dụng token”')}
          >
            {unauthorized !== null
              ? `▼ ${unauthorized}`
              : applied
                ? '▲ Token đã áp dụng'
                : '● chưa có token trong bộ nhớ'}
          </Pill>
        </span>
        {confirming ? <span className="small warn-text">bấm “Xác nhận xoá token (2/2)” để xoá, hoặc Esc để huỷ</span> : null}
        {haltConfirming ? <span className="small warn-text" style={{ color: '#FF3366', fontWeight: 'bold' }}>CẢNH BÁO: Bấm lại “XÁC NHẬN DỪNG KHẨN CẤP (2/2)” để ngắt bot lập tức, hoặc Esc để huỷ</span> : null}
      </div>

      <div className="flex items-center gap-sm flex-wrap border-t border-[var(--panel-edge)] pt-md min-w-0" role="tablist" aria-label="Chuyển chế độ xem dashboard">
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'overview'}
          className={`btn${activeTab === 'overview' ? '' : ' btn2'}`}
          style={activeTab === 'overview' ? { boxShadow: '0 0 15px rgba(0, 210, 255, 0.25)' } : undefined}
          onClick={() => onTabChange('overview')}
        >
          📊 Tổng quan
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'swap'}
          className={`btn${activeTab === 'swap' ? '' : ' btn2'}`}
          style={activeTab === 'swap' ? { boxShadow: '0 0 15px rgba(0, 210, 255, 0.25)' } : undefined}
          onClick={() => onTabChange('swap')}
        >
          ⚡ Chi tiết swap
        </button>
        <button
          type="button"
          role="tab"
          aria-selected={activeTab === 'telemetry'}
          className={`btn${activeTab === 'telemetry' ? '' : ' btn2'}`}
          style={activeTab === 'telemetry' ? { boxShadow: '0 0 15px rgba(0, 210, 255, 0.25)' } : undefined}
          onClick={() => onTabChange('telemetry')}
        >
          📡 Kỹ thuật / Telemetry 10 mục
        </button>
      </div>
    </header>
  );
}

export interface FlashLabelProps {
  readonly text: string;
}

/** Nhãn nhỏ tự nháy khi chuỗi đổi (nhịp nhìn thấy được của trang). */
export function FlashLabel({ text }: FlashLabelProps): ReactNode {
  const on = useFlash(text);
  return <span className={`small${on ? ' flash' : ''}`}>{text}</span>;
}
